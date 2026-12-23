//! The scenario world on the real simulation: a headless [`Level`] over flat chunks.
//!
//! The world matches the Vanilla recorder (`ParityServer` and `ScenarioRecorder`): flat layers
//! from the bottom of the overworld, the scenario's game rules on top of the recorder's
//! defaults, and the region's chunks plus one chunk around them forced (entity ticking). A
//! step runs the simulation phases of `ServerLevel.tick` in Vanilla's order, then the
//! connection tick of the players (`ServerPlayer.doTick`). Chunks are saved to and loaded from
//! memory in the Anvil format, so unloading and loading them goes through the real chunk and
//! entity records.
//!
//! Entities: the mob, arrow and orb tick and what it queues (explosions, block changes, drops)
//! work like `hybrid-server`'s world (`mobs.rs`, `survival.rs`); keep them in step. The
//! survival random of the server world is the level random here, as in Vanilla (one
//! `Level.random`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_chunk::ProtoChunk;
use hybrid_chunk::light::ChunkLight;
use serde_json::{Map, Value, json};

use hybrid_chunk::slots::{
    FlatGenerator, LightEngine, LightEngineProvider, MemoryStore, Neighbours, WorldInfo,
};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_game::block::{Behaviours, Climate};
use hybrid_game::entities::Entities;
use hybrid_game::level::{Level, LevelSettings};
use hybrid_game::mob::{Environment, MobContext};
use hybrid_game::player::{
    ChatInbox, ChatSettings, ChunkView, ClientInformation, Connection, GameProfile, PacketSink,
    PlayerData,
};
use hybrid_game::survival::{
    BlockAccess, BlockFacts, DamageTypes, Difficulty, Effect, Env, GameRules, LevelWeather, Rule,
    WeatherData,
};
use hybrid_protocol::SharedPacket;
use hybrid_storage::{AnvilCodec, Compression};
use hybrid_world::chunks::{ChunkSettings, ChunkSlots, Chunks, InlineExecutor, Visibility};
use hybrid_world::entity::{EntityId, NetworkIds, Rotation};

use crate::scenario::{EntitySpec, WorldSpec};
use crate::world::{Execution, ScenarioWorld};

mod environment;
mod light;
use environment::environment;

mod click;
mod clients;
mod detail;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use detail::*;
mod scenario;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use scenario::*;
mod tick;

/// Overworld height range.
const MIN_Y: i32 = -64;
const HEIGHT: u32 = 384;
/// Chunk runtime ticks [`GameWorld::set_forced`] runs at most to settle.
const SETTLE_LIMIT: usize = 1000;

/// No lighting, for scenarios that do not need it (see [`WorldSpec::light`]).
struct NoLight;

impl LightEngine for NoLight {
    fn initialize_light(&self, _: &mut [ProtoChunk]) {}
    fn light_chunks(&self, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}
    fn relight(&self, _: &[BlockPos], _: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)> {
        Vec::new()
    }
}

/// A connection nobody reads.
struct NoSink;

