use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_protocol::packets::play::serverbound::Hand;

/// `ServerPlayerGameMode`: the digging state of a player.
#[derive(Clone, Debug, Default)]
pub struct Digging {
    /// The scenario harness sent a direct game mode action through the packet handler.
    #[cfg(feature = "test-support")]
    pub direct_block_use: bool,
    pub(crate) game_ticks: i32,
    pub(crate) is_destroying: bool,
    pub(crate) destroy_progress_start: i32,
    pub(crate) destroy_pos: Option<BlockPos>,
    pub(crate) destroy_direction: u8,
    pub(crate) has_delayed_destroy: bool,
    pub(crate) delayed_destroy_pos: BlockPos,
    pub(crate) delayed_tick_start: i32,
    /// Last game tick at which a delayed destroy may still complete (`fast_break_check`).
    pub(crate) delayed_deadline: i32,
    pub(crate) last_sent_state: i32,
    /// The world rule `anticheat.digging.fast-break-check`: stops are checked against the real
    /// time spent digging instead of Vanilla's start tick, too-fast breaks are rejected.
    pub fast_break_check: bool,
    /// The world rule `anticheat.digging.delayed-break-check`: a delayed destroy breaks the
    /// block only where the player could still start to dig it.
    pub delayed_break_check: bool,
    /// Highest block change sequence to acknowledge this tick (`ackBlockChangesUpTo`).
    pub ack_up_to: i32,
    /// `dropSpamThrottler` for creative drops.
    pub(crate) drop_spam: i32,
    /// The warnings the player's packets cause here (Vanilla logs every one).
    pub(crate) warnings: hybrid_base::log_limit::LogLimit,
    /// Whether the last `use_item_on` reached the item's own use on entities (spawn eggs,
    /// leads, minecarts): no block reacted and the item has no block use of its own.
    pub entity_item_use: bool,
    /// `FenceBlock.useWithoutItem` of the last `use_item_on`: the fence the player's leashed
    /// mobs get tied to (the world runs it next).
    pub bind_fence: Option<BlockPos>,
    /// The block a survival player started to break with its state then: the world runs the
    /// `hit_block` enchantment effects of the main hand next (`EnchantmentHelper.onHitBlock`).
    pub hit_block: Option<(BlockPos, BlockState)>,
    /// `BlockItem.useOn` fell back to `Item.use` of a consumable block item (carrots, berries)
    /// that could not be placed: the world starts using it with this hand next.
    pub start_using: Option<Hand>,
    /// The use on a block was an item interaction (`ItemStack.useOn` succeeded).
    pub(crate) item_used: bool,
    /// The use on a block succeeded with `SUCCESS_SERVER`: the player sees its own swing.
    pub(crate) swing_server: bool,
    /// The item of the stack in the hand when the use on a block started.
    pub(crate) use_before: u16,
    /// A plugin cancelled the use or the placement the client already predicted: the
    /// inventory is sent again so the client shows the stack the use left untouched.
    pub(crate) plugin_denied: bool,
    /// The container that opens once its loot is searched.
    pub(crate) waiting_menu: Option<Box<crate::state::menu::container::WaitingMenu>>,
}
