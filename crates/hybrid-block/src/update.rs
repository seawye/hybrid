//! `BlockState.updateShape`: the `updateShape` overrides of every block class, with the ticks
//! they schedule going to the level ([`BlockLevel`]) and `level.getRandom()` as their random.
//!
//! Each class's chain of `super.updateShape` calls is spelled out; the base
//! (`BlockBehaviour.updateShape`) returns the state unchanged.

use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::property::{
    AGE, ATTACHMENT, BERRIES, BOTTOM, CHEST_TYPE, DISTANCE, DOUBLE_BLOCK_HALF, FACING, HALF,
    INSTRUMENT, OCCUPIED, PART, POTENT_SULFUR_STATE, POWERED, THICKNESS, UP, VERTICAL_DIRECTION,
};
use hybrid_data::block::values::{
    BedPart, BellAttachType, ChestType, DoubleBlockHalf, DripstoneThickness, NoteBlockInstrument,
    PotentSulfurState, RedstoneSide, StairsShape, WallSide,
};
use hybrid_data::block::{BlockId, BlockState, INSTRUMENTS, flags, ids};

use super::BlockLevel;
use super::class::{Class, class_of};
use super::geometry::{Rect, face_covers};
use super::props::{
    Axis, HORIZONTAL, PosExt, StateExt, axis, clockwise, counter_clockwise, direction_property,
    is_horizontal, wall_side_property, wire_properties,
};
use super::survive::{
    bell_connected_direction, can_survive, chest_connected_direction, face_connected_direction,
    growing_plant, is_speleothem_with_direction, is_water_source, redstone_wire_can_survive_on,
};
use super::tables::{can_burn, tags};
use super::{SupportType, can_attach_multiface, face_sturdy_at, is_face_sturdy};

mod classes;

const AIR: BlockState = BlockState::AIR;

/// `state.updateShape(...)`.
pub(crate) fn update_shape(
    level: &mut impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    _neighbour_pos: BlockPos,
    neighbour: BlockState,
) -> BlockState {
    let class = class_of(state);
    match class {
        Class::Plain => state,

        // Classes whose only behaviour is `SimpleWaterloggedBlock`'s water tick.
        Class::Barrier
        | Class::Candle
        | Class::Chain
        | Class::Conduit
        | Class::CopperGolemStatue
        | Class::DecoratedPot
        | Class::DriedGhast
        | Class::EnderChest
        | Class::HeavyCore
        | Class::Light
        | Class::LightningRod
        | Class::MangroveRoots
        | Class::SculkSensor
        | Class::CalibratedSculkSensor
        | Class::SculkShrieker
        | Class::Shelf
        | Class::Slab
        | Class::TrapDoor
        | Class::WaterloggedTransparent
        | Class::Rail
        | Class::PoweredRail
        | Class::DetectorRail
        | Class::WallHangingSign => {
            water_tick_if_waterlogged(level, state, pos);
            state
        }

        // `VegetationBlock.updateShape`: plants that cannot survive break.
        Class::Vegetation
        | Class::Azalea
        | Class::CactusFlower
        | Class::Crop
        | Class::DryVegetation
        | Class::FlowerBed
        | Class::LeafLitter
        | Class::LilyPad
        | Class::Mushroom
        | Class::NetherFungus
        | Class::NetherRoots
        | Class::NetherSprouts
        | Class::NetherWart
        | Class::Stem
        | Class::WitherRose
        | Class::Carpet
        | Class::Frogspawn
        | Class::SnowLayer => break_unless_survives(level, state, pos),

        // Break when the block they hang on or stand on (in a fixed direction) goes away.
        Class::Banner
        | Class::BasePressurePlate
        | Class::BaseTorch
        | Class::Cake
        | Class::CandleCake => break_if(level, state, pos, dir == Direction::Down),
        Class::SporeBlossom => break_if(level, state, pos, dir == Direction::Up),
        Class::Cocoa => break_if(level, state, pos, Some(dir) == state.get(FACING)),
        Class::WallBanner | Class::ShelfMushroom => {
            break_if(level, state, pos, Some(dir.opposite()) == state.get(FACING))
        }
        Class::WallTorch | Class::RedstoneWallTorch | Class::TripWireHook | Class::PistonHead => {
            break_if(level, state, pos, Some(dir.opposite()) == state.get(FACING))
        }
        Class::FaceAttachedHorizontalDirectional | Class::Grindstone => break_if(
            level,
            state,
            pos,
            face_connected_direction(state).opposite() == dir,
        ),

        // No `updateShape` override (only `rotate`/`mirror`), or not ported (see the module
        // documentation).
        Class::AbstractFurnace
        | Class::Barrel
        | Class::Beehive
        | Class::ChiseledBookShelf
        | Class::Command
        | Class::Crafter
        | Class::Dispenser
        | Class::EndPortalFrame
        | Class::FlowerPot
        | Class::Hopper
        | Class::HorizontalDirectional
        | Class::InfestedRotatedPillar
        | Class::Jigsaw
        | Class::Jukebox
        | Class::Lectern
        | Class::MovingPiston
        | Class::PistonBase
        | Class::Rod
        | Class::RotatedPillar
        | Class::ShulkerBox
        | Class::Skull
        | Class::Stonecutter
        | Class::Vault
        | Class::WallSkull => state,
        _ => classes::supported_shape(level, class, state, pos, dir, neighbour),
    }
}

