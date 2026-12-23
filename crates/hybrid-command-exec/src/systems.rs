//! Server-wide game systems around the simulation: the scoreboard, command storage, data pack
//! functions and advancements, scheduled functions, random sequences, stopwatches and the
//! profilers. Each sits behind its own lock, held only for one command's change. The
//! scoreboard, the command storage and the scheduled functions are the world's saved data.

use hybrid_data::names;
use hybrid_plugin_host::lockcheck::{CheckedMutex, CheckedMutexGuard, CheckedRwLock};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, MutexGuard, PoisonError};

use hybrid_base::Vec3;
use hybrid_game::advancements::Advancements;
use hybrid_game::scoreboard::Scoreboard;
use hybrid_nbt::{Compound, Tag};
use hybrid_server_state::level::LevelState;
use hybrid_storage::saved_data::{SavedDataStore, saved_data_path};

use crate::command_state::{Profiling, Stopwatches, TimerQueue, WaypointIcon};
use crate::functions::FunctionLibrary;
use hybrid_game::level::{RandomSequences, SharedRandomSequences};

fn lock<T>(m: &CheckedMutex<T>) -> CheckedMutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What [`GameSystems::advancements`] and its background read share.
#[derive(Debug, Default)]
struct AdvancementLoad {
    /// Changes with the packs and the plugin advancements: a read that started before a
    /// change is not kept.
    generation: u64,
    /// A background read ([`GameSystems::begin_prefetch`]) is queued or running.
    prefetching: bool,
    /// The advancements were read once: reading them again after a memory release is not
    /// logged at info level.
    logged: bool,
}

/// The saved data of the scoreboard (`ScoreboardSaveData.TYPE`).
const SCOREBOARD: &str = "minecraft:scoreboard";
/// The saved data of the scheduled functions (`TimerQueue.TYPE`).
const SCHEDULED_EVENTS: &str = "minecraft:scheduled_events";
/// The saved data of the stopwatches (`Stopwatches.TYPE`).
const STOPWATCHES: &str = "minecraft:stopwatches";
/// The path of a namespace's command storage (`CommandStorage.Container.type`).
const COMMAND_STORAGE: &str = "command_storage";

/// `CommandStorage`: compounds by id, saved per namespace as `<namespace>:command_storage`.
#[derive(Debug, Default)]
pub struct CommandStorage {
    entries: BTreeMap<String, Compound>,
    /// Namespaces changed since the last save.
    dirty: BTreeSet<String>,
}

/// Swaps the server's command storage with `storage`: a headless world beside the server
/// lends its own storage to the server's commands (the parity harness).
pub fn swap_command_storage(systems: &crate::Systems, storage: &mut CommandStorage) {
    std::mem::swap(&mut *systems.game.storage(), storage);
}

impl CommandStorage {
    /// `get`: the compound of an id, if any.
    pub fn get(&self, id: &str) -> Option<&Compound> {
        self.entries.get(id)
    }

