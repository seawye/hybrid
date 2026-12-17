use hybrid_base::{Direction, jcast};
use hybrid_block::StateExt;
use hybrid_data::block::property::{POWER, POWERED};
use hybrid_data::block::{BlockState, ids};
/// `Direction.values()`: the order of `getBestNeighborSignal`.
pub const DIRECTIONS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// `DiodeBlock.isDiode(state)`: repeaters and comparators.
#[inline]
pub fn is_diode(state: BlockState) -> bool {
    state.is(ids::REPEATER) || state.is(ids::COMPARATOR)
}

/// `state.getValue(RedstoneWireBlock.POWER)`.
#[inline]
pub fn wire_power(state: BlockState) -> i32 {
    if state.is(ids::REDSTONE_WIRE) {
        return i32::from(hybrid_block::wire_properties().power.index(state));
    }
    state.get(POWER).unwrap_or(0)
}

/// `state.getValue(POWER)` of any block with a `power` property (wire, daylight detectors,
/// weighted plates, sculk sensors, target blocks).
#[inline]
pub fn power(state: BlockState) -> i32 {
    state.get(POWER).unwrap_or(0)
}

/// `state.setValue(POWER, power)`.
#[inline]
pub fn with_power(state: BlockState, power: i32) -> BlockState {
    if state.is(ids::REDSTONE_WIRE) {
        let property = hybrid_block::wire_properties().power;
        return property.with_index(state, jcast::i2c(power.clamp(0, 15)));
    }
    state.set(POWER, power.clamp(0, 15))
}

/// `state.getValue(POWERED)`.
#[inline]
pub fn powered(state: BlockState) -> bool {
    state.flag(POWERED)
}
