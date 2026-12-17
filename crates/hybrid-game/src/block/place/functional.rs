//! Redstone components, workstations, containers with a facing, technical and fluid-like
//! blocks.
//!
//! Neighbour redstone signals (`SignalGetter.hasNeighborSignal`, used by lamps and crafters) come
//! from the level when the reader has one (`BlockReader::level_neighbor_signal`); the repeater
//! lock only needs diode states.

use hybrid_base::{BlockPos, Direction};
use hybrid_block::direction_property;
use hybrid_data::block::property::{
    ENABLED, EXTENDED, EYE, FACING, HAS_BOOK, INSTRUMENT, LIT, LOCKED, ORIENTATION, PISTON_TYPE,
    PLAYLIST_MODE, RAIL_SHAPE, SIGNAL_FIRE, TRIGGERED, WATERLOGGED,
};
use hybrid_data::block::values::{
    self, FrontAndTop, NoteBlockInstrument, PistonType, RailShape,
};
use hybrid_data::block::{BlockId, BlockKind, BlockState, flags, ids};

use super::signal;
use super::tags;
use super::util::{self, DirExt, HORIZONTAL, StateExt, Support};
use super::{BlockReader, PlaceContext};

/// `getStateForPlacement` of the kinds of this group (no survival check).
#[allow(
    clippy::unnecessary_wraps,
    reason = "same signature as its siblings; Vanilla's counterpart may return null"
)]
pub(super) fn state_for_placement(
    game_data: Option<&hybrid_gamedata::GameData>,
    block: BlockId,
    ctx: &PlaceContext,
    level: &dyn BlockReader,
) -> Option<BlockState> {
    use BlockKind as K;
    let default = block.default_state();
    let pos = ctx.pos;
    let state = match block.info().kind {
        K::RedstoneWireBlock => wire_placement_state(default, pos, level),
        // `DiodeBlock.getStateForPlacement`, plus the repeater's lock.
        K::RepeaterBlock => {
            let state = default.set(FACING, ctx.horizontal_direction().opposite());
            state.set(LOCKED, repeater_locked(state, pos, level))
        }
        K::ComparatorBlock => default.set(FACING, ctx.horizontal_direction().opposite()),
        K::JukeboxBlock => default.set(
            PLAYLIST_MODE,
            level
                .level()
                .is_some_and(|l| crate::block::jukebox::is_in_playlist_mode(l, pos)),
        ),
        // `ObserverBlock`: the nearest looking direction (opposite of the opposite).
        K::ObserverBlock => default.set(FACING, ctx.nearest_looking_direction()),
        K::PistonBaseBlock => default
            .set(FACING, ctx.nearest_looking_direction().opposite())
            .set(EXTENDED, false),
        K::DispenserBlock | K::DropperBlock | K::CommandBlock | K::BarrelBlock => {
            default.set(FACING, ctx.nearest_looking_direction().opposite())
        }
        K::CrafterBlock => {
            let front = ctx.nearest_looking_direction().opposite();
            let top = match front {
                Direction::Down => ctx.horizontal_direction().opposite(),
                Direction::Up => ctx.horizontal_direction(),
                _ => Direction::Up,
            };
            default
                .set(ORIENTATION, front_and_top(front, top))
                .set(TRIGGERED, signal::has_neighbor_signal(level, pos))
        }
        K::HopperBlock => {
            let direction = ctx.face.opposite();
            let facing = if direction.is_vertical() {
                Direction::Down
            } else {
                direction
            };
            default.set(FACING, facing).set(ENABLED, true)
        }
        // `BaseRailBlock.getStateForPlacement`.
        K::RailBlock | K::PoweredRailBlock | K::DetectorRailBlock => {
            let direction = ctx.horizontal_direction();
            let east_west = matches!(direction, Direction::East | Direction::West);
            default
                .set(
                    RAIL_SHAPE,
                    if east_west {
                        RailShape::EastWest
                    } else {
                        RailShape::NorthSouth
                    },
                )
                .set(WATERLOGGED, util::is_water_source(level, pos))
        }
        // The book flag of game masters' items with block entity data: the player's placement.
        K::LecternBlock => default
            .set(FACING, ctx.horizontal_direction().opposite())
            .set(HAS_BOOK, false),
        K::NoteBlock => note_block_instrument(default, pos, level),
        K::RedstoneLampBlock => default.set(LIT, signal::has_neighbor_signal(level, pos)),
        K::JigsawBlock => {
            let front = ctx.face;
            let top = if front.is_vertical() {
                ctx.horizontal_direction().opposite()
            } else {
                Direction::Up
            };
            default.set(ORIENTATION, front_and_top(front, top))
        }
        K::SculkSensorBlock | K::SculkShriekerBlock => {
            default.set(WATERLOGGED, util::is_water_source(level, pos))
        }
        K::CalibratedSculkSensorBlock => default
            .set(WATERLOGGED, util::is_water_source(level, pos))
            .set(FACING, ctx.horizontal_direction()),
        K::FurnaceBlock
        | K::BlastFurnaceBlock
        | K::SmokerBlock
        | K::BeehiveBlock
        | K::ChiseledBookShelfBlock
        | K::LoomBlock
        | K::StonecutterBlock
        | K::CarvedPumpkinBlock
        | K::VaultBlock => default.set(FACING, ctx.horizontal_direction().opposite()),
        K::EndPortalFrameBlock => default
            .set(FACING, ctx.horizontal_direction().opposite())
            .set(EYE, false),
        K::CampfireBlock => {
            let water = util::is_water_source(level, pos);
            default
                .set(WATERLOGGED, water)
                .set(
                    SIGNAL_FIRE,
                    level.state(util::below(pos)).is(ids::HAY_BLOCK),
                )
                .set(LIT, !water)
                .set(FACING, ctx.horizontal_direction())
        }
        K::ShulkerBoxBlock => default.set(FACING, ctx.face),
        K::FireBlock => fire_state(level, pos),
        // `BaseFireBlock.getStateForPlacement` → `BaseFireBlock.getState`.
        K::SoulFireBlock => base_fire_state(game_data, level, pos),
        // No `getStateForPlacement` of their own (`Block.defaultBlockState()`); the test block's
        // mode from the item's block state component is the caller's.
        _ => default,
    };
    Some(state)
}

