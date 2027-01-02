use super::*;
use crate::plugins::PluginWorld;
use hybrid_abi::entities::SpawnSpec;
use hybrid_game::player::PacketSink;
use hybrid_plugin_host::api::{EntitiesWrite, Owned, keys};
use hybrid_protocol::packets::play::clientbound::AddEntity;
use hybrid_protocol::{Packet, SharedPacket};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Spawns(AtomicUsize);

impl Spawns {
    fn observe(&self, body: &[u8]) -> bool {
        if hybrid_protocol::tap::packet_id(body) == Some(AddEntity::ID) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        true
    }
}

impl PacketSink for Spawns {
    fn send_body(&self, body: Vec<u8>) -> bool {
        self.observe(&body)
    }
    fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
        self.observe(packet.body())
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

/// Isolates the Rust plugin calls from Java, networking and world startup.
#[test]
fn plugin_display_burst() {
    let (dir, mut server) = start("display-burst", "");
    let sink = Arc::new(Spawns::default());
    let _clients: Vec<_> = (1..=8)
        .map(|uuid| {
            server.join_new_at(
                &format!("Viewer{uuid}"),
                uuid,
                Some(sink.clone()),
                2,
                ("minecraft:overworld", [8.0, 80.0, 8.0], [0.0, 0.0]),
            )
        })
        .collect();
    let deadline = Instant::now() + WAIT;
    loop {
        server.step_once();
        let Worlds::Sequential(worlds) = &server.worlds else {
            unreachable!()
        };
        let entities = &worlds[0].as_ref().unwrap().level().entities;
        if entities.all_players().count() == 8
            && entities.all_players().all(|(_, p)| {
                p.connection.chunks.view().is_some()
                    && !p
                        .connection
                        .chunks
                        .is_pending(hybrid_base::ChunkPos::new(0, 0))
            })
        {
            break;
        }
        assert!(Instant::now() < deadline);
    }
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!()
    };
    let w = worlds[0].as_mut().unwrap();
    let mut plugin = PluginWorld(w, &*server.frame);
    let world = plugin.handle();
    let kind = keys::intern("minecraft:block_display").unwrap();
    sink.0.store(0, Ordering::Relaxed);
    let begin = Instant::now();
    let mut ids = Vec::with_capacity(512);
    for i in 0..512 {
        let spec = SpawnSpec {
            size: hybrid_abi::size_of::<SpawnSpec>(),
            kind,
            pos: Vec3 {
                x: 4.0 + f64::from(i % 8),
                y: 84.0 + f64::from(i / 8 % 8),
                z: 12.0,
            },
            yaw: 0.0,
            pitch: 0.0,
            nbt: Str::new(
                r#"{NoGravity:1b,teleport_duration:4,block_state:{Name:"minecraft:stone"}}"#,
            ),
        };
        ids.push(
            EntitiesWrite::spawn(&mut plugin, world, &spec)
                .unwrap()
                .to_u128(),
        );
    }
    println!("512 plugin display spawns: {:?}", begin.elapsed());
    assert_eq!(sink.0.load(Ordering::Relaxed), 0);
    let entities = &w.level_mut().entities;
    let first = entities.store.by_uuid(ids[0]).unwrap();
    // A dependent effect forces one early spawn. A second lookup cannot resend it.
    for _ in 0..2 {
        assert_eq!(entities.pair_now(first).unwrap().len(), 8);
        assert_eq!(sink.0.load(Ordering::Relaxed), 8);
    }
    server.step_once();
    assert_eq!(sink.0.load(Ordering::Relaxed), 512 * 8);
    server.shutdown();
    let _ = fs::remove_dir_all(dir);
}
