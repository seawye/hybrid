//! The synchronous chunk loads of a level (`getChunk(x, z, FULL, true)`).

use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_world::chunks::{Chunks, LoadWait};

use super::Level;
use crate::hooks::GameHooks;

/// A level whose synchronous load waits for chunk jobs: the plugin code in them
/// ([`GameHooks::while_loading`]) sees the level as far as it is loaded.
struct Loading<'a> {
    level: &'a mut Level,
    hooks: Arc<dyn GameHooks + Send>,
}

impl LoadWait for Loading<'_> {
    fn chunks(&mut self) -> &mut Chunks {
        &mut self.level.chunks
    }

    fn lend(&mut self, run: &mut dyn FnMut()) {
        // A chunk that became live during the load is read with its block entities.
        self.level.prepare_promoted();
        self.hooks.while_loading(self.level, run);
    }
}

impl Level {
    /// [`Chunks::load_now`]; with plugins the level answers the plugin code in the chunk jobs
    /// it waits for.
    #[inline]
    pub(super) fn load_now(&mut self, chunk: ChunkPos) -> bool {
        !self.chunks.read_loaded(chunk) && self.load_waiting(chunk)
    }

    #[cold]
    fn load_waiting(&mut self, chunk: ChunkPos) -> bool {
        match self.hooks.clone() {
            Some(hooks) => {
                hybrid_world::chunks::load_now(&mut Loading { level: self, hooks }, chunk)
            }
            None => self.chunks.load_now(chunk),
        }
    }

    /// Makes the chunks that became live readable; their `CHUNK_LOAD` comes with the next
    /// [`Level::finish_promotions`].
    pub(super) fn prepare_promoted(&mut self) {
        let mut prepared = std::mem::take(&mut self.prepared_chunks);
        self.activate_promoted(&mut prepared);
        self.prepared_chunks = prepared;
    }
}
