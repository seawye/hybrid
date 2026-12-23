//! Shared helpers of the placement rules: directions and axes, fluids, face sturdiness (`SupportType`) and shape faces.

use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::property::WATERLOGGED;
use hybrid_data::block::{BlockId, BlockKind, BlockState, ids};

use super::tags;
use super::{BlockReader, PlaceContext};

pub use hybrid_block::{
    Axis, DirExt, HORIZONTAL, StateExt, SupportType as Support, UPDATE_SHAPE_ORDER,
    direction_property, face_covers, face_full, from_axis, from_y_rot, rotation_segment,
    rotation_segment_dir, wall_side_property, wire_side_property,
};

/// `level.getBlockState(pos).isFaceSturdy(level, pos, direction, support)`.
#[inline]
pub fn sturdy(
    level: &dyn BlockReader,
    pos: BlockPos,
    direction: Direction,
    support: Support,
) -> bool {
    level.state(pos).sturdy(direction, support)
}

/// `Block.canSupportRigidBlock(level, below)`.
#[inline]
pub fn can_support_rigid_block(level: &dyn BlockReader, below: BlockPos) -> bool {
    sturdy(level, below, Direction::Up, Support::Rigid)
}

/// `Block.canSupportCenter(level, belowPos, direction)`.
pub fn can_support_center(
    data: Option<&hybrid_gamedata::GameData>,
    level: &dyn BlockReader,
    pos: BlockPos,
    direction: Direction,
) -> bool {
    let state = level.state(pos);
    if direction == Direction::Down && tags::UNSTABLE_BOTTOM_CENTER.has(data, state) {
        return false;
    }
    state.sturdy(direction, Support::Center)
}

/// `Block.isExceptionForConnection`.
pub fn is_exception_for_connection(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
) -> bool {
    let block = state.block();
    matches!(
        state.kind(),
        BlockKind::LeavesBlock
            | BlockKind::MangroveLeavesBlock
            | BlockKind::TintedParticleLeavesBlock
            | BlockKind::UntintedParticleLeavesBlock
    ) || block == ids::BARRIER
        || block == ids::CARVED_PUMPKIN
        || block == ids::JACK_O_LANTERN
        || block == ids::MELON
        || block == ids::PUMPKIN
        || tags::SHULKER_BOXES.contains(data, block)
}

/// Fluid registry ids (`minecraft:fluid`).
pub mod fluid {
    pub const WATER: u16 = 1;
    pub const LAVA: u16 = 2;
}

/// `getFluidState(pos).isSourceOfType(Fluids.WATER)` (also in waterlogged blocks).
#[inline]
pub fn is_water_source(level: &dyn BlockReader, pos: BlockPos) -> bool {
    level.state(pos).fluid_state().is_source_of(fluid::WATER)
}

/// `getFluidState(pos).is(FluidTags.WATER)` (source or flowing).
#[inline]
pub fn is_water(level: &dyn BlockReader, pos: BlockPos) -> bool {
    fluid_is_water(level.state(pos))
}

/// `state.getFluidState().is(FluidTags.WATER)`.
#[inline]
pub fn fluid_is_water(state: BlockState) -> bool {
    matches!(state.fluid_state().info().fluid, fluid::WATER)
}

/// `state.getFluidState().is(tag)` of a fluid tag that holds water in Vanilla's data pack (used
/// without data packs).
pub fn fluid_in_tag(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    tag: hybrid_data::tags::FluidTag,
) -> bool {
    let fluid = state.fluid_state().info().fluid;
    match data {
        Some(d) => d
            .registry_tags
            .get(hybrid_data::names::registry::FLUID)
            .and_then(|tags| tags.get(tag.name()))
            .is_some_and(|entries| entries.contains(&u32::from(fluid))),
        None => fluid == self::fluid::WATER,
    }
}

/// `state.getFluidState().isSourceOfType(tag)`, see [`fluid_in_tag`].
pub fn fluid_source_in_tag(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    tag: hybrid_data::tags::FluidTag,
) -> bool {
    state.fluid_state().info().source && fluid_in_tag(data, state, tag)
}

/// `state.getFluidState().is(FluidTags.LAVA)`.
#[inline]
pub fn fluid_is_lava(state: BlockState) -> bool {
    matches!(state.fluid_state().info().fluid, fluid::LAVA)
}

/// `getFluidState().getAmount()`.
#[inline]
pub fn fluid_amount(state: BlockState) -> i32 {
    i32::from(state.fluid_state().info().amount)
}

/// Sets `waterlogged` from a water source at the placement position, the common
/// `getStateForPlacement` idiom. States without the property are returned unchanged.
#[inline]
pub fn waterlogged(state: BlockState, ctx: &PlaceContext, level: &dyn BlockReader) -> BlockState {
    if state.has_property(WATERLOGGED) {
        state.set(WATERLOGGED, is_water_source(level, ctx.pos))
    } else {
        state
    }
}

/// `Block.defaultBlockState()` with [`waterlogged`] applied.
#[inline]
pub fn default_placement(
    block: BlockId,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> BlockState {
    waterlogged(block.default_state(), ctx, level)
}

/// `BlockBehaviour.canBeReplaced(state, context)`: the replaceable flag, unless the held item is
/// this block's own item.
#[inline]
pub fn default_can_be_replaced(state: BlockState, ctx: &PlaceContext) -> bool {
    state.replaceable() && state.block().info().item != ctx.item.0
}

/// Whether the held item is `block`'s item (`context.getItemInHand().is(block.asItem())`).
#[inline]
pub fn holds_item_of(ctx: &PlaceContext, block: BlockId) -> bool {
    block.info().item == ctx.item.0
}

/// Whether `pos` is inside the build height.
#[inline]
pub fn in_build_height(level: &dyn BlockReader, pos: BlockPos) -> bool {
    pos.y >= level.min_y() && pos.y < level.max_y()
}

#[inline]
pub fn above(pos: BlockPos) -> BlockPos {
    pos.relative(Direction::Up)
}

#[inline]
pub fn below(pos: BlockPos) -> BlockPos {
    pos.relative(Direction::Down)
}
