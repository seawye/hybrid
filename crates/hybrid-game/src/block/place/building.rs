//! Building blocks and containers: stairs, slabs, fences, walls, panes, doors, trapdoors,
//! pillars, carpets, beds, chests, leaves, lanterns, …
//!
//! Redstone power (`Level.hasNeighborSignal`) comes from [`super::signal`], which reads block
//! states only.

use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::property::{
    AXIS, BOTTOM, CHEST_TYPE, CRACKED, CREAKING_HEART_STATE, DISTANCE, DOUBLE_BLOCK_HALF, DOWN,
    FACING, HALF, HANGING, HINGE, IN_WALL, LAYERS, OPEN, PART, PERSISTENT, POWERED, SLAB_TYPE,
    SNOWY, STAIRS_SHAPE, UP, WATERLOGGED,
};
use hybrid_data::block::values::{
    BedPart, ChestType, CreakingHeartState, DoorHingeSide, DoubleBlockHalf, Half, SlabType,
    StairsShape, WallSide,
};
use hybrid_data::block::{BlockId, BlockKind, BlockState, ids};

use super::signal;
use super::tags;
use super::util::{self, DirExt, HORIZONTAL, StateExt, Support, above, below};
use super::{BlockReader, PlaceContext};

/// `getStateForPlacement` of the kinds of this group (no survival check).
pub(super) fn state_for_placement(
    data: Option<&hybrid_gamedata::GameData>,
    block: BlockId,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> Option<BlockState> {
    use BlockKind as K;
    let default = block.default_state();
    let pos = ctx.pos;
    let state = match block.info().kind {
        K::StairBlock | K::WeatheringCopperStairBlock => stairs(default, ctx, level),
        K::SlabBlock | K::WeatheringCopperSlabBlock => slab(block, ctx, level),
        K::FenceBlock => fence(data, block, ctx, level),
        K::FenceGateBlock => fence_gate(data, default, ctx, level),
        K::WallBlock => wall(data, default, ctx, level),
        K::IronBarsBlock | K::WeatheringCopperBarsBlock | K::StainedGlassPaneBlock => {
            bars(data, default, ctx, level)
        }
        K::DoorBlock | K::WeatheringCopperDoorBlock => return door(default, ctx, level),
        K::TrapDoorBlock | K::WeatheringCopperTrapDoorBlock => trapdoor(default, ctx, level),
        K::RotatedPillarBlock | K::InfestedRotatedPillarBlock | K::HayBlock => {
            default.set(AXIS, ctx.face.axis())
        }
        K::ChainBlock | K::WeatheringCopperChainBlock => {
            util::waterlogged(default.set(AXIS, ctx.face.axis()), ctx, level)
        }
        K::CreakingHeartBlock => {
            creaking_heart(data, default.set(AXIS, ctx.face.axis()), pos, level)
        }
        K::GlazedTerracottaBlock => default.set(FACING, ctx.horizontal_direction().opposite()),
        K::LadderBlock => return ladder(data, block, ctx, level),
        K::MossyCarpetBlock => mossy_carpet_updated(default, level, pos, true),
        K::ScaffoldingBlock => {
            let distance = scaffolding_distance(level, pos);
            let bottom = distance > 0 && !level.state(below(pos)).is(block);
            util::waterlogged(default, ctx, level)
                .set(DISTANCE, distance)
                .set(BOTTOM, bottom)
        }
        K::SnowLayerBlock => {
            let existing = level.state(pos);
            if existing.is(block) {
                let layers = existing.get(LAYERS).unwrap_or(0);
                existing.set(LAYERS, (layers + 1).min(8))
            } else {
                default
            }
        }
        K::BedBlock | K::StrawBedBlock => {
            let facing = ctx.horizontal_direction();
            let head = pos.relative(facing);
            if !super::can_be_replaced(level.state(head), ctx) || !level.within_border(head) {
                return None;
            }
            default.set(FACING, facing)
        }
        K::ChestBlock | K::TrappedChestBlock => chest(default, ctx, level, |s| s.is(block)),
        K::CopperChestBlock | K::WeatheringCopperChestBlock => {
            let state = chest(default, ctx, level, |s| {
                tags::COPPER_CHESTS.has(data, s) && s.has_property(CHEST_TYPE)
            });
            least_oxidized_copper_chest(state, pos, level)
        }
        K::EnderChestBlock | K::CopperGolemStatueBlock | K::WeatheringCopperGolemStatueBlock => {
            util::waterlogged(
                default.set(FACING, ctx.horizontal_direction().opposite()),
                ctx,
                level,
            )
        }
        K::ShelfBlock => util::waterlogged(
            default
                .set(FACING, ctx.horizontal_direction().opposite())
                .set(POWERED, signal::has_neighbor_signal(level, pos)),
            ctx,
            level,
        ),
        K::WaterloggedTransparentBlock
        | K::WeatheringCopperGrateBlock
        | K::BarrierBlock
        | K::HeavyCoreBlock
        | K::MangroveRootsBlock => util::waterlogged(default, ctx, level),
        K::ConduitBlock => {
            let here = level.state(pos);
            default.set(
                WATERLOGGED,
                util::fluid_is_water(here) && util::fluid_amount(here) == 8,
            )
        }
        K::DecoratedPotBlock => util::waterlogged(
            default
                .set(FACING, ctx.horizontal_direction())
                .set(CRACKED, false),
            ctx,
            level,
        ),
        K::LanternBlock | K::WeatheringLanternBlock => {
            for direction in ctx.nearest_looking_directions() {
                if direction.is_vertical() {
                    let state = default.set(HANGING, direction == Direction::Up);
                    if lantern_survives(data, state, pos, level) {
                        return Some(util::waterlogged(state, ctx, level));
                    }
                }
            }
            return None;
        }
        _ => state_for_placement_more(data, block, ctx, level),
    };
    Some(state)
}

/// `state_for_placement` of huge mushrooms, leaves, chorus plants, anvils, snowy blocks,
/// farmland, paths, concrete powder and the plain kinds.
fn state_for_placement_more(
    data: Option<&hybrid_gamedata::GameData>,
    block: BlockId,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> BlockState {
    use BlockKind as K;
    let default = block.default_state();
    let pos = ctx.pos;
    match block.info().kind {
        K::HugeMushroomBlock => {
            let mut state = default;
            for direction in [
                Direction::Down,
                Direction::Up,
                Direction::North,
                Direction::East,
                Direction::South,
                Direction::West,
            ] {
                let connected = !level.state(pos.relative(direction)).is(block);
                state = state.set(util::direction_property(direction), connected);
            }
            state
        }
        K::LeavesBlock
        | K::MangroveLeavesBlock
        | K::TintedParticleLeavesBlock
        | K::UntintedParticleLeavesBlock => {
            let state = util::waterlogged(default.set(PERSISTENT, true), ctx, level);
            leaves_distance(data, state, pos, level)
        }
        K::ChorusPlantBlock => chorus_plant_connections(data, default, pos, level),
        K::AnvilBlock => default.set(FACING, ctx.horizontal_direction().clockwise()),
        K::GrassBlock | K::MyceliumBlock | K::SnowyBlock => {
            default.set(SNOWY, tags::SNOW.has(data, level.state(above(pos))))
        }
        K::FarmlandBlock => {
            if farmland_survives(data, pos, level) {
                default
            } else {
                ids::DIRT.default_state()
            }
        }
        K::PathBlock => {
            if path_survives(pos, level) {
                default
            } else {
                // `Block.pushEntitiesUp` moves entities; the state is dirt.
                ids::DIRT.default_state()
            }
        }
        K::ConcretePowderBlock => {
            if concrete_should_solidify(level, pos, level.state(pos)) {
                concrete_of(block).default_state()
            } else {
                default
            }
        }
        // LightBlock, CarpetBlock, WoolCarpetBlock, CakeBlock, FlowerPotBlock: the default state.
        _ => default,
    }
}

/// `canSurvive` of the kinds of this group.
pub(super) fn can_survive(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> bool {
    use BlockKind as K;
    match state.kind() {
        K::DoorBlock | K::WeatheringCopperDoorBlock => {
            let below_pos = below(pos);
            let below_state = level.state(below_pos);
            if state.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Lower) {
                below_state.sturdy(Direction::Up, Support::Full)
            } else {
                below_state.is(state.block())
            }
        }
        K::LadderBlock => match state.get(FACING) {
            Some(facing) => util::sturdy(
                level,
                pos.relative(facing.opposite()),
                facing,
                Support::Full,
            ),
            None => true,
        },
        K::CarpetBlock | K::WoolCarpetBlock => !level.state(below(pos)).is_air(),
        K::MossyCarpetBlock => {
            let below_state = level.state(below(pos));
            if state.flag(BOTTOM) {
                !below_state.is_air()
            } else {
                below_state.is(state.block()) && below_state.flag(BOTTOM)
            }
        }
        K::ScaffoldingBlock => scaffolding_distance(level, pos) < 7,
        K::SnowLayerBlock => {
            let below_pos = below(pos);
            let below_state = level.state(below_pos);
            if tags::CANNOT_SUPPORT_SNOW_LAYER.has(data, below_state) {
                false
            } else if tags::SUPPORT_OVERRIDE_SNOW_LAYER.has(data, below_state) {
                true
            } else {
                util::face_full(below_state.collision_shape(), Direction::Up)
                    || (below_state.is(state.block()) && below_state.get(LAYERS).unwrap_or(0) == 8)
            }
        }
        K::LanternBlock | K::WeatheringLanternBlock => lantern_survives(data, state, pos, level),
        K::ChorusPlantBlock => chorus_plant_survives(data, state.block(), pos, level),
        K::CakeBlock => level.state(below(pos)).is_solid(),
        K::FarmlandBlock => farmland_survives(data, pos, level),
        K::PathBlock => path_survives(pos, level),
        _ => true,
    }
}

/// `canBeReplaced(state, context)` of the kinds of this group.
pub(super) fn can_be_replaced(state: BlockState, ctx: &PlaceContext) -> bool {
    use BlockKind as K;
    match state.kind() {
        K::SlabBlock | K::WeatheringCopperSlabBlock => {
            let kind = state.get(SLAB_TYPE);
            if kind == Some(SlabType::Double) || !util::holds_item_of(ctx, state.block()) {
                false
            } else if ctx.replace_clicked {
                let upper = ctx.hit.y - f64::from(ctx.pos.y) > 0.5;
                let face = ctx.face;
                if kind == Some(SlabType::Bottom) {
                    face == Direction::Up || (upper && face.is_horizontal())
                } else {
                    face == Direction::Down || (!upper && face.is_horizontal())
                }
            } else {
                true
            }
        }
        K::ScaffoldingBlock => util::holds_item_of(ctx, state.block()),
        K::SnowLayerBlock => {
            let layers = state.get(LAYERS).unwrap_or(0);
            if !util::holds_item_of(ctx, state.block()) || layers >= 8 {
                layers == 1
            } else if ctx.replace_clicked {
                ctx.face == Direction::Up
            } else {
                true
            }
        }
        _ => util::default_can_be_replaced(state, ctx),
    }
}

/// Blocks placed with `state` (`setPlacedBy` and item specifics).
///
/// The mossy carpet's topper (`MossyCarpetBlock.setPlacedBy`) needs the level and a random
/// source; see [`mossy_carpet_topper`].
pub(super) fn placed_extra(
    state: BlockState,
    pos: BlockPos,
    _ctx: &PlaceContext,
    _level: &dyn BlockReader,
    out: &mut Vec<(BlockPos, BlockState)>,
) {
    use BlockKind as K;
    match state.kind() {
        K::DoorBlock | K::WeatheringCopperDoorBlock => {
            out.push((
                above(pos),
                state.set(DOUBLE_BLOCK_HALF, DoubleBlockHalf::Upper),
            ));
        }
        K::BedBlock | K::StrawBedBlock => {
            if let Some(facing) = state.get(FACING) {
                out.push((pos.relative(facing), state.set(PART, BedPart::Head)));
            }
        }
        _ => {}
    }
}

/// Blocks changed when a player breaks `state` (`playerWillDestroy`).
pub(super) fn destroy_extra(
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
    creative: bool,
    out: &mut Vec<(BlockPos, BlockState)>,
) {
    use BlockKind as K;
    match state.kind() {
        // `DoorBlock.playerWillDestroy` → `DoublePlantBlock.preventDropFromBottomPart`;
        // `creative` is `preventsBlockDrops() || !hasCorrectToolForDrops(state)`.
        K::DoorBlock | K::WeatheringCopperDoorBlock => {
            if creative && state.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Upper) {
                let bottom_pos = below(pos);
                let bottom = level.state(bottom_pos);
                if bottom.is(state.block())
                    && bottom.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Lower)
                {
                    let replacement = if util::fluid_is_water(bottom) {
                        super::water()
                    } else {
                        BlockState::AIR
                    };
                    out.push((bottom_pos, replacement));
                }
            }
        }
        // `AbstractBedBlock.playerWillDestroy`: breaking the foot in creative removes the head.
        K::BedBlock | K::StrawBedBlock => {
            if creative
                && state.get(PART) == Some(BedPart::Foot)
                && let Some(facing) = state.get(FACING)
            {
                let head_pos = pos.relative(facing);
                let head = level.state(head_pos);
                if head.is(state.block()) && head.get(PART) == Some(BedPart::Head) {
                    out.push((head_pos, BlockState::AIR));
                }
            }
        }
        _ => {}
    }
}

