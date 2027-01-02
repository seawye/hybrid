//! Blocks, block states and their per-state facts.
//!
//! [`BlockState`] is Vanilla's global state id. A block's states are contiguous; a property value
//! is `(state - first_state) / stride % value_count`; properties are sorted by name and the last
//! one varies fastest.

pub use crate::generated::blocks::{
    BLOCK_COUNT, BLOCKS, BlockKind, COLLISION_GRIDS, HANDLE_NAMES, INSTRUMENTS, MISC, PROPERTIES,
    PushReaction, SHAPE_SETS, SHAPES, SOUND_TYPES, STATE_BLOCK, STATE_COUNT, STATE_FLAGS,
    STATE_FLUID, STATE_LIGHT, STATE_MISC, STATE_SHAPES, flags, ids, property, values,
};
pub(crate) use typed::ordinal_value;
pub use typed::{Axis, BlockProperty, Property, PropertySlot, PropertyValue};

mod typed;

use crate::fluid::FluidState;

/// A block (registry id of `minecraft:block`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct BlockId(pub u16);

/// A block state (Vanilla's global block state id).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct BlockState(pub u16);

/// Static facts of a block.
#[derive(Debug)]
pub struct BlockInfo {
    pub name: &'static str,
    pub first_state: u16,
    pub state_count: u16,
    pub default_state: u16,
    /// Indices into [`PROPERTIES`], in Vanilla's order.
    pub properties: &'static [u16],
    /// The typed properties, in the same order.
    pub slots: &'static [PropertySlot],
    pub hardness: f32,
    pub blast_resistance: f32,
    pub friction: f32,
    pub speed_factor: f32,
    pub jump_factor: f32,
    /// Maximum random offset of blocks with an offset function (flowers, bamboo, …).
    pub max_horizontal_offset: f32,
    pub max_vertical_offset: f32,
    pub dynamic_shape: bool,
    /// Using it can do something: its class (or the class it extends) declares `useWithoutItem`
    /// or `useItemOn`.
    pub interactable: bool,
    /// Item id, or `u16::MAX` if the block has no item.
    pub item: u16,
    /// Block entity type id, or `u16::MAX` if the block has none.
    pub block_entity: u16,
    /// The block's Java class.
    pub kind: BlockKind,
    /// Index into [`SOUND_TYPES`] of the default state's sound type.
    pub sound: u16,
}

/// Sound slot of a [`SoundType`] that plays nothing (an unset slot of a block sound set).
pub const NO_SOUND: u16 = u16::MAX;

/// A block sound type (`SoundType`): sound event ids (`minecraft:sound_event`), or
/// [`NO_SOUND`] for a slot that plays nothing.
#[derive(Debug, PartialEq)]
pub struct SoundType {
    pub volume: f32,
    pub pitch: f32,
    pub break_sound: u16,
    pub step_sound: u16,
    pub place_sound: u16,
    pub hit_sound: u16,
    pub fall_sound: u16,
}

/// A block state property with its values in Vanilla's order.
#[derive(Debug)]
pub struct PropertyInfo {
    pub name: &'static str,
    pub values: &'static [&'static str],
    /// The [`PropertyValue`] ordinal of each value.
    pub ordinals: &'static [u8],
    /// The index of the value of each ordinal (`u8::MAX`: not a value of this property).
    pub indices: &'static [u8],
}

/// Rarely used per-state facts, deduplicated.
#[derive(Debug)]
pub struct StateMisc {
    /// Destroy time of this state (`-1.0` for unbreakable blocks).
    pub destroy_speed: f32,
    pub map_color: u8,
    pub push_reaction: PushReaction,
    /// Index into [`INSTRUMENTS`].
    pub instrument: u8,
    /// Faces (bit = `Direction` 3D data value: down, up, north, south, west, east) that are
    /// sturdy for `SupportType::FULL`, `CENTER` and `RIGID` in an empty level.
    pub sturdy_full: u8,
    pub sturdy_center: u8,
    pub sturdy_rigid: u8,
}