/// `ticks.scheduleTick(pos, Fluids.WATER, ...)`.
fn water_tick(level: &mut impl BlockLevel, pos: BlockPos) {
    level.schedule_fluid_tick(pos, crate::fluid_water());
}

/// The water tick of `SimpleWaterloggedBlock`s: `if (state.getValue(WATERLOGGED))`.
fn water_tick_if_waterlogged(level: &mut impl BlockLevel, state: BlockState, pos: BlockPos) {
    if state.waterlogged() {
        water_tick(level, pos);
    }
}

/// `!state.canSurvive(level, pos) ? AIR : state`.
fn break_unless_survives(level: &impl BlockLevel, state: BlockState, pos: BlockPos) -> BlockState {
    if can_survive(level, state, pos) {
        state
    } else {
        AIR
    }
}

/// `condition && !state.canSurvive(level, pos) ? AIR : state`.
fn break_if(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    condition: bool,
) -> BlockState {
    if condition && !can_survive(level, state, pos) {
        AIR
    } else {
        state
    }
}

/// `if (!state.canSurvive(level, pos)) ticks.scheduleTick(pos, this, 1)`.
fn tick_unless_survives(level: &mut impl BlockLevel, state: BlockState, pos: BlockPos) {
    if !can_survive(level, state, pos) {
        level.schedule_block_tick(pos, state.block(), 1);
    }
}

/// `scheduleTick(pos, this, 60 + random.nextInt(40))` of corals.
fn schedule_coral_die_tick(level: &mut impl BlockLevel, state: BlockState, pos: BlockPos) {
    let delay = 60 + level.random_int(40);
    level.schedule_block_tick(pos, state.block(), delay);
}

/// `BaseCoralPlantTypeBlock.tryScheduleDieTick`.
fn try_schedule_coral_die_tick(level: &mut impl BlockLevel, state: BlockState, pos: BlockPos) {
    let has_water = state.waterlogged()
        || Direction::ALL
            .into_iter()
            .any(|d| tags().fluids.water.contains(level.fluid(pos.relative(d))));
    if !has_water {
        schedule_coral_die_tick(level, state, pos);
    }
}

/// `AbstractBedBlock.updateShape`.
fn bed(state: BlockState, dir: Direction, neighbour: BlockState) -> BlockState {
    let part = state.get(PART);
    let facing = state.get(FACING).unwrap_or(Direction::North);
    let towards_other_half = if part == Some(BedPart::Foot) {
        facing
    } else {
        facing.opposite()
    };
    if dir != towards_other_half {
        return state;
    }
    if neighbour.block() == state.block() && neighbour.get(PART) != part {
        state.set(OCCUPIED, neighbour.flag(OCCUPIED))
    } else {
        AIR
    }
}

