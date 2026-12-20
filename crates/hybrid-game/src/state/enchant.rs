pub(crate) mod location {
    use crate::item::{EquipmentSlot, ItemStack};
    use hybrid_base::BlockPos;

    /// An active location based effect: the slot, the enchantment (registry id) and the index of
    /// the effect in its `location_changed` list, with the level it became active with.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Active {
        pub slot: EquipmentSlot,
        pub enchantment: u32,
        pub effect: usize,
        pub level: i32,
    }

    /// The tracked state of a living entity's location based enchantments.
    #[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
    pub struct LocationState {
        /// `lastPos` of `LivingEntity.baseTick`.
        pub last_pos: Option<BlockPos>,
        /// The equipment with location based effects as last seen (`collectEquipmentChanges`),
        /// by slot ordinal.
        pub last: [Option<ItemStack>; 8],
        /// `activeLocationDependentEnchantments`.
        pub active: Vec<Active>,
    }
}
