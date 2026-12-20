//! `hybrid.client`: what only the clients a plugin names see, without changing the world:
//! boss bars and scoreboards of plugins, a player's own world border, animations and effects,
//! fake entities (holograms, packet NPCs), tab list entries, map canvases, cookies and links.
//!
//! Everything here is a view: the host knows it per viewer and sends it again when the client
//! loses it (a world change, a respawn, the viewer coming into range again, a reconfiguration),
//! so a plugin sets it once. One-shot functions (`show_*`, `animate`, `level_event`, ...) are
//! marked as such: the game may overwrite what they show with its own state.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Animations of an entity ([`AnimationSpec::kind`]).
        pub mod animation: u32 {
            /// Swings the main hand.
            SWING_MAIN_HAND = 0,
            /// Swings the off hand.
            SWING_OFF_HAND = 1,
            /// Leaves the bed. The `entity` argument must refer to a player. Sending this animation
            /// for another entity can disconnect clients.
            WAKE_UP = 2,
            /// The particles of a critical hit around the entity.
            CRITICAL_HIT = 3,
            /// The particles of an enchanted hit around the entity.
            MAGIC_CRITICAL_HIT = 4,
            /// The hurt tilt, hit from [`AnimationSpec::yaw`] (degrees, 0 = from the front).
            HURT = 5,
            /// The entity picks up the item, experience orb or arrow [`AnimationSpec::target`]
            /// ([`AnimationSpec::amount`] items); the client removes the picked up entity.
            PICKUP = 6,
            /// An entity event, Vanilla's `EntityEvent` id in [`AnimationSpec::data`] (the
            /// totem, love hearts, a death, ...).
            ENTITY_EVENT = 7,
        }
        /// Screens over the whole view ([`Client::show_screen`]).
        pub mod screen: u32 {
            /// The end poem and credits.
            CREDITS = 0,
            /// The demo screen.
            DEMO = 1,
            /// The elder guardian's curse with its sound.
            ELDER_GUARDIAN = 2,
            /// The elder guardian's curse without its sound.
            ELDER_GUARDIAN_SILENT = 3,
        }
        /// Points of an entity ([`LookSpec`]).
        pub mod look_anchor: u32 {
            /// Its feet.
            FEET = 0,
            /// Its eyes.
            EYES = 1,
        }
        /// Flags of [`LookSpec::flags`].
        pub mod look_flag: u32 {
            /// Look at the entity [`LookSpec::entity`] (its `entity_anchor`) instead of `pos`;
            /// the client follows it.
            AT_ENTITY = 1,
        }
        /// Flags of [`LevelEventSpec::flags`].
        pub mod level_event_flag: u32 {
            /// Every viewer hears it wherever it is (`globalLevelEvent`: the wither's spawn,
            /// the dragon's death); without it only within 64 blocks when the host picks the
            /// viewers.
            GLOBAL = 1,
        }
        /// Flags of a boss bar ([`BarSpec::flags`]).
        pub mod bar_flag: u32 {
            /// Darkens the sky.
            DARKEN_SCREEN = 1,
            /// Plays the boss music.
            PLAY_MUSIC = 2,
            /// Creates fog.
            CREATE_FOG = 4,
        }
        /// Flags of a team of a board ([`TeamSpec::flags`]).
        pub mod team_flag: u32 {
            /// Members can hurt each other.
            FRIENDLY_FIRE = 1,
            /// Members see invisible members.
            SEE_FRIENDLY_INVISIBLES = 2,
        }
        /// Flags of a tab list entry ([`TabEntry::flags`]).
        pub mod tab_flag: u32 {
            /// Shown in the list (an unlisted entry still gives a fake player its skin).
            LISTED = 1,
            /// Shows the hat layer of the skin.
            SHOW_HAT = 2,
        }
        /// Flags of a map update ([`MapUpdate::flags`]).
        pub mod map_update_flag: u32 {
            /// The client shows the map as locked.
            LOCKED = 1,
            /// The update carries colours ([`MapUpdate::colors`] for its area).
            COLORS = 2,
            /// The update carries cursors: [`MapUpdate::cursors`] replace the client's.
            CURSORS = 4,
        }
        /// Actions of [`Client::chat_completions`].
        pub mod completion_action: u32 {
            /// Adds the entries.
            ADD = 0,
            /// Removes the entries.
            REMOVE = 1,
            /// Replaces all entries.
            SET = 2,
        }
        /// Kinds of server links ([`ServerLink::kind`]), Vanilla's `KnownLinkType` ids.
        pub mod server_link: u32 {
            /// Report a bug.
            REPORT_BUG = 0,
            /// Community guidelines.
            COMMUNITY_GUIDELINES = 1,
            /// Support.
            SUPPORT = 2,
            /// Status.
            STATUS = 3,
            /// Feedback.
            FEEDBACK = 4,
            /// Community.
            COMMUNITY = 5,
            /// Website.
            WEBSITE = 6,
            /// Forums.
            FORUMS = 7,
            /// News.
            NEWS = 8,
            /// Announcements.
            ANNOUNCEMENTS = 9,
            /// A link with its own label ([`ServerLink::label`]).
            CUSTOM = 0xFFFF_FFFF,
        }
        /// Limits of the client views.
        pub mod client_limits: u32 {
            /// The most boss bars, boards, fake entities and tab entries a plugin holds at
            /// once, each.
            MAX_HANDLES = 4096,
            /// The longest cookie in bytes.
            MAX_COOKIE = 5120,
            /// The most server links of one call.
            MAX_LINKS = 64,
            /// The most names of one call (team members, chat completions).
            MAX_NAMES = 4096,
            /// Since 1.2. The most entity views ([`Client::entity_view`]) one viewer has at
            /// once, over all plugins.
            MAX_ENTITY_VIEWS = 1024,
        }
    }
    structs {
        /// A boss bar of a plugin ([`Client::bar_create`], [`Client::bar_set`]).
        pub struct BarSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name.
            pub name: Text,
            /// Its progress, 0 to 1.
            pub progress: f32,
            /// One of `bossbar_color` (`hybrid.bossbars`).
            pub color: u32,
            /// One of `bossbar_style` (`hybrid.bossbars`).
            pub style: u32,
            /// Bits of [`bar_flag`].
            pub flags: u32,
        }
        /// An objective of a board ([`Client::board_objective`]).
        pub struct ObjectiveSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name (no spaces).
            pub name: Str,
            /// Its display name.
            pub display: Text,
            /// One of `render_type` (`hybrid.scoreboard`).
            pub render_type: u32,
            /// One of `number_format` (`hybrid.scoreboard`).
            pub number_format: u32,
            /// The number format's value (`STYLED`: a JSON text whose style counts, `FIXED`:
            /// the text shown).
            pub format_value: Text,
        }
        /// A score of a board ([`Client::board_score`]).
        pub struct ScoreSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The value.
            pub value: i32,
            /// The name shown instead of the holder; empty for none.
            pub display: Text,
            /// One of `number_format` (`hybrid.scoreboard`); `NONE` takes the objective's.
            pub number_format: u32,
            /// The number format's value, as in [`ObjectiveSpec::format_value`].
            pub format_value: Text,
        }
        /// A team of a board ([`Client::board_team`]); the options take their `/team modify`
        /// forms.
        pub struct TeamSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name.
            pub name: Str,
            /// Its display name; empty: its name.
            pub display: Text,
            /// The prefix of members' names.
            pub prefix: Text,
            /// The suffix of members' names.
            pub suffix: Text,
            /// The colour name, or empty or `reset` for none.
            pub color: Str,
            /// Bits of [`team_flag`].
            pub flags: u32,
            /// `nametagVisibility` (`always`, `never`, `hideForOtherTeams`,
            /// `hideForOwnTeam`); empty: `always`.
            pub nametag_visibility: Str,
            /// `deathMessageVisibility`, as `nametag_visibility`.
            pub death_message_visibility: Str,
            /// `collisionRule` (`always`, `never`, `pushOtherTeams`, `pushOwnTeam`); empty:
            /// `always`.
            pub collision_rule: Str,
        }
        /// A world border one player sees ([`Client::set_border`]). It only shows: the server
        /// keeps the world's border for damage and movement.
        pub struct ClientBorder {
            /// Size of this record in bytes.
            pub size: u32,
            /// Centre X.
            pub center_x: f64,
            /// Centre Z.
            pub center_z: f64,
            /// The diameter now.
            pub diameter: f64,
            /// The diameter it grows or shrinks to (equal to `diameter` for none).
            pub target: f64,
            /// Ticks until it reaches `target`.
            pub lerp_ticks: i64,
            /// Warning distance in blocks.
            pub warning_blocks: i32,
            /// Warning time in seconds.
            pub warning_time: i32,
        }
        /// An animation ([`Client::animate`]).
        pub struct AnimationSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`animation`].
            pub kind: u32,
            /// `PICKUP`: the network id of the entity picked up.
            pub target: i32,
            /// `PICKUP`: the number of items.
            pub amount: i32,
            /// `HURT`: where the hit comes from, in degrees relative to the entity's view.
            pub yaw: f32,
            /// `ENTITY_EVENT`: the event id (0 to 255).
            pub data: i32,
        }
        /// A level event ([`Client::level_event`]): Vanilla's `LevelEvent` id and data (sounds,
        /// particles of a block break, a door, a dispenser, ...).
        pub struct LevelEventSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Where it happens.
            pub pos: BlockPos,
            /// The event id.
            pub event: i32,
            /// Its data (a block state id, a direction, a colour, ...).
            pub data: i32,
            /// Bits of [`level_event_flag`].
            pub flags: u32,
        }
        /// Where a player turns its view ([`Client::look_at`]).
        pub struct LookSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Bits of [`look_flag`].
            pub flags: u32,
            /// The point of the player that aims ([`look_anchor`]).
            pub anchor: u32,
            /// The point to look at (without [`look_flag::AT_ENTITY`]).
            pub pos: Vec3,
            /// The network id of the entity to look at ([`look_flag::AT_ENTITY`]).
            pub entity: i32,
            /// The point of that entity ([`look_anchor`]).
            pub entity_anchor: u32,
        }
        /// An effect a client shows on an entity ([`Client::show_effect`]).
        pub struct ShownEffect {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its mob effect (`data.key` of e.g. `minecraft:speed`).
            pub effect: Key,
            /// Its amplifier, 0 to 255.
            pub amplifier: i32,
            /// Its duration in ticks; -1 for an infinite one.
            pub duration: i32,
            /// Bits of `effect_flag` (`hybrid.entities`).
            pub flags: u32,
        }
        /// A fake entity ([`Client::fake_spawn`]): an entity only its viewers see, with no
        /// server entity behind it (no ticks, no collisions, no saving).
        pub struct FakeEntitySpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its entity type (`data.key` of e.g. `minecraft:text_display`).
            pub kind: Key,
            /// Its UUID; [`Uuid::NIL`] for a random one. A fake player (kind
            /// `minecraft:player`) takes the UUID of a tab list entry ([`Client::tab_entry`]),
            /// whose profile gives it its name and skin.
            pub uuid: Uuid,
            /// Where it is.
            pub at: Location,
            /// Its saved data as binary NBT (a compound as `/summon` takes it, e.g. `text`,
            /// `billboard`, `CustomName`, `Glowing`, `item`, `block_state`); empty for none.
            /// The position, rotation, UUID and type come from this record.
            pub nbt: Bytes,
            /// The distance in blocks within which a viewer sees it; 0 for the server's entity
            /// view distance.
            pub range: f64,
        }
        /// A tab list entry of a plugin ([`Client::tab_entry`]).
        pub struct TabEntry {
            /// Size of this record in bytes.
            pub size: u32,
            /// The entry's UUID (its profile's); not the UUID of an online player.
            pub uuid: Uuid,
            /// The profile name, up to 16 characters.
            pub name: Str,
            /// The profile properties, a JSON array of `{"name", "value", "signature"}`
            /// (`textures` carries the skin); empty for none.
            pub properties: Str,
            /// Bits of [`tab_flag`].
            pub flags: u32,
            /// The latency in milliseconds (the bars).
            pub latency: i32,
            /// One of `game_mode` (spectators are listed last and greyed).
            pub game_mode: u32,
            /// The name shown in the list; empty: the profile name.
            pub display_name: Text,
            /// The order in the list (higher first).
            pub order: i32,
        }
        /// A cursor (decoration) of a map update ([`MapUpdate::cursors`]).
        pub struct MapCursor {
            /// Its type (`data.key` of a `minecraft:map_decoration_type`, e.g.
            /// `minecraft:player`).
            pub kind: Key,
            /// X on the map, -128 to 127 (two steps per pixel).
            pub x: i32,
            /// Z on the map, -128 to 127.
            pub z: i32,
            /// Rotation in 16ths of a full turn, 0 to 15.
            pub rotation: u32,
            /// Its label; empty for none.
            pub name: Text,
        }
        /// What a map canvas shows its viewers ([`Client::map_update`]).
        pub struct MapUpdate {
            /// Size of this record in bytes.
            pub size: u32,
            /// Bits of [`map_update_flag`].
            pub flags: u32,
            /// Its scale, 0 to 4.
            pub scale: u32,
            /// The first column of the colours, 0 to 127.
            pub x: u32,
            /// The first row of the colours, 0 to 127.
            pub z: u32,
            /// Columns of the colours.
            pub width: u32,
            /// Rows of the colours.
            pub height: u32,
            /// `width * height` map colour ids, row by row.
            pub colors: Items<u8>,
            /// The cursors ([`map_update_flag::CURSORS`]).
            pub cursors: Items<MapCursor>,
        }
        /// A link of the pause menu ([`Client::server_links`]).
        pub struct ServerLink {
            /// One of [`server_link`].
            pub kind: u32,
            /// The label of a [`server_link::CUSTOM`] link.
            pub label: Text,
            /// The URL.
            pub url: Str,
        }
    }
}