impl PacketSink for NoSink {
    fn send_body(&self, _: Vec<u8>) -> bool {
        true
    }
    fn send_shared(&self, _: &Arc<SharedPacket>) -> bool {
        true
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

/// Blocks of the level's chunks (and the moving pistons' block entities) for survival code.
struct ChunkBlocks<'a>(&'a Chunks, &'a hybrid_game::level::BlockEntities);

impl BlockAccess for ChunkBlocks<'_> {
    fn block_state(&self, pos: BlockPos) -> Option<BlockState> {
        self.0.block(pos).map(BlockState)
    }

    fn moving_piston_boxes(
        &self,
        pos: BlockPos,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static hybrid_data::block::CollisionGrid> {
        hybrid_game::block::collision_boxes_at(
            self.1,
            pos,
            || self.0.block(pos).map_or(BlockState::AIR, BlockState),
            out,
        )
    }
}

/// Damage types and block facts of the Vanilla data pack.
static PACK: OnceLock<(DamageTypes, BlockFacts)> = OnceLock::new();
/// The biomes of the Vanilla data pack (temperatures, precipitation).
static BIOMES: OnceLock<hybrid_worldgen::biome::BiomeRegistry> = OnceLock::new();
/// The biome ids by protocol id.
static BIOME_NAMES: OnceLock<Arc<[String]>> = OnceLock::new();
/// The trees saplings grow into (they do not depend on the seed).
static TREES: OnceLock<Arc<hybrid_game::block::TreeFeatures>> = OnceLock::new();

/// Sea level of Vanilla's flat worlds (`FlatLevelSource.getSeaLevel`).
pub(crate) const FLAT_SEA_LEVEL: i32 = -63;
/// Sea level of the normal overworld (snapshot worlds).
const OVERWORLD_SEA_LEVEL: i32 = 63;
/// The Vanilla data pack, for the noise generator of snapshot worlds.
static PACKS: OnceLock<hybrid_datapack::LoadedPacks> = OnceLock::new();
/// The game data of the Vanilla packs (loot tables, recipes, tags) the levels get.
static GAME_DATA: OnceLock<Arc<hybrid_gamedata::GameData>> = OnceLock::new();

/// The sea level of a scenario world.
fn sea_level(spec: &WorldSpec) -> i32 {
    if spec.snapshot.is_some() {
        OVERWORLD_SEA_LEVEL
    } else {
        FLAT_SEA_LEVEL
    }
}

/// Chunks around the forced ones whose records a snapshot world takes from its files (the
/// recorder copies the whole snapshot): the chunks that get their biomes for the decoration
/// (5 out) blend into the old chunks up to 7 further and read their neighbours (`Blender.of`,
/// `BlendingData.sideByGenerationAge`), which must be old there too.
const SNAPSHOT_MARGIN: i32 = 13;

/// Puts the chunk and POI records of the snapshot's region files around the forced chunks
/// into `store` (the entities stay out, see the scenario documentation).
pub(crate) fn preload_snapshot(
    store: &MemoryStore,
    dir: &Path,
    forced: &[ChunkPos],
    entities: bool,
    dimension: hybrid_chunk::store::DimensionId,
) -> Result<(), String> {
    use hybrid_chunk::store::{
        ChunkStore, CompletionTarget, Priority, RecordKey, RecordMeta, StoreOp, Token,
    };
    if !dir.join("region").is_dir() {
        return Err(format!("{}: no region folder", dir.display()));
    }
    let (Some(min_x), Some(max_x), Some(min_z), Some(max_z)) = (
        forced.iter().map(|c| c.x).min(),
        forced.iter().map(|c| c.x).max(),
        forced.iter().map(|c| c.z).min(),
        forced.iter().map(|c| c.z).max(),
    ) else {
        return Ok(());
    };
    let mut ops = Vec::new();
    // `world.entities`: the snapshot's entities too.
    let folders: &[(&str, u8)] = if entities {
        &[("region", 0), ("poi", 1), ("entities", 2)]
    } else {
        &[("region", 0), ("poi", 1)]
    };
    for &(folder, kind) in folders {
        let mut files = std::collections::HashMap::new();
        for x in min_x - SNAPSHOT_MARGIN..=max_x + SNAPSHOT_MARGIN {
            for z in min_z - SNAPSHOT_MARGIN..=max_z + SNAPSHOT_MARGIN {
                let pos = ChunkPos::new(x, z);
                let region = (x >> 5, z >> 5);
                let file = match files.entry(region) {
                    std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        let path = dir
                            .join(folder)
                            .join(format!("r.{}.{}.mca", region.0, region.1));
                        e.insert(
                            hybrid_storage::region::RegionFile::open(&path, false)
                                .map_err(|e| format!("{}: {e}", path.display()))?,
                        )
                    }
                };
                let Some(file) = file else {
                    continue;
                };
                let Some(record) = file
                    .read_record(pos)
                    .map_err(|e| format!("{folder} {pos:?}: {e}"))?
                else {
                    continue;
                };
                let key = match kind {
                    1 => RecordKey::poi(dimension, pos),
                    2 => RecordKey::entities(dimension, pos),
                    _ => RecordKey::chunk(dimension, pos),
                };
                ops.push(StoreOp::Put {
                    key,
                    meta: RecordMeta {
                        status: RecordMeta::STATUS_UNKNOWN,
                        ..RecordMeta::default()
                    },
                    bytes: record.into(),
                });
            }
        }
    }
    let (target, _done) = CompletionTarget::channel();
    store.submit(Token(0), ops, Priority::Background, target);
    Ok(())
}

/// The Vanilla data pack, extracted into `$HYBRID_CACHE` (default
/// `<workspace>/target/vanilla-cache`) from the pinned server jar (`$HYBRID_SERVER_JAR` for
/// an offline copy) on first use.
pub(crate) fn vanilla_pack() -> Result<PathBuf, String> {
    let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
        PathBuf::from,
    );
    let jar = std::env::var_os("HYBRID_SERVER_JAR").map(PathBuf::from);
    hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
        .map_err(|e| format!("{e} (set HYBRID_SERVER_JAR for an offline copy)"))
}

