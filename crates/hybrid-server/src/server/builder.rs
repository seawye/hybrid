//! The server builder: its options and the start of a server.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_datapack::LoadedPacks;

mod setup;
use setup::{MemoryHooks, load_config, log_slot, start_compute};

/// Configures and starts a server. Slots are filled here before startup; whatever is not
/// filled gets the built-in implementation.
#[derive(Debug)]
pub struct ServerBuilder {
    dir: PathBuf,
    scheduler: Slot<dyn Scheduler>,
    entity_tracker: Slot<dyn EntityTrackerProvider>,
    chunk_storage: Slot<dyn ChunkStoreProvider>,
    chunk_generator: Slot<dyn ChunkGeneratorProvider>,
    light_engine: Slot<dyn LightEngineProvider>,
    player_data: Slot<dyn PlayerDataStoreProvider>,
    vanilla_pack: VanillaPack,
    network: bool,
    version: String,
    /// The parity harness drives the server (`test-support`).
    pub(super) harness: bool,
    /// The seed streams the parity harness shares with every level (`test-support`).
    pub(super) parity_seeds: Option<Arc<std::sync::Mutex<hybrid_game::seeds::ParitySeeds>>>,
    /// Wraps whatever fills the `chunk-generator` slot (`test-support`).
    pub(super) wrap_generator: Option<GeneratorWrap>,
    memory_release: Option<fn()>,
    thread_memory_release: Option<fn()>,
    allocator_memory: Option<fn() -> crate::budget::AllocatorMemory>,
    worker_heap: Option<fn()>,
    /// [`ServerBuilder::sleep`].
    sleep: bool,
    /// Overrides `plugins.enabled` ([`ServerBuilder::plugins`]).
    plugins: Option<bool>,
    /// [`ServerBuilder::inherit`].
    inherited: Option<hybrid_net::Inherited>,
    /// [`ServerBuilder::adopt`].
    handed: Option<hybrid_net::handover::Package>,
    /// [`ServerBuilder::host`].
    host: crate::Host,
    /// [`ServerBuilder::events`].
    events: crate::events::Events,
    /// [`ServerBuilder::configure`].
    configure: Option<fn(&mut Config)>,
    /// [`ServerBuilder::safe_mode`].
    safe_mode: bool,
}

/// A wrapper around the provider that fills the `chunk-generator` slot.
pub(super) struct GeneratorWrap(pub(super) Box<dyn FnOnce(GeneratorBox) -> GeneratorBox + Send>);

type GeneratorBox = Box<dyn ChunkGeneratorProvider>;

impl std::fmt::Debug for GeneratorWrap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GeneratorWrap")
    }
}

impl ServerBuilder {
    /// A server running in `dir` (config files and worlds).
    pub fn new(dir: impl Into<PathBuf>) -> ServerBuilder {
        ServerBuilder {
            dir: dir.into(),
            scheduler: Slot::new("scheduler"),
            entity_tracker: Slot::new("entity-tracker"),
            chunk_storage: Slot::new("chunk-storage"),
            chunk_generator: Slot::new("chunk-generator"),
            light_engine: Slot::new("light-engine"),
            player_data: Slot::new("player-data"),
            vanilla_pack: VanillaPack::default(),
            network: true,
            harness: false,
            parity_seeds: None,
            wrap_generator: None,
            memory_release: None,
            thread_memory_release: None,
            allocator_memory: None,
            worker_heap: None,
            sleep: false,
            plugins: None,
            inherited: None,
            handed: None,
            host: crate::Host::default(),
            events: crate::events::Events::default(),
            configure: None,
            safe_mode: false,
            version: format!(
                "Hybrid {} (Minecraft {})",
                env!("CARGO_PKG_VERSION"),
                hybrid_data::version::VERSION_ID
            ),
        }
    }

    /// The allocator's way to return freed memory to the system (`malloc_trim`, `mi_collect`):
    /// the server calls it after bursts of work ([`crate::budget::Budget::release_memory`]).
    pub fn memory_release(&mut self, release: fn()) -> &mut Self {
        self.memory_release = Some(release);
        self
    }

    /// The allocator's way to return what the calling thread keeps, for allocators whose
    /// [`ServerBuilder::memory_release`] reaches only the calling thread (`mi_collect`): each
    /// long-lived thread then runs it at its next idle point after every memory release.
    pub fn thread_memory_release(&mut self, release: fn()) -> &mut Self {
        self.thread_memory_release = Some(release);
        self
    }

    /// The allocator hooks given to the builder.
    fn memory_hooks(&self) -> MemoryHooks {
        MemoryHooks {
            release: self.memory_release,
            thread_release: self.thread_memory_release,
            allocator: self.allocator_memory,
            worker_heap: self.worker_heap,
        }
    }

    /// The allocator's way to give the calling thread a heap of its own that no other thread
    /// allocates from (jemalloc: an arena of its own). Compute workers at the idle scheduling
    /// class run it when they start: a worker preempted while it holds its heap's lock then
    /// never holds up a tick thread's allocations ([`crate::budget::Budget::worker_started`]).
    pub fn worker_heap(&mut self, heap: fn()) -> &mut Self {
        self.worker_heap = Some(heap);
        self
    }

    /// The allocator's way to tell what it holds: its pages in use and the freed memory it
    /// keeps for reuse (`hybrid memory`).
    pub fn allocator_memory(
        &mut self,
        memory: fn() -> crate::budget::AllocatorMemory,
    ) -> &mut Self {
        self.allocator_memory = Some(memory);
        self
    }

    /// Lets the server sleep (`performance.sleep`): [`Server::run_or_sleep`] then ends with
    /// [`Ended::Sleep`] once the paused empty server is due, and the caller keeps the listener
    /// until a player logs in. The server binary sets it.
    pub fn sleep(&mut self, on: bool) -> &mut Self {
        self.sleep = on;
        self
    }

    /// Overrides `plugins.enabled` of the configuration (off: the static build that cannot
    /// load plugins).
    pub fn plugins(&mut self, on: bool) -> &mut Self {
        self.plugins = Some(on);
        self
    }

    /// The listening socket (and the connection that woke the server) of a server that slept
    /// in this process, taken over instead of binding.
    pub fn inherit(&mut self, inherited: hybrid_net::Inherited) -> &mut Self {
        self.inherited = Some(inherited);
        self
    }

    /// The version shown in the startup log (default: `Hybrid <version> (Minecraft <id>)`);
    /// the server binary adds its commit.
    pub fn version(&mut self, version: impl Into<String>) -> &mut Self {
        self.version = version.into();
        self
    }

    /// Loads the world with the Vanilla data pack only (`--safeMode`): the way to start a world
    /// whose data packs have registry loading errors, which otherwise stop the start.
    pub fn safe_mode(&mut self, on: bool) -> &mut Self {
        self.safe_mode = on;
        self
    }

    /// What the program around the server lets it do with the process (default: embedded, see
    /// [`crate::Host`]); the server binary passes [`crate::Host::this_program`].
    pub fn host(&mut self, host: crate::Host) -> &mut Self {
        self.host = host;
        self
    }