/// `ScaffoldingBlock.getDistance(level, pos)`.
pub(super) fn scaffolding_distance(level: &dyn BlockReader, pos: BlockPos) -> i32 {
    let below_pos = below(pos);
    let below_state = level.state(below_pos);
    let mut distance = 7;
    if below_state.is(ids::SCAFFOLDING) {
        distance = below_state.get(DISTANCE).unwrap_or(0);
    } else if below_state.sturdy(Direction::Up, Support::Full) {
        return 0;
    }
    for direction in HORIZONTAL {
        let state = level.state(pos.relative(direction));
        if state.is(ids::SCAFFOLDING) {
            distance = distance.min(state.get(DISTANCE).unwrap_or(0) + 1);
            if distance == 1 {
                break;
            }
        }
    }
    distance
}

/// Whether the click is in the upper half of the placement block (`getClickLocation().y -
/// pos.getY() > 0.5`).
#[inline]
fn upper_half_click(ctx: &PlaceContext) -> bool {
    ctx.hit.y - f64::from(ctx.pos.y) > 0.5
}

// --- Stairs and slabs ----------------------------------------------------------------------

fn is_stairs(state: BlockState) -> bool {
    matches!(
        state.kind(),
        BlockKind::StairBlock | BlockKind::WeatheringCopperStairBlock
    )
}

