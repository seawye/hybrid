//! `simple_block` with the special placements it delegates to: `DoublePlantBlock.placeAt` and
//! `MossyCarpetBlock.placeAt`.

use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;
use hybrid_data::block::property::{BOTTOM, DOUBLE_BLOCK_HALF, WATERLOGGED};
use hybrid_data::block::values::DoubleBlockHalf;
use hybrid_data::block::{BlockId, BlockState, ids};
use serde_json::Value;

use super::multiface::can_attach_at;
use super::util::{HORIZONTAL, is_water};
use crate::Error;
use crate::feature::region::WorldGenRegion;
use crate::feature::{
    BlockStateProvider, FeatureContext, FeatureParser, FeatureType, bool_or, field,
};
use hybrid_block::wall_side_property;
use hybrid_block::{can_be_replaced, can_survive};
use hybrid_data::block::values::WallSide;

/// `simple_block`: one block from a provider if it can survive; double plants get both halves,
/// pale moss carpets their side growth.
#[derive(Debug)]
pub struct SimpleBlockFeature {
    to_place: BlockStateProvider,
    schedule_tick: bool,
}

impl FeatureType for SimpleBlockFeature {
    fn parse(json: &Value, parser: &mut FeatureParser<'_>) -> Result<Self, Error> {
        Ok(Self {
            to_place: parser.state_provider(field(json, "to_place")?)?,
            schedule_tick: bool_or(json, "schedule_tick", false),
        })
    }

    fn place(&self, ctx: &mut FeatureContext<'_, '_>, origin: BlockPos) -> bool {
        let Some(state) = self
            .to_place
            .get_optional_state(ctx.level, ctx.random, origin)
        else {
            return false;
        };
        if !can_survive(ctx.level, state, origin) {
            return false;
        }
        // The level and the feature share one random. Neighbour updates (e.g. a
        // displaced berry bush dropping berries) draw before the next placement.
        let swap_random = |ctx: &mut FeatureContext<'_, '_>| {
            if let Some(level) = ctx.level.live_level().and_then(|l| l.shared_random())
                && let Some(random) = ctx.random.legacy_mut()
            {
                std::mem::swap(level, random);
            }
        };
        let block = state.block();
        if is_double_plant(block) {
            let above = ctx.level.block(origin.offset(0, 1, 0));
            if !above.is_air()
                && (state.fluid_state() != above.fluid_state() || !can_be_replaced(above))
            {
                return false;
            }
        }
        swap_random(ctx);
        if is_double_plant(block) {
            place_double_plant(ctx.level, state, origin, 2);
        } else if block == ids::PALE_MOSS_CARPET {
            place_mossy_carpet(ctx.level, origin, 2);
        } else {
            ctx.level.set_block(origin, state, 2);
        }
        swap_random(ctx);
        if self.schedule_tick {
            let placed = ctx.level.block(origin).block();
            ctx.level.schedule_block_tick(origin, placed);
        }
        true
    }
}

/// `block instanceof DoublePlantBlock`: tall flowers and grasses, tall seagrass, small
/// dripleaf and the pitcher plant and crop.
fn is_double_plant(block: BlockId) -> bool {
    matches!(
        block,
        ids::TALL_SEAGRASS
            | ids::SUNFLOWER
            | ids::LILAC
            | ids::ROSE_BUSH
            | ids::PEONY
            | ids::TALL_GRASS
            | ids::LARGE_FERN
            | ids::PITCHER_CROP
            | ids::PITCHER_PLANT
            | ids::SMALL_DRIPLEAF
    )
}

/// `DoublePlantBlock.copyWaterloggedFrom(level, pos, state)`.
fn copy_waterlogged_from(
    level: &WorldGenRegion<'_>,
    pos: BlockPos,
    state: BlockState,
) -> BlockState {
    if state.get(WATERLOGGED).is_some() {
        state.set(WATERLOGGED, is_water(level.fluid(pos)))
    } else {
        state
    }
}

