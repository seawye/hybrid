//! The server's level data that all worlds share: the game time (`level.dat` `Time`), the world
//! clocks, the game rules, the weather and the difficulty, with the registries survival needs
//! (damage types, block facts). Saved like Vanilla 26.3: `level.dat` and the saved data
//! `<world>/data/minecraft/{world_clocks,game_rules,weather}.dat`; other world-wide saved data
//! is kept untouched until its system registers in [`LevelState::data`].

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use hybrid_datapack::LoadedPacks;
use hybrid_game::survival::{
    BlockFacts, Clock, Clocks, DamageType, DamageTypes, DeathMessageType, Difficulty, Effects,
    GameRules, Scaling, TimeMarker, TimelineInfo, WeatherData, tag,
};
use hybrid_nbt::{Compound, Tag};
use hybrid_storage::level_dat::{GeneratorRecord, LevelData, Spawn};
use hybrid_storage::saved_data::SavedDataStore;
use hybrid_storage::writer::FileWriter;
use serde_json::Value;

const WORLD_CLOCKS: &str = "minecraft:world_clocks";
const GAME_RULES: &str = names::test_environment_definition_type::GAME_RULES;
const WEATHER: &str = names::test_environment_definition_type::WEATHER;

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
pub struct SpawnReader(std::sync::Arc<Mutex<LevelData>>);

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
    clocks: Mutex<Clocks>,
    rules: RwLock<GameRules>,
    /// Shared with the worlds' hooks: plugins set the weather flags during a hook too.
    weather: std::sync::Arc<Mutex<WeatherData>>,
    /// `Difficulty.getId` of the difficulty: `server.properties`', then `/difficulty`'s.
    difficulty: std::sync::atomic::AtomicI32,
    pub damage_types: DamageTypes,
    pub block_facts: BlockFacts,
    /// `level.dat`.
    level_data: std::sync::Arc<Mutex<LevelData>>,
    spawn_reader: SpawnReader,
    /// The world-wide saved data (`<world>/data/`).
    pub data: SavedDataStore,
    /// The maps of all worlds (`data/minecraft/maps/`).
    pub maps: std::sync::Arc<hybrid_game::map::Maps>,
    /// The files of clocks, rules and weather as they were read: fields this server does not
    /// know (rules of other servers, clocks of removed data packs) are written back.
    loaded: [Compound; 3],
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
        let mut level_data = LevelData::read(level_dir)
            .unwrap_or_else(|e| {
                log::error!("Cannot read level.dat, starting with a new one: {e}");
                None
            })
            .unwrap_or_else(|| {
                // An existing world without level data: say so, Vanilla stays silent (#713).
                if ["dimensions", "region", "players", "playerdata"]
                    .iter()
                    .any(|d| level_dir.join(d).is_dir())
                {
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
        // Like `DedicatedServer.forceDifficulty`: `server.properties` decides.
        difficulty_name(difficulty).clone_into(&mut level_data.difficulty);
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
        let legacy = &level_data.other;
        // Paper 26 keeps the clocks, rules and weather of each world in its own folder (its
        // world-wide files are stale): the overworld's are the world's. Vanilla never writes
        // them there.
        let overworld = SavedDataStore::new(
            hybrid_storage::dimension_dir(level_dir, names::world_clock::OVERWORLD),
            writer.clone(),
        );
        let mut per_world = false;
        let mut read_world = |id: &str| {
            let data = overworld.read(id).unwrap_or_else(|e| {
                log::error!("Cannot read {id} of the overworld: {e}");
                None
            });
            per_world |= data.is_some();
            data.or_else(|| read(id))
        };

        let mut clocks = packs.map(load_clocks).unwrap_or_default();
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
        let level_data = std::sync::Arc::new(Mutex::new(level_data));
        LevelState {
            time_sync: AtomicI64::new(i64::MIN),
            game_time: AtomicI64::new(game_time),
            clocks: Mutex::new(clocks),
            rules: RwLock::new(rules),
            weather: std::sync::Arc::new(Mutex::new(weather)),
            difficulty: std::sync::atomic::AtomicI32::new(difficulty.id()),
            damage_types,
            block_facts,
            spawn_reader: SpawnReader(std::sync::Arc::clone(&level_data)),
            level_data,
            maps: {
                let dir = data.dir().to_owned();
                std::sync::Arc::new(hybrid_game::map::Maps::new(Box::new(move |id| {
                    hybrid_storage::saved_data::read_saved_data(&dir, id).unwrap_or_else(|e| {
                        log::error!("Cannot read {id}: {e}");
                        None
                    })
                })))
            },
            data,
            loaded: [clocks_data, rules_data, weather_data].map(Option::unwrap_or_default),
            per_world: per_world.then_some(overworld),
            auto_save: AtomicBool::new(true),
            writer,
            level_writes: hybrid_storage::writer::WriteGroup::default(),
        }
    }

    /// The game time.
    pub fn game_time(&self) -> i64 {
        self.game_time.load(Ordering::Relaxed)
    }

    /// The difficulty (`WorldData.getDifficulty`).
    pub fn difficulty(&self) -> Difficulty {
        Difficulty::from_id(self.difficulty.load(Ordering::Relaxed))
    }

    /// `MinecraftServer.setDifficulty`: kept in `level.dat`; hardcore worlds stay hard.
    pub fn set_difficulty(&self, difficulty: Difficulty) {
        let mut data = lock(&self.level_data);
        let difficulty = if data.hardcore {
            Difficulty::Hard
        } else {
            difficulty
        };
        self.difficulty.store(difficulty.id(), Ordering::Relaxed);
        difficulty_name(difficulty).clone_into(&mut data.difficulty);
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

    /// The clocks.
    pub fn clocks(&self) -> MutexGuard<'_, Clocks> {
        lock(&self.clocks)
    }

    /// The weather timers.
    pub fn weather(&self) -> MutexGuard<'_, WeatherData> {
        lock(&self.weather)
    }

    /// The weather timers to share (the worlds' plugin hooks).
    pub fn weather_cell(&self) -> &std::sync::Arc<Mutex<WeatherData>> {
        &self.weather
    }

    /// The game rules.
    pub fn rules(&self) -> RwLockReadGuard<'_, GameRules> {
        self.rules.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The game rules, to change them.
    pub fn rules_mut(&self) -> RwLockWriteGuard<'_, GameRules> {
        self.rules.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// The background writer of small files.
    pub fn writer(&self) -> &FileWriter {
        &self.writer
    }

    /// The `data` of `game_rules.dat`: `max_minecart_speed` only with the
    /// `minecart_improvements` experiment, like Vanilla visits only the rules of enabled
    /// features.
    fn game_rules_nbt(&self) -> hybrid_nbt::Compound {
        let mut rules = self.rules().to_nbt();
        let improved = lock(&self.level_data)
            .enabled_features()
            .is_some_and(|f| f.iter().any(|f| f == "minecraft:minecart_improvements"));
        if !improved {
            rules.remove(names::game_rule::MAX_MINECART_SPEED);
        }
        rules
    }

    /// Queues the writes of `level.dat`, the clocks, rules and weather and of every
    /// registered world-wide saved data (Vanilla saves these also with `/save-off`).
    pub fn save(&self) {
        let files = [
            (WORLD_CLOCKS, self.clocks().save()),
            (GAME_RULES, self.game_rules_nbt()),
            (WEATHER, self.weather().save()),
        ];
        for ((id, data), loaded) in files.into_iter().zip(&self.loaded) {
            let mut merged = loaded.clone();
            for (key, tag) in data.iter() {
                merged.insert(key, tag.clone());
            }
            if let Some(per_world) = &self.per_world {
                per_world.write(id, merged.clone());
            }
            self.data.write(id, merged);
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
        let period = json
            .get("period_ticks")
            .and_then(Value::as_i64)
            .and_then(|p| i32::try_from(p).ok());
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
    DamageTypes::new(types)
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
        };
        let writer = FileWriter::start().unwrap();
        let level = LevelState::load(&dir, None, Difficulty::Easy, &setup, writer.clone());
        let keep = Rule::by_name("keep_inventory").unwrap();
        assert!(level.rules().bool(keep));
        assert_eq!(
            level
                .weather()
                .save()
                .get("rain_time")
                .and_then(Tag::as_i64),
            Some(1234)
        );
        level.rules_mut().set(keep, 0);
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
}
