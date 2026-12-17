use crate::item::ItemStack;

/// The data of a `CampfireBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Campfire {
    /// The four slots.
    pub items: [ItemStack; 4],
    /// `cookingProgress`.
    pub progress: [i32; 4],
    /// `cookingTime`.
    pub time: [i32; 4],
    /// Paper's `stopCooking`: slots that do not cook (a plugin's, saved as [`STOPPED_KEY`]).
    pub stopped: [bool; 4],
}
