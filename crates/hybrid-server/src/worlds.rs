//! Building worlds: [`WorldFactory`] makes a [`ServerWorld`] from the slots filled at startup,
//! for the dimensions of the default world and for extra worlds.
//!
//! An extra world (`[extra-worlds.<name>]`, a plugin's `world_create`) is one dimension. A new
//! one is created where Paper 26 keeps the worlds it creates, as a dimension folder of the
//! default world, `<level>/dimensions/minecraft/<name>/`: its chunks, its own `level.dat` and
//! `session.lock`, and its `data/` with `minecraft/world_gen_settings.dat` (seed and generator,
//! under the Vanilla key of its [`Environment`]) and Paper's `paper/level_overrides.dat` (its
//! spawn). A world saved before in its own folder `<name>/` (Hybrid before, Spigot,
//! CraftBukkit) stays there: `<name>/level.dat`, `<name>/data/` and chunks in
//! `<name>/dimensions/minecraft/<name>/` ([`world_folder`]). Chunks are in the world format they
//! were found in (new ones in `storage.world-format`). Its dimension key is
//! `minecraft:<name in lower case>` and its dimension type that of its [`Environment`]. The
//! player data is the server's, as in Vanilla for all dimensions; so are the time, weather, game
//! rules and difficulty unless each world has its own (`worlds.separate-values`).

use hybrid_data::names;
use hybrid_data::names::dimension::OVERWORLD;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_chunk::slots::{
    ChunkGeneratorProvider, ChunkStoreProvider, DimensionId, LightEngineProvider,
};
use hybrid_config::{Config, WorldRules};
use hybrid_datapack::LoadedPacks;
use hybrid_game::level::Level;
use hybrid_server_state::world_values::OwnValues;
use hybrid_storage::saved_data::SavedDataStore;
use hybrid_storage::upgrade::Upgrades;
use hybrid_storage::writer::FileWriter;
use hybrid_storage::{
    AnvilCodec, Compression, IoPool, KeepUnreadable, OwnCodec, RegionStoreProvider, StoreSettings,
    WorldFormat,
};
use hybrid_world::chunks::{ChunkSettings, ChunkSlots, Chunks, Executor, PlayerArea, SaveSettings};
use hybrid_world::tracking::{CrowdSettings, EntityTrackerProvider, TrackerSettings};

use crate::dimensions::Environment;
use crate::global::Global;
use crate::players::WorldPlayers;
use crate::server::StartError;
use crate::world::{ServerWorld, WorldId};
use crate::world_setup::WorldGen;

mod hidden_folders;
mod old_plugin_folders;
pub(crate) mod world_uid;

pub(crate) use hidden_folders::uncover_own_folder_worlds;
pub(crate) use old_plugin_folders::adopt_old_plugin_world;

/// `performance.chunks.max-jobs` at most on scarce hardware ([`crate::budget::Budget::scarce`]).
const SCARCE_MAX_JOBS: usize = 16;

/// The dimension key of the extra world `name`: `minecraft:<name in lower case>`. Names are
/// folder names of letters, digits, `_`, `-` and `.`; a namespaced key of another namespace
/// (a plugin's `WorldCreator` key, e.g. `iris:name`) is the key itself, a dimension of the
/// default world ([`world_folder`]).
pub(crate) fn dimension_key(name: &str) -> Result<String, String> {
    if let Some((namespace, _)) = name.split_once(':') {
        if namespace != "minecraft"
            && hybrid_storage::valid_dimension_key(name)
            && name == name.to_ascii_lowercase()
        {
            return Ok(name.to_owned());
        }
        return Err(format!(
            "invalid world key {name:?}: a lower case namespaced key of another namespace than minecraft"
        ));
    }
    let valid = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !valid {
        return Err(format!(
            "invalid world name {name:?}: use letters, digits, _, - and . (at most 64)"
        ));
    }
    Ok(hybrid_data::registry::qualify(&name.to_ascii_lowercase()).into_owned())
}

/// What a new extra world is made of (Bukkit's `WorldCreator`).
#[derive(Clone, Debug)]
pub(crate) struct WorldSpec {
    /// The folder and name.
    pub(crate) name: String,
    pub(crate) environment: Environment,
    /// `normal`, `flat`, `void`, `amplified`, `large_biomes`, a dimension key whose
    /// generator it takes, or a named plugin generator (`plugin:<name>[:<id>]`,
    /// `bukkit:<Plugin>[:<id>]`).
    pub(crate) generator: String,
    /// `None`: a random one.
    pub(crate) seed: Option<i64>,
    pub(crate) generate_structures: bool,
    /// A data pack's dimension type for a new world; `None`: the environment's.
    pub(crate) dimension_type: Option<String>,
    /// The spawn of a new world (position, yaw) instead of the search; `None`: searched.
    pub(crate) spawn: Option<([f64; 3], f32)>,
    /// The world type (`flat`, `amplified`, `large_biomes`) a plugin generator's built-in
    /// parts are, as Bukkit's `WorldCreator.type` on Paper; empty for `normal`.
    pub(crate) base: String,
}