    /// The compound of an id, taken out (an empty one if none); [`Self::set`] must put it
    /// back, which also drops the entry left empty here.
    pub fn take(&mut self, id: &str) -> Compound {
        self.entries
            .get_mut(id)
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// `set`: an empty compound removes the id.
    pub fn set(&mut self, id: &str, data: Compound) {
        let namespace = hybrid_data::registry::split_identifier(id).0;
        if !self.dirty.contains(namespace) {
            self.dirty.insert(namespace.to_owned());
        }
        if data.is_empty() {
            self.entries.remove(id);
        } else if let Some(slot) = self.entries.get_mut(id) {
            *slot = data;
        } else {
            self.entries.insert(id.to_owned(), data);
        }
    }

    /// `keys`.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    /// Every `<namespace>:command_storage` below `data/` of the world.
    fn load(data: &SavedDataStore) -> CommandStorage {
        let mut storage = CommandStorage::default();
        let Ok(dirs) = hybrid_platform::fs::read_dir(data.dir().join("data")) else {
            return storage;
        };
        for dir in dirs.flatten() {
            let Ok(namespace) = dir.file_name().into_string() else {
                continue;
            };
            let id = format!("{namespace}:{COMMAND_STORAGE}");
            let contents = match data.read(&id) {
                Ok(Some(mut c)) => match c.remove("contents") {
                    Some(Tag::Compound(contents)) => contents,
                    _ => continue,
                },
                Ok(None) => continue,
                Err(e) => {
                    log::error!("Cannot read {id}: {e}");
                    continue;
                }
            };
            for (path, tag) in contents.iter() {
                if let Tag::Compound(c) = tag {
                    // Kept free of `-0.0` (see `data::take`).
                    let mut c = c.clone();
                    c.positive_zeros();
                    storage.entries.insert(format!("{namespace}:{path}"), c);
                }
            }
        }
        storage
    }

    /// The changed namespaces' `Container.CODEC` data, as saved data ids.
    fn take_dirty(&mut self) -> Vec<(String, Compound)> {
        std::mem::take(&mut self.dirty)
            .into_iter()
            .map(|namespace| {
                let mut contents = Compound::new();
                for (id, data) in &self.entries {
                    let (ns, path) = hybrid_data::registry::split_identifier(id);
                    if ns == namespace {
                        contents.insert(path, data.clone());
                    }
                }
                let data = Compound::new().with("contents", contents.in_java_hash_order());
                (format!("{namespace}:{COMMAND_STORAGE}"), data)
            })
            .collect()
    }
}

/// The game systems of the server.
pub struct GameSystems {
    /// The mob spawn table of the data packs, for `/summon`'s biome variants.
    pub mob_spawns: std::sync::OnceLock<Arc<hybrid_game::mob::SpawnTable>>,
    scoreboard: CheckedMutex<Scoreboard>,
    /// What the clients know of the scoreboard; locked before the scoreboard.
    scoreboard_sync: CheckedMutex<crate::scoreboard::ScoreboardSync>,
    storage: CheckedMutex<CommandStorage>,
    functions: CheckedRwLock<Arc<FunctionLibrary>>,
    /// `None` until first needed ([`GameSystems::advancements`]) and again after
    /// [`GameSystems::release_advancements`].
    advancements: CheckedRwLock<Option<Arc<Advancements>>>,
    /// The pack directories the advancements are read from.
    advancement_roots: CheckedRwLock<Vec<PathBuf>>,
    /// Held briefly around the reads of the advancements: never while one runs, so a thread
    /// that needs them never waits for another thread's read.
    advancements_loading: CheckedMutex<AdvancementLoad>,
    /// The advancements plugins added (`hybrid.advancements` `load`): id → JSON, read with
    /// the packs' files on every load and `/reload`.
    plugin_advancements: CheckedMutex<BTreeMap<String, String>>,
    post_reload: AtomicBool,
    /// `function-permission-level`.
    pub function_level: u8,
    /// The world directory.
    pub level_dir: PathBuf,
    spawn: CheckedMutex<Vec3>,
    /// Tags of the static and dynamic registries: registry → tag → entries.
    tags: SharedTags,
    scheduled: CheckedMutex<TimerQueue>,
    /// The scheduled functions came from the folders of several worlds, which still have theirs.
    moved_schedules: AtomicBool,
    /// The server's random sequences, shared with every world's loot.
    random_sequences: SharedRandomSequences,
    stopwatches: CheckedMutex<Stopwatches>,
    profiling: CheckedMutex<Profiling>,
    waypoints: CheckedMutex<std::collections::BTreeMap<u128, WaypointIcon>>,
    bossbars: CheckedMutex<crate::bossbars::CustomBossEvents>,
    game_tests: CheckedMutex<crate::gametest::GameTests>,
}

/// Registry tags: registry name → tag id → resolved entry ids.
pub type RegistryTags = hybrid_datapack::Tags;

/// The registry tags as `/reload` replaces them, shared with those that read them later (the
/// plugins' hook views): a read takes the snapshot current then.
#[derive(Clone)]
pub struct SharedTags(Arc<CheckedRwLock<Arc<RegistryTags>>>);

impl SharedTags {
    fn new() -> SharedTags {
        SharedTags(Arc::new(CheckedRwLock::new(
            "systems.tags",
            Arc::new(RegistryTags::new()),
        )))
    }

