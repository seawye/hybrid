//! The rule catalogue: every deviation from Vanilla and every Hybrid setting, declared once.
//!
//! [`ServerRules`] apply to the whole server, [`WorldRules`] can be overridden per world in
//! `[worlds."<dimension>"]`. Both read their keys from the top level of `hybrid.toml`, so a
//! group key must be unique across both sets. Performance knobs live under `performance.*`.

use crate::rule::{
    AttackIndicator, AutoOr, BackupFormat, DisabledOr, ExtraData, HardwareClass, HugePages,
    JournalCut, PluginRuntime, RedstoneImplementation, StorageLayout, UpdateChannel, VanillaOr,
    WorldFormat,
};
use crate::rules;

mod defaults;
mod world;

pub use world::*;

rules! {
    /// Rules and settings of server scope.
    pub struct ServerRules {
        /// The tick loop.
        tick: TickRules = "performance.tick" {
            /// Dimensions tick in parallel, each on its own thread (decision D2). Cross-dimension
            /// effects then apply at the end of the tick instead of immediately: an entity
            /// entering a portal from the overworld arrives one tick later, `execute in` other
            /// dimensions runs at the end of the tick. `false` (the `vanilla` profile)
            /// ticks the dimensions one after another in Vanilla's exact order.
            parallel_dimensions: bool = "parallel-dimensions", Performance, restart = true,
                vanilla = false, balanced = true, spigot = true, performance = true;
        }
        /// Thread counts.
        threads: ThreadRules = "performance.threads" {
            /// Worker threads of the compute pool (world generation, lighting, saving, parallel
            /// tick phases). 0 = the cores the server may use (`performance.budget.cpu`, the
            /// cgroup CPU quota and the CPU affinity): the workers run at a lower OS priority
            /// (`compute-nice`), so the tick threads still get a core whenever they need one.
            compute: u16 = "compute", Setting, range = [0, 1024], restart = true, vanilla = 0;
            /// Nice value of the compute workers (Linux; the tick threads stay at 0). Higher
            /// values leave the CPU to the tick threads sooner: 10 gives a tick thread sharing a
            /// core with a worker about 90 % of it. 0 = the same priority as the tick threads.
            compute_nice: u8 = "compute-nice", Setting, range = [0, 19], restart = true,
                vanilla = 10;
            /// Runs the compute workers at the idle CPU priority (Linux `SCHED_IDLE`) when the
            /// server may use two cores or more: a tick thread, tick helper or network thread
            /// that wakes takes a core from a worker at once instead of waiting for the end of the
            /// worker's time slice. Workers still get every core nobody else wants, so
            /// generation runs as fast as before on a machine with spare cores. `false`: only
            /// `compute-nice`. With less than two cores `compute-nice` applies anyway, and so it
            /// does when the CPU budget is below the CPUs the server may run on (a CPU quota or
            /// `performance.budget.cpu` on a larger machine): those cores are shared with other
            /// processes, and idle-priority workers would lose them to every one of them.
            compute_idle: bool = "compute-idle", Setting, restart = true, vanilla = true;
            /// I/O threads of the network (connections, encryption, compression of outgoing
            /// packets). 0 = one per two cores, at least 2; 1 with less than two cores, so the
            /// tick keeps the only core.
            network: u16 = "network", Setting, range = [0, 64], restart = true, vanilla = 0;
            /// Threads that share a parallel phase of a world's tick (in crowds: the entity
            /// packets, the delivery of sounds and particles, the advancement checks; with players
            /// spread out: the ticking checks of the chunks for natural spawning and random
            /// ticks; the tiles of `parallel-chunk-ticks`), the tick thread included. 0 = one per
            /// core the server may use; 1 = the tick thread alone. The other threads are tick helpers at the tick
            /// threads' OS priority (not the compute workers, which run below it). The result is
            /// the same with any number, only the speed differs.
            tick_phases: u16 = "tick-phases", Setting, range = [0, 1024], restart = true,
                vanilla = 0;
        }
        /// What the hardware allows. With less than two cores, background work (generation,
        /// light, saving) runs only between ticks and below the CPU quota, and the connections
        /// write what a tick sent once it is done, so the tick stays smooth; caches shrink under
        /// a memory limit. Only when work runs changes, never its result.
        budget: BudgetRules = "performance.budget" {
            /// CPU cores the server may use. 0 = detect: the cgroup CPU quota (`cpu.max`, Docker
            /// `--cpus`, Pterodactyl's CPU limit) and the CPU affinity.
            cpu: f64 = "cpu", Setting, range = [0.0, 1024.0], restart = true, vanilla = 0.0;
            /// Memory in MiB the server should stay far below; caches are sized from it, and
            /// below 384 MiB (and again below 192 MiB) also the chunks generating at once and
            /// the compute workers. 0 = detect: the cgroup memory limit (`memory.max`); without
            /// one none, on weak hardware the free physical memory (`performance.hardware`).
            memory: u32 = "memory", Setting, range = [0, 16_777_216], restart = true, vanilla = 0;
        }
        /// Weak hardware: a startup calibration of one core (cached in `cache/hardware.toml`),
        /// the cores, CPU quota, steal time and memory give the class. On weak hardware unset
        /// defaults change without capping anything: `network.compression-level` `"auto"`
        /// starts from level 2 instead of 4 (slow links still get the slower levels) and the
        /// overload regulator on (`tick-millis` 45, `memory-percent` 85, `min-view-distance` 4,
        /// 2 below 192 MiB of memory), below 384 MiB of memory also
        /// `performance.chunks.packet-recompression` 0; without a memory limit the free
        /// physical memory less an eighth is the limit.
        hardware: HardwareRules = "performance.hardware" {
            /// Adapts the defaults to weak hardware. `false` (the `vanilla` profile)
            /// keeps the profile's values; the log then only names the class.
            auto_adapt: bool = "auto-adapt", Performance, restart = true, vanilla = false,
                balanced = true, spigot = true, performance = true;
            /// The hardware class: "auto" measures it at startup; "weak", "normal" or "strong"
            /// skip the measurement.
            class: HardwareClass = "class", Setting, restart = true,
                vanilla = HardwareClass::Auto;
            /// Fixed savings for small machines (a Raspberry Pi, a small hosting plan), whatever
            /// the load and the hardware class: caps the defaults the operator did not set to
            /// view distance 8, simulation distance 6, `performance.chunks.max-jobs` 16,
            /// `packet-recompression` 0, `performance.mobs.path-nodes-per-tick` 20000,
            /// `storage.autosave.tick-budget` 250, `pregen.max-chunks-in-flight` 16 and the
            /// activation ranges to three quarters. Lower tick times and memory, but chunks and
            /// mobs no longer use spare capacity. `false` changes nothing.
            fixed_savings: bool = "fixed-savings", Performance, restart = true, vanilla = false;
        }
        /// Memory of an empty server.
        memory: MemoryRules = "performance.memory" {
            /// Seconds without players after which the server frees what it can build again:
            /// the tables of the world generators, structure templates and caches (the first
            /// time 2 seconds after the start if nobody joined). What a join needs (the
            /// advancements, the spawn world's generator) is built again in the background
            /// right after the start's release and when a client pings the server list (then
            /// kept for 5 minutes after the last ping); the rest when a player logs in (new
            /// chunks then start a moment later, chunks from disk do not wait). In-game
            /// behaviour does not change; disabled keeps everything in memory.
            release_when_empty: DisabledOr<u32> = "release-when-empty", Setting,
                range = [1, 86_400], vanilla = DisabledOr::Value(60);
            /// Transparent huge pages (Linux): where the system backs all memory with them
            /// (`enabled` = `always`, the default of some distributions), sparsely used
            /// memory of the allocator is filled up to whole 2 MiB pages over time, and an idle
            /// server can hold twice the memory it uses. `auto` turns them off for the process
            /// below a memory budget of 2 GiB and while the server is empty (after
            /// `release-when-empty`), and leaves them as the system sets them otherwise;
            /// `system` never changes them; `off` turns them off for the process.
            huge_pages: HugePages = "huge-pages", Setting, restart = true,
                vanilla = HugePages::Auto;
        }
        /// Sleep mode (Linux and other Unix systems): a paused empty server saves everything,
        /// stops like `/stop` and leaves only a small listener in its process (a few MiB, same
        /// process ID) that answers the server list from the last status (0 players) and
        /// starts the server again in the same process when a player logs in or a line is
        /// typed into the console; the joining player's login waits during the start. While
        /// asleep RCON and Query are closed and plugins' tasks do not run.
        sleep: SleepRules = "performance.sleep" {
            /// Seconds without players after which the server sleeps (default 30 minutes);
            /// disabled never. Only a server that is paused (`pause-when-empty-seconds` of
            /// `server.properties` above 0) sleeps, at the earliest when it pauses, so no game
            /// time is lost: a paused server runs no ticks either. It stays awake while RCON,
            /// Query or the Bedrock frontend are on, and while plugins are loaded unless
            /// `with-plugins` is set (plugins whose `plugin.toml` says `sleep-safe = true`, such
            /// as the bundled trim, voice chat, tab-list and distant-terrain plugins, do not
            /// count; Paper/Spigot plugins always do). A running backup, pregeneration or a
            /// plugin's running job (a trim) holds the sleep back until it ended. The startup
            /// log says whether and when it sleeps.
            after: DisabledOr<u32> = "after", Setting, range = [1, 86_400], restart = true,
                vanilla = DisabledOr::Value(1800);
            /// Sleeps with plugins loaded too: for them a sleep is a stop and the wake a
            /// start (they are disabled and enabled again, as in a restart). Plugins that must
            /// run while nobody is online (web maps, chat bridges, timed tasks) stop meanwhile.
            with_plugins: bool = "with-plugins", Setting, restart = true, vanilla = false;
        }
        /// What the worlds share.
        worlds: WorldsRules = "worlds" {
            /// Whether each world has its own game rules, weather, time and difficulty, like on
            /// Paper, or all worlds share those of the main world, like in Vanilla. `"auto"`:
            /// shared, but separate once the server runs Java plugins (Paper or Spigot plugins
            /// in `plugins/`); it stays separate when they are removed later. When the worlds
            /// become separate, each starts with the values used until then. With separate
            /// values, commands such as `/gamerule`, `/weather`, `/time`, `/difficulty` and
            /// `/setworldspawn` change the world they run in: the console changes the main
            /// world, `/execute in minecraft:the_nether run gamerule keep_inventory true` the
            /// Nether.
            separate_values: AutoOr<bool> = "separate-values", Setting, restart = true,
                vanilla = AutoOr::Auto;
            /// With separate values: whether each world also has its own time. `false`: all
            /// worlds share the time of the main world (Paper's `time.affects-all-worlds`).
            /// `"auto"` is `true`.
            separate_time: AutoOr<bool> = "separate-time", Setting, restart = true,
                vanilla = AutoOr::Auto;
        }
        /// Saving.
        autosave: AutosaveRules = "performance.autosave" {
            /// Ticks between autosaves. Vanilla saves every 5 minutes of game time.
            interval: VanillaOr<u32> = "interval", Setting, range = [20, 1_728_000],
                vanilla = VanillaOr::Vanilla;
        }
        /// World storage.
        storage: StorageRules = "storage" {
            /// Folder layout of the dimensions: `"vanilla"` keeps every dimension in
            /// `<level>/dimensions/` like Vanilla and Paper; `"spigot"` puts the nether into
            /// `<level>_nether/` and the end into `<level>_the_end/` like Spigot and CraftBukkit,
            /// so the world can be opened by Spigot without conversion. A world found in the
            /// other layout is moved into this one once at startup.
            layout: StorageLayout = "layout", Setting, restart = true,
                vanilla = StorageLayout::Vanilla, spigot = StorageLayout::Spigot;
            /// Where the data Vanilla has no place for is kept: when players played first and
            /// last (plugins read it) and a plugin-set spawn of the Nether and the End.
            /// `"hybrid"` keeps it in Hybrid's own keys, so a Vanilla world holds nothing
            /// else; `"spigot"` and `"paper"` keep it where those servers do, so the world
            /// moves there with it. Data in the other places is still read.
            extra_data: ExtraData = "extra-data", Setting, restart = true,
                vanilla = ExtraData::Hybrid, balanced = ExtraData::Paper,
                spigot = ExtraData::Spigot;
            /// Format of the chunk, entity and POI files of new worlds: `"hybrid"`, the own
            /// format (about 1.75 × smaller than Anvil, loads and saves several times faster,
            /// `hybrid export` writes a Vanilla copy), or `"anvil"`, Vanilla's region files.
            /// An existing world keeps its format unless `convert-world` is set.
            world_format: WorldFormat = "world-format", Setting, restart = true,
                vanilla = WorldFormat::Anvil;
            /// Converts an existing world into `world-format` at startup, before it loads.
            /// The new files are read back and compared before the old ones are removed; if
            /// that fails, the world stays as it is and the server starts with it.
            convert_world: bool = "convert-world", Setting, restart = true, vanilla = false;
            /// Upgrades a world last saved by Minecraft 1.12 to 1.19 at startup, before it
            /// loads, the way Vanilla's `--forceUpgrade` does. The world is upgraded into a copy;
            /// only when every chunk converted, the original folder is renamed into
            /// `<level>-before-upgrade-<data version>/` and the copy takes its place. What cannot
            /// be converted safely refuses the start with a list of the chunks and changes
            /// nothing. Off: such worlds are refused.
            upgrade_old_worlds: bool = "upgrade-old-worlds", Setting, restart = true,
                vanilla = true;
            /// After a conversion the original files are moved into
            /// `world-format-backup/<time>/` in the server folder instead of being deleted.
            keep_converted_files: bool = "keep-converted-files", Setting, restart = true,
                vanilla = true;
            /// zstd level of chunk records in the own format, 1 (fastest) to 19 (smallest).
            /// Takes effect for chunks saved from then on.
            compression_level: u8 = "compression-level", Performance, range = [1, 19],
                restart = true, vanilla = 3;
            /// Disk IO threads shared by all dimensions. They only read and write files;
            /// compression runs on the compute pool. More help on network volumes with high
            /// latency.
            io_threads: u16 = "io-threads", Performance, range = [1, 16], restart = true,
                vanilla = 2;
            /// Seconds after which saves of unloaded chunks are made durable (synced when
            /// `sync-chunk-writes` is on). Save rounds and `save-all flush` commit at their end.
            commit_interval: u32 = "commit-interval", Performance, range = [5, 300],
                vanilla = 30;
            /// What a commit writes of the live entities and block entities: `"incremental"`
            /// takes only those whose items, inventories, chunk or riding changed since they
            /// were last written, the save rounds before it write the rest from the time left
            /// in the ticks (their positions and timers are then up to a second older);
            /// `"full"` writes all of them at every commit, which costs more the bigger the
            /// world is.
            journal_cut: JournalCut = "journal-cut", Performance, restart = true,
                vanilla = JournalCut::Incremental;
            /// Checks every incremental commit against a full one: a difference in items,
            /// entities or riding is logged as an error and that commit is written in full.
            /// For test servers; costs as much as a full commit.
            journal_cut_verify: bool = "journal-cut-verify", Setting, restart = true,
                vanilla = false;
            /// Reads the neighbours of a loaded chunk in its 4 × 4 tile along when they lie
            /// next to it in the file, and keeps them for a short time: fewer disk reads for
            /// moving players.
            read_ahead: bool = "read-ahead", Performance, restart = true, vanilla = true;
            /// MiB of chunk records read ahead kept per dimension; under a memory limit
            /// (`performance.budget.memory`) at most 1/32 of it.
            read_cache: u32 = "read-cache", Performance, range = [0, 65_536], restart = true,
                vanilla = 64, performance = 8;
            /// Region files kept open per dimension while unused; files in use always stay
            /// open.
            max_open_files: u32 = "max-open-files", Performance, range = [16, 65_536],
                restart = true, vanilla = 256;
            /// MiB of saved chunks waiting for the disk per dimension above which no more
            /// saves are queued: changed chunks stay loaded and save rounds pause until the
            /// disk caught up. Bounds RAM on slow disks.
            max_pending_writes: u32 = "max-pending-writes", Performance, range = [4, 65_536],
                vanilla = 64;
        }
        /// Autosave without tick spikes: a save round captures the changed chunks after the
        /// world tick from the tick's remaining time, spread over as many ticks as needed.
        storage_autosave: StorageAutosaveRules = "storage.autosave" {
            /// Most microseconds of one tick spent capturing chunks for a save round; only the
            /// time left in the tick is used. ~380 chunks fit into the default.
            tick_budget: u32 = "tick-budget", Performance, range = [100, 10_000], vanilla = 500;
            /// Chunks captured per tick even when the tick has no time left, so a round ends
            /// on an overloaded server.
            min_chunks_per_tick: u32 = "min-chunks-per-tick", Performance, range = [1, 1024],
                vanilla = 16;
        }
        /// Automatic backups of the world, made in the background from a fresh save while the
        /// server runs. Vanilla has none.
        backup: BackupRules = "backup" {
            /// Minutes between backups; disabled makes none. The first one is made one interval
            /// after the newest backup in the folder, at the latest one interval after the start.
            interval: DisabledOr<u32> = "interval", Setting, range = [1, 525_600],
                vanilla = DisabledOr::Disabled;
            /// Unnamed backups kept; older ones are deleted after a new one is complete, and
            /// with them the stored files no remaining backup needs. Named backups are never
            /// deleted. 0 keeps all.
            keep: u32 = "keep", Setting, range = [0, 10_000], vanilla = 10;
            /// Folder of the backups, relative to the server folder.
            directory: String = "directory", Setting, vanilla = "backups".to_owned();
            /// `"incremental"`: every backup is a complete snapshot, but a file that did not
            /// change since an earlier backup (most region files) is stored only once, and
            /// only changed files are read; `/hybrid backup export` writes one as a zip.
            /// `"zip"`: one self-contained zip archive per backup with every file.
            format: BackupFormat = "format", Setting, vanilla = BackupFormat::Incremental;
            /// Compression of the stored files, 1 (fast) to 9 (small): zstd for incremental
            /// backups, deflate for zip archives; 0 stores without compression. Region files are
            /// compressed already, so higher levels gain little.
            compression_level: u8 = "compression-level", Performance, range = [0, 9],
                vanilla = 1;
        }
        /// Copies of the backups on S3-compatible storage (AWS S3, `MinIO`, Backblaze B2,
        /// Cloudflare R2), uploaded in the background after each backup. What the rotation
        /// (`backup.keep`) deletes is deleted there too; enable versioning or object lock on the
        /// bucket to keep deleted backups. Off while `endpoint` is empty.
        backup_remote: BackupRemoteRules = "backup.remote" {
            /// URL of the S3 API, e.g. `https://s3.eu-central-1.amazonaws.com`,
            /// `https://<account>.r2.cloudflarestorage.com` or `http://localhost:9000`
            /// (`MinIO`). Empty: no upload.
            endpoint: String = "endpoint", Setting, vanilla = String::new();
            /// Bucket of the backups.
            bucket: String = "bucket", Setting, vanilla = String::new();
            /// Put in front of every file name in the bucket, e.g. `"survival/"`.
            prefix: String = "prefix", Setting, vanilla = String::new();
            /// Region the requests are signed for (`auto` for Cloudflare R2).
            region: String = "region", Setting, vanilla = "us-east-1".to_owned();
            /// Addresses the bucket as `<endpoint>/<bucket>` (`MinIO` needs it); false uses
            /// `<bucket>.<endpoint host>`.
            path_style: bool = "path-style", Setting, vanilla = true;
            /// Access key id. Empty: the environment variable `AWS_ACCESS_KEY_ID`.
            access_key: String = "access-key", Setting, secret = true, vanilla = String::new();
            /// Secret access key. Empty: the environment variable `AWS_SECRET_ACCESS_KEY`.
            secret_key: String = "secret-key", Setting, secret = true, vanilla = String::new();
        }
        /// Restarts (`/hybrid restart`): a countdown, then the server saves and exits with
        /// `exit-code`, which a process manager (Docker, systemd, a panel) restarts.
        restart: RestartRules = "restart" {
            /// Exit code of a restart; `/stop` exits with 0, so a process manager that restarts
            /// only on failure (`Restart=on-failure`, Docker `on-failure`) restarts after this.
            exit_code: u8 = "exit-code", Setting, range = [0, 255], vanilla = 75;
            /// Times of day (`HH:MM`, local time) of automatic restarts, after `countdown`.
            schedule: Vec<String> = "schedule", Setting, vanilla = Vec::new();
            /// Seconds of the countdown of `/hybrid restart` without seconds and `schedule`.
            countdown: u32 = "countdown", Setting, range = [0, 86_400], vanilla = 60;
            /// Players stay connected (Linux): the server saves and replaces itself with its
            /// program (`<name>.new` next to it first), which takes them over. Else: `exit-code`.
            keep_players: bool = "keep-players", Setting, vanilla = true;
        }
        /// New Hybrid releases: shortly after the start and then once a day the server asks
        /// GitHub for the list of Hybrid releases
        /// (`https://api.github.com/repos/seawye/hybrid/releases`, a plain request with
        /// `Hybrid/<version>` as its User-Agent; nothing else is sent).
        updates: UpdateRules = "updates" {
            /// Say in the console when a newer build of `channel` is out (once per build). Asks
            /// `https://api.github.com/repos/seawye/hybrid/releases` shortly after the start
            /// and then once a day; nothing is sent but the request, with `Hybrid/<version>`
            /// as its User-Agent. Off: no automatic request at all (`/hybrid update` still
            /// asks when it is run).
            check: bool = "check", Setting, vanilla = true;
            /// Which builds the check, `auto-update` and `/hybrid update` offer; each
            /// channel also gets those of the more stable ones. "release": stable releases
            /// only. "beta": also pre-releases (`-beta.N`, `-rc.N`); the default while every
            /// release is a pre-release (it may become "release" once stable releases exist).
            /// "dev": also the development builds of the `dev` branch (unstable, for testing;
            /// every 12 hours), the newest for the same Minecraft version; a release published
            /// after it wins. Going to a more stable channel updates only once one of its
            /// builds is newer than the running one. An unknown channel is "beta", with a
            /// warning.
            channel: UpdateChannel = "channel", Setting, vanilla = UpdateChannel::Beta;
            /// Also download a newer build of `channel` for the same Minecraft version in the
            /// background, verified against the checksums the release publishes, as
            /// `<program>.new` next to the server program: it replaces the program on the next
            /// start or restart (or at once with `/hybrid restart update`); the previous one
            /// is kept as `<program>.old`. Never restarts the server by itself. Needs `check`.
            auto_update: bool = "auto-update", Setting, vanilla = false;
        }
        /// Chunk pregeneration (`/hybrid pregen`).
        pregen: PregenRules = "pregen" {
            /// Chunks one world generates at once for a pregeneration. More finish sooner but
            /// hold more memory; new chunks wait while a tick takes more than 80 % of its time,
            /// so players never lag for it. `auto`: 16 per CPU core, at least 64.
            max_chunks_in_flight: AutoOr<u32> = "max-chunks-in-flight", Performance,
                range = [1, 1024], vanilla = AutoOr::Auto;
            /// Pregenerates the overworld around its spawn while no player is online, up to
            /// `idle-radius`; it pauses as soon as someone joins. Off by default: every
            /// generated chunk takes disk space.
            idle: bool = "idle", Setting, vanilla = false;
            /// Radius in blocks of the circle around the overworld spawn that `idle`
            /// pregenerates.
            idle_radius: u32 = "idle-radius", Setting, range = [16, 30_000_000], vanilla = 3000;
        }
        /// The watchdog that detects a hanging server. The hard limit is `max-tick-time` in
        /// `server.properties`.
        watchdog: WatchdogRules = "watchdog" {
            /// Seconds without a finished tick after which a first warning is logged.
            early_warning_after: DisabledOr<u32> = "early-warning-after", Setting,
                range = [1, 3600], vanilla = DisabledOr::Value(10);
            /// Seconds between further warnings while the server hangs.
            warning_interval: u32 = "warning-interval", Setting, range = [1, 3600], vanilla = 5;
        }
        /// The server log.
        logging: LoggingRules = "logging" {
            /// Also write the console's log lines, without colours, to `logs/latest.log` like
            /// Vanilla; at the start the previous file is compressed to
            /// `logs/<yyyy-MM-dd>-<n>.log.gz`. Plugins that read or share the server log need it.
            file: bool = "file", Setting, restart = true, vanilla = true;
            /// Days the compressed logs `logs/<yyyy-MM-dd>-<n>.log.gz` are kept, counted from the
            /// date in their name; older ones are deleted at the start and whenever a new one is
            /// written. Other files in `logs/` are never touched. `0` keeps all of them.
            keep_days: u32 = "keep-days", Setting, range = [0, 36_500], restart = true,
                vanilla = 0;
        }
        /// Limits against abuse.
        security: SecurityRules = "security" {
            /// Logins accepted into the game per tick. Protects the tick from join floods.
            max_joins_per_tick: u32 = "max-joins-per-tick", Security, range = [1, 1000],
                vanilla = 5;
            /// Packets per second a client may send of each kind (movement, interaction,
            /// inventory, answers to the server's pings, the rest), averaged over
            /// `packet-rate-interval`; a client above it is kicked
            /// (`disconnect.exceeded_packet_rate`). Like Paper's packet limiter (Vanilla: no
            /// limit). Chat, commands, tab completion and plugin messages have tighter limits of
            /// their own; operators are exempt from those, like from Vanilla's chat and command
            /// spam kick, so pasting a build with commands never kicks them.
            max_packet_rate: u32 = "max-packet-rate", Security, range = [20, 65_535],
                restart = true, vanilla = 500;
            /// Seconds `max-packet-rate` is averaged over, so that bursts pass (a lag spike that
            /// delivers many packets at once). Like Paper's packet limiter interval.
            packet_rate_interval: u32 = "packet-rate-interval", Security, range = [1, 60],
                restart = true, vanilla = 7;
            /// Packets of one playing client that may wait for the world (Vanilla: no limit).
            /// A client whose packets fill it is kicked (`disconnect.exceeded_packet_rate`);
            /// the default holds about a minute of a playing client's packets, so lag spikes
            /// of the server never kick. An operator's packets wait instead (the server reads
            /// them slower), so thousands of commands in a burst all run, in order.
            max_inbound_packets: u32 = "max-inbound-packets", Security,
                range = [256, 1_000_000], restart = true, vanilla = 4096;
            /// Connections that have not finished logging in, in total (Vanilla: no limit), so
            /// connections that never finish their login cannot take the room of players. At
            /// most 8 of them per IP address (IPv6: per /64). More wait unread for room (as
            /// many as this limit, 8 per IP address) for up to 10 seconds; the rest are closed
            /// at once.
            max_pending_connections: u32 = "max-pending-connections", Security,
                range = [16, 100_000], restart = true, vanilla = 256;
            /// New connections per IP address (IPv6: per /64) within 10 seconds, server list
            /// pings included (Vanilla: no limit); more are closed at once. Loopback addresses
            /// and a proxy that sends valid forwarding data (`proxy.velocity-secret`) are
            /// exempt. 0 turns the limit off.
            max_new_connections_per_ip: u32 = "max-new-connections-per-ip", Security,
                range = [0, 100_000], restart = true, vanilla = 40;
            /// Bytes per second a client may send, counted after decompression, with bursts of
            /// eight seconds plus one largest packet (Vanilla: no limit). A client above it is
            /// kicked (`disconnect.exceeded_packet_rate`); an operator is read slower instead.
            /// Playing clients send a few KiB per second. 0 turns the limit off.
            max_inbound_bytes_per_second: u32 = "max-inbound-bytes-per-second", Security,
                range = [0, 1_073_741_824], restart = true, vanilla = 1_048_576;
            /// Seconds a client's connection may accept no data the server sends before it is
            /// closed (Vanilla: no limit), so clients that stop reading do not hold sockets and
            /// memory.
            write_timeout: u32 = "write-timeout", Security, range = [5, 3600], restart = true,
                vanilla = 30;
            /// A packet too large to send to a client (an inventory, a chunk or an equipment
            /// update with oversized items another player made) is left out, the client stays
            /// connected; an inventory is then sent slot by slot (see also
            /// `performance.chunks.trim-block-entities`). `false` closes the client's
            /// connection like Vanilla. Chat packets are always left out, like in Vanilla.
            degrade_oversized_packets: bool = "degrade-oversized-packets", Security,
                restart = true, vanilla = false, balanced = true, spigot = true;
            /// Java player names at login may only use letters, digits, `_` and `.` (Paper);
            /// others are refused (`multiplayer.disconnect.invalid_player_data`). Vanilla
            /// accepts every printable ASCII character, which in offline mode or behind
            /// unsigned forwarding lets names look like selectors.
            reasonable_player_names: bool = "reasonable-player-names", Security,
                restart = true, vanilla = false, balanced = true;
            /// While names do not belong to Minecraft accounts (`online-mode=false`, or behind a
            /// proxy with `proxy.online-mode = false`), a player cannot join under the name of
            /// another player who is online, whatever the case: `steve` is refused while `Steve`
            /// plays (`multiplayer.disconnect.name_taken`). Vanilla and Paper let both play, and
            /// commands may then find the wrong one. The same player joining again still replaces
            /// their old connection.
            unique_offline_names: bool = "unique-offline-names", Security,
                restart = true, vanilla = false, balanced = true;
        }
        /// Remote administration: RCON (`enable-rcon`, `rcon.port`, `rcon.password`) and Query
        /// (`enable-query`, `query.port`) of `server.properties`, with the limits of SEC-24.
        admin: AdminRules = "admin" {
            /// Address RCON listens on. Vanilla listens on `server-ip` (all interfaces when
            /// empty); Hybrid listens on the loopback interface unless this is changed.
            /// Empty = `server-ip` like Vanilla.
            rcon_bind: String = "rcon-bind", Security, restart = true,
                vanilla = String::from("127.0.0.1");
            /// Shortest `rcon.password` accepted; with a shorter one RCON stays off (Vanilla
            /// only refuses an empty password).
            rcon_min_password_length: u32 = "rcon-min-password-length", Security,
                range = [1, 1024], restart = true, vanilla = 8;
            /// Failed RCON logins per IP address and minute; after that, connections of the
            /// address are closed at once until the minute is over (Vanilla: no limit).
            rcon_max_failed_logins: u32 = "rcon-max-failed-logins", Security,
                range = [1, 10_000], restart = true, vanilla = 5;
            /// RCON connections open at the same time (Vanilla: no limit).
            rcon_max_connections: u32 = "rcon-max-connections", Security, range = [1, 1024],
                restart = true, vanilla = 16;
            /// Address Query listens on. Vanilla listens on `server-ip`; Hybrid listens on
            /// the loopback interface unless this is changed (set `0.0.0.0` for public server
            /// lists). Empty = `server-ip` like Vanilla.
            query_bind: String = "query-bind", Security, restart = true,
                vanilla = String::from("127.0.0.1");
            /// Query packets answered per IP address and second; more are dropped (Vanilla:
            /// no limit). Keeps the UDP listener from being used for reflection.
            query_max_packets_per_second: u32 = "query-max-packets-per-second", Security,
                range = [1, 10_000], restart = true, vanilla = 20;
            /// Query's full stat lists the server's plugins with their versions (Bukkit's
            /// `query-plugins`). Off: only the server's name and version.
            query_plugins: bool = "query-plugins", Security, vanilla = false, balanced = true;
            /// Path of a Unix socket for panels and automation (newline-delimited JSON:
            /// commands with their feedback, state, save, backups, world export, the console
            /// lines), relative to the server folder. The socket is only open to the server's
            /// user and group. Empty: no socket. Unix only.
            control_socket: String = "control-socket", Security, restart = true,
                vanilla = String::new();
        }
        /// Limits of command parsing and tab completion (SEC-04, SEC-11).
        commands: CommandRules = "commands" {
            /// Longest command line that is parsed (Vanilla: the packet's 32767 characters).
            max_command_length: u32 = "max-command-length", Security, range = [16, 32767],
                vanilla = 32767;
            /// Longest tab completion input; longer requests get no suggestions (Vanilla
            /// accepts 32500 characters).
            max_suggestion_input: u32 = "max-suggestion-input", Security, range = [16, 32500],
                vanilla = 2048;
            /// Suggestions per answer.
            max_suggestions: u32 = "max-suggestions", Security, range = [1, 10000],
                vanilla = 1000;
            /// Characters of a message argument (`say`, `msg`, `kick`).
            max_message_length: u32 = "max-message-length", Security, range = [16, 32767],
                vanilla = 256;
            /// Nesting depth of SNBT in arguments.
            max_nbt_depth: u32 = "max-nbt-depth", Security, range = [1, 512], vanilla = 512;
            /// Nodes of an NBT path.
            max_nbt_path_nodes: u32 = "max-nbt-path-nodes", Security, range = [1, 4096],
                vanilla = 256;
            /// Options inside one entity selector `[...]`.
            max_selector_options: u32 = "max-selector-options", Security, range = [1, 1024],
                vanilla = 64;
            /// Entity selectors inside one message argument.
            max_message_selectors: u32 = "max-message-selectors", Security, range = [0, 256],
                vanilla = 16;
            /// Nested redirects followed while parsing one command.
            max_redirect_depth: u32 = "max-redirect-depth", Security, range = [1, 1024],
                vanilla = 64;
            /// Paper's `/version` (also `/ver` and `/about`): the server's version or that of
            /// a plugin, for everyone with `bukkit.command.version` (all players by default);
            /// Vanilla's version dump moves to `/minecraft:version`. Off, `/version` is
            /// Vanilla's command for operators. `/plugins` is always there.
            bukkit_commands: bool = "bukkit-commands", Setting, restart = true,
                vanilla = false, balanced = true, spigot = true;
            /// Commands refused for a broken signature count toward
            /// `command-spam-threshold-seconds` like any other command (Vanilla counts only
            /// the commands that pass the signature check).
            count_refused_commands: bool = "count-refused-commands", Security, restart = true,
                vanilla = false, balanced = true, spigot = true;
            /// Written books fill in the `nbt`, `score` and `selector` parts of their pages for
            /// every player who opens them, like Vanilla. Off, only players with permission
            /// level 2 or more get them filled in; for others the pages stay as written.
            book_resolution_for_everyone: bool = "book-resolution-for-everyone", Security,
                restart = true, vanilla = true, balanced = false;
            /// A command that does not parse gets a single error message: the error and, on
            /// a second line, where it is in the command (Paper). Vanilla sends them as two
            /// messages.
            joined_parse_error: bool = "joined-parse-error", Setting, restart = true,
                vanilla = false, balanced = true;
            /// Bytes the target of `data modify` (an entity, a block or a command storage) may
            /// hold after a change that adds large values; a change beyond it is refused, so
            /// copying data into itself cannot double it again and again. 0 = no limit
            /// (Vanilla).
            max_data_bytes: u32 = "max-data-bytes", Limit, range = [0, 1_073_741_824],
                restart = true, vanilla = 0, balanced = 8_388_608, spigot = 8_388_608;
            /// Commands nobody may run: players, operators, command blocks, functions and the
            /// console. They are left out of the command tree players get, so they are not
            /// suggested either. An entry is a command (`"stop"`, also `minecraft:stop`) or a
            /// command with subcommands (`"hybrid pregen"`, also `/soul pregen`). Only the
            /// `admin` source of the control socket (`admin.control-socket`) runs them.
            blocked: Vec<String> = "blocked", Setting, restart = true, vanilla = Vec::new();
        }
        /// Survival: time and weather.
        survival: SurvivalRules = "performance.survival" {
            /// Ticks between the game time packets every player gets (Vanilla: every second).
            /// Clients run the clocks themselves in between; a longer interval saves traffic
            /// with many players, the game time on the client may then lag behind a little.
            time_sync_interval: u32 = "time-sync-interval", Performance, range = [1, 1200],
                vanilla = 20, balanced = 60, performance = 60;
        }
        /// Redstone.
        redstone: RedstoneRules = "performance.redstone" {
            /// The redstone wire implementation. "vanilla" (every profile's default) is
            /// tick-exact. "alternate-current" follows Alternate Current (by Space Walker, MIT):
            /// a change computes the power of the whole connected wire network in one pass and
            /// then updates every block around the changed wires once, instead of Vanilla's
            /// recursive updates with thousands of redundant ones, which makes large dust
            /// networks several times cheaper. Final wire powers are the same as Vanilla's, but
            /// the order of the neighbour and shape updates differs: it follows the direction
            /// power flows in (front, back, right, left, down, up of each wire, wires nearest
            /// the change first) instead of Vanilla's location-dependent hash order, and wires
            /// powered only by blocks update north first. Contraptions that depend on Vanilla's
            /// update order then behave differently: piston doors (such as a 2x2 door driven by
            /// quasi-connectivity) can end in another state, comparator circuits can keep
            /// another output, and pistons and observers racing for the same update fire in
            /// another order, pushing other blocks. Use it only where no such builds exist.
            implementation: RedstoneImplementation = "implementation", Performance,
                restart = true, vanilla = RedstoneImplementation::Vanilla;
        }
        /// Development and test helpers. Never needed on a production server.
        debug: DebugRules = "debug" {
            /// In-process fake players (`TestBot`, `TestBot2`, ...) that join over virtual
            /// connections, walk in a circle around the spawn and sneak now and then, so a
            /// single tester sees other players. Virtual connections need no authentication,
            /// so keep this at 0 outside test servers.
            test_bots: u8 = "test-bots", Setting, range = [0, 16], restart = true, vanilla = 0;
            /// Records the players' sessions in every dimension for `cargo xtask parity
            /// replay`, which plays them again in Vanilla and Hybrid and compares both tick
            /// by tick. When the first player joins, every dimension is saved and its chunks are
            /// copied (each dimension's tick waits for its copy); then every tick the players'
            /// serverbound play packets and their changes of dimension are written, until the
            /// last player has left. Chat,
            /// commands other than the game commands of game masters, signs, books and plugin
            /// messages are left out, and players get anonymous ids instead of their names,
            /// addresses and UUIDs. Where a command of the console, RCON or the server, an own
            /// or plugin command or a plugin may have changed the world or a player, the
            /// recording notes it and writes a checkpoint right after it, and the replay
            /// compares up to there and again from that checkpoint. `/hybrid session` exists only while this is on;
            /// `/hybrid session mark [<note>]` marks the running session for checking;
            /// `meta.json` also counts
            /// what the players did (activity score), so busy sessions can be picked first.
            session_recording: bool = "session-recording", Setting, restart = true,
                vanilla = false;
            /// Folder of the session recordings, relative to the server folder: one folder per
            /// session (`<start time>/` with `world/` (the overworld), `dimensions/` (the
            /// others), `meta.json`, `packets.jsonl`).
            session_recording_dir: String = "session-recording-dir", Setting, restart = true,
                vanilla = "recordings".to_owned();
            /// Minutes between two checkpoints of a running session recording: the
            /// chunks around the recorded players with their entities, and the players' state,
            /// written as Anvil into `checkpoints/<tick>/` in the background, so the replay can
            /// start a segment from each checkpoint. 0 turns them off.
            session_checkpoint_minutes: u32 = "session-checkpoint-minutes", Setting, range = [0, 1440],
                restart = true, vanilla = 10;
            /// Longest session recording in minutes: a session that reaches it ends, and a
            /// new one starts at once with a fresh copy of the dimensions, so a server whose
            /// players stay online for days still writes bounded recordings that can be
            /// replayed and uploaded one by one. 0: a session runs until the last player left.
            session_max_minutes: u32 = "session-max-minutes", Setting, range = [0, 10080],
                restart = true, vanilla = 0;
        }
        /// Outgoing packets. The compression threshold stays `network-compression-threshold` in
        /// `server.properties`.
        network: NetworkRules = "network" {
            /// zlib level of compressed packets: 1 (fastest) to 9 (smallest) as in zlib, 10 to
            /// 12 smaller still but many times slower (a chunk packet takes about 15 times as
            /// long at 10 as at 4). "auto": level 4; while a player's connection is slower than
            /// what is sent (a slow upload), its chunk packets get the smallest of the levels 6,
            /// 9 and 10 that still compresses at least four times as fast as the connection
            /// carries the data, measured per connection: 4 to 10 % fewer bytes, and the CPU
            /// never holds the connection up. On weak hardware (`performance.hardware`) level 2
            /// instead of 4. With a single network thread always that level. A
            /// chunk packet compressed at a slower level is kept and serves every player.
            compression_level: AutoOr<u8> = "compression-level", Performance, range = [1, 12],
                restart = true, vanilla = AutoOr::Auto;
        }
        /// Player info forwarding from a proxy in front of the server: Velocity "modern"
        /// forwarding (also used by `hybrid-proxy`) or `BungeeCord` "legacy" forwarding.
        proxy: ProxyRules = "proxy" {
            /// Shared secret of modern forwarding (the proxy's `forwarding.secret`). Empty turns
            /// forwarding off. With a secret, players' identities and addresses come from the
            /// proxy, signed with it; `online-mode` then only applies to direct connections.
            velocity_secret: String = "velocity-secret", Setting, restart = true, secret = true,
                vanilla = String::new();
            /// `BungeeCord` forwarding (Spigot's `settings.bungeecord`), for `BungeeCord`,
            /// Waterfall and Velocity with `player-info-forwarding-mode = "legacy"` or
            /// `"bungeeguard"`: players' addresses, UUIDs and skins come from the proxy in the
            /// handshake, and `online-mode` only applies to direct connections. The data is not
            /// signed: without `bungeeguard-tokens`, anyone who reaches the server's port can
            /// join as any player, so let only the proxy reach it (firewall). Prefer
            /// `velocity-secret` where the proxy supports it.
            bungeecord: bool = "bungeecord", Setting, restart = true, vanilla = false;
            /// With `bungeecord`, the tokens of the `BungeeGuard` proxy plugin (or Velocity's
            /// `bungeeguard` mode, whose token is its forwarding secret) the proxy must present;
            /// a login without one of them is refused. Empty: no check. Like the `BungeeGuard`
            /// backend plugin, which is not needed on Hybrid.
            bungeeguard_tokens: Vec<String> = "bungeeguard-tokens", Setting, restart = true,
                secret = true, vanilla = Vec::new();
            /// Addresses or networks (`"10.0.0.0/8"`) of proxies and NAT gateways: exempt from
            /// the per-address connection limits. With `bungeecord`, forwarded data is then
            /// only taken from them (with `velocity-secret` also set: from them or with a token).
            trusted_proxies: Vec<String> = "trusted-proxies", Setting, restart = true,
                vanilla = Vec::new();
            /// Whether the proxy checks its players' accounts (its own `online-mode`), like
            /// Paper's `proxies.velocity.online-mode`. With forwarding on, names in commands
            /// such as `/ban` and `/whitelist add` then stand for Minecraft accounts, also with
            /// `online-mode=false` on this server. Off, for a proxy in offline mode: for the
            /// offline-mode UUID of the name.
            online_mode: bool = "online-mode", Setting, restart = true, vanilla = true;
            /// With forwarding on, also accept players who connect directly instead of through
            /// the proxy. They are authenticated with the session server only in `online-mode`;
            /// with `online-mode=false` a direct player can join under any name (a warning is
            /// logged at startup). Off: they are refused.
            allow_direct_connections: bool = "allow-direct-connections", Setting, restart = true,
                vanilla = false;
        }
        /// Clients of older Minecraft versions (`hybrid-multiversion`): their packets are
        /// translated to the server's version and back, like with ViaVersion. The blocks
        /// their version lacks show as similar ones; `multiversion-blocks.toml` next to this
        /// file changes that choice for single blocks, and `multiversion-resource-packs.toml`
        /// sends single versions their own resource pack.
        multiversion: MultiversionRules = "multiversion" {
            /// Older versions whose clients may join: `"all"` (every version this build
            /// translates, currently 1.20 to 26.4), `"none"`, or a comma-separated list of
            /// releases such as `"1.21.4, 26.2"` (a release accepts every release of its
            /// protocol). Clients of the server's own version are not translated and pay
            /// nothing.
            versions: String = "versions", Setting, restart = true,
                vanilla = String::from("all");
        }
        /// Native plugins in `plugins/`: packages with a `plugin.toml` and a library built
        /// against the plugin API. Plugins are trusted code with the server's rights.
        plugins: PluginRules = "plugins" {
            /// Load the plugins in `plugins/`.
            enabled: bool = "enabled", Setting, restart = true, vanilla = true;
            /// A crash inside a plugin's code (a fatal signal or a watchdog kill) is recorded in
            /// `plugins/.crashed`. The server always starts again and loads the plugin again;
            /// only when it crashed the server at the last two runs in a row within ten minutes
            /// (a crash loop) one start goes without it, shown red in `/plugins`. `true` starts
            /// without a plugin after its first crash instead, until its library changes or
            /// `plugins/.crashed` is deleted.
            skip_crashed: bool = "skip-crashed", Setting, restart = true, vanilla = false;
            /// Development: the console command `hybrid plugin reload <id>` loads a new
            /// build of a plugin at runtime and moves its state. Old builds stay in memory.
            /// Not for production servers.
            development: bool = "development", Setting, restart = true, vanilla = false;
            /// Pinned SHA-256 hashes of plugin libraries, `id=hex,id=hex`. Empty: every plugin
            /// package loads. Set: only listed plugins load, each only with its pinned hash
            /// (also at a development reload); others are refused and named in the log.
            pins: String = "pins", Security, restart = true, vanilla = String::new();
            /// Plugins the server must not run without, for example your land protection:
            /// `required = ["WorldGuard", "my-wasm-plugin"]`. Native, WebAssembly and Java
            /// plugins alike, by the name `/plugins` shows (or the id), whatever the case. While
            /// one of them is not running (it did not load, crashed or was disabled, or no
            /// plugin has the name), only operators can join, and the console says which one and
            /// why. Players who are online stay. Empty: the server runs without a plugin that
            /// failed, and everyone can join.
            required: Vec<String> = "required", Security, restart = true, vanilla = Vec::new();
            /// Which build loads the plugins. The Linux release downloads and the Docker image
            /// run a static build, which cannot load libraries; it starts `hybrid-gnu` (built
            /// from the same commit against glibc) next to it in its place: `"auto"` when
            /// `plugins/` holds plugins (packages, Paper/Spigot jars or WebAssembly plugins),
            /// `"gnu"` always, `"static"` never (plugins are then not loaded). The archives and
            /// the image ship `hybrid-gnu`; the single Linux program downloads it from its own
            /// release. If it cannot be had, the server does not start. Other builds load
            /// plugins themselves and ignore this.
            runtime: PluginRuntime = "runtime", Setting, restart = true,
                vanilla = PluginRuntime::Auto;
        }
        /// Paper and Spigot plugins (`plugins/*.jar` with a `plugin.yml` or
        /// `paper-plugin.yml`). They run on the Open Bukkit Layer, a native plugin
        /// that hosts a Java virtual machine; without such jars nothing of it exists.
        openbukkit: OpenBukkitRules = "plugins.openbukkit" {
            /// When `plugins/` holds Paper or Spigot plugins and the layer is not installed,
            /// download the layer release made for this Hybrid version into
            /// `plugins/openbukkit/` and, without a runtime of the Java release the layer needs or
            /// newer, Eclipse Temurin of the newest Java release into `plugins/openbukkit/runtime/`
            /// (both checked by SHA-256); a
            /// runtime there that is older than that is replaced. Off (offline servers): the log
            /// says what to download and where to put it.
            auto_setup: bool = "auto-setup", Setting, restart = true, vanilla = true;
            /// When the installed layer (`plugins/openbukkit/`) is older than the release made for
            /// this Hybrid version, replace it at startup with that release (checked by
            /// SHA-256; the Java runtime and the layer's `config.toml` stay). Off for a layer you
            /// installed or built yourself: it is then never replaced. Downloads also need
            /// `auto-setup`.
            auto_update: bool = "auto-update", Setting, restart = true, vanilla = true;
            /// Allowed Paper and Spigot plugin jars by SHA-256, comma-separated (`hex` or
            /// `name=hex`). Empty: every Bukkit jar in `plugins/` loads, and the first one
            /// makes the server install and start the layer with its Java runtime. Set: the
            /// layer only starts when every Bukkit jar in `plugins/` has a listed hash;
            /// otherwise the log names each jar with its hash and no Java runtime starts.
            pins: String = "pins", Security, restart = true, vanilla = String::new();
        }
        /// WebAssembly plugins (`plugins/wasm/*.wasm`). They run on the WebAssembly plugin
        /// layer, a native plugin in `plugins/wasm/`; without such files nothing of it exists.
        wasm: WasmRules = "plugins.wasm" {
            /// When `plugins/wasm/` holds WebAssembly plugins and the layer is not installed,
            /// download the layer release made for this Hybrid version into `plugins/wasm/`
            /// (checked by SHA-256). Off (offline servers): the log says what to download and
            /// where to put it.
            auto_setup: bool = "auto-setup", Setting, restart = true, vanilla = true;
            /// When the installed layer (`plugins/wasm/`) is older than the release made for this
            /// Hybrid version, replace it at startup with that release (checked by SHA-256;
            /// the plugins, `permissions.toml` and the plugins' folders stay). Off for a layer you
            /// installed or built yourself: it is then never replaced. Downloads also need
            /// `auto-setup`.
            auto_update: bool = "auto-update", Setting, restart = true, vanilla = true;
        }
        /// Bedrock Edition players (`hybrid-bedrock`): a RakNet listener on UDP that
        /// translates Bedrock clients into virtual connections. The address is `server-ip`.
        bedrock: BedrockRules = "bedrock" {
            /// Accept Bedrock players.
            enabled: bool = "enabled", Setting, restart = true, vanilla = false;
            /// UDP and TCP port (Bedrock 1.26.60 and newer join over NetherNet: UDP, after a
            /// short handshake over TCP). May be the Java port (`server-port`): the Java listener
            /// then hands the handshake on. Bedrock's default is 19132.
            port: u16 = "port", Setting, range = [1, 65535], restart = true, vanilla = 19132;
            /// Require an Xbox Live login. Off accepts any identity a client claims: only for
            /// tests on closed networks.
            online_mode: bool = "online-mode", Security, restart = true, vanilla = true;
            /// Oldest Bedrock network protocol that may join. 0 accepts every Bedrock version
            /// this build supports (listed at startup); e.g. 2225 admits only Bedrock 1.26.60
            /// and newer.
            min_protocol: u32 = "min-protocol", Setting, range = [0, 100_000], restart = true,
                vanilla = 0;
            /// Prefix of Bedrock players' Java names, so they never collide with Java accounts.
            /// Bedrock players get the UUID `00000000-0000-0000-xxxx-xxxxxxxxxxxx` of their XUID
            /// (like Floodgate); whitelist and operators use that UUID.
            name_prefix: String = "name-prefix", Setting, restart = true,
                vanilla = String::from(".");
            /// Bedrock connections per IP address.
            max_connections_per_ip: u32 = "max-connections-per-ip", Security,
                range = [1, 1000], restart = true, vanilla = 8;
            /// Packets per second a Bedrock client may send before it is kicked.
            max_packets_per_second: u32 = "max-packets-per-second", Security,
                range = [50, 100_000], restart = true, vanilla = 1000;
            /// Largest chunk radius granted to Bedrock clients.
            max_view_distance: u8 = "max-view-distance", Performance, range = [2, 32],
                restart = true, vanilla = 12;
            /// Translated chunk sections kept for all Bedrock players (each section is
            /// translated once for every viewer). About 4 KiB each.
            chunk_cache_sections: u32 = "chunk-cache-sections", Performance,
                range = [0, 1_048_576], restart = true, vanilla = 16_384;
            /// Threads of the Bedrock frontend.
            threads: u16 = "threads", Performance, range = [1, 64], restart = true, vanilla = 2;
            /// Where Bedrock players see the attack cooldown that Java shows at the crosshair:
            /// `"actionbar"` above the hotbar (action bar texts of the server take precedence),
            /// `"title"` as a title above the crosshair (it replaces the server's titles while
            /// it shows), `"off"` not at all.
            attack_indicator: AttackIndicator = "attack-indicator", Setting, restart = true,
                vanilla = AttackIndicator::ActionBar;
            /// Show the server to consoles (Xbox, `PlayStation`, Switch) and other Bedrock clients
            /// on the same network under "Friends → LAN Games": answer NetherNet LAN discovery
            /// on `lan-discovery-bind` and accept joins from that list. An Xbox Live login is
            /// verified as usual; joins through the list from private addresses (RFC 1918, IPv6
            /// unique local and link-local) may come without one even with `online-mode`:
            /// such players, and those whose connection offer names no identity, get the offline
            /// UUID of their name instead of their XUID's (whitelist and bans still apply). Anyone on the network can claim any name that way: never
            /// forward the discovery port from the internet. Broadcasts do not cross Docker's
            /// default bridge network: give the container its own address (macvlan) or the host
            /// network. Off: the port is not bound.
            lan_discovery: bool = "lan-discovery", Security, restart = true, vanilla = false;
            /// Address and port of LAN discovery (`address:port`, or an address for port 7551).
            /// Clients ask on port 7551 by broadcast, which a socket bound to one address does
            /// not receive on Linux: several servers on one host need their own network
            /// namespace each (Docker macvlan).
            lan_discovery_bind: String = "lan-discovery-bind", Setting, restart = true,
                vanilla = String::from("0.0.0.0:7551");
        }
        /// Play with friends without port forwarding (`/hybrid tunnel`): the server connects
        /// outward to a relay, and players join the address the relay gives it. Off costs
        /// nothing. The server keeps its tunnel key in `tunnel.key`; the name stays the same
        /// as long as the key does. With the tunnel on, the server does not sleep
        /// (`performance.sleep`).
        tunnel: TunnelRules = "tunnel" {
            /// Connect to the relay (`/hybrid tunnel on|off`).
            enabled: bool = "enabled", Setting, vanilla = false;
            /// The relay's tunnel port (`host:port`); the default is the public relay of the
            /// Hybrid project.
            relay: String = "relay", Setting,
                vanilla = String::from("tunnel.hybrid.local:25580");
            /// Own tunnel name (`/hybrid tunnel name <name>`): players join
            /// `<name>.<relay domain>`. Empty = the name the relay derives from the key.
            name: String = "name", Setting, vanilla = String::new();
            /// SHA-256 fingerprint of the relay's certificate (hex), for a relay with a
            /// self-signed certificate. Empty = the certificate must be publicly trusted.
            relay_fingerprint: String = "relay-fingerprint", Security, vanilla = String::new();
            /// When the relay host stands for several relays, the server takes the fastest one
            /// with room and moves to the next when it fails. The id of one relay here keeps
            /// it on that relay. Empty = the best relay.
            relay_pin: String = "relay-pin", Setting, vanilla = String::new();
        }
        /// Chat. Spam thresholds are `chat-spam-threshold-seconds` and
        /// `command-spam-threshold-seconds` in `server.properties`.
        chat: ChatRules = "chat" {
            /// Signed messages a player may have received without acknowledging them before it
            /// is kicked (`too_many_pending_chats`).
            max_pending_messages: u32 = "max-pending-messages", Security,
                range = [64, 65536], vanilla = 4096;
        }
    }
}

#[cfg(test)]
mod tests;