/// `StairBlock.getStateForPlacement`.
fn stairs(default: BlockState, ctx: &PlaceContext, level: &dyn BlockReader) -> BlockState {
    let face = ctx.face;
    let bottom = face != Direction::Down && (face == Direction::Up || !upper_half_click(ctx));
    let state = default
        .set(FACING, ctx.horizontal_direction())
        .set(HALF, if bottom { Half::Bottom } else { Half::Top });
    let state = util::waterlogged(state, ctx, level);
    state.set(STAIRS_SHAPE, stairs_shape(state, level, ctx.pos))
}

/// `StairBlock.getStairsShape`.
fn stairs_shape(state: BlockState, level: &dyn BlockReader, pos: BlockPos) -> StairsShape {
    let Some(facing) = state.get(FACING) else {
        return StairsShape::Straight;
    };
    let half = state.get(HALF);
    let behind = level.state(pos.relative(facing));
    if is_stairs(behind)
        && half == behind.get(HALF)
        && let Some(behind_facing) = behind.get(FACING)
        && behind_facing.axis() != facing.axis()
        && stairs_can_take_shape(state, level, pos, behind_facing.opposite())
    {
        return if behind_facing == facing.counter_clockwise() {
            StairsShape::OuterLeft
        } else {
            StairsShape::OuterRight
        };
    }
    let front = level.state(pos.relative(facing.opposite()));
    if is_stairs(front)
        && half == front.get(HALF)
        && let Some(front_facing) = front.get(FACING)
        && front_facing.axis() != facing.axis()
        && stairs_can_take_shape(state, level, pos, front_facing)
    {
        return if front_facing == facing.counter_clockwise() {
            StairsShape::InnerLeft
        } else {
            StairsShape::InnerRight
        };
    }
    StairsShape::Straight
}

