use crate::item::ItemStack;

/// The equipment of a mob.
#[derive(Clone, Debug, PartialEq)]
pub struct Equipment {
    pub items: [ItemStack; 8],
    pub drop_chances: [f32; 8],
}
