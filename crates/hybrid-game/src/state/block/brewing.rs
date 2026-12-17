use crate::item::ItemStack;
use hybrid_protocol::text::Component;

/// The data of a brewing stand block entity.
#[derive(Clone, Debug, PartialEq)]
pub struct BrewingStand {
    /// Bottles, reagent, fuel.
    pub items: [ItemStack; 5],
    /// `brewTime`: ticks left of the running brew.
    pub brew_time: i32,
    /// `totalBrewTime`.
    pub total_brew_time: i32,
    /// `fuel`: uses left.
    pub fuel: i32,
    /// `totalFuel`.
    pub total_fuel: i32,
    /// `speedMultiplier` of the fuel.
    pub speed: f32,
    /// The reagent item the running brew started with.
    pub ingredient: u16,
    /// `lastPotionCount`: which bottle slots were filled.
    pub last_bottles: [bool; 3],
    /// `CustomName`.
    pub custom_name: Option<Component>,
    /// `lock` (`LockCode`).
    pub lock: Option<hybrid_nbt::Tag>,
    /// Paper's `recipeBrewTime`: the ticks a brew takes before the fuel's speed (a plugin's,
    /// saved as [`RECIPE_TIME_KEY`]), 400 by default.
    pub recipe_time: i32,
}
