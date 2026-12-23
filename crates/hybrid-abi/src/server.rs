//! `hybrid.server`: the server as a whole: its tick statistics, the server list, the access
//! lists and messages to everyone.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Since 1.1. Bits of `tick_state`.
        pub mod tick_flag: u32 {
            /// The game is frozen (`/tick freeze`).
            FROZEN = 1,
            /// It sprints (`/tick sprint`).
            SPRINTING = 2,
            /// It steps while frozen (`/tick step`).
            STEPPING = 4,
            /// Since 1.7. World ticks are paused because the server is empty.
            PAUSED = 8,
            /// Since 1.7. Proxy forwarding is enabled.
            PROXY_ENABLED = 16,
        }
        /// The server's access lists (`access_set`, `access_get`).
        pub mod access_list: u32 {
            /// Operators (`ops.json`, level 4 on add).
            OPERATOR = 0,
            /// The whitelist.
            WHITELIST = 1,
            /// Banned players.
            BAN = 2,
            /// Banned IP addresses (the address in `name`).
            IP_BAN = 3,
            /// Whether the whitelist is on (`add` switches it on, otherwise off).
            WHITELIST_ON = 4,
        }
    }
    structs {
        /// What `stats` reports.
        pub struct ServerStats {
            /// Size of this record in bytes.
            pub size: u32,
            /// The server's tick count.
            pub tick: u64,
            /// Average milliseconds per tick over the last 100 ticks.
            pub mspt: f64,
            /// Ticks per second over the last 100 ticks (at most the tick rate).
            pub tps: f64,
            /// The tick rate (20 unless changed with `/tick rate`).
            pub tick_rate: f64,
            /// Online players.
            pub online: u32,
            /// The player limit.
            pub max_players: u32,
        }
        /// Since 1.10. What `tick_window` reports: the figures `tps` and `mspt` show.
        pub struct TickWindowStats {
            /// Size of this record in bytes.
            pub size: u32,
            /// Ticks in the window (fewer than asked while fewer ran; 0 before the first tick).
            pub ticks: u32,
            /// Ticks per second (ticks over the time between their starts).
            pub tps: f64,
            /// Mean milliseconds per tick.
            pub mean: f64,
            /// Median milliseconds per tick.
            pub median: f64,
            /// 95th percentile of the milliseconds per tick.
            pub p95: f64,
            /// Shortest tick in milliseconds.
            pub min: f64,
            /// Longest tick in milliseconds.
            pub max: f64,
            /// The milliseconds per tick at the asked percentile.
            pub percentile: f64,
        }
        /// Since 1.11. What `version` reports.
        pub struct ServerVersion {
            /// Size of this record in bytes.
            pub size: u32,
            /// The Java protocol version of `game`, as `network.protocol_version`.
            pub protocol: i32,
            /// The name of the Minecraft version the server runs, e.g. `26.4.1` (Paper's
            /// `getMinecraftVersion`); a client's own is in
            /// [`ClientInfo`](super::players::ClientInfo).
            pub game: Str,
            /// The name of the server software, e.g. `Hybrid`.
            pub software: Str,
            /// The version of the server software alone, e.g. `0.1.0-beta.36`.
            pub software_version: Str,
        }
        /// Since 1.12. What `resources` reports: the memory and CPU use of the server process.
        /// -1 in a field: not available (the platform does not tell, or no reading yet).
        pub struct ServerResources {
            /// Size of this record in bytes.
            pub size: u32,
            /// Resident memory of the process in bytes (the working set on Windows), with the
            /// Java virtual machine of Java plugins; -1 when not available.
            pub memory_used: i64,
            /// The memory limit of the container, service or job the process runs in, in bytes;
            /// -1 without one or when the platform does not tell.
            pub memory_limit: i64,
            /// CPU time over wall time, in cores (1.5: one and a half cores busy), on average
            /// over the last 5 seconds; -1 when not available.
            pub cpu_used: f64,
            /// The cores the process may use: its CPU quota (may be a fraction), else the CPUs
            /// it may run on; -1 when not available.
            pub cpu_cores: f64,
        }
        /// An entry of an access list (`access_set`).
        pub struct AccessEntry {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`access_list`].
            pub list: u32,
            /// The player ([`Uuid::NIL`] for `IP_BAN`).
            pub player: Uuid,
            /// The player's name, or the IP address for `IP_BAN`.
            pub name: Str,
            /// The reason of a ban; empty for none.
            pub reason: Str,
        }
    }
}

