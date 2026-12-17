//! Typed block state properties: a [`Property`] handle per Vanilla `Property` (generated in
//! [`super::property`]), read and written through each block's [`PropertySlot`]s without
//! looking anything up by name.

use core::marker::PhantomData;

use hybrid_base::Direction;

use super::{BlockId, BlockState, PROPERTIES};

/// A block state property with values of type `T` (Vanilla's `Property<T>`), e.g.
/// [`super::property::FACING`]. Blocks without it read `None` and are left unchanged by setters.
pub struct Property<T> {
    id: u8,
    value: PhantomData<fn() -> T>,
}

impl<T> Clone for Property<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Property<T> {}

impl<T> PartialEq for Property<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Property<T> {}

impl<T> core::fmt::Debug for Property<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}

impl<T> Property<T> {
    #[doc(hidden)]
    pub const fn new(id: u8) -> Self {
        Self {
            id,
            value: PhantomData,
        }
    }

    /// The property name (`facing`).
    pub fn name(self) -> &'static str {
        super::HANDLE_NAMES[usize::from(self.id)]
    }
}

impl<T: PropertyValue> Property<T> {
    /// This property of `block`, resolved once (`None` if the block does not have it).
    pub const fn of(self, block: BlockId) -> Option<BlockProperty<T>> {
        let info = &super::BLOCKS[block.0 as usize];
        let mut i = 0;
        while i < info.slots.len() {
            if info.slots[i].handle == self.id {
                return Some(BlockProperty {
                    first_state: info.first_state,
                    slot: info.slots[i],
                    value: PhantomData,
                });
            }
            i += 1;
        }
        None
    }
}

/// Where a property sits in the states of one block: its handle, the distinct property
/// ([`PROPERTIES`] index), the smallest value of an integer property, the value count and the
/// stride (the state count of the properties after it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertySlot {
    handle: u8,
    property: u8,
    first: u8,
    count: u8,
    stride: u16,
    /// `ceil(2^32 / stride)` and `ceil(2^32 / count)`: the index without a division (exact
    /// for the 16-bit state ids, see [`div`]).
    stride_magic: u32,
    count_magic: u32,
}

impl PropertySlot {
    #[doc(hidden)]
    pub const fn new(handle: u8, property: u8, first: u8, count: u8, stride: u16) -> Self {
        Self {
            handle,
            property,
            first,
            count,
            stride,
            stride_magic: magic(stride),
            count_magic: magic(count as u16),
        }
    }

    /// The value index of the state at `offset` from its block's first state.
    #[inline]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a remainder modulo the `u8` count fits a `u16`"
    )]
    const fn index(&self, offset: u16) -> u16 {
        let quotient = div(offset as u32, self.stride_magic);
        (quotient - div(quotient, self.count_magic) * self.count as u32) as u16
    }

    /// The state id `state` with the value index `index` instead of `old`.
    #[inline]
    const fn replace(&self, state: u16, old: u16, index: u16) -> u16 {
        state - old * self.stride + index * self.stride
    }

    /// The value at index `index` as its ordinal ([`PropertyValue`]).
    #[inline]
    pub(crate) fn ordinal(&self, index: u16) -> u8 {
        PROPERTIES[usize::from(self.property)]
            .ordinals
            .get(usize::from(index))
            .copied()
            .unwrap_or(0)
    }

    /// The index of the value with ordinal `ordinal`, if this property has that value.
    #[inline]
    pub(crate) fn index_of_ordinal(&self, ordinal: usize) -> Option<u16> {
        match PROPERTIES[usize::from(self.property)].indices.get(ordinal) {
            Some(&i) if i != u8::MAX => Some(u16::from(i)),
            _ => None,
        }
    }
}

/// `ceil(2^32 / d)` for a divisor `d` of at least 2, 0 for 1 ([`div`] then divides by 1).
#[allow(
    clippy::cast_possible_truncation,
    reason = "`d` is at least 2, so the quotient is at most 2^31"
)]
const fn magic(d: u16) -> u32 {
    if d <= 1 {
        0
    } else {
        ((1u64 << 32).div_ceil(d as u64)) as u32
    }
}