/// `BellBlock.updateShape`.
fn bell(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    let attachment = state.get(ATTACHMENT);
    let connected = bell_connected_direction(state).opposite();
    if connected == dir
        && !can_survive(level, state, pos)
        && attachment != Some(BellAttachType::DoubleWall)
    {
        return AIR;
    }
    let facing = state.get(FACING).unwrap_or(Direction::North);
    if axis(dir) == axis(facing) {
        if attachment == Some(BellAttachType::DoubleWall)
            && !is_face_sturdy(neighbour, dir, SupportType::Full)
        {
            return state
                .set(ATTACHMENT, BellAttachType::SingleWall)
                .set(FACING, dir.opposite());
        }
        if attachment == Some(BellAttachType::SingleWall)
            && connected.opposite() == dir
            && is_face_sturdy(neighbour, facing, SupportType::Full)
        {
            return state.set(ATTACHMENT, BellAttachType::DoubleWall);
        }
    }
    state
}

/// `ChestBlock.chestCanConnectTo` (and `CopperChestBlock`'s override).
fn chest_can_connect_to(state: BlockState, other: BlockState) -> bool {
    if class_of(state) == Class::CopperChest {
        tags().blocks.copper_chests.contains(other) && other.has_property(CHEST_TYPE)
    } else {
        other.block() == state.block()
    }
}

/// `ChestBlock.updateShape`.
fn chest(
    level: &mut impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    water_tick_if_waterlogged(level, state, pos);
    if chest_can_connect_to(state, neighbour) && is_horizontal(dir) {
        let neighbour_type = neighbour.get(CHEST_TYPE);
        if state.get(CHEST_TYPE) == Some(ChestType::Single)
            && neighbour_type != Some(ChestType::Single)
            && state.get(FACING) == neighbour.get(FACING)
            && chest_connected_direction(neighbour) == dir.opposite()
        {
            let opposite = match neighbour_type {
                Some(ChestType::Left) => ChestType::Right,
                Some(ChestType::Right) => ChestType::Left,
                _ => ChestType::Single,
            };
            return state.set(CHEST_TYPE, opposite);
        }
    } else if chest_connected_direction(state) == dir {
        return state.set(CHEST_TYPE, ChestType::Single);
    }
    state
}

/// `DoorBlock.updateShape`.
fn door(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    let half = state
        .get(DOUBLE_BLOCK_HALF)
        .unwrap_or(DoubleBlockHalf::Lower);
    let lower = half == DoubleBlockHalf::Lower;
    if axis(dir) != Axis::Y || lower != (dir == Direction::Up) {
        break_if(level, state, pos, lower && dir == Direction::Down)
    } else if class_of(neighbour) == Class::Door && neighbour.get(DOUBLE_BLOCK_HALF) != Some(half) {
        neighbour.set(DOUBLE_BLOCK_HALF, half)
    } else {
        AIR
    }
}

/// `DoublePlantBlock.updateShape`.
fn double_plant(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    let half = state.get(DOUBLE_BLOCK_HALF);
    let lower = half == Some(DoubleBlockHalf::Lower);
    if axis(dir) != Axis::Y
        || lower != (dir == Direction::Up)
        || neighbour.block() == state.block() && neighbour.get(DOUBLE_BLOCK_HALF) != half
    {
        if lower && dir == Direction::Down && !can_survive(level, state, pos) {
            AIR
        } else {
            break_unless_survives(level, state, pos)
        }
    } else {
        AIR
    }
}

/// `Block.isExceptionForConnection`.
fn is_exception_for_connection(state: BlockState) -> bool {
    let block = state.block();
    class_of(state) == Class::Leaves
        || block == ids::BARRIER
        || block == ids::CARVED_PUMPKIN
        || block == ids::JACK_O_LANTERN
        || block == ids::MELON
        || block == ids::PUMPKIN
        || tags().blocks.shulker_boxes.contains(state)
}

/// `FenceGateBlock.connectsToDirection(state, direction)`.
fn fence_gate_connects_to(state: BlockState, direction: Direction) -> bool {
    class_of(state) == Class::FenceGate
        && state
            .get(FACING)
            .is_some_and(|facing| axis(facing) == axis(clockwise(direction)))
}

/// `FenceBlock.connectsTo(neighbour, faceSolid, direction)`.
fn fence_connects_to(
    fence: BlockState,
    neighbour: BlockState,
    face_solid: bool,
    direction: Direction,
) -> bool {
    let t = &tags().blocks;
    let same_fence = t.fences.contains(neighbour)
        && t.wooden_fences.contains(neighbour) == t.wooden_fences.contains(fence);
    !is_exception_for_connection(neighbour) && face_solid
        || same_fence
        || fence_gate_connects_to(neighbour, direction)
}

