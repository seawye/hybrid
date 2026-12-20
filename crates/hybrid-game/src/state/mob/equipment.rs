use crate::item::ItemStack;

/// The equipment of a mob.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Equipment {
    pub items: crate::state::cut::Tracked<[ItemStack; 8]>,
    pub drop_chances: [f32; 8],
}