/// `canSurvive` of the kinds of this group.
pub(super) fn can_survive(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
) -> bool {
    use BlockKind as K;
    let below = util::below(pos);
    match state.kind() {
        K::RedstoneWireBlock => wire_can_survive_on(level.state(below)),
        // `DiodeBlock.canSurviveOn`.
        K::RepeaterBlock | K::ComparatorBlock => {
            util::sturdy(level, below, Direction::Up, Support::Rigid)
        }
        K::RailBlock | K::PoweredRailBlock | K::DetectorRailBlock => {
            util::can_support_rigid_block(level, below)
        }
        K::PressurePlateBlock | K::WeightedPressurePlateBlock => {
            util::can_support_rigid_block(level, below)
                || util::can_support_center(data, level, below, Direction::Up)
        }
        K::PistonHeadBlock => {
            let Some(facing) = state.get(FACING) else {
                return false;
            };
            let base = level.state(pos.relative(facing.opposite()));
            is_fitting_piston_base(state, base)
                || (base.is(ids::MOVING_PISTON) && base.get(FACING) == Some(facing))
        }
        K::FireBlock => {
            util::sturdy(level, below, Direction::Up, Support::Full)
                || is_valid_fire_location(level, pos)
        }
        K::SoulFireBlock => tags::SOUL_FIRE_BASE_BLOCKS.has(data, level.state(below)),
        K::BubbleColumnBlock => {
            let below_state = level.state(below);
            below_state.is(ids::BUBBLE_COLUMN)
                || tags::ENABLES_BUBBLE_COLUMN_PUSH_UP.has(data, below_state)
                || tags::ENABLES_BUBBLE_COLUMN_DRAG_DOWN.has(data, below_state)
        }
        _ => true,
    }
}

