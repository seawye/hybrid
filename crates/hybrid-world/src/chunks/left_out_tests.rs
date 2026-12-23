//! A chunk no record can be made of stays in memory; every other chunk is saved without it.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hybrid_base::ChunkPos;
use hybrid_chunk::ProtoChunk;
use hybrid_chunk::slots::{ChunkCodec, ChunkStatus, Decoded, RecordMeta, WorldInfo};
use hybrid_storage::region::RegionFile;
use hybrid_storage::{AnvilCodec, Compression, IoPool, RegionStore, StoreSettings, WorldFormat};

use super::step_tests::{Blank, NoLight};
use crate::chunks::{ChunkSettings, ChunkSlots, Chunks, FULL_LEVEL, InlineExecutor, SaveFence};

const BAD: ChunkPos = ChunkPos::new(0, 0);
const GOOD: ChunkPos = ChunkPos::new(1, 0);

/// Panics at the chunk `BAD` while `broken`.
struct Breaking {
    inner: AnvilCodec,
    broken: AtomicBool,
}

impl ChunkCodec for Breaking {
    fn decode(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<ProtoChunk>> {
        self.inner.decode(pos, meta, bytes)
    }

    fn stored_status(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<ChunkStatus> {
        self.inner.stored_status(pos, meta, bytes)
    }

    fn encode(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        assert!(
            chunk.pos != BAD || !self.broken.load(Ordering::Relaxed),
            "broken on purpose"
        );
        self.inner.encode(chunk)
    }

    fn decode_entities(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<Vec<Arc<[u8]>>>> {
        self.inner.decode_entities(pos, meta, bytes)
    }

    fn encode_entities(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.inner.encode_entities(chunk)
    }

    fn decode_poi(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<Option<Arc<[u8]>>>> {
        self.inner.decode_poi(pos, meta, bytes)
    }

    fn encode_poi(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.inner.encode_poi(chunk)
    }
}

#[test]
fn a_chunk_that_cannot_be_encoded_leaves_the_others_saved() {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let dir = std::env::temp_dir().join(format!("hybrid-left-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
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
    let codec = Arc::new(Breaking {
        inner: AnvilCodec::new(&info, Compression::Deflate),
        broken: true.into(),
    });
    let io = IoPool::new(1).expect("io pool");
    let store = RegionStore::new(
        dir.clone(),
        WorldFormat::Anvil,
        StoreSettings::default(),
        io.clone(),
    );
    let slots = ChunkSlots {
        store: Arc::new(store),
        codec: codec.clone(),
        generator: Arc::new(Blank(info.clone())),
        light: Arc::new(NoLight),
        executor: Arc::new(InlineExecutor),
    };
    let mut chunks = Chunks::new(info, ChunkSettings::default(), slots);
    let fence = Arc::new(SaveFence::default());
    chunks.share_save_fence(Arc::clone(&fence));
    for pos in [BAD, GOOD] {
        chunks.add_ticket(pos, FULL_LEVEL);
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while !(chunks.is_loaded_full(BAD) && chunks.is_loaded_full(GOOD)) {
        assert!(Instant::now() < deadline, "the chunks did not load");
        chunks.tick();
        std::thread::sleep(Duration::from_millis(1));
    }
    let stored = |pos: ChunkPos| {
        let region = RegionFile::open(&dir.join("region/r.0.0.mca"), false);
        region
            .expect("open")
            .and_then(|region| region.read_record(pos).expect("record"))
            .is_some()
    };

    // Twice: it is tried again with every save and never holds the save up.
    for _ in 0..2 {
        chunks.save_all(true);
        assert!(!stored(BAD));
        assert!(stored(GOOD));
        assert!(chunks.left_out().contains_key(&BAD));
        assert!(!chunks.saves_under_way());
        assert!(chunks.outstanding_writes(), "an unload would lose it");
    }
    let told = fence.take_left_out();
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].0.as_str(), told[0].1), ("minecraft:overworld", 1));
    assert_eq!(fence.take_left_out().len(), 0, "told once");

    codec.broken.store(false, Ordering::Relaxed);
    chunks.save_all(true);
    assert!(stored(BAD));
    assert!(!chunks.outstanding_writes());
    assert_eq!(fence.take_left_out()[0].1, 0);
    drop(chunks);
    io.shutdown();
    std::fs::remove_dir_all(&dir).expect("remove");
}