/// Installs the chunk facts and the block tags behaviour reads from the Vanilla data pack
/// (extracted into `$HYBRID_CACHE`, default `<workspace>/target/vanilla-cache`), once.
pub(crate) fn install() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let pack = vanilla_pack().expect("Vanilla data pack");
        let packs = hybrid_datapack::load(&[pack.as_path()]).expect("load Vanilla data pack");
        // The heightmap tags and the biome count, as the server installs them.
        let tag = |name: &str| {
            packs
                .tag_ids("minecraft:block", name)
                .expect("Vanilla heightmap block tag")
        };
        let biomes = packs
            .registry("minecraft:worldgen/biome")
            .map_or(1, |r| r.entries().len());
        hybrid_chunk::facts::install_vanilla(
            &tag("minecraft:blocks_motion_in_heightmap"),
            &tag("minecraft:blocks_motion_in_heightmap_no_leaves"),
            u32::try_from(biomes).unwrap_or(u32::MAX),
        );
        hybrid_block::init(&packs);
        let _ = PACK.set((
            hybrid_server::load_damage_types(&packs),
            hybrid_server::load_block_facts(&packs),
        ));
        let _ = BIOMES
            .set(hybrid_worldgen::biome::BiomeRegistry::load(&packs).expect("Vanilla biomes"));
        let _ = TREES.set(Arc::new(
            hybrid_game::block::TreeFeatures::load(
                &packs,
                BIOMES.get().expect("biomes first"),
                0,
                MIN_Y,
                HEIGHT as i32,
                FLAT_SEA_LEVEL,
            )
            .expect("Vanilla tree features"),
        ));
        let _ = BIOME_NAMES.set(
            packs
                .registry("minecraft:worldgen/biome")
                .map(|r| r.entries().iter().map(|e| e.id.clone()).collect())
                .expect("Vanilla biome registry"),
        );
        // The biomes' spawn settings and gameplay attributes, as the server installs them.
        if let Some(table) = hybrid_server::spawn_table(Some(&packs)) {
            hybrid_game::mob::install_table(Arc::new(table));
        }
        let _ = PACKS.set(packs);
    });
}

/// The Vanilla data pack with everything the server installs from it.
pub fn vanilla_packs() -> &'static hybrid_datapack::LoadedPacks {
    install();
    PACKS.get().expect("installed")
}

/// Loot tables and item tags (block drops) of the Vanilla data pack, as the server installs
/// them. Not part of [`install`]: the first game data of a process also sets the registry names
/// of saved items, which a server with a data pack must do itself.
fn base_game_data() -> Arc<hybrid_gamedata::GameData> {
    let data = GAME_DATA.get_or_init(|| Arc::new(hybrid_server::game_data(PACKS.get())));
    Arc::clone(data)
}

/// The server of [`command_server`], once a scenario ran a command.
static COMMAND_SERVER: OnceLock<(Arc<hybrid_server::Global>, Arc<hybrid_server::Frame>)> =
    OnceLock::new();

/// Held while a scenario's scoreboard is lent to the shared [`command_server`]: scenarios run
/// side by side, each with its own teams and scores.
static BOARD_LENDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The server whose command tree, scoreboard and storage `command` actions use: started once
/// without network in a temporary directory, with the Vanilla data pack of [`install`], and
/// never run (the commands run on the scenario's level).
fn command_server() -> &'static (Arc<hybrid_server::Global>, Arc<hybrid_server::Frame>) {
    COMMAND_SERVER.get_or_init(|| {
        install();
        let dir = std::env::temp_dir().join(format!("hybrid-scenario-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scenario server directory");
        std::fs::write(dir.join("eula.txt"), "eula=true\n").expect("scenario server eula");
        // Scenarios run the `vanilla` profile, not the default.
        std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n")
            .expect("scenario server profile");
        let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
            PathBuf::from,
        );
        let cache = std::fs::canonicalize(&cache).unwrap_or(cache);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&cache, dir.join("cache")).expect("link the pack cache");
        let mut builder = hybrid_server::ServerBuilder::new(&dir);
        builder
            .vanilla_pack(hybrid_server::VanillaPack::Download)
            .network(false);
        // Its jobs (the spawn chunks of its start, those of commands) run inline like the
        // scenario servers': no pool beside the scenario threads.
        builder
            .scheduler(Box::new(hybrid_server::InlineScheduler))
            .expect("inline scheduler before the start");
        let server = builder.start().expect("scenario server starts");
        crate::assert_vanilla_profile(server.config().profile);
        let global = server.global().arc().expect("server global");
        let frame = Arc::clone(server.frame());
        // Kept for the whole test run: its global outlives every scenario.
        std::mem::forget(server);
        (global, frame)
    })
}