/// `canBeReplaced(state, context)` of the kinds of this group: none overrides it.
pub(super) fn can_be_replaced(state: BlockState, ctx: &PlaceContext) -> bool {
    util::default_can_be_replaced(state, ctx)
}

/// Blocks placed with `state`: none in this group (pistons extending, diodes and crafters
/// scheduling ticks and command blocks reading their signal are behaviour, not placement).
pub(super) fn placed_extra(
    _state: BlockState,
    _pos: BlockPos,
    _ctx: &PlaceContext,
    _level: &dyn BlockReader,
    _out: &mut Vec<(BlockPos, BlockState)>,
) {
}

/// Blocks changed when a player breaks `state` (`playerWillDestroy`): a piston head broken in
/// creative removes its base without drops (`level.destroyBlock(basePos, false)`, flags 3).
pub(super) fn destroy_extra(
    state: BlockState,
    pos: BlockPos,
    level: &dyn BlockReader,
    creative: bool,
    out: &mut Vec<(BlockPos, BlockState)>,
) {
    if state.kind() == BlockKind::PistonHeadBlock && creative {
        let Some(facing) = state.get(FACING) else {
            return;
        };
        let base_pos = pos.relative(facing.opposite());
        let base = level.state(base_pos);
        if is_fitting_piston_base(state, base) {
            // `destroyBlock` leaves the base's fluid; piston bases hold none.
            out.push((base_pos, base.fluid_state().block_state()));
        }
    }
}

/// `PistonHeadBlock.isFittingBase`.
fn is_fitting_piston_base(head: BlockState, base: BlockState) -> bool {
    let base_block = if head.get(PISTON_TYPE) == Some(PistonType::Sticky) {
        ids::STICKY_PISTON
    } else {
        ids::PISTON
    };
    base.is(base_block)
        && base.flag(EXTENDED)
        && base.get(FACING).is_some()
        && base.get(FACING) == head.get(FACING)
}

/// `FrontAndTop.fromFrontAndTop(front, top).getSerializedName()`.
fn front_and_top(front: Direction, top: Direction) -> FrontAndTop {
    use Direction as D;
    match (front, top) {
        (D::Down, D::East) => FrontAndTop::DownEast,
        (D::Down, D::North) => FrontAndTop::DownNorth,
        (D::Down, D::South) => FrontAndTop::DownSouth,
        (D::Down, D::West) => FrontAndTop::DownWest,
        (D::Up, D::East) => FrontAndTop::UpEast,
        (D::Up, D::North) => FrontAndTop::UpNorth,
        (D::Up, D::South) => FrontAndTop::UpSouth,
        (D::Up, D::West) => FrontAndTop::UpWest,
        (D::West, _) => FrontAndTop::WestUp,
        (D::East, _) => FrontAndTop::EastUp,
        (D::North, _) => FrontAndTop::NorthUp,
        (D::South, _) => FrontAndTop::SouthUp,
        // Vertical front with a vertical top does not exist; Vanilla's lookup yields null.
        (D::Down, _) => FrontAndTop::DownNorth,
        (D::Up, _) => FrontAndTop::UpNorth,
    }
}

/// `NoteBlock.setInstrument`: the instrument of the block above if it is a mob head, else the
/// one below (a head below plays the harp).
fn note_block_instrument(state: BlockState, pos: BlockPos, level: &dyn BlockReader) -> BlockState {
    let value =
        |name: &str| NoteBlockInstrument::from_name(name).unwrap_or(NoteBlockInstrument::Harp);
    let above = instrument(level.state(util::above(pos)));
    if works_above_note_block(above) {
        return state.set(INSTRUMENT, value(above));
    }
    let below = instrument(level.state(util::below(pos)));
    state.set(
        INSTRUMENT,
        if works_above_note_block(below) {
            NoteBlockInstrument::Harp
        } else {
            value(below)
        },
    )
}

/// `BlockState.instrument()` as its serialized name.
fn instrument(state: BlockState) -> &'static str {
    hybrid_data::block::INSTRUMENTS
        .get(usize::from(state.misc().instrument))
        .copied()
        .unwrap_or("harp")
}