impl WorldSpec {
    /// A world a plugin creates (`world_create`, `world_open`).
    pub(crate) fn from_creator(
        world: &hybrid_plugin_host::WorldCreator<'_>,
    ) -> Result<Self, hybrid_abi::Status> {
        let environment = match world.environment {
            hybrid_abi::worlds::environment::NORMAL => Environment::Normal,
            hybrid_abi::worlds::environment::NETHER => Environment::Nether,
            hybrid_abi::worlds::environment::THE_END => Environment::TheEnd,
            _ => return Err(hybrid_abi::status::INVALID_ARGUMENT),
        };
        let generator = if world.generator.is_empty() {
            "normal"
        } else {
            world.generator
        };
        Ok(WorldSpec {
            name: world.name.to_owned(),
            environment,
            generator: generator.to_owned(),
            seed: world.seed,
            generate_structures: world.structures,
            dimension_type: (!world.dimension_type.is_empty())
                .then(|| world.dimension_type.to_owned()),
            // a position inside the world's limits, else searched
            spawn: world.spawn.filter(|(pos, yaw)| {
                yaw.is_finite() && pos.iter().all(|c| c.is_finite() && c.abs() < 3.0e7)
            }),
            base: world.base.to_owned(),
        })
    }

    /// A world of `[extra-worlds.<name>]`.
    pub(crate) fn from_config(world: &hybrid_config::ExtraWorld) -> Result<Self, String> {
        Ok(WorldSpec {
            name: world.name.clone(),
            environment: Environment::parse(&world.environment)
                .ok_or_else(|| format!("unknown environment {:?}", world.environment))?,
            generator: world.generator.clone(),
            seed: crate::world_setup::parse_seed(&world.seed),
            generate_structures: world.generate_structures,
            dimension_type: None,
            spawn: None,
            base: String::new(),
        })
    }

    /// The dimension type of a new world: the data pack's it names, else its environment's.
    /// Fails for a type no loaded data pack has.
    pub(crate) fn kind(&self, packs: Option<&LoadedPacks>) -> Result<&str, String> {
        let Some(kind) = self.dimension_type.as_deref() else {
            return Ok(self.environment.kind());
        };
        packs
            .and_then(|p| p.registry(names::registry::DIMENSION_TYPE))
            .and_then(|r| r.get(kind))
            .map(|_| kind)
            .ok_or_else(|| format!("no data pack has the dimension type {kind}"))
    }

    /// The name of the world's type for logs: its dimension type, else its environment's name.
    pub(crate) fn type_name(&self) -> &str {
        self.dimension_type
            .as_deref()
            .unwrap_or(self.environment.name())
    }

    /// The generator JSON of the new world (`None`: the classic flat layers, only without
    /// data packs). `saved` has the dimensions of the default world.
    pub(crate) fn generator_json(
        &self,
        packs: Option<&LoadedPacks>,
        saved: &WorldGen,
    ) -> Result<Option<serde_json::Value>, String> {
        let kind = self.environment.kind();
        let preset = |preset: &str| -> Option<serde_json::Value> {
            let entry = packs?
                .registry(names::registry::WORLDGEN_WORLD_PRESET)?
                .get(preset)?;
            let json: serde_json::Value = serde_json::from_str(entry.json.get()).ok()?;
            json.get("dimensions")?.get(kind)?.get("generator").cloned()
        };
        // A plugin generator: `world_gen_settings.dat` keeps the built-in generator of its world
        // type, which its built-in parts are, so Vanilla and other servers open the world
        // (Bukkit keeps its plugin generator in bukkit.yml).
        let base = match self.generator.as_str() {
            g if hybrid_config::plugin_generator(g).is_some() => match self.base.as_str() {
                t @ ("flat" | "amplified" | "large_biomes") => t,
                _ => "normal",
            },
            g => g,
        };
        let plugin = base != self.generator.as_str();
        let mut generator = match base {
            "normal" | "" => preset(names::worldgen::world_preset::NORMAL),
            "amplified" => preset(names::worldgen::world_preset::AMPLIFIED),
            "large_biomes" => preset(names::worldgen::world_preset::LARGE_BIOMES),
            "flat" => {
                let flat = packs
                    .and_then(|p| p.registry(names::registry::WORLDGEN_WORLD_PRESET))
                    .and_then(|r| r.get(names::worldgen::world_preset::FLAT))
                    .and_then(|e| serde_json::from_str::<serde_json::Value>(e.json.get()).ok())
                    .and_then(|j| {
                        j.pointer("/dimensions/minecraft:overworld/generator")
                            .cloned()
                    });
                Some(flat.unwrap_or_else(
                    || serde_json::json!({ "type": names::worldgen::chunk_generator::FLAT }),
                ))
            }
            "void" => Some(serde_json::json!({
                "type": names::worldgen::chunk_generator::FLAT,
                "settings": {
                    "layers": [],
                    "biome": names::worldgen::biome::THE_VOID,
                    "lakes": false,
                    "features": false,
                    "structure_overrides": [],
                },
            })),
            key if key.contains(':') => Some(
                saved
                    .generator_json(key)
                    .ok_or_else(|| format!("no dimension {key} to take the generator from"))?,
            ),
            other => return Err(format!("unknown generator {other:?}")),
        };
        // Paper's custom generator takes the structure sets of a normal world, whatever the
        // flat preset overrides.
        if plugin
            && let Some(settings) = generator
                .as_mut()
                .and_then(|g| g.get_mut("settings"))
                .and_then(serde_json::Value::as_object_mut)
        {
            settings.remove("structure_overrides");
        }
        if packs.is_some() && generator.is_none() {
            return Err(format!(
                "generator {} has no {} dimension",
                self.generator,
                self.environment.name()
            ));
        }
        Ok(generator)
    }
}

