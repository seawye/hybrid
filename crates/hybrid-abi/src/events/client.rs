//! Event records of connections, clients and commands. Since 1.3.

use crate::prelude::*;

decl! {
    types {}
    consts {
        /// The keys a player holds ([`InputEvent::keys`]), as the client's `player_input`
        /// reports them. Since 1.3.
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
            SNEAK = 32,
            /// Sprint.
            SPRINT = 64,
        }
        /// Who runs a server command ([`ServerCommandEvent::sender`]). Since 1.3.
        pub mod command_sender: u32 {
            /// The console.
            CONSOLE = 0,
            /// A remote console (RCON).
            RCON = 1,
        }
    }
    structs {
        /// `VOICE_CONNECTED`, `VOICE_DISCONNECTED` and `VOICE_SPEAK`. Since 1.13.
        pub struct VoiceEvent {
            /// Header; cancellable for `VOICE_SPEAK` only.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// `VOICE_SPEAK`: whether the player whispers (the shorter whisper distance).
            pub whispering: Bool,
        }
        /// `PLAYER_CLIENT_OPTIONS`. Since 1.3.
        pub struct ClientOptionsEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The language, e.g. `en_us`.
            pub locale: Str,
            /// The view distance in chunks.
            pub view_distance: i32,
            /// The chat visibility, Vanilla's id: 0 full, 1 system messages only, 2 hidden.
            pub chat_visibility: u32,
            /// Whether chat colors are shown.
            pub chat_colors: Bool,
            /// The shown skin parts, Vanilla's bit mask (cape 1, jacket 2, left sleeve 4,
            /// right sleeve 8, left pants 16, right pants 32, hat 64).
            pub skin_parts: u32,
            /// The main hand, Vanilla's id: 0 left, 1 right.
            pub main_hand: u32,
            /// Whether text filtering is on.
            pub text_filtering: Bool,
            /// Whether the player may be listed in the server list's player sample.
            pub server_listings: Bool,
            /// The particle status, Vanilla's id: 0 all, 1 decreased, 2 minimal.
            pub particle_status: u32,
        }
        /// `PLAYER_CLIENT_LOADED`. Since 1.3.
        pub struct ClientLoadedEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Whether the server stopped waiting for the client (no `player_loaded` in time).
            pub timed_out: Bool,
        }
        /// `PLAYER_INPUT`. Since 1.3.
        pub struct InputEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The keys held now ([`input_key`] bits).
            pub keys: u32,
        }
        /// `PLAYER_ARM_SWING`. Since 1.3.
        pub struct ArmSwingEvent {
            /// Header; cancellable: nobody sees the swing.
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The hand, one of [`hand`](crate::hand).
            pub hand: u32,
        }
        /// `PLAYER_USE_UNKNOWN_ENTITY`. Since 1.3.
        pub struct UnknownEntityEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The entity id the client sent (no entity of the server has it, e.g. one a
            /// plugin only sent to the client).
            pub entity_id: i32,
            /// Whether the player attacked it (else it interacted).
            pub attack: Bool,
            /// The hand, one of [`hand`](crate::hand) (the main hand for an attack).
            pub hand: u32,
            /// Where the player clicked, relative to the entity's position; zero for an attack.
            pub point: Vec3,
        }
        /// `PLAYER_RECIPE_BOOK_SETTINGS`. Since 1.3.
        pub struct RecipeBookSettingsEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// The book, Vanilla's id: 0 crafting, 1 furnace, 2 blast furnace, 3 smoker.
            pub book: u32,
            /// Whether the book is open.
            pub open: Bool,
            /// Whether it shows only craftable recipes.
            pub filtering: Bool,
        }
        /// `PLAYER_CONNECTION_CLOSE`. Since 1.3.
        pub struct ConnectionCloseEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Its name.
            pub name: Str,
            /// Its IP address.
            pub address: Str,
        }
        /// `PLAYER_SPAWN_LOCATION`. Since 1.3.
        pub struct SpawnLocationEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player.
            pub player: Uuid,
            /// Its name.
            pub name: Str,
            /// Whether the server has no saved data of the player (its first join).
            pub new_player: Bool,
            /// Where the player appears: its saved place, else the world spawn (a new player
            /// then lands around it); changeable (a new player lands exactly there).
            pub location: Location,
        }
        /// `SERVER_COMMAND`. Since 1.3.
        pub struct ServerCommandEvent {
            /// Header; cancellable: the command does not run.
            pub header: EventHeader,
            /// Who runs it, one of [`command_sender`].
            pub sender: u32,
            /// The command line without `/`.
            pub command: Str,
            /// Replaces the command line that runs (plain).
            pub command_out: *const TextOut,
            /// Since 1.15. The address of the RCON client (`host:port`), empty for the console;
            /// read it only when the header's size covers it.
            pub address: Str,
        }
        /// `UNKNOWN_COMMAND`. Since 1.3.
        pub struct UnknownCommandEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player who ran it; nil for the console.
            pub player: Uuid,
            /// The command line without `/`.
            pub command: Str,
            /// The error message as a JSON text component.
            pub message: Str,
            /// Replaces the error message; an empty text sends none.
            pub message_out: *const TextOut,
        }
        /// `CONFIG_START`. Since 1.38.
        pub struct ConfigStartEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The connection, unique in this server run.
            pub connection: u64,
            /// The player's authenticated UUID.
            pub player: Uuid,
            /// The player's name.
            pub name: Str,
            /// The client's remote address.
            pub address: Str,
            /// The client's protocol version.
            pub protocol: i32,
            /// Non-zero when the player re-entered configuration from play (`reconfigure`).
            pub reconfiguring: Bool,
        }
        /// `CONFIG_PLUGIN_MESSAGE`. Since 1.38.
        pub struct ConfigPluginMessageEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The connection, unique in this server run.
            pub connection: u64,
            /// The player's authenticated UUID.
            pub player: Uuid,
            /// The channel, e.g. `scp:handshake/v1`.
            pub channel: Str,
            /// The payload.
            pub data: Bytes,
        }
    }
}
