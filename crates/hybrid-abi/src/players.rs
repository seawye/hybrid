//! `hybrid.players`: online players by UUID: identity, messages, titles, the tab list,
//! sounds and particles, kicks and transfers, the client, saved data; on the player's owner its
//! movement state, statistics, advancements and item cooldowns; what one player alone sees
//! (fake blocks, signs and equipment, its player list entry, resource packs, books and sign
//! editors). A player is also an entity
//! ([`entities`](super::entities::Entities)) for its position, properties and data.

use super::prelude::*;

decl! {
    types {
        /// Since 1.22. Runs when a player clicks a text with the action of a click callback
        /// ([`Players::click_callback`]); `payload` is the click's payload as SNBT, empty
        /// without one.
        pub type ClickCallbackFn = unsafe extern "C" fn(
            user: *mut c_void,
            ctx: Ctx,
            player: Uuid,
            payload: Str,
        ) -> Status;
    }
    consts {
        /// Sound categories ([`SoundSpec::source`], `stop_sound`), as `/playsound`'s sources.
        pub mod sound_source: u32 {
            /// `master`.
            MASTER = 0,
            /// `music`.
            MUSIC = 1,
            /// `record`.
            RECORD = 2,
            /// `weather`.
            WEATHER = 3,
            /// `block`.
            BLOCK = 4,
            /// `hostile`.
            HOSTILE = 5,
            /// `neutral`.
            NEUTRAL = 6,
            /// `player`.
            PLAYER = 7,
            /// `ambient`.
            AMBIENT = 8,
            /// `voice`.
            VOICE = 9,
            /// `ui`.
            UI = 10,
            /// Every category (`stop_sound` only).
            ANY = u32::MAX,
        }
        /// Bits of [`PlayerState::flags`].
        pub mod player_flag: u32 {
            /// On the ground as the server holds it (the last accepted move's claim).
            ON_GROUND = 1,
            /// Sprinting.
            SPRINTING = 2,
            /// The sneak key is held (`isShiftKeyDown`).
            SNEAKING = 4,
            /// Swimming.
            SWIMMING = 8,
            /// Gliding with an elytra.
            FALL_FLYING = 16,
            /// A passenger of a vehicle.
            PASSENGER = 32,
            /// The fields marked "detailed" are filled: the player's data was readable. It is not
            /// while the server handles that player's packets (events fired from a packet such
            /// as `PLAYER_MOVE`); `PLAYERS_MOVED` and tasks always see it.
            DETAILED = 1 << 16,
            /// Detailed: flying (`Abilities.flying`).
            FLYING = 1 << 17,
            /// Detailed: a teleport waits for the client's confirmation
            /// ([`PlayerState::teleport_id`]); its moves are ignored until then.
            AWAITING_TELEPORT = 1 << 18,
            /// Detailed: the client has loaded the world after joining or respawning.
            CLIENT_LOADED = 1 << 19,
        }
        /// Bits of [`PlayerState::input`]: the keys of the client's last `player_input`.
        pub mod input_key: u32 {
            /// Forward.
            FORWARD = 1,
            /// Backward.
            BACKWARD = 2,
            /// Left.
            LEFT = 4,
            /// Right.
            RIGHT = 8,
            /// Jump.
            JUMP = 16,
            /// Sneak.
            SHIFT = 32,
            /// Sprint.
            SPRINT = 64,
        }
        /// The edition of a player's client ([`ClientInfo::edition`]).
        pub mod client_edition: u32 {
            /// Java Edition.
            JAVA = 0,
            /// Bedrock Edition, through the server's Bedrock frontend.
            BEDROCK = 1,
        }
        /// Bits of [`ClientInfo::flags`].
        pub mod client_flag: u32 {
            /// The multi-version layer translates for the client: it speaks an older protocol
            /// than the server.
            TRANSLATED = 1,
            /// The connection is in-process (a test bot, the Bedrock frontend).
            VIRTUAL = 2,
        }
        /// The input mode of a Bedrock client ([`ClientInfo::input_mode`]).
        pub mod input_mode: u32 {
            /// Not known (Java clients do not tell).
            UNKNOWN = 0,
            /// Mouse and keyboard.
            MOUSE = 1,
            /// Touch screen.
            TOUCH = 2,
            /// Gamepad.
            GAMEPAD = 3,
            /// Motion controller (VR).
            MOTION_CONTROLLER = 4,
        }
        /// Since 1.9. Bits of [`PlayerPosition::flags`].
        pub mod position_flag: u32 {
            /// The player is alive.
            ALIVE = 1,
            /// The player is in spectator mode.
            SPECTATOR = 2,
        }
        /// Since 1.4. Bits of [`SignSpec::flags`].
        pub mod sign_flag: u32 {
            /// The text glows (`has_glowing_text`).
            GLOWING = 1,
            /// The client shows a hanging sign there (`minecraft:hanging_sign` data).
            HANGING = 2,
        }
        /// Since 1.4. Equipment slots ([`EquipmentItem::slot`]), as `EquipmentSlot` numbers
        /// them.
        pub mod equipment_slot: u32 {
            /// `mainhand`.
            MAINHAND = 0,
            /// `offhand`.
            OFFHAND = 1,
            /// `feet`.
            FEET = 2,
            /// `legs`.
            LEGS = 3,
            /// `chest`.
            CHEST = 4,
            /// `head`.
            HEAD = 5,
            /// `body` (horse armour, wolf armour, carpets of llamas).
            BODY = 6,
            /// `saddle`.
            SADDLE = 7,
        }
        /// Since 1.21. Bits of the `flags` of [`Players::lookup_profile`].
        pub mod profile_flag: u32 {
            /// Also the profile's properties with the skin (`textures`): in online mode
            /// fetched from the session server when the server has none of the player
            /// (Paper's `complete(true)`).
            TEXTURES = 1,
            /// Only what the server knows already (online players, its user cache and its
            /// cache of earlier lookups), never a request to the services (Paper's
            /// `completeFromCache`); allowed on every thread.
            CACHED = 2,
        }
    }
    structs {
        /// A chat message of a chat type ([`Players::send_chat`]). Since 1.16.
        pub struct ChatSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The chat type, e.g. `minecraft:chat`, `minecraft:say_command` or a data
            /// pack's.
            pub chat_type: Str,
            /// The message.
            pub message: Text,
            /// The sender's name as the type shows it.
            pub sender: Text,
            /// The target's name for types that show one (`minecraft:msg_command_incoming`);
            /// an empty text for none.
            pub target: Text,
        }
        /// A title for `send_title`.
        pub struct TitleSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The title; empty for none.
            pub title: Text,
            /// The subtitle; empty for none.
            pub subtitle: Text,
            /// Ticks to fade in.
            pub fade_in_ticks: i32,
            /// Ticks to stay.
            pub stay_ticks: i32,
            /// Ticks to fade out.
            pub fade_out_ticks: i32,
        }
        /// A sound for `play_sound`.
        pub struct SoundSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The sound event, e.g. `minecraft:entity.experience_orb.pickup` (also sounds of
            /// resource packs).
            pub sound: Str,
            /// One of [`sound_source`].
            pub source: u32,
            /// Where it plays.
            pub pos: Vec3,
            /// Volume (1 is normal; above 1 widens its range).
            pub volume: f32,
            /// Pitch, 0.5 to 2.
            pub pitch: f32,
            /// Seed of the sound's variant choice.
            pub seed: i64,
        }
        /// Particles for `spawn_particle`.
        pub struct ParticleSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The particle as `/particle` takes it: its id with options as SNBT, e.g.
            /// `minecraft:dust{color:[1.0,0.0,0.0],scale:1.0}`.
            pub particle: Str,
            /// Where they appear.
            pub pos: Vec3,
            /// The spread on each axis (with `count` 0: the direction of motion).
            pub delta: Vec3,
            /// Speed.
            pub speed: f32,
            /// Count (0: one particle moving along `delta`).
            pub count: i32,
            /// Non-zero to show them up to 512 blocks away (`force`), else 32.
            pub force: Bool,
        }
        /// What the server knows about an online player (`info`).
        pub struct PlayerInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its world.
            pub world: WorldHandle,
            /// Its game mode, one of [`game_mode`].
            pub game_mode: u32,
            /// Its operator level, 0 for none.
            pub op_level: u32,
            /// Its latency in milliseconds, as the player list shows it.
            pub ping: i32,
        }
        /// What the server knows about an online player's client (`client`).
        pub struct ClientInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`client_edition`].
            pub edition: u32,
            /// The Java protocol version the client speaks (older ones through the multi-version
            /// layer); for Bedrock clients the server's own, which the frontend speaks for them.
            pub protocol: i32,
            /// [`client_flag`] bits.
            pub flags: u32,
            /// One of [`input_mode`] (Bedrock clients only).
            pub input_mode: u32,
            /// The Bedrock client's `DeviceOS` number, 0 for Java clients.
            pub device_os: i32,
            /// Its game version's name, e.g. `1.20.4` or a Bedrock version such as `1.26.60`.
            pub version: Str,
            /// The brand it sent (`minecraft:brand`, e.g. `vanilla`); empty when it sent none.
            pub brand: Str,
            /// Its address (`ip:port`, an IPv6 address in brackets; behind a forwarding proxy
            /// the forwarded one).
            pub address: Str,
            /// Since 1.8. The host and port the client connected to, from its handshake
            /// (`host:port`, e.g. `mc.example.org:25565`; the target of an `SRV` record), empty
            /// when unknown; present when `size` covers it.
            pub virtual_host: Str,
            /// Since 1.23. `virtual_host` with the host exactly as the client sent it, up to a
            /// NUL: clients since 26.4 append what the player typed when it leads elsewhere
            /// (`mc.example.org.?_o=example.org%3A25565:25565`, Paper's `getVirtualHost`);
            /// present when `size` covers it.
            pub handshake_host: Str,
        }
        /// A player's movement state as the server holds it (`state`). Fields marked
        /// "detailed" are only filled with [`player_flag::DETAILED`].
        pub struct PlayerState {
            /// Size of this record in bytes.
            pub size: u32,
            /// [`player_flag`] bits.
            pub flags: u32,
            /// Position of the feet.
            pub pos: Vec3,
            /// The bounding box at `pos` in its current pose.
            pub bounds: Aabb,
            /// Motion in blocks per tick (`getDeltaMovement`).
            pub velocity: Vec3,
            /// Yaw in degrees.
            pub yaw: f32,
            /// Pitch in degrees.
            pub pitch: f32,
            /// Detailed: the distance fallen since it last stood on the ground.
            pub fall_distance: f64,
            /// Detailed: the attack strength an attack would have now, 0 to 1
            /// (`getAttackStrengthScale(0.5)`).
            pub attack_strength: f32,
            /// Detailed: [`input_key`] bits of the client's last `player_input`.
            pub input: u32,
            /// Detailed: the id of the teleport the client has not confirmed yet, -1 for none.
            pub teleport_id: i32,
        }
        /// Since 1.4. A block one player sees instead of the world's (`send_block_changes`).
        pub struct BlockChange {
            /// Where.
            pub pos: BlockPos,
            /// The state it shows.
            pub state: BlockState,
        }
        /// Since 1.4. A sign one player sees (`send_sign`).
        pub struct SignSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The lines of the front, up to four (missing ones are empty).
            pub front: Items<Text>,
            /// The lines of the back, up to four.
            pub back: Items<Text>,
            /// The dye colour of the text of both sides, e.g. `red`; empty for `black`.
            pub color: Str,
            /// [`sign_flag`] bits.
            pub flags: u32,
        }
        /// Since 1.4. An equipment slot as one player sees it (`send_equipment`).
        pub struct EquipmentItem {
            /// One of [`equipment_slot`].
            pub slot: u32,
            /// The stack it shows (the host copies it).
            pub stack: ItemStack,
        }
        /// Since 1.4. A resource pack the client loads (`push_resource_pack`).
        pub struct ResourcePackSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The pack's id: a pack with the same id replaces it.
            pub id: Uuid,
            /// Where the client downloads it.
            pub url: Str,
            /// Its SHA-1 as 40 hexadecimal digits; empty for none.
            pub hash: Str,
            /// The text of the prompt; empty for the client's own.
            pub prompt: Text,
            /// Non-zero when the player must accept it (declining disconnects).
            pub required: Bool,
        }
        /// Since 1.5. When a player played (`play_times`), in milliseconds since the Unix
        /// epoch, 0 for unknown; kept in its saved data as Bukkit servers keep them.
        pub struct PlayTimes {
            /// Size of this record in bytes.
            pub size: u32,
            /// Non-zero when the server had saved data of the player before its current (for an
            /// offline player: last) join (`hasPlayedBefore`).
            pub played_before: Bool,
            /// Its first join; for a new player its current join.
            pub first_played: i64,
            /// The last save of its data before its current join (for an offline player: the
            /// last one).
            pub last_played: i64,
            /// Its current (for an offline player: last) join.
            pub last_login: i64,
            /// The last time it was online: now for an online player, when it left for an
            /// offline one.
            pub last_seen: i64,
        }
        /// Since 1.9. Where an online player is (`position`, `positions`), as its world
        /// published it at the end of its last tick.
        pub struct PlayerPosition {
            /// Size of this record in bytes.
            pub size: u32,
            /// The player.
            pub player: Uuid,
            /// Its world.
            pub world: WorldHandle,
            /// Its position (feet).
            pub pos: Vec3,
            /// Its eye position.
            pub eye: Vec3,
            /// Yaw in degrees.
            pub yaw: f32,
            /// Pitch in degrees.
            pub pitch: f32,
            /// Bits of [`position_flag`].
            pub flags: u32,
        }
        /// Since 1.22. A click callback ([`Players::click_callback`]).
        pub struct ClickCallbackSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Runs on a click.
            pub run: ClickCallbackFn,
            /// Frees `user` when the callback has ended (used up, expired, or the plugin is
            /// restarted).
            pub drop: Option<DropFn>,
            /// Passed to `run` and `drop`.
            pub user: *mut c_void,
            /// How often it runs before it ends; 0 = any number of times.
            pub uses: u32,
            /// Seconds after which it ends; 0 = never.
            pub ttl_seconds: u32,
            /// The only player whose clicks run it; nil = any player who got the text.
            pub player: Uuid,
        }
        /// Since 1.15. A player the server has data of (`known`).
        pub struct KnownPlayer {
            /// Size of this record in bytes.
            pub size: u32,
            /// The player.
            pub player: Uuid,
            /// Its name as the server's user cache, operator, whitelist or ban lists know it;
            /// empty when none does.
            pub name: Str,
            /// Since 1.21. When the server last saw it, in milliseconds since the Unix epoch:
            /// now for an online player, else its last login as the user cache keeps it (for a
            /// month, Vanilla's `expiresOn`); 0 when unknown. `play_times` reads the exact
            /// times from its saved data. Present when `size` covers it.
            pub last_seen: i64,
        }
    }
}