/// `x / d` for `x` below 2^16 by multiplying with `magic(d)`: with `m = ceil(2^32 / d)` the
/// error `m * d - 2^32` is below `d`, so `x * m / 2^32` stays below the next multiple of
/// `1 / d` for every `x` below 2^16.
#[inline]
#[allow(clippy::cast_possible_truncation, reason = "the quotient fits 32 bits")]
const fn div(x: u32, magic: u32) -> u32 {
    if magic == 0 {
        x
    } else {
        ((x as u64 * magic as u64) >> 32) as u32
    }
}

/// Implements [`PropertyValue`] for a field-less `#[repr(u8)]` enum with an `ALL` table by
/// ordinal.
macro_rules! ordinal_value {
    ($ty:ty) => {
        impl $crate::block::PropertyValue for $ty {
            #[inline]
            fn decode(slot: &$crate::block::PropertySlot, index: u16) -> Self {
                Self::ALL[usize::from(slot.ordinal(index))]
            }

            #[inline]
            fn encode(self, slot: &$crate::block::PropertySlot) -> Option<u16> {
                slot.index_of_ordinal(self as usize)
            }
        }
    };
}
pub(crate) use ordinal_value;

/// A value type of block state properties: booleans, integers, [`Direction`], [`Axis`] and the
/// generated enums ([`super::values`]).
pub trait PropertyValue: Copy {
    /// The value at `index` of the property in `slot`.
    fn decode(slot: &PropertySlot, index: u16) -> Self;
    /// The index of this value in the property in `slot`, if it has the value.
    fn encode(self, slot: &PropertySlot) -> Option<u16>;
}

impl PropertyValue for bool {
    /// Boolean properties are `[true, false]`.
    #[inline]
    fn decode(_: &PropertySlot, index: u16) -> Self {
        index == 0
    }

    #[inline]
    fn encode(self, _: &PropertySlot) -> Option<u16> {
        Some(u16::from(!self))
    }
}

impl PropertyValue for i32 {
    /// Integer properties are contiguous and ascending.
    #[inline]
    fn decode(slot: &PropertySlot, index: u16) -> Self {
        i32::from(slot.first) + i32::from(index)
    }

    #[inline]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked to be below the `u8` count"
    )]
    fn encode(self, slot: &PropertySlot) -> Option<u16> {
        let index = self.wrapping_sub(i32::from(slot.first));
        (0..i32::from(slot.count))
            .contains(&index)
            .then_some(index as u16)
    }
}

impl PropertyValue for Direction {
    #[inline]
    fn decode(slot: &PropertySlot, index: u16) -> Self {
        Direction::ALL[usize::from(slot.ordinal(index))]
    }

    #[inline]
    fn encode(self, slot: &PropertySlot) -> Option<u16> {
        slot.index_of_ordinal(self as usize)
    }
}

/// `Direction.Axis`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    /// Every axis, by ordinal.
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    /// The serialized name (`x`, `y`, `z`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }

    /// The axis with serialized name `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }

    /// `Axis.isHorizontal()`.
    pub const fn is_horizontal(self) -> bool {
        !matches!(self, Self::Y)
    }

    /// `direction.getAxis()`.
    pub const fn of(direction: Direction) -> Self {
        match direction {
            Direction::Down | Direction::Up => Self::Y,
            Direction::North | Direction::South => Self::Z,
            Direction::West | Direction::East => Self::X,
        }
    }
}

ordinal_value!(Axis);

impl super::values::FrontAndTop {
    /// `FrontAndTop.front()`.
    pub const fn front(self) -> Direction {
        match self {
            Self::DownEast | Self::DownNorth | Self::DownSouth | Self::DownWest => Direction::Down,
            Self::UpEast | Self::UpNorth | Self::UpSouth | Self::UpWest => Direction::Up,
            Self::WestUp => Direction::West,
            Self::EastUp => Direction::East,
            Self::NorthUp => Direction::North,
            Self::SouthUp => Direction::South,
        }
    }