    /// The current tags.
    pub fn current(&self) -> Arc<RegistryTags> {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    fn set(&self, tags: Arc<RegistryTags>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = tags;
    }
}

impl std::fmt::Debug for SharedTags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedTags").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for GameSystems {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameSystems").finish_non_exhaustive()
    }
}

impl GameSystems {
    /// Empty systems; [`crate::load_game_systems`] fills them once the server exists.
    pub fn new(
        level_dir: PathBuf,
        function_level: u8,
        random_sequences: SharedRandomSequences,
    ) -> Self {
        GameSystems {
            mob_spawns: std::sync::OnceLock::new(),
            scoreboard: CheckedMutex::new("systems.scoreboard", Scoreboard::new()),
            scoreboard_sync: CheckedMutex::new(
                "systems.scoreboard_sync",
                crate::scoreboard::ScoreboardSync::default(),
            ),
            storage: CheckedMutex::new("systems.storage", CommandStorage::default()),
            functions: CheckedRwLock::new(
                "systems.functions",
                Arc::new(FunctionLibrary::default()),
            ),
            advancements: CheckedRwLock::new("systems.advancements", None),
            advancement_roots: CheckedRwLock::new("systems.advancement_roots", Vec::new()),
            advancements_loading: CheckedMutex::new(
                "systems.advancements_loading",
                AdvancementLoad::default(),
            ),
            plugin_advancements: CheckedMutex::new("systems.plugin_advancements", BTreeMap::new()),
            post_reload: AtomicBool::new(false),
            function_level,
            level_dir,
            spawn: CheckedMutex::new("systems.spawn", Vec3::ZERO),
            tags: SharedTags::new(),
            scheduled: CheckedMutex::new("systems.scheduled", TimerQueue::default()),
            moved_schedules: AtomicBool::new(false),
            random_sequences,
            stopwatches: CheckedMutex::new("systems.stopwatches", Stopwatches::default()),
            profiling: CheckedMutex::new("systems.profiling", Profiling::default()),
            waypoints: CheckedMutex::new("systems.waypoints", BTreeMap::new()),
            bossbars: CheckedMutex::new(
                "systems.bossbars",
                crate::bossbars::CustomBossEvents::default(),
            ),
            game_tests: CheckedMutex::new(
                "systems.game_tests",
                crate::gametest::GameTests::default(),
            ),
        }
    }

