use crate::item::ItemStack;
use hybrid_base::{BlockPos, Direction};

/// What every block-attached entity keeps (`BlockAttachedEntity`, `HangingEntity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attached {
    /// `pos`: the block it hangs in.
    pub pos: BlockPos,
    /// `DATA_DIRECTION` (south for cushions, which have none).
    pub direction: Direction,
    /// `ticksSinceLastCheck`.
    pub checks: i32,
}

/// An item frame (`ItemFrame`, `GlowItemFrame` by its type).
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct Frame {
    pub attached: Attached,
    /// `DATA_ITEM`.
    pub item: crate::state::cut::Tracked<ItemStack>,
    /// `DATA_ROTATION` (0–7).
    pub rotation: i32,
    /// `dropChance`.
    pub drop_chance: f32,
    /// `fixed`.
    pub fixed: bool,
}

/// A painting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Painting {
    pub attached: Attached,
    /// `minecraft:painting_variant` id.
    pub variant: u32,
}