/// `WallBlock.connectsTo(neighbour, faceSolid, direction)`.
fn wall_connects_to(neighbour: BlockState, face_solid: bool, direction: Direction) -> bool {
    tags().blocks.walls.contains(neighbour)
        || !is_exception_for_connection(neighbour) && face_solid
        || class_of(neighbour) == Class::IronBars
        || fence_gate_connects_to(neighbour, direction)
}

/// `WallBlock.TEST_SHAPE_POST` in the plane of the face below the block above.
const WALL_POST: Rect = [7.0 / 16.0, 7.0 / 16.0, 9.0 / 16.0, 9.0 / 16.0];

/// `WallBlock.TEST_SHAPES_WALL` for north, east, south and west.
const WALL_SIDES: [Rect; 4] = [
    [7.0 / 16.0, 0.0, 9.0 / 16.0, 9.0 / 16.0],
    [7.0 / 16.0, 7.0 / 16.0, 1.0, 9.0 / 16.0],
    [7.0 / 16.0, 7.0 / 16.0, 9.0 / 16.0, 1.0],
    [0.0, 7.0 / 16.0, 9.0 / 16.0, 9.0 / 16.0],
];

/// `WallBlock.updateShape`.
fn wall(
    level: &mut impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    water_tick_if_waterlogged(level, state, pos);
    let connected = |d: Direction| state.get(wall_side_property(d)) != Some(WallSide::None);
    match dir {
        Direction::Down => state,
        Direction::Up => {
            let sides = HORIZONTAL.map(connected);
            wall_shape(state, neighbour, sides)
        }
        _ => {
            let opposite = dir.opposite();
            let sides = HORIZONTAL.map(|d| {
                if d == dir {
                    wall_connects_to(
                        neighbour,
                        is_face_sturdy(neighbour, opposite, SupportType::Full),
                        opposite,
                    )
                } else {
                    connected(d)
                }
            });
            let above = level.block(pos.above());
            wall_shape(state, above, sides)
        }
    }
}

/// `WallBlock.updateShape(level, state, topPos, topNeighbour, north, east, south, west)`.
fn wall_shape(state: BlockState, top: BlockState, sides: [bool; 4]) -> BlockState {
    let above = top.collision_shape();
    let covered = |test: Rect| face_covers(above, Direction::Down, test);
    let mut result = state;
    for (i, direction) in HORIZONTAL.into_iter().enumerate() {
        let side = if !sides[i] {
            WallSide::None
        } else if covered(WALL_SIDES[i]) {
            WallSide::Tall
        } else {
            WallSide::Low
        };
        result = result.set(wall_side_property(direction), side);
    }
    // `shouldRaisePost`.
    let raise = if class_of(top) == Class::Wall && top.flag(UP) {
        true
    } else {
        let [north, east, south, west] = HORIZONTAL.map(|d| result.get(wall_side_property(d)));
        let none = |v: Option<WallSide>| v == Some(WallSide::None);
        let corner = none(north) && none(south) && none(west) && none(east)
            || none(north) != none(south)
            || none(west) != none(east);
        if corner {
            true
        } else {
            let tall = |v: Option<WallSide>| v == Some(WallSide::Tall);
            let high_wall = tall(north) && tall(south) || tall(east) && tall(west);
            !high_wall && (tags().blocks.wall_post_override.contains(top) || covered(WALL_POST))
        }
    };
    result.set(UP, raise)
}

/// `StairBlock.getStairsShape`.
fn stairs_shape(level: &impl BlockLevel, state: BlockState, pos: BlockPos) -> StairsShape {
    let Some(facing) = state.get(FACING) else {
        return StairsShape::Straight;
    };
    let half = state.get(HALF);
    let is_stairs = |s: BlockState| class_of(s) == Class::Stair;
    // `canTakeShape`.
    let can_take_shape = |side: Direction| {
        let other = level.block(pos.relative(side));
        !is_stairs(other) || other.get(FACING) != Some(facing) || other.get(HALF) != half
    };
    let behind = level.block(pos.relative(facing));
    if is_stairs(behind)
        && behind.get(HALF) == half
        && let Some(behind_facing) = behind.get(FACING)
        && axis(behind_facing) != axis(facing)
        && can_take_shape(behind_facing.opposite())
    {
        return if behind_facing == counter_clockwise(facing) {
            StairsShape::OuterLeft
        } else {
            StairsShape::OuterRight
        };
    }

    let front = level.block(pos.relative(facing.opposite()));
    if is_stairs(front)
        && front.get(HALF) == half
        && let Some(front_facing) = front.get(FACING)
        && axis(front_facing) != axis(facing)
        && can_take_shape(front_facing)
    {
        return if front_facing == counter_clockwise(facing) {
            StairsShape::InnerLeft
        } else {
            StairsShape::InnerRight
        };
    }

    StairsShape::Straight
}