interface! {
    /// What only the clients a plugin names see. Every function works from any thread and is
    /// sent to a viewer in order with the game's packets; a viewer that is offline is skipped
    /// (one named alone: [`status::NOT_FOUND`]). Handles (bars, boards, fake entities, tab
    /// entries) belong to the plugin that made them; the host takes them from every viewer
    /// when the plugin releases them or is disabled, and forgets a viewer when it leaves.
    pub interface Client = "hybrid.client" (1, 2), export hybrid_client {
        /// A boss bar of the plugin, shown to nobody yet; writes its handle.
        fn bar_create(plugin: PluginId, spec: In<BarSpec>) -> u64 [global];
        /// Changes a boss bar; its viewers see the change.
        fn bar_set(plugin: PluginId, bar: u64, spec: In<BarSpec>) [global];
        /// Shows (non-zero) a boss bar to players or takes it from them. The host shows it
        /// again after a reconfiguration.
        fn bar_show(plugin: PluginId, bar: u64, viewers: Items<Uuid>, shown: Bool) [global];
        /// Takes a boss bar from its viewers and frees its handle.
        fn bar_release(plugin: PluginId, bar: u64) [global];
        /// A scoreboard of the plugin (Bukkit's `getNewScoreboard`), shown to nobody yet;
        /// writes its handle. Handle 0 names the main scoreboard in [`Client::board_show`].
        /// Like the main one, a board sends its viewers the objectives that are in a display
        /// slot, and every team.
        fn board_create(plugin: PluginId) -> u64 [global];
        /// Adds an objective to a board, or changes the one of that name (its criterion is
        /// `dummy`).
        fn board_objective(plugin: PluginId, board: u64, spec: In<ObjectiveSpec>) [global];
        /// Removes an objective of a board with its scores.
        fn board_objective_remove(plugin: PluginId, board: u64, name: Str) [global];
        /// Shows an objective of a board in a display slot (`display_slot` of
        /// `hybrid.scoreboard`); an empty name clears the slot.
        fn board_display(plugin: PluginId, board: u64, slot: u32, objective: Str) [global];
        /// Sets a holder's score in an objective of a board.
        fn board_score(plugin: PluginId, board: u64, objective: Str, holder: Str, spec: In<ScoreSpec>) [global];
        /// Resets a holder's score in an objective of a board (empty objective: in all).
        fn board_score_reset(plugin: PluginId, board: u64, objective: Str, holder: Str) [global];
        /// Adds a team to a board, or changes the one of that name.
        fn board_team(plugin: PluginId, board: u64, spec: In<TeamSpec>) [global];
        /// Removes a team of a board.
        fn board_team_remove(plugin: PluginId, board: u64, name: Str) [global];
        /// Puts holders (player names, entity UUIDs as text) into a team of a board, leaving
        /// their team of that board (`add` non-zero), or takes them out of it.
        fn board_team_members(plugin: PluginId, board: u64, team: Str, holders: Items<Str>, add: Bool) [global];
        /// Shows a board to a player instead of the scoreboard it sees (Bukkit's
        /// `setScoreboard`); 0 shows the main scoreboard again. The player gets no changes of
        /// the main scoreboard while it sees a board; the host shows the board again after a
        /// reconfiguration. A board of another plugin is [`status::NOT_FOUND`].
        fn board_show(plugin: PluginId, player: Uuid, board: u64) [global];
        /// Frees a board; its viewers see the main scoreboard again.
        fn board_release(plugin: PluginId, board: u64) [global];
        /// Shows a player a world border of its own (null: the border of its world again).
        /// The host keeps it over world changes, respawns and reconfigurations until it is
        /// cleared or the player leaves; a growing or shrinking border goes on from where it is.
        /// The world's border changes no longer reach the player while it has its own.
        fn set_border(plugin: PluginId, player: Uuid, border: Opt<ClientBorder>) [global];
        /// One-shot: an animation of the entity with network id `entity` (a fake entity's
        /// too) for players.
        fn animate(plugin: PluginId, entity: i32, spec: In<AnimationSpec>, viewers: Items<Uuid>) [global];
        /// One-shot: the breaking progress of a block as seen from the entity `source` (a
        /// network id; one progress per source), `stage` 0 to 9; any other stage removes it.
        /// Viewers in another world are skipped.
        fn block_damage(plugin: PluginId, world: WorldHandle, pos: BlockPos, source: i32, stage: i32, viewers: Items<Uuid>) [global];
        /// One-shot: a level event in a world for players; no viewers: the players of the world
        /// within 64 blocks (all of them with [`level_event_flag::GLOBAL`]).
        fn level_event(plugin: PluginId, world: WorldHandle, spec: In<LevelEventSpec>, viewers: Items<Uuid>) [global];
        /// One-shot: the health, food and saturation the player's display shows, until the game
        /// sends its own.
        fn show_health(plugin: PluginId, player: Uuid, health: f32, food: i32, saturation: f32) [global];
        /// One-shot: the experience bar (progress 0 to 1), level and total the player's display
        /// shows, until the game sends its own.
        fn show_experience(plugin: PluginId, player: Uuid, progress: f32, level: i32, total: i32) [global];
        /// One-shot: an effect the player's client shows on the entity `entity` (a network id;
        /// the player's own shows in its HUD).
        fn show_effect(plugin: PluginId, player: Uuid, entity: i32, spec: In<ShownEffect>) [global];
        /// One-shot: the player's client no longer shows the effect on the entity.
        fn hide_effect(plugin: PluginId, player: Uuid, entity: i32, effect: Key) [global];
        /// One-shot: the player sees through the eyes of the entity `entity` (a network id; its
        /// own id: its own eyes again), as a spectator does.
        fn camera(plugin: PluginId, player: Uuid, entity: i32) [global];
        /// One-shot: clears the player's title (`reset` non-zero: also its times).
        fn clear_title(plugin: PluginId, player: Uuid, reset: Bool) [global];
        /// One-shot: shows the player a screen ([`screen`]).
        fn show_screen(plugin: PluginId, player: Uuid, screen: u32) [global];
        /// One-shot: turns the player's view.
        fn look_at(plugin: PluginId, player: Uuid, spec: In<LookSpec>) [global];
        /// One-shot: the permission level (0 to 4) the player's client believes it has (what
        /// its game mode switcher and debug keys offer), until the server sends its own.
        fn show_op_level(plugin: PluginId, player: Uuid, level: u32) [global];
        /// One-shot: the data of a block entity as the player's client shows it (a sign's text,
        /// a banner's patterns, a skull's profile), `kind` a key of a block entity type,
        /// `nbt` its saved data as binary NBT, until the block changes.
        fn show_block_entity(plugin: PluginId, player: Uuid, pos: BlockPos, kind: Key, nbt: Bytes) [global];
        /// A fake entity of the plugin in a world, seen by nobody yet; writes its network id
        /// (unique among all entities of the server). Kinds the server does not model are
        /// [`status::UNSUPPORTED`].
        fn fake_spawn(plugin: PluginId, spec: In<FakeEntitySpec>) -> i32 [global];
        /// Moves a fake entity, also into another world.
        fn fake_move(plugin: PluginId, id: i32, to: In<Location>) [global];
        /// Merges binary NBT into a fake entity's data (as `/data merge entity`); its viewers
        /// see the change.
        fn fake_data(plugin: PluginId, id: i32, nbt: Bytes) [global];
        /// Sets the items a fake entity shows in its equipment slots (`equipment_slot` of
        /// `hybrid.players`; the host copies the stacks).
        fn fake_equipment(plugin: PluginId, id: i32, items: Items<EquipmentItem>) [global];
        /// Lets players see a fake entity (`shown` non-zero) or not. A viewer sees it while it
        /// is in the fake's world within its range; the host spawns it again after a world
        /// change, a respawn and a reconfiguration.
        fn fake_show(plugin: PluginId, id: i32, viewers: Items<Uuid>, shown: Bool) [global];
        /// Removes a fake entity from its viewers and frees its id.
        fn fake_remove(plugin: PluginId, id: i32) [global];
        /// Adds a tab list entry of the plugin, or changes the one with its UUID, for players;
        /// no viewers: for everyone, also players that join later. Viewers keep it over
        /// reconfigurations until it is removed.
        fn tab_entry(plugin: PluginId, entry: In<TabEntry>, viewers: Items<Uuid>) [global];
        /// Removes a tab list entry of the plugin from players; no viewers: from everyone, and
        /// frees it.
        fn tab_remove(plugin: PluginId, uuid: Uuid, viewers: Items<Uuid>) [global];
        /// Lists (non-zero) or unlists the online player `player` in the tab list of `viewer`
        /// (Paper's `unlistPlayer`): kept while the viewer is online, also when the player
        /// joins again.
        fn tab_listed(plugin: PluginId, viewer: Uuid, player: Uuid, listed: Bool) [global];
        /// One-shot: shows players what a map canvas draws (Bukkit's `MapRenderer`s): colours
        /// of an area and the cursors of the map with id `map`.
        fn map_update(plugin: PluginId, map: i32, spec: In<MapUpdate>, viewers: Items<Uuid>) [global];
        /// Stores a cookie on the player's client (up to [`client_limits::MAX_COOKIE`] bytes);
        /// the client keeps it over transfers to other servers.
        fn store_cookie(plugin: PluginId, player: Uuid, key: Str, value: Bytes) [global];
        /// Sets the links of the player's pause menu.
        fn server_links(plugin: PluginId, player: Uuid, links: Items<ServerLink>) [global];
        /// Changes the extra chat completions of the player's client ([`completion_action`]).
        fn chat_completions(plugin: PluginId, player: Uuid, action: u32, entries: Items<Str>) [global];
        /// Since 1.1. Asks the player's client for a cookie it stores; its answer comes as
        /// `COOKIE_RESPONSE` (also when it has none).
        fn request_cookie(plugin: PluginId, player: Uuid, key: Str) [global];
        /// Since 1.2. How the player `viewer` sees the real entity with network id `entity`
        /// ([`super::entities::prop::NETWORK_ID`]), as binary NBT of its common data: `Glowing`,
        /// `Invisible`, `HasVisualFire`, `Sneaking`, `Sprinting`, `Swimming`, `FallFlying`
        /// (flags), `CustomName` (a text component), `CustomNameVisible`, `Silent`, `NoGravity`,
        /// `TicksFrozen` and `Pose` (a pose name such as `sleeping` or `crouching`). Each key
        /// given shows that value to the viewer instead of the entity's own; the others show
        /// the entity's own. The host keeps it with the viewer and applies it whenever the
        /// viewer gets the entity's data again (the entity coming into range, a respawn, a world
        /// change, a reconfiguration), until the plugin calls this again (a new view replaces
        /// its old one; empty NBT removes it and the viewer sees the entity's own data), is
        /// disabled or the viewer leaves. Views of several plugins on one entity apply in the
        /// order they were set. Other keys are [`status::INVALID_ARGUMENT`]; more than
        /// [`client_limits::MAX_ENTITY_VIEWS`] views of one viewer [`status::LIMIT`].
        fn entity_view(plugin: PluginId, viewer: Uuid, entity: i32, nbt: Bytes) [global];
    }
}

pub use super::players::EquipmentItem;

unit!(Client);
