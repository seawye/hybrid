//! The server's level data: the game time (`level.dat` `Time`), the main world's game rules,
//! weather, clocks and difficulty, which all worlds share unless each has its own
//! ([`crate::world_values`]), and the registries survival needs (damage types, block facts).
//! Saved like Vanilla 26.3: `level.dat` and the saved data
//! `<world>/data/minecraft/{world_clocks,game_rules,weather}.dat`; other world-wide saved data
//! is kept untouched until its system registers in [`LevelState::data`].

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hybrid_datapack::LoadedPacks;
use hybrid_game::level::WorldValues;
use hybrid_game::survival::{
    BlockFacts, Clock, Clocks, DamageType, DamageTypes, DeathMessageType, Difficulty, Effects,
    GameRules, Scaling, TimeMarker, TimelineInfo, WeatherData, tag,
};
use hybrid_nbt::{Compound, Tag};
use hybrid_storage::level_dat::{GeneratorRecord, LevelData, Spawn};
use hybrid_storage::saved_data::SavedDataStore;
use hybrid_storage::writer::FileWriter;
use serde_json::Value;

use crate::world_values::{
    self, Files, GAME_RULES, LEVEL_OVERRIDES, LastWriter, Overrides, OwnValues, Separate,
    ValuesSetup, WEATHER, WORLD_CLOCKS,
};

/// The server brand recorded in `level.dat` (`ServerBrands`).
const BRAND: &str = "hybrid";

/// What `level.dat` gets from the server's settings.
#[derive(Clone, Debug)]
pub struct LevelSetup {
    /// `level-name`.
    pub level_name: String,
    /// `gamemode`: the default game mode id.
    pub game_type: i32,
    /// `hardcore`, for a new world.
    pub hardcore: bool,
    /// The spawn the server uses when `level.dat` has none.
    pub spawn: (hybrid_base::Vec3, f32),
    /// Whether each world has its own game rules, weather, clocks and difficulty.
    pub values: ValuesSetup,
}

/// What the server needs of a dimension type beyond the world's height and sky light.
#[derive(Clone, Copy, Debug)]
pub struct DimensionFacts {
    /// `coordinate_scale`: nether portals scale positions by the ratio of two of these.
    pub coordinate_scale: f64,
    /// `logical_height`: exit portals are built below it.
    pub logical_height: i32,
    /// `has_ceiling`: maps of such dimensions look below the roof.
    pub has_ceiling: bool,
    /// `has_ender_dragon_fight`: the world keeps an `EndDragonFight`.
    pub has_ender_dragon_fight: bool,
    /// `has_skylight`.
    pub has_sky_light: bool,
    /// `has_fixed_time`: no day and night (`isBrightOutside`/`isDarkOutside` are false).
    pub has_fixed_time: bool,
    /// `ambient_light`.
    pub ambient_light: f32,
    /// `monster_spawn_block_light_limit`.
    pub monster_block_light_limit: i32,
    /// `monster_spawn_light_level` as an inclusive range (a constant or `uniform` provider).
    pub monster_light_test: (i32, i32),
    /// The `gameplay/sky_light_level` attribute (15 by default).
    pub sky_light_level: f32,
    /// The `gameplay/nether_portal_spawns_piglin` attribute.
    pub nether_portal_spawns_piglins: bool,
    /// The `gameplay/can_start_raid` attribute (true by default).
    pub can_start_raid: bool,
    /// The `gameplay/piglins_zombify` attribute (true by default).
    pub piglins_zombify: bool,
    /// The `timelines` of the dimension type that the simulation follows.
    pub timelines: DimensionTimelines,
}

/// Which of the timelines the simulation evaluates a dimension type has (`timelines`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DimensionTimelines {
    /// `minecraft:day`: the day and night cycle.
    pub day: bool,
    /// `minecraft:moon`: the moon phases.
    pub moon: bool,
    /// `minecraft:early_game`: no patrols in the first days.
    pub early_game: bool,
}

/// Read access to the current server spawn for a world's hooks.
#[derive(Clone, Debug)]
pub struct SpawnReader(Arc<Mutex<LevelData>>);

impl SpawnReader {
    /// The spawn block and rotation, without retaining the level data lock.
    pub fn read(&self) -> Option<hybrid_game::hooks::Place> {
        lock(&self.0).spawn.as_ref().map(spawn_place)
    }
}

/// A saved spawn in its own world.
pub fn spawn_place(spawn: &Spawn) -> hybrid_game::hooks::Place {
    hybrid_game::hooks::Place {
        world: None,
        pos: spawn.pos.map(f64::from),
        yaw: spawn.yaw,
        pitch: spawn.pitch,
    }
}