output_by_pointer!(PlayerInfo, PlayerState, PlayTimes, PlayerPosition);

interface! {
    /// Online players.
    pub interface Players = "hybrid.players" (1, 25), export hybrid_players {
        /// The online players.
        fn online(plugin: PluginId) -> Each<Uuid> [global];
        /// The UUID of an online player by name (case-insensitive); [`status::NOT_FOUND`] for
        /// none.
        fn find(plugin: PluginId, name: Str) -> Uuid [global];
        /// A player's name.
        fn name(plugin: PluginId, player: Uuid) -> Str [global];
        /// What the server knows about an online player.
        fn info(plugin: PluginId, player: Uuid) -> PlayerInfo [global];
        /// What the server knows about an online player's client (one element).
        fn client(plugin: PluginId, player: Uuid) -> Each<ClientInfo> [global];
        /// Sends a system message.
        fn send_message(plugin: PluginId, player: Uuid, message: Text) [global];
        /// Shows a text above the player's hotbar.
        fn send_action_bar(plugin: PluginId, player: Uuid, text: Text) [global];
        /// Shows a title and subtitle.
        fn send_title(plugin: PluginId, player: Uuid, title: In<TitleSpec>) [global];
        /// Sets the header and footer of the player's player list; empty texts remove them.
        fn set_tab_list(plugin: PluginId, player: Uuid, header: Text, footer: Text) [global];
        /// Plays a sound to the player.
        fn play_sound(plugin: PluginId, player: Uuid, sound: In<SoundSpec>) [global];
        /// Stops a sound (empty: all) of a category ([`sound_source`], `ANY` for all).
        fn stop_sound(plugin: PluginId, player: Uuid, sound: Str, source: u32) [global];
        /// Shows particles to the player.
        fn spawn_particle(plugin: PluginId, player: Uuid, particles: In<ParticleSpec>) [global];
        /// Disconnects the player with a reason.
        fn kick(plugin: PluginId, player: Uuid, reason: Text) [global];
        /// Sends the player to another server (host and port); the server must accept
        /// transfers.
        fn transfer(plugin: PluginId, player: Uuid, host: Str, port: u32) [global];
        /// Moves the player to a place in any loaded world, from any thread (between the ticks
        /// of its world; to another world like `/tp`, with the teleport event).
        fn move_to(plugin: PluginId, player: Uuid, to: In<Location>) [global];
        /// The saved data of a player (`players/data/<uuid>.dat`, or `.dat_old` when that is
        /// missing or damaged), upgraded to this version's format, after the server's queued
        /// writes of it: uncompressed NBT with a named root compound. For an online player it
        /// is the last save, not the live state. [`status::NOT_FOUND`] when the player has
        /// none. Reads the file on the calling thread.
        fn saved_data(plugin: PluginId, player: Uuid) -> Bytes [global];
        /// Changes the saved data of an offline player: the top-level keys of `nbt`
        /// (uncompressed, a named root compound in this version's format) replace those of the
        /// file. [`status::WRONG_PHASE`] while the player is online or joining.
        fn save_data(plugin: PluginId, player: Uuid, nbt: Bytes) [global];
        /// The player's movement state.
        fn state(ctx: Ctx, player: Uuid) -> PlayerState [read(player)];
        /// A statistic by its scoreboard criteria name (e.g.
        /// `minecraft.custom:minecraft.play_time`); 0 for one it never counted,
        /// [`status::NOT_FOUND`] for an unknown statistic.
        fn statistic(ctx: Ctx, player: Uuid, name: Str) -> i32 [read(player)];
        /// Sets a statistic (0 or more), as Vanilla's `setValue`.
        fn set_statistic(ctx: Ctx, player: Uuid, name: Str, value: i32) [write(player)];
        /// Whether the player has completed an advancement (0 or 1).
        fn advancement_done(ctx: Ctx, player: Uuid, advancement: Str) -> Bool [read(player)];
        /// Grants (non-zero) or revokes an advancement's criterion (empty: all of it), as
        /// `/advancement only`.
        fn set_advancement(ctx: Ctx, player: Uuid, advancement: Str, criterion: Str, granted: Bool) [write(player)];
        /// Since 1.1. Hides an entity from the player (non-zero) or shows it again
        /// (`Player.hideEntity` / `showEntity`), in any world, also one whose
        /// [`super::entities::prop::VISIBLE_BY_DEFAULT`] is off. Kept with the player while it
        /// is online, and since 1.25 no longer than the entity: it ends when a hidden player
        /// quits and when another entity leaves its world (unloaded and moved to another world
        /// included). Hidden, the entity leaves the player's view at once (before 1.25 with the
        /// next tick); shown, it enters it with the next tick. Since 1.4 a hidden player also
        /// leaves the viewer's player list.
        fn set_entity_hidden(ctx: Ctx, player: Uuid, entity: Uuid, hidden: Bool) [write(player)];
        /// Since 1.2. Shows the player a dialog, as `/dialog show`: a registered dialog's id
        /// (e.g. `minecraft:server_links`) or an inline dialog definition as SNBT (a compound,
        /// as `/dialog show` takes it); [`status::NOT_FOUND`] for an unknown id,
        /// [`status::INVALID`] for SNBT that does not parse.
        fn show_dialog(ctx: Ctx, player: Uuid, dialog: Str) [write(player)];
        /// Since 1.2. Closes the player's dialog, as `/dialog clear`.
        fn clear_dialog(ctx: Ctx, player: Uuid) [write(player)];
        /// Since 1.3. The player says `text` in chat (Bukkit's `Player.chat`) as an unsigned
        /// message: the chat event, then everyone sees it like the player's own. Not for
        /// commands; at most 256 characters, without illegal characters.
        fn chat(ctx: Ctx, player: Uuid, text: Str) [write(player)];
        /// Since 1.4. Shows the player other block states than the world's
        /// (`Player.sendBlockChange(s)`), at most 4096 per call; the next real change of a
        /// block, or the chunk sent again, shows the world's again.
        fn send_block_changes(plugin: PluginId, player: Uuid, changes: Items<BlockChange>) [global];
        /// Since 1.4. Shows the player a sign's text at a block (`Player.sendSignChange`); its
        /// client shows it only where it sees a sign of that kind.
        fn send_sign(plugin: PluginId, player: Uuid, pos: BlockPos, sign: In<SignSpec>) [global];
        /// Since 1.4. Shows the player other equipment of an entity by its network id
        /// ([`super::entities::prop::NETWORK_ID`]; `Player.sendEquipmentChange`), until the
        /// entity's equipment changes or it comes into view again.
        fn send_equipment(plugin: PluginId, player: Uuid, entity: i32, items: Items<EquipmentItem>) [global];
        /// Since 1.4. Asks the client to load a resource pack (`Player.addResourcePack`); its
        /// answers come as `PLAYER_RESOURCE_PACK` events.
        fn push_resource_pack(plugin: PluginId, player: Uuid, pack: In<ResourcePackSpec>) [global];
        /// Since 1.4. Unloads a resource pack by its id from the client, or every one with
        /// `all` non-zero (`Player.removeResourcePack(s)`).
        fn pop_resource_pack(plugin: PluginId, player: Uuid, id: Uuid, all: Bool) [global];
        /// Since 1.4. The name the player list shows for the player (`setPlayerListName`), for
        /// every player and those that join later; an empty text shows its name again.
        fn set_list_name(plugin: PluginId, player: Uuid, name: Text) [global];
        /// Since 1.4. The player's place in the player list (`setPlayerListOrder`): higher
        /// numbers come first, 0 by default.
        fn set_list_order(plugin: PluginId, player: Uuid, order: i32) [global];
        /// Since 1.4. The ticks left of an item cooldown group (`use_cooldown` group or item id,
        /// e.g. `minecraft:ender_pearl`); 0 for none.
        fn cooldown(ctx: Ctx, player: Uuid, group: Str) -> i32 [read(player)];
        /// Since 1.4. Starts an item cooldown of a group for that many ticks, or ends it with 0
        /// (`Player.setCooldown`); the client shows it.
        fn set_cooldown(ctx: Ctx, player: Uuid, group: Str, ticks: i32) [write(player)];
        /// Since 1.4. Opens a written or writable book's screen (`Player.openBook`) without
        /// changing the player's items: the client is shown the book in the main hand for the
        /// moment it opens. A written book's texts are resolved for the player first.
        fn open_book(ctx: Ctx, player: Uuid, book: ItemStack) [write(player)];
        /// Since 1.4. Opens the sign editor at a block for a side (`Player.openSign`). A sign
        /// of the world there accepts the player's edit (with the `SIGN_CHANGE` event);
        /// at a block that is no sign the client only shows its editor (a sign sent with
        /// `send_block_changes` and `send_sign`) and the edit comes only to packet listeners.
        fn open_sign(ctx: Ctx, player: Uuid, pos: BlockPos, front: Bool) [write(player)];
        /// Since 1.5. When a player played, online or offline (from its saved data, read on
        /// the calling thread); [`status::NOT_FOUND`] for an offline player without saved data
        /// (one that never played).
        fn play_times(plugin: PluginId, player: Uuid) -> PlayTimes [global];
        /// Since 1.6. Changes the player's profile name and properties (Paper's
        /// `setPlayerProfile`; `properties` a JSON array of `{"name", "value", "signature"}`,
        /// `textures` carries the skin, as for NPCs): everyone gets the player's tab list entry
        /// again and the players that see it see it spawn again with the new skin. Its own
        /// client keeps the skin it shows the player in third person until it changes worlds
        /// or joins again. Not saved; the UUID stays.
        fn set_profile(ctx: Ctx, player: Uuid, name: Str, properties: Str) [write(player)];
        /// Since 1.7. Opens the trading screen of the villager or wandering trader `merchant`
        /// of the player's world for the player with its offers (Paper's
        /// `HumanEntity.openMerchant(villager, force)`): it trades as at the villager, without
        /// the interaction's checks, statistic and special prices. With `force` a player
        /// trading with it now leaves its screen first. [`status::NOT_FOUND`] for an unknown
        /// player or entity, [`status::INVALID_ARGUMENT`] for an entity that is no villager or
        /// wandering trader, [`status::DENIED`] when it trades already and `force` is not set.
        fn open_merchant(ctx: Ctx, player: Uuid, merchant: Uuid, force: Bool) [write(player)];
        /// Since 1.8. The chunks the player's client has now (sent and not forgotten since),
        /// each as `x & 0xffffffff | z << 32` (Paper's `getSentChunkKeys`).
        fn sent_chunks(ctx: Ctx, player: Uuid) -> Each<i64> [read(player)];
        /// Since 1.9. Where an online player is, from any thread and without waiting for its
        /// world: what the world published at the end of its last tick (at most one tick
        /// old). For threads off the tick such as a voice chat's audio or a web map's HTTP
        /// threads. [`status::NOT_FOUND`] for a player that is not online or not in a world
        /// yet.
        fn position(plugin: PluginId, player: Uuid) -> PlayerPosition [global];
        /// Since 1.9. `position` of every online player that is in a world, in one call.
        fn positions(plugin: PluginId) -> Each<PlayerPosition> [global];
        /// Since 1.10. The name chat messages show for the player (Bukkit's display name,
        /// `Player.displayName`): its chat, `/me`, `/say`, `/msg` (as sender and target) and
        /// `/teammsg` bind it instead of its name in its team's format; death, advancement and
        /// join messages keep that. An empty text shows its name again. Not saved; gone when
        /// the player leaves.
        fn set_display_name(plugin: PluginId, player: Uuid, name: Text) [global];
        /// Since 1.11. The properties of an online player's profile (Paper's
        /// `getPlayerProfile().getProperties()`): a JSON array of `{"name", "value",
        /// "signature"}` (no `signature` for unsigned ones, `[]` for none), the format
        /// `set_profile` takes and shows at once. `textures` carries the skin from the
        /// session server or the proxy. [`status::NOT_FOUND`] for a player that is not online.
        fn profile_properties(plugin: PluginId, player: Uuid) -> Str [global];
        /// Since 1.12. Reads the online player's saved data again over it (Paper's
        /// `Player.loadData`, `Entity.load` of its data file, after the server's queued writes
        /// of it): position, motion, on-ground, rotation, game modes, the survival state
        /// (health, food, experience, effects, attributes, abilities, respawn point, ...),
        /// inventory, equipment, selected slot, ender chest, recipe book, tags and persistent
        /// data replace the live ones. Statistics and advancements stay (they are read at the
        /// join only), as do open menus with the stack on the cursor, and the player stays in
        /// its world. No teleport and no event: the client is not told of the position, so its
        /// next move puts the player back where the client has it; one too far from the saved
        /// position is corrected to it by the movement check. Nor is it told of the game mode;
        /// the other changes it learns as the server's ticks send them. Nothing changes for a
        /// player without saved data. Reads the file on the
        /// calling thread. [`status::NOT_FOUND`] for a player not in this world.
        fn load_data(ctx: Ctx, player: Uuid) [write(player)];