/// `NoteBlockInstrument.worksAboveNoteBlock`: mob heads and custom heads.
fn works_above_note_block(instrument: &str) -> bool {
    matches!(
        instrument,
        "zombie" | "skeleton" | "creeper" | "dragon" | "wither_skeleton" | "piglin" | "custom_head"
    )
}

// ---------------------------------------------------------------------------------------------
// Fire

/// Blocks that `FireBlock.bootStrap` makes flammable (all with ignite odds above zero), sorted
/// block ids.
static FLAMMABLE: &[u16] = &[
    13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61,
    63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86,
    87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107,
    135, 140, 141, 142, 143, 144, 145, 146, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161,
    162, 163, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180,
    181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 200,
    201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212, 213, 214, 220, 221, 223, 224, 225,
    226, 228, 229, 230, 231, 232, 233, 234, 244, 329, 333, 416, 417, 419, 455, 456, 457, 569, 570,
    571, 572, 573, 574, 575, 576, 591, 592, 593, 594, 595, 596, 597, 598, 599, 600, 601, 602, 603,
    604, 605, 606, 607, 609, 611, 612, 613, 614, 615, 616, 653, 654, 655, 656, 657, 658, 659, 660,
    661, 662, 663, 664, 682, 683, 684, 685, 686, 687, 688, 689, 690, 691, 692, 693, 694, 695, 696,
    697, 698, 699, 700, 701, 722, 834, 882, 927, 935, 951, 999, 1000, 1001, 1002, 1225, 1226, 1227,
    1228, 1229, 1231, 1232, 1233, 1235, 1236, 1237, 1238, 1278, 1279, 1280, 1281, 1282, 1285,
];

/// `FireBlock.canBurn`: flammable and not waterlogged.
fn can_burn(state: BlockState) -> bool {
    !state.flag(WATERLOGGED) && FLAMMABLE.binary_search(&state.block().0).is_ok()
}

/// `FireBlock.isValidFireLocation`.
fn is_valid_fire_location(level: &dyn BlockReader, pos: BlockPos) -> bool {
    Direction::ALL
        .iter()
        .any(|d| can_burn(level.state(pos.relative(*d))))
}

/// `FireBlock.getStateForPlacement(level, pos)`.
fn fire_state(level: &dyn BlockReader, pos: BlockPos) -> BlockState {
    let below = util::below(pos);
    let below_state = level.state(below);
    let default = ids::FIRE.default_state();
    if can_burn(below_state) || below_state.sturdy(Direction::Up, Support::Full) {
        return default;
    }
    let mut state = default;
    for direction in Direction::ALL {
        if direction != Direction::Down {
            state = state.set(
                direction_property(direction),
                can_burn(level.state(pos.relative(direction))),
            );
        }
    }
    state
}

/// `BaseFireBlock.getState(level, pos)`: soul fire on soul fire bases, else fire.
pub(crate) fn base_fire_state(
    data: Option<&hybrid_gamedata::GameData>,
    level: &dyn BlockReader,
    pos: BlockPos,
) -> BlockState {
    if tags::SOUL_FIRE_BASE_BLOCKS.has(data, level.state(util::below(pos))) {
        ids::SOUL_FIRE.default_state()
    } else {
        fire_state(level, pos)
    }
}

// ---------------------------------------------------------------------------------------------
// Redstone wire

/// A `RedstoneSide`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RedstoneSide {
    None,
    Side,
    Up,
}

impl RedstoneSide {
    fn value(self) -> values::RedstoneSide {
        match self {
            Self::None => values::RedstoneSide::None,
            Self::Side => values::RedstoneSide::Side,
            Self::Up => values::RedstoneSide::Up,
        }
    }

    fn of(value: Option<values::RedstoneSide>) -> Self {
        match value {
            Some(values::RedstoneSide::Side) => Self::Side,
            Some(values::RedstoneSide::Up) => Self::Up,
            _ => Self::None,
        }
    }

    pub(super) fn connected(self) -> bool {
        self != Self::None
    }
}