/// Shared level data. Each lock is held only for short reads or a command's change.
#[derive(Debug)]
pub struct LevelState {
    /// `level.dat` `Time`: advanced by the overworld's tick.
    pub game_time: AtomicI64,
    /// The main world's rules, weather, clocks and difficulty; every world's unless
    /// [`Self::separate`].
    values: Arc<WorldValues>,
    /// The difficulty the world had on Paper when it moved here with shared values:
    /// `server.properties` gets it, which decides from then on.
    pub moved_difficulty: Option<Difficulty>,
    /// The folders of all worlds but the main one when Paper wrote the world last: what this
    /// server keeps once, Paper keeps in each of them.
    pub paper_worlds: Vec<PathBuf>,
    /// Set when each world has values of its own.
    separate: Option<Separate>,
    java_plugins: bool,
    pub damage_types: DamageTypes,
    pub block_facts: BlockFacts,
    /// `level.dat`.
    level_data: Arc<Mutex<LevelData>>,
    spawn_reader: SpawnReader,
    /// The world-wide saved data (`<world>/data/`).
    pub data: SavedDataStore,
    /// The maps of all worlds (`data/minecraft/maps/`).
    pub maps: Arc<hybrid_game::map::Maps>,
    /// The files of clocks, rules and weather as they were read: fields this server does not
    /// know (rules of other servers, clocks of removed data packs) are written back.
    loaded: Files,
    /// The overworld's saved data when the world kept its clocks, rules or weather there
    /// (Paper 26 keeps them per world): they are written there too, so Paper reads them back.
    per_world: Option<SavedDataStore>,
    /// `false` after `/save-off`: autosaves skip the worlds' chunks (Vanilla's `noSave`).
    pub auto_save: AtomicBool,
    /// The game time of this tick's sync (`forceGameTimeSynchronization`, before the levels
    /// tick), `i64::MIN` when none is due: each world sends it to its players once their
    /// packets are handled.
    pub time_sync: AtomicI64,
    writer: FileWriter,
    /// Writes of the shared level.dat.
    pub level_writes: hybrid_storage::writer::WriteGroup,
}