/// The level settings of `world` (of `dimension` and the dimension type `kind`). Its level
/// stem (Bukkit's `getTypeKey`) is an extra world's environment's, other worlds' their own.
fn level_settings(
    global: &Global,
    world: WorldId,
    packs: Option<&LoadedPacks>,
    info: &hybrid_chunk::slots::WorldInfo,
    (dimension, kind): (&str, &str),
    rules: &WorldRules,
    config: &Config,
) -> hybrid_game::level::LevelSettings {
    let stem = match global.world.dimensions.extra_environment(world) {
        Some(Environment::Normal) => names::dimension::OVERWORLD,
        Some(Environment::Nether) => names::dimension::THE_NETHER,
        Some(Environment::TheEnd) => names::dimension::THE_END,
        None => dimension,
    };
    hybrid_game::level::LevelSettings {
        uid: global.world.dimensions.uid(world),
        ..crate::world_setup::level_settings(packs, info, (kind, stem), rules, &config.properties)
    }
}

/// Where a world's files are and what it was generated with.
pub(crate) struct WorldPlace<'a> {
    /// The dimension folder (`region/`, `entities/`, `poi/`, `data/`).
    pub(crate) dir: PathBuf,
    pub(crate) seed: i64,
    pub(crate) format: WorldFormat,
    pub(crate) upgrades: Arc<Upgrades>,
    /// Its generator settings.
    pub(crate) world_gen: &'a WorldGen,
    /// The world's name (`level-name`, an extra world's folder), for plugin generators.
    pub(crate) name: &'a str,
    /// The generator it is generated with ([`crate::generator_choice`]).
    pub(crate) generator: hybrid_storage::level_dat::GeneratorRecord,
    /// Whether it loads without its plugin generator when that is missing (an existing plugin
    /// world at the start, #763) instead of failing.
    pub(crate) keep_without_generator: bool,
}

impl WorldPlace<'_> {
    /// Records what plugins learn of the place of the world `id` when it is built.
    fn record(&self, dims: &crate::dimensions::Dimensions, id: WorldId, dimension: &str) {
        dims.set_dir(id, &self.dir);
        dims.set_flat(id, self.world_gen.has_flat_generator(dimension));
    }
}

/// The slots and shared parts every world is built from, kept for worlds that load later.
pub(crate) struct WorldFactory {
    pub(crate) packs: Option<Arc<LoadedPacks>>,
    /// The data packs' biomes, shared by the simulation of all worlds.
    pub(crate) biomes: Option<Arc<hybrid_worldgen::biome::BiomeRegistry>>,
    pub(crate) tracker: Box<dyn EntityTrackerProvider>,
    pub(crate) storage: Box<dyn ChunkStoreProvider>,
    /// The built-in storage's IO threads and settings when no plugin or embedder filled the
    /// slot: extra worlds in another format get a store of their own format.
    pub(crate) built_in_storage: Option<(IoPool, StoreSettings)>,
    pub(crate) generator: Box<dyn ChunkGeneratorProvider>,
    pub(crate) light: Box<dyn LightEngineProvider>,
    pub(crate) executor: Arc<dyn Executor>,
    /// The executor of worlds whose generator runs plugin code
    /// ([`hybrid_chunk::slots::ChunkGenerator::runs_plugin_code`]).
    pub(crate) plugin_executor: Arc<dyn Executor>,
    pub(crate) compression: Compression,
    pub(crate) own_level: i32,
    pub(crate) save: SaveSettings,
    pub(crate) scarce: bool,
    /// The memory limit in bytes ([`crate::budget::Limits::memory`]).
    pub(crate) memory_limit: Option<u64>,
    /// What the memory limit allows ([`crate::budget::MemoryPlan`]).
    pub(crate) memory_plan: crate::budget::MemoryPlan,
    pub(crate) harness: bool,
    /// The seed streams every new level shares ([`hybrid_game::seeds::Seeds::share_parity`]).
    pub(crate) parity_seeds: Option<Arc<std::sync::Mutex<hybrid_game::seeds::ParitySeeds>>>,
    pub(crate) behaviours: Arc<hybrid_game::block::Behaviours>,
    pub(crate) terrains: crate::world_setup::GeneratorsByDimension,
    pub(crate) extra_gens: crate::world_setup::ExtraWorldGens,
    pub(crate) writer: FileWriter,
    /// Orders the chunk records of every world's joint save points.
    pub(crate) save_fence: Arc<hybrid_world::chunks::SaveFence>,
    pub(crate) random_sequences:
        Arc<std::sync::Mutex<hybrid_game::random_sequences::RandomSequences>>,
    /// The server's fluid shapes for clips, shared by its worlds when they tick one after
    /// another (`hybrid_game::level::fluid_shapes`).
    pub(crate) fluid_shapes: Arc<hybrid_game::level::FluidShapes>,
    pub(crate) spawn_table: Option<Arc<hybrid_game::mob::SpawnTable>>,
    /// The tree features of the default world's seed.
    pub(crate) trees: Option<Arc<hybrid_game::block::TreeFeatures>>,
    pub(crate) seed: i64,
}