    /// The game tests (`GameTestTicker.SINGLETON`, `FailedTestTracker`).
    pub fn game_tests(&self) -> CheckedMutexGuard<'_, crate::gametest::GameTests> {
        lock(&self.game_tests)
    }

    /// Scheduled functions (`MinecraftServer.getScheduledEvents`).
    pub fn scheduled(&self) -> CheckedMutexGuard<'_, TimerQueue> {
        lock(&self.scheduled)
    }

    /// Random sequences (`MinecraftServer.getRandomSequences`).
    pub fn random_sequences(&self) -> MutexGuard<'_, RandomSequences> {
        self.random_sequences
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Stopwatches (`MinecraftServer.getStopwatches`).
    pub fn stopwatches(&self) -> CheckedMutexGuard<'_, Stopwatches> {
        lock(&self.stopwatches)
    }

    /// The profilers of `debug`, `perf` and `jfr`.
    pub fn profiling(&self) -> CheckedMutexGuard<'_, Profiling> {
        lock(&self.profiling)
    }

    /// Waypoint icons changed by `/waypoint`, by entity UUID.
    pub fn waypoints(
        &self,
    ) -> CheckedMutexGuard<'_, std::collections::BTreeMap<u128, WaypointIcon>> {
        lock(&self.waypoints)
    }

    /// The registry tags.
    pub fn tags(&self) -> Arc<RegistryTags> {
        self.tags.current()
    }

    /// The registry tags as `/reload` replaces them, for readers outside the systems.
    pub fn shared_tags(&self) -> SharedTags {
        self.tags.clone()
    }

    /// Replaces the registry tags.
    pub fn set_tags(&self, tags: Arc<RegistryTags>) {
        self.tags.set(tags);
    }

    /// Whether `entry` is in `#tag` of `registry`.
    pub fn in_tag(&self, registry: &str, tag: &str, entry: &str) -> bool {
        self.tags()
            .get(registry)
            .and_then(|t| t.get(tag))
            .is_some_and(|e| e.iter().any(|e| e == entry))
    }

    /// The scoreboard.
    pub fn scoreboard(&self) -> CheckedMutexGuard<'_, Scoreboard> {
        self.scoreboard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The scoreboard as the clients know it ([`crate::scoreboard::flush`]).
    pub fn scoreboard_sync(&self) -> CheckedMutexGuard<'_, crate::scoreboard::ScoreboardSync> {
        lock(&self.scoreboard_sync)
    }

    /// Loads the scoreboard, the command storage, the scheduled functions, the random
    /// sequences and the stopwatches from the world's saved data (`ServerScoreboard.load`,
    /// `CommandStorage`, `TimerQueue`, `RandomSequences`, `Stopwatches`).
    /// The `level.dat` fields are those of worlds saved before the split into saved data
    /// (`LevelDatToSavedDataPreparationFix`, `LevelDatToSavedDataFileFix`).
    pub fn load(&self, level: &LevelState) {
        let data = &level.data;
        let legacy = |key: &str| level.legacy(key);
        let read = |id: &str| {
            data.read(id).unwrap_or_else(|e| {
                log::error!("Cannot read {id}: {e}");
                None
            })
        };
        if let Some(c) = read(SCOREBOARD) {
            *self.scoreboard() = Scoreboard::from_nbt(&c);
        }
        // Paper 26 keeps the scheduled functions with each world.
        let queue_in = |folder: &Path| {
            hybrid_storage::read_saved_data(folder, SCHEDULED_EVENTS).unwrap_or_else(|e| {
                log::error!(
                    "Cannot read {SCHEDULED_EVENTS} in {}: {e}",
                    folder.display()
                );
                None
            })
        };
        let overworld = hybrid_storage::dimension_dir(data.dir(), names::dimension::OVERWORLD);
        if level.paper_worlds.is_empty() {
            if let Some(c) = read(SCHEDULED_EVENTS)
                .or_else(|| queue_in(&overworld))
                .or_else(|| legacy_scheduled_events(&legacy))
            {
                *self.scheduled() = TimerQueue::from_nbt(&c);
            }
        } else {
            let mut queue = self.scheduled();
            for folder in std::iter::once(&overworld).chain(&level.paper_worlds) {
                if let Some(c) = queue_in(folder) {
                    queue.append(&c);
                }
            }
            self.moved_schedules.store(true, Ordering::Relaxed);
        }
        if let Some(c) = read(STOPWATCHES) {
            *self.stopwatches() = Stopwatches::from_nbt(&c);
        }
        if let Some(c) = read(hybrid_game::random_sequences::SAVED_DATA) {
            let mut sequences = self.random_sequences();
            *sequences = RandomSequences::load(sequences.world_seed(), &c);
        }
        *self.storage() = CommandStorage::load(data);
        let bars = read(crate::bossbars::SAVED_DATA).or_else(|| match legacy("CustomBossEvents") {
            Some(Tag::Compound(c)) => Some(c),
            _ => None,
        });
        if let Some(c) = bars {
            let mut random = hybrid_base::random::LegacyRandom::new(
                hybrid_platform::time::wall()
                    .duration_since(hybrid_platform::time::UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_nanos() % (1 << 62)).unwrap_or(0)),
            );
            *self.bossbars() = crate::bossbars::CustomBossEvents::load(&c, &mut || {
                hybrid_game::seeds::random_uuid(&mut random)
            });
        }
    }

    /// Writes what changed since the last save (`storeToSaveDataIfDirty`, `setDirty`).
    pub fn save(&self, level: &LevelState) {
        let data = &level.data;
        let scoreboard = {
            let mut board = self.scoreboard();
            board.take_dirty().then(|| board.to_nbt())
        };
        if let Some(c) = scoreboard {
            data.write(SCOREBOARD, c);
        }
        let scheduled = {
            let mut queue = self.scheduled();
            queue.take_dirty().then(|| queue.to_nbt())
        };
        if let Some(c) = scheduled {
            if let Some(main) = level.main_folder() {
                main.write(SCHEDULED_EVENTS, c.clone());
            }
            data.write(SCHEDULED_EVENTS, c);
        }
        // The other worlds' functions are in the server's queue now: back on Paper they must
        // not run again. After the queue's own write, so a crash loses none.
        if self.moved_schedules.swap(false, Ordering::Relaxed) {
            for folder in &level.paper_worlds {
                if saved_data_path(folder, SCHEDULED_EVENTS).is_file() {
                    SavedDataStore::new(folder.clone(), level.writer().clone())
                        .write(SCHEDULED_EVENTS, TimerQueue::default().to_nbt());
                }
            }
        }
        let stopwatches = self.stopwatches().take_dirty_nbt();
        if let Some(c) = stopwatches {
            data.write(STOPWATCHES, c);
        }
        let sequences = {
            let mut sequences = self.random_sequences();
            sequences.take_dirty().then(|| sequences.to_nbt())
        };
        if let Some(c) = sequences {
            data.write(hybrid_game::random_sequences::SAVED_DATA, c);
        }
        for (id, c) in self.storage().take_dirty() {
            data.write(&id, c);
        }
        if let Some(c) = self.bossbars().take_dirty() {
            data.write(crate::bossbars::SAVED_DATA, c);
        }
    }

    /// Command storage.
    pub fn storage(&self) -> CheckedMutexGuard<'_, CommandStorage> {
        self.storage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The function library.
    pub fn functions(&self) -> Arc<FunctionLibrary> {
        Arc::clone(
            &self
                .functions
                .read()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Replaces the function library; the load functions run on the next tick.
    pub fn set_functions(&self, library: FunctionLibrary) {
        *self
            .functions
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(library);
        self.post_reload.store(true, Ordering::Release);
    }

    /// The advancements (`ServerAdvancementManager`), read from the packs on first use: only
    /// players need them, and a login reads them ahead ([`GameSystems::begin_prefetch`]).
    ///
    /// The caller reads them itself if none are loaded, without waiting for a read under way
    /// on another thread: a background read runs at the workers' lower OS priority and can
    /// take long on a busy host, and a tick thread must never wait for it. Of reads that run at
    /// the same time the first one to finish is kept.
    pub fn advancements(&self) -> Arc<Advancements> {
        loop {
            if let Some(set) = self.loaded_advancements() {
                return set;
            }
            let (generation, roots, plugin) = {
                let load = lock(&self.advancements_loading);
                let roots = self
                    .advancement_roots
                    .read()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                (
                    load.generation,
                    roots,
                    lock(&self.plugin_advancements).clone(),
                )
            };
            let set = Arc::new(crate::load_advancements_from(&roots, &plugin));
            // Checked when the packs loaded; only a file changed since then fails here.
            for e in set.errors() {
                log::error!("Couldn't parse advancement {}: {}", e.id, e.message);
            }
            let mut load = lock(&self.advancements_loading);
            if let Some(published) = self.loaded_advancements() {
                return published;
            }
            if load.generation != generation {
                // The packs or the plugin advancements changed meanwhile: read them again.
                continue;
            }
            if !load.logged {
                log::info!("Loaded {} advancements", set.len());
                load.logged = true;
            }
            *self
                .advancements
                .write()
                .unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&set));
            return set;
        }
    }

    /// Whether a join can take the advancements without waiting for a read: they are loaded,
    /// or no background read ([`GameSystems::begin_prefetch`]) is under way, so the
    /// join reads them itself. A join waits for a read under way instead of reading them a
    /// second time on its world's thread.
    pub fn advancements_ready(&self) -> bool {
        self.loaded_advancements().is_some() || !lock(&self.advancements_loading).prefetching
    }

    fn loaded_advancements(&self) -> Option<Arc<Advancements>> {
        self.advancements
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The advancements plugins added, for a `/reload`.
    pub fn plugin_advancements(&self) -> BTreeMap<String, String> {
        lock(&self.plugin_advancements).clone()
    }

    /// Adds a plugin advancement from its JSON to the loaded set; `Ok(false)` when one of this
    /// id exists, the parser's message when it rejects the JSON.
    pub fn add_plugin_advancement(&self, id: &str, json: &str) -> Result<bool, String> {
        let loaded = self.advancements();
        let mut load = lock(&self.advancements_loading);
        let set = self.loaded_advancements().unwrap_or(loaded);
        let mut plugin = lock(&self.plugin_advancements);
        if set.index(id).is_some() || plugin.contains_key(id) {
            return Ok(false);
        }
        let added = set.with_added(id, json)?;
        plugin.insert(id.to_owned(), json.to_owned());
        load.generation += 1;
        *self
            .advancements
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(added));
        Ok(true)
    }

    /// Removes a plugin advancement; false when no plugin added one of this id.
    pub fn remove_plugin_advancement(&self, id: &str) -> bool {
        let loaded = self.advancements();
        let mut load = lock(&self.advancements_loading);
        let set = self.loaded_advancements().unwrap_or(loaded);
        if lock(&self.plugin_advancements).remove(id).is_none() {
            return false;
        }
        load.generation += 1;
        if let Some(rest) = set.without(id) {
            *self
                .advancements
                .write()
                .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(rest));
        }
        true
    }

    /// Marks a background read of the advancements as queued: false when they are loaded or
    /// such a read is under way (a player logs in; many logins start one read). The read ends
    /// with [`GameSystems::end_prefetch`].
    pub fn begin_prefetch(&self) -> bool {
        if self.loaded_advancements().is_some() {
            return false;
        }
        let mut load = lock(&self.advancements_loading);
        if load.prefetching {
            return false;
        }
        load.prefetching = true;
        true
    }

    /// The background read [`GameSystems::begin_prefetch`] queued ended or was dropped.
    pub fn end_prefetch(&self) {
        lock(&self.advancements_loading).prefetching = false;
    }

    /// Where the advancements are read from on first use (the start).
    pub fn set_advancement_roots(&self, roots: Vec<PathBuf>) {
        let mut load = lock(&self.advancements_loading);
        load.generation += 1;
        *self
            .advancement_roots
            .write()
            .unwrap_or_else(PoisonError::into_inner) = roots;
        *self
            .advancements
            .write()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Replaces the advancements read from `roots` (`/reload`); players that join afterwards
    /// use them.
    pub fn set_advancements(&self, advancements: Arc<Advancements>, roots: Vec<PathBuf>) {
        let mut load = lock(&self.advancements_loading);
        load.generation += 1;
        *self
            .advancement_roots
            .write()
            .unwrap_or_else(PoisonError::into_inner) = roots;
        *self
            .advancements
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(advancements);
    }

    /// Drops the advancements if nobody holds them (no player is online); the next use reads
    /// them again.
    pub fn release_advancements(&self) {
        let _loading = lock(&self.advancements_loading);
        let mut set = self
            .advancements
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if set.as_ref().is_some_and(|set| Arc::strong_count(set) == 1) {
            *set = None;
        }
    }

    /// Whether the load functions are due; clears the flag.
    pub fn take_post_reload(&self) -> bool {
        self.post_reload.swap(false, Ordering::AcqRel)
    }

    /// The command boss bars (`MinecraftServer.getCustomBossEvents`).
    pub fn bossbars(&self) -> CheckedMutexGuard<'_, crate::bossbars::CustomBossEvents> {
        lock(&self.bossbars)
    }

    /// Whether a command boss bar exists (`CustomBossEvents.get`).
    pub fn bossbar_exists(&self, id: &str) -> bool {
        self.bossbars().get(id).is_some()
    }

    /// Sets a command boss bar's value or maximum (`execute store bossbar`); the packets of the
    /// change go to `out`.
    pub fn set_bossbar_value(
        &self,
        id: &str,
        max: bool,
        value: i32,
        out: &mut crate::bossbars::Outbox,
    ) {
        if let Some(e) = self.bossbars().get_mut(id) {
            if max {
                e.set_max(value, out);
            } else {
                e.set_value(value, out);
            }
        }
    }

    /// The elapsed seconds of a stopwatch (`Stopwatches.get`, `Stopwatch.elapsedSeconds`).
    pub fn stopwatch_seconds(&self, id: &str) -> Option<f64> {
        let stopwatches = self.stopwatches();
        let now = stopwatches.now();
        stopwatches.get(id).map(|s| s.elapsed_seconds(now))
    }

    /// The overworld spawn (the server's command position).
    pub fn spawn(&self) -> Vec3 {
        *self.spawn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets the overworld spawn.
    pub fn set_spawn(&self, pos: Vec3) {
        *self.spawn.lock().unwrap_or_else(PoisonError::into_inner) = pos;
    }
}

