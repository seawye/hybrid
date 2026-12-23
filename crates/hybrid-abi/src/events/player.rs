//! Event records of players.

use crate::prelude::*;

decl! {
    types {
        /// Since 1.36. Renders a chat message for one viewer ([`ChatRendererOut`]): sets the
        /// whole line the viewer sees through `out` (a JSON text component or plain text); a
        /// viewer whose line is not set gets the server's.
        pub type ChatRenderFn = unsafe extern "C" fn(
            user: *mut c_void,
            ctx: Ctx,
            request: *const ChatRenderRequest,
            out: *const TextOut,
        ) -> Status;
        /// Since 1.36. Sets the renderer of a chat message ([`ChatRendererOut`]); `ctx` is the
        /// handler's context, `render` null removes it.
        pub type ChatRendererSetFn = unsafe extern "C" fn(
            state: *mut c_void,
            ctx: Ctx,
            render: Option<ChatRenderFn>,
            user: *mut c_void,
        );
        /// Since 1.44. Offers a resource pack ([`ResourcePacksOut`]), with the fields of
        /// `ResourcePackSpec` (`push_resource_pack`); the host copies them.
        /// [`crate::status::INVALID_ARGUMENT`] for a missing or too long URL or a hash that is
        /// no SHA-1, [`crate::status::LIMIT`] for more than 32 packs.
        pub type ResourcePackAddFn = unsafe extern "C" fn(
            state: *mut c_void,
            id: Uuid,
            url: Str,
            hash: Str,
            prompt: Text,
            required: Bool,
        ) -> Status;
    }
    consts {
        /// What a player does with an item frame ([`ItemFrameChangeEvent::action`]). Since 1.30.
        pub mod item_frame_action: u32 {
            /// Puts an item into the empty frame.
            PLACE = 0,
            /// Takes the item out (hits the frame).
            REMOVE = 1,
            /// Turns the item.
            ROTATE = 2,
        }
        /// How a player's permission changed ([`PermissionsEvent::change`]). Since 1.30.
        pub mod permission_change: u32 {
            /// A plugin granted or denied it (`commands.grant`).
            GRANTED = 0,
            /// A plugin revoked its grant (`commands.revoke`).
            REVOKED = 1,
            /// The grant ran out.
            EXPIRED = 2,
        }
        /// What a player does with a bucket ([`BucketEvent::action`]). Since 1.3.
        pub mod bucket_action: u32 {
            /// Empties it: places its fluid or releases its mob.
            EMPTY = 0,
            /// Fills it from a fluid or powder snow.
            FILL = 1,
        }
        /// Why a login was refused ([`LoginEvent::reason`]).
        pub mod login_reason: u32 {
            /// Not refused.
            ALLOWED = 0,
            /// The player or its address is banned.
            BANNED = 1,
            /// The whitelist is on and the player is not on it.
            NOT_WHITELISTED = 2,
            /// The server is full.
            FULL = 3,
            /// Refused by a plugin.
            PLUGIN = 4,
            /// Since 1.9. Only operators can join for now: a plugin the server requires
            /// (`plugins.required`) is not running. A handler cannot let the player in.
            MAINTENANCE = 5,
        }
        /// What a player does ([`InteractEvent::action`]).
        pub mod interact: u32 {
            /// Uses the item on a block (right click on a block).
            USE_ON_BLOCK = 0,
            /// Uses the item in the air (right click).
            USE_ITEM = 1,
            /// Hits a block (left click, start of breaking it).
            LEFT_CLICK_BLOCK = 2,
            /// Swings in the air (left click).
            LEFT_CLICK_AIR = 3,
            /// Steps on a pressure plate, tripwire or farmland (the item is empty).
            PHYSICAL = 4,
        }
        /// Why a player is teleported ([`PlayerTeleportEvent::cause`]).
        pub mod teleport_cause: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// `/tp`, `/teleport`, `/spreadplayers` and similar commands.
            COMMAND = 1,
            /// A plugin.
            PLUGIN = 2,
            /// An ender pearl.
            ENDER_PEARL = 3,
            /// A chorus fruit or another consumable that teleports.
            CONSUMABLE = 4,
            /// A spectator teleports to an entity.
            SPECTATE = 5,
            /// An end gateway.
            END_GATEWAY = 6,
            /// Dismounting a vehicle.
            DISMOUNT = 7,
            /// Since 1.39. A nether portal.
            NETHER_PORTAL = 8,
            /// Since 1.39. An end portal.
            END_PORTAL = 9,
        }
        /// Why a player respawns ([`RespawnLocationEvent::reason`]). Since 1.45.
        pub mod respawn_reason: u32 {
            /// It died and asked to respawn.
            DEATH = 0,
            /// It leaves the End through the exit portal, at once or after the credits.
            END_PORTAL = 1,
            /// It died and a plugin asked (`players.request_respawn`).
            PLUGIN = 2,
        }
        /// Resource pack statuses ([`ResourcePackEvent::status`]), Vanilla's action ids.
        pub mod resource_pack_status: u32 {
            /// Loaded.
            SUCCESSFULLY_LOADED = 0,
            /// The player declined it.
            DECLINED = 1,
            /// The download failed.
            FAILED_DOWNLOAD = 2,
            /// The player accepted it.
            ACCEPTED = 3,
            /// Downloaded.
            DOWNLOADED = 4,
            /// The URL is invalid.
            INVALID_URL = 5,
            /// Reloading failed.
            FAILED_RELOAD = 6,
            /// The client discarded it.
            DISCARDED = 7,
        }
        /// What a player does with a fishing rod ([`FishEvent::state`]).
        pub mod fish_state: u32 {
            /// The rod is cast.
            FISHING = 0,
            /// The bobber pulls a hooked entity.
            CAUGHT_ENTITY = 1,
            /// A fish (or other fishing loot) is caught.
            CAUGHT_FISH = 2,
            /// The bobber is reeled in from the ground.
            IN_GROUND = 3,
            /// The bobber is reeled in with nothing.
            REEL_IN = 4,
        }
        /// Since 1.2. Formats of [`PlayerTextEvent::text_out`] beyond [`text_format`], for
        /// `PLAYER_CHAT` only; hosts before 1.2 ignore them.
        pub mod chat_format: u32 {
            /// The whole chat line as a JSON text component (a plugin's chat format): sent as
            /// the message's unsigned content with a chat type that shows only the content, the
            /// sender stays the player and the signature stays.
            CHAT_LINE = 2,
        }
        /// Since 1.50. What becomes of a dead player's level and experience
        /// ([`PlayerDeathEvent::level_fate`]).
        pub mod level_fate: u32 {
            /// They stay with the inventory, and a kept inventory drops no experience.
            WITH_INVENTORY = 0,
            /// The player keeps them; `experience` drops all the same.
            KEEP = 1,
            /// The player respawns with `new_level`, `new_total_experience` and
            /// `new_experience`; `experience` drops.
            RESET = 2,
        }
    }
    structs {
        /// `PLAYER_JOIN` and `PLAYER_LEAVE`.
        pub struct PlayerJoinEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Its name.
            pub name: Str,
            /// Its world.
            pub world: WorldHandle,
            /// The join or leave message as a JSON text component (empty for none).
            pub message: Str,
            /// Replaces the message; an empty text shows none.
            pub message_out: *const TextOut,
        }
        /// `PLAYER_LOGIN`.
        pub struct LoginEvent {
            /// Header; `cancelled` is non-zero while the login is refused.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Its name.
            pub name: Str,
            /// Its IP address.
            pub address: Str,
            /// Why the server refused it, one of [`login_reason`] (`ALLOWED` when not).
            pub reason: u32,
            /// The refusal message as a JSON text component; empty when not refused.
            pub message: Str,
            /// Replaces the refusal message.
            pub message_out: *const TextOut,
            /// Since 1.18. The address and port the client connected to, from its handshake
            /// (e.g. `mc.example.org:25565`); empty when unknown.
            pub hostname: Str,
            /// Since 1.35. `PLAYER_PRE_LOGIN`: the properties of the profile the player logs in
            /// with (its skin and cape), as the session server's JSON array
            /// (`[{"name":…,"value":…,"signature":…}]`). Empty on `PLAYER_LOGIN`.
            pub properties: Str,
            /// Since 1.35. `PLAYER_PRE_LOGIN` only (null on `PLAYER_LOGIN`): replaces the profile
            /// this connection logs in with, as the session server's JSON object
            /// (`{"id":…,"name":…,"properties":[…]}`, any text format). The player, its own
            /// client and everyone who sees it get that profile; it is not stored. A missing
            /// `id` or `name` keeps the player's; a profile with an invalid name or more than
            /// the protocol allows is ignored.
            pub profile_out: *const TextOut,
            /// Since 1.46. `hostname` with the host exactly as the client sent it, up to a NUL:
            /// clients since 26.4 append what the player typed when it leads elsewhere
            /// (`mc.example.org.?_o=example.org%3A25565:25565`, Paper's `getHostname`).
            pub handshake_host: Str,
        }
        /// Since 1.44. `PLAYER_CONFIGURE`.
        pub struct PlayerConfigureEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player who joins.
            pub player: Uuid,
            /// Its name.
            pub name: Str,
            /// Its IP address.
            pub address: Str,
            /// The address and port the client connected to, from its handshake
            /// (e.g. `mc.example.org:25565`); empty when unknown.
            pub hostname: Str,
            /// The client's language as it sent it (e.g. `en_us`); empty when it has not yet.
            pub locale: Str,
            /// The client's protocol version (its own for an older client, also behind a
            /// Hybrid proxy; other proxies show theirs).
            pub protocol: i32,
            /// The number of its connection (`hybrid.network`).
            pub connection: u64,
            /// Offers the player resource packs.
            pub packs_out: *const ResourcePacksOut,
        }
        /// Since 1.44. Where a `PLAYER_CONFIGURE` handler offers resource packs. The client
        /// gets the server's own pack first and then these in the order they were offered, so
        /// later ones lie on top; a pack with the id, or the URL and hash, of an earlier one
        /// (the server's too) takes its place and is sent once. The player joins once the
        /// client answered for every pack, at the latest after the server's configuration
        /// timeout (60 seconds); a client that declines a `required` pack, or answers for one
        /// not in time, is disconnected. The answers come as `PLAYER_RESOURCE_PACK` events
        /// right after the join, and `push_resource_pack` and `pop_resource_pack` address the
        /// packs by their ids from then on. Clients before 1.20.3 hold one pack: they get the
        /// last one only, those before 1.20.2 right after the join.
        pub struct ResourcePacksOut {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to `add`.
            pub state: *mut c_void,
            /// Offers one more pack.
            pub add: ResourcePackAddFn,
        }
        /// `PLAYER_CHAT` and `PLAYER_COMMAND`.
        pub struct PlayerTextEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Its name.
            pub name: Str,
            /// The message, or the command line without `/`.
            pub text: Str,
            /// Replaces the text: for chat what the players see (the message stays signed, the
            /// new text is sent as its unsigned content; [`chat_format::CHAT_LINE`] replaces the
            /// whole line), for commands the command line that runs (plain).
            pub text_out: *const TextOut,
            /// Since 1.36. `PLAYER_CHAT`: the online players the message may go to (Bukkit's
            /// recipients, Paper's viewers); empty for commands.
            pub recipients: Items<Uuid>,
            /// Since 1.36. One entry per entry of `recipients`: non-zero when that player sees
            /// the message (all at first). Handlers clear an entry to hide the message from the
            /// player, or set it again. The signature stays as it is.
            pub receives: ItemsMut<Bool>,
            /// Since 1.36. `PLAYER_CHAT` (null for commands): sets a renderer (Paper's
            /// `ChatRenderer`), the last one set wins. After the handlers, unless the message is
            /// cancelled, the server calls it once per player who sees the message and once for
            /// the console (a nil `viewer`) on the handler's plugin, with no world; each line
            /// it renders goes to that viewer like [`chat_format::CHAT_LINE`] (the message
            /// stays signed). `user` must stay valid until the plugin is disabled.
            pub renderer_out: *const ChatRendererOut,
        }
        /// Since 1.36. Where a `PLAYER_CHAT` handler sets the message's renderer.
        pub struct ChatRendererOut {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to `set`.
            pub state: *mut c_void,
            /// Sets the renderer.
            pub set: ChatRendererSetFn,
        }
        /// Since 1.36. A chat message to render for one viewer ([`ChatRenderFn`]).
        pub struct ChatRenderRequest {
            /// Size of this record in bytes.
            pub size: u32,
            /// The player who sees the line; nil for the server console.
            pub viewer: Uuid,
            /// The player who sent the message.
            pub player: Uuid,
            /// Its name.
            pub name: Str,
            /// Its name as chat shows it (a JSON text component, e.g. with its team's format).
            pub display_name: Str,
            /// The message as a JSON text component (a handler's replacement text, else what
            /// the player wrote).
            pub message: Str,
        }
        /// One move of [`PlayersMovedEvent`].
        pub struct PlayerMove {
            /// The player.
            pub player: Uuid,
            /// Position at the start of the tick.
            pub from: Vec3,
            /// Position after its movement packets.
            pub to: Vec3,
        }
        /// `PLAYERS_MOVED`: all moves of one world in one tick.
        pub struct PlayersMovedEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The moves.
            pub moves: Items<PlayerMove>,
        }
        /// `PLAYER_MOVE`.
        pub struct PlayerMoveEvent {
            /// Header; cancellable: the player is set back to `from`.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Where it was.
            pub from: Location,
            /// Where it moves; changeable: the player is teleported there.
            pub to: Location,
            /// What the client's packet claims ([`worlds::move_flag`]: `ON_GROUND`,
            /// `HORIZONTAL_COLLISION`).
            pub flags: u32,
        }
        /// `PLAYER_TELEPORT`.
        pub struct PlayerTeleportEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// One of [`teleport_cause`].
            pub cause: u32,
            /// Where it is.
            pub from: Location,
            /// Where it goes; changeable, also its world.
            pub to: Location,
        }
        /// `PLAYER_INTERACT`.
        pub struct InteractEvent {
            /// Header; cancellable: nothing happens and the client is corrected.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// One of [`interact`].
            pub action: u32,
            /// One of [`hand`].
            pub hand: u32,
            /// The item in that hand.
            pub item: ItemStack,
            /// The block (`USE_ON_BLOCK`, `LEFT_CLICK_BLOCK`, `PHYSICAL`).
            pub pos: BlockPos,
            /// The face clicked, one of [`face`].
            pub face: u32,
            /// The block's state ([`block_state::NONE`] without a block).
            pub state: BlockState,
            /// Since 1.11. `USE_ON_BLOCK`: where on the block the cursor is, relative to its
            /// corner (Bukkit's `getClickedPosition`).
            pub cursor: Vec3,
            /// Since 1.11. Whether `cursor` is set (only `USE_ON_BLOCK`).
            pub has_cursor: Bool,
        }
        /// `PLAYER_INTERACT_ENTITY` and `PLAYER_ATTACK_ENTITY`.
        pub struct InteractEntityEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The entity.
            pub entity: Uuid,
            /// One of [`hand`] (the main hand for attacks).
            pub hand: u32,
            /// The item in that hand.
            pub item: ItemStack,
            /// The point clicked on the entity (interactions).
            pub point: Vec3,
        }
        /// `PLAYER_DROP_ITEM` and `PLAYER_ITEM_CONSUME`.
        pub struct PlayerItemEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The stack.
            pub item: ItemStack,
            /// One of [`hand`] (consuming).
            pub hand: u32,
            /// Since 1.10. `PLAYER_DROP_ITEM`: the item entity, made but not yet in the world
            /// (Bukkit's `getItemDrop`); cancelled, it goes again.
            pub entity: Uuid,
        }
        /// `PLAYER_TOGGLE_SNEAK`, `PLAYER_TOGGLE_SPRINT` and `PLAYER_TOGGLE_FLIGHT`.
        pub struct PlayerToggleEvent {
            /// Header; cancellable for flight: the client is corrected.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Whether it starts.
            pub on: Bool,
        }
        /// `PLAYER_ITEM_HELD`.
        pub struct ItemHeldEvent {
            /// Header; cancellable: the client is set back.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The new hotbar slot.
            pub slot: u32,
            /// The previous one.
            pub previous: u32,
        }
        /// `PLAYER_KICK`.
        pub struct KickEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The reason as a JSON text component.
            pub reason: Str,
            /// Replaces the reason.
            pub reason_out: *const TextOut,
        }
        /// `PLAYER_STATISTIC`.
        pub struct StatisticEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The statistic as scoreboard criteria name it, e.g.
            /// `minecraft.custom:minecraft.jump`.
            pub statistic: Str,
            /// The new value.
            pub value: i32,
            /// The old value.
            pub previous: i32,
        }
        /// `PLAYER_RESOURCE_PACK`.
        pub struct ResourcePackEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The pack.
            pub pack: Uuid,
            /// One of [`resource_pack_status`].
            pub status: u32,
        }
        /// `PLAYER_SWAP_HANDS`.
        pub struct SwapHandsEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The main hand's stack.
            pub main_hand: ItemStack,
            /// The off hand's stack.
            pub off_hand: ItemStack,
        }
        /// `PLAYER_EXP_CHANGE`.
        pub struct ExpChangeEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The orb.
            pub orb: Uuid,
            /// The points; changeable.
            pub amount: i32,
        }
        /// `PLAYER_LAUNCH_PROJECTILE`.
        pub struct LaunchProjectileEvent {
            /// Header; cancellable: the item stays.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The projectile's entity type, e.g. the key of `minecraft:snowball`.
            pub projectile: Key,
        }
        /// `PLAYER_FISH`.
        pub struct FishEvent {
            /// Header; cancellable: no cast, or the bobber stays without pulling or loot.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// One of [`fish_state`].
            pub state: u32,
            /// Since 1.4. The bobber ([`Uuid::NIL`] when the rod is cast: it is not made yet).
            pub hook: Uuid,
            /// Since 1.4. The entity hooked or the item caught ([`Uuid::NIL`] for none).
            pub caught: Uuid,
            /// Since 1.4. The hand holding the rod, one of [`hand`].
            pub hand: u32,
            /// Since 1.4. The experience a fish drops; changeable.
            pub experience: i32,
            /// Since 1.4. The item caught ([`fish_state::CAUGHT_FISH`]; empty otherwise).
            pub item: ItemStack,
        }
        /// `PLAYER_BED_ENTER`, `PLAYER_BED_LEAVE`, `PLAYER_SPAWN_CHANGE`, `BLOCK_BREAK`,
        /// `BLOCK_PLACE` and `BLOCK_FERTILIZE`.
        pub struct PlayerBlockEvent {
            /// Header; cancellable where the kind says so.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// The block.
            pub pos: BlockPos,
            /// The state broken, the one to be placed, the bed's.
            pub state: BlockState,
            /// Since 1.10. `BLOCK_PLACE`: the block it is placed against.
            pub against: BlockPos,
            /// Since 1.10. `BLOCK_PLACE`: the hand, one of [`hand`].
            pub hand: u32,
            /// Since 1.10. `BLOCK_PLACE`: the item placed (before it is used up).
            pub item: ItemStack,
            /// Since 1.34. `BLOCK_BREAK`: experience to drop, changeable.
            pub experience: i32,
            /// Since 1.34. `BLOCK_BREAK`: drop items and fire `BLOCK_DROP`, changeable.
            pub drop_items: Bool,
        }
        /// `PLAYER_DEATH`.
        pub struct PlayerDeathEvent {
            /// Header; since 1.50 cancellable: the player lives on (with `revive_health` unless a
            /// handler healed it) and keeps everything.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// The damage type that killed it.
            pub damage_type: Key,
            /// The entity responsible ([`Uuid::NIL`] for none).
            pub killer: Uuid,
            /// The death message as a JSON text component; empty when none is shown.
            pub message: Str,
            /// Replaces the death message; an empty text shows none.
            pub message_out: *const TextOut,
            /// Whether the player keeps its inventory and experience; changeable.
            pub keep_inventory: Bool,
            /// Since 1.50. One of [`level_fate`]; changeable.
            pub level_fate: u32,
            /// Since 1.50. The stacks that drop: the inventory without what vanishes, none when
            /// the player keeps it.
            pub drops: Items<ItemStack>,
            /// Since 1.50. Replaces the drops (none for no drops), also of a player that keeps its
            /// inventory.
            pub drops_out: *const ItemsOut,
            /// Since 1.50. The experience it drops; changeable.
            pub experience: i32,
            /// Since 1.50. The level after the respawn ([`level_fate::RESET`]); changeable.
            pub new_level: i32,
            /// Since 1.50. The total experience after the respawn; changeable.
            pub new_total_experience: i32,
            /// Since 1.50. Experience points given at the respawn, on top of both; changeable.
            pub new_experience: i32,
            /// Since 1.50. The sound of the death; changeable, [`key::NONE`](crate::key::NONE)
            /// for none.
            pub sound: Key,
            /// Since 1.50. Its category, one of
            /// [`sound_source`](crate::players::sound_source); changeable.
            pub sound_source: u32,
            /// Since 1.50. Its volume; changeable.
            pub sound_volume: f32,
            /// Since 1.50. Its pitch; changeable.
            pub sound_pitch: f32,
            /// Since 1.50. Whether it plays; changeable.
            pub play_sound: Bool,
            /// Since 1.50. The health the player lives on with when a handler cancels the event
            /// (its maximum health); changeable.
            pub revive_health: f64,
            /// Since 1.50. The death message as a JSON text component, also when none is shown.
            pub full_message: Str,
            /// Since 1.50. Replaces the text of the death screen, which is the death message
            /// otherwise.
            pub screen_message_out: *const TextOut,
        }
        /// `PLAYER_RESPAWN` and `PLAYER_CHANGE_WORLD`.
        pub struct PlayerWorldEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The world it came from.
            pub from: WorldHandle,
            /// Where it is now.
            pub to: Location,
        }
        /// `PLAYER_RESPAWN_LOCATION`. Since 1.45. The handlers run with the world the player is
        /// still in; items they give the player stay with it, the rest of what a respawn resets
        /// (health, food, effects, experience) does not.
        pub struct RespawnLocationEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// One of [`respawn_reason`].
            pub reason: u32,
            /// Whether its bed gives the place.
            pub bed: Bool,
            /// Whether its respawn anchor gives the place. The anchor loses a charge after a
            /// death unless a handler changes `location`.
            pub anchor: Bool,
            /// Whether its bed or anchor is gone or blocked: the world spawn stands in, the
            /// player is told and loses its respawn point, also when a handler changes
            /// `location`.
            pub missing: Bool,
            /// Where the player respawns; changeable, also to another world. A place that is not
            /// finite, outside the world's limits or in a world that is not loaded is ignored:
            /// the player respawns where it would have without the change.
            pub location: Location,
        }
        /// `PLAYER_GAME_MODE_CHANGE`.
        pub struct GameModeEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Its game mode, one of [`game_mode`].
            pub from: u32,
            /// The new game mode.
            pub to: u32,
        }
        /// `PLAYER_ADVANCEMENT_DONE`.
        pub struct AdvancementEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The advancement, e.g. `minecraft:story/mine_stone`.
            pub advancement: Str,
            /// Since 1.18. `PLAYER_ADVANCEMENT_DONE`: the chat announcement as a JSON text
            /// component; empty when none is shown.
            pub message: Str,
            /// Since 1.18. `PLAYER_ADVANCEMENT_DONE`: replaces the announcement; an empty text
            /// shows none (null for the other kinds).
            pub message_out: *const TextOut,
        }
        /// `PLAYER_PLUGIN_MESSAGE`.
        pub struct PluginMessageEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The channel, e.g. `myplugin:sync`.
            pub channel: Str,
            /// The payload.
            pub data: Bytes,
        }
        /// `PLAYER_CUSTOM_CLICK`. Since 1.1.
        pub struct CustomClickEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The action's id, e.g. `myplugin:confirm`.
            pub id: Str,
            /// The action's payload as SNBT (a dialog's inputs as a compound); empty without one.
            pub payload: Str,
        }
        /// `PLAYER_FOOD_LEVEL_CHANGE`. Since 1.3.
        pub struct FoodLevelEvent {
            /// Header; cancellable: the food level stays.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The new food level (may be above 20 when eating; the server clamps it);
            /// changeable.
            pub food_level: i32,
            /// The food item eaten; empty for exhaustion, the Saturation effect and cake.
            pub item: ItemStack,
        }
        /// `PLAYER_BUCKET`. Since 1.3.
        pub struct BucketEvent {
            /// Header; cancellable: nothing changes and the client is corrected.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// One of [`bucket_action`].
            pub action: u32,
            /// One of [`hand`].
            pub hand: u32,
            /// The block the fluid goes into (`EMPTY`) or comes from (`FILL`).
            pub pos: BlockPos,
            /// The block clicked.
            pub clicked: BlockPos,
            /// The face clicked, one of [`face`].
            pub face: u32,
            /// The bucket in the hand.
            pub bucket: ItemStack,
            /// What the hand holds afterwards; changeable (write another stack, which the
            /// host copies, or change this one).
            pub result: ItemStack,
        }
        /// `PLAYER_LOCALE_CHANGE`. Since 1.3.
        pub struct LocaleChangeEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The new language, e.g. `en_us`.
            pub locale: Str,
        }
        /// `PLAYER_PICKUP_ARROW`. Since 1.3.
        pub struct PickupArrowEvent {
            /// Header; cancellable: the arrow stays.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// The arrow or trident.
            pub arrow: Uuid,
            /// The stack the player gets.
            pub item: ItemStack,
        }
        /// `PLAYER_EGG_THROW`. Since 1.3.
        pub struct EggThrowEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player who threw it.
            pub player: Uuid,
            /// The egg.
            pub egg: Uuid,
            /// Whether mobs hatch; changeable.
            pub hatching: Bool,
            /// How many hatch; changeable.
            pub hatches: u32,
            /// The entity type that hatches, e.g. the key of `minecraft:chicken`; changeable
            /// (another mob hatches as an adult).
            pub hatch_type: Key,
        }
        /// `PLAYER_RECIPE_BOOK_CLICK`. Since 1.3.
        pub struct RecipeBookClickEvent {
            /// Header; cancellable: nothing is placed.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The recipe, e.g. `minecraft:oak_planks`.
            pub recipe: Str,
            /// Whether as many as possible are placed (shift click); changeable.
            pub make_all: Bool,
        }
        /// `PLAYER_ADVANCEMENT_CRITERION`. Since 1.3.
        pub struct AdvancementCriterionEvent {
            /// Header; cancellable: the criterion stays open.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The advancement, e.g. `minecraft:story/mine_stone`.
            pub advancement: Str,
            /// The criterion's name.
            pub criterion: Str,
        }
        /// `TAB_COMPLETE`. Since 1.30.
        pub struct TabCompleteEvent {
            /// Header; cancellable: the player gets no suggestions.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The whole line as typed, with its `/` for a command.
            pub line: Str,
            /// Where in `line` (a byte offset) the range starts that the suggestions replace;
            /// changeable.
            pub start: u32,
            /// The suggestions of the server's command tree (with those of the plugins'
            /// providers), as plain text.
            pub suggestions: Items<Str>,
            /// Replaces the suggestions: a JSON array of strings or of
            /// `{"text": ..., "tooltip": <text component>}`.
            pub suggestions_out: *const TextOut,
        }
        /// `PLAYER_EDIT_BOOK`. Since 1.30.
        pub struct EditBookEvent {
            /// Header; cancellable: the book stays as it was.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The inventory slot of the book (0 to 8 the hotbar, 40 the off hand).
            pub slot: u32,
            /// The book before.
            pub previous: ItemStack,
            /// The book as it will be (a written book when signing).
            pub book: ItemStack,
            /// Whether the player signs it; changeable (false: it stays a writable book with
            /// the new pages).
            pub signing: Bool,
            /// Replaces the new book (one stack: its pages and title count; its item type is
            /// kept).
            pub book_out: *const ItemsOut,
        }
        /// `PLAYER_HARVEST_BLOCK`. Since 1.30.
        pub struct HarvestBlockEvent {
            /// Header; cancellable: nothing is harvested.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// The block harvested (a sweet berry bush, cave vines with glow berries).
            pub pos: BlockPos,
            /// The hand used, one of [`hand`].
            pub hand: u32,
            /// What the player harvests.
            pub drops: Items<ItemStack>,
            /// Replaces what is harvested.
            pub drops_out: *const ItemsOut,
        }
        /// `PLAYER_ITEM_FRAME_CHANGE`. Since 1.30.
        pub struct ItemFrameChangeEvent {
            /// Header; cancellable: the frame stays as it is.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The item frame.
            pub frame: Uuid,
            /// One of [`item_frame_action`].
            pub action: u32,
            /// The item put in, taken out or turned.
            pub item: ItemStack,
            /// Replaces the item put in ([`item_frame_action::PLACE`]; one stack).
            pub item_out: *const ItemsOut,
        }
        /// `COOKIE_RESPONSE`. Since 1.30.
        pub struct CookieEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The cookie's key, e.g. `myplugin:session`.
            pub key: Str,
            /// Whether the client has the cookie.
            pub present: Bool,
            /// Its value (empty when not present).
            pub value: Bytes,
        }
        /// `PERMISSIONS_CHANGED`. Since 1.30.
        pub struct PermissionsEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The node that changed.
            pub node: Str,
            /// One of [`permission_change`].
            pub change: u32,
        }
        /// `PLAYER_TRACK_ENTITY` and `PLAYER_UNTRACK_ENTITY`. Since 1.37.
        pub struct TrackEntityEvent {
            /// Header; cancellable for `PLAYER_TRACK_ENTITY`.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// `PLAYER_UNTRACK_ENTITY`: the entity left its world (removed, unloaded) and reads
            /// of it fail; `at` is where it was last.
            pub removed: Bool,
            /// Where the entity is, or was last.
            pub at: Location,
            /// Its network id (`Entity.getEntityId`), for a removed entity too.
            pub network_id: i32,
        }
        /// `PLAYER_PICK_BLOCK` and `PLAYER_PICK_ENTITY`. Since 1.32.
        pub struct PickItemEvent {
            /// Header; cancellable: nothing is picked.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// `PLAYER_PICK_BLOCK`: the block.
            pub pos: BlockPos,
            /// `PLAYER_PICK_ENTITY`: the entity.
            pub entity: Uuid,
            /// The stack the player picks.
            pub item: ItemStack,
            /// Whether the client asked for the block's or entity's data with it.
            pub include_data: Bool,
            /// The hotbar slot (0 to 8) the stack goes to and that is selected; changeable.
            pub target_slot: i32,
            /// The inventory slot (0 to 35) that holds the stack, -1 for none (a player with
            /// infinite materials gets a new one); changeable.
            pub source_slot: i32,
        }
    }
}
