//! The generation region as the level of the shared block behaviour ([`hybrid_block`]).

use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;
use hybrid_block::BlockLevel;
use hybrid_data::block::{BlockId, BlockState};

use crate::feature::region::WorldGenRegion;

#[cfg(test)]
mod tests;

impl BlockLevel for WorldGenRegion<'_> {
    #[inline]
    fn block(&self, pos: BlockPos) -> BlockState {
        WorldGenRegion::block(self, pos)
    }

    /// Chunks in the features stage are not lit yet: the block light engine has no data (0) and
    /// the sky light engine reports full light (15) for columns it has not seen. Dimensions
    /// without sky light have no sky engine (0).
    fn raw_brightness(&self, _pos: BlockPos) -> i32 {
        if self.has_sky_light() { 15 } else { 0 }
    }

    fn random_int(&mut self, bound: i32) -> i32 {
        self.random().next_int_bounded(bound)
    }

    /// Generation ticks are stored with delay 0 (`WorldGenTickAccess`); a live world gets the
    /// delay.
    fn schedule_block_tick(&mut self, pos: BlockPos, block: BlockId, delay: i32) {
        if let Some(live) = self.live_level() {
            return live.schedule_block_tick(pos, block, delay);
        }
        WorldGenRegion::schedule_block_tick(self, pos, block);
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, fluid: u16) {
        if let Some(live) = self.live_level() {
            // `Fluid.getTickDelay` of the overworld: water 5, lava 30.
            let delay = if matches!(fluid, 3 | 4) { 30 } else { 5 };
            return live.schedule_fluid_tick(pos, fluid, delay);
        }
        WorldGenRegion::schedule_fluid_tick(self, pos, fluid);
    }

    fn has_block_tick(&self, pos: BlockPos, block: BlockId) -> bool {
        self.chunk(pos).block_ticks().has(block, pos)
    }

    /// From the block entity data.
    fn comparator_output(&self, pos: BlockPos) -> i32 {
        match self
            .chunk(pos)
            .block_entity(pos)
            .and_then(|tag| tag.get("OutputSignal"))
        {
            Some(hybrid_nbt::Tag::Int(value)) => *value,
            _ => 0,
        }
    }
}
