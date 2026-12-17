//! A synchronous load whose job never reports back fails with an error after the stall limit
//! instead of blocking its thread until the watchdog ends the server.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{
    ChunkStore, CompletionTarget, NullCodec, Priority, StoreOp, Token, WorldInfo,
};

use super::step_tests::{Blank, NoLight};
use crate::chunks::{ChunkSettings, ChunkSlots, Chunks, InlineExecutor};

/// A store that keeps every read and never answers it (a lost job).
#[derive(Default)]
struct Silent(Mutex<Vec<CompletionTarget>>);

impl ChunkStore for Silent {
    fn submit(&self, _: Token, _: Vec<StoreOp>, _: Priority, to: CompletionTarget) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(to);
    }

    fn cancel(&self, _: Token) {}
}

#[test]
fn a_load_without_progress_gives_up_instead_of_hanging() {
    let (tx, rx) = mpsc::channel();
    let spawned = hybrid_platform::thread::named("stalled load".to_owned()).spawn(move || {
        hybrid_chunk::facts::install_vanilla(&[], &[], 1);
        let info = WorldInfo {
            dimension: "minecraft:overworld".to_owned(),
            dir: std::env::temp_dir(),
            min_y: 0,
            height: 16,
            seed: 0,
            has_sky_light: true,
            biomes: Arc::from(["minecraft:plains".to_owned()]),
            default_biome: 0,
            air: 0,
        };
        let slots = ChunkSlots {
            store: Arc::new(Silent::default()),
            codec: Arc::new(NullCodec),
            generator: Arc::new(Blank(info.clone())),
            light: Arc::new(NoLight),
            executor: Arc::new(InlineExecutor),
        };
        let mut chunks = Chunks::new(info, ChunkSettings::default(), slots);
        chunks.stall_limit = Duration::from_millis(200);
        let pos = ChunkPos::new(0, 0);
        chunks.load_now(pos);
        let _ = tx.send(chunks.is_loaded_full(pos));
    });
    assert!(spawned.is_ok());
    let loaded = rx
        .recv_timeout(Duration::from_secs(30))
        .expect("the load hung on a job that never reports back");
    assert!(!loaded);
}