    /// Sends the server's status events to `sink` ([`crate::ServerEvent`]): the start's
    /// progress, ready, the tunnel, the players, saves, the stop. For embedders with a user
    /// interface of their own (the web shell's page); without it no event is built.
    pub fn events(&mut self, sink: crate::EventSink) -> &mut Self {
        self.events = crate::events::Events::new(sink);
        self
    }

    /// The embedder's changes to the configuration, applied after the files are read and the
    /// defaults adapted to the hardware, at the start and on every reload: defaults of its
    /// target through [`Config::adapt_default`] (keys the operator set stay), values it fixes
    /// by assignment.
    pub fn configure(&mut self, configure: fn(&mut Config)) -> &mut Self {
        self.configure = Some(configure);
        self
    }

    /// Where the Vanilla data pack comes from (default: downloaded once into `cache/`).
    pub fn vanilla_pack(&mut self, pack: VanillaPack) -> &mut Self {
        self.vanilla_pack = pack;
        self
    }

    /// The listening socket and players a previous server process handed over
    /// ([`hybrid_net::handover::Package::inherited`]).
    pub fn adopt(&mut self, package: hybrid_net::handover::Package) -> &mut Self {
        self.handed = Some(package);
        self
    }

    /// Whether the network listens (default `true`). Without it the server only takes
    /// virtual connections ([`Server::open_virtual`]); for tests.
    pub fn network(&mut self, on: bool) -> &mut Self {
        self.network = on;
        self
    }

    /// Fills the `scheduler` slot with an embedded implementation.
    pub fn scheduler(&mut self, scheduler: Box<dyn Scheduler>) -> Result<&mut Self, SlotError> {
        self.scheduler.fill(scheduler, Origin::Embedded)?;
        Ok(self)
    }

    /// Fills the `entity-tracker` slot with an embedded implementation.
    pub fn entity_tracker(
        &mut self,
        provider: Box<dyn EntityTrackerProvider>,
    ) -> Result<&mut Self, SlotError> {
        self.entity_tracker.fill(provider, Origin::Embedded)?;
        Ok(self)
    }

    /// Fills the `chunk-storage` slot with an embedded implementation.
    pub fn chunk_storage(
        &mut self,
        provider: Box<dyn ChunkStoreProvider>,
    ) -> Result<&mut Self, SlotError> {
        self.chunk_storage.fill(provider, Origin::Embedded)?;
        Ok(self)
    }

    /// Fills the `chunk-generator` slot with an embedded implementation.
    pub fn chunk_generator(
        &mut self,
        provider: Box<dyn ChunkGeneratorProvider>,
    ) -> Result<&mut Self, SlotError> {
        self.chunk_generator.fill(provider, Origin::Embedded)?;
        Ok(self)
    }

    /// Fills the `light-engine` slot with an embedded implementation.
    pub fn light_engine(
        &mut self,
        provider: Box<dyn LightEngineProvider>,
    ) -> Result<&mut Self, SlotError> {
        self.light_engine.fill(provider, Origin::Embedded)?;
        Ok(self)
    }

    /// Fills the `player-data` slot with an embedded implementation.
    pub fn player_data(
        &mut self,
        provider: Box<dyn PlayerDataStoreProvider>,
    ) -> Result<&mut Self, SlotError> {
        self.player_data.fill(provider, Origin::Embedded)?;
        Ok(self)
    }

    /// Loads the configuration, starts the threads and creates the worlds.
    pub fn start(self) -> Result<Server, StartError> {
        setup::install_hook();
        let started = hybrid_platform::time::now();
        let memory = self.memory_hooks();
        let events = self.events;
        let mut phases = crate::startup::StartupPhases::new(events.clone());
        crate::startup::log_starting(&self.version);
        let dir = self.dir;
        fs::create_dir_all(&dir).map_err(|e| StartError::io(&dir, &e))?;
        let (config, budget, hardware) =
            load_config(&dir, self.plugins, self.network, self.configure)?;
        setup::raise_limit(&config);
        phases.lap("config");

        // Plugins load first: they register commands, events and slot providers. The Vanilla
        // data pack (downloaded and unpacked on the first start) is prepared meanwhile, once
        // the Open Bukkit Layer and its Java runtime are installed.
        let (plugins, packet_tap, vanilla) =
            crate::plugins::load(&dir, &config, self.vanilla_pack.server_jar(), || {
                crate::net::VanillaRoot::start(&self.vanilla_pack, &dir)
            });
        phases.lap("plugins");
        let (compute, workers) = start_compute(self.scheduler, memory, &config, &budget, &dir)?;
        let mut starting = setup::Starting(Some(compute.clone()));
        phases.lap("pools");
        let tracker_provider = entity_tracker(self.entity_tracker);

        let level_name = config.properties.level_name.clone();
        let level_dir = dir.join(&level_name);
        let session_lock = backup::lock_and_restore(&dir, &level_dir, &config)?;
        crate::worlds::upgrade_old_world(&dir, &level_name, &config)?;
        let layout = crate::world_format::layout(&config);
        let writer = start_writer(&events, &level_dir)?;
        let player_store = player_data(self.player_data, &plugins, &config, &level_dir, &writer)?;
        phases.lap("lock");
        let env = StartEnv {
            config: &config,
            dir: &dir,
            level_name: &level_name,
            level_dir: &level_dir,
            budget: &budget,
            player_store: &player_store,
            writer: &writer,
            layout,
            compute: &compute,
        };
        let vanilla = (&self.vanilla_pack, vanilla, &plugins, self.safe_mode);
        let (prepared, services_keys) = prepare(env, vanilla, self.network, &mut phases)?;
        // The dimensions come from the data packs and `world_gen_settings.dat`; the layout and
        // the format are settled for all of them before a chunk is read.
        let dimensions = prepared.world_gen.dimensions(prepared.packs.as_ref());
        let format_plan = adopt_layout(env, &dimensions)?;
        let chat = chat_settings(&config, services_keys);
        phases.lap("layout");
        let level_setup = level_setup(env, &prepared.worlds);
        let world_players = prepared.worlds.into_iter();
        let packs = prepared.packs.map(Arc::new);
        let pack_set = packs.as_deref();
        let selected = prepared.selected;
        init_behaviour_tags(pack_set, &mut phases);
        let spawn_known = prepared.spawn_known;
        let seed = prepared.world_gen.seed;
        let world_gen = prepared.world_gen.clone();
        let (behaviours, spawn_table) = behaviours_and_spawns(&config, pack_set, &mut phases);
        let (world_format, upgrades) =
            world_format(env, format_plan, &dimensions, pack_set, seed, workers)?;
        phases.lap("world format");
        let builder_slots = BuilderSlots {
            storage: self.chunk_storage,
            generator: self.chunk_generator,
            light: self.light_engine,
            wrap: self.wrap_generator,
        };
        let (io, templates, slots) = fill_slots(
            env,
            builder_slots,
            world_format,
            &plugins,
            packs.as_ref(),
            prepared.world_gen,
            &mut phases,
        )?;

        let global_parts = GlobalParts {
            chat,
            chat_types: prepared.chat_types,
            registries: &prepared.registries,
            language: prepared.language,
            dimensions: &dimensions,
            seed,
            packs: packs.as_ref(),
            data_packs: selected.packs,
            pack_config: selected.config,
            opened_packs: &selected.opened,
            templates,
            plugins,
            packet_tap,
            harness: self.harness,
            version: &self.version,
            host: &self.host,
            level_setup: &level_setup,
            spawn_table: spawn_table.as_ref(),
        };
        let (global, frame, clock, random_sequences) = new_global(env, &mut phases, global_parts)?;
        let (watch, heartbeat) = watch_state(&config);
        let (sender, receiver) = hybrid_platform::thread::mailbox::channel();
        phases.lap("watchdog state");

        let ports = (self.network, self.inherited, self.handed);
        let mut net = start_net(env, prepared.configuration, ports, &global, &frame, &sender)?;
        net.events = events.clone();
        crate::tunnel::apply(&mut net, &config, &dir);
        phases.lap("network");

        let factory_parts = FactoryParts {
            packs: packs.clone(),
            tracker: tracker_provider,
            slots,
            harness: self.harness,
            parity_seeds: self.parity_seeds,
            behaviours,
            random_sequences,
            spawn_table,
            seed,
            format: world_format,
            dimensions: &dimensions,
            world_players,
            world_gen: &world_gen,
            upgrades: &upgrades,
            spawn_known,
        };
        let (factory, worlds) = create_worlds(env, &global, &frame, &mut phases, factory_parts)?;
        let parts = ServerParts {
            dir,
            config,
            hardware,
            compute,
            budget,
            global,
            frame,
            worlds,
            sender,
            receiver,
            clock,
            sleep: self.sleep && self.network,
            heartbeat,
            watch,
            net,
            layout,
            player_store,
            factory,
            world_gen,
            io,
            session_lock,
            events,
            configure: self.configure,
        };
        let server = Server::assemble(parts, &mut phases, started)?;
        starting.0 = None;
        Ok(server)
    }
}