/// Whether the world in `level_dir` has saved chunks or players: a file below one of their
/// folders. A new world creates these folders empty before its level data is written; its
/// dimensions' `data` folders already have files then (the world's UUID), so they do not count.
fn has_saved_progress(level_dir: &Path) -> bool {
    fn has_files(dir: &Path, skip: &str) -> bool {
        hybrid_platform::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|e| match e.file_type() {
                Ok(t) if t.is_dir() => e.file_name() != skip && has_files(&e.path(), skip),
                Ok(_) => true,
                Err(_) => false,
            })
        })
    }
    [
        ("dimensions", "data"),
        ("region", ""),
        ("players", ""),
        ("playerdata", ""),
    ]
    .iter()
    .any(|(d, skip)| has_files(&level_dir.join(d), skip))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LevelState {
    /// Loads the level data of `level_dir` with the registries of `packs`.
    pub fn load(
        level_dir: &Path,
        packs: Option<&LoadedPacks>,
        difficulty: Difficulty,
        setup: &LevelSetup,
        writer: FileWriter,
    ) -> LevelState {
        let saved = LevelData::read(level_dir).unwrap_or_else(|e| {
            log::error!("Cannot read level.dat, starting with a new one: {e}");
            None
        });
        let saved_level = saved.is_some();
        let mut level_data = saved.unwrap_or_else(|| {
            // An existing world without level data: say so, Vanilla stays silent (#713).
            if has_saved_progress(level_dir) {
                log::warn!(
                    "{} and level.dat_old are missing, but the world has saved chunks or \
                     players: starting with new level data (spawn point, time, weather and \
                     world settings start over). Restore level.dat from a backup to keep \
                     them.",
                    level_dir.join("level.dat").display()
                );
            }
            let mut new = LevelData::new(&setup.level_name);
            new.hardcore = setup.hardcore;
            new
        });
        level_data.add_brand(BRAND, true);
        level_data.game_type = setup.game_type;
        if level_data.spawn.is_none() {
            let (pos, yaw) = setup.spawn;
            let block = [pos.x, pos.y, pos.z].map(|v| v.floor() as i32);
            level_data.spawn = Some(Spawn {
                dimension: names::dimension::OVERWORLD.to_owned(),
                pos: block,
                yaw,
                pitch: 0.0,
            });
        }
        let data = SavedDataStore::new(level_dir, writer.clone());
        let read = |id: &str| {
            data.read(id).unwrap_or_else(|e| {
                log::error!("Cannot read {id}: {e}");
                None
            })
        };
        let game_time = level_data.game_time;
        // Paper 26 keeps the clocks, rules and weather of each world in its own folder (its
        // world-wide files are stale): the overworld's are the main world's. Vanilla never
        // writes them there.
        let overworld = SavedDataStore::new(
            hybrid_storage::dimension_dir(level_dir, names::world_clock::OVERWORLD),
            writer.clone(),
        );
        keep_world_gen_settings(level_dir, overworld.dir());
        let overrides = world_values::read_logged(overworld.dir(), LEVEL_OVERRIDES);
        let remembered = world_values::remembered(level_dir);
        let last_writer = last_writer(&level_data, overrides.as_ref(), remembered.is_some());
        let mut per_world = false;
        let mut read_world = |id: &str| {
            let data = world_values::read_logged(overworld.dir(), id);
            per_world |= data.is_some();
            if last_writer == LastWriter::Vanilla {
                read(id).or(data)
            } else {
                data.or_else(|| read(id))
            }
        };
        let legacy = &level_data.other;

        let new_clocks = packs.map(load_clocks).unwrap_or_default();
        let mut clocks = new_clocks.clone();
        let clocks_data = read_world(WORLD_CLOCKS);
        match &clocks_data {
            Some(data) => clocks.load(data),
            // Older worlds keep the day time in `level.dat` (`DayTimeToClockFix`).
            None => {
                if let (Some(day), Some(i)) = (
                    legacy.get("DayTime").and_then(Tag::as_i64),
                    clocks.index(names::world_clock::OVERWORLD),
                ) {
                    clocks.set_total_ticks(i, day);
                }
            }
        }
        let rules_data = read_world(GAME_RULES);
        let rules = rules_data
            .as_ref()
            .map(GameRules::from_nbt)
            .unwrap_or_default();
        let weather_data = read_world(WEATHER);
        let weather = match &weather_data {
            Some(data) => WeatherData::load(data),
            None => WeatherData::load(&legacy_weather(legacy)),
        };
        let (damage_types, block_facts) = match packs {
            Some(packs) => (load_damage_types(packs), load_block_facts(packs)),
            None => (DamageTypes::built_in(), BlockFacts::without_tags()),
        };
        let loaded = [clocks_data, rules_data, weather_data].map(Option::unwrap_or_default);
        let values = Arc::new(WorldValues::new(rules, weather, clocks, difficulty));
        let separate = separate(
            level_dir,
            (&values, &loaded),
            // A new world has no values in force: other worlds keep the ones they have.
            saved_level || !loaded.iter().all(Compound::is_empty),
            &level_data,
            &setup.values,
            (remembered, last_writer),
        );
        if separate {
            values.rules.set_of_one_world(true);
        }
        // Paper's `/difficulty` stays with the world; its `server.properties` is for new ones.
        // A server that shares the values takes it over once, with the move.
        let mut moved_difficulty = None;
        if ((separate && remembered == Some(true)) || last_writer == LastWriter::Paper)
            && let Some(saved) = overrides.as_ref().and_then(world_values::saved_difficulty)
        {
            let saved = if level_data.hardcore {
                Difficulty::Hard
            } else {
                saved
            };
            values.set_difficulty(saved);
            moved_difficulty = (!separate && saved != difficulty).then_some(saved);
        }
        // Else like `DedicatedServer.forceDifficulty`: `server.properties` decides.
        difficulty_name(values.difficulty()).clone_into(&mut level_data.difficulty);
        let separate =
            separate.then(|| Separate::new(setup.values.separate_time, new_clocks, difficulty));
        let level_data = Arc::new(Mutex::new(level_data));
        LevelState {
            time_sync: AtomicI64::new(i64::MIN),
            game_time: AtomicI64::new(game_time),
            values,
            moved_difficulty,
            paper_worlds: if last_writer == LastWriter::Paper {
                world_values::world_folders(level_dir, &setup.values)
            } else {
                Vec::new()
            },
            per_world: (per_world || separate.is_some()).then_some(overworld),
            separate,
            java_plugins: setup.values.java_plugins,
            damage_types,
            block_facts,
            spawn_reader: SpawnReader(Arc::clone(&level_data)),
            level_data,
            maps: {
                let dir = data.dir().to_owned();
                Arc::new(hybrid_game::map::Maps::new(Box::new(move |id| {
                    hybrid_storage::saved_data::read_saved_data(&dir, id).unwrap_or_else(|e| {
                        log::error!("Cannot read {id}: {e}");
                        None
                    })
                })))
            },
            data,
            loaded,
            auto_save: AtomicBool::new(true),
            writer,
            level_writes: hybrid_storage::writer::WriteGroup::default(),
        }
    }

    /// The game time.
    pub fn game_time(&self) -> i64 {
        self.game_time.load(Ordering::Relaxed)
    }

    /// The main world's rules, weather, clocks and difficulty: those of every world unless
    /// each has its own ([`crate::parts::WorldState::values`] has the ones of a world).
    pub fn values(&self) -> &Arc<WorldValues> {
        &self.values
    }

    /// The main world's own saved data where Paper keeps the server's too; `None` for a world
    /// that never was on such a server.
    pub fn main_folder(&self) -> Option<&SavedDataStore> {
        self.per_world.as_ref()
    }

    /// Whether each world has its own values (`worlds.separate-values`).
    pub fn separate_values(&self) -> bool {
        self.separate.is_some()
    }

    /// Paper or Spigot plugins run on this server: what they expect of Paper applies where it
    /// differs from Vanilla.
    pub fn java_plugins(&self) -> bool {
        self.java_plugins
    }

    /// The own values of the world with the saved data `data` (`root`: the world folder of a
    /// world in a folder of its own); `None` when it uses the main world's.
    pub fn open_values(&self, data: &SavedDataStore, root: Option<&Path>) -> Option<OwnValues> {
        Some(self.separate.as_ref()?.open(data, root, &self.values))
    }

    /// Queues the write of a world's own values, and of the game time for Paper, which keeps
    /// it with each world.
    pub fn save_values(&self, own: Option<&OwnValues>, data: &SavedDataStore) {
        if let Some(own) = own {
            let improved = improved_minecarts(&lock(&self.level_data));
            world_values::save_own(own, data, improved);
        }
        let values = own.map_or(&self.values, |own| &own.values);
        self.overrides(values, own.is_some(), None).write(data);
    }

    fn overrides(&self, values: &WorldValues, own: bool, spawn: Option<Compound>) -> Overrides {
        let data = lock(&self.level_data);
        Overrides {
            game_time: self.game_time(),
            game_type: data.game_type,
            hardcore: data.hardcore,
            locked: data.difficulty_locked,
            difficulty: values.difficulty(),
            own,
            spawn,
        }
    }

    /// `MinecraftServer.setDifficulty` of the worlds with `values`: the main world's is kept
    /// in `level.dat`; hardcore worlds stay hard.
    pub fn set_difficulty(&self, values: &WorldValues, difficulty: Difficulty) {
        let mut data = lock(&self.level_data);
        let difficulty = if data.hardcore {
            Difficulty::Hard
        } else {
            difficulty
        };
        values.set_difficulty(difficulty);
        if values.same_difficulty(&self.values) {
            difficulty_name(difficulty).clone_into(&mut data.difficulty);
        }
    }

    /// A field of `level.dat` the server does not model (fields of older versions).
    pub fn legacy(&self, key: &str) -> Option<Tag> {
        lock(&self.level_data).other.get(key).cloned()
    }

    /// Replaces (or with `None` removes) a field of `level.dat` the server does not model
    /// (plugin data); written with the next save of `level.dat`.
    pub fn set_other(&self, key: &str, tag: Option<Tag>) {
        let mut data = lock(&self.level_data);
        match tag {
            Some(tag) => data.other.insert(key, tag),
            None => {
                data.other.remove(key);
            }
        }
    }

    /// `WorldData.isDifficultyLocked`.
    pub fn difficulty_locked(&self) -> bool {
        lock(&self.level_data).difficulty_locked
    }

    /// `MinecraftServer.setDifficultyLocked`.
    pub fn set_difficulty_locked(&self, locked: bool) {
        lock(&self.level_data).difficulty_locked = locked;
    }

    /// `level.dat`'s `GameType`: the default game mode id.
    pub fn default_game_type(&self) -> i32 {
        lock(&self.level_data).game_type
    }

    /// `setDefaultGameType`.
    pub fn set_default_game_type(&self, game_type: i32) {
        lock(&self.level_data).game_type = game_type;
    }

    /// A shared reader for hooks that do not borrow the server.
    pub fn spawn_reader(&self) -> &SpawnReader {
        &self.spawn_reader
    }

    /// `level.dat`'s `spawn` (`LevelData.RespawnData`).
    pub fn spawn(&self) -> Option<Spawn> {
        lock(&self.level_data).spawn.clone()
    }

    /// `setRespawnData`.
    pub fn set_spawn(&self, spawn: Spawn) {
        lock(&self.level_data).spawn = Some(spawn);
    }

    /// `getDataConfiguration().dataPacks().getDisabled()`.
    pub fn disabled_packs(&self) -> Vec<String> {
        lock(&self.level_data)
            .data_packs()
            .map(|(_, disabled)| disabled)
            .unwrap_or_default()
    }

    /// `getDataConfiguration().dataPacks()`; `None` before it is set.
    pub fn data_pack_config(&self) -> Option<hybrid_datapack::repository::DataPackConfig> {
        lock(&self.level_data)
            .data_packs()
            .map(
                |(enabled, disabled)| hybrid_datapack::repository::DataPackConfig {
                    enabled,
                    disabled,
                },
            )
    }

    /// `setDataConfiguration`: `level.dat`'s `DataPacks` and, when given, `enabled_features`.
    pub fn set_data_configuration(
        &self,
        packs: &hybrid_datapack::repository::DataPackConfig,
        features: Option<&[String]>,
    ) {
        let mut data = lock(&self.level_data);
        data.set_data_packs(&packs.enabled, &packs.disabled);
        if let Some(features) = features {
            data.set_enabled_features(features);
        }
    }

    /// The background writer of small files.
    pub fn writer(&self) -> &FileWriter {
        &self.writer
    }

    /// Queues the writes of `level.dat`, the main world's clocks, rules and weather and of
    /// every registered world-wide saved data (Vanilla saves these also with `/save-off`).
    pub fn save(&self) {
        let improved = improved_minecarts(&lock(&self.level_data));
        for (id, data) in world_values::merged(&self.values, &self.loaded, improved) {
            if let Some(per_world) = &self.per_world {
                per_world.write(id, data.clone());
            }
            self.data.write(id, data);
        }
        if let Some(per_world) = &self.per_world {
            let spawn = self
                .spawn()
                .filter(|s| s.dimension == names::dimension::OVERWORLD)
                .map(|s| s.to_nbt());
            self.overrides(&self.values, self.separate.is_some(), spawn)
                .write(per_world);
        }
        for (id, data) in self.maps.take_dirty() {
            self.data.write(&id, data);
        }
        self.data.save();
        self.save_level_dat();
    }

    /// The generator choice `level.dat` stores for `dimension`.
    pub fn generator(&self, dimension: &str) -> Option<GeneratorRecord> {
        lock(&self.level_data).generator(dimension)
    }

    /// Stores the generator choice of `dimension` in `level.dat` (written with the next save).
    pub fn set_generator(&self, dimension: &str, record: &GeneratorRecord) {
        lock(&self.level_data).set_generator(dimension, record);
    }

    /// Writes `level.dat` in the background.
    pub fn save_level_dat(&self) {
        let level_data = {
            let mut level_data = lock(&self.level_data);
            level_data.game_time = self.game_time();
            mark_written(&mut level_data);
            level_data.clone()
        };
        let dir = self.data.dir().to_owned();
        self.level_writes.submit(
            &self.writer,
            format!("level.dat {}", dir.display()),
            move || level_data.write(&dir),
        );
    }
}

