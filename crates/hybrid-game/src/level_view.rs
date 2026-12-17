//! The pure read view of a level.
//!
//! A [`Level`](crate::state::level::Level) has two read paths:
//!
//! - The tick view, [`Level::block`](crate::state::level::Level::block) and the other `&Level` reads: the
//!   world thread's `getBlockState`. It keeps the `unknown` ticket of a synchronously loaded
//!   chunk alive, a side effect that does not depend on the order of the reads.
//! - The read view, [`LevelView`]: reads without side effects, as Vanilla's collision
//!   (`getChunkForCollisions`) and path finding (`PathNavigationRegion`, `getChunkNow`) read.
//!   It is `Copy + Send + Sync`, so phases that only read the world can run on other threads
//!   while the world thread does not write.
//!
//! Code that only reads blocks and models a Vanilla read without tickets takes a
//! [`LevelView`] (or `&dyn` [`Blocks`]), never `&Level`.

use crate::actions::{BlockActions, Game};
use crate::physics::Stamp;
use crate::state::{Level, level::fluid_shapes::FluidShapes};
use hybrid_data::block::CollisionGrid;

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_data::block::BlockState;
use hybrid_data::fluid::FluidState;
use hybrid_world::chunks::ChunkView;

use crate::block_types as block;
use crate::physics::Blocks;
use crate::state::level::border::WorldBorder;
use crate::state::survival::blocks::BlockAccess;

/// A pure, read-only view of a level's blocks and world border.
#[derive(Clone, Copy, Debug)]
pub struct LevelView<'a> {
    chunks: ChunkView<'a>,
    border: &'a WorldBorder,
    block_entities: &'a crate::state::level::block_entity::BlockEntities,
    fluid_shapes: &'a crate::state::level::fluid_shapes::FluidShapes,
    min_y: i32,
    max_y: i32,
}

const _: () = {
    const fn shareable<T: Send + Sync + Copy>() {}
    shareable::<LevelView<'static>>();
};

impl<'a> LevelView<'a> {
    pub(crate) fn new(
        chunks: ChunkView<'a>,
        border: &'a WorldBorder,
        block_entities: &'a crate::state::level::block_entity::BlockEntities,
        fluid_shapes: &'a crate::state::level::fluid_shapes::FluidShapes,
        min_y: i32,
        max_y: i32,
    ) -> LevelView<'a> {
        LevelView {
            chunks,
            border,
            block_entities,
            fluid_shapes,
            min_y,
            max_y,
        }
    }

    /// The block at `pos` like [`Level::block`](crate::state::level::Level::block): void air below and above
    /// the world, air in chunks that are not live.
    #[inline]
    pub fn block(&self, pos: BlockPos) -> BlockState {
        match self.chunks.block(pos) {
            Some(state) => BlockState(state),
            None if pos.y >= self.min_y && pos.y <= self.max_y => BlockState::AIR,
            None => block::VOID_AIR,
        }
    }

    /// `getFluidState(pos)`.
    #[inline]
    pub fn fluid(&self, pos: BlockPos) -> FluidState {
        self.block(pos).fluid_state()
    }

    /// The chunks.
    #[inline]
    pub fn chunks(&self) -> ChunkView<'a> {
        self.chunks
    }

    /// The world border.
    #[inline]
    pub fn border(&self) -> &'a WorldBorder {
        self.border
    }
}

impl Blocks for LevelView<'_> {
    #[inline]
    fn state(&self, pos: BlockPos) -> BlockState {
        self.block(pos)
    }

    fn states_in(&self, min: BlockPos, max: BlockPos, out: &mut [BlockState]) {
        let mut slots = out.iter_mut();
        let mut y = min.y;
        self.chunks.blocks_in(min, max, |state| {
            if let Some(slot) = slots.next() {
                *slot = match state {
                    Some(state) => BlockState(state),
                    None if y >= self.min_y && y <= self.max_y => BlockState::AIR,
                    None => block::VOID_AIR,
                };
            }
            y = if y == max.y { min.y } else { y + 1 };
        });
    }

    #[inline]
    fn border(&self) -> Option<&WorldBorder> {
        Some(self.border)
    }

    #[inline]
    fn fluid_shapes(&self) -> Option<&crate::state::level::fluid_shapes::FluidShapes> {
        Some(self.fluid_shapes)
    }

    fn moving_piston_boxes(
        &self,
        pos: BlockPos,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static hybrid_data::block::CollisionGrid> {
        Game::collision_boxes_at(self.block_entities, pos, || self.state(pos), out)
    }

    #[inline]
    fn plain_collision(&self, x: i32, y: i32, z: i32) -> bool {
        // Outside full chunks and the build height every read is (void) air.
        self.chunks
            .section_summary(ChunkPos::new(x, z), y)
            .is_none_or(|summary| summary.special_collision == 0)
    }

    #[inline]
    fn read_epoch(&self) -> Option<(u64, u64)> {
        Some(self.chunks.read_key())
    }

    fn section_may_contain(
        &self,
        x: i32,
        y: i32,
        z: i32,
        test: &dyn Fn(BlockState) -> bool,
    ) -> bool {
        // Outside full chunks and the build height every read is (void) air.
        self.chunks
            .section_may_contain(ChunkPos::new(x, z), y, |s| test(BlockState(s)))
            .unwrap_or_else(|| test(BlockState::AIR) || test(block::VOID_AIR))
    }
}

impl BlockAccess for LevelView<'_> {
    #[inline]
    fn block_state(&self, pos: BlockPos) -> Option<BlockState> {
        self.chunks.block(pos).map(BlockState)
    }

    #[inline]
    fn stamp(&self) -> Option<u64> {
        Some(self.chunks.change_epoch())
    }

    fn moving_piston_boxes(
        &self,
        pos: BlockPos,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static hybrid_data::block::CollisionGrid> {
        Game::collision_boxes_at(
            self.block_entities,
            pos,
            || self.block_state(pos).unwrap_or(BlockState::AIR),
            out,
        )
    }
}

impl Blocks for Level {
    #[inline]
    fn state(&self, pos: BlockPos) -> BlockState {
        self.block(pos)
    }

    fn states_in(&self, min: BlockPos, max: BlockPos, out: &mut [BlockState]) {
        let mut slots = out.iter_mut();
        let mut y = min.y;
        self.chunks.blocks_in(min, max, |state| {
            if let Some(slot) = slots.next() {
                *slot = match state {
                    Some(state) => BlockState(state),
                    None if self.in_height(y) => BlockState::AIR,
                    None => crate::block_types::VOID_AIR,
                };
            }
            y = if y == max.y { min.y } else { y + 1 };
        });
    }

    #[inline]
    fn border(&self) -> Option<&WorldBorder> {
        Some(&self.border)
    }

    #[inline]
    fn fluid_shapes(&self) -> Option<&FluidShapes> {
        Some(self.fluid_shapes())
    }

    fn moving_piston_boxes(
        &self,
        pos: BlockPos,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static CollisionGrid> {
        Game::collision_boxes_at(&self.block_entities, pos, || self.block(pos), out)
    }

    /// Moving pistons and shulker box lids change their boxes without a block change: none
    /// while a piston moves; a moved lid gives a new stamp.
    fn stamp(&self) -> Option<Stamp> {
        (!self.block_entities.has_moving_pistons()).then(|| {
            let epoch = self.chunks.change_epoch();
            Stamp::new(
                epoch.wrapping_add(self.block_entities.lid_epoch()),
                Some(&self.border),
            )
        })
    }
}