/// A headless level over flat chunks.
pub struct GameWorld {
    level: Level,
    /// The world's spec, to open it again on a restart.
    spec: WorldSpec,
    /// Where the chunks are saved, kept over restarts.
    store: Arc<MemoryStore>,
    /// Runs the light engine (scenarios that observe light).
    light: bool,
    network_ids: Arc<NetworkIds>,
    mobs: MobContext,
    rules: GameRules,
    difficulty: Difficulty,
    env: Environment,
    /// The server's weather timers (`WeatherData`).
    weather: WeatherData,
    effects: Vec<Effect>,
    /// Scenario names of entities by UUID, like the recorder's `byUuid`: an entity unloaded
    /// with its chunk and loaded again is a new entity with the same UUID (#302).
    names: Vec<(u128, String)>,
    /// The players that are operators (`"op": true`).
    ops: Vec<EntityId>,
    seed: i64,
    /// Frames observe the level random.
    level_rng: bool,
    /// The overworld clock (`time`), for the local difficulty of lightning strikes.
    clock_time: i64,
    /// The entities the ticking lightning bolt strikes.
    bolt_hits: Vec<EntityId>,
    item_scratch: hybrid_server::ItemScratch,
    /// The entity walk's step stack, reused (`tickNonPassenger`/`tickPassenger`).
    ride_walk: hybrid_game::riding::TickWalk,
    /// The packet-level players, in join order.
    clients: Vec<Client>,
    /// Packets wait in the clients' queues (handled before the next action that is no
    /// packet, or at the end of the client tick).
    queued: bool,
    /// Network ids of the scenario entities (they stay valid after an entity is gone).
    network_names: Vec<(String, i32)>,
    /// The scenario's own teams and scores; the command server has them while
    /// [`GameWorld::board_lent`].
    scoreboard: hybrid_game::scoreboard::Scoreboard,
    /// The scenario's command storage, lent to the command server like the scoreboard.
    command_storage: hybrid_server::CommandStorage,
    board_lent: bool,
}

/// A packet-level scenario player: its packets go into its connection's queue.
struct Client {
    id: EntityId,
    tx: hybrid_protocol::InboundSender,
    seq: u64,
    /// The client finished its join (accepted the first teleport, sent `player_loaded`).
    joined: bool,
}

/// Packets a client player may queue in one tick.
const CLIENT_QUEUE: usize = 4096;

/// Ticks until an item entity despawns (`ItemEntity.LIFETIME`).
const ITEM_LIFETIME: i16 = 6000;

impl std::fmt::Debug for GameWorld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameWorld").finish_non_exhaustive()
    }
}

/// The seed of every shuffled behaviour list's random in a scenario
/// (`ParityHooks.SHUFFLE_SEED`).
pub(crate) const PARITY_SHUFFLE_SEED: i64 = 0x5348_5546;

/// The seed streams of a parity scenario, shared by all its levels: the recorder seeds every
/// shuffled behaviour list's random alike (`ParityHooks.shuffleRandom`), and the spawn
/// searches' randoms with `spawn` first (`ParityHooks.spawnRandom`).
pub(crate) fn parity_seeds(
    spawn: &[i64],
) -> Arc<std::sync::Mutex<hybrid_game::seeds::ParitySeeds>> {
    let mut seeds = hybrid_game::seeds::ParitySeeds::default();
    seeds.set_shuffle_seed(Some(PARITY_SHUFFLE_SEED));
    seeds.set_spawn_seeds(spawn);
    Arc::new(std::sync::Mutex::new(seeds))
}