/// `Data.hybrid.time`: the game time of this server's last save. Other servers write
/// `level.dat` without it or go on counting `Time`.
const WRITTEN_AT: &str = "time";

/// Whether the `minecart_improvements` experiment is on.
fn improved_minecarts(level: &LevelData) -> bool {
    level
        .enabled_features()
        .is_some_and(|f| f.iter().any(|f| f == "minecraft:minecart_improvements"))
}

fn mark_written(level: &mut LevelData) {
    let mut own = match level.other.remove(BRAND) {
        Some(Tag::Compound(own)) => own,
        _ => Compound::new(),
    };
    own.insert(WRITTEN_AT, level.game_time);
    level.other.insert(BRAND, own);
}

/// Vanilla starts only with `world_gen_settings.dat` in the world folder; Paper keeps it with
/// each world. A world that came from there gets a copy of the main world's.
fn keep_world_gen_settings(level_dir: &Path, overworld: &Path) {
    use hybrid_platform::fs;
    use hybrid_storage::saved_data::saved_data_path;
    let [to, from] =
        [level_dir, overworld].map(|dir| saved_data_path(dir, "minecraft:world_gen_settings"));
    if to.exists() || !from.is_file() {
        return;
    }
    let part = to.with_extension("part");
    let copied = to
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::copy(&from, &part).map(|_| ()))
        .and_then(|()| fs::rename(&part, &to));
    if let Err(e) = copied {
        log::error!("Cannot copy {} to {}: {e}", from.display(), to.display());
    }
}

