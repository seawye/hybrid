//! `SERVER_LIST_PING` for plugins: the network asks before it answers a status request
//! (Paper's `PaperServerListPingEvent`); without a listener the cached status goes out after
//! one mask test. While a plugin that listens is away, the host takes the names out.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use hybrid_net::{StatusAnswer, StatusHook, StatusRequest, status_fits};
use hybrid_plugin_host::PingStatus;
use hybrid_protocol::packets::handshake::{plain_host, sent_host};
use serde_json::{Value, json};

use crate::PluginFrame;

/// The hook the network asks.
#[derive(Debug)]
struct PingHook {
    global: Weak<dyn PluginFrame>,
    /// Whether the log names a too long answer already: anyone can ask for the next one.
    warned: AtomicBool,
}

/// The plugins' status hook of the server's network.
pub fn hook(global: &Arc<dyn PluginFrame>) -> Arc<dyn StatusHook> {
    Arc::new(PingHook {
        global: Arc::downgrade(global),
        warned: AtomicBool::new(false),
    })
}

impl StatusHook for PingHook {
    fn wants(&self) -> bool {
        self.global
            .upgrade()
            .is_some_and(|g| g.plugin().plugins.wants_server_list_ping())
    }

    fn answer(&self, request: StatusRequest<'_>, json: &str) -> StatusAnswer {
        let Some(global) = self.global.upgrade() else {
            return StatusAnswer::Cached;
        };
        let Ok(mut status) = serde_json::from_str::<Value>(json) else {
            return StatusAnswer::Cached;
        };
        let mut ping = ping_of(&status, &request);
        match global.plugin().plugins.server_list_ping(&mut ping) {
            None | Some(false) if ping == ping_of(&status, &request) => StatusAnswer::Cached,
            None | Some(false) => {
                let own = ping_of(&status, &request);
                let (json, cut) = answer_of(&mut status, &own, ping);
                if cut && !self.warned.swap(true, Ordering::Relaxed) {
                    log::warn!(
                        "A plugin made the server list answer longer than the 32767 characters \
                         clients can read; its longest texts are left out"
                    );
                }
                StatusAnswer::Json(json)
            }
            Some(true) => StatusAnswer::Refuse,
        }
    }
}

/// What the cached status says, as the event shows it.
fn ping_of(status: &Value, request: &StatusRequest<'_>) -> PingStatus {
    let players = status.get("players");
    let int = |v: Option<&Value>| {
        v.and_then(Value::as_i64)
            .and_then(|n| i32::try_from(n).ok())
            .unwrap_or(0)
    };
    PingStatus {
        address: request.address.ip().to_string(),
        hostname: format!("{}:{}", plain_host(request.host), request.port),
        handshake_host: format!("{}:{}", sent_host(request.host), request.port),
        client_protocol: request.protocol,
        motd: status
            .get("description")
            .map_or_else(|| "\"\"".to_owned(), Value::to_string),
        online: int(players.and_then(|p| p.get("online"))),
        max: int(players.and_then(|p| p.get("max"))),
        hide_players: players.is_none(),
        sample: players
            .and_then(|p| p.get("sample"))
            .map_or_else(|| "[]".to_owned(), Value::to_string),
        favicon: status
            .get("favicon")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        version: status
            .pointer("/version/name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        protocol: int(status.pointer("/version/protocol")),
    }
}

/// The answer with what the handlers set, and whether texts of theirs were left out because
/// clients could not read it otherwise. `own`: what the server itself answers.
fn answer_of(status: &mut Value, own: &PingStatus, mut ping: PingStatus) -> (String, bool) {
    let mut cut = false;
    loop {
        apply(status, &ping);
        let json = status.to_string();
        if status_fits(&json) || !drop_longest(own, &mut ping) {
            return (json, cut);
        }
        cut = true;
    }
}

/// Takes back the longest text the handlers set; false when none is left. The players shown
/// become none: the server's own may name players a handler hides.
fn drop_longest(own: &PingStatus, ping: &mut PingStatus) -> bool {
    let nobody = if own.sample == ping.sample {
        &own.sample
    } else {
        "[]"
    };
    let longest = [
        (&mut ping.motd, own.motd.as_str()),
        (&mut ping.sample, nobody),
        (&mut ping.favicon, own.favicon.as_str()),
        (&mut ping.version, own.version.as_str()),
    ]
    .into_iter()
    .filter(|(text, own)| text.as_str() != *own)
    .max_by_key(|(text, _)| text.len());
    let Some((text, own)) = longest else {
        return false;
    };
    own.clone_into(text);
    true
}

/// The status with what the handlers set.
fn apply(status: &mut Value, ping: &PingStatus) {
    let Some(map) = status.as_object_mut() else {
        return;
    };
    map.insert(
        "description".into(),
        serde_json::from_str(&ping.motd).unwrap_or_else(|_| json!({ "text": ping.motd })),
    );
    map.insert(
        "version".into(),
        json!({ "name": ping.version, "protocol": ping.protocol }),
    );
    if ping.hide_players {
        map.remove("players");
    } else {
        let mut players = json!({ "max": ping.max, "online": ping.online });
        if let Ok(Value::Array(sample)) = serde_json::from_str::<Value>(&ping.sample)
            && !sample.is_empty()
            && let Some(p) = players.as_object_mut()
        {
            p.insert("sample".into(), Value::Array(sample));
        }
        map.insert("players".into(), players);
    }
    if ping.favicon.is_empty() {
        map.remove("favicon");
    } else {
        map.insert("favicon".into(), Value::String(ping.favicon.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handler's text that makes the answer too long is left out, its other changes stay, and
    /// players it hides are not shown again.
    #[test]
    fn a_too_long_answer_loses_the_longest_texts() {
        let mut status = json!({
            "description": "Own",
            "players": { "max": 20, "online": 1, "sample": [{ "name": "Hidden", "id": "0" }] },
            "version": { "name": "26.4", "protocol": 1 },
        });
        let request = StatusRequest {
            address: ([127, 0, 0, 1], 1).into(),
            host: "localhost",
            port: 25565,
            protocol: 1,
        };
        let own = ping_of(&status, &request);
        let mut ping = own.clone();
        ping.motd = json!("x".repeat(900_000)).to_string();
        ping.sample = json!([{ "name": "y".repeat(40_000), "id": "0" }]).to_string();
        ping.version = "Event".to_owned();
        let (json, cut) = answer_of(&mut status, &own, ping);
        assert!(cut);
        let answer: Value = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(
            answer,
            json!({
                "description": "Own",
                "players": { "max": 20, "online": 1 },
                "version": { "name": "Event", "protocol": 1 },
            })
        );
    }
}
