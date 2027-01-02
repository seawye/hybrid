//! A command wakes a waiting server and its feedback reaches the writer before a tick.
use super::{Arc, Duration, Instant, Ordering, fs, start};

#[test]
fn command_reply_flushes_under_five_ms_without_a_tick() {
    use hybrid_protocol::packets::play::serverbound::ChatCommand;
    use hybrid_protocol::sets::ServerboundPlay;
    use std::sync::atomic::AtomicBool;

    #[derive(Default)]
    struct Probe {
        queued: AtomicBool,
        flushed: AtomicBool,
    }
    impl Probe {
        fn observe(&self, body: &[u8]) -> bool {
            if body.windows(9).any(|w| w == b"EchoProbe") {
                self.queued.store(true, Ordering::Release);
            }
            true
        }
    }
    impl hybrid_game::player::PacketSink for Probe {
        fn send_body(&self, body: Vec<u8>) -> bool {
            self.observe(&body)
        }
        fn send_shared(&self, packet: &Arc<hybrid_protocol::SharedPacket>) -> bool {
            self.observe(packet.body())
        }
        fn flush(&self) {
            if self.queued.swap(false, Ordering::AcqRel) {
                self.flushed.store(true, Ordering::Release);
            }
        }
        fn close(&self) {}
        fn is_closed(&self) -> bool {
            false
        }
        fn latency_ms(&self) -> u32 {
            0
        }
    }

    let (dir, mut server) = start("command-latency", "");
    let probe = Arc::new(Probe::default());
    let tx = server.join_unread(
        "EchoProbe",
        0x1234,
        Some(Arc::clone(&probe) as Arc<dyn hybrid_game::player::PacketSink>),
        2,
    );
    for _ in 0..3 {
        server.step_once();
    }
    let tick = server.tick_count;
    // Warm the command dispatcher, then measure a second request in the same wait.
    for seq in 1..=2 {
        probe.queued.store(false, Ordering::Release);
        probe.flushed.store(false, Ordering::Release);
        let start = Instant::now();
        assert!(tx.try_send(hybrid_protocol::Inbound {
            seq,
            packet: ServerboundPlay::ChatCommand(ChatCommand {
                command: "list".to_owned()
            }),
        }));
        while !probe.flushed.load(Ordering::Acquire) {
            let msg = server
                .receiver
                .try_recv()
                .expect("command did not wake the server or flush its reply");
            server.dispatch(msg);
        }
        let elapsed = start.elapsed();
        assert_eq!(server.tick_count, tick);
        if seq == 2 {
            assert!(elapsed < Duration::from_millis(5), "reply took {elapsed:?}");
        }
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
