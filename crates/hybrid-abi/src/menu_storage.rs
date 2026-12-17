//! Optional storage lifetimes for plugin menus.
use super::prelude::*;

interface! {
    /// Tracks player contributions to virtual inventories, independent of their viewers.
    pub interface MenuStorage = "hybrid.menu_storage" (1, 1), export hybrid_menu_storage {
        /// Start tracking player deposits. Existing stacks belong to the plugin.
        fn track(plugin: PluginId, container: u64) [global];
        /// Outstanding deposits when no menu holds the container. One line per contribution,
        /// with zero-based slot, decimal count and the owner's 32 hexadecimal UUID digits.
        /// The caller must retain exclusive ownership until it releases the container.
        fn deposits(plugin: PluginId, container: u64) -> Str [global];
        /// Attach empty fallback storage to an unrestricted block session. A double
        /// chest uses one handle per half. Zero denotes an absent second half.
        fn attach(ctx: Ctx, player: Uuid, session: u64, first: u64, second: u64) [write(player)];
        /// Return the entire stack only if it fits. False leaves the inventory unchanged.
        fn restore(ctx: Ctx, player: Uuid, stack: ItemStack) -> Bool [write(player)];
        /// Commit a saved stack and its unique receipt together before exposing the items.
        /// Replaying the last receipt succeeds without adding anything. Finish cleanup
        /// before starting another receipt for this player. False means no room.
        fn restore_saved(ctx: Ctx, player: Uuid, stack: ItemStack, receipt: Uuid) -> Bool [write(player)];
    }
}
decl! { types {} consts {} structs {} }
unit!(MenuStorage);