    /// `FrontAndTop.top()`.
    pub const fn top(self) -> Direction {
        match self {
            Self::DownEast | Self::UpEast => Direction::East,
            Self::DownNorth | Self::UpNorth => Direction::North,
            Self::DownSouth | Self::UpSouth => Direction::South,
            Self::DownWest | Self::UpWest => Direction::West,
            Self::WestUp | Self::EastUp | Self::NorthUp | Self::SouthUp => Direction::Up,
        }
    }

    /// `FrontAndTop.fromFrontAndTop(front, top)`; `None` for a pair Vanilla does not have.
    pub fn of(front: Direction, top: Direction) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|v| v.front() == front && v.top() == top)
    }
}

/// A property of one block, resolved once ([`Property::of`]): reads and writes of the hottest
/// code without finding the block's slot.
pub struct BlockProperty<T> {
    first_state: u16,
    slot: PropertySlot,
    value: PhantomData<fn() -> T>,
}

impl<T> Clone for BlockProperty<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for BlockProperty<T> {}

impl<T> core::fmt::Debug for BlockProperty<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BlockProperty")
            .field("first_state", &self.first_state)
            .field("slot", &self.slot)
            .finish()
    }
}

impl<T> BlockProperty<T> {
    /// The index of the value with [`PropertyValue`] ordinal `ordinal`, if the property has
    /// it (for constant tables).
    pub const fn ordinal_index(self, ordinal: u8) -> Option<u16> {
        let indices = PROPERTIES[self.slot.property as usize].indices;
        let ordinal = ordinal as usize;
        if ordinal < indices.len() && indices[ordinal] != u8::MAX {
            Some(indices[ordinal] as u16)
        } else {
            None
        }
    }
}

impl<T: PropertyValue> BlockProperty<T> {
    /// The value index in `state`, a state of the block.
    #[inline]
    pub fn index(self, state: BlockState) -> u16 {
        self.slot.index(state.0 - self.first_state)
    }

    /// The value in `state`, a state of the block.
    #[inline]
    pub fn get(self, state: BlockState) -> T {
        T::decode(&self.slot, self.index(state))
    }

    /// `state`, a state of the block, with the value at `index` (below the value count).
    #[inline]
    pub fn with_index(self, state: BlockState, index: u16) -> BlockState {
        debug_assert!(index < u16::from(self.slot.count));
        BlockState(self.slot.replace(state.0, self.index(state), index))
    }

    /// `state`, a state of the block, with `value` (unchanged if the property does not have
    /// the value).
    #[inline]
    pub fn set(self, state: BlockState, value: T) -> BlockState {
        match value.encode(&self.slot) {
            Some(index) => self.with_index(state, index),
            None => state,
        }
    }

    /// The index of `value`, if the property has it.
    #[inline]
    pub fn index_of(self, value: T) -> Option<u16> {
        value.encode(&self.slot)
    }
}

impl BlockState {
    /// The slot of the property `handle` and this state's offset in its block.
    #[inline]
    fn slot(self, handle: u8) -> Option<(u16, &'static PropertySlot)> {
        let info = self.block().info();
        let slot = info.slots.iter().find(|s| s.handle == handle)?;
        Some((self.0 - info.first_state, slot))
    }

    /// `state.getOptionalValue(property)`.
    #[inline]
    pub fn get<T: PropertyValue>(self, property: Property<T>) -> Option<T> {
        let (offset, slot) = self.slot(property.id)?;
        Some(T::decode(slot, slot.index(offset)))
    }

    /// `state.getValueOrElse(property, false)`.
    #[inline]
    pub fn flag(self, property: Property<bool>) -> bool {
        self.get(property) == Some(true)
    }

    /// `state.hasProperty(property)`.
    #[inline]
    pub fn has_property<T>(self, property: Property<T>) -> bool {
        self.slot(property.id).is_some()
    }

    /// This state with `property` set to `value`; `None` if the block does not have the
    /// property or the value.
    #[inline]
    pub fn with<T: PropertyValue>(self, property: Property<T>, value: T) -> Option<Self> {
        let (offset, slot) = self.slot(property.id)?;
        let index = value.encode(slot)?;
        Some(Self(slot.replace(self.0, slot.index(offset), index)))
    }