/// What most steps of [`ServerBuilder::start`] read.
#[derive(Clone, Copy)]
struct StartEnv<'a> {
    config: &'a Config,
    dir: &'a std::path::Path,
    level_name: &'a str,
    level_dir: &'a std::path::Path,
    budget: &'a Arc<Budget>,
    player_store: &'a PlayerDataStore,
    writer: &'a FileWriter,
    layout: WorldLayout,
    compute: &'a Compute,
}

/// Fills the `entity-tracker` slot: embedded or the built-in one.
fn entity_tracker(slot: Slot<dyn EntityTrackerProvider>) -> Box<dyn EntityTrackerProvider> {
    let (tracker_provider, origin) = slot
        .take()
        .unwrap_or_else(|| (Box::new(ChunkTrackerProvider), Origin::BuiltIn));
    log_slot("entity-tracker", &origin);
    tracker_provider
}

/// Fills the `player-data` slot (embedded, a plugin's or the built-in files) and opens the
/// store of the server's players.
fn player_data(
    slot: Slot<dyn PlayerDataStoreProvider>,
    plugins: &hybrid_plugin_host::PluginHost,
    config: &Config,
    level_dir: &std::path::Path,
    writer: &FileWriter,
) -> Result<PlayerDataStore, StartError> {
    let plugin = crate::plugins::player_data::take(plugins);
    let (provider, origin): (Box<dyn PlayerDataStoreProvider>, Origin) = match (slot.take(), plugin)
    {
        (Some((_, existing)), Some((id, _))) => {
            return Err(StartError::Slot(SlotError {
                slot: "player-data",
                existing,
                rejected: Origin::Plugin(id),
            }));
        }
        (Some(embedded), None) => embedded,
        (None, Some((id, provider))) => (provider, Origin::Plugin(id)),
        (None, None) => (Box::new(PlayerFilesProvider), Origin::BuiltIn),
    };
    log_slot("player-data", &origin);
    let world = PlayerDataWorld {
        level_name: &config.properties.level_name,
        level_dir,
    };
    let records = provider
        .open(&world)
        .map_err(|e| StartError::Io(format!("cannot open the player data ({origin}): {e}")))?;
    Ok(PlayerDataStore::new(records)
        .with_writer(writer.clone())
        .with_play_time_keys(crate::world_format::play_time_keys(config)))
}

/// Mojang's profile key signers (fetched while the data packs load).
type ServicesKeys = Option<std::thread::JoinHandle<Result<Vec<Vec<u8>>, String>>>;

/// Loads the data packs, the world's settings and its players; meanwhile fetches Mojang's
/// profile key signers.
fn prepare(
    env: StartEnv<'_>,
    vanilla: (
        &VanillaPack,
        crate::net::VanillaRoot,
        &hybrid_plugin_host::PluginHost,
        bool,
    ),
    network: bool,
    phases: &mut crate::startup::StartupPhases,
) -> Result<(crate::net::Prepared, ServicesKeys), StartError> {
    // Mojang's profile key signers are fetched while the data packs load.
    let services_keys = (env.config.properties.online_mode && network)
        .then(|| {
            hybrid_platform::thread::named("Profile keys".to_owned())
                .spawn(|| hybrid_net::services::fetch_profile_keys(Duration::from_secs(10)))
                .ok()
        })
        .flatten();
    let prepared = crate::net::prepare(
        env.config,
        env.dir,
        env.level_dir,
        vanilla,
        env.player_store,
        phases,
    )?;
    Ok((prepared, services_keys))
}

/// Moves the world's dimension folders to the configured layout and plans its format.
fn adopt_layout(
    env: StartEnv<'_>,
    dimensions: &crate::dimensions::Dimensions,
) -> Result<crate::world_format::FormatPlan, StartError> {
    let (level_name, layout) = (env.level_name, env.layout);
    let names: Vec<&str> = dimensions.names().collect();
    let moved = hybrid_storage::layout::adopt_layout(env.dir, level_name, layout, &names)
        .map_err(|e| StartError::Io(format!("world layout of \"{level_name}\": {e}")))?;
    for line in moved {
        log::warn!("storage.layout = {layout:?}: {line}");
    }
    crate::world_format::plan(env.config, env.dir, level_name, dimensions)
}

/// What `level.dat` gets from the server's settings.
fn level_setup(
    env: StartEnv<'_>,
    worlds: &[crate::players::WorldPlayers],
) -> crate::level::LevelSetup {
    let config = env.config;
    crate::level::LevelSetup {
        level_name: env.level_name.to_owned(),
        game_type: crate::players::game_mode_id(config.properties.gamemode),
        hardcore: config.properties.hardcore,
        spawn: worlds
            .first()
            .map_or((hybrid_base::Vec3::ZERO, 0.0), |w| w.level.spawn),
    }
}

/// Gives block behaviour its tags.
fn init_behaviour_tags(packs: Option<&LoadedPacks>, phases: &mut crate::startup::StartupPhases) {
    // Block behaviour reads its tags in every world, also without the noise generator.
    if let Some(packs) = packs {
        hybrid_block::init(packs);
    }
    phases.lap("behaviour tags");
}

