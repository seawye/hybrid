//! `hybrid.bossbars`: custom boss bars (Vanilla's `/bossbar` bars, saved with the world).

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Boss bar colours.
        pub mod bossbar_color: u32 {
            /// Pink.
            PINK = 0,
            /// Blue.
            BLUE = 1,
            /// Red.
            RED = 2,
            /// Green.
            GREEN = 3,
            /// Yellow.
            YELLOW = 4,
            /// Purple.
            PURPLE = 5,
            /// White.
            WHITE = 6,
        }
        /// Boss bar styles.
        pub mod bossbar_style: u32 {
            /// One bar.
            PROGRESS = 0,
            /// 6 notches.
            NOTCHED_6 = 1,
            /// 10 notches.
            NOTCHED_10 = 2,
            /// 12 notches.
            NOTCHED_12 = 3,
            /// 20 notches.
            NOTCHED_20 = 4,
        }
        /// Flags of an entity's boss bar ([`EntityBarState::flags`]). Since 1.1.
        pub mod bossbar_flag: u32 {
            /// Darkens the sky (the wither's bar).
            DARKEN_SCREEN = 1,
            /// Plays the boss music (the ender dragon's bar).
            PLAY_MUSIC = 2,
            /// Creates fog (the ender dragon's bar).
            CREATE_FOG = 4,
        }
    }
    structs {
        /// A boss bar's state (`get`, `set`).
        pub struct BossBarState {
            /// Size of this record in bytes.
            pub size: u32,
            /// The value, 0 to `max`.
            pub value: i32,
            /// The maximum, at least 1.
            pub max: i32,
            /// One of [`bossbar_color`].
            pub color: u32,
            /// One of [`bossbar_style`].
            pub style: u32,
            /// Visible.
            pub visible: Bool,
        }
        /// A boss bar with its name and players (`info`).
        pub struct BossBarInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its key.
            pub key: Str,
            /// Its name as JSON text.
            pub name: Str,
            /// Its state.
            pub state: BossBarState,
            /// The players it is shown to.
            pub players: Items<Uuid>,
        }
        /// The boss bar of an entity (`entity_bar`, `set_entity_bar`). Since 1.1.
        pub struct EntityBarState {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its progress, 0 to 1.
            pub progress: f32,
            /// One of [`bossbar_color`].
            pub color: u32,
            /// One of [`bossbar_style`].
            pub style: u32,
            /// [`bossbar_flag`] bits.
            pub flags: u32,
            /// Visible.
            pub visible: Bool,
        }
        /// The boss bar of an entity with its name and players (`entity_bar`). Since 1.1.
        pub struct EntityBarInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name as JSON text.
            pub name: Str,
            /// Its state.
            pub state: EntityBarState,
            /// The players it is shown to.
            pub players: Items<Uuid>,
        }
    }
}

output_by_pointer!(BossBarState);

interface! {
    /// Custom boss bars. A key is `namespace:path`; without a namespace the plugin's id. From
    /// any thread.
    pub interface BossBars = "hybrid.bossbars" (1, 1), export hybrid_bossbars {
        /// Creates a boss bar with a name.
        fn create(plugin: PluginId, key: Str, name: Text) [global];
        /// Removes a boss bar.
        fn remove(plugin: PluginId, key: Str) [global];
        /// A boss bar's state.
        fn get(plugin: PluginId, key: Str) -> BossBarState [global];
        /// Changes a boss bar's state.
        fn set(plugin: PluginId, key: Str, state: In<BossBarState>) [global];
        /// Renames a boss bar.
        fn set_name(plugin: PluginId, key: Str, name: Text) [global];
        /// Shows (non-zero) or hides a boss bar for a player.
        fn show(plugin: PluginId, key: Str, player: Uuid, shown: Bool) [global];
        /// The keys of all custom boss bars (also those of `/bossbar` and of other plugins).
        fn list(plugin: PluginId) -> Each<Str> [global];
        /// A boss bar with its name and players (one element); [`status::NOT_FOUND`] for an
        /// unknown key.
        fn info(plugin: PluginId, key: Str) -> Each<BossBarInfo> [global];
        /// Since 1.1. The boss bar of an entity (a wither's, the ender dragon's of its fight)
        /// with its name and players (one element); [`status::NOT_FOUND`] for an entity
        /// without one.
        fn entity_bar(ctx: Ctx, entity: Uuid) -> Each<EntityBarInfo> [read(entity)];
        /// Since 1.1. Changes the boss bar of an entity. The game changes it on as Vanilla
        /// does: the progress follows the entity's health, the players those near it.
        fn set_entity_bar(ctx: Ctx, entity: Uuid, state: In<EntityBarState>) [write(entity)];
        /// Since 1.1. Renames the boss bar of an entity (until the entity is renamed).
        fn set_entity_bar_name(ctx: Ctx, entity: Uuid, name: Text) [write(entity)];
        /// Since 1.1. Shows (non-zero) or hides the boss bar of an entity for a player.
        fn show_entity_bar(ctx: Ctx, entity: Uuid, player: Uuid, shown: Bool) [write(entity)];
    }
}

unit!(BossBars);