impl GameWorld {
    /// The world of `spec`. The simulation runs on the world's thread only, so serial and
    /// parallel execution are the same.
    pub fn new(spec: &WorldSpec) -> Result<Self, String> {
        crate::assert_vanilla_environment();
        install();
        let store = Arc::new(MemoryStore::default());
        if let Some(snapshot) = &spec.snapshot {
            preload_snapshot(
                &store,
                snapshot,
                &spec.forced,
                spec.snapshot_entities,
                hybrid_chunk::store::DimensionId(0),
            )?;
        }
        let (mut level, network_ids) = open_level(spec, Arc::clone(&store))?;
        level.seeds.share_parity(parity_seeds(&spec.spawn_seeds));
        let rules = GameRules::default();
        apply_rules(&mut LevelSettings::default(), &rules, &spec.rules)?;
        let difficulty = match spec.difficulty.as_str() {
            "peaceful" => Difficulty::Peaceful,
            "easy" => Difficulty::Easy,
            "normal" => Difficulty::Normal,
            "hard" => Difficulty::Hard,
            d => return Err(format!("unknown difficulty `{d}`")),
        };
        level.settings.difficulty = difficulty;
        level.values.set_difficulty(difficulty);
        level.values.rules.assign(&rules);
        if let Some(max) = spec.server.max_chained_neighbor_updates {
            level.settings.max_chained_neighbor_updates = max;
        }
        // The world starts at day time 0 unless the scenario sets one; time advances with
        // `advance_time` (off by default). The environment holds the scenario's weather from
        // the start: without `advance_time` and `advance_weather` it is never computed again
        // (rain keeps bees in their hives, `BEES_STAY_IN_HIVE`).
        let weather = level.weather();
        let env = environment(spec, spec.time.unwrap_or(0), weather, &mut level);
        // What spawner blocks and creaking hearts read when the block entities tick.
        level.spawner_env = hybrid_game::block::SpawnerEnv {
            env,
            difficulty,
            spawn_mobs: rules.bool(Rule::SPAWN_MOBS),
            spawn_monsters: rules.bool(Rule::SPAWN_MONSTERS),
            ..Default::default()
        };
        level.set_game_time(spec.game_time);
        level.entities.day_time = env.day_time;
        let mut world = Self {
            level,
            spec: spec.clone(),
            store,
            light: spec.observe_light,
            network_ids,
            mobs: MobContext::default(),
            rules,
            difficulty,
            weather: weather_data(spec),
            env,
            effects: Vec::new(),
            names: Vec::new(),
            ops: Vec::new(),
            seed: spec.seed,
            level_rng: spec.level_rng,
            clock_time: spec.time.unwrap_or(0),
            bolt_hits: Vec::new(),
            item_scratch: hybrid_server::ItemScratch::default(),
            ride_walk: hybrid_game::riding::TickWalk::default(),
            clients: Vec::new(),
            queued: false,
            network_names: Vec::new(),
            scoreboard: hybrid_game::scoreboard::Scoreboard::new(),
            command_storage: hybrid_server::CommandStorage::default(),
            board_lent: false,
        };
        // A snapshot's missing chunks decorate one at a time in the recorder's order first
        // (`ScenarioRecorder.predecorate`); its tickets expire with the settle's first purge.
        let predecorated = if spec.snapshot.is_some() {
            crate::snapshot::predecorate(&mut world.level, &spec.forced)?
        } else {
            Vec::new()
        };
        world
            .force(&spec.forced, true, predecorated)
            .map_err(|_| "the scenario region does not become ticking".to_owned())?;
        if spec.snapshot.is_some() && !spec.snapshot_entities {
            // What chunk generation spawned (see the scenario documentation).
            let spawned: Vec<EntityId> = world.level.entities.store.ids().collect();
            for id in spawned {
                world.level.entities.despawn(id);
            }
            world.level.tick_entity_manager();
            // Their ids are free again: the recorder's counter starts at 0 (`ScenarioEntities`).
            world.network_ids.continue_after(0);
        }
        world.level.set_entity_seed(!spec.seed);
        Ok(world)
    }

    /// Whether the chunk system is settled around the forced chunks: every chunk is visible
    /// as its ticket level says, and nothing is loading, generating or waiting to unload.
    fn settled(&self) -> bool {
        let chunks = &self.level.chunks;
        chunks.is_idle()
            && self.level.forced.sorted().into_iter().all(|pos| {
                chunks.visibility(pos) == Visibility::Ticking && chunks.is_block_ticking(pos)
            })
    }

    /// [`crate::world::WorldFactory`] of the game world.
    pub fn factory(spec: &WorldSpec, _execution: Execution) -> Box<dyn ScenarioWorld> {
        Box::new(Self::new(spec).unwrap_or_else(|e| panic!("{e}")))
    }

    /// The level, for tests that look deeper than the trace.
    pub fn level(&mut self) -> &mut Level {
        &mut self.level
    }