/// Which server wrote the world last. Paper keeps the game time of the main world in its
/// `overrides` too, always the same as `level.dat`'s; a server `known` here that is neither
/// Paper nor this one was Vanilla.
fn last_writer(level: &LevelData, overrides: Option<&Compound>, known: bool) -> LastWriter {
    let written = match level.other.get(BRAND) {
        Some(Tag::Compound(own)) => own.get(WRITTEN_AT).and_then(Tag::as_i64),
        _ => None,
    };
    let paper = overrides.and_then(|o| o.get("game_time").and_then(Tag::as_i64));
    if written == Some(level.game_time) {
        LastWriter::Hybrid
    } else if paper == Some(level.game_time) {
        LastWriter::Paper
    } else if known {
        LastWriter::Vanilla
    } else {
        LastWriter::Hybrid
    }
}

/// Decides whether each world has its own values and, the first time, gives every world on
/// disk the ones in force (`in_force`: there are any). `remembered`: how it was before.
fn separate(
    level_dir: &Path,
    (values, loaded): (&WorldValues, &Files),
    in_force: bool,
    level: &LevelData,
    setup: &ValuesSetup,
    (remembered, last_writer): (Option<bool>, LastWriter),
) -> bool {
    let before = remembered == Some(true);
    let separate = setup.separate.unwrap_or(before || setup.java_plugins);
    if separate && !before && in_force && last_writer != LastWriter::Paper {
        let overrides = Overrides {
            game_time: level.game_time,
            game_type: level.game_type,
            hardcore: level.hardcore,
            locked: level.difficulty_locked,
            difficulty: values.difficulty(),
            own: true,
            spawn: None,
        };
        let mut folders = world_values::world_folders(level_dir, setup);
        folders.retain(|f| !world_values::of_separated_server(f, level_dir, setup));
        if let Err(e) = world_values::carry_over(
            &folders,
            values,
            loaded,
            &overrides,
            improved_minecarts(level),
        ) {
            // Half of the worlds may have old values: none are used until all are written.
            log::error!(
                "Cannot give each world its own game rules, weather, time and difficulty: {e}. \
                 All worlds share those of the main world until the next start."
            );
            return false;
        }
    }
    if separate && !before {
        log::info!(
            "Each world now has its own game rules, weather, time and difficulty \
             (worlds.separate-values)"
        );
    } else if !separate && setup.separate.is_none() && last_writer == LastWriter::Paper {
        let folders = world_values::world_folders(level_dir, setup);
        if world_values::any_differs(&folders, values) {
            log::warn!(
                "Other worlds have other game rules or another difficulty than the main world. \
                 All worlds use those of the main world, as in Vanilla; set \
                 worlds.separate-values = true for each world to use its own."
            );
        }
    }
    // The mark also tells later that this server knew the world before another one wrote it.
    if remembered != Some(separate)
        && let Err(e) = world_values::remember(level_dir, separate)
    {
        log::error!("Cannot write world_values.dat: {e}");
    }
    separate
}

/// The name of a difficulty in `level.dat`.
pub fn difficulty_name(difficulty: Difficulty) -> &'static str {
    match difficulty {
        Difficulty::Peaceful => "peaceful",
        Difficulty::Easy => "easy",
        Difficulty::Normal => "normal",
        Difficulty::Hard => "hard",
    }
}

/// The weather fields of an older `level.dat`, as the `weather.dat` compound.
fn legacy_weather(level_dat: &Compound) -> Compound {
    let mut out = Compound::new();
    for (old, new) in [
        ("clearWeatherTime", "clear_weather_time"),
        ("rainTime", "rain_time"),
        ("thunderTime", "thunder_time"),
        ("raining", "raining"),
        ("thundering", "thundering"),
    ] {
        if let Some(v) = level_dat.get(old) {
            out.insert(new, v.clone());
        }
    }
    out
}

