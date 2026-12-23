//! A stored chunk too old to upgrade (before 1.20) inside a newer world: it is refused, never
//! generated again and never saved over its record.

use std::sync::Arc;
use std::time::{Duration, Instant};

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{ChunkCodec, ChunkStatus, RecordMeta, TooOldRecord, WorldInfo};
use hybrid_nbt::Compound;
use hybrid_storage::region::RegionFile;
use hybrid_storage::{
    AnvilCodec, Compression, IoPool, KeepUnreadable, RegionStore, StoreSettings, WorldFormat,
};

use super::step_tests::{Blank, NoLight};
use crate::chunks::{ChunkSettings, ChunkSlots, Chunks, FULL_LEVEL, InlineExecutor};

/// A 1.19.4 chunk (data version 3337) as Vanilla stored it: a region record.
fn old_record() -> Vec<u8> {
    let mut root = Compound::new();
    root.insert("DataVersion", 3337_i32);
    root.insert("xPos", 0_i32);
    root.insert("yPos", 0_i32);
    root.insert("zPos", 0_i32);
    root.insert("Status", "minecraft:full");
    root.insert("InhabitedTime", 1234_i64);
    let mut nbt = Vec::new();
    hybrid_nbt::write::write_named("", &root, &mut nbt).expect("nbt");
    let mut record = vec![Compression::Deflate.id()];
    record.extend(Compression::Deflate.compress(&nbt).expect("deflate"));
    record
}

#[test]
fn chunks_older_than_1_20_are_never_generated_or_saved() {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let dir = std::env::temp_dir().join(format!("hybrid-refused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("region")).expect("dir");
    let pos = ChunkPos::new(0, 0);
    let file = dir.join("region/r.0.0.mca");
    let record = old_record();
    let mut region = RegionFile::open(&file, true).expect("open").expect("file");
    region.write_record(pos, &record).expect("write");
    region.sync().expect("sync");
    drop(region);

    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: dir.clone(),
        min_y: 0,
        height: 16,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: 0,
    };
    let codec = Arc::new(KeepUnreadable::new(
        AnvilCodec::new(&info, Compression::Deflate),
        dir.join("unreadable"),
    ));
    // The codec names the refused record.
    let error = codec
        .decode(pos, &RecordMeta::default(), &record)
        .expect_err("refused");
    assert_eq!(
        TooOldRecord::of(&error).map(|old| old.data_version),
        Some(3337),
        "{error}"
    );

    let io = IoPool::new(1).expect("io pool");
    let store = RegionStore::new(
        dir.clone(),
        WorldFormat::Anvil,
        StoreSettings {
            sync: false,
            ..StoreSettings::default()
        },
        io.clone(),
    );
    let slots = ChunkSlots {
        store: Arc::new(store),
        codec,
        generator: Arc::new(Blank(info.clone())),
        light: Arc::new(NoLight),
        executor: Arc::new(InlineExecutor),
    };
    let mut chunks = Chunks::new(info, ChunkSettings::default(), slots);
    let ticket = chunks.add_ticket(pos, FULL_LEVEL);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !chunks.blocked_by_refusal(pos) {
        assert!(Instant::now() < deadline, "the old chunk was not refused");
        chunks.tick();
        std::thread::sleep(Duration::from_millis(1));
    }
    // A neighbouring ticket needs the refused chunk. An independent one must still finish.
    let neighbour = ChunkPos::new(1, 0);
    let far = ChunkPos::new(40, 0);
    let nearby_ticket = chunks.add_ticket(neighbour, FULL_LEVEL);
    let far_ticket = chunks.add_ticket(far, FULL_LEVEL);
    loop {
        chunks.prepare_tick();
        if chunks.pending_full() == 0 {
            break;
        }
        assert!(Instant::now() < deadline, "saved tickets stalled");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(chunks.blocked_by_refusal(neighbour));
    assert!(!chunks.blocked_by_refusal(far));
    assert!(chunks.is_loaded_full(far));
    assert!(!chunks.is_loaded_full(neighbour));
    // A refused load has no work left. It must not drain unrelated generation
    // queued for the next tick, even when a dependency is the refused chunk.
    let unrelated = ChunkPos::new(80, 0);
    let queued = chunks.add_ticket_deferred(unrelated, FULL_LEVEL);
    assert_eq!(chunks.load_batch_now(&[pos, neighbour, far], 3), 0);
    let drained_batch = chunks.is_loaded_full(unrelated);
    chunks.remove_ticket(queued);
    let other = ChunkPos::new(120, 0);
    let queued = chunks.add_ticket_deferred(other, FULL_LEVEL);
    chunks.load_now(neighbour);
    let drained_single = chunks.is_loaded_full(other);
    chunks.remove_ticket(queued);
    assert_eq!(
        (drained_batch, drained_single),
        (false, false),
        "unrelated work drained"
    );
    chunks.purge_stale_tickets();
    chunks.purge_stale_tickets();
    chunks.remove_ticket(nearby_ticket);
    chunks.remove_ticket(far_ticket);
    for _ in 0..50 {
        chunks.tick();
    }
    // It takes no step: not generated, not full.
    let status = chunks.system.as_ref().and_then(|s| s.status(pos));
    assert_eq!(status, Some(ChunkStatus::Empty));
    assert!(!chunks.is_loaded_full(pos));

    // Even marked changed, neither a save round nor its unload writes it.
    let holder = chunks
        .system
        .as_mut()
        .and_then(|s| s.protos.get_mut(&pos))
        .expect("holder");
    holder.saved.dirty = true;
    holder.saved.entities_dirty = true;
    holder.saved.poi_dirty = true;
    chunks.changed.push(pos);
    chunks.save_all(true);
    chunks.remove_ticket(ticket);
    let deadline = Instant::now() + Duration::from_secs(20);
    while chunks
        .system
        .as_ref()
        .is_some_and(|s| s.protos.contains_key(&pos))
    {
        assert!(
            Instant::now() < deadline,
            "the refused chunk did not unload"
        );
        chunks.tick();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!chunks.blocked_by_refusal(pos));
    chunks.save_all(true);
    drop(chunks);
    io.shutdown();

    // The chunks around it were generated and saved; its own record is the same.
    let region = RegionFile::open(&file, false).expect("open").expect("file");
    assert_eq!(region.read_record(pos).expect("record"), Some(record));
    assert!(
        !dir.join("unreadable").exists(),
        "a refused record is no unreadable one"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
