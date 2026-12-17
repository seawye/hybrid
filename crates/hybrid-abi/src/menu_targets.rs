//! Optional live menu bindings. The original inventory interface remains usable independently.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// The owner of a live menu's top slots.
        pub mod menu_owner: u32 {
            /// The inventory of one block entity.
            BLOCK = 1,
            /// Both halves of a chest in menu order.
            DOUBLE = 2,
            /// A player's 36 storage slots.
            PLAYER = 3,
            /// A player's private ender chest.
            ENDER = 4,
            /// A living merchant's offers and a new pair of payment slots.
            TRADER = 5,
            /// A workstation with no block entity inventory.
            STATION = 6,
        }
    }
    structs {
        /// One binding, captured when a view is built.
        pub struct MenuTarget {
            /// Size in bytes.
            pub size: u32,
            /// One of [`menu_owner`].
            pub kind: u32,
            /// The owning world.
            pub world: WorldHandle,
            /// The player or merchant that owns the contents.
            pub entity: Uuid,
            /// Block position or first half.
            pub pos: BlockPos,
            /// Second half of a double chest.
            pub other: BlockPos,
            /// First block entity identity, from `identity`.
            pub first: u32,
            /// Second block entity identity.
            pub second: u32,
            /// Require normal interaction range while open.
            pub reachable: Bool,
            /// A nonzero session identifier chosen by the caller.
            pub session: u64,
        }
    }
}

interface! {
    /// Live menus with an explicit owner independent of the viewer.
    pub interface MenuTargets = "hybrid.menu_targets" (1, 0), export hybrid_menu_targets {
        /// The identity of the block entity at this position. Replacement invalidates the identity.
        fn identity(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> u32 [read(world, pos)];
        /// Open a validated live binding and return the window id. A trader must be free.
        fn open_target(ctx: Ctx, player: Uuid, target: In<MenuTarget>, name: Str, title: Text) -> u32 [write(player)];
        /// Close only the given session. A superseded close has no effect.
        fn close_target(ctx: Ctx, player: Uuid, session: u64) -> Bool [write(player)];
        /// Opens a binding across worlds in a global callback, with both worlds lent.
        fn open_remote(ctx: Ctx, player: Uuid, target: In<MenuTarget>, name: Str, title: Text) -> u32 [host];
        /// Closes a cross-world session while the worlds are lent, releasing its owner immediately.
        fn close_remote(ctx: Ctx, player: Uuid, session: u64) -> Bool [host];

    }
}
unit!(MenuTargets);