impl WorldFactory {
    /// Builds the world `id` of `(dimension, dimension type)` stored at `place`.
    /// The mob state of a new world; chunk generation spawns follow its generator's random.
    fn world_mobs(
        &self,
        place: &WorldPlace<'_>,
        dimension: &str,
        rules: &WorldRules,
        (level, global): (&mut Level, &Global),
    ) -> crate::mobs::WorldMobs {
        let world_gen = place.world_gen;
        let legacy_random = world_gen.legacy_random_source_of(self.packs.as_deref(), dimension);
        let table = self.spawn_table.clone();
        let mut mobs = crate::mobs::WorldMobs::new(table, (place.seed, legacy_random), rules);
        mobs.plugin.bonus_chest = world_gen.bonus_chest;
        mobs.structure_mobs = structure_mobs(level, global, dimension);
        mobs
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "shared state and frame are separate parameters"
    )]
    pub(crate) fn build(
        &self,
        global: &Arc<Global>,
        frame: &Arc<crate::frame::Frame>,
        config: &Config,
        id: WorldId,
        (dimension, kind): (&str, &str),
        place: &WorldPlace<'_>,
        players: WorldPlayers,
    ) -> Result<ServerWorld, StartError> {
        let packs = self.packs.as_deref();
        let seed = place.seed;
        let rules = Arc::new(config.world_rules(dimension));
        let view_distance = rules
            .distances
            .view_distance
            .or(u8::try_from(config.properties.view_distance.clamp(2, 32)).unwrap_or(10));
        let tracker_settings = TrackerSettings::new(
            i32::from(view_distance),
            config.properties.entity_broadcast_range_percentage,
            &rules.tracking,
        )
        .with_crowd(CrowdSettings::new(&rules.crowd));
        let tracker = self.tracker.create(&tracker_settings);
        let info = crate::world_setup::world_info(packs, place.dir.clone(), dimension, kind, seed)?;
        place.record(&global.world.dimensions, id, dimension);
        let (store, codec) = if let Some((pool, settings)) = &self.built_in_storage {
            RegionStoreProvider {
                format: place.format,
                pool: pool.clone(),
                settings: *settings,
            }
            .paired_with_writer(
                &info,
                self.compression,
                self.own_level,
                Arc::clone(&place.upgrades),
                Some(global.world.level.writer()),
            )
            .map_err(|e| StartError::io(&info.dir, &e))?
        } else {
            let store = self
                .storage
                .create(&info, DimensionId(id.0))
                .map_err(|e| StartError::io(&info.dir, &e))?;
            let codec: Arc<dyn hybrid_chunk::store::ChunkCodec> = match place.format {
                WorldFormat::Anvil => Arc::new(KeepUnreadable::new(
                    AnvilCodec::new(&info, self.compression),
                    info.dir.join("unreadable"),
                )),
                WorldFormat::Hybrid => Arc::new(KeepUnreadable::new(
                    OwnCodec::new(&info, self.own_level).with_upgrades(Arc::clone(&place.upgrades)),
                    info.dir.join("unreadable"),
                )),
            };
            (store, codec)
        };
        // Trims (#715) watch what the world writes while they work.
        let (store, watch) = hybrid_storage::trim::WatchedStore::wrap(store);
        frame.operator.trim.register(id, watch);
        let generator = crate::generator_choice::create(
            &global.plugin.plugins,
            self.generator.as_ref(),
            &info,
            (place.name, global.world.dimensions.uid(id)),
            &place.generator,
            place.keep_without_generator,
        )
        .map_err(|e| StartError::Io(format!("chunk generator of {dimension}: {e}")))?;
        // Plugins' structure events (`STRUCTURE_GENERATE`) of this world.
        generator.set_structure_hook(Arc::new(crate::plugins::structure_hook::Hook(
            global.plugin.plugins.structure_hook(u32::from(id.0)),
        )));
        let slots = ChunkSlots {
            store,
            codec,
            executor: Arc::clone(if generator.runs_plugin_code() {
                &self.plugin_executor
            } else {
                &self.executor
            }),
            generator,
            light: self.light.create(&info),
        };
        let settings = self.chunk_settings(config, &rules, view_distance, id.0);
        let level_settings =
            level_settings(global, id, packs, &info, (dimension, kind), &rules, config);
        let climate =
            crate::world_setup::climate(packs, self.biomes.as_ref(), place.world_gen, dimension);
        let bounds = (info.min_y, info.height);
        let data = SavedDataStore::new(info.dir.clone(), self.writer.clone());
        let mut level = Level::new(
            Chunks::new(info, settings, slots),
            level_settings,
            Arc::clone(&self.behaviours),
            Arc::clone(&global.roster.network_ids),
            seed,
        );
        level.set_game_data(Some(global.world.game()));
        if let Some(parity) = &self.parity_seeds {
            level.seeds.share_parity(Arc::clone(parity));
        } else {
            level.use_unique_randoms();
        }
        let own_values = open_values(global, id, &data);
        level.values = Arc::clone(global.world.values(id));
        self.restore_level(&mut level, global, config, &data, dimension, seed);
        let lent_levels = self.attach_level(&mut level, global, frame, id);
        let survival = crate::survival::WorldSurvival::new(
            dimension,
            (
                global.world.dimensions.can_have_weather(id),
                own_values.is_some() || global.world.dimensions.folder(id).is_none(),
            ),
            &level.values,
            bounds,
            global
                .world
                .dimensions
                .facts(id)
                .map_or(i32::try_from(bounds.1).unwrap_or(384), |f| f.logical_height),
            tracker,
            climate,
        );
        let saved_tickets = crate::chunk_tickets::load(&data, &mut level);
        restore_structure_refs(&mut level, &data);
        let mobs = self.world_mobs(place, dimension, &rules, (&mut level, global));
        let mut world = ServerWorld::new(
            id,
            dimension.to_owned(),
            rules,
            players,
            level,
            survival,
            mobs,
            data,
            global
                .world
                .dimensions
                .facts(id)
                .is_some_and(|t| t.has_ender_dragon_fight),
            Arc::clone(frame),
        );
        if dimension != OVERWORLD && global.world.dimensions.folder(id).is_none() {
            world.level().own_spawn.set(
                crate::plugins::block_spawn::own_spawn(&world.data, global.world.extra_data)
                    .as_ref()
                    .map(hybrid_server_state::level::spawn_place),
            );
        }
        world.set_own_values(own_values);
        world.set_lent_levels(lent_levels);
        world.set_memory_limit(self.memory_limit, &self.memory_plan);
        let (view, simulation) = world.rule_distances();
        global.world.dimensions.set_view_distance(id, view);
        global
            .world
            .dimensions
            .set_simulation_distance(id, simulation);
        world.restore_tickets(saved_tickets);
        Ok(world)
    }

    /// The chunk runtime's tuning of the world `index` with `rules`.
    fn chunk_settings(
        &self,
        config: &Config,
        rules: &WorldRules,
        view_distance: u8,
        index: u16,
    ) -> ChunkSettings {
        ChunkSettings {
            view_distance: i32::from(view_distance),
            unload_delay: u64::from(rules.chunks.unload_delay),
            // On scarce hardware fewer jobs wait in the queue, so the newest priorities
            // (the chunks around the players now) come first.
            max_jobs: if self.scarce {
                usize::from(rules.chunks.max_jobs).min(SCARCE_MAX_JOBS)
            } else {
                usize::from(rules.chunks.max_jobs)
            },
            simulation_distance: i32::from(rules.distances.simulation_distance.or(
                u8::try_from(config.properties.simulation_distance.clamp(2, 32)).unwrap_or(10),
            )),
            max_relights: usize::try_from(rules.simulation.max_relights_per_tick)
                .unwrap_or(usize::MAX),
            save: SaveSettings {
                dimension: DimensionId(index),
                ..self.save
            },
            blocking_tickets: self.harness,
            vanilla_feature_order: rules.chunks.vanilla_feature_order,
            cold_chunks: match rules.chunks.cold_packing {
                hybrid_config::ColdChunks::Off => None,
                hybrid_config::ColdChunks::Lz4 => Some(hybrid_chunk::ColdCodec::Lz4),
                hybrid_config::ColdChunks::Zstd => Some(hybrid_chunk::ColdCodec::Zstd),
            },
            cold_after: u64::from(rules.chunks.cold_after) * 20,
            player_area: PlayerArea::of(&rules.chunks),
            // Sharing neighbours saves CPU, but large jobs reduce parallel throughput.
            pregen_group_side: if self.executor.parallelism() == 1 {
                hybrid_world::chunks::PREGEN_GROUP_SIDE
            } else {
                1
            },
        }
    }

    /// Sets the level's time, generation, border, random sequences, fluid shapes and tree
    /// features.
    fn restore_level(
        &self,
        level: &mut Level,
        global: &Arc<Global>,
        config: &Config,
        data: &SavedDataStore,
        dimension: &str,
        seed: i64,
    ) {
        level.set_journal_cut(
            config.server.storage.journal_cut,
            config.server.storage.journal_cut_verify,
        );
        level.set_game_time(global.world.level.game_time());
        level.generation = self
            .terrains
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(dimension)
            .cloned();
        level.border = crate::border::load(
            data,
            global.world.level.game_time(),
            config.properties.max_world_size,
        );
        level.set_random_sequences(Arc::clone(&self.random_sequences));
        // In parallel each world keeps its own: the first clip must not depend on the threads.
        if !config.server.tick.parallel_dimensions {
            level.set_fluid_shapes(Arc::clone(&self.fluid_shapes));
        }
        let trees = if seed == self.seed {
            self.trees.clone()
        } else {
            crate::world_setup::tree_features(self.packs.as_deref(), self.biomes.as_deref(), seed)
        };
        if let Some(trees) = &trees {
            level.set_tree_features(Arc::clone(trees));
        }
    }

    /// Attaches the shared parts (maps, commands, loot, hooks, templates, packs, save fence) to the
    /// level; returns the levels its block commands lend.
    fn attach_level(
        &self,
        level: &mut Level,
        global: &Arc<Global>,
        frame: &Arc<crate::frame::Frame>,
        id: WorldId,
    ) -> Arc<crate::commands::LentLevels> {
        level.chunks.share_save_fence(Arc::clone(&self.save_fence));
        level.entities.minecart_improvements = global
            .systems
            .packs
            .features
            .iter()
            .any(|f| f == "minecraft:minecart_improvements");
        level.set_maps(Arc::clone(&global.world.level.maps));
        level.entities.elsewhere = hybrid_game::presence::Elsewhere(Some(Arc::new(
            crate::world_elsewhere::WorldElsewhere::new(global, id),
        )));
        let block_commands = crate::commands::BlockCommands::new(&**frame, id);
        let lent_levels = block_commands.lent();
        level.set_command_runner(Arc::new(block_commands));
        level.set_loot_access(Arc::new(crate::progress::ServerLootAccess::new(global)));
        if !global.plugin.plugins.plugins().is_empty() {
            level.set_hooks(Arc::new(
                crate::plugins::world_hooks(global, id)
                    .with_own_spawn(level.own_spawn.clone())
                    .with_terrain(level.generation.clone(), (level.min_y(), level.max_y())),
            ));
        }
        level.set_structure_templates(Arc::clone(&global.world.templates));
        if let Some(packs) = &self.packs {
            level.set_data_packs(Arc::clone(packs));
        }
        lent_levels
    }
}