/// `DoublePlantBlock.placeAt(level, state, lowerPos, updateType)`.
pub(crate) fn place_double_plant(
    level: &mut WorldGenRegion<'_>,
    state: BlockState,
    lower: BlockPos,
    update_flags: i32,
) {
    let upper = lower.offset(0, 1, 0);
    let lower_state = copy_waterlogged_from(
        level,
        lower,
        state.set(DOUBLE_BLOCK_HALF, DoubleBlockHalf::Lower),
    );
    level.set_block(lower, lower_state, update_flags);
    let upper_state = copy_waterlogged_from(
        level,
        upper,
        state.set(DOUBLE_BLOCK_HALF, DoubleBlockHalf::Upper),
    );
    level.set_block(upper, upper_state, update_flags);
}

/// `MossyCarpetBlock.BASE` (`bottom`).
fn is_base(state: BlockState) -> bool {
    state.flag(BOTTOM)
}

/// `MossyCarpetBlock.hasFaces`.
fn has_carpet_faces(state: BlockState) -> bool {
    is_base(state)
        || HORIZONTAL
            .iter()
            .any(|&d| state.get(wall_side_property(d)) != Some(WallSide::None))
}

/// `MossyCarpetBlock.getUpdatedState(state, level, pos, createSides)`.
fn updated_carpet_state(
    level: &WorldGenRegion<'_>,
    mut state: BlockState,
    pos: BlockPos,
    create_sides: bool,
) -> BlockState {
    let mut above: Option<BlockState> = None;
    let mut below: Option<BlockState> = None;
    let create_sides = create_sides || is_base(state);
    for direction in HORIZONTAL {
        let property = wall_side_property(direction);
        // `canSupportAtFace`: never for up, which is not horizontal anyway.
        let mut side = if can_attach_at(level, pos, direction) {
            if create_sides {
                WallSide::Low
            } else {
                state.get(property).unwrap_or(WallSide::None)
            }
        } else {
            WallSide::None
        };
        if side == WallSide::Low {
            let above = *above.get_or_insert_with(|| level.block(pos.offset(0, 1, 0)));
            if above.block() == ids::PALE_MOSS_CARPET
                && above.get(property) != Some(WallSide::None)
                && !is_base(above)
            {
                side = WallSide::Tall;
            }
            if !is_base(state) {
                let below = *below.get_or_insert_with(|| level.block(pos.offset(0, -1, 0)));
                if below.block() == ids::PALE_MOSS_CARPET
                    && below.get(property) == Some(WallSide::None)
                {
                    side = WallSide::None;
                }
            }
        }
        state = state.set(property, side);
    }
    state
}

/// `MossyCarpetBlock.createTopperWithSideChance(level, pos, random::nextBoolean)` with the
/// region's own random (`level.getRandom()`).
fn carpet_topper(level: &mut WorldGenRegion<'_>, pos: BlockPos) -> BlockState {
    let above = pos.offset(0, 1, 0);
    let previous = level.block(above);
    let carpet_above = previous.block() == ids::PALE_MOSS_CARPET;
    if (carpet_above && is_base(previous)) || (!carpet_above && !can_be_replaced(previous)) {
        return BlockState::AIR;
    }
    let no_base = ids::PALE_MOSS_CARPET.default_state().set(BOTTOM, false);
    let mut state = updated_carpet_state(level, no_base, above, true);
    let random = level.random();
    for direction in HORIZONTAL {
        let property = wall_side_property(direction);
        if state.get(property) != Some(WallSide::None) && !random.next_boolean() {
            state = state.set(property, WallSide::None);
        }
    }
    if has_carpet_faces(state) && state != previous {
        state
    } else {
        BlockState::AIR
    }
}

/// `MossyCarpetBlock.placeAt(level, pos, level.getRandom(), updateType)`.
pub(crate) fn place_mossy_carpet(level: &mut WorldGenRegion<'_>, pos: BlockPos, update_flags: i32) {
    let carpet = ids::PALE_MOSS_CARPET.default_state();
    let adjusted = updated_carpet_state(level, carpet, pos, true);
    level.set_block(pos, adjusted, update_flags);
    let topper = carpet_topper(level, pos);
    if !topper.is_air() {
        level.set_block(pos.offset(0, 1, 0), topper, update_flags);
        let bottom = updated_carpet_state(level, adjusted, pos, true);
        level.set_block(pos, bottom, update_flags);
    }
}