    /// Runs `f` with the survival environment of this tick; the entities are taken out of the
    /// level meanwhile, the level random is the environment's random.
    fn with_env<R>(
        &mut self,
        f: impl FnOnce(&Level, &mut Entities, &mut Env<'_>, &mut MobContext) -> R,
    ) -> R {
        let mut random = std::mem::replace(self.level.random(), LegacyRandom::new(0));
        let mut ents = std::mem::take(&mut self.level.entities);
        let (types, facts) = PACK.get().expect("installed");
        let (board, board_lent) = (&self.scoreboard, self.board_lent);
        let r = {
            let level = &self.level;
            let blocks = ChunkBlocks(&level.chunks, &level.block_entities);
            let raining = |pos| level.is_raining_at(pos);
            let mut no_gateway = |_| false;
            let names = |name: &str, _| hybrid_protocol::text::Component::text(name.to_owned());
            let mut env = Env {
                types,
                data: level.game_data(),
                level: Some(level),
                seeds: &level.seeds,
                facts,
                blocks: &blocks,
                rules: &self.rules,
                difficulty: self.difficulty,
                game_time: level.game_time(),
                min_y: MIN_Y,
                logical_height: 384,
                dimension: "minecraft:overworld",
                raining_at: &raining,
                border: None,
                void_damage: hybrid_game::level::VoidDamage::default(),
                invulnerable_heal_exhaustion: level.settings.invulnerable_heal_exhaustion,
                enter_gateway: &mut no_gateway,
                random: &mut random,
                out: &mut self.effects,
                hooks: &hybrid_game::hooks::NoHooks,
                hook_world: hybrid_game::hooks::HookWorld::NONE,
                display_name: &names,
                // Teams come from `team` commands: the scenario's own scoreboard, or the
                // command server's while it has it.
                entity_team: &|holder| {
                    if board_lent {
                        COMMAND_SERVER
                            .get()
                            .and_then(|g| hybrid_server::entity_team(&g.0.parts(), holder))
                    } else {
                        board
                            .team_of(holder)
                            .map(hybrid_game::scoreboard::Team::facts)
                    }
                },
                ahead: &[],
                lend: None,
            };
            f(level, &mut ents, &mut env, &mut self.mobs)
        };
        self.level.entities = ents;
        *self.level.random() = random;
        r
    }

    fn named(&self, name: &str) -> Result<EntityId, String> {
        self.names
            .iter()
            .find(|(_, n)| n == name)
            .and_then(|(uuid, _)| self.by_uuid(*uuid))
            .ok_or_else(|| format!("no scenario entity `{name}`"))
    }

    fn name_of(&self, id: EntityId) -> Option<&str> {
        let uuid = self.level.entities.store.get(id)?.uuid();
        self.names
            .iter()
            .find(|(u, _)| *u == uuid)
            .map(|(_, n)| n.as_str())
    }

    /// The loaded entity with UUID `uuid`.
    fn by_uuid(&self, uuid: u128) -> Option<EntityId> {
        let core = self.level.entities.store.columns();
        let row = core.uuid.iter().position(|&u| u == uuid)?;
        core.id.get(row).copied()
    }

    /// Adds a player of the scenario's entities (`index` is its position there).
    pub fn add_player(&mut self, spec: &EntitySpec, index: usize) -> Result<(), String> {
        let pos = Vec3::new(spec.pos[0], spec.pos[1], spec.pos[2]);
        let (tx, inbound) = hybrid_protocol::inbound_queue(CLIENT_QUEUE);
        let chat = ChatSettings::default();
        let mut data = PlayerData {
            profile: GameProfile {
                name: spec.name.clone(),
                properties: Vec::new(),
            },
            game_mode: spec.game_mode()?,
            previous_game_mode: None,
            client: ClientInformation::default(),
            chunk_view: ChunkView {
                center: BlockPos::containing(pos.x, pos.y, pos.z).chunk(),
                view_distance: 2,
            },
            connection: Connection::new(
                Arc::new(NoSink),
                inbound,
                pos,
                true,
                true,
                &chat,
                Arc::new(Mutex::new(ChatInbox::default())),
            ),
            inventory: hybrid_game::inventory::PlayerInventory::default(),
            last_equipment: std::array::from_fn(|_| hybrid_game::item::ItemStack::EMPTY),
            survival: hybrid_game::survival::Survival::default(),
            post_effects: Vec::new(),
            stats: hybrid_game::stats::StatsCounter::default(),
            advancements: hybrid_game::advancements::PlayerAdvancements::load(
                Arc::new(hybrid_game::advancements::Advancements::default()),
                None,
            ),
            recipe_book: hybrid_game::recipe::book::PlayerRecipeBook::default(),
        };
        spec.resume_dig(&mut data);
        let rot = Rotation {
            y_rot: spec.rot[0],
            x_rot: spec.rot[1],
            y_head_rot: spec.rot[0],
        };
        for (slot, item, count) in &spec.inventory {
            let item = hybrid_data::item::ItemId::by_name(item)
                .ok_or_else(|| format!("unknown item {item}"))?;
            if let Some(s) = data.inventory.get_mut(*slot) {
                *s = hybrid_game::item::ItemStack::new(item.0, *count);
            }
        }
        if let Some(food) = spec.food {
            data.survival.food.food_level = food;
        }
        // `setGameMode` → `updatePlayerAbilities` of the spec's game mode.
        let mode = data.game_mode;
        data.survival.abilities.update_for(mode);
        // Nobody moves the mock player: the server does, like Vanilla's. A client player
        // moves by its packets.
        data.survival.simulate_movement = !spec.client;
        data.survival.y_body_rot = spec.rot[0];
        // The recorder seeds the player's own random with its `seed` at the end of the
        // `Entity` constructor; the `LivingEntity` constructor then draws the yaw.
        data.survival.random = LegacyRandom::new(spec.seed);
        data.survival.random.next_float();
        if let Some(state) = spec.random_state {
            data.survival.random = LegacyRandom::from_state(state);
        }
        let id =
            self.level
                .entities
                .spawn_player(&self.network_ids, spec.uuid(index), pos, rot, data);
        self.names.push((spec.uuid(index), spec.name.clone()));
        if spec.op {
            self.ops.push(id);
        }
        // `isUnderSpawnProtection` of a recorded server: around its spawn, only while it has
        // operators, who are exempt.
        let server = &self.spec.server;
        if let Some([x, _, z]) = server.spawn
            && server.operators
            && server.spawn_protection > 0
        {
            self.level.settings.spawn_protection = hybrid_game::level::SpawnProtection {
                area: Some((x, z, server.spawn_protection)),
                operators: self.ops.clone(),
            };
        }
        if spec.client {
            self.clients.push(Client {
                id,
                tx,
                seq: 0,
                joined: false,
            });
            self.join_client(id)?;
        }
        Ok(())
    }

    fn add_mob(&mut self, spec: &EntitySpec, index: usize) -> Result<(), String> {
        let id = spawn_mob(
            &mut self.level,
            &self.network_ids,
            self.env,
            self.difficulty,
            spec,
            index,
        )?;
        let uuid = self
            .level
            .entities
            .store
            .get(id)
            .ok_or("the spawned mob is gone")?
            .uuid();
        self.names.push((uuid, spec.name.clone()));
        Ok(())
    }

    /// The trace detail of an entity (see [`crate::trace`]).
    fn detail(&self, id: EntityId) -> Option<Map<String, Value>> {
        let name_of = |id| self.name_of(id).map(str::to_owned);
        entity_detail(
            self.level.game_data(),
            &self.level.entities,
            id,
            &name_of,
            &|id| self.clients.iter().any(|c| c.id == id),
            self.spec.player_state,
            self.spec.sleep_state,
            self.spec.player_rng,
        )
    }
}

/// The recorder's default game rules (`ScenarioRecorder.DEFAULT_RULES`: no random ticks, no
/// mobs, no time or weather) with the scenario's rules on top.
/// A new level of `spec` over the chunks in `store`.
fn open_level(
    spec: &WorldSpec,
    store: Arc<MemoryStore>,
) -> Result<(Level, Arc<NetworkIds>), String> {
    let biomes = Arc::clone(BIOME_NAMES.get().expect("installed"));
    let default_biome = biomes
        .iter()
        .position(|b| *b == spec.biome)
        .and_then(|i| u16::try_from(i).ok())
        .ok_or_else(|| format!("unknown biome `{}`", spec.biome))?;
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: MIN_Y,
        height: HEIGHT,
        seed: spec.seed,
        has_sky_light: true,
        biomes,
        default_biome,
        air: BlockState::AIR.0,
    };
    let mut layers = Vec::new();
    for (block, height) in &spec.layers {
        let state = BlockId::by_name(block)
            .ok_or_else(|| format!("unknown layer block `{block}`"))?
            .default_state();
        layers.extend(std::iter::repeat_n(state.0, *height as usize));
    }
    let codec = AnvilCodec::new(&info, Compression::None);
    let generator: Arc<dyn hybrid_chunk::slots::ChunkGenerator> = if spec.snapshot.is_some() {
        let biome_source =
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
        let terrain = hybrid_worldgen::TerrainGenerator::new(
            PACKS.get().expect("installed"),
            hybrid_worldgen::DimensionSpec {
                noise_settings: "minecraft:overworld",
                biome_source: &biome_source,
                min_y: MIN_Y,
                height: HEIGHT as i32,
                has_sky_light: true,
            },
            spec.seed,
        )
        .map_err(|e| format!("overworld generator: {e}"))?;
        Arc::new(
            hybrid_worldgen::VanillaChunkGenerator::new(terrain, info.clone())
                .with_structures(false),
        )
    } else {
        Arc::new(FlatGenerator::new(&info, &layers))
    };
    let slots = ChunkSlots {
        store,
        codec: Arc::new(codec),
        generator,
        light: if spec.light {
            hybrid_light::BfsLightEngineProvider.create(&info)
        } else {
            Arc::new(NoLight)
        },
        executor: Arc::new(InlineExecutor),
    };
    let chunks = Chunks::new(info, ChunkSettings::default(), slots);
    let mut settings = LevelSettings::default();
    apply_rules(&mut settings, &GameRules::default(), &spec.rules)?;
    apply_profile(&mut settings, &spec.profile)?;
    let network_ids = Arc::new(NetworkIds::new());
    let mut level = Level::new(
        chunks,
        settings,
        Arc::new(behaviours(&spec.profile)?),
        Arc::clone(&network_ids),
        spec.seed,
    );
    level.set_tree_features(Arc::clone(TREES.get().expect("installed")));
    level.set_game_data(Some(base_game_data()));
    level.entities.minecart_improvements = spec
        .features
        .iter()
        .any(|f| f == "minecraft:minecart_improvements");
    // Structure blocks and `/place template`: the data packs' templates and what the scenario
    // saves (in memory, its own per world).
    level.set_structure_templates(Arc::new(
        hybrid_worldgen::template::StructureTemplateManager::from_roots(
            PACKS.get().map(|p| p.roots().to_vec()).unwrap_or_default(),
        ),
    ));
    level.set_climate(Arc::new(Climate {
        biomes: Arc::new(BIOMES.get().expect("installed").clone()),
        manager: hybrid_worldgen::biome::BiomeManager::for_world_seed(spec.seed),
        sea_level: sea_level(spec),
    }));
    let (rain, thunder) = match spec.weather.as_str() {
        "clear" => (0.0, 0.0),
        "rain" => (1.0, 0.0),
        "thunder" => (1.0, 1.0),
        w => return Err(format!("unknown weather `{w}`")),
    };
    level.set_weather(LevelWeather {
        rain_level: rain,
        o_rain_level: rain,
        thunder_level: thunder,
        o_thunder_level: thunder,
    });
    Ok((level, network_ids))
}