        /// Since 1.13. The player's own client sees the player anew (Paper's
        /// `CraftPlayer.refreshPlayer`): with `respawn` it first respawns into the same world
        /// keeping all data (a new client player, which shows the current profile's skin) and
        /// gets its place again (a teleport without event, the player does not move); then,
        /// with or without `respawn`, its world's spawn point, difficulty, border, time and
        /// weather, its abilities, health, food and experience, inventory
        /// and selected slot, effects, operator level and commands, and its vehicle. Without
        /// `respawn` it repairs the client after a plugin sent its own respawn packet.
        fn refresh(ctx: Ctx, player: Uuid, respawn: Bool) [write(player)];

        /// Since 1.14. Writes the online player's data file from its live state now (Paper's
        /// `Player.saveData`, `PlayerDataStorage.save`): position, rotation, game mode and
        /// what [`load_data`](Self::load_data) reads; statistics and advancements are not part
        /// of it. Returns after the data file has been written; while the player's world shares
        /// unsaved changes with another world the state goes into the next joint save, which this
        /// call requests.
        /// [`status::NOT_FOUND`] for a player not in this world.
        fn save_live(ctx: Ctx, player: Uuid) [write(player)];

        /// Since 1.15. Every player with saved data in the default world
        /// (`players/data/<uuid>.dat`, Bukkit's `getOfflinePlayers`), online ones included,
        /// in one call; reads the folder, not the files, on the calling thread. `play_times`
        /// and `saved_data` tell more of one.
        fn known(plugin: PluginId) -> Each<KnownPlayer> [global];

