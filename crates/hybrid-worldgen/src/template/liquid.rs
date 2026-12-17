//! `LiquidBlockContainer.placeLiquid` for the blocks templates waterlog.

use hybrid_base::BlockPos;
use hybrid_data::block::property::{LIT, SLAB_TYPE, WATERLOGGED};
use hybrid_data::block::values::SlabType;
use hybrid_data::block::{BlockState, ids};
use hybrid_data::fluid::FluidState;

use crate::feature::region::{WorldGenRegion, flags};

/// `fluidState.isSource()`.
#[inline]
pub fn is_source(fluid: FluidState) -> bool {
    !fluid.is_empty() && fluid.info().source
}

/// `fluidState.isSourceOfType(Fluids.WATER)` (pre-26.4 `is(Fluids.WATER)`).
pub fn is_water(fluid: FluidState) -> bool {
    crate::feature::kinds::terrain::is_still_water(fluid)
}

/// `state.getBlock() instanceof LiquidBlockContainer`: every `SimpleWaterloggedBlock` (the
/// blocks with a `waterlogged` property) plus kelp and seagrass.
pub fn is_liquid_block_container(state: BlockState) -> bool {
    let block = state.block();
    block == ids::KELP
        || block == ids::KELP_PLANT
        || block == ids::SEAGRASS
        || block == ids::TALL_SEAGRASS
        || state.get(WATERLOGGED).is_some()
}

/// `((LiquidBlockContainer) state.getBlock()).placeLiquid(level, pos, state, fluidState)`:
/// waterlogs the block in water (`SimpleWaterloggedBlock`, with the overrides of campfires,
/// candles and double slabs; kelp and seagrass take nothing).
pub fn place_liquid(
    level: &mut WorldGenRegion<'_>,
    pos: BlockPos,
    state: BlockState,
    fluid: FluidState,
) -> bool {
    let block = state.block();
    if block == ids::KELP
        || block == ids::KELP_PLANT
        || block == ids::SEAGRASS
        || block == ids::TALL_SEAGRASS
    {
        return false;
    }
    if state.get(SLAB_TYPE) == Some(SlabType::Double) {
        // `SlabBlock.placeLiquid`.
        return false;
    }
    if state.get(WATERLOGGED) != Some(false) || !is_water(fluid) {
        return false;
    }
    let waterlogged = state.with(WATERLOGGED, true).unwrap_or(state);
    let name = block.name();
    let new_state = if block == ids::CAMPFIRE || block == ids::SOUL_CAMPFIRE {
        // `CampfireBlock.placeLiquid`: always unlit.
        waterlogged.with(LIT, false).unwrap_or(waterlogged)
    } else if name.ends_with("candle") && state.get(LIT) == Some(true) {
        // `CandleBlock.placeLiquid` → `AbstractCandleBlock.extinguish` (`setBlock` flags 11).
        waterlogged.with(LIT, false).unwrap_or(waterlogged)
    } else {
        waterlogged
    };
    level.set_block(pos, new_state, flags::ALL);
    level.schedule_fluid_tick(pos, crate::feature::kinds::terrain::fluid_water());
    true
}