/// The four sides of a wire in [`HORIZONTAL`] order (north, east, south, west).
pub(super) type Sides = [RedstoneSide; 4];

pub(super) fn wire_sides(state: BlockState) -> Sides {
    HORIZONTAL.map(|d| RedstoneSide::of(state.get(util::wire_side_property(d))))
}

fn with_sides(state: BlockState, sides: Sides) -> BlockState {
    let mut state = state;
    for (direction, side) in HORIZONTAL.iter().zip(sides) {
        state = state.set(util::wire_side_property(*direction), side.value());
    }
    state
}

pub(super) fn horizontal_index(direction: Direction) -> usize {
    match direction {
        Direction::North => 0,
        Direction::East => 1,
        Direction::South => 2,
        _ => 3,
    }
}

/// `RedstoneWireBlock.canSurviveOn`.
fn wire_can_survive_on(state: BlockState) -> bool {
    state.sturdy(Direction::Up, Support::Full) || state.is(ids::HOPPER)
}

/// `RedstoneWireBlock.getStateForPlacement`: the connection state of the cross state.
fn wire_placement_state(default: BlockState, pos: BlockPos, level: &dyn BlockReader) -> BlockState {
    let sides = wire_connection_sides([RedstoneSide::Side; 4], level, pos);
    with_sides(default, sides)
}

/// `RedstoneWireBlock.getConnectionState` on the sides of a wire.
pub(super) fn wire_connection_sides(
    current: Sides,
    level: &dyn BlockReader,
    pos: BlockPos,
) -> Sides {
    let was_dot = current.iter().all(|s| !s.connected());
    // `getMissingConnections` on the default state (all sides none).
    let can_connect_up = !level.state(util::above(pos)).is_redstone_conductor();
    let mut sides = [RedstoneSide::None; 4];
    for (i, direction) in HORIZONTAL.iter().enumerate() {
        sides[i] = wire_connecting_side(level, pos, *direction, can_connect_up);
    }
    let is_dot = sides.iter().all(|s| !s.connected());
    if was_dot && is_dot {
        return sides;
    }
    let [north, east, south, west] = sides.map(RedstoneSide::connected);
    let north_south_empty = !north && !south;
    let east_west_empty = !east && !west;
    if !west && north_south_empty {
        sides[3] = RedstoneSide::Side;
    }
    if !east && north_south_empty {
        sides[1] = RedstoneSide::Side;
    }
    if !north && east_west_empty {
        sides[0] = RedstoneSide::Side;
    }
    if !south && east_west_empty {
        sides[2] = RedstoneSide::Side;
    }
    sides
}

/// `RedstoneWireBlock.getConnectingSide(level, pos, direction, canConnectUp)`.
fn wire_connecting_side(
    level: &dyn BlockReader,
    pos: BlockPos,
    direction: Direction,
    can_connect_up: bool,
) -> RedstoneSide {
    let relative_pos = pos.relative(direction);
    let relative = level.state(relative_pos);
    if can_connect_up {
        let placeable_above = matches!(
            relative.kind(),
            BlockKind::TrapDoorBlock | BlockKind::WeatheringCopperTrapDoorBlock
        ) || wire_can_survive_on(relative);
        if placeable_above && should_wire_connect_to(level.state(util::above(relative_pos)), None) {
            return if relative.sturdy(direction.opposite(), Support::Full) {
                RedstoneSide::Up
            } else {
                RedstoneSide::Side
            };
        }
    }
    if !should_wire_connect_to(relative, Some(direction))
        && (relative.is_redstone_conductor()
            || !should_wire_connect_to(level.state(util::below(relative_pos)), None))
    {
        RedstoneSide::None
    } else {
        RedstoneSide::Side
    }
}

/// `BlockState.shouldRedstoneWireConnectTo(level, pos, direction)`.
fn should_wire_connect_to(state: BlockState, direction: Option<Direction>) -> bool {
    match state.kind() {
        BlockKind::RedstoneWireBlock => true,
        BlockKind::RepeaterBlock => {
            let facing = state.get(FACING);
            direction.is_some()
                && (facing == direction || facing.map(Direction::opposite) == direction)
        }
        BlockKind::ObserverBlock => direction.is_some() && state.get(FACING) == direction,
        _ => state.has(flags::SIGNAL_SOURCE) && direction.is_some(),
    }
}