/// The scheduled functions of an old `level.dat` (`ScheduledEvents`, renamed by
/// `LevelDatToSavedDataPreparationFix`), in the saved data format.
fn legacy_scheduled_events(legacy: &dyn Fn(&str) -> Option<Tag>) -> Option<Compound> {
    if let Some(Tag::Compound(c)) = legacy("scheduled_events") {
        return Some(c);
    }
    let Some(Tag::List(list)) = legacy("ScheduledEvents") else {
        return None;
    };
    let rename = |c: &Compound, from: &str, to: &str, out: &mut Compound| {
        if let Some(v) = c.get(from) {
            out.insert(to, v.clone());
        }
    };
    let events = list
        .0
        .iter()
        .filter_map(|e| {
            let Tag::Compound(e) = e else {
                return None;
            };
            let mut out = Compound::new();
            rename(e, "Name", "id", &mut out);
            rename(e, "TriggerTime", "trigger_time", &mut out);
            if let Some(Tag::Compound(cb)) = e.get("Callback") {
                let mut callback = Compound::new();
                rename(cb, "Type", "type", &mut callback);
                rename(cb, "Name", "id", &mut callback);
                out.insert("callback", Tag::Compound(callback));
            }
            Some(Tag::Compound(out))
        })
        .collect();
    let mut c = Compound::new();
    c.insert("events", Tag::List(hybrid_nbt::List(events)));
    Some(c)
}

