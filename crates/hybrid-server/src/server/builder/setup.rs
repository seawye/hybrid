//! The first steps of a start: the configuration with the hardware budget, and the compute pool.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_config::VanillaOr;
use hybrid_data::names;

/// The allocator's hooks of the builder ([`ServerBuilder::memory_release`],
/// [`ServerBuilder::thread_memory_release`], [`ServerBuilder::allocator_memory`]).
#[derive(Clone, Copy)]
pub(super) struct MemoryHooks {
    pub(super) release: Option<fn()>,
    pub(super) thread_release: Option<fn()>,
    pub(super) allocator: Option<fn() -> crate::budget::AllocatorMemory>,
    pub(super) worker_heap: Option<fn()>,
}

/// Loads the configuration and the hardware budget, and checks the EULA.
pub(super) fn load_config(
    dir: &std::path::Path,
    plugins: Option<bool>,
    network: bool,
    configure: Option<fn(&mut Config)>,
) -> Result<(Config, Arc<Budget>, crate::hardware::Hardware), StartError> {
    log::info!("Loading properties");
    let mut config = Config::load(dir)?;
    crate::embedded_config(&mut config);
    if let Some(on) = plugins {
        config.server.plugins.enabled = on;
    }
    if config.profile == Profile::Vanilla {
        log::info!("Using profile {}", config.profile);
    } else {
        log::info!(
            "Using profile {}: {}. Set profile = \"vanilla\" for the most exact Vanilla \
             behaviour.",
            config.profile,
            config.profile.summary()
        );
    }
    let (budget, hardware) = crate::hardware::Hardware::setup(dir, &mut config, network);
    if let Some(configure) = configure {
        configure(&mut config);
    }
    if let VanillaOr::Value(distance) = config
        .world_rules(names::dimension::OVERWORLD)
        .distances
        .simulation_distance
    {
        log::info!(
            "Simulation distance {distance} (performance.distances.simulation-distance); \
             set it to \"vanilla\" to use simulation-distance={} of server.properties",
            config.properties.simulation_distance
        );
    }
    if !crate::embedded() && !crate::eula::check(dir).map_err(|e| StartError::io(dir, &e))? {
        return Err(StartError::Eula(crate::eula::file(dir)));
    }
    Ok((config, budget, hardware))
}

/// Installs the allocator's hooks and fills the `scheduler` slot; also the number of compute
/// workers.
pub(super) fn start_compute(
    scheduler: Slot<dyn Scheduler>,
    memory: MemoryHooks,
    config: &Config,
    budget: &Arc<Budget>,
    dir: &std::path::Path,
) -> Result<(Compute, usize), StartError> {
    // One worker per core at a lower OS priority: the tick threads take a core whenever they
    // need one, generation gets every core they leave.
    if let Some(release) = memory.release {
        budget.set_memory_release(release);
    }
    budget.set_thread_memory_release(memory.thread_release.unwrap_or(|| {}));
    if let Some(heap) = memory.worker_heap {
        budget.set_worker_heap(heap);
    }
    if let Some(allocator) = memory.allocator {
        budget.set_allocator_memory(allocator);
    }
    log::debug!("Hardware budget: {}", budget.describe());
    let workers = match config.server.threads.compute {
        0 => budget.default_workers(),
        n => usize::from(n),
    };
    let (scheduler, origin) = if let Some(filled) = scheduler.take() {
        filled
    } else {
        // Tick helpers for the parallel tick phases: one per core besides the tick
        // thread, at the tick threads' priority (the workers run below it).
        let phase_threads = match config.server.threads.tick_phases {
            0 => budget.limits().default_workers(),
            n => usize::from(n),
        };
        let pool =
            ComputePool::with_budget(workers, phase_threads.saturating_sub(1), Arc::clone(budget))
                .map_err(|e| StartError::io(dir, &e))?;
        (Box::new(pool) as Box<dyn Scheduler>, Origin::BuiltIn)
    };
    log_slot(
        &format!("scheduler ({} compute workers)", scheduler.workers()),
        &origin,
    );
    let compute = Compute::new(Arc::from(scheduler))
        .with_phase_threads(usize::from(config.server.threads.tick_phases));
    Ok((compute, workers))
}

pub(super) fn install_hook() {
    if !crate::embedded() {
        crash::install_hook();
    }
}
pub(super) fn raise_limit(config: &Config) {
    if !crate::embedded() {
        crate::open_files::raise(config.properties.max_players);
    }
}

/// The running server takes over pool shutdown only after assembly succeeds.
pub(super) struct Starting(pub(super) Option<Compute>);
impl Drop for Starting {
    fn drop(&mut self) {
        if let Some(compute) = self.0.take() {
            compute.scheduler().shutdown();
        }
    }
}

/// Logs what fills the slot `name`: the built-in implementation only at debug level.
pub(super) fn log_slot(name: &str, origin: &Origin) {
    let level = if *origin == Origin::BuiltIn {
        log::Level::Debug
    } else {
        log::Level::Info
    };
    log::log!(level, "Slot {name}: {origin}");
}

/// Fills the `player-data` slot (embedded, a plugin's or the built-in files) and opens the
/// store of the server's players.
pub(super) fn player_data(
    (slot, plugins, builtin_chunks): (
        Slot<dyn PlayerDataStoreProvider>,
        &hybrid_plugin_host::PluginHost,
        bool,
    ),
    config: &Config,
    base: &std::path::Path,
    events: &crate::events::Events,
) -> Result<(FileWriter, PlayerDataStore), StartError> {
    let level_dir = &base.join(&config.properties.level_name);
    let mut writer = start_writer(events, level_dir)?;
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
    let records = if builtin_chunks && matches!(origin, Origin::BuiltIn) {
        writer.enable_journal(base, level_dir);
        let j = writer
            .journal()
            .cloned()
            .ok_or_else(|| StartError::Io("missing journal".into()))?;
        let files = hybrid_storage::player_data::PlayerFiles::journaled(level_dir, j);
        files
            .create_data_dir()
            .map_err(|e| StartError::Io(format!("cannot create the player data folder: {e}")))?;
        std::sync::Arc::new(files)
            as std::sync::Arc<dyn hybrid_storage::player_data::PlayerRecordStore>
    } else {
        provider
            .open(&world)
            .map_err(|e| StartError::Io(format!("cannot open the player data ({origin}): {e}")))?
    };
    let players = PlayerDataStore::new(records)
        .with_writer(writer.clone())
        .with_play_time_keys(crate::world_format::play_time_keys(config));
    Ok((writer, players))
}