/// `BubbleColumnBlock.canOccupy(bubbleColumn, state)` for a state other than a bubble column.
fn bubble_column_can_occupy(state: BlockState) -> bool {
    let fluid = state.fluid_state();
    tags().fluids.bubble_column_can_occupy.contains(fluid)
        && class_of(state) == Class::Liquid
        && fluid.info().source
        && fluid.info().amount >= 8
}

/// `ConcretePowderBlock.concrete`: the concrete a powder hardens to.
#[inline]
pub fn concrete_of(state: BlockState) -> Option<BlockId> {
    BlockId::by_name(state.block().name().strip_suffix("_powder")?)
}

/// `ConcretePowderBlock.touchesLiquid`, including its reuse of the last tested position.
pub fn touches_liquid(level: &impl BlockLevel, pos: BlockPos) -> bool {
    let can_solidify = |s: BlockState| tags().fluids.water.contains(s.fluid_state());
    let mut test = pos;
    for direction in Direction::ALL {
        let current = level.block(test);
        if direction != Direction::Down || can_solidify(current) {
            test = pos.relative(direction);
            let state = level.block(test);
            if can_solidify(state)
                && !is_face_sturdy(state, direction.opposite(), SupportType::Full)
            {
                return true;
            }
        }
    }
    false
}

/// `FireBlock.getStateWithAge`: `BaseFireBlock.getState` with the age kept for fire.
pub fn fire_state_with_age(level: &impl BlockLevel, pos: BlockPos, age: i32) -> BlockState {
    let below_pos = pos.below();
    let below = level.block(below_pos);
    if tags().blocks.soul_fire_base_blocks.contains(below) {
        return ids::SOUL_FIRE.default_state();
    }
    // `FireBlock.getStateForPlacement(level, pos)`.
    let mut fire = ids::FIRE.default_state();
    if !can_burn(below)
        && !face_sturdy_at(level, below_pos, below, Direction::Up, SupportType::Full)
    {
        for direction in Direction::ALL {
            if direction != Direction::Down {
                let burns = can_burn(level.block(pos.relative(direction)));
                fire = fire.set(direction_property(direction), burns);
            }
        }
    }
    fire.set(AGE, age)
}

/// `GrowingPlantHeadBlock.updateShape`.
fn growing_plant_head(
    level: &mut impl BlockLevel,
    class: Class,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    let Some((growth, head, body)) = growing_plant(class) else {
        return state;
    };
    // `updateBodyAfterConvertedFromHead`: cave vines keep their berries.
    let to_body = |head_state: BlockState| {
        let body_state = body.default_state();
        if class == Class::CaveVines {
            body_state.set(BERRIES, head_state.flag(BERRIES))
        } else {
            body_state
        }
    };
    if dir == growth.opposite() {
        if can_survive(level, state, pos) {
            let ahead = level.block(pos.relative(growth));
            if ahead.is(head) || ahead.is(body) {
                return to_body(state);
            }
        } else {
            level.schedule_block_tick(pos, head, 1);
        }
    }
    if dir != growth || !neighbour.is(head) && !neighbour.is(body) {
        if class == Class::Kelp {
            water_tick(level, pos);
        }
        state
    } else {
        to_body(state)
    }
}

