//! The tick time of block entities, scheduled block and fluid ticks, block events and random
//! ticks by kind and chunk, and of the natural spawn attempts by category, taken only while the
//! server measures (`/hybrid lag`, `/hybrid profile`).
//!
//! The tick loops are generic over a [`Timer`]: without a measurement they run with
//! [`Untimed`], whose calls compile to nothing, so the loops cost the same as without timing.

use hybrid_platform::time::{Duration, Instant};

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos};

/// What a timed block cost belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockCost {
    /// A block entity's tick (hoppers, furnaces, spawners), by `minecraft:block_entity_type`
    /// id.
    BlockEntity(u16),
    /// A scheduled block tick (repeaters, observers, command blocks), by block id.
    BlockTick(u16),
    /// A scheduled fluid tick, by `minecraft:fluid` id.
    FluidTick(u16),
    /// A block event (pistons, note blocks, chests), by block id.
    BlockEvent(u16),
    /// The random tick of a block and its fluid (crops, grass, leaves, lava), by block id.
    RandomTick(u16),
    /// The precipitation check of a chunk's random ticks (snow, ice, cauldrons).
    Precipitation,
}

/// The measured block costs: time and count by kind and chunk.
#[derive(Debug, Default)]
pub struct BlockTimings {
    /// Time and count by kind and chunk.
    pub costs: FxHashMap<(BlockCost, ChunkPos), (Duration, u64)>,
    /// Time and count of the natural spawn attempts by category, in
    /// [`Category::ALL`](crate::mob::spawn::Category::ALL) order. In tile mode the attempts
    /// run in parallel: their times are summed over the threads.
    pub spawning: [(Duration, u64); 7],
}

/// Times the blocks of a tick loop.
pub(crate) trait Timer {
    /// What a start leaves for [`Timer::record`].
    type Mark: Copy;
    /// A timed block starts.
    fn start(&self) -> Self::Mark;
    /// The block at `pos` that started at `mark` ended; `cost` names it (only asked when timed).
    fn record(&mut self, pos: BlockPos, mark: Self::Mark, cost: impl FnOnce() -> BlockCost);
}

/// No measurement runs: nothing is timed.
pub(crate) struct Untimed;

impl Timer for Untimed {
    type Mark = ();

    #[inline]
    fn start(&self) {}

    #[inline]
    fn record(&mut self, _: BlockPos, (): (), _: impl FnOnce() -> BlockCost) {}
}

impl Timer for BlockTimings {
    type Mark = Instant;

    fn start(&self) -> Instant {
        hybrid_platform::time::now()
    }

    fn record(&mut self, pos: BlockPos, mark: Instant, cost: impl FnOnce() -> BlockCost) {
        let spent = mark.elapsed();
        let slot = self.costs.entry((cost(), pos.chunk())).or_default();
        slot.0 += spent;
        slot.1 += 1;
    }
}
