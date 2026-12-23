//! Game rules, weather, clocks and difficulty per world (`worlds.separate-values`), as Paper 26
//! has them: when they are used, where each world keeps them and how a server changes over.
//!
//! Without it all worlds hold the values of the main world, as in Vanilla ([`LevelState`] loads
//! and saves them). With it each world has its own, in the files Paper keeps them in: in the
//! world's folder `data/minecraft/{game_rules,weather,world_clocks}.dat` and, for the
//! difficulty and the game time, `data/paper/level_overrides.dat`. `data/hybrid/
//! world_values.dat` of the main world remembers that the worlds were separated: until then the
//! files of the other worlds may be old ones nobody played with, so the change copies the
//! values in force into every world first ([`carry_over`]). A new main world has none in force,
//! and a world that was the main one of separated worlds has its own already.
//!
//! [`LevelState`]: crate::level::LevelState

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_data::names;
use hybrid_game::level::WorldValues;
use hybrid_game::survival::{Clocks, Difficulty, GameRules, Rule, WeatherData};
use hybrid_nbt::{Compound, Tag};
use hybrid_storage::saved_data::{SavedDataStore, read_saved_data, saved_data_path};
use hybrid_storage::write_saved_data;

/// `ServerClockManager`'s saved data.
pub(crate) const WORLD_CLOCKS: &str = "minecraft:world_clocks";
/// The game rules' saved data.
pub(crate) const GAME_RULES: &str = names::test_environment_definition_type::GAME_RULES;
/// `WeatherData`'s saved data.
pub(crate) const WEATHER: &str = names::test_environment_definition_type::WEATHER;
/// The values' files in the order of [`Files`].
const VALUE_FILES: [&str; 3] = [WORLD_CLOCKS, GAME_RULES, WEATHER];
/// Paper's settings of a world: its spawn, game time, game mode and difficulty.
pub const LEVEL_OVERRIDES: &str = "paper:level_overrides";
/// Whether the worlds have values of their own (`separate`).
const WORLD_VALUES: &str = "hybrid:world_values";

/// The files of clocks, rules and weather as they were read: entries this server does not know
/// (rules of other servers, clocks of removed data packs) are written back.
pub(crate) type Files = [Compound; 3];

/// How a server wants the worlds' values.
#[derive(Clone, Debug)]
pub struct ValuesSetup {
    /// `worlds.separate-values`; `None` for `auto`.
    pub separate: Option<bool>,
    /// `worlds.separate-time`: with separate values also the clocks.
    pub separate_time: bool,
    /// Paper or Spigot plugins run on this server.
    pub java_plugins: bool,
    /// The folders of the default world's other dimensions.
    pub dimensions: Vec<PathBuf>,
    /// The server folder, for extra worlds in folders of their own.
    pub server_dir: Option<PathBuf>,
}

impl Default for ValuesSetup {
    fn default() -> Self {
        ValuesSetup {
            separate: Some(false),
            separate_time: true,
            java_plugins: false,
            dimensions: Vec::new(),
            server_dir: None,
        }
    }
}

/// Which server wrote the world last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LastWriter {
    /// This one, or no other could be recognized.
    Hybrid,
    /// Paper: the worlds' own files are the current ones.
    Paper,
    /// Vanilla: the world-wide files are the current ones.
    Vanilla,
}

/// The values of a world other than the main one.
#[derive(Debug)]
pub struct OwnValues {
    /// The values.
    pub values: Arc<WorldValues>,
    loaded: Files,
}

/// How the worlds' values are separated.
#[derive(Debug)]
pub(crate) struct Separate {
    /// Each world has its own clocks.
    own_time: bool,
    /// All clocks at zero: a new world's.
    clocks: Clocks,
    /// `server.properties`' difficulty, for new worlds.
    difficulty: Difficulty,
}

impl Separate {
    pub(crate) fn new(own_time: bool, clocks: Clocks, difficulty: Difficulty) -> Separate {
        Separate {
            own_time,
            clocks,
            difficulty,
        }
    }

    /// The values of the world whose data is in `data`, or else in `root` (the world folder of
    /// a world in a folder of its own); what neither has starts as in a new world.
    pub(crate) fn open(
        &self,
        data: &SavedDataStore,
        root: Option<&Path>,
        main: &WorldValues,
    ) -> OwnValues {
        let read = |id: &str| {
            std::iter::once(data.dir())
                .chain(root)
                .find_map(|dir| read_logged(dir, id))
        };
        let [clocks_data, rules_data, weather_data] = VALUE_FILES.map(read);
        let mut clocks = self.clocks.clone();
        if let Some(data) = &clocks_data {
            clocks.load(data);
        }
        let mut values = WorldValues::new(
            rules_data
                .as_ref()
                .map(GameRules::from_nbt)
                .unwrap_or_default(),
            weather_data
                .as_ref()
                .map(WeatherData::load)
                .unwrap_or_default(),
            clocks,
            read(LEVEL_OVERRIDES)
                .and_then(|o| saved_difficulty(&o))
                .unwrap_or(self.difficulty),
        );
        values.rules.set_of_one_world(true);
        if !self.own_time {
            values = values.with_clocks_of(main);
        }
        OwnValues {
            values: Arc::new(values),
            loaded: [clocks_data, rules_data, weather_data].map(Option::unwrap_or_default),
        }
    }
}

