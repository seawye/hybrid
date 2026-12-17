//! `hybrid.advancements`: the advancements of the data packs and the progress of players.
//! Granting and revoking are `hybrid.players`' `set_advancement`.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Advancement frames (`AdvancementType`).
        pub mod advancement_frame: u32 {
            /// `task`.
            TASK = 0,
            /// `challenge`.
            CHALLENGE = 1,
            /// `goal`.
            GOAL = 2,
        }
    }
    structs {
        /// A toast to show ([`Advancements::toast`]). Since 1.2.
        pub struct ToastSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The icon (the host copies the stack).
            pub icon: ItemStack,
            /// The title.
            pub title: Text,
            /// One of [`advancement_frame`]: the toast's frame and its header (advancement
            /// made, goal reached, challenge complete).
            pub frame: u32,
        }
        /// How an advancement shows in the advancement screen.
        pub struct AdvancementDisplay {
            /// The title as JSON text.
            pub title: Str,
            /// The description as JSON text.
            pub description: Str,
            /// The icon (a new handle the caller releases).
            pub icon: ItemStack,
            /// The background texture of a root; empty for none.
            pub background: Str,
            /// One of [`advancement_frame`].
            pub frame: u32,
            /// A toast when it is completed.
            pub show_toast: Bool,
            /// A chat message when it is completed.
            pub announce_to_chat: Bool,
            /// Hidden until it is completed.
            pub hidden: Bool,
            /// Its column in the screen.
            pub x: f32,
            /// Its row in the screen.
            pub y: f32,
        }
        /// One list of `requirements`: any of its criteria completes the list.
        pub struct AdvancementRequirement {
            /// The criteria names.
            pub criteria: Items<Str>,
        }
        /// An advancement (`info`).
        pub struct AdvancementInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its id.
            pub key: Str,
            /// Its parent's id; empty for a root.
            pub parent: Str,
            /// The id of the root of its tree.
            pub root: Str,
            /// Its children's ids.
            pub children: Items<Str>,
            /// Its criteria names.
            pub criteria: Items<Str>,
            /// All lists must be completed.
            pub requirements: Items<AdvancementRequirement>,
            /// Its name as JSON text (the decorated title, or the id).
            pub name: Str,
            /// It shows in the advancement screen; `display` is filled.
            pub has_display: Bool,
            /// How it shows.
            pub display: AdvancementDisplay,
            /// Experience its rewards give.
            pub reward_experience: i32,
        }
        /// A criterion of a player's progress.
        pub struct CriterionProgress {
            /// Its name.
            pub criterion: Str,
            /// It is obtained.
            pub done: Bool,
            /// When it was obtained (epoch milliseconds; 0 while it is not).
            pub obtained: i64,
        }
    }
}

interface! {
    /// The advancements of the data packs and the progress of players.
    pub interface Advancements = "hybrid.advancements" (1, 2), export hybrid_advancements {
        /// The ids of all advancements.
        fn list(plugin: PluginId) -> Each<Str> [global];
        /// An advancement (one element); [`status::NOT_FOUND`] for an unknown id.
        fn info(plugin: PluginId, key: Str) -> Each<AdvancementInfo> [global];
        /// A player's progress of an advancement: every criterion.
        fn progress(ctx: Ctx, player: Uuid, key: Str) -> Each<CriterionProgress> [read(player)];
        /// Since 1.1. Adds an advancement from its JSON (as a data pack's advancement file,
        /// read by the same parser); false when one of this id exists, [`status::INVALID`] for
        /// JSON the parser rejects. It stays over `/reload` until `remove`; every online
        /// player gets the new tree.
        fn load(plugin: PluginId, key: Str, json: Str) -> Bool [global];
        /// Since 1.1. Removes an advancement `load` added (false for others and unknown ids);
        /// its children leave the tree with it.
        fn remove(plugin: PluginId, key: Str) -> Bool [global];
        /// Since 1.2. Shows the player a toast as a completed advancement shows it, without an
        /// advancement: an icon, a title and the frame; nothing is saved and no message goes
        /// to the chat.
        fn toast(plugin: PluginId, player: Uuid, spec: In<ToastSpec>) [global];
    }
}

unit!(Advancements);
