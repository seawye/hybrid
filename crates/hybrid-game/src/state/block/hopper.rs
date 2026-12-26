/// A hopper block entity: its stacks and the transfer timing.
#[derive(Clone, Debug, PartialEq)]
pub struct Hopper {
    /// The five stacks.
    pub items: [crate::item::ItemStack; 5],
    /// `CustomName`.
    pub custom_name: Option<hybrid_protocol::text::Component>,
    /// `cooldownTime`: ticks until the next transfer attempt (`TransferCooldown`).
    pub cooldown_time: i32,
    /// `tickedGameTime`: the game time of the last tick.
    pub ticked_game_time: i64,
    /// `LootTable` not rolled yet.
    pub loot_table: Option<String>,
    /// `LootTableSeed`.
    pub loot_seed: i64,
    /// `lock` (`LockCode`).
    pub lock: Option<hybrid_nbt::Tag>,
    /// What the hopper waits for while it sleeps (runtime only).
    pub sleep: sleep::Sleep,
}
pub(crate) mod sleep {
    use hybrid_base::BlockPos;
    use hybrid_data::block::BlockState;

    /// A block the last attempt read.
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Watched {
        pub(crate) pos: BlockPos,
        pub(crate) state: BlockState,
        /// Whether it had a block entity.
        pub(crate) block_entity: bool,
        /// Whether that block entity is a container: the attempt reads its slots, so its changes
        /// count. Of any other block entity only its presence counts (a campfire or beehive above
        /// changes every tick, but the attempt reads none of it).
        pub(crate) container: bool,
    }

    /// What a sleeping hopper waits for (runtime only, never saved).
    #[derive(Clone, Debug, Default)]
    pub struct Sleep {
        /// Asleep since this [`crate::level::block_entity::BlockEntities::change_seq`].
        pub(crate) since: Option<u64>,
        /// The hopper's own state (`enabled`, `facing`).
        pub(crate) state: Option<BlockState>,
        /// The blocks in front and above, and the other halves of double chests there.
        pub(crate) watched: [Watched; 4],
        pub(crate) len: u8,
        /// The attempt came to a move plugins are asked about.
        pub(crate) moves: bool,
        /// When plugins were last asked about a move that found no room, asleep or awake.
        pub(crate) asked_at: Option<i64>,
        /// No block container in front: container entities there count.
        pub(crate) entities_front: bool,
        /// No block container above: container entities and items above count.
        pub(crate) entities_above: bool,
    }
}
