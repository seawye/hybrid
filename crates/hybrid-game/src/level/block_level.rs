//! The level as the block rules see it ([`BlockLevel`]).

use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;
use hybrid_block::BlockLevel;
use hybrid_data::block::{BlockId, BlockState};

use super::Level;
use crate::block;

impl BlockLevel for Level {
    #[inline]
    fn block(&self, pos: BlockPos) -> BlockState {
        Level::block(self, pos)
    }

    /// While reads are pure, a read only stamps its chunk ([`Chunks::note_reads`]).
    fn skip_neighbour_reads(&self, pos: BlockPos) -> bool {
        if !self.chunks.reads_are_pure() {
            return false;
        }
        let neighbours = hybrid_base::Direction::ALL.map(|direction| pos.relative(direction));
        self.chunks.note_reads(
            neighbours.into_iter().filter(|p| self.in_height(p.y)),
            false,
        );
        true
    }

    fn moving_piston_boxes(&self, pos: BlockPos, out: &mut Vec<[f64; 6]>) {
        block::piston::collision_boxes_at(&self.block_entities, pos, || self.block(pos), out);
    }

    fn min_y(&self) -> i32 {
        Level::min_y(self)
    }

    fn raw_brightness(&self, pos: BlockPos) -> i32 {
        Level::raw_brightness(self, pos)
    }

    fn random_int(&mut self, bound: i32) -> i32 {
        self.random.next_int_bounded(bound)
    }

    fn schedule_block_tick(&mut self, pos: BlockPos, block: BlockId, delay: i32) {
        Level::schedule_block_tick(self, pos, block, delay);
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, fluid: u16) {
        let delay = block::fluid::tick_delay(self, fluid);
        Level::schedule_fluid_tick(self, pos, fluid, delay);
    }

    fn has_block_tick(&self, pos: BlockPos, block: BlockId) -> bool {
        self.chunks.has_block_tick(pos, block.0)
    }

    fn comparator_output(&self, pos: BlockPos) -> i32 {
        Level::comparator_output(self, pos)
    }
}