/// Gives `level` the structure references saved in `data`.
fn restore_structure_refs(level: &mut Level, data: &SavedDataStore) {
    let id = hybrid_game::level::STRUCTURE_REFS_SAVED_DATA;
    match data.read(id) {
        Ok(Some(tag)) => {
            level.set_structure_refs(hybrid_game::level::StructureReferences::load(&tag));
        }
        Ok(None) => {}
        Err(e) => log::error!("Cannot read {id}: {e}"),
    }
}

/// Opens the game rules, weather, clocks and difficulty world `id` has of its own, if each
/// world has its own (`worlds.separate-values`). The main world's are the server's.
fn open_values(global: &Global, id: WorldId, data: &SavedDataStore) -> Option<OwnValues> {
    let level = &global.world.level;
    if id == WorldId(0) {
        return None;
    }
    // The world folder of a world in a folder of its own: other servers keep its values there.
    let root = data
        .dir()
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "dimensions"))
        .and_then(Path::parent)
        .filter(|root| *root != level.data.dir());
    let mut own = level.open_values(data, root)?;
    own.values = global.world.dimensions.set_own_values(id, own.values);
    Some(own)
}

/// An extra world found in its folder.
pub(crate) struct SavedWorld {
    /// Its dimension type.
    pub(crate) kind: String,
    /// Its seed and generator, under the world's key.
    pub(crate) world_gen: WorldGen,
    /// The dimension whose folder holds its chunks: the world's key, or Vanilla's key in a
    /// world another server created.
    pub(crate) files: String,
}