/// `GrowingPlantBodyBlock.updateShape`.
fn growing_plant_body(
    level: &mut impl BlockLevel,
    class: Class,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    let Some((growth, head, body)) = growing_plant(class) else {
        return state;
    };
    if dir == growth.opposite() && !can_survive(level, state, pos) {
        level.schedule_block_tick(pos, body, 1);
    }
    if dir == growth && !neighbour.is(body) && !neighbour.is(head) {
        // `headBlock.getStateForPlacement(random)`, then `updateHeadAfterConvertedFromBody`.
        let age = level.random_int(25);
        let head_state = head.default_state().set(AGE, age);
        return if class == Class::CaveVinesPlant {
            head_state.set(BERRIES, state.flag(BERRIES))
        } else {
            head_state
        };
    }
    if class == Class::KelpPlant {
        water_tick(level, pos);
    }
    state
}

/// `LeavesBlock.getDistanceAt(state)`.
fn leaves_distance_at(state: BlockState) -> i32 {
    if tags().blocks.prevents_nearby_leaf_decay.contains(state) {
        0
    } else if class_of(state) == Class::Leaves {
        state.get(DISTANCE).unwrap_or(7)
    } else {
        7
    }
}

/// `MossyCarpetBlock.getUpdatedState(state, level, pos, false)`.
fn mossy_carpet_updated_state(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
) -> BlockState {
    let base = state.flag(BOTTOM);
    let mut above: Option<BlockState> = None;
    let mut below: Option<BlockState> = None;
    let mut result = state;
    for direction in HORIZONTAL {
        let property = wall_side_property(direction);
        // `canSupportAtFace`: never up (only horizontal directions are asked here).
        let supported = can_attach_multiface(level.block(pos.relative(direction)), direction);
        let mut side = if supported {
            if base {
                WallSide::Low
            } else {
                state.get(property).unwrap_or(WallSide::None)
            }
        } else {
            WallSide::None
        };
        if side == WallSide::Low {
            let above_state = *above.get_or_insert_with(|| level.block(pos.above()));
            if above_state.is(ids::PALE_MOSS_CARPET)
                && above_state.get(property) != Some(WallSide::None)
                && !above_state.flag(BOTTOM)
            {
                side = WallSide::Tall;
            }
            if !base {
                let below_state = *below.get_or_insert_with(|| level.block(pos.below()));
                if below_state.is(ids::PALE_MOSS_CARPET)
                    && below_state.get(property) == Some(WallSide::None)
                {
                    side = WallSide::None;
                }
            }
        }
        result = result.set(property, side);
    }
    result
}

/// `VineBlock.getUpdatedState`.
pub(crate) fn vine_updated_state(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
) -> BlockState {
    let above_pos = pos.above();
    let mut result = state;
    if result.flag(UP) {
        result = result.set(
            UP,
            can_attach_multiface(level.block(above_pos), Direction::Down),
        );
    }
    let mut above: Option<BlockState> = None;
    for direction in HORIZONTAL {
        let property = direction_property(direction);
        if result.flag(property) {
            // `canSupportAtFace`, then the vine above as a fallback (both test the same).
            let supported = can_attach_multiface(level.block(pos.relative(direction)), direction)
                || {
                    let above_state = *above.get_or_insert_with(|| level.block(above_pos));
                    above_state.is(ids::VINE) && above_state.flag(property)
                };
            result = result.set(property, supported);
        }
    }
    result
}

/// `NoteBlock.setInstrument`.
fn note_block_instrument(level: &impl BlockLevel, state: BlockState, pos: BlockPos) -> BlockState {
    let instrument = |s: BlockState| INSTRUMENTS[usize::from(s.misc().instrument)];
    // `NoteBlockInstrument.worksAboveNoteBlock`: mob heads and custom heads.
    let works_above = |name: &str| {
        matches!(
            name,
            "zombie"
                | "skeleton"
                | "creeper"
                | "dragon"
                | "wither_skeleton"
                | "piglin"
                | "custom_head"
        )
    };
    let value =
        |name: &str| NoteBlockInstrument::from_name(name).unwrap_or(NoteBlockInstrument::Harp);
    let above = instrument(level.block(pos.above()));
    if works_above(above) {
        return state.set(INSTRUMENT, value(above));
    }
    let below = instrument(level.block(pos.below()));
    state.set(
        INSTRUMENT,
        if works_above(below) {
            NoteBlockInstrument::Harp
        } else {
            value(below)
        },
    )
}

