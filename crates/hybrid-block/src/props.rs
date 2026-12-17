//! Direction helpers and the block state extension trait.
//!
//! Properties are read and written through the typed handles of
//! [`hybrid_data::block::property`] (`state.get(FACING)`, `state.set(POWERED, true)`).

use hybrid_base::{BlockPos, Direction};

use hybrid_data::block::property::{
    EAST, EAST_REDSTONE, EAST_WALL, NORTH, NORTH_REDSTONE, NORTH_WALL, POWER, SOUTH,
    SOUTH_REDSTONE, SOUTH_WALL, WATERLOGGED, WEST, WEST_REDSTONE, WEST_WALL,
};
use hybrid_data::block::values::{RedstoneSide, WallSide};
use hybrid_data::block::{
    BlockId, BlockKind, BlockProperty, BlockState, Property, flags, ids, property,
};

pub use hybrid_data::block::Axis;

use super::{SupportType, is_face_sturdy};

/// `Direction.Plane.HORIZONTAL` in Vanilla's order.
pub const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

/// `BlockBehaviour.UPDATE_SHAPE_ORDER`: the order of `Block.updateFromNeighbourShapes`.
pub const UPDATE_SHAPE_ORDER: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::North,
    Direction::South,
    Direction::Down,
    Direction::Up,
];

/// `direction.getAxis()`.
#[inline]
pub const fn axis(direction: Direction) -> Axis {
    Axis::of(direction)
}

/// `direction.getAxis().isHorizontal()`.
#[inline]
pub const fn is_horizontal(direction: Direction) -> bool {
    !matches!(direction, Direction::Down | Direction::Up)
}

/// `direction.getClockWise()` around the Y axis (vertical directions are returned unchanged;
/// Vanilla throws for them, no caller passes one).
#[inline]
pub const fn clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        Direction::West => Direction::North,
        vertical => vertical,
    }
}

/// `direction.getCounterClockWise()` around the Y axis.
#[inline]
pub const fn counter_clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::West,
        Direction::West => Direction::South,
        Direction::South => Direction::East,
        Direction::East => Direction::North,
        vertical => vertical,
    }
}

/// `direction.getSerializedName()`.
#[inline]
pub const fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// The direction with serialized name `name`.
#[inline]
pub fn direction_by_name(name: &str) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|&d| direction_name(d) == name)
}

/// `PipeBlock.PROPERTY_BY_DIRECTION`: the boolean property of each direction (`north`, …,
/// `up`, `down`).
#[inline]
pub const fn direction_property(direction: Direction) -> Property<bool> {
    match direction {
        Direction::Down => property::DOWN,
        Direction::Up => property::UP,
        Direction::North => NORTH,
        Direction::South => SOUTH,
        Direction::West => WEST,
        Direction::East => EAST,
    }
}

/// `RedStoneWireBlock.PROPERTY_BY_DIRECTION` (horizontal; vertical directions give `north`).
#[inline]
pub const fn wire_side_property(direction: Direction) -> Property<RedstoneSide> {
    match direction {
        Direction::South => SOUTH_REDSTONE,
        Direction::West => WEST_REDSTONE,
        Direction::East => EAST_REDSTONE,
        _ => NORTH_REDSTONE,
    }
}

/// The wall side property facing `direction` (horizontal; vertical directions give `north`).
#[inline]
pub const fn wall_side_property(direction: Direction) -> Property<WallSide> {
    match direction {
        Direction::South => SOUTH_WALL,
        Direction::West => WEST_WALL,
        Direction::East => EAST_WALL,
        _ => NORTH_WALL,
    }
}

/// `BlockPos.above()` and `below()`.
pub trait PosExt {
    #[must_use]
    fn above(self) -> Self;
    #[must_use]
    fn below(self) -> Self;
}

impl PosExt for BlockPos {
    #[inline]
    fn above(self) -> Self {
        self.offset(0, 1, 0)
    }

    #[inline]
    fn below(self) -> Self {
        self.offset(0, -1, 0)
    }
}

/// Facts of block states that Vanilla reads from `BlockState` beyond its properties.
pub trait StateExt: Copy {
    /// The block's Java class.
    fn kind(self) -> BlockKind;
    /// `state.is(block)`.
    fn is(self, block: BlockId) -> bool;
    /// `state.getValue(WATERLOGGED)`, `false` for blocks without the property.
    fn waterlogged(self) -> bool;
    /// `BlockState.isFaceSturdy(level, pos, direction, support)` (from the generated, level
    /// independent facts).
    fn sturdy(self, direction: Direction, support: SupportType) -> bool;
    /// `BlockState.isSolid()` (legacy solid).
    fn is_solid(self) -> bool;
    /// `BlockState.canBeReplaced()` (the replaceable flag).
    fn replaceable(self) -> bool;
    /// `BlockState.blocksMotion()`.
    fn blocks_motion(self) -> bool;
    /// `BlockState.isRedstoneConductor` (generated, level independent).
    fn is_redstone_conductor(self) -> bool;
    /// `BlockState.isCollisionShapeFullBlock`.
    fn collision_full_block(self) -> bool;
}

