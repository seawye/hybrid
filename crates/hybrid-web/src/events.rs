//! The server's status events for the page: each one a JSON object (`{"event": "<name>", …}`)
//! handed to the host (`hybrid_web.event`), which passes it to the runtime's `onEvent`. The
//! page shows progress, the address, the players and the performance from them instead of
//! reading the log.

use std::sync::Arc;

use hybrid_server::{EventSink, ServerEvent};
use serde_json::{Value, json};

/// The callback the server sends its events to.
pub(crate) fn sink() -> EventSink {
    Arc::new(|event: &ServerEvent| {
        if let Some(value) = encode(event) {
            send(&value);
        }
    })
}

/// `stopped{code}`: the server ended (also after a failed start), sent by the shell itself.
pub(crate) fn stopped(code: u8) {
    send(&json!({"event": "stopped", "code": code}));
}

/// `completion{id, start, matches}`: the answer to the page's completion request `id`.
pub(crate) fn completion(id: u64, start: usize, matches: &[String]) {
    send(&json!({"event": "completion", "id": id, "start": start, "matches": matches}));
}

fn send(value: &Value) {
    hybrid_platform::embed::host_event(&value.to_string());
}

/// The JSON of `event`; `None` for events the page does not know yet.
fn encode(event: &ServerEvent) -> Option<Value> {
    Some(match event {
        ServerEvent::Starting { step, percent } => {
            json!({"event": "starting", "step": step, "percent": percent})
        }
        ServerEvent::Ready => json!({"event": "ready"}),
        ServerEvent::Tunnel {
            state,
            address,
            message,
        } => json!({
            "event": "tunnel",
            "state": state.name(),
            "address": address,
            "message": message,
        }),
        ServerEvent::Captcha { url } => json!({"event": "captcha", "url": url}),
        ServerEvent::Players { online, max, names } => {
            json!({"event": "players", "online": online, "max": max, "names": names})
        }
        ServerEvent::Saved {
            generation,
            flushed,
        } => json!({"event": "saved", "generation": generation, "flushed": flushed}),
        ServerEvent::Stopping => json!({"event": "stopping"}),
        ServerEvent::StorageFull { unwritten, message } => {
            json!({"event": "storage-full", "unwritten": unwritten, "message": message})
        }
        ServerEvent::StorageRecovered => json!({"event": "storage-ok"}),
        ServerEvent::Stats(stats) => json!({
            "event": "stats",
            "tps": round(stats.tps),
            "mspt": round(stats.mspt),
            "msptMax": round(stats.mspt_max),
            "ticks": stats.ticks.iter().map(|&ms| round(f64::from(ms))).collect::<Vec<_>>(),
            "chunks": stats.chunks,
            "entities": stats.entities,
            "players": stats.players,
            "maxPlayers": stats.max_players,
            "memoryUsed": hybrid_platform::embed::allocated_memory(),
            "memoryReserved": hybrid_platform::embed::memory_size(),
            "memoryLimit": memory_limit(),
        }),
        _ => return None,
    })
}

/// Two decimals are all a page shows.
fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The memory limit the runtime set in bytes (the memory chosen for the server, passed as
/// `HYBRID_WEB_MEMORY_LIMIT`; the memory's maximum also has room for the thread stacks);
/// `None` when it passed none.
fn memory_limit() -> Option<u64> {
    hybrid_platform::env::var("HYBRID_WEB_MEMORY_LIMIT")
        .ok()
        .and_then(|v| v.trim().parse().ok())
}
