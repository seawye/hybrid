use crate::item::ItemStack;
use hybrid_data::block::BlockState;
use hybrid_nbt::Tag;

/// A player action on an interaction (`Interaction.PlayerAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerAction {
    pub player: u128,
    pub timestamp: i64,
}

/// An interaction entity.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Interaction {
    pub width: f32,
    pub height: f32,
    pub response: bool,
    pub attack: Option<PlayerAction>,
    pub interaction: Option<PlayerAction>,
}

/// `Transformation`: translation, left rotation, scale, right rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transformation {
    pub translation: [f32; 3],
    pub left_rotation: [f32; 4],
    pub scale: [f32; 3],
    pub right_rotation: [f32; 4],
}

/// What a display shows.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub enum Shown {
    Block(BlockState),
    Item {
        item: crate::state::cut::Tracked<ItemStack>,
        /// `ItemDisplayContext` id.
        context: u8,
    },
    Text {
        /// The text component as NBT.
        #[cut(state = "a text component; a shown item in it is no stack")]
        text: Tag,
        line_width: i32,
        background: i32,
        opacity: i8,
        /// `FLAG_SHADOW`, `FLAG_SEE_THROUGH`, `FLAG_USE_DEFAULT_BACKGROUND`, alignment.
        flags: u8,
    },
}

/// A display entity.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Display {
    pub transformation: Transformation,
    /// `interpolation_duration`.
    pub interpolation_duration: i32,
    /// `start_interpolation`.
    pub start_interpolation: i32,
    /// `teleport_duration` (0–59).
    pub teleport_duration: i32,
    /// `BillboardConstraints` id.
    pub billboard: u8,
    /// Packed `Brightness`, `-1` for none.
    pub brightness: i32,
    pub view_range: f32,
    pub shadow_radius: f32,
    pub shadow_strength: f32,
    pub width: f32,
    pub height: f32,
    pub glow_color: i32,
    pub shown: Shown,
}