/// The block behaviours with the configured redstone implementation, and the installed mob
/// spawn table.
fn behaviours_and_spawns(
    config: &Config,
    packs: Option<&LoadedPacks>,
    phases: &mut crate::startup::StartupPhases,
) -> (
    Arc<hybrid_game::block::Behaviours>,
    Option<Arc<hybrid_game::mob::SpawnTable>>,
) {
    let mut behaviours = hybrid_game::block::Behaviours::vanilla();
    if config.server.redstone.implementation
        == hybrid_config::RedstoneImplementation::AlternateCurrent
    {
        hybrid_game::block::alternate_current_install(&mut behaviours);
    }
    let behaviours = Arc::new(behaviours);
    phases.lap("block behaviours");
    let spawn_table = crate::world_setup::spawn_table(packs).map(Arc::new);
    if let Some(t) = &spawn_table {
        hybrid_game::mob::install_table(Arc::clone(t));
    }
    phases.lap("spawn table");
    (behaviours, spawn_table)
}

/// The format of the worlds (the planned one, converted to at start if asked) and their pending
/// upgrades.
fn world_format(
    env: StartEnv<'_>,
    format_plan: crate::world_format::FormatPlan,
    dimensions: &crate::dimensions::Dimensions,
    packs: Option<&LoadedPacks>,
    seed: i64,
    workers: usize,
) -> Result<(WorldFormat, Arc<hybrid_storage::upgrade::Upgrades>), StartError> {
    let (dir, level_name, layout) = (env.dir, env.level_name, env.layout);
    let world_format = if format_plan.convert_to.is_some() {
        let infos = dimensions
            .iter()
            .map(|(_, d, kind)| {
                crate::world_setup::world_info(
                    packs,
                    layout.dimension_dir(dir, level_name, d),
                    d,
                    kind,
                    seed,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        crate::world_format::convert_on_start(
            format_plan,
            env.config,
            dir,
            level_name,
            &infos,
            workers,
        )
    } else {
        format_plan.format
    };
    if world_format == WorldFormat::Hybrid && env.config.server.plugins.enabled {
        crate::plugins::region_readers::warn_own_format(&dir.join("plugins"), level_name);
    }
    let upgrades = match world_format {
        WorldFormat::Hybrid => hybrid_storage::upgrade::Upgrades::load(&dir.join(level_name))
            .map_err(|e| StartError::Io(format!("world \"{level_name}\": {e}")))?,
        WorldFormat::Anvil => hybrid_storage::upgrade::Upgrades::none(),
    };
    Ok((world_format, upgrades))
}

/// The filled `chunk-storage` slot and how the worlds save.
struct StorageSlot {
    provider: Box<dyn ChunkStoreProvider>,
    built_in: Option<(IoPool, StoreSettings)>,
    save: SaveSettings,
}

/// Starts the writer of small files; it and the IO threads report to one storage health.
fn start_writer(
    events: &crate::events::Events,
    level_dir: &std::path::Path,
) -> Result<FileWriter, StartError> {
    FileWriter::start_with(events.storage_health()).map_err(|e| StartError::io(level_dir, &e))
}

/// Starts the storage IO threads and fills the `chunk-storage` slot.
fn storage(
    env: StartEnv<'_>,
    slot: Slot<dyn ChunkStoreProvider>,
    world_format: WorldFormat,
) -> Result<(IoPool, StorageSlot), StartError> {
    let (config, budget) = (env.config, env.budget);
    let storage_rules = &config.server.storage;
    // One write state for the region stores and the small files.
    let io = IoPool::with_health(
        usize::from(storage_rules.io_threads),
        env.writer.health().clone(),
    )
    .map_err(|e| StartError::Io(format!("cannot start the storage IO threads: {e}")))?;
    crate::budget::hook_storage_threads(budget, &io, env.writer);
    let store_settings = StoreSettings {
        sync: config.properties.sync_chunk_writes,
        read_ahead: storage_rules.read_ahead,
        // Under a memory limit at most 1/32 of it per dimension (32 MiB at 1 GiB).
        read_cache: budget.cache_bytes(1.0 / 32.0, 0, (storage_rules.read_cache as usize) << 20),
        max_open_files: storage_rules.max_open_files as usize,
    };
    let (storage_provider, origin) = slot.take().unwrap_or_else(|| {
        (
            Box::new(RegionStoreProvider {
                format: world_format,
                pool: io.clone(),
                settings: store_settings,
            }),
            Origin::BuiltIn,
        )
    });
    let built_in_storage = matches!(origin, Origin::BuiltIn).then(|| (io.clone(), store_settings));
    let save_settings = SaveSettings {
        dimension: DimensionId(0),
        tick_budget: Duration::from_micros(u64::from(config.server.storage_autosave.tick_budget)),
        min_chunks_per_tick: config.server.storage_autosave.min_chunks_per_tick as usize,
        commit_interval: u64::from(storage_rules.commit_interval) * 20,
        max_backlog: (storage_rules.max_pending_writes as usize) << 20,
        // Under a memory limit 1/32 of it per dimension (32 MiB at 1 GiB).
        max_unsaved_unloaded: budget.cache_bytes(
            1.0 / 32.0,
            budget.memory_plan().min_unsaved_unloaded,
            64 << 20,
        ),
    };
    log_slot("chunk-storage", &origin);
    let storage = StorageSlot {
        provider: storage_provider,
        built_in: built_in_storage,
        save: save_settings,
    };
    Ok((io, storage))
}

/// `StructureTemplateManager`: one cache for world generation, structure blocks and
/// commands, like Vanilla's.
fn templates(
    env: StartEnv<'_>,
    packs: Option<&LoadedPacks>,
) -> Arc<hybrid_worldgen::template::StructureTemplateManager> {
    let templates = Arc::new(
        hybrid_worldgen::template::StructureTemplateManager::for_world(
            packs.map(|p| p.roots().to_vec()).unwrap_or_default(),
            env.level_dir.join("generated"),
        ),
    );
    // Compact templates: 1/128 of a memory limit (8 MiB at 1 GiB), 4 to 16 MiB.
    templates.set_cache_limit(env.budget.cache_bytes(1.0 / 128.0, 4 << 20, 16 << 20));
    templates
}

/// Makes the built-in provider of the `chunk-generator` slot.
fn built_in_generators(
    env: StartEnv<'_>,
    packs: Option<Arc<LoadedPacks>>,
    world_gen: crate::world_setup::WorldGen,
    created: crate::world_setup::GeneratorsByDimension,
    extra: crate::world_setup::ExtraWorldGens,
    templates: Arc<hybrid_worldgen::template::StructureTemplateManager>,
) -> impl FnOnce() -> Box<dyn ChunkGeneratorProvider> + Clone {
    let config = Arc::new(env.config.clone());
    let dense_chunks = env.budget.memory_plan().dense_chunks;
    let worldgen_cache_shift = env.budget.memory_plan().worldgen_cache_shift;
    // Java's own `Math` results for the rare ulp-sensitive decisions (#300): only in the
    // `vanilla` profile, with a runtime already installed; its JVM starts on first use.
    let java_math = (config.profile == Profile::Vanilla)
        .then(|| crate::plugins::java_binary(&env.dir.join("plugins")))
        .flatten()
        .and_then(|java| hybrid_base::jmath::JavaMath::new(&java))
        .map(|t| Arc::new(t) as Arc<dyn hybrid_base::jmath::MathOracle>);
    move || -> Box<dyn ChunkGeneratorProvider> {
        Box::new(crate::world_setup::BuiltInGenerators {
            packs,
            world_gen,
            created,
            extra: Arc::clone(&extra),
            templates: Arc::clone(&templates),
            config: Arc::clone(&config),
            dense_chunks,
            worldgen_cache_shift,
            java_math: java_math.clone(),
        })
    }
}

/// Fills the `chunk-generator` slot: embedded, a plugin's or the built-in one; wrapped and with
/// the plugins' chunk populators.
fn chunk_generator(
    slot: Slot<dyn ChunkGeneratorProvider>,
    wrap_generator: Option<GeneratorWrap>,
    plugins: &hybrid_plugin_host::PluginHost,
    built_in_generators: impl FnOnce() -> Box<dyn ChunkGeneratorProvider> + Clone,
) -> Result<Box<dyn ChunkGeneratorProvider>, StartError> {
    let (generator_provider, origin): (Box<dyn ChunkGeneratorProvider>, Origin) = match slot.take()
    {
        Some((embedded, origin)) => {
            if let Some((id, _)) =
                crate::plugins::chunk_generator::take_chunk_generator(plugins, built_in_generators)
            {
                return Err(StartError::Slot(SlotError {
                    slot: "chunk-generator",
                    existing: origin,
                    rejected: Origin::Plugin(id),
                }));
            }
            (embedded, origin)
        }
        None => match crate::plugins::chunk_generator::take_chunk_generator(
            plugins,
            built_in_generators.clone(),
        ) {
            Some((id, provider)) => (Box::new(provider), Origin::Plugin(id)),
            None => (built_in_generators(), Origin::BuiltIn),
        },
    };
    let generator_provider = match wrap_generator {
        Some(GeneratorWrap(wrap)) => wrap(generator_provider),
        None => generator_provider,
    };
    // Plugin chunk populators run after the steps of whichever generator fills the slot.
    let generator_provider =
        crate::plugins::with_populators(generator_provider, plugins.chunk_populators());
    log_slot("chunk-generator", &origin);
    Ok(generator_provider)
}

/// The executors of the worlds' chunk work: for plain worlds and for worlds whose generator
/// runs plugin code.
type Executors = (
    Arc<crate::world_setup::ComputeExecutor>,
    Arc<crate::world_setup::ComputeExecutor>,
);

/// Makes the [`Executors`].
fn executors(compute: &Compute, budget: &Arc<Budget>) -> Executors {
    let executor = Arc::new(crate::world_setup::ComputeExecutor::new(
        compute.clone(),
        Arc::clone(budget),
        false,
    ));
    let plugin_executor = Arc::new(crate::world_setup::ComputeExecutor::new(
        compute.clone(),
        Arc::clone(budget),
        true,
    ));
    (executor, plugin_executor)
}

/// The slots of the builder that [`fill_slots`] fills.
struct BuilderSlots {
    storage: Slot<dyn ChunkStoreProvider>,
    generator: Slot<dyn ChunkGeneratorProvider>,
    light: Slot<dyn LightEngineProvider>,
    wrap: Option<GeneratorWrap>,
}

/// The filled world slots and the shared parts of the worlds' generators.
struct Slots {
    storage: StorageSlot,
    terrains: crate::world_setup::GeneratorsByDimension,
    extra_gens: crate::world_setup::ExtraWorldGens,
    generator: Box<dyn ChunkGeneratorProvider>,
    light: Box<dyn LightEngineProvider>,
    executors: Executors,
}

/// Fills the `chunk-storage`, `chunk-generator` and `light-engine` slots; also the storage IO
/// threads and the structure templates.
fn fill_slots(
    env: StartEnv<'_>,
    builder: BuilderSlots,
    world_format: WorldFormat,
    plugins: &hybrid_plugin_host::PluginHost,
    packs: Option<&Arc<LoadedPacks>>,
    world_gen: crate::world_setup::WorldGen,
    phases: &mut crate::startup::StartupPhases,
) -> Result<
    (
        IoPool,
        Arc<hybrid_worldgen::template::StructureTemplateManager>,
        Slots,
    ),
    StartError,
> {
    let (io, storage) = storage(env, builder.storage, world_format)?;
    let terrains = crate::world_setup::GeneratorsByDimension::default();
    let extra_gens = crate::world_setup::ExtraWorldGens::default();
    log::info!("World format: {}", world_format.name());
    let templates = templates(env, packs.map(Arc::as_ref));
    phases.lap("templates");
    let built_in_generators = built_in_generators(
        env,
        packs.cloned(),
        world_gen,
        Arc::clone(&terrains),
        Arc::clone(&extra_gens),
        Arc::clone(&templates),
    );
    let generator = chunk_generator(
        builder.generator,
        builder.wrap,
        plugins,
        built_in_generators,
    )?;
    let (light, origin) = builder
        .light
        .take()
        .unwrap_or_else(|| (Box::new(BfsLightEngineProvider), Origin::BuiltIn));
    log_slot("light-engine", &origin);
    phases.lap("slots");
    let executors = executors(env.compute, env.budget);
    let slots = Slots {
        storage,
        terrains,
        extra_gens,
        generator,
        light,
        executors,
    };
    Ok((io, templates, slots))
}

/// What [`Global`] is made of besides the configuration.
struct GlobalParts<'a> {
    chat: hybrid_game::player::ChatSettings,
    chat_types: crate::global::ChatTypes,
    registries: &'a std::collections::BTreeMap<String, Vec<String>>,
    language: hybrid_protocol::text::Language,
    dimensions: &'a crate::dimensions::Dimensions,
    seed: i64,
    packs: Option<&'a Arc<LoadedPacks>>,
    data_packs: crate::packs::DataPacks,
    pack_config: hybrid_datapack::repository::DataPackConfig,
    opened_packs: &'a [hybrid_datapack::OpenedPack],
    templates: Arc<hybrid_worldgen::template::StructureTemplateManager>,
    plugins: hybrid_plugin_host::PluginHost,
    packet_tap: Arc<hybrid_protocol::tap::PacketTap>,
    harness: bool,
    version: &'a str,
    host: &'a crate::Host,
    level_setup: &'a crate::level::LevelSetup,
    spawn_table: Option<&'a Arc<hybrid_game::mob::SpawnTable>>,
}

/// The shared random sequences of the worlds and `/random`.
type RandomSequences = Arc<std::sync::Mutex<hybrid_game::random_sequences::RandomSequences>>;

/// Builds the commands, the game data and the level state, and [`Global`] of them, and loads
/// the game systems; also its clock and the random sequences. Registry loading errors of the
/// data packs stop the start, like Vanilla's.
fn new_global(
    env: StartEnv<'_>,
    phases: &mut crate::startup::StartupPhases,
    parts: GlobalParts<'_>,
) -> Result<
    (
        Arc<Global>,
        Arc<crate::frame::Frame>,
        Clock,
        RandomSequences,
    ),
    StartError,
> {
    let (config, dir, level_dir) = (env.config, env.dir, env.level_dir);
    let packs = parts.packs.map(Arc::as_ref);
    let clock = Clock::new();
    let max_players = usize::try_from(config.properties.max_players).unwrap_or(0);
    let mut commands = crate::commands::build_dispatcher(command_limits(config), config);
    crate::plugins::command_tree::register_with_host(
        &mut commands,
        &parts.plugins.command_trees(),
        &parts.plugins,
        hybrid_command_exec::syntax::CommandId::Plugin,
    );
    phases.lap("commands");
    let game = Arc::new(crate::packs::checked_game_data(packs, parts.opened_packs)?);
    let game_slot = crate::global::GameSlot::new(Arc::clone(&game));
    phases.lap("game data");
    let recipes_packet = hybrid_protocol::SharedPacket::of(&game.recipes.update_packet());
    phases.lap("recipe packet");
    let level = crate::level::LevelState::load(
        level_dir,
        packs,
        crate::survival::difficulty(config.properties.difficulty),
        parts.level_setup,
        env.writer.clone(),
    );
    level.set_data_configuration(&parts.pack_config, Some(&parts.data_packs.features));
    phases.lap("level state");
    // `MinecraftServer.randomSequences`: shared by all worlds and `/random`, restored from
    // the saved data with the game systems before the first tick.
    let random_sequences = Arc::new(std::sync::Mutex::new(
        hybrid_game::random_sequences::RandomSequences::new(parts.seed),
    ));
    let server_icon = crate::admin::server_icon_png(dir, &config.properties.level_name);
    let extra_worlds: Vec<&str> = config
        .extra_worlds
        .iter()
        .map(|w| w.name.as_str())
        .collect();
    let operator = crate::operator::OperatorState::load(dir, &extra_worlds);
    let global = Arc::new_cyclic(|this| Global {
        roster: crate::global::Roster {
            players: PlayerList::new(max_players),
            access: crate::access::Access::load(
                dir,
                config.properties.white_list,
                config.properties.op_permission_level,
                config.properties.enforce_whitelist,
            ),
            network_ids: Arc::new(NetworkIds::new()),
            chat: parts.chat,
            chat_types: parts.chat_types,
            online_mode: config.properties.online_mode,
            force_game_mode: config.properties.force_gamemode,
        },
        world: crate::global::WorldState {
            level,
            dimensions: parts.dimensions.clone(),
            seed: parts.seed,
            registries: parts.registries.clone(),
            extra_data: config.server.storage.extra_data,
            game_data: game_slot,
            recipes_packet: std::sync::RwLock::new(recipes_packet),
            templates: parts.templates,
            spawn_protection: config.properties.spawn_protection.into(),
            allow_flight: config.properties.allow_flight,
        },
        systems: crate::global::Systems {
            game: crate::systems::GameSystems::new(
                level_dir.to_path_buf(),
                u8::try_from(config.properties.function_permission_level).unwrap_or(2),
                Arc::clone(&random_sequences),
            ),
            packs: parts
                .data_packs
                .with_loaded(parts.packs.cloned(), parts.harness),
            commands: std::sync::RwLock::new(Arc::new(commands)),
        },
        ticking: crate::global::Ticking {
            clock,
            tick_rate: std::sync::Mutex::new(TickRateManager::default()),
            tick_times: std::sync::Mutex::new(crate::tick_rate::TickTimes::default()),
        },
        diagnostics: crate::global::ServerDiagnostics {
            stats: crate::diagnostics::Diagnostics::new(),
            session: crate::session_recording::Recorder::new(
                config
                    .server
                    .debug
                    .session_recording
                    .then(|| dir.join(&config.server.debug.session_recording_dir)),
                config.server.debug.session_checkpoint_minutes,
                config.server.debug.session_max_minutes,
                config,
            ),
            own_interventions: std::sync::atomic::AtomicU64::new(0),
        },
        plugin: crate::global::PluginParts::new(
            config.server.proxy.bungeecord || !config.server.proxy.velocity_secret.is_empty(),
            parts.plugins,
            parts.packet_tap,
        ),
        edge: crate::global::Edge {
            bedrock: std::sync::OnceLock::new(),
            connections: std::sync::OnceLock::new(),
            version: parts.version.to_owned(),
            motd: std::sync::Mutex::new(None),
            server_data: std::sync::RwLock::new(crate::admin::server_data(
                hybrid_protocol::text::Component::text(config.properties.motd.clone()),
                server_icon.clone(),
            )),
            server_icon,
            language: {
                let language = Arc::new(parts.language);
                hybrid_game::player::install_language(Arc::clone(&language));
                language
            },
            broadcast_console_to_ops: config.properties.broadcast_console_to_ops,
            broadcast_rcon_to_ops: config.properties.broadcast_rcon_to_ops,
        },
        host: parts.host.clone(),
        this: this.clone(),
    });
    phases.lap("global");
    let frame = crate::frame::Frame::new(&global, operator);
    let services = crate::plugins::services(&frame, env.compute, config, dir, env.player_store);
    global.plugin.plugins.set_server(Arc::new(services));
    if let Some(packs) = packs {
        global
            .systems
            .game
            .set_tags(crate::packs::registry_tags(packs));
    }
    phases.lap("registry tags");
    global.systems.game.set_spawn(parts.level_setup.spawn.0);
    if let Some(table) = parts.spawn_table {
        let _ = global.systems.game.mob_spawns.set(Arc::clone(table));
    }
    crate::commands::load_game_systems(&global.parts(), &*frame, parts.opened_packs);
    phases.lap("game systems");
    crate::commands::install_map_explorer(&global.parts());
    crate::commands::install_local_time();
    phases.lap("map explorer");
    Ok((global, frame, clock, random_sequences))
}

/// The watchdog's state with the server thread's heartbeat registered.
fn watch_state(config: &Config) -> (Arc<WatchState>, Arc<Heartbeat>) {
    let watch = Arc::new(WatchState::new(
        config.server.watchdog.early_warning_after.get(),
        config.server.watchdog.warning_interval,
    ));
    let heartbeat = Arc::new(Heartbeat::new("Server thread"));
    watch.register(Arc::clone(&heartbeat));
    (watch, heartbeat)
}

/// Opens the port (or takes over the inherited or handed over one) and wires the network to
/// the server.
fn start_net(
    env: StartEnv<'_>,
    configuration: hybrid_net::ConfigurationData,
    (network, inherited, handed): (
        bool,
        Option<hybrid_net::Inherited>,
        Option<hybrid_net::handover::Package>,
    ),
    global: &Arc<Global>,
    frame: &Arc<crate::frame::Frame>,
    sender: &Sender<ServerMsg>,
) -> Result<NetState, StartError> {
    let (config, budget) = (env.config, env.budget);
    let plugin_frame: Arc<dyn crate::plugins::PluginFrame> =
        Arc::<crate::frame::Frame>::clone(frame);
    // The port opens before the worlds are built and a new world searches its spawn: the
    // server list answers at once, and a client that connects meanwhile waits in the login
    // until the first tick, which runs after the spawn is ready, the plugins are enabled and
    // queued commands and `#minecraft:load` wait, all in the order of a start without it.
    let net = NetState::start(
        config,
        env.dir,
        configuration,
        (network, inherited),
        global.roster.chat.enforce_secure,
        Arc::clone(&global.edge.language),
        Arc::clone(&global.plugin.packet_tap),
        match config.server.threads.network {
            0 => budget.limits().default_network_threads(),
            n => usize::from(n),
        },
        (
            budget.thread_release().is_some().then(|| {
                // Weak: the budget keeps the network's idle waker (a runtime handle), so a
                // strong reference from the runtime's park hook would keep both alive after
                // the server.
                let budget = Arc::downgrade(budget);
                hybrid_net::IdleHook(Arc::new(move || {
                    if let Some(budget) = budget.upgrade() {
                        budget.release_thread_memory();
                    }
                }))
            }),
            Some(crate::plugins::server_ping::hook(&plugin_frame)),
        ),
        // One core: the writers frame and compress after the tick, not in the middle of it.
        budget.scarce().then(Arc::default),
        handed,
    )?;
    let _ = global.edge.connections.set(net.network.connections());
    if budget.thread_release().is_some() {
        budget.add_idle_waker(net.network.idle_waker());
    }
    if !config.properties.online_mode {
        log::warn!("**** SERVER IS RUNNING IN OFFLINE/INSECURE MODE!");
    }
    if let Some((frontend, _)) = &net.bedrock {
        let forms = frontend.forms();
        let forms_frame = Arc::downgrade(&plugin_frame);
        forms.set_handler(Arc::new(crate::plugins::BedrockForms(forms_frame)));
        let _ = global.edge.bedrock.set(forms);
    }
    let wake = sender.clone();
    net.network.set_arrival_waker(Box::new(move || {
        let _ = wake.send(ServerMsg::Arrivals);
    }));
    Ok(net)
}

/// The slots and shared parts the [`crate::worlds::WorldFactory`] is made of, and what the
/// worlds of the start are built with besides it.
struct FactoryParts<'a> {
    packs: Option<Arc<LoadedPacks>>,
    tracker: Box<dyn EntityTrackerProvider>,
    slots: Slots,
    harness: bool,
    parity_seeds: Option<Arc<std::sync::Mutex<hybrid_game::seeds::ParitySeeds>>>,
    behaviours: Arc<hybrid_game::block::Behaviours>,
    random_sequences: RandomSequences,
    spawn_table: Option<Arc<hybrid_game::mob::SpawnTable>>,
    seed: i64,
    format: WorldFormat,
    dimensions: &'a crate::dimensions::Dimensions,
    world_players: std::vec::IntoIter<crate::players::WorldPlayers>,
    world_gen: &'a crate::world_setup::WorldGen,
    upgrades: &'a Arc<hybrid_storage::upgrade::Upgrades>,
    spawn_known: bool,
}

/// Makes the world factory and builds the worlds of the dimensions, finds the initial spawn of
/// a new world and prepares the dimensions.
fn create_worlds(
    env: StartEnv<'_>,
    global: &Arc<Global>,
    frame: &Arc<crate::frame::Frame>,
    phases: &mut crate::startup::StartupPhases,
    parts: FactoryParts<'_>,
) -> Result<(crate::worlds::WorldFactory, Vec<ServerWorld>), StartError> {
    let (config, dir, level_name, budget) = (env.config, env.dir, env.level_name, env.budget);
    let (seed, world_format) = (parts.seed, parts.format);
    crate::startup::log_preparing(level_name);
    let packs = parts.packs;
    let slots = parts.slots;
    let biomes = crate::world_setup::biomes(packs.as_deref());
    let factory = crate::worlds::WorldFactory {
        trees: {
            let trees =
                crate::world_setup::tree_features(packs.as_deref(), biomes.as_deref(), seed);
            if let Some(trees) = &trees {
                let _ = global.plugin.trees.set(Arc::clone(trees));
            }
            phases.lap("tree features");
            trees
        },
        packs: packs.clone(),
        biomes,
        tracker: parts.tracker,
        storage: slots.storage.provider,
        built_in_storage: slots.storage.built_in,
        generator: slots.generator,
        light: slots.light,
        executor: slots.executors.0 as Arc<dyn hybrid_world::chunks::Executor>,
        plugin_executor: slots.executors.1 as Arc<dyn hybrid_world::chunks::Executor>,
        compression: crate::world_format::anvil_compression(config),
        own_level: i32::from(config.server.storage.compression_level),
        save: slots.storage.save,
        scarce: budget.scarce(),
        memory_limit: budget.limits().memory,
        memory_plan: *budget.memory_plan(),
        harness: parts.harness,
        parity_seeds: parts.parity_seeds,
        behaviours: parts.behaviours,
        terrains: slots.terrains,
        extra_gens: slots.extra_gens,
        writer: env.writer.clone(),
        random_sequences: parts.random_sequences,
        fluid_shapes: Arc::default(),
        spawn_table: parts.spawn_table,
        seed,
    };
    let (dimensions, mut world_players) = (parts.dimensions, parts.world_players);
    let (world_gen, spawn_known) = (parts.world_gen, parts.spawn_known);
    let mut worlds = Vec::with_capacity(dimensions.len());
    let mut generators_stored = false;
    let mut plugin_overworld = false;
    for (id, dimension, kind) in dimensions.iter() {
        let players = world_players
            .next()
            .ok_or_else(|| StartError::Io("world setup missing".to_owned()))?;
        let generation = config.world_rules(dimension).generation;
        let bukkit = crate::generator_choice::bukkit_world_name(level_name, dimension)
            .and_then(|name| crate::generator_choice::bukkit_yml(dir, &name));
        let (generator, store) = crate::generator_choice::resolve(
            dimension,
            crate::generator_choice::stored(&global.world.level, env.level_dir, dimension),
            crate::generator_choice::configured(&generation, None, bukkit.as_deref()),
            !spawn_known,
            generation.switch,
        )
        .map_err(StartError::Io)?;
        if store {
            global.world.level.set_generator(dimension, &generator);
            generators_stored = true;
        }
        if worlds.is_empty() {
            plugin_overworld = crate::generator_choice::is_plugin(&generator);
        }
        let place = crate::worlds::WorldPlace {
            dir: env.layout.dimension_dir(dir, level_name, dimension),
            seed: world_gen.seed_of(dimension),
            format: world_format,
            upgrades: Arc::clone(parts.upgrades),
            world_gen,
            name: level_name,
            generator,
            keep_without_generator: spawn_known && !dimension.starts_with("minecraft:"),
        };
        worlds.push(factory.build(
            global,
            frame,
            config,
            id,
            (dimension, kind),
            &place,
            players,
        )?);
        phases.lap("build world");
    }
    // An existing world stores its choice at once; a new one with its first save, which
    // also writes its spawn (`level.dat` without a spawn makes the next start search one).
    if generators_stored && spawn_known {
        global.world.level.save_level_dat();
    }
    if !spawn_known {
        startup::initial_spawn(
            &mut worlds,
            global,
            world_gen.flat_spawn_height(),
            plugin_overworld,
        );
    }
    phases.lap("initial spawn");
    startup::prepare_dimensions(&mut worlds, global);
    phases.lap("prepare levels");
    Ok((factory, worlds))
}

/// Hands the worlds to their owner: the server thread, or a thread each when the dimensions
/// tick in parallel.
fn attach_worlds(
    parallel: bool,
    worlds: Vec<ServerWorld>,
    compute: &Compute,
    budget: &Arc<Budget>,
    global: &Arc<Global>,
    sender: &Sender<ServerMsg>,
    watch: &WatchState,
) -> Result<(Worlds, Routes), StartError> {
    let mut owned = if parallel {
        log::info!("Dimensions tick in parallel");
        Worlds::Parallel(Vec::with_capacity(worlds.len()))
    } else {
        log::info!("Dimensions tick sequentially");
        Worlds::Sequential(Vec::with_capacity(worlds.len()))
    };
    let routes = Arc::new(std::sync::RwLock::new(Vec::with_capacity(worlds.len())));
    for world in worlds {
        attach_world(
            &mut owned, &routes, world, compute, budget, global, sender, watch,
        )?;
    }
    Ok((owned, routes))
}

/// What the [`Server`] is made of.
struct ServerParts {
    dir: PathBuf,
    config: Config,
    hardware: crate::hardware::Hardware,
    compute: Compute,
    budget: Arc<Budget>,
    global: Arc<Global>,
    frame: Arc<crate::frame::Frame>,
    worlds: Vec<ServerWorld>,
    sender: Sender<ServerMsg>,
    receiver: Receiver<ServerMsg>,
    clock: Clock,
    /// [`ServerBuilder::sleep`] with the network on.
    sleep: bool,
    heartbeat: Arc<Heartbeat>,
    watch: Arc<WatchState>,
    net: NetState,
    layout: WorldLayout,
    player_store: PlayerDataStore,
    factory: crate::worlds::WorldFactory,
    world_gen: crate::world_setup::WorldGen,
    io: IoPool,
    session_lock: hybrid_platform::fs::File,
    events: crate::events::Events,
    configure: Option<fn(&mut Config)>,
}

impl Server {
    /// Attaches the worlds, starts the watchdog and makes the server of `parts`, then takes the
    /// last steps of the start.
    fn assemble(
        parts: ServerParts,
        phases: &mut crate::startup::StartupPhases,
        started: Instant,
    ) -> Result<Server, StartError> {
        let parallel = parts.config.server.tick.parallel_dimensions;
        let (compute, budget, global, frame) =
            (parts.compute, parts.budget, parts.global, parts.frame);
        let (sender, watch) = (parts.sender, parts.watch);
        let (worlds, routes) = attach_worlds(
            parallel,
            parts.worlds,
            &compute,
            &budget,
            &global,
            &sender,
            &watch,
        )?;
        phases.lap("attach worlds");

        let watchdog = Watchdog::start(
            Arc::clone(&watch),
            parts.clock,
            parts.config.properties.max_tick_time,
            crash::emergency_save(Arc::clone(&routes), Arc::clone(&global), Arc::clone(&frame)),
            crash::EMERGENCY_SAVE_TIME,
        )
        .map_err(|e| StartError::io(&parts.dir, &e))?;

        let (clicks, menu_clicks) = hybrid_platform::thread::mailbox::channel();
        let _ = global.plugin.item_stacks.containers.clicks.set(clicks);
        let mut server = Server {
            menu_clicks,
            dir: parts.dir,
            config: parts.config,
            hardware: parts.hardware,
            compute,
            budget,
            global,
            frame,
            worlds,
            routes,
            sender,
            receiver: parts.receiver,
            global_queue: VecDeque::new(),
            remote_menus: Vec::new(),
            tick_count: 0,
            next_tick: 0,
            empty_ticks: 0,
            memory_settle_ticks: 0,
            generators_released: true,
            sleep: idle::Sleep::new(parts.sleep),
            last_join_hint: None,
            warmed_up: false,
            ticks_until_autosave: 0,
            average_tick_nanos: 0.0,
            last_tick_nanos: 0,
            tick_log: open_tick_log(),
            running: true,
            crashed: None,
            heartbeat: parts.heartbeat,
            watch,
            watchdog: Some(watchdog),
            net: Some(parts.net),
            test_bots: Vec::new(),
            plugin_reload: None,
            dupe_waiting: Vec::new(),
            joins_this_tick: 0,
            pre_logins: None,
            layout: parts.layout,
            player_store: parts.player_store,
            factory: parts.factory,
            extra_locks: hybrid_base::hash::FxHashMap::default(),
            preparing: hybrid_base::hash::FxHashMap::default(),
            world_gen: parts.world_gen,
            next_backup: hybrid_platform::time::now(),
            backup: None,
            io: parts.io,
            events: parts.events,
            players_seen: crate::events::PlayersSeen::default(),
            configure: parts.configure,
            _session_lock: parts.session_lock,
        };
        server.finish_start(phases);
        phases.log();
        crate::startup::log_done(started);
        server.events.emit(|| crate::ServerEvent::Ready);
        // Loading the data packs and worlds peaks well above what stays.
        server.release_memory_soon();
        Ok(server)
    }

    /// The last steps of the start: backups, autosave, remote consoles, extra worlds, plugins
    /// and test bots.
    fn finish_start(&mut self, phases: &mut crate::startup::StartupPhases) {
        self.init_backups();
        self.ticks_until_autosave = self.autosave_interval();
        let _ = self.frame.handle.set(self.handle());
        if let Some(net) = &self.net {
            crate::admin::start_rcon(&self.config, &net.network, self.handle());
            crate::admin::start_query(&self.config, &net.network, Arc::clone(&net.query));
        }
        let dims = &self.global.world.dimensions;
        let default_keys: Vec<&str> = dims
            .worlds()
            .filter(|&w| dims.folder(w).is_none())
            .filter_map(|w| dims.name(w))
            .collect();
        crate::worlds::uncover_own_folder_worlds(
            &self.dir,
            &self.config.properties.level_name,
            &default_keys,
        );
        self.open_extra_worlds();
        let global = Arc::clone(&self.global);
        global
            .plugin
            .plugins
            .enable_all(&mut lent::LentWorlds::new(self));
        phases.lap("extra worlds, plugins");
        let bots = self.config.server.debug.test_bots;
        if bots > 0
            && let Some(opener) = self.virtual_opener()
        {
            log::warn!("Starting {bots} test bot(s) (debug.test-bots); not for production use");
            self.test_bots = crate::test_bot::uuids(bots);
            crate::test_bot::spawn(&opener, bots);
        }
        phases.lap("finish");
    }
}