/// The saved data of values, keeping what `loaded` had besides. `max_minecart_speed` only with
/// the `minecart_improvements` experiment (`improved`) or when the file had it: Vanilla visits
/// only the rules of enabled features.
pub(crate) fn merged(
    values: &WorldValues,
    loaded: &Files,
    improved: bool,
) -> [(&'static str, Compound); 3] {
    let mut rules = values.rules.to_nbt();
    let speed = names::game_rule::MAX_MINECART_SPEED;
    if !improved && loaded.iter().all(|data| data.get(speed).is_none()) {
        rules.remove(speed);
    }
    let new = [values.clocks().save(), rules, values.weather().save()];
    let mut old = loaded.iter();
    let mut ids = VALUE_FILES.into_iter();
    new.map(|data| {
        let mut merged = old.next().cloned().unwrap_or_default();
        for (key, tag) in data.iter() {
            merged.insert(key, tag.clone());
        }
        (ids.next().unwrap_or_default(), merged)
    })
}

/// What Paper's `level_overrides.dat` gets with a save.
#[derive(Clone, Debug)]
pub(crate) struct Overrides {
    pub(crate) game_time: i64,
    pub(crate) game_type: i32,
    pub(crate) hardcore: bool,
    pub(crate) locked: bool,
    /// The difficulty of the world.
    pub(crate) difficulty: Difficulty,
    /// Whether the world has a difficulty of its own; else the file keeps the one it has.
    pub(crate) own: bool,
    /// The spawn of the main world; other worlds save theirs themselves.
    pub(crate) spawn: Option<Compound>,
}

impl Overrides {
    /// Queues the write into the file in `data`. A world with shared values keeps its file as
    /// it is but for the game time, and gets none.
    pub(crate) fn write(self, data: &SavedDataStore) {
        if self.own || saved_data_path(data.dir(), LEVEL_OVERRIDES).is_file() {
            data.update(LEVEL_OVERRIDES, "values", move |c| self.apply(c));
        }
    }

    fn apply(&self, data: &mut Compound) {
        data.insert("game_time", self.game_time);
        // Paper reads the file only with all of its fields.
        if let Some(spawn) = &self.spawn {
            data.insert("spawn", spawn.clone());
        }
        if data.get("initialized").is_none() {
            data.insert("initialized", true);
        }
        if data.get("game_type").is_none() {
            data.insert("game_type", self.game_type);
        }
        if self.own || data.get("difficulty_settings").is_none() {
            data.insert(
                "difficulty_settings",
                Compound::new()
                    .with("difficulty", crate::level::difficulty_name(self.difficulty))
                    .with("hardcore", self.hardcore)
                    .with("locked", self.locked),
            );
        }
    }
}

/// Saves the values of a world with its own.
pub(crate) fn save_own(own: &OwnValues, data: &SavedDataStore, improved: bool) {
    for (id, compound) in merged(&own.values, &own.loaded, improved) {
        data.write(id, compound);
    }
}

/// The difficulty in Paper's `level_overrides.dat`.
pub(crate) fn saved_difficulty(overrides: &Compound) -> Option<Difficulty> {
    let Some(Tag::Compound(settings)) = overrides.get("difficulty_settings") else {
        return None;
    };
    match settings.get("difficulty").and_then(Tag::as_str)? {
        "peaceful" => Some(Difficulty::Peaceful),
        "easy" => Some(Difficulty::Easy),
        "normal" => Some(Difficulty::Normal),
        "hard" => Some(Difficulty::Hard),
        _ => None,
    }
}

pub(crate) fn read_logged(dir: &Path, id: &str) -> Option<Compound> {
    read_saved_data(dir, id).unwrap_or_else(|e| {
        log::error!("Cannot read {id} in {}: {e}", dir.display());
        None
    })
}

/// Whether the worlds of `level_dir` were separated; `None` without a word on it.
pub(crate) fn remembered(level_dir: &Path) -> Option<bool> {
    read_logged(level_dir, WORLD_VALUES).map(|m| m.get_bool_or("separate", false))
}

/// Remembers whether the worlds of `level_dir` are separated.
pub(crate) fn remember(level_dir: &Path, separate: bool) -> io::Result<()> {
    write_saved_data(
        level_dir,
        WORLD_VALUES,
        Compound::new().with("separate", separate),
    )
}

/// The folders of all worlds on disk besides the main one: the default world's other
/// dimensions, whatever lies in its `dimensions/` (Paper keeps every world there) and worlds in
/// folders of their own.
pub(crate) fn world_folders(level_dir: &Path, setup: &ValuesSetup) -> Vec<PathBuf> {
    let main = hybrid_storage::dimension_dir(level_dir, names::dimension::OVERWORLD);
    let mut found = setup.dimensions.clone();
    collect_dimensions(&level_dir.join("dimensions"), 0, &mut found);
    for own in subfolders(setup.server_dir.as_deref()) {
        let is_world = own.join("level.dat").is_file()
            || saved_data_path(&own, "minecraft:world_gen_settings").is_file();
        if own != level_dir && is_world {
            collect_dimensions(&own.join("dimensions"), 0, &mut found);
            found.push(own);
        }
    }
    found.retain(|dir| *dir != main);
    found.sort();
    found.dedup();
    found
}

/// Whether `folder` belongs to another world of the server folder that was the main world of
/// separated worlds itself: it has the values players know there.
pub(crate) fn of_separated_server(folder: &Path, level_dir: &Path, setup: &ValuesSetup) -> bool {
    folder
        .ancestors()
        .take_while(|&dir| dir != level_dir && Some(dir) != setup.server_dir.as_deref())
        .any(|dir| remembered(dir) == Some(true))
}

/// Most folders between `dimensions/` and a dimension (`<namespace>/<path>`, a path may have
/// more parts).
const MAX_DEPTH: usize = 6;

fn collect_dimensions(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    for sub in subfolders(Some(dir)) {
        if sub.join("data").is_dir() || sub.join("region").is_dir() {
            found.push(sub);
        } else if depth < MAX_DEPTH {
            collect_dimensions(&sub, depth + 1, found);
        }
    }
}

fn subfolders(dir: Option<&Path>) -> Vec<PathBuf> {
    dir.and_then(|dir| hybrid_platform::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}

/// The dimension key of a world folder below a `dimensions/` folder.
fn key_of(folder: &Path) -> Option<String> {
    let parts: Vec<_> = folder.iter().map(|p| p.to_string_lossy()).collect();
    let at = parts.iter().rposition(|p| p == "dimensions")?;
    let (namespace, path) = parts.get(at + 1..)?.split_first()?;
    (!path.is_empty()).then(|| format!("{namespace}:{}", path.join("/")))
}

/// The rules and the difficulty in the files of `folder` that differ from `values`, with the
/// value the files have, as the commands that set them.
fn differences(folder: &Path, values: &WorldValues) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(data) = read_logged(folder, GAME_RULES) {
        let rules = GameRules::from_nbt(&data);
        for (i, info) in hybrid_game::survival::RULES.iter().enumerate() {
            let (rule, key) = (Rule(i), hybrid_data::ident::qualify(info.name));
            if data.get(&key).is_some() && rules.get(rule) != values.rules.get(rule) {
                let value = rule.serialize(rules.get(rule));
                out.push(format!("gamerule {} {value}", info.name));
            }
        }
    }
    if let Some(difficulty) =
        read_logged(folder, LEVEL_OVERRIDES).and_then(|o| saved_difficulty(&o))
        && difficulty != values.difficulty()
    {
        out.push(format!(
            "difficulty {}",
            crate::level::difficulty_name(difficulty)
        ));
    }
    out
}

/// Whether a world in `folders` has other values in its files than `values`.
pub(crate) fn any_differs(folders: &[PathBuf], values: &WorldValues) -> bool {
    folders.iter().any(|f| !differences(f, values).is_empty())
}

/// Gives every world in `folders` the values in force, before the worlds have their own for
/// the first time: nothing changes for the players then. Old values that differ (of Paper,
/// from before the server moved) are named in the log and kept in
/// `data/hybrid/values_before_<game time>/`. Doing it again after a crash is harmless.
pub(crate) fn carry_over(
    folders: &[PathBuf],
    values: &WorldValues,
    loaded: &Files,
    overrides: &Overrides,
    improved: bool,
) -> io::Result<()> {
    use hybrid_platform::fs;
    for folder in folders {
        let kept = folder
            .join("data/hybrid")
            .join(format!("values_before_{}", overrides.game_time));
        let old = differences(folder, values);
        if !old.is_empty() && !kept.is_dir() {
            let place = key_of(folder).map_or_else(String::new, |k| format!("execute in {k} run "));
            log::warn!(
                "{} has older values of its own, which were not used so far. It keeps the values \
                 used until now; to take the older ones back, run: {}",
                folder.display(),
                old.iter()
                    .map(|c| format!("/{place}{c}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        for id in VALUE_FILES.into_iter().chain([LEVEL_OVERRIDES]) {
            let file = saved_data_path(folder, id);
            let copy = kept.join(file.file_name().unwrap_or_default());
            if file.is_file() && !copy.is_file() {
                fs::create_dir_all(&kept)?;
                // Complete or missing: a crash while copying must not leave half a file.
                let part = copy.with_extension("part");
                fs::copy(&file, &part)?;
                fs::rename(&part, &copy)?;
            }
        }
        for (id, data) in merged(values, loaded, improved) {
            write_saved_data(folder, id, data)?;
        }
        let mut data = read_saved_data(folder, LEVEL_OVERRIDES)?.unwrap_or_default();
        overrides.apply(&mut data);
        write_saved_data(folder, LEVEL_OVERRIDES, data)?;
    }
    Ok(())
}