/// Where the extra world `name` (key `key`) is stored.
#[derive(Clone, Debug)]
pub(crate) struct WorldFolder {
    /// The world folder: Paper's dimension folder, or an older world's own `<name>/`.
    pub(crate) path: PathBuf,
    /// The folder itself holds the dimension. A complete save can also live inside
    /// the default world's dimensions tree, with its own dimensions below it.
    pub(crate) direct: bool,
    /// Its files may not be on the disk yet ([`hybrid_storage::new_world`]).
    pub(crate) unfinished: bool,
}

impl WorldFolder {
    /// The folder of the world's chunks; `files` is [`SavedWorld::files`].
    pub(crate) fn dimension_dir(&self, files: &str) -> PathBuf {
        if self.direct {
            self.path.clone()
        } else {
            hybrid_storage::dimension_dir(&self.path, files)
        }
    }

    /// Marks the world as one that is created now, before its first file. Without the journal
    /// its chunks could reach the disk ahead of its files, so these are synced at once then.
    pub(crate) fn begin(&mut self, writer: &FileWriter) -> Result<(), StartError> {
        if self.direct && writer.journal().is_some() {
            hybrid_storage::new_world::begin(&self.path)
                .map_err(|e| StartError::io(&self.path, &e))?;
            self.unfinished = true;
        }
        Ok(())
    }

    /// Runs `f`, which writes files of the world; those of an unfinished one are synced by
    /// [`WorldFolder::settle`].
    pub(crate) fn write<T>(&self, f: impl FnOnce() -> T) -> T {
        if self.unfinished {
            hybrid_storage::new_world::write(&self.path, f)
        } else {
            f()
        }
    }

    /// Has `writer` sync what [`WorldFolder::write`] wrote, ahead of every later save of the
    /// world; `last` once all its files are written.
    pub(crate) fn settle(
        &self,
        writes: &hybrid_storage::writer::WriteGroup,
        writer: &FileWriter,
        last: bool,
    ) {
        if !self.unfinished {
            return;
        }
        let folder = self.path.clone();
        let mut again = false;
        writes.submit(
            writer,
            format!("new world {}", folder.display()),
            move || {
                let settled = hybrid_storage::new_world::settle(&folder, last, again);
                again = true;
                settled
            },
        );
    }

    /// The folder relative to the server folder (for the format plan and the log).
    pub(crate) fn relative(&self, server_dir: &Path) -> String {
        self.path
            .strip_prefix(server_dir)
            .unwrap_or(&self.path)
            .to_string_lossy()
            .into_owned()
    }
}

/// Gives the generator of a new world the start values of its structures' mobs, before the first
/// chunk.
fn structure_mobs(
    level: &mut Level,
    global: &Global,
    dimension: &str,
) -> Option<Arc<hybrid_game::mob::GeneratedMobs>> {
    crate::mobs::update_level_facts(level, global, dimension);
    let mobs = hybrid_game::mob::GeneratedMobs::new(level, dimension);
    let shared = &level.generation.as_ref()?.shared;
    shared.set_structure_mobs(Arc::clone(&mobs) as _);
    Some(mobs)
}

/// The folder of a world of a plugin's namespaced key (another namespace than `minecraft`,
/// e.g. `iris:name`) in the default world `level_dir`: a dimension of it, where Paper keeps
/// it and where the data pack dimension of that key loads at the next start; `None` for other
/// keys.
pub(crate) fn plugin_key_dir(level_dir: &Path, key: &str) -> Option<PathBuf> {
    key.split_once(':')
        .is_some_and(|(namespace, _)| namespace != "minecraft")
        .then(|| hybrid_storage::dimension_dir(level_dir, key))
}