/// `StairBlock.canTakeShape`.
fn stairs_can_take_shape(
    state: BlockState,
    level: &dyn BlockReader,
    pos: BlockPos,
    neighbour: Direction,
) -> bool {
    let other = level.state(pos.relative(neighbour));
    !is_stairs(other)
        || other.get(FACING) != state.get(FACING)
        || other.get(HALF) != state.get(HALF)
}

/// `SlabBlock.getStateForPlacement`.
fn slab(block: BlockId, ctx: &PlaceContext, level: &dyn BlockReader) -> BlockState {
    let existing = level.state(ctx.pos);
    if existing.is(block) {
        return existing
            .set(SLAB_TYPE, SlabType::Double)
            .set(WATERLOGGED, false);
    }
    let state = util::waterlogged(
        block.default_state().set(SLAB_TYPE, SlabType::Bottom),
        ctx,
        level,
    );
    let face = ctx.face;
    if face != Direction::Down && (face == Direction::Up || !upper_half_click(ctx)) {
        state
    } else {
        state.set(SLAB_TYPE, SlabType::Top)
    }
}

// --- Fences, walls, panes ------------------------------------------------------------------

fn is_bars(state: BlockState) -> bool {
    matches!(
        state.kind(),
        BlockKind::IronBarsBlock
            | BlockKind::WeatheringCopperBarsBlock
            | BlockKind::StainedGlassPaneBlock
    )
}

/// `FenceGateBlock.connectsToDirection`.
fn fence_gate_connects(state: BlockState, direction: Direction) -> bool {
    state.kind() == BlockKind::FenceGateBlock
        && state
            .get(FACING)
            .is_some_and(|f| f.axis() == direction.clockwise().axis())
}

/// The neighbour towards `direction` and whether its face back to `pos` is sturdy.
fn neighbour(level: &dyn BlockReader, pos: BlockPos, direction: Direction) -> (BlockState, bool) {
    let state = level.state(pos.relative(direction));
    let sturdy = state.sturdy(direction.opposite(), Support::Full);
    (state, sturdy)
}

