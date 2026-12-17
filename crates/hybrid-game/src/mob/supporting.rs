//! `Entity.mainSupportingBlockPos`: the block an entity on the ground stands on, kept from
//! move to move (`checkSupportingBlock`), and the blocks below it that `getOnPos` derives
//! from it.

use hybrid_base::math::floor;
use hybrid_base::{Aabb, BlockPos, Vec3};

use super::physics::{Blocks, supporting_block};

pub use crate::state::motion::SupportingBlock;

impl SupportingBlock {
    /// `checkSupportingBlock(onGround, movement)` of an entity with the box `aabb` at `at`:
    /// on the ground the block below the box, else (unless the last check found none either)
    /// the block below the box shifted back by the horizontal `movement`, so an entity that
    /// just stepped over an edge still stands on the block it left.
    pub fn check(
        &mut self,
        blocks: &dyn Blocks,
        on_ground: bool,
        aabb: &Aabb,
        at: Vec3,
        movement: Option<Vec3>,
    ) {
        if !on_ground {
            self.no_blocks = false;
            self.pos = None;
            return;
        }
        let test = Aabb::new(
            aabb.min_x,
            aabb.min_y - 1.0e-6,
            aabb.min_z,
            aabb.max_x,
            aabb.min_y,
            aabb.max_z,
        );
        let mut found = supporting_block(blocks, &test, at, aabb.min_y);
        if found.is_some() || self.no_blocks {
            self.pos = found;
        } else if let Some(m) = movement {
            found = supporting_block(blocks, &test.offset(-m.x, 0.0, -m.z), at, aabb.min_y);
            self.pos = found;
        }
        self.no_blocks = found.is_none();
    }

    /// `getOnPos(offset)` of an entity at `pos`: see [`on_pos`].
    pub fn on_pos(&self, blocks: &dyn Blocks, pos: Vec3, offset: f32) -> BlockPos {
        on_pos(blocks, pos, self.pos, offset)
    }
}

/// `Entity.getOnPos(offset)`: with a supporting block its column at `offset` below the feet
/// (the supporting block itself under fences, walls and fence gates), else the block at
/// `offset` below the position.
pub fn on_pos(
    blocks: &dyn Blocks,
    pos: Vec3,
    supporting: Option<BlockPos>,
    offset: f32,
) -> BlockPos {
    let y = floor(pos.y - f64::from(offset));
    let Some(s) = supporting else {
        return BlockPos::new(floor(pos.x), y, floor(pos.z));
    };
    if offset <= 1.0e-5 {
        return s;
    }
    let state = blocks.state(s);
    let tags = crate::block::block_tags();
    let keeps = (f64::from(offset) <= 0.5 && tags.fences.contains(state))
        || tags.walls.contains(state)
        || hybrid_block::class_of_block(state.block()) == hybrid_block::Class::FenceGate;
    if keeps { s } else { BlockPos::new(s.x, y, s.z) }
}