/// The weather timers the recorder sets for the scenario's weather (`setWeatherParameters`):
/// rain and thunder last, clear is the cycle of a new world.
fn weather_data(spec: &WorldSpec) -> WeatherData {
    let mut data = WeatherData::default();
    match spec.weather.as_str() {
        "rain" => data.set(0, 1_000_000, true, false),
        "thunder" => data.set(0, 1_000_000, true, true),
        _ => {}
    }
    data
}

/// The world simulation rules of a profile other than `vanilla` (budgets, exploits, hoppers,
/// items, explosions; Vanilla's `max-chained-neighbor-updates`): the fluid fuzzer (#372) runs
/// its Vanilla recordings in the `balanced` and `performance` profiles too. Everything else of
/// the game world stays Vanilla's.
fn apply_profile(settings: &mut LevelSettings, profile: &str) -> Result<(), String> {
    use hybrid_config::{Profile, RuleSet, WorldRules};
    let profile = Profile::parse(profile).ok_or_else(|| format!("unknown profile `{profile}`"))?;
    if profile != Profile::Vanilla {
        let max_chained = settings.max_chained_neighbor_updates;
        hybrid_server::apply_simulation_rules(
            settings,
            &WorldRules::for_profile(profile),
            max_chained,
        );
    }
    Ok(())
}