/// `FenceBlock.getStateForPlacement`.
fn fence(
    data: Option<&hybrid_gamedata::GameData>,
    block: BlockId,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> BlockState {
    let wooden = tags::WOODEN_FENCES.contains(data, block);
    let connects = |state: BlockState, face_solid: bool, direction: Direction| {
        let same_fence =
            tags::FENCES.has(data, state) && tags::WOODEN_FENCES.has(data, state) == wooden;
        let gate = fence_gate_connects(state, direction);
        (!util::is_exception_for_connection(data, state) && face_solid) || same_fence || gate
    };
    let mut state = block.default_state();
    for direction in [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ] {
        let (other, sturdy) = neighbour(level, ctx.pos, direction);
        state = state.set(
            util::direction_property(direction),
            connects(other, sturdy, direction.opposite()),
        );
    }
    util::waterlogged(state, ctx, level)
}

/// `IronBarsBlock.getStateForPlacement` (also panes and copper bars).
fn bars(
    data: Option<&hybrid_gamedata::GameData>,
    default: BlockState,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> BlockState {
    let mut state = default;
    for direction in [
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ] {
        let (other, sturdy) = neighbour(level, ctx.pos, direction);
        let attaches = (!util::is_exception_for_connection(data, other) && sturdy)
            || is_bars(other)
            || tags::WALLS.has(data, other);
        state = state.set(util::direction_property(direction), attaches);
    }
    util::waterlogged(state, ctx, level)
}

/// `FenceGateBlock.getStateForPlacement`.
fn fence_gate(
    data: Option<&hybrid_gamedata::GameData>,
    default: BlockState,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> BlockState {
    let pos = ctx.pos;
    let direction = ctx.horizontal_direction();
    let is_wall = |d: Direction| tags::WALLS.has(data, level.state(pos.relative(d)));
    let in_wall = match direction.axis() {
        util::Axis::Z => is_wall(Direction::West) || is_wall(Direction::East),
        util::Axis::X => is_wall(Direction::North) || is_wall(Direction::South),
        util::Axis::Y => false,
    };
    let open = signal::has_neighbor_signal(level, pos);
    default
        .set(FACING, direction)
        .set(OPEN, open)
        .set(POWERED, open)
        .set(IN_WALL, in_wall)
}

/// `WallBlock.TEST_SHAPES_WALL` on the face below the block above, as `[min_x, min_z, max_x,
/// max_z]`.
fn wall_test_rect(direction: Direction) -> [f64; 4] {
    const A: f64 = 7.0 / 16.0;
    const B: f64 = 9.0 / 16.0;
    match direction {
        Direction::North => [A, 0.0, B, B],
        Direction::South => [A, A, B, 1.0],
        Direction::East => [A, A, 1.0, B],
        _ => [0.0, A, B, B],
    }
}

/// `WallBlock.TEST_SHAPE_POST`.
const WALL_POST_RECT: [f64; 4] = [7.0 / 16.0, 7.0 / 16.0, 9.0 / 16.0, 9.0 / 16.0];

/// `WallBlock.getStateForPlacement`.
fn wall(
    data: Option<&hybrid_gamedata::GameData>,
    default: BlockState,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> BlockState {
    let pos = ctx.pos;
    let connects = |state: BlockState, face_solid: bool, direction: Direction| {
        tags::WALLS.has(data, state)
            || (!util::is_exception_for_connection(data, state) && face_solid)
            || is_bars(state)
            || fence_gate_connects(state, direction)
    };
    let mut connected = [false; 4];
    for (i, direction) in HORIZONTAL.into_iter().enumerate() {
        let (other, sturdy) = neighbour(level, pos, direction);
        connected[i] = connects(other, sturdy, direction.opposite());
    }
    let state = util::waterlogged(default, ctx, level);
    wall_update_shape(data, state, level.state(above(pos)), connected)
}

/// `WallBlock.updateShape(level, state, topPos, topNeighbour, north, east, south, west)`;
/// `connected` is in [`HORIZONTAL`] order (north, east, south, west).
fn wall_update_shape(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    top: BlockState,
    connected: [bool; 4],
) -> BlockState {
    let above_shape = top.collision_shape();
    let covered = |rect: [f64; 4]| util::face_covers(above_shape, Direction::Down, rect);
    let mut state = state;
    for (i, direction) in HORIZONTAL.into_iter().enumerate() {
        let side = if !connected[i] {
            WallSide::None
        } else if covered(wall_test_rect(direction)) {
            WallSide::Tall
        } else {
            WallSide::Low
        };
        state = state.set(util::wall_side_property(direction), side);
    }
    // `shouldRaisePost`.
    let raise = if top.kind() == BlockKind::WallBlock && top.flag(UP) {
        true
    } else {
        let side = |d: Direction| {
            state
                .get(util::wall_side_property(d))
                .unwrap_or(WallSide::None)
        };
        let (north, south, east, west) = (
            side(Direction::North),
            side(Direction::South),
            side(Direction::East),
            side(Direction::West),
        );
        let (n_none, s_none, e_none, w_none) = (
            north == WallSide::None,
            south == WallSide::None,
            east == WallSide::None,
            west == WallSide::None,
        );
        let has_corner =
            (n_none && s_none && w_none && e_none) || n_none != s_none || w_none != e_none;
        if has_corner {
            true
        } else {
            let high_wall = (north == WallSide::Tall && south == WallSide::Tall)
                || (east == WallSide::Tall && west == WallSide::Tall);
            !high_wall && (tags::WALL_POST_OVERRIDE.has(data, top) || covered(WALL_POST_RECT))
        }
    };
    state.set(UP, raise)
}

// --- Doors, trapdoors, ladders -------------------------------------------------------------

fn is_door(state: BlockState) -> bool {
    matches!(
        state.kind(),
        BlockKind::DoorBlock | BlockKind::WeatheringCopperDoorBlock
    )
}

/// `DoorBlock.getStateForPlacement`.
fn door(default: BlockState, ctx: &PlaceContext, level: &dyn BlockReader) -> Option<BlockState> {
    let pos = ctx.pos;
    // `pos.getY() < level.getMaxY()`, Vanilla's max y being the highest block.
    if pos.y >= level.max_y() - 1 || !super::can_be_replaced(level.state(above(pos)), ctx) {
        return None;
    }
    let powered =
        signal::has_neighbor_signal(level, pos) || signal::has_neighbor_signal(level, above(pos));
    Some(
        default
            .set(FACING, ctx.horizontal_direction())
            .set(HINGE, door_hinge(ctx, level))
            .set(POWERED, powered)
            .set(OPEN, powered)
            .set(DOUBLE_BLOCK_HALF, DoubleBlockHalf::Lower),
    )
}

/// `DoorBlock.getHinge`.
fn door_hinge(ctx: &PlaceContext, level: &dyn BlockReader) -> DoorHingeSide {
    let pos = ctx.pos;
    let place_direction = ctx.horizontal_direction();
    let above_pos = above(pos);
    let left = place_direction.counter_clockwise();
    let left_state = level.state(pos.relative(left));
    let left_above = level.state(above_pos.relative(left));
    let right = place_direction.clockwise();
    let right_state = level.state(pos.relative(right));
    let right_above = level.state(above_pos.relative(right));
    let full = |s: BlockState| i32::from(s.collision_full_block());
    let balance = -full(left_state) - full(left_above) + full(right_state) + full(right_above);
    let door_left =
        is_door(left_state) && left_state.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Lower);
    let door_right =
        is_door(right_state) && right_state.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Lower);
    if (door_left && !door_right) || balance > 0 {
        DoorHingeSide::Right
    } else if (door_right && !door_left) || balance < 0 {
        DoorHingeSide::Left
    } else {
        let step_x = place_direction.step_x();
        let step_z = place_direction.step_z();
        let click_x = ctx.hit.x - f64::from(pos.x);
        let click_z = ctx.hit.z - f64::from(pos.z);
        // Click coordinates are finite, so `!(a < b)` is `a >= b`.
        let left_hinge = (step_x >= 0 || click_z >= 0.5)
            && (step_x <= 0 || click_z <= 0.5)
            && (step_z >= 0 || click_x <= 0.5)
            && (step_z <= 0 || click_x >= 0.5);
        if left_hinge {
            DoorHingeSide::Left
        } else {
            DoorHingeSide::Right
        }
    }
}

/// `TrapDoorBlock.getStateForPlacement`.
fn trapdoor(default: BlockState, ctx: &PlaceContext, level: &dyn BlockReader) -> BlockState {
    let face = ctx.face;
    let state = if !ctx.replace_clicked && face.is_horizontal() {
        default.set(FACING, face).set(
            HALF,
            if upper_half_click(ctx) {
                Half::Top
            } else {
                Half::Bottom
            },
        )
    } else {
        default
            .set(FACING, ctx.horizontal_direction().opposite())
            .set(
                HALF,
                if face == Direction::Up {
                    Half::Bottom
                } else {
                    Half::Top
                },
            )
    };
    let state = if signal::has_neighbor_signal(level, ctx.pos) {
        state.set(OPEN, true).set(POWERED, true)
    } else {
        state
    };
    util::waterlogged(state, ctx, level)
}

/// `LadderBlock.getStateForPlacement` (survival checked per direction).
fn ladder(
    data: Option<&hybrid_gamedata::GameData>,
    block: BlockId,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> Option<BlockState> {
    if !ctx.replace_clicked {
        let behind = level.state(ctx.pos.relative(ctx.face.opposite()));
        if behind.is(block) && behind.get(FACING) == Some(ctx.face) {
            return None;
        }
    }
    let default = block.default_state();
    for direction in ctx.nearest_looking_directions() {
        if direction.is_horizontal() {
            let state = default.set(FACING, direction.opposite());
            if can_survive(data, state, ctx.pos, level) {
                return Some(util::waterlogged(state, ctx, level));
            }
        }
    }
    None
}

// --- Chests --------------------------------------------------------------------------------

/// `ChestBlock.candidatePartnerFacing`.
fn chest_partner_facing(
    level: &dyn BlockReader,
    pos: BlockPos,
    direction: Direction,
    can_connect: &dyn Fn(BlockState) -> bool,
) -> Option<Direction> {
    let state = level.state(pos.relative(direction));
    if can_connect(state) && state.get(CHEST_TYPE) == Some(ChestType::Single) {
        state.get(FACING)
    } else {
        None
    }
}

/// `ChestBlock.getStateForPlacement` with the block's `chestCanConnectTo`.
fn chest(
    default: BlockState,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
    can_connect: impl Fn(BlockState) -> bool,
) -> BlockState {
    let pos = ctx.pos;
    let mut kind = ChestType::Single;
    let mut facing = ctx.horizontal_direction().opposite();
    let secondary = ctx.sneaking;
    let face = ctx.face;
    if face.is_horizontal()
        && secondary
        && let Some(neighbour_facing) =
            chest_partner_facing(level, pos, face.opposite(), &can_connect)
        && neighbour_facing.axis() != face.axis()
    {
        facing = neighbour_facing;
        kind = if neighbour_facing.counter_clockwise() == face.opposite() {
            ChestType::Right
        } else {
            ChestType::Left
        };
    }
    if kind == ChestType::Single && !secondary {
        kind = if chest_partner_facing(level, pos, facing.clockwise(), &can_connect) == Some(facing)
        {
            ChestType::Left
        } else if chest_partner_facing(level, pos, facing.counter_clockwise(), &can_connect)
            == Some(facing)
        {
            ChestType::Right
        } else {
            ChestType::Single
        };
    }
    util::waterlogged(
        default.set(FACING, facing).set(CHEST_TYPE, kind),
        ctx,
        level,
    )
}

/// `ChestBlock.getConnectedDirection`.
fn chest_connected_direction(state: BlockState) -> Option<Direction> {
    let facing = state.get(FACING)?;
    Some(if state.get(CHEST_TYPE) == Some(ChestType::Left) {
        facing.clockwise()
    } else {
        facing.counter_clockwise()
    })
}

/// `CopperChestBlock.getFromCopperBlock` with the chest block of the copper block: the chest
/// joins a single copper chest beside it (`getChestType`) as the least oxidized of the pair.
pub fn copper_chest_from_block(
    data: Option<&hybrid_gamedata::GameData>,
    chest: BlockId,
    facing: Direction,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> BlockState {
    let can_connect =
        |s: BlockState| tags::COPPER_CHESTS.has(data, s) && s.has_property(CHEST_TYPE);
    let kind = if chest_partner_facing(level, pos, facing.clockwise(), &can_connect) == Some(facing)
    {
        ChestType::Left
    } else if chest_partner_facing(level, pos, facing.counter_clockwise(), &can_connect)
        == Some(facing)
    {
        ChestType::Right
    } else {
        ChestType::Single
    };
    let state = chest
        .default_state()
        .set(FACING, facing)
        .set(CHEST_TYPE, kind);
    least_oxidized_copper_chest(state, pos, level)
}

/// Copper chests by weathering: `(waxed, ordinal)` of a copper chest block.
fn copper_chest_info(block: BlockId) -> Option<(bool, u16)> {
    let offset = block.0.checked_sub(ids::COPPER_CHEST.0)?;
    (offset < 8).then_some((offset >= 4, offset % 4))
}

/// `CopperChestBlock.getLeastOxidizedChestOfConnectedBlocks`.
fn least_oxidized_copper_chest(
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> BlockState {
    if state.get(CHEST_TYPE) == Some(ChestType::Single) {
        return state;
    }
    let Some(direction) = chest_connected_direction(state) else {
        return state;
    };
    let connected = level.state(pos.relative(direction));
    let (Some((waxed, ordinal)), Some((other_waxed, other_ordinal))) = (
        copper_chest_info(state.block()),
        copper_chest_info(connected.block()),
    ) else {
        return state;
    };
    let base = if waxed && other_waxed {
        ids::WAXED_COPPER_CHEST.0
    } else {
        ids::COPPER_CHEST.0
    };
    let block = BlockId(base + ordinal.min(other_ordinal));
    hybrid_block::with_properties_of(block, state)
}

// --- Lanterns, leaves, chorus plants, creaking hearts ----------------------------------------

/// `LanternBlock.canSurvive`.
fn lantern_survives(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> bool {
    // `getConnectedDirection(state).getOpposite()`.
    let direction = if state.flag(HANGING) {
        Direction::Up
    } else {
        Direction::Down
    };
    util::can_support_center(data, level, pos.relative(direction), direction.opposite())
}

fn is_leaves(state: BlockState) -> bool {
    matches!(
        state.kind(),
        BlockKind::LeavesBlock
            | BlockKind::MangroveLeavesBlock
            | BlockKind::TintedParticleLeavesBlock
            | BlockKind::UntintedParticleLeavesBlock
    )
}

/// `LeavesBlock.updateDistance`.
fn leaves_distance(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> BlockState {
    let mut distance = 7;
    for direction in Direction::ALL {
        let neighbour = level.state(pos.relative(direction));
        let at = if tags::PREVENTS_NEARBY_LEAF_DECAY.has(data, neighbour) {
            0
        } else if is_leaves(neighbour) {
            neighbour.get(DISTANCE).unwrap_or(0)
        } else {
            7
        };
        distance = distance.min(at + 1);
        if distance == 1 {
            break;
        }
    }
    state.set(DISTANCE, distance)
}

/// `ChorusPlantBlock.getStateWithConnections`.
fn chorus_plant_connections(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> BlockState {
    let block = state.block();
    let plant = |s: BlockState| s.is(block) || s.is(ids::CHORUS_FLOWER);
    let down = level.state(below(pos));
    let mut state = state.set(
        DOWN,
        plant(down) || tags::SUPPORTS_CHORUS_PLANT.has(data, down),
    );
    for direction in [
        Direction::Up,
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ] {
        state = state.set(
            util::direction_property(direction),
            plant(level.state(pos.relative(direction))),
        );
    }
    state
}

/// `ChorusPlantBlock.canSurvive`.
fn chorus_plant_survives(
    data: Option<&hybrid_gamedata::GameData>,
    block: BlockId,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> bool {
    let below_state = level.state(below(pos));
    let above_or_below = !level.state(above(pos)).is_air() && !below_state.is_air();
    for direction in HORIZONTAL {
        let neighbour_pos = pos.relative(direction);
        if level.state(neighbour_pos).is(block) {
            if above_or_below {
                return false;
            }
            let under = level.state(below(neighbour_pos));
            if under.is(block) || tags::SUPPORTS_CHORUS_PLANT.has(data, under) {
                return true;
            }
        }
    }
    below_state.is(block) || tags::SUPPORTS_CHORUS_PLANT.has(data, below_state)
}

/// `CreakingHeartBlock.updateState`. Whether the heart is awake depends on the time of day
/// (`EnvironmentAttributes.CREAKING_ACTIVE`), which is not known here: a heart between logs is
/// dormant, [`crate::block::creaking_heart::placement_state`] wakes it at night.
fn creaking_heart(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> BlockState {
    let Some(axis) = state.get(AXIS) else {
        return state;
    };
    let has_logs = [util::from_axis(axis, false), util::from_axis(axis, true)]
        .into_iter()
        .all(|d| {
            let n = level.state(pos.relative(d));
            tags::PALE_OAK_LOGS.has(data, n) && n.get(AXIS) == Some(axis)
        });
    if has_logs && state.get(CREAKING_HEART_STATE) == Some(CreakingHeartState::Uprooted) {
        state.set(CREAKING_HEART_STATE, CreakingHeartState::Dormant)
    } else {
        state
    }
}

// --- Ground blocks -------------------------------------------------------------------------

/// `FarmlandBlock.canSurvive`.
fn farmland_survives(
    data: Option<&hybrid_gamedata::GameData>,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> bool {
    let above_state = level.state(above(pos));
    !above_state.is_solid() || tags::MAINTAINS_FARMLAND.has(data, above_state)
}

/// `PathBlock.canSurvive`.
fn path_survives(pos: BlockPos, level: &dyn BlockReader) -> bool {
    let above_state = level.state(above(pos));
    !above_state.is_solid() || above_state.kind() == BlockKind::FenceGateBlock
}

/// The concrete of a concrete powder (registered 48 blocks before the powders).
fn concrete_of(powder: BlockId) -> BlockId {
    BlockId(powder.0 - (ids::WHITE_CONCRETE_POWDER.0 - ids::WHITE_CONCRETE.0))
}

/// `ConcretePowderBlock.shouldSolidify`.
fn concrete_should_solidify(level: &dyn BlockReader, pos: BlockPos, replaced: BlockState) -> bool {
    if util::fluid_is_water(replaced) {
        return true;
    }
    // `touchesLiquid`, including its quirk of reading the previously tested position.
    let mut test_pos = pos;
    for direction in Direction::ALL {
        let state = level.state(test_pos);
        if direction != Direction::Down || util::fluid_is_water(state) {
            test_pos = pos.relative(direction);
            let state = level.state(test_pos);
            if util::fluid_is_water(state) && !state.sturdy(direction.opposite(), Support::Full) {
                return true;
            }
        }
    }
    false
}

// --- Mossy carpet --------------------------------------------------------------------------

/// `MultifaceBlock.canAttachTo(level, pos, direction)`.
fn multiface_can_attach_to(level: &dyn BlockReader, pos: BlockPos, direction: Direction) -> bool {
    let neighbour = level.state(pos.relative(direction));
    let face = direction.opposite();
    util::face_full(neighbour.support_shape(), face)
        || util::face_full(neighbour.collision_shape(), face)
}

/// `MossyCarpetBlock.getUpdatedState`.
fn mossy_carpet_updated(
    state: BlockState,
    level: &dyn BlockReader,
    pos: BlockPos,
    create_sides: bool,
) -> BlockState {
    let base = state.flag(BOTTOM);
    let create_sides = create_sides || base;
    let mut state = state;
    let mut above_state = None;
    let mut below_state = None;
    for direction in HORIZONTAL {
        let prop = util::wall_side_property(direction);
        let mut side = if multiface_can_attach_to(level, pos, direction) {
            if create_sides {
                WallSide::Low
            } else {
                state.get(prop).unwrap_or(WallSide::None)
            }
        } else {
            WallSide::None
        };
        if side == WallSide::Low {
            let above_state = *above_state.get_or_insert_with(|| level.state(above(pos)));
            if above_state.is(ids::PALE_MOSS_CARPET)
                && above_state.get(prop) != Some(WallSide::None)
                && !above_state.flag(BOTTOM)
            {
                side = WallSide::Tall;
            }
            if !base {
                let below_state = *below_state.get_or_insert_with(|| level.state(below(pos)));
                if below_state.is(ids::PALE_MOSS_CARPET)
                    && below_state.get(prop) == Some(WallSide::None)
                {
                    side = WallSide::None;
                }
            }
        }
        state = state.set(prop, side);
    }
    state
}

/// A level with one block replaced.
struct Overlay<'a> {
    level: &'a dyn BlockReader,
    pos: BlockPos,
    state: BlockState,
}

impl BlockReader for Overlay<'_> {
    fn state(&self, pos: BlockPos) -> BlockState {
        if pos == self.pos {
            self.state
        } else {
            self.level.state(pos)
        }
    }

    fn min_y(&self) -> i32 {
        self.level.min_y()
    }

    fn max_y(&self) -> i32 {
        self.level.max_y()
    }

    fn level(&self) -> Option<&crate::state::Level> {
        self.level.level()
    }
}

/// `MossyCarpetBlock.createTopperWithSideChance` for a carpet `state` just placed at `pos` (the
/// level read with `state` at `pos`): the carpet to set above, if any. `keep_side` is
/// `setPlacedBy`'s `random.nextBoolean()` per side that could hang down.
pub(super) fn mossy_carpet_topper(
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
    keep_side: &mut dyn FnMut() -> bool,
) -> Option<BlockState> {
    let level = Overlay { level, pos, state };
    let above_pos = above(pos);
    let previous = level.state(above_pos);
    let is_carpet = previous.is(ids::PALE_MOSS_CARPET);
    if (is_carpet && previous.flag(BOTTOM)) || (!is_carpet && !previous.replaceable()) {
        return None;
    }
    let base = ids::PALE_MOSS_CARPET.default_state().set(BOTTOM, false);
    let mut topper = mossy_carpet_updated(base, &level, above_pos, true);
    for direction in HORIZONTAL {
        let prop = util::wall_side_property(direction);
        if topper.get(prop) != Some(WallSide::None) && !keep_side() {
            topper = topper.set(prop, WallSide::None);
        }
    }
    let has_faces = topper.flag(BOTTOM)
        || HORIZONTAL
            .into_iter()
            .any(|d| topper.get(util::wall_side_property(d)) != Some(WallSide::None));
    (has_faces && topper != previous).then_some(topper)
}

#[cfg(test)]
mod tests;