/// The folder of the extra world `name`: the default world `level_name`'s dimension folder of
/// the world's key, where Paper 26 keeps the worlds it creates (Multiverse's too) and where a
/// new world is created, unless the world was saved in its own `<name>/` before (by an older
/// Hybrid, Spigot or CraftBukkit): such a world stays there and is never moved.
pub(crate) fn world_folder(
    server_dir: &Path,
    level_name: &str,
    name: &str,
    key: &str,
) -> Result<WorldFolder, StartError> {
    let dimension = hybrid_storage::dimension_dir(&server_dir.join(level_name), key);
    hybrid_storage::new_world::recover(&dimension).map_err(|e| StartError::io(&dimension, &e))?;
    let own = server_dir.join(name);
    let separate = key.starts_with("minecraft:")
        && (own.join("level.dat").is_file() || holds_world_settings(&own));
    if separate && hidden_folders::holds_world(&dimension) {
        return Err(conflicting_worlds(&own, &dimension));
    }
    let path = if separate { own } else { dimension };
    // Check before file fixes can move old regions, then use the upgraded layout.
    if has_regions(&path)? {
        for files in std::iter::once(key).chain(crate::server::VANILLA_DIMENSIONS) {
            let nested = hybrid_storage::dimension_dir(&path, files);
            if has_regions(&nested)? {
                return Err(conflicting_worlds(&path, &nested));
            }
        }
    }
    let fixed = hybrid_storage::world_fix::fix_world_dir(&path);
    log_world_fix(&path.display().to_string(), fixed)?;
    let direct = has_regions(&path)?
        || (!separate
            && !path
                .join("dimensions")
                .try_exists()
                .map_err(|e| StartError::io(&path, &e))?);
    let unfinished = hybrid_storage::new_world::unfinished(&path);
    Ok(WorldFolder {
        path,
        direct,
        unfinished,
    })
}

fn conflicting_worlds(first: &Path, second: &Path) -> StartError {
    StartError::Io(format!(
        "world data in both {} and {}. Back up both and move one aside before loading",
        first.display(),
        second.display()
    ))
}

