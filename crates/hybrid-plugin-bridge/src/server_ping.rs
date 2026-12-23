//! `SERVER_LIST_PING` for plugins: the network asks before it answers a status request
//! (Paper's `PaperServerListPingEvent`); without a listener the cached status goes out after
//! one mask test.

use std::sync::{Arc, Weak};

use hybrid_net::{StatusAnswer, StatusHook, StatusRequest};
use hybrid_plugin_host::PingStatus;
use hybrid_protocol::packets::handshake::{plain_host, sent_host};
use serde_json::{Value, json};

use crate::PluginFrame;

/// The hook the network asks.
#[derive(Debug)]
struct PingHook(Weak<dyn PluginFrame>);

/// The plugins' status hook of the server's network.
pub fn hook(global: &Arc<dyn PluginFrame>) -> Arc<dyn StatusHook> {
    Arc::new(PingHook(Arc::downgrade(global)))
}

impl StatusHook for PingHook {
    fn wants(&self) -> bool {
        self.0.upgrade().is_some_and(|g| {
            g.plugin()
                .plugins
                .wants(hybrid_abi::events::event::SERVER_LIST_PING)
        })
    }

    fn answer(&self, request: StatusRequest<'_>, json: &str) -> StatusAnswer {
        let Some(global) = self.0.upgrade() else {
            return StatusAnswer::Cached;
        };
        let Ok(mut status) = serde_json::from_str::<Value>(json) else {
            return StatusAnswer::Cached;
        };
        let mut ping = ping_of(&status, &request);
        match global.plugin().plugins.server_list_ping(&mut ping) {
            None | Some(false) if ping == ping_of(&status, &request) => StatusAnswer::Cached,
            None | Some(false) => {
                apply(&mut status, &ping);
                StatusAnswer::Json(status.to_string())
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
