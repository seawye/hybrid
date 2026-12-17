//! Measurement plugin for load tests (`cargo xtask loadtest --plugin tools/packet-bench`):
//! observing packet listeners on the hottest clientbound packets, the entity movement the
//! tracker sends every tick, per receiver or per broadcast (`mode` in `config.toml`). The
//! numbers of calls and bytes seen are logged when the server stops.

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_plugin::abi::network::packet_state;
use hybrid_plugin::network;
use hybrid_plugin::prelude::*;

/// What the entity tracker sends for moving entities.
const MOVEMENT: [&str; 5] = [
    "move_entity_pos",
    "move_entity_pos_rot",
    "move_entity_rot",
    "rotate_head",
    "set_entity_motion",
];

/// A packet type that is never in the tracker's tick batches.
const UNRELATED: [&str; 1] = ["set_player_team"];

struct PacketBench {
    calls: Arc<AtomicU64>,
    bytes: Arc<AtomicU64>,
}

impl Plugin for PacketBench {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let mode = config.string_or("mode", "");
        let calls = Arc::new(AtomicU64::new(0));
        let bytes = Arc::new(AtomicU64::new(0));
        let names: &[&str] = match mode.as_str() {
            "broadcast" | "receiver" | "rewrite" => &MOVEMENT,
            "unrelated" => &UNRELATED,
            _ => &[],
        };
        for name in names {
            let id = network::packet_id(packet_state::PLAY, true, name)?;
            let listen = network::listen(true, packet_state::PLAY, id);
            let listen = if mode == "broadcast" {
                listen.broadcast()
            } else {
                listen
            };
            let (calls, bytes) = (Arc::clone(&calls), Arc::clone(&bytes));
            let rewrite = mode == "rewrite";
            listen.handle(move |packet| {
                calls.fetch_add(1, Ordering::Relaxed);
                bytes.fetch_add(packet.body().len() as u64, Ordering::Relaxed);
                if rewrite {
                    let body = packet.body().to_vec();
                    packet.set_body(&body)?;
                }
                Ok(())
            })?;
        }
        hybrid_plugin::info!("packet bench: mode {mode}");
        Ok(PacketBench { calls, bytes })
    }

    fn disable(&mut self, _ctx: &Ctx<'_>) -> Result<()> {
        hybrid_plugin::info!(
            "packet bench: {} listener calls, {} bytes seen",
            self.calls.load(Ordering::Relaxed),
            self.bytes.load(Ordering::Relaxed)
        );
        Ok(())
    }
}

hybrid_plugin::export_plugin!(PacketBench);