    /// `state.trySetValue(property, value)`: [`Self::with`], or this state unchanged.
    #[inline]
    #[must_use]
    pub fn set<T: PropertyValue>(self, property: Property<T>, value: T) -> Self {
        self.with(property, value).unwrap_or(self)
    }

    /// `state.cycle(property)`: the next value in Vanilla's value order, wrapping (unchanged
    /// if the block does not have the property).
    #[inline]
    #[must_use]
    pub fn cycle<T>(self, property: Property<T>) -> Self {
        let Some((offset, slot)) = self.slot(property.id) else {
            return self;
        };
        let old = slot.index(offset);
        let next = if old + 1 == u16::from(slot.count) {
            0
        } else {
            old + 1
        };
        Self(slot.replace(self.0, old, next))
    }

    /// The value index of `property` in Vanilla's value order.
    #[inline]
    pub fn index_of<T>(self, property: Property<T>) -> Option<u16> {
        let (offset, slot) = self.slot(property.id)?;
        Some(slot.index(offset))
    }

    /// This state with the value at `index` (Vanilla's value order) of `property`; `None` if
    /// the block does not have the property or the index.
    #[inline]
    pub fn with_index<T>(self, property: Property<T>, index: u16) -> Option<Self> {
        let (offset, slot) = self.slot(property.id)?;
        (index < u16::from(slot.count))
            .then(|| Self(slot.replace(self.0, slot.index(offset), index)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BLOCKS, PROPERTIES};
    use super::*;

    /// The division-free index matches the division for every property of every state, and
    /// every slot matches the property's position in the name-based layout.
    #[test]
    fn slot_index_matches_division() {
        for info in &BLOCKS {
            assert_eq!(info.slots.len(), info.properties.len(), "{}", info.name);
            for (slot, &p) in info.slots.iter().zip(info.properties) {
                assert_eq!(usize::from(slot.property), usize::from(p));
                let values = PROPERTIES[usize::from(p)].values;
                for id in info.first_state..info.first_state + info.state_count {
                    let expected = (id - info.first_state) / slot.stride % u16::from(slot.count);
                    assert_eq!(
                        slot.index(id - info.first_state),
                        expected,
                        "{} {id}",
                        info.name
                    );
                    let name = PROPERTIES[usize::from(p)].name;
                    assert_eq!(
                        BlockState(id).value_by_name(name),
                        Some(values[usize::from(expected)])
                    );
                }
            }
        }
        for d in 1..=u16::MAX {
            let m = magic(d);
            for x in [0, 1, d - 1, d, u16::MAX] {
                assert_eq!(div(u32::from(x), m), u32::from(x / d), "{x} / {d}");
            }
        }
    }

    /// Typed reads and writes agree with the serialized values.
    #[test]
    fn typed_values_round_trip() {
        use super::super::property::{AGE, FACING, HALF, POWERED};
        use super::super::values::Half;
        for id in 0..u16::try_from(super::super::STATE_COUNT).unwrap_or(u16::MAX) {
            let state = BlockState(id);
            if let Some(age) = state.get(AGE) {
                assert_eq!(state.value_by_name("age"), Some(age.to_string().as_str()));
                assert_eq!(state.set(AGE, age), state);
            }
            if let Some(facing) = state.get(FACING) {
                assert_eq!(state.set(FACING, facing), state);
            }
            if let Some(powered) = state.get(POWERED) {
                assert_eq!(
                    state.value_by_name("powered"),
                    Some(if powered { "true" } else { "false" })
                );
                assert_eq!(
                    state.set(POWERED, !powered).value_by_name("powered"),
                    Some(if powered { "false" } else { "true" })
                );
            }
            if let Some(half) = state.get(HALF) {
                assert_eq!(state.value_by_name("half"), Some(half.name()));
                assert_eq!(state.set(HALF, Half::Top).get(HALF), Some(Half::Top));
            }
        }
    }
}