/// The block behaviours with the profile's redstone wire implementation
/// (`performance.redstone.implementation`), as the server builds them.
fn behaviours(profile: &str) -> Result<Behaviours, String> {
    use hybrid_config::{Profile, RedstoneImplementation, RuleSet, ServerRules};
    let profile = Profile::parse(profile).ok_or_else(|| format!("unknown profile `{profile}`"))?;
    let mut behaviours = Behaviours::vanilla();
    if ServerRules::for_profile(profile).redstone.implementation
        == RedstoneImplementation::AlternateCurrent
    {
        hybrid_game::block::alternate_current_install(&mut behaviours);
    }
    Ok(behaviours)
}

fn apply_rules(
    settings: &mut LevelSettings,
    game_rules: &GameRules,
    rules: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    settings.random_tick_speed = 0;
    for name in [
        "random_tick_speed",
        "spawn_mobs",
        "advance_time",
        "advance_weather",
    ] {
        if let Some(rule) = Rule::by_name(name) {
            game_rules.set(rule, 0);
        }
    }
    for (name, value) in rules {
        let bad = || format!("game rule {name}: bad value `{value}`");
        let supported = matches!(
            name.as_str(),
            "random_tick_speed"
                | "water_source_conversion"
                | "lava_source_conversion"
                | "block_drops"
                | "entity_drops"
                | "max_snow_accumulation_height"
                | "fire_spread_radius_around_player"
                | "spread_vines"
                | "spawn_mobs"
                | "spawn_monsters"
                | "ender_pearls_vanish_on_death"
                | "advance_time"
                | "advance_weather"
                | "mob_griefing"
                | "mob_drops"
                | "tnt_explodes"
                | "tnt_explosion_drop_decay"
                | "players_sleeping_percentage"
                | "natural_health_regeneration"
                | "max_minecart_speed"
        );
        let rule = Rule::by_name(name)
            .filter(|_| supported)
            .ok_or_else(|| format!("game rule {name} is not supported by the game world"))?;
        let v = match value.as_str() {
            "true" => 1,
            "false" => 0,
            v => v.parse().map_err(|_| bad())?,
        };
        game_rules.set(rule, v);
    }
    settings.apply_game_rules(game_rules);
    Ok(())
}

impl GameWorld {
    /// Runs `f` with the scenario's scoreboard and command storage lent to the command server
    /// (other scenarios wait meanwhile).
    fn with_board<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let global = &command_server().0;
        let _lending = BOARD_LENDING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        hybrid_server::swap_scoreboard(&global.systems, &mut self.scoreboard);
        hybrid_server::swap_command_storage(&global.systems, &mut self.command_storage);
        self.board_lent = true;
        let r = f(self);
        self.board_lent = false;
        hybrid_server::swap_command_storage(&global.systems, &mut self.command_storage);
        hybrid_server::swap_scoreboard(&global.systems, &mut self.scoreboard);
        r
    }
}