/// `RepeaterBlock.isLocked`: a powered diode pointing into either side.
fn repeater_locked(state: BlockState, pos: BlockPos, level: &dyn BlockReader) -> bool {
    let Some(facing) = state.get(FACING) else {
        return false;
    };
    [facing.clockwise(), facing.counter_clockwise()]
        .into_iter()
        .any(|side| {
            // `getControlInputSignal(pos, side, onlyDiodes = true)`.
            let side_pos = pos.relative(side);
            let side_state = level.state(side_pos);
            matches!(
                side_state.kind(),
                BlockKind::RepeaterBlock | BlockKind::ComparatorBlock
            ) && signal::direct_signal(side_state, level, side_pos, side) > 0
        })
}

#[cfg(test)]
mod tests {
    use hybrid_base::{BlockPos, Direction};
    use hybrid_data::block::property::{EXTENDED, FACING, POWERED};

    use super::super::state_for_placement;
    use super::super::tests::*;

    fn ground() -> (TestLevel, BlockPos) {
        let mut level = TestLevel::new();
        let pos = BlockPos::new(0, 64, 0);
        level.set_block(pos, "stone");
        (level, pos)
    }

    #[test]
    fn furnace_faces_the_player() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let (level, pos) = ground();
        for (yaw, facing) in [
            (0.0, "north"),
            (90.0, "east"),
            (180.0, "south"),
            (-90.0, "west"),
            (44.9, "north"),
            (45.1, "east"),
            (-135.1, "south"),
        ] {
            let c = ctx(&level, "furnace", pos, Direction::Up, yaw, 30.0);
            assert_state(
                state_for_placement(game_data, &c, &level),
                "furnace",
                &[("facing", facing), ("lit", "false")],
            );
        }
    }

    #[test]
    fn piston_faces_the_player() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let (level, pos) = ground();
        // Looking down: the nearest direction is down, the piston faces up.
        let c = ctx(&level, "piston", pos, Direction::Up, 10.0, 80.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "piston",
            &[("facing", "up"), ("extended", "false")],
        );
        // Looking horizontally south: the piston faces north (towards the player).
        let c = ctx(&level, "sticky_piston", pos, Direction::Up, 0.0, 10.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "sticky_piston",
            &[("facing", "north")],
        );
    }

    #[test]
    fn observer_faces_away() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let (level, pos) = ground();
        let c = ctx(&level, "observer", pos, Direction::Up, 0.0, 10.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "observer",
            &[("facing", "south")],
        );
    }

    #[test]
    fn redstone_wire_connects_to_wire() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let (mut level, pos) = ground();
        // A lone wire is a cross.
        let c = ctx(&level, "redstone", pos, Direction::Up, 0.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "redstone_wire",
            &[
                ("north", "side"),
                ("east", "side"),
                ("south", "side"),
                ("west", "side"),
            ],
        );
        // With a wire to the east: a line east-west.
        level.set_block(BlockPos::new(1, 64, 0), "stone");
        level.set_block(BlockPos::new(1, 65, 0), "redstone_wire");
        let c = ctx(&level, "redstone", pos, Direction::Up, 0.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "redstone_wire",
            &[
                ("north", "none"),
                ("east", "side"),
                ("south", "none"),
                ("west", "side"),
            ],
        );
        // A wire one block up on a stone block to the north: climbs up.
        level.set_block(BlockPos::new(0, 65, -1), "stone");
        level.set_block(BlockPos::new(0, 66, -1), "redstone_wire");
        let c = ctx(&level, "redstone", pos, Direction::Up, 0.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "redstone_wire",
            &[("north", "up"), ("east", "side"), ("south", "none")],
        );
        // Not on air.
        let c = ctx(
            &level,
            "redstone",
            BlockPos::new(5, 70, 5),
            Direction::Up,
            0.0,
            60.0,
        );
        assert_eq!(state_for_placement(game_data, &c, &level), None);
    }

    #[test]
    fn repeater_faces_away_and_locks() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let (mut level, pos) = ground();
        let c = ctx(&level, "repeater", pos, Direction::Up, 90.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "repeater",
            &[("facing", "east"), ("locked", "false")],
        );
        // A powered repeater pointing into the side (its input to the north) locks it.
        let side = block("repeater")
            .default_state()
            .set(FACING, Direction::North)
            .set(POWERED, true);
        level.set_block(BlockPos::new(0, 64, -1), "stone");
        level.set(BlockPos::new(0, 65, -1), side);
        let c = ctx(&level, "repeater", pos, Direction::Up, 90.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "repeater",
            &[("facing", "east"), ("locked", "true")],
        );
    }

    #[test]
    fn lamp_lit_by_a_redstone_block() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let (mut level, pos) = ground();
        level.set_block(BlockPos::new(1, 65, 0), "redstone_block");
        let c = ctx(&level, "redstone_lamp", pos, Direction::Up, 0.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "redstone_lamp",
            &[("lit", "true")],
        );
        let c = ctx(
            &level,
            "redstone_lamp",
            BlockPos::new(9, 64, 9),
            Direction::Up,
            0.0,
            60.0,
        );
        assert_state(
            state_for_placement(game_data, &c, &level),
            "redstone_lamp",
            &[("lit", "false")],
        );
    }

    #[test]
    fn hopper_rail_campfire_shulker() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let (mut level, pos) = ground();
        let c = ctx(&level, "hopper", pos, Direction::Up, 0.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "hopper",
            &[("facing", "down")],
        );
        let c = ctx(&level, "hopper", pos, Direction::East, 0.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "hopper",
            &[("facing", "west")],
        );
        let c = ctx(&level, "rail", pos, Direction::Up, 90.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "rail",
            &[("shape", "east_west")],
        );
        level.set_block(BlockPos::new(3, 64, 0), "hay_block");
        let c = ctx(
            &level,
            "campfire",
            BlockPos::new(3, 64, 0),
            Direction::Up,
            0.0,
            60.0,
        );
        assert_state(
            state_for_placement(game_data, &c, &level),
            "campfire",
            &[
                ("signal_fire", "true"),
                ("lit", "true"),
                ("facing", "south"),
            ],
        );
        let c = ctx(&level, "shulker_box", pos, Direction::South, 0.0, 60.0);
        assert_state(
            state_for_placement(game_data, &c, &level),
            "shulker_box",
            &[("facing", "south")],
        );
    }

    #[test]
    fn note_block_instrument_from_neighbours() {
        let data: Option<&hybrid_gamedata::GameData> = None;
        let (mut level, pos) = ground();
        let c = ctx(&level, "note_block", pos, Direction::Up, 0.0, 60.0);
        assert_state(
            state_for_placement(data, &c, &level),
            "note_block",
            &[("instrument", "basedrum")],
        );
        level.set_block(BlockPos::new(0, 66, 0), "zombie_head");
        let c = ctx(&level, "note_block", pos, Direction::Up, 0.0, 60.0);
        assert_state(
            state_for_placement(data, &c, &level),
            "note_block",
            &[("instrument", "zombie")],
        );
    }

    #[test]
    fn piston_head_creative_removes_base() {
        let (mut level, _) = ground();
        let base = block("piston")
            .default_state()
            .set(FACING, Direction::Up)
            .set(EXTENDED, true);
        let head = block("piston_head")
            .default_state()
            .set(FACING, Direction::Up);
        level.set(BlockPos::new(0, 65, 0), base);
        let mut out = Vec::new();
        super::super::destroy_extra(head, BlockPos::new(0, 66, 0), &level, true, &mut out);
        assert_eq!(out, vec![(BlockPos::new(0, 65, 0), super::super::AIR)]);
        out.clear();
        super::super::destroy_extra(head, BlockPos::new(0, 66, 0), &level, false, &mut out);
        assert!(out.is_empty(), "{out:?}");
    }
}
