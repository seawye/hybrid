//! `hybrid.scoreboard`: the main scoreboard: objectives, scores and teams.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Scoreboard display slots, Vanilla's `DisplaySlot` ids; the team sidebars follow as
        /// `SIDEBAR_TEAM_BLACK + colour index`.
        pub mod display_slot: u32 {
            /// The player list.
            LIST = 0,
            /// The sidebar.
            SIDEBAR = 1,
            /// Below the name.
            BELOW_NAME = 2,
            /// The sidebar of members of black teams (+ colour index up to 15, white).
            SIDEBAR_TEAM_BLACK = 3,
        }
        /// How an objective shows its scores (`RenderType`). Since 1.1.
        pub mod render_type: u32 {
            /// Numbers.
            INTEGER = 0,
            /// Hearts.
            HEARTS = 1,
        }
        /// A number format (`NumberFormat`) and what its value is. Since 1.1.
        pub mod number_format: u32 {
            /// None (the objective's, or plain numbers).
            NONE = 0,
            /// No number.
            BLANK = 1,
            /// The number in the style of the value, a JSON text.
            STYLED = 2,
            /// The value, a JSON text, instead of the number.
            FIXED = 3,
        }
        /// Team options ([`team_set`](Scoreboard::team_set)), as `/team modify` names them.
        pub mod team_option: u32 {
            /// `displayName` (a text).
            DISPLAY_NAME = 0,
            /// `color` (a colour name or `reset`).
            COLOR = 1,
            /// `prefix` (a text).
            PREFIX = 2,
            /// `suffix` (a text).
            SUFFIX = 3,
            /// `friendlyFire` (`true`/`false`).
            FRIENDLY_FIRE = 4,
            /// `seeFriendlyInvisibles` (`true`/`false`).
            SEE_FRIENDLY_INVISIBLES = 5,
            /// `nametagVisibility` (its Vanilla value).
            NAMETAG_VISIBILITY = 6,
            /// `deathMessageVisibility` (its Vanilla value).
            DEATH_MESSAGE_VISIBILITY = 7,
            /// `collisionRule` (its Vanilla value).
            COLLISION_RULE = 8,
        }
    }
    structs {
        /// A team of the main scoreboard (`team`): its options as `/team modify` takes them.
        pub struct TeamInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name.
            pub name: Str,
            /// The display name as JSON text.
            pub display_name: Str,
            /// The prefix as JSON text.
            pub prefix: Str,
            /// The suffix as JSON text.
            pub suffix: Str,
            /// The colour name, or `reset`.
            pub color: Str,
            /// Friendly fire.
            pub friendly_fire: Bool,
            /// Members see invisible members.
            pub see_friendly_invisibles: Bool,
            /// `nametagVisibility`.
            pub nametag_visibility: Str,
            /// `deathMessageVisibility`.
            pub death_message_visibility: Str,
            /// `collisionRule`.
            pub collision_rule: Str,
            /// The members in join order (names, or entity UUIDs as text).
            pub members: Items<Str>,
        }
        /// An objective of the main scoreboard (`objectives`). Since 1.1.
        pub struct ObjectiveInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name.
            pub name: Str,
            /// Its criterion, e.g. `dummy`.
            pub criterion: Str,
            /// The display name as JSON text.
            pub display: Str,
            /// One of [`render_type`].
            pub render_type: u32,
            /// One of [`number_format`].
            pub number_format: u32,
            /// The number format's value as JSON text; empty for none.
            pub format_value: Str,
            /// The display slots ([`display_slot`]) that show it.
            pub slots: Items<u32>,
        }
        /// A score of an objective (`scores`). Since 1.1.
        pub struct ScoreInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// The holder.
            pub holder: Str,
            /// The value.
            pub value: i32,
            /// Locked (`trigger` objectives).
            pub locked: Bool,
            /// The display name override as JSON text; empty for none.
            pub display: Str,
            /// One of [`number_format`].
            pub number_format: u32,
            /// The number format's value as JSON text; empty for none.
            pub format_value: Str,
        }
    }
}

interface! {
    /// Objectives, scores and teams of the main scoreboard. A holder is a player name or an
    /// entity UUID as text. From any thread.
    pub interface Scoreboard = "hybrid.scoreboard" (1, 1), export hybrid_scoreboard {
        /// Adds an objective: name, criterion (e.g. `dummy`), display name.
        /// [`status::INVALID_ARGUMENT`] when it exists.
        fn objective_add(plugin: PluginId, name: Str, criterion: Str, display: Text) [global];
        /// Removes an objective.
        fn objective_remove(plugin: PluginId, name: Str) [global];
        /// Shows an objective in a display slot ([`display_slot`]); an empty name clears it.
        fn objective_display(plugin: PluginId, slot: u32, name: Str) [global];
        /// A score of a holder in an objective; [`status::NOT_FOUND`] when it has none.
        fn score(plugin: PluginId, objective: Str, holder: Str) -> i32 [global];
        /// Sets a score.
        fn score_set(plugin: PluginId, objective: Str, holder: Str, value: i32) [global];
        /// Resets a holder's score in an objective (empty: in all).
        fn score_reset(plugin: PluginId, objective: Str, holder: Str) [global];
        /// Adds a team.
        fn team_add(plugin: PluginId, name: Str) [global];
        /// Removes a team.
        fn team_remove(plugin: PluginId, name: Str) [global];
        /// Puts a holder into a team (leaving its old one).
        fn team_join(plugin: PluginId, team: Str, holder: Str) [global];
        /// Takes a holder out of its team.
        fn team_leave(plugin: PluginId, holder: Str) [global];
        /// Changes a team option ([`team_option`]): texts as JSON text or plain, the others
        /// in their `/team modify` form.
        fn team_set(plugin: PluginId, team: Str, option: u32, value: Str) [global];
        /// The team of a holder; [`status::NOT_FOUND`] for none.
        fn team_of(plugin: PluginId, holder: Str) -> Str [global];
        /// The teams' names in creation order.
        fn teams(plugin: PluginId) -> Each<Str> [global];
        /// A team (one element); [`status::NOT_FOUND`] for an unknown team.
        fn team(plugin: PluginId, name: Str) -> Each<TeamInfo> [global];
        /// Every objective. Since 1.1.
        fn objectives(plugin: PluginId) -> Each<ObjectiveInfo> [global];
        /// Changes an objective's display name and [`render_type`], as `/scoreboard
        /// objectives modify`. Since 1.1.
        fn objective_set(plugin: PluginId, name: Str, display: Text, render_type: u32) [global];
        /// Sets an objective's [`number_format`] with its value (JSON text). Since 1.1.
        fn objective_set_format(plugin: PluginId, name: Str, format: u32, value: Text) [global];
        /// The scores of an objective. Since 1.1.
        fn scores(plugin: PluginId, objective: Str) -> Each<ScoreInfo> [global];
        /// Every holder with a score. Since 1.1.
        fn holders(plugin: PluginId) -> Each<Str> [global];
        /// Locks or unlocks a score (creating it), as `/scoreboard players enable`. Since 1.1.
        fn score_set_locked(plugin: PluginId, objective: Str, holder: Str, locked: Bool) [global];
        /// Sets a score's display name (empty: none), creating it. Since 1.1.
        fn score_set_display(plugin: PluginId, objective: Str, holder: Str, display: Text) [global];
        /// Sets a score's [`number_format`] with its value (JSON text). Since 1.1.
        fn score_set_format(plugin: PluginId, objective: Str, holder: Str, format: u32, value: Text) [global];
    }
}

unit!(Scoreboard);