        /// Since 1.16. Sends a chat message the player's client shows as chat of a chat type
        /// (Adventure's `sendMessage(message, ChatType.Bound)`): unsigned, decorated by the
        /// type's translation with the sender's name and, for types that have one, the
        /// target's. [`status::NOT_FOUND`] for an unknown chat type.
        fn send_chat(plugin: PluginId, player: Uuid, chat: In<ChatSpec>) [global];
        /// Since 1.16. The player's client removes a signed chat message it shows (Paper's
        /// `deleteMessage`): `signature` the message's 256-byte signature.
        /// [`status::INVALID`] for another length.
        fn delete_chat(plugin: PluginId, player: Uuid, signature: Bytes) [global];
        /// Since 1.17. Sends the open menu, including the carried stack, again.
        fn resend_inventory(ctx: Ctx, player: Uuid) [write(player)];
        /// Since 1.17. Requests a dead player's respawn through the normal client request path.
        fn request_respawn(ctx: Ctx, player: Uuid) [write(player)];
        /// Since 1.17. Entity the player spectates, `NOT_FOUND` for the player's own view.
        fn spectator_target(ctx: Ctx, player: Uuid) -> Uuid [read(player)];
        /// Since 1.18. Moves a player to another loaded world before returning. Requires an
        /// exclusive task. Cancellation or redirection to a different world fails without
        /// moving the player. Never queues a move.
        fn move_now(ctx: Ctx, player: Uuid, to: In<Location>) [host];
        /// Since 1.19. Online players whose `VISIBLE_BY_DEFAULT` is off, before any
        /// viewer-specific overrides. Collected in one call without world access.
        fn hidden_by_default(plugin: PluginId) -> Each<Uuid> [global];
        /// Since 1.20. The online player's current item use hand (one of `hand`, -1 if
        /// idle). Available in packet callbacks without borrowing the player's world.
        fn item_use_hand(plugin: PluginId, player: Uuid) -> i32 [global];
        /// Since 1.21. A player by name as the server knows it, without a request to the
        /// services (Bukkit's `getOfflinePlayerIfCached`): an online player first, else the
        /// user cache, operator, whitelist and ban lists (an exact spelling wins); one element,
        /// also for a player without saved data. [`status::NOT_FOUND`] when none knows it.
        fn find_known(plugin: PluginId, name: Str) -> Each<KnownPlayer> [global];
        /// Since 1.21. Completes a profile by name, UUID or both (an empty name or the zero
        /// UUID for none; Paper's `PlayerProfile.complete`): online players and the user cache
        /// first; in online mode the account service resolves an unknown name and the session
        /// server an unknown UUID and, with [`profile_flag::TEXTURES`], the skin. Found names
        /// enter the user cache. In offline mode a name gets its offline UUID and nothing is
        /// requested. Answers are cached (six hours, ten minutes for unknown accounts) and
        /// requests rate-limited for the whole server. The profile is the session server's
        /// JSON object: `{"id", "name", "properties"}` with the hyphenated UUID and
        /// `properties` as `profile_properties` gives them, the format `set_profile` takes.
        /// Waits for the services: call it from a background task or the plugin's own threads;
        /// [`status::WRONG_OWNER`] from another callback unless [`profile_flag::CACHED`].
        /// [`status::NOT_FOUND`] for an unknown account (or, cached only, one the server does
        /// not know), [`status::LIMIT`] when rate-limited, [`status::ERROR`] when the services
        /// do not answer, [`status::INVALID_ARGUMENT`] without name and UUID, for an invalid
        /// player name or unknown flags.
        fn lookup_profile(plugin: PluginId, name: Str, id: Uuid, flags: u32) -> Str [global];
        /// Since 1.22. Registers a click callback (Paper's `ClickEvent.callback`) and writes
        /// its id: a text whose click event is `{"action":"custom","id":"hybrid:callback/<id>"}`
        /// (the id in decimal) runs `run` when a player clicks it, on the player's owner with a
        /// read-only view of its world, like a `PLAYER_CUSTOM_CLICK` handler; such clicks fire
        /// no `PLAYER_CUSTOM_CLICK`. Ids are not guessable. At most 100000 callbacks per plugin
        /// at once ([`status::ERROR`] beyond).
        fn click_callback(plugin: PluginId, spec: In<ClickCallbackSpec>) -> u64 [host];
        /// Since 1.24. The online player's display name, the name chat messages show (Bukkit's
        /// `Player.displayName`), as a JSON text component: what a plugin set with
        /// [`Players::set_display_name`], else the player's name as plain text, without its
        /// team's prefix, suffix and colour. The player list has its own name (`list_name`).
        /// [`status::NOT_FOUND`] for a player that is not online.
        fn display_name(plugin: PluginId, player: Uuid) -> Str [global];
        /// Since 1.24. The online player's name in the player list (Bukkit's
        /// `Player.playerListName`), as a JSON text component: what a plugin set with
        /// [`Players::set_list_name`], else the player's name as plain text; clients then show
        /// it in its team's format, which is not part of the answer. Independent of
        /// `display_name`. [`status::NOT_FOUND`] for a player that is not online.
        fn list_name(plugin: PluginId, player: Uuid) -> Str [global];
    }
}

unit!(Players);
