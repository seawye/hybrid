//! What the block entity pass knows about the chunk of the ticker it looks at.
//!
//! Most loaded tickers do not run in a tick: their chunk does not block tick (players moved on
//! and it is not unloaded yet). The tickers of a chunk lie next to each other in the list (a
//! chunk's block entities join it together when it loads), so the pass asks once per run of
//! tickers in one chunk whether the chunk ticks (nine chunk lookups) and whether it holds block
//! entities at all, instead of once per ticker; tickers of a chunk that does not tick then cost
//! no lookup at all.

use hybrid_base::ChunkPos;

use crate::state::Level;

/// The chunk of a ticker, for the pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Chunk {
    /// The chunk has no block entities: every slot of its tickers is dead. A slot never comes
    /// back to life (a new block entity gets a new slot), so this holds for the whole pass.
    Gone,
    /// The chunk has block entities but does not block tick: its tickers stay and do not run.
    Idle,
    /// The chunk block ticks: its tickers are checked one by one.
    Ticks,
}

/// [`Chunk`] of the chunk asked last, while
/// [`Chunks::ticking_epoch`](hybrid_world::chunks::Chunks::ticking_epoch) stands still: an
/// earlier ticker of the pass that loads a chunk or changes tickets moves it.
pub(super) struct ChunkMemo {
    chunk: ChunkPos,
    epoch: u64,
    state: Chunk,
}

impl Default for ChunkMemo {
    fn default() -> Self {
        // The epoch only counts up from 0, so the first question always asks the level.
        ChunkMemo {
            chunk: ChunkPos::new(0, 0),
            epoch: u64::MAX,
            state: Chunk::Gone,
        }
    }
}

impl ChunkMemo {
    /// [`Chunk`] of `chunk` now.
    #[inline]
    pub(super) fn of(&mut self, level: &Level, chunk: ChunkPos) -> Chunk {
        let epoch = level.chunks.ticking_epoch();
        if self.chunk != chunk || self.epoch != epoch {
            *self = ChunkMemo {
                chunk,
                epoch,
                state: state(level, chunk),
            };
        }
        // `Gone` holds for the pass; otherwise whether the chunk ticks may only change with the
        // epoch.
        debug_assert!(
            self.state == Chunk::Gone
                || (self.state == Chunk::Ticks) == level.is_block_ticking(chunk),
            "{chunk:?} changed its ticking without the ticking epoch moving"
        );
        self.state
    }
}

fn state(level: &Level, chunk: ChunkPos) -> Chunk {
    if !level.block_entities.chunks.contains_key(&chunk) {
        Chunk::Gone
    } else if level.is_block_ticking(chunk) {
        Chunk::Ticks
    } else {
        Chunk::Idle
    }
}

#[cfg(test)]
mod tests;