fn json_of(packs: &LoadedPacks, registry: &str) -> Vec<(String, Value)> {
    packs
        .registry(registry)
        .map(|r| {
            r.entries()
                .iter()
                .filter_map(|e| {
                    serde_json::from_str(e.json.get())
                        .map_err(|err| log::error!("{registry} {}: {err}", e.id))
                        .ok()
                        .map(|v| (e.id.clone(), v))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The clocks of `minecraft:world_clock` with the time markers of the timelines.
fn load_clocks(packs: &LoadedPacks) -> Clocks {
    let mut clocks = Clocks {
        clocks: packs
            .registry(names::registry::WORLD_CLOCK)
            .map(|r| {
                r.entries()
                    .iter()
                    .map(|e| Clock::new(e.id.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        timelines: Vec::new(),
    };
    for (id, json) in json_of(packs, names::registry::TIMELINE) {
        let Some(clock) = json
            .get("clock")
            .and_then(Value::as_str)
            .and_then(|c| clocks.index(c))
        else {
            continue;
        };
        let period = match hybrid_gamedata::environment::timeline_period(&json) {
            Ok(period) => period,
            Err(e) => {
                log::error!("{} {id}: {e}", names::registry::TIMELINE);
                continue;
            }
        };
        if let Some(Value::Object(markers)) = json.get("time_markers") {
            for (marker, value) in markers {
                let (ticks, show) = match value {
                    Value::Number(n) => (n.as_i64(), false),
                    Value::Object(o) => (
                        o.get("ticks").and_then(Value::as_i64),
                        o.get("show_in_commands")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    ),
                    _ => (None, false),
                };
                let Some(ticks) = ticks.and_then(|t| i32::try_from(t).ok()) else {
                    continue;
                };
                if let Some(c) = clocks.clocks.get_mut(clock) {
                    c.markers.push(TimeMarker {
                        id: marker.clone(),
                        ticks,
                        period,
                        show_in_commands: show,
                    });
                }
            }
        }
        clocks.timelines.push(TimelineInfo { id, clock, period });
    }
    clocks
}

/// `minecraft:damage_type` with the tags survival checks.
pub fn load_damage_types(packs: &LoadedPacks) -> DamageTypes {
    let tags = packs.tags(names::registry::DAMAGE_TYPE);
    let types = json_of(packs, names::registry::DAMAGE_TYPE)
        .into_iter()
        .map(|(id, json)| {
            let s = |k: &str| json.get(k).and_then(Value::as_str).unwrap_or("");
            let mut bits = 0;
            if let Some(tags) = tags {
                for (name, bit) in tag::NAMES {
                    if tags.get(name).is_some_and(|members| members.contains(&id)) {
                        bits |= bit;
                    }
                }
            }
            let exhaustion = json
                .get("exhaustion")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32;
            DamageType {
                msg_id: s("message_id").to_owned(),
                scaling: match s("scaling") {
                    "never" => Scaling::Never,
                    "always" => Scaling::Always,
                    _ => Scaling::WhenCausedByLivingNonPlayer,
                },
                exhaustion,
                effects: match s("effects") {
                    "thorns" => Effects::Thorns,
                    "drowning" => Effects::Drowning,
                    "burning" => Effects::Burning,
                    "poking" => Effects::Poking,
                    "freezing" => Effects::Freezing,
                    _ => Effects::Hurt,
                },
                death_message_type: match s("death_message_type") {
                    "fall_variants" => DeathMessageType::FallVariants,
                    "intentional_game_design" => DeathMessageType::IntentionalGameDesign,
                    _ => DeathMessageType::Default,
                },
                id,
                tags: bits,
            }
        })
        .collect();
    let types = DamageTypes::new(types);
    for id in types.missing() {
        log::error!(
            "The data packs have no damage type {id}: its damage counts as minecraft:generic"
        );
    }
    types
}

/// Block tags and fluid ids for survival.
pub fn load_block_facts(packs: &LoadedPacks) -> BlockFacts {
    let tag = |name: &str| {
        packs
            .tag_ids(names::registry::BLOCK, name)
            .unwrap_or_else(|e| {
                log::error!("Block tag {name}: {e:?}");
                Vec::new()
            })
    };
    let fluid = |name: &str| hybrid_data::registry::FLUID.id(name).unwrap_or(u16::MAX);
    BlockFacts::new(
        &tag(hybrid_data::tags::block::CAUSES_SUFFOCATION.name()),
        &tag(hybrid_data::tags::block::CLIMBABLE.name()),
        &tag(hybrid_data::tags::block::TRAPDOORS.name()),
        fluid(names::fluid::WATER),
        fluid(names::fluid::LAVA),
    )
}

#[cfg(test)]
mod tests {
    use hybrid_game::survival::Rule;

    use super::*;

    /// The empty folders of a new world are no saved progress: no warning about a missing
    /// level.dat on a first start.
    #[test]
    fn empty_world_folders_are_no_saved_progress() {
        let dir = std::env::temp_dir().join(format!("vl-new-level-{}", std::process::id()));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        let region = dir.join("dimensions/minecraft/overworld/region");
        hybrid_platform::fs::create_dir_all(&region).unwrap();
        let players = dir.join("players/data");
        hybrid_platform::fs::create_dir_all(&players).unwrap();
        let uuid = dir.join("dimensions/minecraft/overworld/data/paper");
        hybrid_platform::fs::create_dir_all(&uuid).unwrap();
        hybrid_platform::fs::write(uuid.join("metadata.dat"), b"x").unwrap();
        assert!(!has_saved_progress(&dir));
        hybrid_platform::fs::write(players.join("p.dat"), b"x").unwrap();
        assert!(has_saved_progress(&dir));
        hybrid_platform::fs::remove_file(players.join("p.dat")).unwrap();
        hybrid_platform::fs::write(region.join("r.0.0.vwr"), b"x").unwrap();
        assert!(has_saved_progress(&dir));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
    }

    /// A Paper 26 world keeps its rules, weather and clocks in the overworld's folder (its
    /// world-wide files are stale): they are read from there and written back there too (#461).
    #[test]
    fn paper_per_world_data_is_used_and_kept() {
        let dir = std::env::temp_dir().join(format!("vl-paper-level-{}", std::process::id()));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        let overworld = hybrid_storage::dimension_dir(&dir, "minecraft:overworld");
        let rules = Compound::new().with("minecraft:keep_inventory", Tag::Byte(1));
        hybrid_storage::write_saved_data(&overworld, GAME_RULES, rules).unwrap();
        let weather = Compound::new()
            .with("raining", Tag::Byte(1))
            .with("rain_time", 1234);
        hybrid_storage::write_saved_data(&overworld, WEATHER, weather).unwrap();
        let stale = Compound::new().with("minecraft:keep_inventory", Tag::Byte(0));
        hybrid_storage::write_saved_data(&dir, GAME_RULES, stale).unwrap();
        let setup = LevelSetup {
            level_name: "world".to_owned(),
            game_type: 0,
            hardcore: false,
            spawn: (hybrid_base::Vec3::new(0.0, 64.0, 0.0), 0.0),
            values: ValuesSetup::default(),
        };
        let writer = FileWriter::start().unwrap();
        let level = LevelState::load(&dir, None, Difficulty::Easy, &setup, writer.clone());
        let keep = Rule::by_name("keep_inventory").unwrap();
        assert!(level.values().rules.bool(keep));
        assert_eq!(
            level
                .values()
                .weather()
                .save()
                .get("rain_time")
                .and_then(Tag::as_i64),
            Some(1234)
        );
        level.values().rules.set(keep, 0);
        level.save();
        writer.flush();
        for folder in [&dir, &overworld] {
            let saved = hybrid_storage::read_saved_data(folder, GAME_RULES)
                .unwrap()
                .unwrap();
            assert_eq!(saved.get("minecraft:keep_inventory"), Some(&Tag::Byte(0)));
        }
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
    }

    /// A world folder with the Nether's own files, as Paper leaves them.
    struct Folder {
        dir: PathBuf,
        /// The server folder with other worlds.
        server: Option<PathBuf>,
        writer: FileWriter,
    }

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("vl-values-{name}-{}", std::process::id()));
            let _ = hybrid_platform::fs::remove_dir_all(&dir);
            Folder {
                dir,
                server: None,
                writer: FileWriter::start().unwrap(),
            }
        }

        fn world(&self, dimension: &str) -> PathBuf {
            hybrid_storage::dimension_dir(&self.dir, dimension)
        }

        fn write(folder: &Path, id: &str, data: Compound) {
            hybrid_storage::write_saved_data(folder, id, data).unwrap();
        }

        fn keep(value: bool) -> Compound {
            Compound::new().with("minecraft:keep_inventory", value)
        }

        fn load(&self, separate: Option<bool>, java_plugins: bool) -> LevelState {
            let setup = LevelSetup {
                level_name: "world".to_owned(),
                game_type: 0,
                hardcore: false,
                spawn: (hybrid_base::Vec3::new(0.0, 64.0, 0.0), 0.0),
                values: ValuesSetup {
                    separate,
                    java_plugins,
                    dimensions: vec![self.world("minecraft:the_nether")],
                    server_dir: self.server.clone(),
                    ..ValuesSetup::default()
                },
            };
            LevelState::load(
                &self.dir,
                None,
                Difficulty::Easy,
                &setup,
                self.writer.clone(),
            )
        }

        fn save(&self, level: &LevelState) {
            level.save();
            self.writer.flush();
        }

        /// Whether the Nether keeps the inventory; `None` when it shares the values.
        fn nether_keeps(&self, level: &LevelState) -> Option<bool> {
            let data = SavedDataStore::new(self.world("minecraft:the_nether"), self.writer.clone());
            let own = level.open_values(&data, None)?;
            assert!(own.values.rules.of_one_world());
            Some(own.values.rules.bool(Rule::KEEP_INVENTORY))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = hybrid_platform::fs::remove_dir_all(&self.dir);
            if let Some(server) = &self.server {
                let _ = hybrid_platform::fs::remove_dir_all(server);
            }
        }
    }

    /// Another world in the server folder keeps its values when the main world is a new one
    /// (`level-name` changed) or when it has values of its own already.
    #[test]
    fn a_changed_main_world_leaves_the_values_of_the_other() {
        let mut folder = Folder::new("main");
        let server = folder.dir.clone();
        folder.server = Some(server.clone());
        let world = server.join("world");
        let nether = hybrid_storage::dimension_dir(&world, "minecraft:the_nether");
        LevelData::new("world").write(&world).unwrap();
        for own in [&world, &nether] {
            Folder::write(own, GAME_RULES, Folder::keep(true));
        }
        let keeps = || {
            [&world, &nether].map(|own| {
                hybrid_storage::read_saved_data(own, GAME_RULES)
                    .unwrap()
                    .unwrap()
                    == Folder::keep(true)
            })
        };
        folder.dir = server.join("other");
        folder.save(&folder.load(None, true));
        assert_eq!(keeps(), [true, true], "a new main world");

        // A main world somebody played: its values are in force in worlds without their own.
        for (name, separate, kept) in [("played", true, true), ("shared", false, false)] {
            world_values::remember(&world, separate).unwrap();
            folder.dir = server.join(name);
            folder.save(&folder.load(Some(false), false));
            folder.load(None, true);
            assert_eq!(keeps(), [kept, kept], "{name}");
        }
    }

    /// The first start with values per world gives each world the ones in force and keeps its
    /// old files; it stays that way without the Java plugins until the owner says otherwise.
    #[test]
    fn worlds_get_the_values_in_force_once() {
        let folder = Folder::new("carry");
        let nether = folder.world("minecraft:the_nether");
        Folder::write(&folder.dir, GAME_RULES, Folder::keep(true));
        Folder::write(&nether, GAME_RULES, Folder::keep(false));

        let shared = folder.load(None, false);
        assert_eq!(folder.nether_keeps(&shared), None);
        assert!(!shared.values().rules.of_one_world());
        folder.save(&shared);
        let old = |folder: &Path| {
            hybrid_storage::read_saved_data(folder, GAME_RULES)
                .unwrap()
                .unwrap()
        };
        assert_eq!(old(&nether), Folder::keep(false), "shared: left alone");

        let own = folder.load(None, true);
        assert!(own.values().rules.of_one_world());
        assert_eq!(folder.nether_keeps(&own), Some(true));
        let kept = nether.join("data/hybrid/values_before_0/game_rules.dat");
        let copy = hybrid_storage::files::read_gzip_nbt_or_old(&kept)
            .unwrap()
            .unwrap();
        assert!(format!("{copy:?}").contains("keep_inventory"));
        folder.save(&own);

        // Another value of its own survives restarts, also without the plugins.
        Folder::write(&nether, GAME_RULES, Folder::keep(false));
        for java_plugins in [true, false] {
            let again = folder.load(None, java_plugins);
            assert_eq!(folder.nether_keeps(&again), Some(false));
            assert!(again.values().rules.bool(Rule::KEEP_INVENTORY));
            folder.save(&again);
        }
        assert_eq!(folder.nether_keeps(&folder.load(Some(false), true)), None);
        // Switched on again, the values used meanwhile hold, not those from before.
        assert_eq!(folder.nether_keeps(&folder.load(None, true)), Some(true));
    }

    /// After Paper the worlds' own values are the current ones; the difficulty is the world's.
    #[test]
    fn papers_values_are_used_when_it_wrote_last() {
        let folder = Folder::new("paper");
        let overworld = folder.world("minecraft:overworld");
        let nether = folder.world("minecraft:the_nether");
        let shared = folder.load(None, false);
        shared.game_time.store(100, Ordering::Relaxed);
        shared.values().rules.set(Rule::KEEP_INVENTORY, 1);
        folder.save(&shared);
        // Paper plays on: its time moves in both places, the marks of this server stay.
        let mut level = LevelData::read(&folder.dir).unwrap().unwrap();
        level.game_time = 250;
        level.write(&folder.dir).unwrap();
        let overrides = Compound::new().with("game_time", 250_i64).with(
            "difficulty_settings",
            Compound::new().with("difficulty", "hard"),
        );
        Folder::write(&overworld, LEVEL_OVERRIDES, overrides.clone());
        Folder::write(&overworld, GAME_RULES, Folder::keep(false));
        Folder::write(&nether, GAME_RULES, Folder::keep(true));

        let moved = folder.load(None, false);
        assert_eq!(folder.nether_keeps(&moved), None);
        assert!(!moved.values().rules.bool(Rule::KEEP_INVENTORY));
        assert_eq!(moved.moved_difficulty, Some(Difficulty::Hard));
        assert_eq!(moved.values().difficulty(), Difficulty::Hard);

        let own = folder.load(None, true);
        assert_eq!(own.values().difficulty(), Difficulty::Hard);
        assert_eq!(own.moved_difficulty, None);
        assert!(!own.values().rules.bool(Rule::KEEP_INVENTORY));
        assert_eq!(folder.nether_keeps(&own), Some(true));
    }

    /// Vanilla knows only the world-wide files and leaves the main world's own ones behind.
    #[test]
    fn vanillas_values_are_used_when_it_wrote_last() {
        let folder = Folder::new("vanilla");
        let own = folder.load(Some(true), false);
        own.values().rules.set(Rule::KEEP_INVENTORY, 1);
        folder.save(&own);
        // Vanilla drops what it does not know from `level.dat`.
        let mut level = LevelData::read(&folder.dir).unwrap().unwrap();
        level.game_time = 40;
        level.other.remove(BRAND);
        level.write(&folder.dir).unwrap();
        Folder::write(&folder.dir, GAME_RULES, Folder::keep(false));
        let back = folder.load(Some(true), false);
        assert!(!back.values().rules.bool(Rule::KEEP_INVENTORY));
    }
}
