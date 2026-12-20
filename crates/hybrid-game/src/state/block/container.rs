use crate::item::ItemStack;
use hybrid_protocol::text::Component;

/// The stacks and name of a container block entity (`RandomizableContainerBlockEntity`).
#[derive(Clone, Debug, PartialEq)]
pub struct Container {
    /// The stacks.
    pub items: Box<[ItemStack]>,
    /// `CustomName`.
    pub custom_name: Option<Component>,
    /// `LootTable`: the loot table that fills the container when it is first opened.
    pub loot_table: Option<String>,
    /// `LootTableSeed`.
    pub loot_seed: i64,
    /// Players that have it open (`ContainerOpenersCounter.openCount`).
    pub openers: i32,
    /// `lock` (`LockCode`).
    pub lock: Option<hybrid_nbt::Tag>,
    /// The lid of a shulker box (`ShulkerBoxBlockEntity`); `None` for every other container.
    pub lid: Option<ShulkerLid>,
    /// A plugin keeps the lid open (Paper's `openersCounter.opened`; not saved): it counts
    /// as one more viewer.
    pub plugin_open: bool,
    /// A plugin's `Inventory.setMaxStackSize` (Paper's `maxStack`; not saved): the most
    /// items of one slot instead of 99.
    pub max_stack: Option<u32>,
}

/// `ShulkerBoxBlockEntity.AnimationStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LidStatus {
    #[default]
    Closed,
    Opening,
    Opened,
    Closing,
}

/// The lid animation of a shulker box: its status and `progress` / `progressOld`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShulkerLid {
    pub status: LidStatus,
    pub progress: f32,
    pub progress_old: f32,
}
pub(crate) mod access {
    use hybrid_base::BlockPos;
    use hybrid_data::block::BlockState;

    /// A block container as `HopperBlockEntity.getContainerAt` sees it: one block entity or a
    /// double chest (`CompoundContainer`, first half first).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ContainerRef {
        /// One block entity.
        Block(BlockPos),
        /// Both halves of a double chest.
        Double(BlockPos, BlockPos),
        /// A container entity (chest and hopper minecarts, chest boats).
        Entity(hybrid_world::entity::EntityId),
        /// `ComposterBlock.getContainer`: the composter at the position with the state its
        /// container was made for (input below level 7, bone meal output at level 8, none at 7).
        Composter(BlockPos, BlockState),
    }
}