/// A shape: boxes `[min_x, min_y, min_z, max_x, max_y, max_z]` in block coordinates.
pub type Shape = &'static [[f64; 6]];

/// The cells of a collision shape as Vanilla's `VoxelShape` stores them (`VoxelShape.collide`
/// works cell by cell): the cell boundaries along each axis in block coordinates and the full
/// cells as bits, index `(x * y_cells + y) * z_cells + z`.
#[derive(Debug)]
pub struct CollisionGrid {
    pub x: &'static [f64],
    pub y: &'static [f64],
    pub z: &'static [f64],
    pub full: &'static [u64],
}

impl CollisionGrid {
    /// The cell boundaries along `axis` (0 = X, 1 = Y, 2 = Z).
    #[inline]
    pub fn coords(&self, axis: usize) -> &'static [f64] {
        match axis {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    /// Whether the cell (`x`, `y`, `z`) is full.
    #[inline]
    pub fn is_full(&self, x: usize, y: usize, z: usize) -> bool {
        let i = (x * (self.y.len() - 1) + y) * (self.z.len() - 1) + z;
        self.full[i / 64] >> (i % 64) & 1 != 0
    }
}

impl BlockId {
    /// Static facts of this block.
    #[inline]
    pub fn info(self) -> &'static BlockInfo {
        &BLOCKS[usize::from(self.0)]
    }

    /// Registry name, e.g. `minecraft:stone`.
    #[inline]
    pub fn name(self) -> &'static str {
        self.info().name
    }

    #[inline]
    pub fn default_state(self) -> BlockState {
        BlockState(self.info().default_state)
    }

    /// The sound type of the block's default state.
    #[inline]
    pub fn sound(self) -> &'static SoundType {
        &SOUND_TYPES[usize::from(self.info().sound)]
    }

    /// Looks a block up by its registry name.
    pub fn by_name(name: &str) -> Option<Self> {
        crate::registry::BLOCK.id(name).map(Self)
    }
}

impl BlockState {
    pub const AIR: Self = Self(0);

    #[inline]
    fn index(self) -> usize {
        // Extended pallet entries retain their numeric identity in storage.
        // Until a mod supplies behavior, read inert solid facts rather than
        // indexing past the generated Vanilla tables.
        if self.is_valid() {
            usize::from(self.0)
        } else {
            usize::from(ids::BEDROCK.default_state().0)
        }
    }

    /// Whether the id is in the built-in state registry.
    #[inline]
    pub fn is_valid(self) -> bool {
        usize::from(self.0) < STATE_COUNT
    }

    #[inline]
    pub fn block(self) -> BlockId {
        BlockId(STATE_BLOCK[self.index()])
    }

    /// All `flags` bits of this state.
    #[inline]
    pub fn flags(self) -> u32 {
        STATE_FLAGS[self.index()]
    }

    /// Whether all bits of `flag` (from [`flags`]) are set.
    #[inline]
    pub fn has(self, flag: u32) -> bool {
        self.flags() & flag == flag
    }

    #[inline]
    pub fn is_air(self) -> bool {
        self.has(flags::AIR)
    }

    #[inline]
    pub fn random_ticks(self) -> bool {
        self.has(flags::RANDOM_TICKS)
    }

    #[inline]
    pub fn light_emission(self) -> u8 {
        STATE_LIGHT[self.index()] >> 4
    }

    #[inline]
    pub fn light_dampening(self) -> u8 {
        STATE_LIGHT[self.index()] & 15
    }

    #[inline]
    pub fn fluid_state(self) -> FluidState {
        FluidState(STATE_FLUID[self.index()])
    }

    #[inline]
    fn shape(self, kind: usize) -> Shape {
        let set = &SHAPE_SETS[usize::from(STATE_SHAPES[self.index()])];
        SHAPES[usize::from(set[kind])]
    }