/// Empty folders are harmless. Never split terrain, entities and POI across saves.
fn has_regions(dir: &Path) -> Result<bool, StartError> {
    for stream in ["region", "entities", "poi"] {
        let path = dir.join(stream);
        let mut entries = match hybrid_platform::fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(StartError::io(&path, &e)),
        };
        if entries
            .next()
            .transpose()
            .map_err(|e| StartError::io(&path, &e))?
            .is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `dir` holds saved world settings (`data/minecraft/world_gen_settings.dat`).
fn holds_world_settings(dir: &Path) -> bool {
    hybrid_storage::saved_data_path(dir, crate::world_setup::WORLD_GEN_SETTINGS).is_file()
}

/// Paper's settings of a world in a dimension folder (`data/paper/level_overrides.dat`): its
/// spawn, game time, game mode and difficulty.
const LEVEL_OVERRIDES: &str = "paper:level_overrides";

/// The `level.dat` of the extra world in `place`; in a dimension folder the spawn is Paper's
/// (`data/paper/level_overrides.dat`, where Paper reads and changes it), and a world Paper
/// created has no `level.dat` until Hybrid stores its generator choice.
pub(crate) fn read_level_data(
    place: &WorldFolder,
) -> std::io::Result<Option<hybrid_storage::level_dat::LevelData>> {
    use hybrid_storage::level_dat::LevelData;
    let level = LevelData::read(&place.path)?;
    if !place.direct {
        return Ok(level);
    }
    let overrides =
        hybrid_storage::read_saved_data(&place.path, LEVEL_OVERRIDES)?.map(LevelData::from_nbt);
    Ok(match (level, overrides) {
        (Some(mut level), Some(overrides)) => {
            if overrides.spawn.is_some() {
                level.spawn = overrides.spawn;
            }
            Some(level)
        }
        (level, overrides) => level.or(overrides),
    })
}

/// What Paper 26 gives a world it creates in `level_overrides.dat` besides the spawn
/// (`PaperLevelOverrides.createFromLiveLevelData`): the server's game time, default game mode
/// and difficulty, not hardcore, initialized.
pub(crate) fn level_overrides_defaults(
    level: &crate::level::LevelState,
    values: &hybrid_game::level::WorldValues,
) -> hybrid_nbt::Compound {
    let difficulty = hybrid_nbt::Compound::new()
        .with(
            "difficulty",
            crate::level::difficulty_name(values.difficulty()),
        )
        .with("hardcore", false)
        .with("locked", level.difficulty_locked());
    hybrid_nbt::Compound::new()
        .with("game_time", level.game_time())
        .with("initialized", true)
        .with("game_type", level.default_game_type())
        .with("difficulty_settings", difficulty)
}

/// The last spawn handed to the writer, starting with the one loaded or created on open.
pub(crate) struct ExtraSpawn {
    pub(crate) folder: WorldFolder,
    pub(crate) submitted: hybrid_game::hooks::Place,
}

impl ExtraSpawn {
    pub(crate) fn save(
        &mut self,
        at: hybrid_game::hooks::Place,
        dimension: &str,
        data: &SavedDataStore,
        level: &crate::level::LevelState,
        values: &hybrid_game::level::WorldValues,
    ) {
        let spawn = hybrid_storage::level_dat::Spawn {
            dimension: dimension.to_owned(),
            pos: at.pos.map(hybrid_base::math::floor),
            yaw: at.yaw,
            pitch: at.pitch,
        };
        let folder = self.folder.path.clone();
        let defaults = self
            .folder
            .direct
            .then(|| level_overrides_defaults(level, values));
        // Both files belong to this world's save barrier. A failed write keeps it loaded.
        data.writes.submit(
            level.writer(),
            format!("world spawn {}", folder.display()),
            move || {
                use hybrid_storage::files;
                let path = folder.join("level.dat");
                let mut root = files::read_gzip_nbt_or_old(&path)?
                    .ok_or_else(|| std::io::Error::other("missing level.dat for extra world"))?;
                let Some(hybrid_nbt::Tag::Compound(data)) = root.get_mut("Data") else {
                    return Err(std::io::Error::other("missing Data in level.dat"));
                };
                merge_spawn(data, &spawn, true)?;
                if let Some(defaults) = &defaults {
                    write_level_overrides(&folder, defaults, &spawn)?;
                }
                files::write_gzip_nbt(&path, &root, true)
            },
        );
        self.submitted = at;
    }
}

fn merge_spawn(
    data: &mut hybrid_nbt::Compound,
    spawn: &hybrid_storage::level_dat::Spawn,
    dimension: bool,
) -> std::io::Result<()> {
    use hybrid_nbt::{Compound, Tag};
    let mut tag = match data.remove("spawn") {
        Some(Tag::Compound(tag)) => tag,
        None => Compound::new(),
        _ => return Err(std::io::Error::other("invalid spawn compound")),
    };
    if dimension {
        tag.insert("dimension", spawn.dimension.as_str());
    }
    tag.insert("pos", spawn.pos.to_vec());
    tag.insert("yaw", hybrid_base::math::wrap_degrees_f(spawn.yaw));
    tag.insert("pitch", spawn.pitch.clamp(-90.0, 90.0));
    data.insert("spawn", tag);
    Ok(())
}

/// Writes the spawn of a world in a dimension folder into Paper's `level_overrides.dat`,
/// keeping the file's other entries and adding the ones Paper requires from `defaults`.
pub(crate) fn write_level_overrides(
    folder: &Path,
    defaults: &hybrid_nbt::Compound,
    spawn: &hybrid_storage::level_dat::Spawn,
) -> std::io::Result<()> {
    use hybrid_storage::files;
    let path = hybrid_storage::saved_data_path(folder, LEVEL_OVERRIDES);
    let Some(mut root) = files::read_gzip_nbt(&path)? else {
        let mut data = defaults.clone();
        merge_spawn(&mut data, spawn, false)?;
        return hybrid_storage::write_saved_data(folder, LEVEL_OVERRIDES, data);
    };
    let Some(hybrid_nbt::Tag::Compound(data)) = root.get_mut("data") else {
        return Err(std::io::Error::other("missing data in level overrides"));
    };
    for (key, value) in defaults.iter() {
        if data.get(key).is_none() {
            data.insert(key, value.clone());
        }
    }
    merge_spawn(data, spawn, false)?;
    files::write_gzip_nbt(&path, &root, false)
}

/// Region files upgraded at the same time by the upgrade of old worlds: the cores the server
/// may use, at most 4.
pub(crate) fn upgrade_workers() -> usize {
    hybrid_platform::thread::cores().map_or(1, |n| n.get().min(4))
}

/// Worlds of 1.12 to 1.19 become 1.20 worlds first (`storage.upgrade-old-worlds`), then worlds
/// saved before 26.1 get Vanilla's file fixes, before anything of them is read.
pub(crate) fn upgrade_old_world(
    dir: &Path,
    level_name: &str,
    config: &Config,
) -> Result<(), StartError> {
    let upgraded = hybrid_storage::old_world::upgrade_world(
        dir,
        level_name,
        config.server.storage.upgrade_old_worlds,
        upgrade_workers(),
    );
    log_world_fix(level_name, upgraded)?;
    let fixed = hybrid_storage::world_fix::fix_world(dir, level_name);
    log_world_fix(level_name, fixed)
}

/// Logs the upgrades of [`hybrid_storage::old_world`] and the file fixes of
/// [`hybrid_storage::world_fix`] made to `world`; a world they cannot upgrade stops the start.
pub(crate) fn log_world_fix(
    world: &str,
    fixed: std::io::Result<Vec<String>>,
) -> Result<(), StartError> {
    let fixed = fixed.map_err(|e| StartError::Io(format!("world \"{world}\": {e}")))?;
    for line in fixed {
        log::info!("World upgrade: {line}");
    }
    Ok(())
}

/// The extra world with the key `key` stored in `folder`, if it was created before: its own
/// dimension, else the Vanilla dimension of its `environment`, else the first of Vanilla's
/// dimensions saved there (a world a Bukkit server created keeps Vanilla's keys, Paper saves
/// all three).
pub(crate) fn saved_world(
    folder: &Path,
    key: &str,
    environment: Environment,
) -> Result<Option<SavedWorld>, StartError> {
    let Some(saved) = WorldGen::load(folder)? else {
        if folder.join("level.dat").is_file()
            || folder.join("dimensions").is_dir()
            || has_regions(folder)?
        {
            return Err(StartError::Io(format!(
                "missing world settings in {}",
                folder.display()
            )));
        }
        return Ok(None);
    };
    let files = [key, environment.kind()]
        .into_iter()
        .chain(crate::server::VANILLA_DIMENSIONS)
        .find(|d| saved.kind_of(d).is_some());
    let Some(files) = files else {
        return Err(StartError::Io(format!(
            "no matching dimension in {}",
            folder.display()
        )));
    };
    let kind = saved.kind_of(files).unwrap_or_default().to_owned();
    Ok(Some(SavedWorld {
        kind,
        world_gen: saved.renamed(files, key),
        files: files.to_owned(),
    }))
}
