use super::*;
use crate::plugins::PluginWorld;
use hybrid_abi::entities::{BinarySpawnSpec, SpawnSpec, spawn_flag};
use hybrid_game::player::PacketSink;
use hybrid_plugin_host::api::{EntitiesRead, EntitiesWrite, Owned, PlayersWrite, keys};
use hybrid_protocol::packets::play::clientbound::AddEntity;
use hybrid_protocol::{Decode, Packet, Reader, SharedPacket};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Spawns(AtomicUsize, std::sync::Mutex<Vec<u128>>);

impl Spawns {
    fn observe(&self, body: &[u8]) -> bool {
        // Other entities (including viewers) can enter tracking on the same tick.
        let mut reader = Reader::new(body);
        if reader.varint().unwrap() != AddEntity::ID {
            return true;
        }
        let packet = AddEntity::decode(&mut reader).unwrap();
        if packet.entity_type == i32::from(hybrid_data::entity::ids::BLOCK_DISPLAY.0) {
            self.0.fetch_add(1, Ordering::Relaxed);
            self.1.lock().unwrap().push(packet.uuid.0);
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
    let sinks: Vec<_> = (0..8).map(|_| Arc::new(Spawns::default())).collect();
    let count = || {
        sinks
            .iter()
            .map(|s| s.0.load(Ordering::Relaxed))
            .sum::<usize>()
    };
    let reset = || sinks.iter().for_each(|s| s.0.store(0, Ordering::Relaxed));
    let _clients: Vec<_> = sinks
        .iter()
        .zip(1..=8)
        .map(|(sink, uuid)| {
            server.join_new_at(
                &format!("Viewer{uuid}"),
                uuid,
                Some(sink.clone()),
                2,
                ("minecraft:overworld", [8.0, 80.0, 8.0], [0.0, 0.0]),
            )
        })
        .collect();
    wait_for_viewers(&mut server);
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!()
    };
    let w = worlds[0].as_mut().unwrap();
    let mut plugin = PluginWorld(w, &*server.frame);
    let world = plugin.handle();
    let kind = keys::intern("minecraft:block_display").unwrap();
    reset();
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
    assert_eq!(count(), 0);
    let entities = &w.level_mut().entities;
    let first = entities.store.by_uuid(ids[0]).unwrap();
    // A dependent effect forces one early spawn. A second lookup cannot resend it.
    for _ in 0..2 {
        assert_eq!(entities.pair_now(first).unwrap().len(), 8);
        assert_eq!(count(), 8);
    }
    server.step_once();
    assert_eq!(count(), 512 * 8);

    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!()
    };
    let w = worlds[0].as_mut().unwrap();
    let mut plugin = PluginWorld(w, &*server.frame);
    let stone = hybrid_data::block::ids::STONE.default_state();
    let mut spec = BinarySpawnSpec {
        size: hybrid_abi::size_of::<BinarySpawnSpec>(),
        kind,
        pos: Vec3 {
            x: 4.0,
            y: 84.0,
            z: 12.0,
        },
        yaw: 0.0,
        pitch: 0.0,
        uuid: Uuid::NIL,
        flags: spawn_flag::NO_GRAVITY | spawn_flag::HIDDEN_BY_DEFAULT | spawn_flag::NOT_PERSISTENT,
        teleport_duration: 4,
        block_state: u32::from(stone.0),
    };
    reset();
    ids.clear();
    for sink in &sinks {
        sink.1.lock().unwrap().clear();
    }
    let begin = Instant::now();
    for i in 0..512 {
        spec.pos.x = 4.0 + f64::from(i % 8);
        spec.pos.y = 84.0 + f64::from(i / 8 % 8);
        let display = EntitiesWrite::spawn_binary(&mut plugin, world, &spec).unwrap();
        let viewer = Uuid::from_u128(u128::try_from(i / 64 + 1).unwrap());
        PlayersWrite::set_entity_hidden(&mut plugin, viewer, display, false).unwrap();
        ids.push(display.to_u128());
    }
    let elapsed = begin.elapsed();
    println!("512 binary display spawns and shows: {elapsed:?}");
    // Only enforce a wall-clock budget on optimized builds.
    if !cfg!(debug_assertions) {
        assert!(elapsed < Duration::from_millis(30), "{elapsed:?}");
    }
    let display = Uuid::from_u128(ids[0]);
    let data = EntitiesRead::nbt(&plugin, display).unwrap();
    let data = hybrid_nbt::snbt::parse_compound(&data).unwrap();
    assert_eq!(
        data.get("teleport_duration"),
        Some(&hybrid_nbt::Tag::Int(4))
    );
    assert_eq!(
        data.get("block_state")
            .and_then(hybrid_game::level::read_state_codec),
        Some(stone)
    );
    let entities = &w.level().entities;
    let first = entities.store.by_uuid(ids[0]).unwrap();
    let flags = entities.store.get(first).unwrap().flags();
    assert!(flags.contains(hybrid_world::entity::EntityFlags::HIDDEN_BY_DEFAULT));
    assert!(flags.contains(hybrid_world::entity::EntityFlags::NO_GRAVITY));
    assert!(!entities.paper(first).unwrap().saved);
    assert_eq!(count(), 0);
    server.step_once();
    for (sink, expected) in sinks.iter().zip(ids.as_chunks_mut::<64>().0) {
        let mut seen = sink.1.lock().unwrap();
        seen.sort_unstable();
        expected.sort_unstable();
        assert_eq!(seen.as_slice(), expected.as_slice());
    }
    server.shutdown();
    let _ = fs::remove_dir_all(dir);
}

fn wait_for_viewers(server: &mut Server) {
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
}