    /// Collision shape in an empty level, without the random offset (see `flags::COLLISION_OFFSET`).
    #[inline]
    pub fn collision_shape(self) -> Shape {
        self.shape(0)
    }

    /// The cell grid of [`BlockState::collision_shape`] when Vanilla stores it as more than one
    /// cell; `None` when it collides like its single box (or is empty).
    #[inline]
    pub fn collision_grid(self) -> Option<&'static CollisionGrid> {
        let set = &SHAPE_SETS[usize::from(STATE_SHAPES[self.index()])];
        (set[6] != 0).then(|| &COLLISION_GRIDS[usize::from(set[6])])
    }

    /// Outline (selection) shape in an empty level, without the random offset.
    #[inline]
    pub fn outline_shape(self) -> Shape {
        self.shape(1)
    }

    #[inline]
    pub fn interaction_shape(self) -> Shape {
        self.shape(2)
    }

    #[inline]
    pub fn support_shape(self) -> Shape {
        self.shape(3)
    }

    #[inline]
    pub fn visual_shape(self) -> Shape {
        self.shape(4)
    }

    #[inline]
    pub fn occlusion_shape(self) -> Shape {
        self.shape(5)
    }

    /// Rarely used facts (destroy speed, map colour, push reaction, sturdy faces, …).
    #[inline]
    pub fn misc(self) -> &'static StateMisc {
        &MISC[usize::from(STATE_MISC[self.index()])]
    }

    /// Position of `property` in this state's block and the stride of its values.
    fn locate(self, property: &str) -> Option<(&'static BlockInfo, usize, u16, u16)> {
        let info = self.block().info();
        let properties = info.properties;
        let i = properties
            .iter()
            .position(|&p| PROPERTIES[usize::from(p)].name == property)?;
        let count = |p: u16| u16::try_from(PROPERTIES[usize::from(p)].values.len()).ok();
        let mut stride: u16 = 1;
        for &p in &properties[i + 1..] {
            stride = stride.checked_mul(count(p)?)?;
        }
        let p = properties[i];
        Some((info, usize::from(p), stride, count(p)?))
    }

    /// Value of the property named `property`, e.g. `facing` → `north`: for properties named
    /// by data (commands, NBT, templates); code uses the typed [`Self::get`].
    pub fn value_by_name(self, property: &str) -> Option<&'static str> {
        let (info, p, stride, count) = self.locate(property)?;
        let index = (self.0 - info.first_state) / stride % count;
        PROPERTIES[p].values.get(usize::from(index)).copied()
    }

    /// This state with the property named `property` set to `value` (see
    /// [`Self::value_by_name`]; code uses the typed [`Self::with`]).
    pub fn with_by_name(self, property: &str, value: &str) -> Option<Self> {
        let (info, p, stride, count) = self.locate(property)?;
        let new = u16::try_from(PROPERTIES[p].values.iter().position(|v| *v == value)?).ok()?;
        let old = (self.0 - info.first_state) / stride % count;
        Some(Self(self.0 - old * stride + new * stride))
    }

    /// All properties of this state as `(name, value)`.
    pub fn properties(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let info = self.block().info();
        let offset = self.0 - info.first_state;
        let mut stride = info.state_count;
        info.properties.iter().map(move |&p| {
            let prop = &PROPERTIES[usize::from(p)];
            let count = u16::try_from(prop.values.len()).unwrap_or(u16::MAX);
            stride /= count;
            let v = prop.values[usize::from(offset / stride % count)];
            (prop.name, v)
        })
    }
}

#[test]
fn extension_states_use_safe_facts_without_becoming_vanilla() {
    let state = BlockState(u16::try_from(STATE_COUNT).unwrap());
    let fallback = ids::BEDROCK.default_state();
    assert!(!state.is_valid());
    assert_ne!(state, fallback);
    assert_eq!(state.block(), ids::BEDROCK);
    assert_eq!(state.flags(), fallback.flags());
    assert_eq!(state.properties().count(), 0);
}