output_by_pointer!(ServerStats);
output_by_pointer!(TickWindowStats);
output_by_pointer!(ServerResources);

interface! {
    /// The server as a whole.
    pub interface Server = "hybrid.server" (1, 12), export hybrid_server {
        /// Tick statistics and player counts.
        fn stats(plugin: PluginId) -> ServerStats [global];
        /// Replaces the server list's message of the day.
        fn set_motd(plugin: PluginId, motd: Text) [global];
        /// Sends a system message to every player and the log.
        fn broadcast(plugin: PluginId, message: Text) [global];
        /// Adds an entry to an access list (non-zero `add`) or removes it.
        fn access_set(plugin: PluginId, entry: In<AccessEntry>, add: Bool) [global];
        /// Whether a player (or address) is on an access list (0 or 1).
        fn access_get(plugin: PluginId, list: u32, player: Uuid, name: Str) -> Bool [global];
        /// The players on an access list (not `IP_BAN` and `WHITELIST_ON`).
        fn access_list(plugin: PluginId, list: u32) -> Each<Uuid> [global];
        /// Since 1.1. The state of `/tick`: [`tick_flag`] bits.
        fn tick_state(plugin: PluginId) -> u32 [global];
        /// Since 1.1. Whether the plugin lets the empty server pause
        /// (`pause-when-empty-seconds`, Paper's `allowPausing`): it pauses only while no plugin
        /// forbids it. Every plugin allows it until it says otherwise.
        fn set_pause_allowed(plugin: PluginId, allowed: Bool) [global];
        /// Since 1.1. Writes every online player's data file (`PlayerList.saveAll`, Bukkit's
        /// `savePlayers`); the writes finish in the players' worlds' next phase.
        fn save_players(plugin: PluginId) [global];
        /// Since 1.1. Whether players who are not whitelisted are kicked when the whitelist
        /// changes (`enforce-whitelist`).
        fn whitelist_enforced(plugin: PluginId) -> Bool [global];
        /// Since 1.1. Sets `enforce-whitelist` until the server stops; turned on, players who
        /// are not whitelisted are kicked at once while the whitelist is on.
        fn set_whitelist_enforced(plugin: PluginId, enforced: Bool) [global];
        /// Since 1.1. The spawn protection radius in blocks (`spawn-protection`).
        fn spawn_protection(plugin: PluginId) -> i32 [global];
        /// Since 1.1. Sets the spawn protection radius (Bukkit's `setSpawnRadius`) until the
        /// server stops; 0 turns it off. [`status::INVALID_ARGUMENT`] when negative.
        fn set_spawn_protection(plugin: PluginId, radius: i32) [global];
        /// Since 1.1. The world players respawn in without a bed or anchor
        /// (`MinecraftServer.findRespawnDimension`: the world of the respawn data when it is
        /// loaded, else the overworld).
        fn respawn_world(plugin: PluginId) -> WorldHandle [global];
        /// Since 1.2. Always false: the server has no maintenance mode any more (a plugin
        /// provides one, e.g. with `PLAYER_LOGIN`).
        fn maintenance(plugin: PluginId) -> Bool [global];
        /// Since 1.2. Unsupported: the server has no maintenance mode any more (a plugin
        /// provides one, e.g. with `PLAYER_LOGIN`).
        fn set_maintenance(plugin: PluginId, on: Bool, reason: Str) [global];
        /// Since 1.2. Schedules a restart in `seconds` with a countdown for the players, as
        /// `/hybrid restart`: the server saves and exits with `restart.exit-code`. Replaces
        /// a scheduled one. Applies with the next tick (after `SERVER_RESTART_SCHEDULE`).
        fn schedule_restart(plugin: PluginId, seconds: u32, reason: Str) [global];
        /// Since 1.2. Cancels a scheduled restart; whether one was scheduled.
        fn cancel_restart(plugin: PluginId) -> Bool [global];
        /// Since 1.2. Starts a backup of the worlds (`backup.*`), as `/hybrid backup now`;
        /// `SERVER_BACKUP_FINISH` tells when it is written. Does nothing while one runs.
        fn start_backup(plugin: PluginId) [global];
        /// Since 1.2. Starts generating every chunk of the square of `2 * radius + 1` chunks
        /// around chunk `center_x`, `center_z` of a world, as `/hybrid pregen`, in the
        /// background without lag. [`status::INVALID_ARGUMENT`] for a radius below 1 or above
        /// 1875000, [`status::LIMIT`] when the world has one running.
        fn start_pregen(plugin: PluginId, world: WorldHandle, center_x: i32, center_z: i32, radius: i32) [global];
        /// Since 1.2. Cancels the chunk pregeneration of a world; whether one ran.
        fn cancel_pregen(plugin: PluginId, world: WorldHandle) -> Bool [global];
        /// Since 1.3. The durations of the last 100 ticks in nanoseconds
        /// (`MinecraftServer.tickTimesNanos`, Paper's `getTickTimes`): entry `tick % 100` is
        /// that tick's, 0 for a tick that has not run yet.
        fn tick_times(plugin: PluginId) -> Each<i64> [global];
        /// Since 1.4. Sets how many players may be online (`max-players`, Bukkit's
        /// `setMaxPlayers`) until the server stops; the server list shows it.
        /// [`status::INVALID_ARGUMENT`] when negative.
        fn set_max_players(plugin: PluginId, max: i32) [global];
        /// Since 1.4. Sets the seconds without players after which the server pauses
        /// (`pause-when-empty-seconds`) until it stops; 0 or less never pauses.
        fn set_pause_when_empty(plugin: PluginId, seconds: i32) [global];
        /// Since 1.4. Makes `world` the world players respawn in without a bed or anchor
        /// ([`Server::respawn_world`]): the dimension of the respawn data, saved with it.
        fn set_respawn_world(plugin: PluginId, world: WorldHandle) [global];
        /// Since 1.4. Sends every player the recipes, tags and advancements anew
        /// (Bukkit's `updateResources`).
        fn update_resources(plugin: PluginId) [global];
        /// Since 1.5. Takes the next network id of the server's entity id counter (the one
        /// its entities get), for entities a plugin shows with its own packets.
        fn next_entity_id(plugin: PluginId) -> i32 [global];
        /// Since 1.5. The ticks `/tick step` still runs while the game is frozen
        /// (`frozenTicksToRun`).
        fn frozen_ticks_to_run(plugin: PluginId) -> i32 [global];
        /// Since 1.8. The live `BAN` or `IP_BAN` list, one JSON object per entry in list file format.
        fn ban_entries(plugin: PluginId, list: u32) -> Each<Str> [global];
        /// Since 1.8. The current idle timeout in minutes (zero disables it).
        fn idle_timeout(plugin: PluginId) -> i32 [global];
        /// Since 1.8. The level's default game mode id.
        fn default_game_mode(plugin: PluginId) -> i32 [global];
        /// Since 1.8. Starts a sprint of positive length and reports whether it interrupted one.
        fn request_sprint(plugin: PluginId, ticks: i32) -> Bool [global];
        /// Since 1.9. In an exclusive global callback, saves all online players including
        /// statistics and advancements. Failure can mean a partial save.
        fn save_players_now(ctx: Ctx) [host];
        /// Since 1.10. The figures of the last `ticks` ticks of the server's tick history (at
        /// most 6000, the 5 minutes `tps` and `mspt` show) with the milliseconds per tick at
        /// `percentile` (0 to 1). [`status::INVALID_ARGUMENT`] for a percentile outside 0 to 1.
        fn tick_window(plugin: PluginId, ticks: u32, percentile: f64) -> TickWindowStats [global];
        /// Since 1.11. The Minecraft version and the software the server runs (one element);
        /// constant while the server runs.
        fn version(plugin: PluginId) -> Each<ServerVersion> [global];
        /// Since 1.11. The server list's message of the day as it is now, as a JSON text
        /// component: what a plugin last set with [`Server::set_motd`], at once for every
        /// plugin (the server list follows with the next tick), else the configured one. What a
        /// `SERVER_LIST_PING` handler changes for a single request is not part of it.
        fn motd(plugin: PluginId) -> Str [global];
        /// Since 1.12. The latest reading of the server's memory and CPU use. Never waits: the
        /// first call of any plugin starts the readings, one per second for all plugins, also
        /// while the server is paused. The memory is there a moment after that call, `cpu_used`
        /// a second later; until then they are -1.
        fn resources(plugin: PluginId) -> ServerResources [global];
    }
}

unit!(Server);