#[cfg(test)]
mod legacy_tests {
    use hybrid_nbt::{Compound, List, Tag};

    #[test]
    fn scheduled_events_of_old_level_dat() {
        let mut callback = Compound::new();
        callback.insert("Type", "minecraft:function");
        callback.insert("Name", "test:tick");
        let mut event = Compound::new();
        event.insert("Name", "test:tick");
        event.insert("TriggerTime", Tag::Long(40));
        event.insert("Callback", Tag::Compound(callback));
        let list = Tag::List(List(vec![Tag::Compound(event)]));
        let converted =
            super::legacy_scheduled_events(&|k| (k == "ScheduledEvents").then(|| list.clone()))
                .expect("converted");
        let Some(Tag::List(events)) = converted.get("events") else {
            panic!("no events");
        };
        let Some(Tag::Compound(e)) = events.0.first() else {
            panic!("no event");
        };
        assert_eq!(e.get("id").and_then(Tag::as_str), Some("test:tick"));
        assert_eq!(e.get("trigger_time").and_then(Tag::as_i64), Some(40));
        let Some(Tag::Compound(cb)) = e.get("callback") else {
            panic!("no callback");
        };
        assert_eq!(
            cb.get("type").and_then(Tag::as_str),
            Some("minecraft:function")
        );
        assert!(super::legacy_scheduled_events(&|_| None).is_none());
    }
}