impl StateExt for BlockState {
    #[inline]
    fn kind(self) -> BlockKind {
        self.block().info().kind
    }

    #[inline]
    fn is(self, block: BlockId) -> bool {
        self.block() == block
    }

    #[inline]
    fn waterlogged(self) -> bool {
        self.flag(WATERLOGGED)
    }

    #[inline]
    fn sturdy(self, direction: Direction, support: SupportType) -> bool {
        is_face_sturdy(self, direction, support)
    }

    #[inline]
    fn is_solid(self) -> bool {
        self.has(flags::SOLID)
    }

    #[inline]
    fn replaceable(self) -> bool {
        self.has(flags::REPLACEABLE)
    }

    #[inline]
    fn blocks_motion(self) -> bool {
        let block = self.block();
        block != ids::COBWEB && block != ids::BAMBOO_SAPLING && self.is_solid()
    }

    #[inline]
    fn is_redstone_conductor(self) -> bool {
        self.has(flags::REDSTONE_CONDUCTOR)
    }

    #[inline]
    fn collision_full_block(self) -> bool {
        self.has(flags::COLLISION_FULL_BLOCK)
    }
}

/// `block.withPropertiesOf(state)`: the default state of `block` with every property of
/// `state` that `block` also has.
pub fn with_properties_of(block: BlockId, state: BlockState) -> BlockState {
    state
        .properties()
        .fold(block.default_state(), |result, (name, value)| {
            result.with_by_name(name, value).unwrap_or(result)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_horizontally() {
        for d in HORIZONTAL {
            assert_eq!(counter_clockwise(clockwise(d)), d);
            assert_eq!(clockwise(clockwise(d)), d.opposite());
        }
    }
}

/// The properties of `minecraft:redstone_wire`, resolved for its block: the wire's shape and
/// signal code reads and writes them on every update.
#[derive(Debug)]
pub struct WireProperties {
    /// `power` (0..=15).
    pub power: BlockProperty<i32>,
    /// The side properties in [`HORIZONTAL`] order.
    sides: [BlockProperty<RedstoneSide>; 4],
    /// Value indices of the side values.
    pub up: u16,
    pub side: u16,
    pub none: u16,
}

/// `property` of the redstone wire (a compile error if the wire does not have it).
#[allow(clippy::panic, reason = "only evaluated at compile time, in `WIRE`")]
const fn wire<T: hybrid_data::block::PropertyValue>(property: Property<T>) -> BlockProperty<T> {
    match property.of(ids::REDSTONE_WIRE) {
        Some(p) => p,
        None => panic!("redstone wire without one of its properties"),
    }
}

/// The index of `value` in the wire's side properties (a compile error if it is not a value).
#[allow(clippy::panic, reason = "only evaluated at compile time, in `WIRE`")]
const fn wire_side_index(value: RedstoneSide) -> u16 {
    match wire(NORTH_REDSTONE).ordinal_index(value as u8) {
        Some(i) => i,
        None => panic!("redstone wire side without the value"),
    }
}

static WIRE: WireProperties = WireProperties {
    power: wire(POWER),
    sides: [
        wire(NORTH_REDSTONE),
        wire(EAST_REDSTONE),
        wire(SOUTH_REDSTONE),
        wire(WEST_REDSTONE),
    ],
    up: wire_side_index(RedstoneSide::Up),
    side: wire_side_index(RedstoneSide::Side),
    none: wire_side_index(RedstoneSide::None),
};

impl WireProperties {
    /// The side property facing `direction` (horizontal).
    #[inline]
    pub fn side_of(&self, direction: Direction) -> BlockProperty<RedstoneSide> {
        self.sides[match direction {
            Direction::North => 0,
            Direction::East => 1,
            Direction::South => 2,
            _ => 3,
        }]
    }

    /// The value index of a side value.
    #[inline]
    pub fn side_index(&self, value: RedstoneSide) -> u16 {
        match value {
            RedstoneSide::Up => self.up,
            RedstoneSide::Side => self.side,
            RedstoneSide::None => self.none,
        }
    }

    /// Whether the wire state is connected towards `direction` (its side is not `none`).
    #[inline]
    pub fn connected(&self, state: BlockState, direction: Direction) -> bool {
        self.side_of(direction).index(state) != self.none
    }
}

/// The redstone wire's properties.
#[inline]
pub fn wire_properties() -> &'static WireProperties {
    &WIRE
}
