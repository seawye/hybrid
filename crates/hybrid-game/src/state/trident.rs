use crate::item::ItemStack;
use hybrid_base::Aabb;

/// A riptide spin (`autoSpinAttackTicks`, `autoSpinAttackDmg`, `autoSpinAttackItemStack`).
#[derive(Clone, Debug, PartialEq)]
pub struct SpinAttack {
    pub ticks: i32,
    pub damage: f32,
    pub item: ItemStack,
    /// The inventory slot of the trident (`autoSpinAttackItemStack` is that very stack).
    pub index: usize,
    /// The box the player swept through in its last travel.
    pub swept: Aabb,
    /// `horizontalCollision` of that travel.
    pub horizontal_collision: bool,
}
