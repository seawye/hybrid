use crate::item::ItemStack;
use crate::recipe::CookingKind;
use hybrid_protocol::text::Component;

/// The data of a furnace block entity.
#[derive(Clone, Debug, PartialEq)]
pub struct Furnace {
    /// Input, fuel, result.
    pub items: [ItemStack; 3],
    /// Which recipes it cooks.
    pub kind: CookingKind,
    /// `litTimeRemaining`.
    pub lit_time_remaining: i32,
    /// `litTotalTime`.
    pub lit_total_time: i32,
    /// `cookingTimer`.
    pub cooking_timer: i32,
    /// `cookingTotalTime`.
    pub cooking_total_time: i32,
    /// `speedMultiplier` of the burning fuel.
    pub speed: f32,
    /// `recipesUsed`: recipe id → items cooked since the experience was last collected.
    pub recipes_used: Vec<(String, i32)>,
    /// `CustomName`.
    pub custom_name: Option<Component>,
    /// `lock` (`LockCode`).
    pub lock: Option<hybrid_nbt::Tag>,
    /// Paper's `cookSpeedMultiplier` (a plugin's, saved as [`COOK_SPEED_KEY`]), 1 by default.
    pub cook_speed: f64,
}
