use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// A connection nobody reads whose keepalive latency the test sets.
struct Measured(AtomicU32);

impl hybrid_game::player::PacketSink for Measured {
    fn send_body(&self, _: Vec<u8>) -> bool {
        true
    }
    fn send_shared(&self, _: &Arc<hybrid_protocol::SharedPacket>) -> bool {
        true
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// Plugins' `Player.getPing` and the tab list show the latency the keepalives measure after
/// the join, not the one at the join (0 before the first answer).
#[test]
fn plugin_ping_follows_keepalive_latency() {
    let (_dir, mut server) = start("player-ping", "");
    let sink = Arc::new(Measured(AtomicU32::new(0)));
    let _inbound = server.join_unread("Pinger", 1, Some(Arc::clone(&sink) as _), 2);
    server.step_until_held(WorldId(0), 1);
    sink.0.store(57, Ordering::Relaxed);
    let info =
        PlayersGlobal::info(&server.services(), &Caller::server(), Uuid::from_u128(1)).unwrap();
    assert_eq!(info.ping, 57);
    let tab = server.global.roster.players.info_entries();
    assert_eq!(tab.iter().map(|e| e.latency).collect::<Vec<_>>(), [57]);
}
