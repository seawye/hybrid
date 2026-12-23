//! The rules of one world ([`WorldRules`]).

use crate::rule::{
    AntiXrayMode, ColdChunks, DisabledOr, FullRingShape, GeneratorEngine, VanillaOr,
};
use crate::rules;

use super::defaults::{anti_xray_hidden_blocks, anti_xray_replacement_blocks};

rules! {
    /// Rules of one world. Overridable per world in `[worlds."<dimension>"]`.
    pub struct WorldRules {
        /// Deterministic Vanilla mechanics that are commonly called exploits (decision D1).
        /// `true` keeps Vanilla's behaviour.
        exploits: ExploitRules = "exploits" {
            /// TNT can be duplicated with pistons and slime or honey blocks.
            tnt_duplication: bool = "tnt-duplication", Exploit, vanilla = true, balanced = false;
            /// Carpets can be duplicated with pistons.
            carpet_duplication: bool = "carpet-duplication", Exploit,
                vanilla = true, balanced = false;
            /// Rails can be duplicated with pistons.
            rail_duplication: bool = "rail-duplication", Exploit, vanilla = true, balanced = false;
            /// Pistons without a head can be created.
            headless_pistons: bool = "headless-pistons", Exploit, vanilla = true, balanced = false;
            /// Bedrock and end portal frames can be broken with pistons and explosions.
            break_unbreakable_blocks: bool = "break-unbreakable-blocks", Exploit,
                vanilla = true, balanced = false;
            /// Falling blocks can be duplicated through end portals.
            gravity_block_duplication: bool = "gravity-block-duplication", Exploit,
                vanilla = true, balanced = false;
            /// String can be duplicated with tripwire mechanics.
            string_duplication: bool = "string-duplication", Exploit,
                vanilla = true, balanced = false;
            /// End crystals can be made invulnerable.
            invulnerable_end_crystals: bool = "invulnerable-end-crystals", Exploit,
                vanilla = true, balanced = false;
        }
        /// Limits of what players write into books and signs, so that items stay small enough
        /// to be sent to other players. 0 keeps Vanilla's limits (100 pages of 1024
        /// characters, 384 characters per sign line).
        writing: WritingRules = "writing" {
            /// Most bytes (UTF-8) of one page a player saves in a writable book; a longer page
            /// refuses the whole edit.
            book_page_max_bytes: u32 = "book-page-max-bytes", Security,
                range = [0, 1_048_576], vanilla = 0, balanced = 2560, spigot = 2560;
            /// Most bytes (UTF-8) of all pages of a book a player saves or signs; more refuses
            /// the edit.
            book_max_bytes: u32 = "book-max-bytes", Security, range = [0, 16_777_216],
                vanilla = 0, balanced = 102_400, spigot = 102_400;
            /// Most characters of one sign line a player writes; longer lines are cut.
            sign_line_max_length: u32 = "sign-line-max-length", Security, range = [0, 384],
                vanilla = 0, balanced = 80, spigot = 80;
        }
        /// Structure searches of maps and dolphins, like Paper's treasure map switches.
        structure_searches: StructureSearchRules = "performance.structure-searches" {
            /// Exploration maps of loot tables and cartographers search their structure; `false`
            /// skips the search and the maps stay as when no structure is found.
            treasure_maps: bool = "treasure-maps", Setting, vanilla = true;
            /// Cartographer maps may lead to structures other maps already lead to, so the
            /// search ends at the nearest one instead of searching on (Paper's
            /// `find-already-discovered.villager-trade`).
            trade_maps_find_discovered: bool = "trade-maps-find-discovered", Performance,
                vanilla = false;
            /// The same for maps of loot tables; "vanilla" follows the table's
            /// `skip_existing_chunks` (Paper's `find-already-discovered.loot-tables`).
            loot_maps_find_discovered: VanillaOr<bool> = "loot-maps-find-discovered",
                Performance, vanilla = VanillaOr::Vanilla;
            /// Dolphins fed with fish search the nearest treasure structure; `false` skips it.
            dolphin_treasure: bool = "dolphin-treasure-search", Setting, vanilla = true;
            /// The searches run beside the world tick, which they can otherwise stop for a
            /// moment. Deviation: a container whose loot has a map opens, or gives items to a
            /// hopper, once the search is done, and a fed dolphin sets off then. The structures
            /// found are Vanilla's. `false` searches in the tick like Vanilla.
            in_background: bool = "in-background", Performance, vanilla = false,
                balanced = true, spigot = true;
        }
        /// View and simulation distance of this world.
        distances: DistanceRules = "performance.distances" {
            /// View distance in chunks; "vanilla" uses `view-distance` of server.properties.
            view_distance: VanillaOr<u8> = "view-distance", Performance, range = [2, 32],
                vanilla = VanillaOr::Vanilla;
            /// Simulation distance in chunks; "vanilla" (every profile) uses
            /// `simulation-distance` of server.properties. Deviation with a lower value: fewer
            /// chunks tick per player, and farms, redstone and chunk loaders outside the
            /// distance stand still while no player is near them.
            simulation_distance: VanillaOr<u8> = "simulation-distance", Performance,
                range = [2, 32], vanilla = VanillaOr::Vanilla;
        }
        /// Entity tracking: how far away players see entities. Ranges are in blocks and still
        /// capped by the view distance. "vanilla" uses the entity type's own range scaled by
        /// `entity-broadcast-range-percentage`. Entity types are grouped by their mob category:
        /// `monster`, the animal categories (creatures, ambient and water mobs) and `misc`.
        tracking: TrackingRules = "performance.entity-tracking" {
            /// Tracking range of players.
            player_range: VanillaOr<u16> = "player-range", Performance, range = [8, 512],
                restart = true, vanilla = VanillaOr::Vanilla, balanced = VanillaOr::Value(128),
                spigot = VanillaOr::Value(128), performance = VanillaOr::Value(128);
            /// Tracking range of animals, ambient and water mobs.
            animal_range: VanillaOr<u16> = "animal-range", Performance, range = [8, 512],
                restart = true, vanilla = VanillaOr::Vanilla, balanced = VanillaOr::Value(96),
                spigot = VanillaOr::Value(96), performance = VanillaOr::Value(80);
            /// Tracking range of monsters.
            monster_range: VanillaOr<u16> = "monster-range", Performance, range = [8, 512],
                restart = true, vanilla = VanillaOr::Vanilla, balanced = VanillaOr::Value(96),
                spigot = VanillaOr::Value(96), performance = VanillaOr::Value(96);
            /// Tracking range of everything else (items, projectiles, vehicles, decorations).
            misc_range: VanillaOr<u16> = "misc-range", Performance, range = [8, 512],
                restart = true, vanilla = VanillaOr::Vanilla, balanced = VanillaOr::Value(96),
                spigot = VanillaOr::Value(96), performance = VanillaOr::Value(64);
            /// Overload protection: while world ticks take longer than this many milliseconds
            /// on average over a second (each tick counted at most twice this value, so single
            /// slow ticks change nothing), movement updates of tracked entities (position,
            /// rotation, head) are sent less often, up to `overload-max-interval-scale` times
            /// their Vanilla interval, and back at the Vanilla rate once ticks are fast again.
            /// Spawns, removals and entity data are never delayed. "disabled" keeps Vanilla's
            /// intervals: an overloaded server then slows down like Vanilla.
            overload_tick_millis: DisabledOr<u32> = "overload-tick-millis", Performance,
                range = [1, 1000], vanilla = DisabledOr::Disabled,
                balanced = DisabledOr::Value(45), performance = DisabledOr::Value(45);
            /// Largest factor on the movement update interval under overload.
            overload_max_interval_scale: u32 = "overload-max-interval-scale", Performance,
                range = [1, 20], vanilla = 4;
            /// Every move of a player also checks again which players see it, like Vanilla's
            /// `ChunkMap.move`: a player standing still sees another one that walks up to it or
            /// joins next to it at once. Off, this is checked when the moving player enters
            /// another chunk section, or at the standing player's own next move (a client sends
            /// one at least every second). Deviation: a player may appear to or vanish for
            /// one standing still up to a second later. Saves a check per pair of nearby
            /// players and move, which grows with players squared in a crowd.
            move_rechecks_viewers: bool = "move-rechecks-viewers", Performance, vanilla = true,
                balanced = false, spigot = false;
        }
        /// Crowd mode: thousands of players in one place. Players far from a viewer are
        /// updated less often, each player sees only the nearest players and the locator bar
        /// updates less often, so the work and traffic of a crowd grow with players × the
        /// visible ones instead of players². Off in every profile but `crowd` (the balanced and
        /// performance profiles only space the locator bar updates); while off it costs
        /// nothing.
        crowd: CrowdRules = "performance.crowd" {
            /// Players farther than this many blocks (horizontally) from a viewer are in its
            /// far tier: their movement, rotation and head reach that viewer every
            /// `far-interval` ticks instead of with every Vanilla update. Coming nearer, the
            /// viewer gets their exact position at once. Deviation: far players move less
            /// smoothly (the client interpolates between the updates). "disabled" sends every
            /// player's movement to everyone at Vanilla's rate.
            near_radius: DisabledOr<u16> = "near-radius", Performance, range = [8, 512],
                restart = true, vanilla = DisabledOr::Disabled,
                crowd = DisabledOr::Value(24);
            /// Ticks between two movement updates of a far player (`near-radius`).
            far_interval: u8 = "far-interval", Performance, range = [2, 64], restart = true,
                vanilla = 8;
            /// Players each player sees at most: only the nearest ones are spawned for it
            /// (with some slack, so the set does not change at every step); the others stay in
            /// the tab list and on the locator bar. Deviation: players beyond the limit are
            /// invisible. Bounds the traffic of a crowd to players × this value. "disabled"
            /// shows every player within the tracking range.
            max_visible_players: DisabledOr<u32> = "max-visible-players", Performance,
                range = [8, 100_000], restart = true, vanilla = DisabledOr::Disabled,
                crowd = DisabledOr::Value(256);
            /// Ticks between two position updates of a player on the locator bar (changes of
            /// visibility, team colour and view still apply at once). Deviation: with more than
            /// 1, the locator bar follows moving players with a delay of up to this many ticks.
            /// The locator bar of every player follows every other player of the world, so its
            /// work grows with players²; the balanced and performance profiles update a player's
            /// dot every 5 ticks (a quarter of a second).
            waypoint_interval: u8 = "waypoint-interval", Performance, range = [1, 100],
                vanilla = 1, balanced = 5, crowd = 10;
        }
        /// Server-side checks of player movement (Vanilla's `ServerGamePacketListenerImpl`).
        movement: MovementRules = "movement" {
            /// The "moved too quickly" check counts the moves a client sent in real time.
            /// Vanilla allows one move's distance per move packet handled since the last tick,
            /// but counts a batch of more than 5 as a single packet: on a lagging server, or
            /// behind a link that delivers packets in bursts, a player flying fast is teleported
            /// back. Deviation: up to 20 packets of a batch count as long as the client sent no
            /// more moves than 20 per second of real time (with a burst of up to 20); a client
            /// that sends more is still counted like Vanilla.
            too_fast_lag_compensation: bool = "too-fast-lag-compensation", Fix,
                vanilla = false, balanced = true, spigot = true;
            /// Players (names or UUIDs) the "moved too quickly" and "vehicle moved too
            /// quickly" checks skip, like Vanilla skips them for the owner of a singleplayer
            /// world: a player on a slow computer hosting a server for themselves is not
            /// teleported back. Names match regardless of case; the environment variable takes
            /// a comma-separated list. Example: `too-fast-exempt = ["Alex",
            /// "0f6d4b52-3b1e-4c7a-9a52-3d8c1e5f7a21"]`. Empty checks every player.
            too_fast_exempt: Vec<String> = "too-fast-exempt", Gameplay, vanilla = Vec::new();
            /// Players whose movement does not match the server's collision result ("moved
            /// wrongly") or that move into a block are teleported back, like Vanilla's
            /// `handleMovePlayer`. Off accepts every move that passes the other checks.
            wrong_movement_check: bool = "wrong-movement-check", Security, vanilla = true;
            /// Players that try to move into a chunk the server has not sent them yet (still
            /// loading or generating) are held where they are (teleported back) until it is
            /// there, so a fast flight (elytra, riptide) or a client that stopped waiting for
            /// its terrain never falls through the missing ground into the void or ends up
            /// inside the terrain once it arrives. A vehicle the player steers is held in the same
            /// way. Spectators are not held. Off in the `vanilla`
            /// profile: Vanilla accepts such moves, and its client glides on
            /// through chunks it does not have.
            unsent_chunk_check: bool = "unsent-chunk-check", Fix,
                vanilla = false, balanced = false, spigot = false;
            /// A player who gets off a vehicle with the sneak key stands up and lets go of the
            /// key, like Paper (`setShiftKeyDown(false)` after `stopRiding`): no crouching pose
            /// until the key is pressed again. Off keeps the key down like Vanilla, so the
            /// player crouches right after getting off.
            dismount_releases_sneak: bool = "dismount-releases-sneak", Gameplay,
                vanilla = false, balanced = true, spigot = true;
        }
        /// Hunger of the players of this world.
        hunger: HungerRules = "hunger" {
            /// Invulnerable players (creative mode) spend saturation and food when they heal
            /// naturally, like in Vanilla. Off, they heal without exhaustion like on Paper and
            /// Spigot, which add no exhaustion for invulnerable players (and fire no
            /// `EntityExhaustionEvent` for it). Players that can take damage always spend it.
            invulnerable_heal_exhaustion: bool = "invulnerable-heal-exhaustion", Gameplay,
                vanilla = true, balanced = false, spigot = false;
        }
        /// What portals do for the players of this world.
        portals: PortalRules = "portals" {
            /// A command of the `hybrid-proxy` in front of the server (`world`, `lobby`,
            /// `server <name>`; without the slash). Set, a player who goes through a nether
            /// portal, End portal or End gateway of this world does not travel: the proxy runs
            /// the command for the player as if they had typed it, when its
            /// `server-commands` allows it. Players are only sent again after they left the
            /// portal, like Vanilla's portal cooldown. Without such a proxy nothing happens.
            /// Empty: portals work like in Vanilla.
            proxy_command: String = "proxy-command", Setting, vanilla = String::new();
        }
        /// World generation: the generator a world is created with. The choice is stored in
        /// the world (`level.dat`) when it is created and wins on every later start, so a
        /// changed value or profile never switches an existing world unless `switch` is on.
        generation: GenerationRules = "generation" {
            /// A named plugin generator for this world: `plugin:<name>[:<id>]` (registered by a
            /// native plugin) or `bukkit:<Plugin>[:<id>]` (a Bukkit plugin's
            /// `getDefaultWorldGenerator`, like `worlds.<name>.generator` of bukkit.yml); the
            /// id is passed to the plugin. Empty: the server's generator (`level-type`, an
            /// extra world's `generator`). A world whose plugin generator is missing does not
            /// start; it is never generated with another generator.
            generator: String = "generator", Setting, restart = true, vanilla = String::new();
            /// How the built-in generator computes new chunks: "exact" is Vanilla's terrain
            /// bit for bit (the only engine so far).
            engine: GeneratorEngine = "engine", Performance, restart = true,
                vanilla = GeneratorEngine::Exact;
            /// Lets an existing world take a changed `generator` or `engine`: new chunks come
            /// from the new one, and the terrain does not fit at the border to the chunks
            /// generated before (steps, cut caves). Off keeps what the world was created with
            /// and logs the difference.
            switch: bool = "switch", Setting, restart = true, vanilla = false;
            /// A secret seed for the features (ores, trees, lakes, ...) instead of the world
            /// seed, so their places cannot be computed from it (like Paper's `feature-seeds`).
            /// 0 uses the world seed like Vanilla.
            feature_seed: i64 = "feature-seed", Setting, restart = true, vanilla = 0;
        }
        /// Chunk loading, generation and unloading.
        chunks: ChunkRules = "performance.chunks" {
            /// Ticks a chunk stays loaded after no player or ticket needs it, so walking back
            /// does not load it again.
            unload_delay: u16 = "unload-delay", Performance, range = [0, 6000], vanilla = 100,
                balanced = 40, performance = 40;
            /// Background chunk jobs (loads, generation steps, light) in flight per world. Higher
            /// values load faster with many players at the cost of memory for queued work.
            max_jobs: u16 = "max-jobs", Performance, range = [1, 4096], vanilla = 64;
            /// Fills a joining player's view faster, at the pace its client asks for: the first
            /// batch goes out the moment the player is placed (Vanilla waits for the next
            /// tick), carries all ready chunks around the spawn (as Vanilla sends to an
            /// in-process client), and while no batch is unacknowledged a tick's chunks go out
            /// as several small batches, so the client's chunks-per-tick estimate settles
            /// sooner. The chunks per tick stay within the client's request. A chunk goes out
            /// once it is full, not once its neighbours are full and it ticks as in Vanilla:
            /// sooner where generating or loading is the bottleneck, at the cost of light
            /// updates following it. Deviation: the client gets chunks earlier than from
            /// Vanilla, so a block or light changed meanwhile arrives as an update instead of
            /// inside the chunk (same world). `false` (the `vanilla` profile)
            /// sends Vanilla's one batch per tick, 9 chunks first, from the tick after the join,
            /// each chunk once it ticks.
            fast_view_fill: bool = "fast-view-fill", Performance, vanilla = false,
                balanced = true, spigot = true, performance = true;
            /// A chunk whose block entities hold more than 1 MiB of data (signs, shelves or
            /// pots with oversized items) goes out without the largest of it, so that the
            /// chunk packet stays small enough to send. `false` sends it whole like Vanilla,
            /// whose clients cannot read a packet that large and disconnect.
            trim_block_entities: bool = "trim-block-entities", Security, vanilla = false,
                balanced = true, spigot = true;
            /// Chunks per tick a player gets at least while chunks are ready for it, whatever its
            /// client asks for. The Vanilla client counts the time its chunks spend on the
            /// network as its own work, so behind a slow link it asks for only about a seventh
            /// of what the link carries and the view fills that much slower. Only as much of
            /// this holds as the connection carries without a queue: a batch the client
            /// confirms more than 100 ms later than its quickest halves it, each batch in
            /// time raises it by one again, so keep-alives and movement never wait long behind
            /// chunks (a fast link keeps all of it). A slow client gets up to this many chunks
            /// per tick to process, as from Vanilla before its first answer. `0` (the
            /// `vanilla` profile) sends only what the client asks for.
            min_rate: u8 = "min-chunks-per-tick", Performance, range = [0, 64], vanilla = 0,
                balanced = 9, spigot = 9, performance = 9;
            /// Most chunks per second sent to a player whose view moves (it crossed a chunk
            /// border in the last 2 seconds without a teleport), like Paper's
            /// `player-max-chunk-send-rate`; a joining, teleported or standing player gets its
            /// view at full speed. Deviation: a player flying faster than the limit carries
            /// meets the edge of its chunks sooner and waits there. "disabled" (every profile)
            /// = Vanilla.
            max_send_rate: DisabledOr<u16> = "player-max-send-rate", Performance,
                range = [1, 10000], vanilla = DisabledOr::Disabled;
            /// Most chunks per second a moving player's view may newly load or generate, like
            /// Paper's `player-max-chunk-load-rate`: the player's load and simulation tickets
            /// follow it one chunk at a time, each step once the chunks entering its loaded
            /// area fit into the rate (up to one second of it kept); a joining or teleported
            /// player loads at once. Deviation: a player flying faster than the limit carries
            /// waits at the edge of its loaded chunks, new chunks appear row by row at that
            /// edge instead of nearest first, and the chunks behind the player stay loaded and
            /// ticking a moment longer. "disabled" (every profile) = Vanilla.
            max_load_rate: DisabledOr<u16> = "player-max-load-rate", Performance,
                range = [1, 10000], vanilla = DisabledOr::Disabled;
            /// Decorates neighbouring chunks in Vanilla's order (features of chunks that must
            /// become full by ticket level, then distance to the nearest player, then
            /// position), so trees and leaf litter at chunk borders come out as on a Vanilla
            /// server that generated the same chunks in the same order. The order depends on when players load chunks, so Vanilla itself
            /// differs between runs there. Costs a fifth to a third of the generation
            /// throughput: chunks wait for earlier neighbours. `false`: features run as soon as
            /// a chunk's neighbours are ready.
            vanilla_feature_order: bool = "vanilla-feature-order", Performance, vanilla = true,
                balanced = false, spigot = false, performance = false;
            /// The dragon fight waits for its arena (the chunk row 8 chunks south of the exit
            /// portal) to be generated in the background. `false` (the `vanilla` profile)
            /// loads or generates the missing arena chunks while the End's tick waits, like
            /// Vanilla, which holds up the End for seconds when the first player enters a new
            /// End. Deviation: the fight (state scan, dragon, crystal count) starts a few
            /// ticks later.
            dragon_arena_in_background: bool = "dragon-arena-in-background", Performance,
                vanilla = false, balanced = true, spigot = true, performance = true;
            /// Compresses a chunk packet again at this libdeflate level (1 to 12) once a
            /// second player loads the chunk, in the background and only while no other
            /// background work waits for the CPU: the first players get it at the fast network
            /// level, later ones fewer bytes: at 9 about 7 % fewer, at 11 about 15 % fewer for
            /// eight times the CPU time of 9 (generated terrain). 0 = off.
            packet_recompression: u8 = "packet-recompression", Performance, range = [0, 12],
                vanilla = 9;
            /// Keeps loaded chunks that do not tick (the border rings of the view, everything
            /// outside the simulation distance) packed after `cold-after` seconds: "lz4" or
            /// "zstd" (smaller, a little slower to unpack). A packed chunk is unpacked when it
            /// is read again, which costs some microseconds once, for example when a player
            /// walks towards it. Players notice nothing. "off" keeps every chunk unpacked.
            cold_packing: ColdChunks = "cold-packing", Performance, restart = true,
                vanilla = ColdChunks::Off,
                balanced = ColdChunks::Lz4, performance = ColdChunks::Zstd;
            /// Seconds a chunk must not tick before it is packed (`cold-packing`).
            cold_after: u16 = "cold-after", Performance, range = [1, 3600], restart = true,
                vanilla = 30,
                performance = 10;
            /// Which chunks around a player are loaded fully. "square" (Vanilla) loads the
            /// square of the view distance plus two rings; its corners lie outside the round
            /// view the client draws. "circle" loads the chunks the client sees (one ring more
            /// while `fast-view-fill` is off) and, as in Vanilla, the square of the simulation
            /// distance plus the two rings ticking needs, so mobs, crops, farms and redstone
            /// tick in exactly the chunks Vanilla ticks (the simulation distance's square, as
            /// far as the view distance reaches). It saves only chunks beyond the simulation
            /// distance that the client merely sees: none when the simulation distance reaches
            /// the view distance (625 of 625 chunks at 10/10), 493 of 625 at view distance 10
            /// and simulation distance 8, 637 of 841 at 12/8, 1057 of 1369 at 16/10. A player
            /// flying at 16 blocks per second or faster in a steady direction also gets the
            /// circle moved up to three chunks ahead along its way loaded, a player that jumped
            /// (teleport, pearl) has the chunks around it generated first, and loaded chunks it
            /// no longer sees are kept packed (`cold-packing`). Deviation: chunks at the edge
            /// of the view may get a light update when the player comes closer.
            full_ring_shape: FullRingShape = "full-ring-shape", Performance,
                vanilla = FullRingShape::Square, performance = FullRingShape::Circle;
        }
        /// Parallel chunk ticks: the chunk-tick phase of one world on several cores. The world
        /// is cut into fixed square tiles; the tiles' natural mob spawning and random ticks are
        /// worked out in parallel on the world as it is at the start of the phase, each tile with its own random
        /// numbers, and then applied tile by tile. Helps when players are spread out (every
        /// player loads own chunks); a crowd in one place lies in one tile and gains nothing.
        /// The result is deterministic: it does not depend on the number of threads.
        /// Deviations (see `docs/architecture/parallel-chunk-ticks.md`): random ticks, spawn
        /// attempts and the shuffled chunk order draw from a random stream per tile and tick
        /// instead of the world's one stream (same rates, other positions than a seeded
        /// Vanilla run); tiles tick in tile order instead of the world's chunk order; a tile
        /// does not see the mobs other tiles spawn in the same tick, so each tile only fills
        /// its share of a player's room below the mob cap (in proportion to the player's
        /// spawning chunks in the tile, in lots of 4 mobs) and the cap can be exceeded by one
        /// pack per tile with a share instead of one pack; thunder and inhabited time of a
        /// tile's chunks run after its spawn attempts. While all ticking chunks lie in one
        /// tile or are fewer than 512, or a tick phase has one thread (one core,
        /// `performance.threads.tick-phases = 1`), the world ticks in Vanilla's exact order.
        parallel_chunk_ticks: ParallelChunkTicksRules = "performance.parallel-chunk-ticks" {
            /// Turns parallel chunk ticks on: natural mob spawning and random ticks of a world
            /// are worked out per tile (a fixed square of chunks) on several cores. Faster when
            /// players are spread out; no gain for a crowd in one place or on one core, where
            /// the world ticks in Vanilla's exact order. Deviation: these phases draw their
            /// random numbers per tile, so a seeded world gets other spawn and random tick
            /// positions than Vanilla (same rates); each tile fills only its share of a
            /// player's room below the mob cap (by the player's spawning chunks in the tile,
            /// in lots of 4 mobs), so the cap can be exceeded by one pack per tile with a share
            /// instead of one pack, and what a tile's share finds no place for this tick
            /// spawns in the next ticks. On in
            /// the balanced, performance and crowd profiles; `false` (vanilla, spigot)
            /// keeps Vanilla's exact serial order at no cost. A `hybrid.toml` that sets
            /// the key keeps its value; the former name `performance.region-threading` (file
            /// and variables) is still read.
            enabled: bool = "enabled", Performance, vanilla = false, balanced = true;
            /// Edge of a tile in chunks. Smaller tiles balance better over the cores, larger
            /// ones cost less bookkeeping.
            tile_size: u8 = "tile-size", Performance, range = [8, 32], vanilla = 16;
        }
        /// World simulation: scheduled ticks, neighbour updates and light after block changes.
        /// Work over a budget waits for the next tick.
        simulation: SimulationRules = "performance.simulation" {
            /// Scheduled block ticks run per tick.
            max_block_ticks: u32 = "max-block-ticks", Performance, range = [1, 1_000_000],
                vanilla = 65536;
            /// Scheduled fluid ticks run per tick.
            max_fluid_ticks: u32 = "max-fluid-ticks", Performance, range = [1, 1_000_000],
                vanilla = 65536;
            /// Chunks whose light is updated together after block changes, in one background
            /// job that recomputes only the cells the changes reach; the rest follows in the
            /// next job. Lower values split bursts into smaller jobs.
            max_relights_per_tick: u32 = "max-relights-per-tick", Performance,
                range = [1, 65536], vanilla = 1024;
        }
        /// Entity collisions.
        collisions: CollisionRules = "performance.collisions" {
            /// Entities a mob pushes and is pushed by per tick (`pushEntities`). Saves the push
            /// work in crowded mob pens and farms. Deviation: in a crowd of more entities only
            /// the first ones push, so crowds spread more slowly; cramming damage still counts
            /// every entity. "vanilla" pushes all.
            max_entity_collisions: VanillaOr<u32> = "max-entity-collisions", Performance,
                range = [0, 1024], vanilla = VanillaOr::Vanilla, balanced = VanillaOr::Value(8),
                performance = VanillaOr::Value(8);
        }
        /// Mobs and animals: AI work per tick. The Vanilla profile keeps every mob exact.
        mobs: MobRules = "performance.mobs" {
            /// Path finding nodes all mobs of the world may visit per tick; searches over the
            /// budget fail and are retried later. 0 = unlimited (Vanilla).
            path_nodes_per_tick: u32 = "path-nodes-per-tick", Performance,
                range = [0, 10_000_000], vanilla = 0, performance = 50_000;
            /// Path searches of mobs run in parallel on the compute threads after the entities
            /// have ticked, against the world as it is then; each mob gets its path at its next
            /// tick, in the order the mobs asked. Saves most of the path finding time on the
            /// world thread with many hunting mobs. With one tick thread they run there one
            /// after another, so the paths do not depend on the number of cores or threads.
            /// The node budget counts each queued search at its node limit; nodes it did not
            /// use are added to the next tick's budget. Deviation: mobs start a new path one
            /// tick (50 ms) later, a melee attack starts when its path is there, and a path
            /// move counts as started before its search ran.
            parallel_pathfinding: bool = "parallel-pathfinding", Performance, vanilla = false,
                balanced = true, performance = true;
            /// Multiplies the scan interval of the sensors of brain mobs (villagers, piglins,
            /// axolotls, goats, frogs, wardens, ...): with 2 they look for players, items,
            /// food and threats every 2 or 4 seconds instead of every 1 or 2. Deviation: brain
            /// mobs notice things up to a second later. 1 = Vanilla.
            sensor_interval_scale: u8 = "sensor-interval-scale", Performance, range = [1, 8],
                vanilla = 1, performance = 2;
            /// Villagers that cannot walk away (no free space next to them, e.g. a 1 × 1 cell
            /// of a trading hall, or riding) skip their AI. They still trade, restock at an
            /// adjacent job site during work time, let gossip decay, age and fall. The value is
            /// the interval in ticks of the check whether a villager is trapped; a villager
            /// that is hurt or stands in a raid thinks again at once. Deviation: trapped
            /// villagers do not look at players, sleep, socialise, panic or call iron golems
            /// (iron golem farms with trapped villagers stop working), so it is "disabled"
            /// (Vanilla) in every profile; only for admins who accept that.
            villager_lobotomy: DisabledOr<u16> = "villager-lobotomy", Performance,
                range = [1, 6000], vanilla = DisabledOr::Disabled;
        }
        /// Activation range: mobs farther from every player than their group's range (in
        /// blocks on the X and Z axes, at any height; spectators do not count) are inactive.
        /// An inactive mob gets a full tick only every 20th tick; in between it only ages
        /// (babies grow up and breeding cooldowns end in time) and idles (far idle mobs
        /// despawn by chance as in Vanilla, freeing the mob cap). Saves most of the mob tick on
        /// servers with many mobs away from players. Deviation: inactive mobs move,
        /// path-find and breed at about 1/20 of Vanilla's speed. Mobs stay active while
        /// they are new (10 seconds), leashed, burning, hurt, in water, falling, riding or
        /// ridden, have a target, were attacked recently or are in love, and villagers while
        /// they panic or work (see below). Bosses always tick. 0 = the group always ticks
        /// (Vanilla); at most 128.
        activation: ActivationRules = "performance.activation-range" {
            /// Range of animals (`creature` and `ambient` mobs: cows, sheep, bats, ...).
            animals: u16 = "animals", Performance, range = [0, 128], vanilla = 0,
                balanced = 32, spigot = 32, performance = 32;
            /// Range of monsters (`monster` mobs that are no raiders or flyers).
            monsters: u16 = "monsters", Performance, range = [0, 128], vanilla = 0,
                balanced = 32, spigot = 32, performance = 32;
            /// Range of raiders (pillagers, vindicators, evokers, illusioners, witches and ravagers).
            raiders: u16 = "raiders", Performance, range = [0, 128], vanilla = 0,
                balanced = 64, spigot = 48, performance = 64;
            /// Range of the other mobs (golems, armor stands, ...).
            misc: u16 = "misc", Performance, range = [0, 128], vanilla = 0,
                balanced = 16, spigot = 16, performance = 16;
            /// Range of water mobs (fish, squid, dolphins, axolotls, ...).
            water: u16 = "water", Performance, range = [0, 128], vanilla = 0,
                balanced = 16, spigot = 16, performance = 16;
            /// Range of villagers and wandering traders.
            villagers: u16 = "villagers", Performance, range = [0, 128], vanilla = 0,
                balanced = 32, spigot = 32, performance = 32;
            /// Range of flying monsters (ghasts, phantoms, blazes, vexes).
            flying: u16 = "flying", Performance, range = [0, 128], vanilla = 0,
                balanced = 32, spigot = 32, performance = 32;
            /// Ticks an inactive villager must have been inactive before it becomes active
            /// while it works at its job site, so workstations keep restocking trades; 0 =
            /// never.
            villagers_work_immunity_after: u16 = "villagers-work-immunity-after", Performance,
                range = [0, 12000], vanilla = 0, balanced = 100, spigot = 100, performance = 100;
            /// Ticks a working villager then stays active.
            villagers_work_immunity_for: u16 = "villagers-work-immunity-for", Performance,
                range = [0, 12000], vanilla = 0, balanced = 20, spigot = 20, performance = 20;
            /// Panicking villagers stay active (they flee and alarm the village, which spawns
            /// iron golems).
            villagers_active_for_panic: bool = "villagers-active-for-panic", Performance,
                vanilla = false, balanced = true, spigot = true, performance = true;
            /// Ticks between the goal and target selector runs of an inactive mob between its
            /// full ticks: it notices targets, food and partners sooner, but does not move
            /// before its next full tick. Lower values cost more. "disabled": inactive mobs
            /// choose goals only in their full ticks (cheapest).
            inactive_mob_goal_selector_throttle: DisabledOr<u32> =
                "inactive-mob-goal-selector-throttle", Performance, range = [1, 20],
                vanilla = DisabledOr::Disabled, balanced = DisabledOr::Value(10),
                performance = DisabledOr::Disabled;
        }
        /// Dynamic activation: active mobs farther from the nearest player than
        /// `start-distance` choose goals and run their brain only every
        /// `clamp(distance² >> distance-shift, 1, max-interval)` ticks. Movement, physics,
        /// collisions, ageing and damage still run every tick, and the immunities of the
        /// activation range apply (new, leashed, burning, hurt, in water, falling, riding,
        /// with a target, attacked, in love, panicking or working villagers). Bosses always
        /// think. A mob thinks in ticks where Vanilla's goal selectors run fully, so the
        /// interval is even: with `start-distance` 12 a mob 16 blocks away thinks every tick,
        /// at 24 blocks every 2nd, at 32 every 4th and from 72 every 20th. Deviation: mobs
        /// away from players react a few ticks later, and mobs 24 to 32 blocks away (the
        /// spawning floors of mob farms seen from their AFK spot) wander less often, so the
        /// farms produce less; it is "disabled" (Vanilla) in every profile, only for admins
        /// who accept that.
        dynamic_activation: DynamicActivationRules = "performance.activation-range.dynamic" {
            /// Blocks from the nearest player within which mobs always think; "disabled"
            /// turns dynamic activation off (Vanilla).
            start_distance: DisabledOr<u16> = "start-distance", Performance, range = [0, 128],
                vanilla = DisabledOr::Disabled;
            /// Most ticks between two thinking ticks of a mob.
            max_interval: u8 = "max-interval", Performance, range = [1, 100], vanilla = 20;
            /// The squared distance is shifted right by this to give the interval: higher
            /// values throttle less.
            distance_shift: u8 = "distance-shift", Performance, range = [0, 16], vanilla = 8;
        }
        /// Wake-up plan of the activation range: mobs of a group that were inactive for
        /// `<group>-every` ticks tick fully for `<group>-for` ticks, so breeders, villages and
        /// far mobs still progress a little. About one mob per group and tick is woken up,
        /// at most `<group>-max-per-tick` in one tick after ticks without any. A max of 0
        /// wakes none.
        wake_up: WakeUpRules = "performance.activation-range.wake-up-inactive" {
            /// Animals woken up per tick at most.
            animals_max_per_tick: u16 = "animals-max-per-tick", Performance, range = [0, 1000],
                vanilla = 0, balanced = 4, spigot = 4, performance = 4;
            /// Ticks animals must have been inactive before they may be woken up.
            animals_every: u32 = "animals-every", Performance, range = [1, 1_728_000],
                vanilla = 1200;
            /// Ticks woken up animals stay active.
            animals_for: u16 = "animals-for", Performance, range = [1, 12000], vanilla = 100;
            /// Villagers woken up per tick at most.
            villagers_max_per_tick: u16 = "villagers-max-per-tick", Performance, range = [0, 1000],
                vanilla = 0, balanced = 4, spigot = 4, performance = 4;
            /// Ticks villagers must have been inactive before they may be woken up.
            villagers_every: u32 = "villagers-every", Performance, range = [1, 1_728_000],
                vanilla = 600;
            /// Ticks woken up villagers stay active.
            villagers_for: u16 = "villagers-for", Performance, range = [1, 12000], vanilla = 100;
            /// Monsters woken up per tick at most.
            monsters_max_per_tick: u16 = "monsters-max-per-tick", Performance, range = [0, 1000],
                vanilla = 0, balanced = 8, spigot = 8, performance = 8;
            /// Ticks monsters must have been inactive before they may be woken up.
            monsters_every: u32 = "monsters-every", Performance, range = [1, 1_728_000],
                vanilla = 400;
            /// Ticks woken up monsters stay active.
            monsters_for: u16 = "monsters-for", Performance, range = [1, 12000], vanilla = 100;
            /// Flying woken up per tick at most.
            flying_max_per_tick: u16 = "flying-max-per-tick", Performance, range = [0, 1000],
                vanilla = 0, balanced = 8, spigot = 8, performance = 8;
            /// Ticks flying must have been inactive before they may be woken up.
            flying_every: u32 = "flying-every", Performance, range = [1, 1_728_000],
                vanilla = 200;
            /// Ticks woken up flying stay active.
            flying_for: u16 = "flying-for", Performance, range = [1, 12000], vanilla = 100;
        }
        /// Item entities (dropped items).
        items: ItemRules = "performance.items" {
            /// When only part of a ground stack fits, show the remainder to nearby players
            /// and count the collected items in the pickup statistic. Vanilla reports a
            /// pickup only when the player takes the entire stack.
            report_partial_pickups: bool = "report-partial-pickups", Fix,
                vanilla = false, balanced = true, crowd = false;
            /// Ticks an item lies on the ground before it despawns. Lower values keep fewer
            /// item entities around on busy servers.
            despawn_ticks: u16 = "despawn-ticks", Performance, range = [20, 32766],
                vanilla = 6000;
            /// Horizontal radius in blocks within which equal item stacks merge into one entity
            /// (vertically the radius minus 0.5). Fewer item entities to tick, track and send
            /// near farms and mob grinders. Deviation: with more than Vanilla's 0.5, items
            /// lying apart jump together into one stack, also through walls: the items of a
            /// water stream jump into a parallel one two blocks away (a disposal next to a
            /// collection line burns them), so it is 0.5 (Vanilla) in every profile; only for
            /// admins who accept that.
            merge_radius: f64 = "merge-radius", Performance, range = [0.5, 16.0],
                vanilla = 0.5;
            /// Radius in blocks within which experience orbs of the same value merge (Vanilla's
            /// scan every 20 ticks). Fewer orb entities after mob grinders. Deviation: with more
            /// than Vanilla's 0.5, orbs lying apart merge and fly to the player as one.
            xp_merge_radius: f64 = "xp-merge-radius", Performance, range = [0.5, 16.0],
                vanilla = 0.5, performance = 3.0;
            /// Ticks an arrow stuck in a block stays before it despawns. Fewer arrow entities on
            /// player-versus-player servers and around skeletons. Deviation: arrows vanish earlier than
            /// Vanilla's 60 seconds.
            arrow_despawn_ticks: u16 = "arrow-despawn-ticks", Performance, range = [20, 1200],
                vanilla = 1200, performance = 300;
            /// Items lying still on the ground (not moving, not burning, not in a fluid) run
            /// their movement, fluid and fire checks only every this many ticks; in between
            /// they only age, so they despawn and can be picked up at Vanilla's times, and
            /// merging keeps Vanilla's rhythm. Deviation: an item falls up to this many ticks
            /// late when the block below it goes, and notices water, fire or lava that late:
            /// in a flush farm the resting items fall behind the water front and stay on the
            /// floor (a 10-tick flush brought none of six to the hopper, Vanilla all), and
            /// items survive lava that is gone again within that time, so it is 1 (Vanilla) in
            /// every profile; only for admins who accept that.
            idle_interval: u8 = "idle-interval", Performance, range = [1, 20], vanilla = 1;
        }
        /// Natural mob spawning and despawning (`NaturalSpawner`). Values per category
        /// replace Vanilla's mob caps (per 17 × 17 chunks around players, also per player).
        spawning: SpawningRules = "performance.spawning" {
            /// Ticks between natural spawn rounds of monsters (Vanilla 1). Saves spawn attempts,
            /// which cost a lot with many players. Deviation: the cap refills more slowly after
            /// monsters die (mob farms with a quick kill produce about half at 2), so it is 1
            /// (Vanilla) in every profile; only for admins who accept that.
            monster_interval: u16 = "monster-interval", Performance, range = [1, 24000],
                vanilla = 1;
            /// Ticks between natural spawn rounds of animals (`creature`, Vanilla 400).
            creature_interval: u16 = "creature-interval", Performance, range = [1, 24000],
                vanilla = 400;
            /// Ticks between natural spawn rounds of bats (`ambient`, Vanilla 1). Most attempts
            /// fail (bats need dark caves), so they cost a lot. Deviation: bats come back more
            /// slowly. The same holds for the other water and cave categories below: their
            /// farms produce about 1/n at an interval of n, so all are 1 (Vanilla) in every
            /// profile.
            ambient_interval: u16 = "ambient-interval", Performance, range = [1, 24000],
                vanilla = 1;
            /// Ticks between natural spawn rounds of axolotls (Vanilla 1).
            axolotls_interval: u16 = "axolotls-interval", Performance, range = [1, 24000],
                vanilla = 1;
            /// Ticks between natural spawn rounds of glow squids (`underground_water_creature`,
            /// Vanilla 1).
            underground_water_creature_interval: u16 = "underground-water-creature-interval",
                Performance, range = [1, 24000], vanilla = 1;
            /// Ticks between natural spawn rounds of squids and dolphins (`water_creature`,
            /// Vanilla 1).
            water_creature_interval: u16 = "water-creature-interval", Performance,
                range = [1, 24000], vanilla = 1;
            /// Ticks between natural spawn rounds of fish (`water_ambient`, Vanilla 1).
            water_ambient_interval: u16 = "water-ambient-interval", Performance,
                range = [1, 24000], vanilla = 1;
            /// Mob cap of monsters (Vanilla 70). Lower values: fewer mobs to tick, fewer
            /// monsters at night, and mob farms that fill the cap produce less (about 30 % at
            /// 50), so it is "vanilla" in every profile. The same holds for the other caps.
            monster_cap: VanillaOr<u16> = "monster-cap", Gameplay, range = [0, 1000],
                vanilla = VanillaOr::Vanilla;
            /// Mob cap of animals (`creature`, Vanilla 10).
            creature_cap: VanillaOr<u16> = "creature-cap", Gameplay, range = [0, 1000],
                vanilla = VanillaOr::Vanilla;
            /// Mob cap of bats (`ambient`, Vanilla 15).
            ambient_cap: VanillaOr<u16> = "ambient-cap", Gameplay, range = [0, 1000],
                vanilla = VanillaOr::Vanilla;
            /// Mob cap of axolotls (Vanilla 5).
            axolotls_cap: VanillaOr<u16> = "axolotls-cap", Gameplay, range = [0, 1000],
                vanilla = VanillaOr::Vanilla;
            /// Mob cap of glow squids (`underground_water_creature`, Vanilla 5).
            underground_water_creature_cap: VanillaOr<u16> = "underground-water-creature-cap",
                Gameplay, range = [0, 1000], vanilla = VanillaOr::Vanilla;
            /// Mob cap of squids and dolphins (`water_creature`, Vanilla 5).
            water_creature_cap: VanillaOr<u16> = "water-creature-cap", Gameplay,
                range = [0, 1000], vanilla = VanillaOr::Vanilla;
            /// Mob cap of fish (`water_ambient`, Vanilla 20).
            water_ambient_cap: VanillaOr<u16> = "water-ambient-cap", Gameplay,
                range = [0, 1000], vanilla = VanillaOr::Vanilla;
            /// Players moving faster than this many blocks per second (horizontally, averaged
            /// over about a second; teleports do not count) do not make the chunks around
            /// them spawn mobs naturally, so fast flight (elytra, creative flight, boats on
            /// ice) does not pay for spawn attempts in chunks the player leaves again within
            /// moments. The animals of newly generated chunks still appear. Deviation: no
            /// natural spawns (and no thunder and inhabited time) in chunks near only fast
            /// players; spawning resumes about 10 seconds after the player slowed down (short
            /// waits and turns keep a flyer fast). "disabled" = Vanilla.
            fast_player_speed: DisabledOr<u16> = "fast-player-speed", Performance,
                range = [1, 1000], vanilla = DisabledOr::Disabled,
                balanced = DisabledOr::Value(16), performance = DisabledOr::Value(16);
            /// Skips the natural spawn attempts of a chunk when no player is within the
            /// despawn distance of any position they can reach (players flying high above the
            /// terrain): nearly all such attempts fail, but they cost a lot with many
            /// spread-out players. Deviation: the skipped attempts draw no random numbers, so a
            /// seeded world spawns other mobs than Vanilla; animals and ocelots, which Vanilla
            /// rarely places that far from players, do not spawn there.
            skip_out_of_reach: bool = "skip-out-of-reach", Performance, vanilla = false,
                balanced = true, performance = true;
            /// Blocks from the nearest player beyond which a mob that may despawn is removed at
            /// once, and beyond which no mob spawns (Vanilla 128, fish 64). Fewer far mobs to
            /// tick. Deviation: mobs disappear closer to players, and mob farms whose spawning
            /// floors lie farther than this from the AFK spot (up to Vanilla's 128 blocks)
            /// stop producing there, so it is "vanilla" in every profile; only for admins who
            /// accept that.
            hard_despawn_range: VanillaOr<u16> = "hard-despawn-range", Gameplay,
                range = [8, 512], vanilla = VanillaOr::Vanilla;
            /// Blocks from the nearest player beyond which an idle mob may despawn by chance
            /// (Vanilla 32).
            soft_despawn_range: VanillaOr<u16> = "soft-despawn-range", Gameplay,
                range = [8, 512], vanilla = VanillaOr::Vanilla;
        }
        /// Explosions.
        explosions: ExplosionRules = "performance.explosions" {
            /// Primed TNT entities ticked per world tick; the rest wait (their fuse pauses)
            /// until a later tick. Keeps huge TNT chains from stalling the server. Deviation:
            /// above the limit, TNT explodes later than in Vanilla.
            max_tnt_per_tick: DisabledOr<u32> = "max-tnt-per-tick", Limit, range = [1, 100_000],
                vanilla = DisabledOr::Disabled, balanced = DisabledOr::Value(100),
                spigot = DisabledOr::Value(100), performance = DisabledOr::Value(100);
            /// Retired, no effect: the explosions of one tick always share the exposure of the
            /// entities they hit (the share of rays from an entity's box to the centre that no
            /// block stops) for the same centre and box, as long as no block changed between
            /// them, as with many TNT exploding at one spot in TNT cannons. The result is
            /// Vanilla's in every profile. The key is still accepted.
            exposure_cache: bool = "exposure-cache", Performance, vanilla = false;
        }
        /// Overload regulator: while world ticks take longer than `tick-millis` on average over
        /// a whole `step-seconds` (each tick counted at most twice `tick-millis`, so single slow
        /// ticks never shed load), the world sheds load one level per `step-seconds`:
        /// the players' chunk load rate divided by `load-rate-divisor`, then natural spawn
        /// rounds `spawn-interval-scale` times rarer (`performance.spawning.*-interval`), then
        /// no wake-ups of inactive mobs (`performance.activation-range.wake-up-inactive`), then
        /// the path finding budget
        /// (`performance.mobs.path-nodes-per-tick`, when limited) divided by
        /// `path-budget-divisor`, then the simulation distance one chunk lower per level down
        /// to `min-simulation-distance`. Once ticks take less than `recover-percent` of
        /// `tick-millis`, it gives the levels back in reverse order, one every two
        /// `step-seconds`. Changes are logged and reach plugins as `WORLD_OVERLOAD`. It costs
        /// one addition per tick. "disabled": an overloaded world slows down like Vanilla.
        overload: OverloadRules = "performance.overload" {
            /// World tick time in milliseconds (the mean over `step-seconds`) above which the
            /// regulator sheds load.
            tick_millis: DisabledOr<u32> = "tick-millis", Performance, range = [1, 1000],
                vanilla = DisabledOr::Disabled, balanced = DisabledOr::Value(45),
                performance = DisabledOr::Value(45);
            /// Share of `tick-millis` in percent below which the regulator gives load back.
            recover_percent: u8 = "recover-percent", Performance, range = [10, 95],
                vanilla = 70;
            /// Seconds between two levels of the regulator.
            step_seconds: u16 = "step-seconds", Performance, range = [1, 600], vanilla = 5;
            /// Divisor of the players' chunk load rate (`performance.chunks.player-max-load-rate`;
            /// when it is disabled, of 100 chunks per second) under overload, the first step:
            /// new chunks are loaded and generated more slowly; 1 = no step.
            load_rate_divisor: u16 = "load-rate-divisor", Performance, range = [1, 100],
                vanilla = 2;
            /// Factor on the natural spawn intervals under overload; 1 = no step.
            spawn_interval_scale: u16 = "spawn-interval-scale", Performance, range = [1, 100],
                vanilla = 4, balanced = 1, performance = 4;
            /// Under overload, inactive mobs are not woken up; false = no step.
            pause_wake_ups: bool = "pause-wake-ups", Performance, vanilla = true, balanced = false,
                performance = true;
            /// Divisor of the path finding budget under overload; 1 = no step.
            path_budget_divisor: u16 = "path-budget-divisor", Performance, range = [1, 100],
                vanilla = 2;
            /// Lowest simulation distance the regulator steps down to under overload, one chunk
            /// per level. Deviation: farms, redstone and chunk loaders outside the lowered
            /// distance stand still while no player is near them. "disabled" (every profile
            /// but `spigot`) keeps the simulation distance.
            min_simulation_distance: DisabledOr<u8> = "min-simulation-distance", Performance,
                range = [2, 32], vanilla = DisabledOr::Disabled, spigot = DisabledOr::Value(5);
            /// Share of the memory limit (`performance.budget.memory`, or the container's) in
            /// percent above which the memory the server holds (its resident memory without
            /// the pages of program files; where the container counts the program's code, the
            /// code beyond half the room between this share and the limit) lowers the view
            /// distance by one chunk once it stays above for 3 seconds, at most one chunk a
            /// minute (every `step-seconds` while the memory is above the middle between this
            /// share and the limit), down to
            /// `min-view-distance`. A chunk comes back only after the memory stayed below this
            /// share minus 10 (minus 5 below 192 MiB) for 5 minutes without interruption (1
            /// minute before the first
            /// lowering); a chunk that brings the pressure back is tried again only after twice
            /// that calm, up to an hour. Each change makes the clients redraw their view edge,
            /// so it changes rarely. Checked once a second, only with a memory limit. Below 192 MiB of memory it starts at
            /// `min-view-distance` and gives chunks back only while players are in the world, as
            /// a join fills a whole view faster than the steps follow. The simulation distance
            /// takes effect only as far as the view distance reaches (as in Vanilla): with the
            /// view distance, the effective simulation distance drops, and farms and redstone
            /// beyond it stand still while memory is short (view distance 6: chunks tick only
            /// up to 6 chunks, 96 blocks, from the player). "disabled": the view distance never
            /// changes.
            memory_percent: DisabledOr<u8> = "memory-percent", Performance, range = [20, 100],
                vanilla = DisabledOr::Disabled, balanced = DisabledOr::Value(85),
                performance = DisabledOr::Value(85);
            /// Lowest view distance memory pressure steps down to (`memory-percent`).
            min_view_distance: u8 = "min-view-distance", Performance, range = [2, 32],
                vanilla = 6;
        }
        /// Hoppers.
        hoppers: HopperRules = "performance.hoppers" {
            /// Ticks a hopper waits after it moved an item (Vanilla 8). Higher values move items
            /// more slowly.
            transfer_cooldown: u8 = "transfer-cooldown", Gameplay, range = [1, 64],
                vanilla = 8;
            /// Ticks a hopper waits after it found nothing to move (Vanilla 1: it tries every
            /// tick). Above 1 it saves the container and item lookups of idle hoppers, but
            /// breaks hopper timing: a hopper notices new items up to this many ticks later, so
            /// item sorters and clocks built on hopper timing run differently. 1 in every
            /// profile (redstone and farms must work); only for admins who accept that.
            check_cooldown: u8 = "check-cooldown", Performance, range = [1, 64], vanilla = 1;
            /// A hopper whose last attempt moved nothing sleeps until something it reads
            /// changes: its own stacks or state, the blocks above and in front of it and the
            /// slots of containers there, items in its pick-up area, container entities where
            /// it looks for them, or a plugin listening to hopper events. A sleeping hopper
            /// only counts down its cooldown; every item still moves in the same tick as in
            /// Vanilla.
            sleep: bool = "sleep", Performance, vanilla = true;
        }
        /// Server-side checks of block breaking.
        digging: DiggingRules = "anticheat.digging" {
            /// Rejects a "stop digging" whose break progress stays short. Vanilla keeps such a
            /// dig pending without a limit and breaks the block once the time since the start
            /// covers the dig time (tool, Haste and Mining Fatigue, water, ground). On, the
            /// pending dig is rejected (the block is sent again, nothing drops) when it does not
            /// complete within the dig time seen so far plus one second. Instant mining,
            /// creative and normal digging with lag are not affected. Off in every profile, as
            /// Paper and Spigot have no such check.
            fast_break_check: bool = "fast-break-check", Fix, vanilla = false;
            /// A block whose digging stopped too early breaks later, once the dig time is over.
            /// On, it breaks only if the player could still dig it then: in reach, inside the
            /// world border and outside the spawn protection. Otherwise the block stays (it is
            /// sent again, nothing drops), and a dig ends when the player changes the world.
            /// Vanilla checks this only when the digging starts.
            delayed_break_check: bool = "delayed-break-check", Fix, vanilla = false,
                balanced = true, spigot = true, performance = true;
        }
        /// Server-side checks of what players do with blocks, items, entities and menus.
        interaction: InteractionRules = "anticheat.interaction" {
            /// Ignores digging, placing, using items, interacting with entities, dropping and
            /// menu clicks of a dead player on the death screen or a sleeping player, like
            /// Paper. The same goes for arm swings, steering a vehicle, changing the hotbar
            /// slot, creative slots, bundle and crafter slots, beacons, signs and books.
            /// Vanilla handles them, so a client that does not respawn can still act.
            immobile_check: bool = "immobile-check", Fix, vanilla = false, balanced = true,
                spigot = true, performance = true;
            /// Ignores more than four item uses (placing blocks included) within 30 ms and
            /// disconnects a player that drops items more than 20 times in one tick, like
            /// Paper. Vanilla accepts as many as the per-tick packet limit lets through.
            throttle: bool = "throttle", Fix, vanilla = false, balanced = true, spigot = true,
                performance = true;
        }
        /// Anti-Xray: ores and other hidden blocks that touch no transparent block are kept from
        /// clients, so x-ray clients and texture packs cannot find them. Chunk packets stay
        /// shared by every player of the world; blocks around a changed block are sent with
        /// their real state. A player who clicks, digs or picks a covered block gets no answer
        /// about it: the client keeps the block it was sent.
        anti_xray: AntiXrayRules = "anticheat.anti-xray" {
            /// "disabled" sends the real blocks (Vanilla). "hide" sends hidden blocks as the
            /// dimension's base stone (deepslate below y 0, netherrack, end stone). "obfuscate"
            /// sends hidden and replacement blocks as random hidden blocks (bigger chunk packets).
            /// "disabled" in every profile, like Paper.
            engine_mode: AntiXrayMode = "engine-mode", Limit, vanilla = AntiXrayMode::Disabled;
            /// Blocks that are hidden (block ids).
            hidden_blocks: Vec<String> = "hidden-blocks", Limit,
                vanilla = anti_xray_hidden_blocks();
            /// Blocks that "obfuscate" also replaces with random hidden blocks (block ids).
            replacement_blocks: Vec<String> = "replacement-blocks", Limit,
                vanilla = anti_xray_replacement_blocks();
            /// Blocks at and above this height are always sent as they are.
            max_block_height: i32 = "max-block-height", Limit, range = [-2048, 2048],
                vanilla = 64;
            /// Distance in blocks around a changed block (mined, exploded, moved) within which
            /// hidden blocks are sent with their real state.
            update_radius: u8 = "update-radius", Limit, range = [1, 4], vanilla = 2;
        }
        /// What other players' clients learn about the items a player wears and holds and
        /// about dropped items (like Paper's `anticheat.obfuscation.items`). A player's own
        /// inventory and what it picks up are unchanged. Off sends everything like Vanilla.
        item_obfuscation: ItemObfuscationRules = "anticheat.obfuscation.items" {
            /// Equipment and dropped items show full durability.
            hide_durability: bool = "hide-durability", Limit, vanilla = false;
            /// Equipment and dropped items keep only what changes their look (dyes, armour
            /// trims, banner patterns, heads, models, an enchantment glint); names, lore,
            /// enchantments, contents and other data are left out.
            hide_item_meta: bool = "hide-item-meta", Limit, vanilla = false;
        }
    }
}

impl MovementRules {
    /// The player with this name and UUID is in `too-fast-exempt`: the "moved too quickly"
    /// checks skip it. Entries are names (any case) or UUIDs (with or without hyphens).
    #[must_use]
    pub fn too_fast_exempts(&self, name: &str, uuid: u128) -> bool {
        self.too_fast_exempt
            .iter()
            .any(|entry| entry.eq_ignore_ascii_case(name) || parse_uuid(entry) == Some(uuid))
    }
}

/// A UUID written as 32 hex digits, with or without hyphens.
fn parse_uuid(text: &str) -> Option<u128> {
    let digits: String = text.chars().filter(|c| *c != '-').collect();
    if digits.len() != 32 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&digits, 16).ok()
}