/// `PotentSulfurBlock.validBlockState` (without the geyser countdown reset of its block
/// entity).
fn potent_sulfur_state(level: &impl BlockLevel, state: BlockState, pos: BlockPos) -> BlockState {
    if !is_water_source(level.fluid(pos.above())) {
        return state.set(POTENT_SULFUR_STATE, PotentSulfurState::Dry);
    }
    let below = level.block(pos.below());
    let fluid = below.fluid_state();
    let source_if_fluid = fluid.is_empty() || fluid.info().source;
    let t = &tags().blocks;
    if t.causes_continuous_geyser_eruptions.contains(below) && source_if_fluid {
        state.set(POTENT_SULFUR_STATE, PotentSulfurState::Continuous)
    } else if t.causes_periodic_geyser_eruptions.contains(below) && source_if_fluid {
        if state.get(POTENT_SULFUR_STATE) == Some(PotentSulfurState::Erupting) {
            state
        } else {
            state.set(POTENT_SULFUR_STATE, PotentSulfurState::Dormant)
        }
    } else {
        state.set(POTENT_SULFUR_STATE, PotentSulfurState::Wet)
    }
}

/// `DiodeBlock.getAlternateSignal` of a repeater (`sideInputDiodesOnly`): the strongest
/// signal a diode beside it outputs towards it.
fn repeater_alternate_signal(level: &impl BlockLevel, pos: BlockPos, facing: Direction) -> i32 {
    [clockwise(facing), counter_clockwise(facing)]
        .into_iter()
        .map(|side| {
            let side_pos = pos.relative(side);
            let other = level.block(side_pos);
            let output = match class_of(other) {
                Class::Repeater => 15,
                Class::Comparator => level.comparator_output(side_pos),
                _ => return 0,
            };
            // `DiodeBlock.getSignal`: `ownSignal` towards its facing.
            if other.get(FACING) == Some(side) && other.flag(POWERED) {
                output
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0)
}

/// `RedstoneWireBlock.updateShape`.
fn redstone_wire(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    match dir {
        Direction::Down => {
            if redstone_wire_can_survive_on(level, pos.below(), neighbour) {
                state
            } else {
                AIR
            }
        }
        Direction::Up => wire_connection_state(level, state, pos),
        _ => {
            let w = wire_properties();
            let property = w.side_of(dir);
            let side = w.side_index(wire_connecting_side(
                level,
                pos,
                dir,
                wire_can_connect_up(level, pos),
            ));
            let is_cross = HORIZONTAL.into_iter().all(|d| w.connected(state, d));
            if (side != w.none) == (property.index(state) != w.none) && !is_cross {
                property.with_index(state, side)
            } else {
                let cross = property.with_index(wire_with_sides(state, w.side), side);
                wire_connection_state(level, cross, pos)
            }
        }
    }
}

/// The wire with power of `state` and every side set to the side value `side` (`crossState`
/// for `side`).
fn wire_with_sides(state: BlockState, side: u16) -> BlockState {
    let w = wire_properties();
    let power = w.power.index(state);
    let wire = HORIZONTAL
        .into_iter()
        .fold(ids::REDSTONE_WIRE.default_state(), |s, d| {
            w.side_of(d).with_index(s, side)
        });
    w.power.with_index(wire, power)
}

/// `!level.getBlockState(pos.above()).isRedstoneConductor(level, pos)`.
fn wire_can_connect_up(level: &impl BlockLevel, pos: BlockPos) -> bool {
    !level.block(pos.above()).has(flags::REDSTONE_CONDUCTOR)
}

/// `BlockState.shouldRedstoneWireConnectTo(level, pos, direction)`.
pub fn should_wire_connect_to(state: BlockState, direction: Option<Direction>) -> bool {
    match class_of(state) {
        Class::RedstoneWire => true,
        Class::Repeater => {
            let facing = state.get(FACING);
            direction.is_some()
                && (facing == direction || facing.map(Direction::opposite) == direction)
        }
        Class::Observer => direction.is_some() && state.get(FACING) == direction,
        _ => state.has(flags::SIGNAL_SOURCE) && direction.is_some(),
    }
}

/// `RedstoneWireBlock.getConnectingSide(level, pos, direction, canConnectUp)`.
pub fn wire_connecting_side(
    level: &impl BlockLevel,
    pos: BlockPos,
    direction: Direction,
    can_connect_up: bool,
) -> RedstoneSide {
    let side_pos = pos.relative(direction);
    let side = level.block(side_pos);
    if can_connect_up {
        let placeable_above = class_of(side) == Class::TrapDoor
            || redstone_wire_can_survive_on(level, side_pos, side);
        if placeable_above && should_wire_connect_to(level.block(side_pos.above()), None) {
            return if face_sturdy_at(
                level,
                side_pos,
                side,
                direction.opposite(),
                SupportType::Full,
            ) {
                RedstoneSide::Up
            } else {
                RedstoneSide::Side
            };
        }
    }
    if !should_wire_connect_to(side, Some(direction))
        && (side.has(flags::REDSTONE_CONDUCTOR)
            || !should_wire_connect_to(level.block(side_pos.below()), None))
    {
        RedstoneSide::None
    } else {
        RedstoneSide::Side
    }
}

/// `RedstoneWireBlock.getConnectionState`.
pub fn wire_connection_state(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
) -> BlockState {
    debug_assert!(state.is(ids::REDSTONE_WIRE));
    let w = wire_properties();
    let is_dot = |s: BlockState| HORIZONTAL.into_iter().all(|d| !w.connected(s, d));
    let was_dot = is_dot(state);
    // `getMissingConnections` on the default state with the power of `state`.
    let can_connect_up = wire_can_connect_up(level, pos);
    let mut result = wire_with_sides(state, w.none);
    for direction in HORIZONTAL {
        let side = wire_connecting_side(level, pos, direction, can_connect_up);
        result = w.side_of(direction).with_index(result, w.side_index(side));
    }
    if was_dot && is_dot(result) {
        return result;
    }
    let (north, south, east, west) = (
        w.connected(result, Direction::North),
        w.connected(result, Direction::South),
        w.connected(result, Direction::East),
        w.connected(result, Direction::West),
    );
    let north_south_empty = !north && !south;
    let east_west_empty = !east && !west;
    for (direction, missing) in [
        (Direction::West, !west && north_south_empty),
        (Direction::East, !east && north_south_empty),
        (Direction::North, !north && east_west_empty),
        (Direction::South, !south && east_west_empty),
    ] {
        if missing {
            result = w.side_of(direction).with_index(result, w.side);
        }
    }
    result
}

/// `SpeleothemBlock.updateShape`.
fn speleothem(
    level: &mut impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
) -> BlockState {
    water_tick_if_waterlogged(level, state, pos);
    if !matches!(dir, Direction::Up | Direction::Down) {
        return state;
    }
    let Some(tip) = state.get(VERTICAL_DIRECTION) else {
        return state;
    };
    if tip == Direction::Down && level.has_block_tick(pos, state.block()) {
        return state;
    }
    if dir == tip.opposite() && !can_survive(level, state, pos) {
        level.schedule_block_tick(
            pos,
            state.block(),
            if tip == Direction::Down { 2 } else { 1 },
        );
        return state;
    }
    let merge = state.get(THICKNESS) == Some(DripstoneThickness::TipMerge);
    state.set(
        THICKNESS,
        speleothem_thickness(level, state, pos, tip, merge),
    )
}

/// `SpeleothemBlock.calculateSpeleothemThickness`.
fn speleothem_thickness(
    level: &impl BlockLevel,
    state: BlockState,
    pos: BlockPos,
    tip: Direction,
    merge_opposing_tips: bool,
) -> DripstoneThickness {
    let base = tip.opposite();
    let in_front = level.block(pos.relative(tip));
    if is_speleothem_with_direction(in_front, base) && in_front.block() == state.block() {
        if !merge_opposing_tips && in_front.get(THICKNESS) != Some(DripstoneThickness::TipMerge) {
            DripstoneThickness::Tip
        } else {
            DripstoneThickness::TipMerge
        }
    } else if !is_speleothem_with_direction(in_front, tip) {
        DripstoneThickness::Tip
    } else {
        let front_thickness = in_front.get(THICKNESS);
        if front_thickness != Some(DripstoneThickness::Tip)
            && front_thickness != Some(DripstoneThickness::TipMerge)
        {
            let behind = level.block(pos.relative(base));
            if is_speleothem_with_direction(behind, tip) {
                DripstoneThickness::Middle
            } else {
                DripstoneThickness::Base
            }
        } else {
            DripstoneThickness::Frustum
        }
    }
}
