//! The dimensions of a server: Vanilla's three and those of the data packs and the world's
//! `world_gen_settings.dat` (`WorldDimensions.bake`), in tick order, then the extra worlds
//! (`[extra-worlds]`, plugins), which come and go while the server runs. A world's index here
//! is its [`WorldId`]; an unloaded extra world keeps its index, and loading it again reuses it.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hybrid_data::registry::{HolderSetRef, qualify};
use hybrid_datapack::LoadedPacks;
use hybrid_game::level::WorldValues;
use serde_json::Value;

use crate::WorldId;
use crate::level::{DimensionFacts, DimensionTimelines};

/// Worlds per segment of the registry.
const SEGMENT: usize = 16;
/// Segments of the registry: at most `SEGMENT * SEGMENTS` worlds over a server's run.
const SEGMENTS: usize = 64;

/// One dimension: its key (`minecraft:the_nether`), the key of its dimension type and what the
/// server needs of that type.
#[derive(Debug)]
struct Dimension {
    id: String,
    kind: String,
    facts: DimensionFacts,
    /// `DimensionType.defaultClock`: the index of its world clock.
    default_clock: Option<usize>,
    /// The seed of its world (an extra world's is known once its folder is read).
    seed: AtomicI64,
    /// The folder of an extra world (relative to the server folder); `None` for the
    /// dimensions of the default world.
    folder: Option<String>,
    /// The folder of its chunks (`region/`, `entities/`, `poi/`, `data/`), once it was built.
    dir: OnceLock<PathBuf>,
    /// The UUID plugins know its world by, 0 before it was first built.
    uid: Mutex<u128>,
    /// Whether its built-in generator is the flat one, once it was built.
    flat: AtomicBool,
    loaded: AtomicBool,
    /// How often the world was unloaded (plugins' world handles).
    generation: AtomicU32,
    /// Its view and simulation distance (`World.getViewDistance`): the configured ones or
    /// the last a plugin set, 0 before the world was first loaded.
    view_distance: AtomicU8,
    simulation_distance: AtomicU8,
    /// Where its players are, for range checks of plugin broadcasts ([`Dimensions::players`]).
    players: PlayersAt,
    /// The spawn its level data gives while it is built ([`Dimensions::building_spawn`]).
    building_spawn: arc_swap::ArcSwapOption<hybrid_game::hooks::Place>,
    /// Its own game rules, weather, clocks and difficulty once it was loaded, when each world
    /// has its own.
    own_values: OnceLock<Arc<WorldValues>>,
}

/// Players of a world (UUIDs) and where their feet are.
pub type PlayerPositions = Arc<[(u128, hybrid_base::Vec3)]>;

/// The players of a world and where their feet are, as the world published them last: kept
/// only once a plugin broadcast asked for them, so a server without such plugins pays nothing.
#[derive(Debug, Default)]
struct PlayersAt {
    wanted: AtomicBool,
    at: Mutex<Option<PlayerPositions>>,
}

type Segment = [OnceLock<Dimension>; SEGMENT];

#[derive(Debug)]
struct Registry {
    segments: [OnceLock<Box<Segment>>; SEGMENTS],
    /// Registered slots.
    len: AtomicUsize,
    /// Serializes registrations.
    adding: Mutex<()>,
}

/// The dimensions of a server in tick order: the overworld, the nether and the end, then the
/// others, then the extra worlds. Cheap to clone; clones share the registry.
#[derive(Clone, Debug)]
pub struct Dimensions(Arc<Registry>);

/// The environment of an extra world: which of Vanilla's dimension types it has (Bukkit's
/// `World.Environment`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    /// `minecraft:overworld`.
    Normal,
    /// `minecraft:the_nether`.
    Nether,
    /// `minecraft:the_end`.
    TheEnd,
}

impl Environment {
    /// The dimension type key.
    pub fn kind(self) -> &'static str {
        match self {
            Environment::Normal => names::worldgen::noise_settings::OVERWORLD,
            Environment::Nether => names::dimension::THE_NETHER,
            Environment::TheEnd => names::dimension::THE_END,
        }
    }

    /// The environment of a dimension type key; `None` for other types.
    pub fn of_kind(kind: &str) -> Option<Environment> {
        match kind {
            names::worldgen::noise_settings::OVERWORLD => Some(Environment::Normal),
            names::dimension::THE_NETHER => Some(Environment::Nether),
            names::dimension::THE_END => Some(Environment::TheEnd),
            _ => None,
        }
    }

    /// From its name: `normal`, `nether` or `the_end` (Bukkit's names, any case).
    pub fn parse(name: &str) -> Option<Environment> {
        match name.trim().to_ascii_lowercase().as_str() {
            "normal" | "overworld" => Some(Environment::Normal),
            "nether" | "the_nether" => Some(Environment::Nether),
            "the_end" | "end" => Some(Environment::TheEnd),
            _ => None,
        }
    }

    /// Its name as [`Environment::parse`] reads it.
    pub fn name(self) -> &'static str {
        match self {
            Environment::Normal => "normal",
            Environment::Nether => "nether",
            Environment::TheEnd => "the_end",
        }
    }
}

impl Dimensions {
    /// The dimensions `(key, dimension type, seed)` in tick order, with the facts of their
    /// types from `packs` (Vanilla's overworld values without packs).
    pub fn new(dimensions: Vec<(String, String, i64)>, packs: Option<&LoadedPacks>) -> Self {
        let this = Dimensions(Arc::new(Registry {
            segments: std::array::from_fn(|_| OnceLock::new()),
            len: AtomicUsize::new(0),
            adding: Mutex::new(()),
        }));
        for (id, kind, seed) in dimensions {
            let _ = this.register(&id, &kind, None, packs, seed);
        }
        this
    }

    /// Vanilla's three dimensions with their own dimension types.
    pub fn vanilla() -> Self {
        Self::new(
            crate::VANILLA_DIMENSIONS
                .iter()
                .map(|d| ((*d).to_owned(), (*d).to_owned(), 0))
                .collect(),
            None,
        )
    }

    fn slot(&self, index: usize) -> Option<&Dimension> {
        self.0.segments.get(index / SEGMENT)?.get()?[index % SEGMENT].get()
    }

    fn get(&self, world: WorldId) -> Option<&Dimension> {
        self.slot(world.index())
    }

    /// Adds a dimension (not yet loaded unless it belongs to the default world, `folder`
    /// `None`) or finds the unloaded slot of an extra world with this key again. Fails when
    /// the key is loaded, its slot has another dimension type, or the registry is full.
    pub fn register(
        &self,
        id: &str,
        kind: &str,
        folder: Option<&str>,
        packs: Option<&LoadedPacks>,
        seed: i64,
    ) -> Result<WorldId, String> {
        if !hybrid_storage::valid_dimension_key(id) {
            return Err(format!("{id:?} is not a valid dimension key"));
        }
        let _adding = self.0.adding.lock().unwrap_or_else(PoisonError::into_inner);
        let len = self.0.len.load(Ordering::Acquire);
        if let Some(index) = (0..len).find(|&i| self.slot(i).is_some_and(|d| d.id == id)) {
            let world = WorldId(u16::try_from(index).map_err(|e| e.to_string())?);
            let existing = self.get(world).ok_or("missing slot")?;
            if existing.loaded.load(Ordering::Acquire) || existing.folder.is_none() {
                return Err(format!("world {id} is already loaded"));
            }
            if existing.kind != kind || existing.folder.as_deref() != folder {
                return Err(format!(
                    "world {id} was loaded before as {} in {}; restart the server to load it \
                     differently",
                    existing.kind,
                    existing.folder.as_deref().unwrap_or("?")
                ));
            }
            existing.seed.store(seed, Ordering::Relaxed);
            return Ok(world);
        }
        if len >= SEGMENT * SEGMENTS {
            return Err(format!("no more than {} worlds", SEGMENT * SEGMENTS));
        }
        let world = WorldId(u16::try_from(len).map_err(|e| e.to_string())?);
        let (facts, default_clock) = type_facts(packs, kind);
        let segment = self.0.segments[len / SEGMENT]
            .get_or_init(|| Box::new(std::array::from_fn(|_| OnceLock::new())));
        let _ = segment[len % SEGMENT].set(Dimension {
            id: id.to_owned(),
            kind: kind.to_owned(),
            facts,
            default_clock,
            seed: AtomicI64::new(seed),
            folder: folder.map(str::to_owned),
            dir: OnceLock::new(),
            uid: Mutex::new(0),
            flat: AtomicBool::new(false),
            loaded: AtomicBool::new(folder.is_none()),
            generation: AtomicU32::new(0),
            view_distance: AtomicU8::new(0),
            simulation_distance: AtomicU8::new(0),
            players: PlayersAt::default(),
            building_spawn: arc_swap::ArcSwapOption::empty(),
            own_values: OnceLock::new(),
        });
        self.0.len.store(len + 1, Ordering::Release);
        Ok(world)
    }

    /// Marks an extra world loaded or unloaded.
    pub fn set_loaded(&self, world: WorldId, loaded: bool) {
        if let Some(d) = self.get(world)
            && d.loaded.swap(loaded, Ordering::AcqRel)
            && !loaded
        {
            d.generation.fetch_add(1, Ordering::AcqRel);
            *d.players.at.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }

    /// Whether world `world` publishes its players for [`Dimensions::players`].
    pub fn players_wanted(&self, world: WorldId) -> bool {
        self.get(world)
            .is_some_and(|d| d.players.wanted.load(Ordering::Relaxed))
    }

    /// The players of world `world` and where their feet are, as it ends a tick (published
    /// with the players' presence, see `hybrid_game::presence::publish`).
    pub fn publish_players(&self, world: WorldId, players: PlayerPositions) {
        if let Some(d) = self.get(world) {
            *d.players.at.lock().unwrap_or_else(PoisonError::into_inner) = Some(players);
        }
    }

    /// The players of world `world` and where their feet are as it published them last;
    /// `None` until it published them once after the first call, which asks it to.
    pub fn players(&self, world: WorldId) -> Option<PlayerPositions> {
        let d = self.get(world)?;
        let at = d
            .players
            .at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if at.is_none() {
            d.players.wanted.store(true, Ordering::Relaxed);
        }
        at
    }

    /// The spawn the level data of world `world` gives while the world is built and cannot be
    /// lent yet ([`Dimensions::set_building_spawn`]): its saved spawn, or Vanilla's default
    /// for a new world. A plugin generator's code runs then (Paper fires `WorldInitEvent`
    /// before it searches the initial spawn). `None` outside that window.
    pub fn building_spawn(&self, world: WorldId) -> Option<hybrid_game::hooks::Place> {
        self.get(world)?.building_spawn.load_full().map(|p| *p)
    }

    /// Sets (`None`: ends) the spawn [`Dimensions::building_spawn`] answers for world `world`.
    pub fn set_building_spawn(&self, world: WorldId, spawn: Option<hybrid_game::hooks::Place>) {
        if let Some(d) = self.get(world) {
            d.building_spawn.store(spawn.map(Arc::new));
        }
    }

    /// The own game rules, weather, clocks and difficulty of world `world`; `None` when it
    /// shares the main world's.
    pub fn own_values(&self, world: WorldId) -> Option<&Arc<WorldValues>> {
        self.get(world)?.own_values.get()
    }

    /// Records the own values of world `world` as it is built and returns them. A world that
    /// loads again takes the new values over into the ones it had: who holds those sees them.
    pub fn set_own_values(&self, world: WorldId, values: Arc<WorldValues>) -> Arc<WorldValues> {
        let Some(d) = self.get(world) else {
            return values;
        };
        let kept = d.own_values.get_or_init(|| Arc::clone(&values));
        kept.assign(&values);
        Arc::clone(kept)
    }

    /// The generation of a world slot: it grows each time a loaded world is unloaded, so
    /// plugins' handles of the earlier load are refused once it is loaded again.
    pub fn generation(&self, world: WorldId) -> Option<u32> {
        self.get(world)
            .map(|d| d.generation.load(Ordering::Acquire))
    }

    /// The number of slots, loaded or not: every [`WorldId`] is below it.
    pub fn len(&self) -> usize {
        self.0.len.load(Ordering::Acquire)
    }

    /// Whether there are none (never on a running server).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether a world is loaded.
    pub fn is_loaded(&self, world: WorldId) -> bool {
        self.get(world)
            .is_some_and(|d| d.loaded.load(Ordering::Acquire))
    }

    /// A world's view and simulation distance; `None` before it was first loaded.
    pub fn distances(&self, world: WorldId) -> Option<(u8, u8)> {
        let d = self.get(world)?;
        let view = d.view_distance.load(Ordering::Acquire);
        let simulation = d.simulation_distance.load(Ordering::Acquire);
        (view > 0 && simulation > 0).then_some((view, simulation))
    }

    /// Records a world's view distance (its world applies it).
    pub fn set_view_distance(&self, world: WorldId, distance: u8) {
        if let Some(d) = self.get(world) {
            d.view_distance.store(distance, Ordering::Release);
        }
    }

    /// Records a world's simulation distance (its world applies it).
    pub fn set_simulation_distance(&self, world: WorldId, distance: u8) {
        if let Some(d) = self.get(world) {
            d.simulation_distance.store(distance, Ordering::Release);
        }
    }

    /// The key of a world's dimension (also of an unloaded extra world).
    pub fn name(&self, world: WorldId) -> Option<&str> {
        self.get(world).map(|d| d.id.as_str())
    }

    /// The key of a world's dimension, the overworld's for an unknown world.
    pub fn name_or_overworld(&self, world: WorldId) -> &str {
        self.name(world)
            .unwrap_or(names::worldgen::noise_settings::OVERWORLD)
    }

    /// `Level.canHaveWeather`: the dimension type has sky light and no ceiling, and the world
    /// is not the End.
    pub fn can_have_weather(&self, world: WorldId) -> bool {
        self.get(world).is_some_and(|d| {
            d.facts.has_sky_light && !d.facts.has_ceiling && d.id != names::dimension::THE_END
        })
    }

    /// The key of a world's dimension type.
    pub fn kind(&self, world: WorldId) -> Option<&str> {
        self.get(world).map(|d| d.kind.as_str())
    }

    /// `logicalHeight` of the dimension type of the world with dimension key `dimension`
    /// (384, the overworld's, for an unknown key).
    pub fn logical_height_of(&self, dimension: &str) -> i32 {
        (0..self.len())
            .filter_map(|i| self.slot(i))
            .find(|d| d.id == dimension)
            .map_or(384, |d| d.facts.logical_height)
    }

    /// What the server needs of a world's dimension type.
    pub fn facts(&self, world: WorldId) -> Option<DimensionFacts> {
        self.get(world).map(|d| d.facts)
    }

    /// The default clock of a world's dimension type (`getDefaultClock`).
    pub fn default_clock(&self, world: WorldId) -> Option<usize> {
        self.get(world).and_then(|d| d.default_clock)
    }

    /// The seed of a world.
    pub fn seed(&self, world: WorldId) -> Option<i64> {
        self.get(world).map(|d| d.seed.load(Ordering::Relaxed))
    }

    /// The folder of an extra world; `None` for the default world's dimensions.
    pub fn folder(&self, world: WorldId) -> Option<&str> {
        self.get(world).and_then(|d| d.folder.as_deref())
    }

    /// The folder of the world's chunks (`region/`, `entities/`, `poi/`, `data/`); `None`
    /// before it was first built.
    pub fn dir(&self, world: WorldId) -> Option<&Path> {
        self.get(world)
            .and_then(|d| d.dir.get())
            .map(PathBuf::as_path)
    }

    /// Records the folder of the world's chunks when it is built. A world that loads again
    /// has the same folder ([`Self::register`] refuses another one).
    pub fn set_dir(&self, world: WorldId, dir: &Path) {
        if let Some(d) = self.get(world) {
            let _ = d.dir.set(dir.to_owned());
        }
    }

    /// The UUID plugins know a world by (Bukkit's `World.getUID`); 0 before it was first built.
    pub fn uid(&self, world: WorldId) -> u128 {
        self.get(world)
            .map_or(0, |d| *d.uid.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Records the UUID of a world when it is built.
    pub fn set_uid(&self, world: WorldId, uid: u128) {
        if let Some(d) = self.get(world) {
            *d.uid.lock().unwrap_or_else(PoisonError::into_inner) = uid;
        }
    }

    /// Whether the built-in generator of a world is the flat one (Bukkit's `World.getWorldType`);
    /// `false` before it was first built.
    pub fn is_flat(&self, world: WorldId) -> bool {
        self.get(world)
            .is_some_and(|d| d.flat.load(Ordering::Relaxed))
    }

    /// Records whether the built-in generator of a world is the flat one when it is built.
    pub fn set_flat(&self, world: WorldId, flat: bool) {
        if let Some(d) = self.get(world) {
            d.flat.store(flat, Ordering::Relaxed);
        }
    }

    /// The environment of an extra world (Bukkit portals and respawns go by it); `None` for
    /// the default world's dimensions.
    pub fn extra_environment(&self, world: WorldId) -> Option<Environment> {
        let d = self.get(world)?;
        d.folder.as_ref()?;
        Environment::of_kind(&d.kind)
    }

    /// The loaded world of a dimension key.
    pub fn world(&self, dimension: &str) -> Option<WorldId> {
        self.all()
            .find(|&w| self.name(w) == Some(dimension))
            .filter(|&w| self.is_loaded(w))
    }

    /// Every slot, loaded or not.
    fn all(&self) -> impl Iterator<Item = WorldId> + '_ {
        (0..self.len())
            .filter_map(|i| u16::try_from(i).ok())
            .map(WorldId)
    }

    /// The loaded worlds in tick order.
    pub fn worlds(&self) -> impl Iterator<Item = WorldId> + '_ {
        self.all().filter(|&w| self.is_loaded(w))
    }

    /// The worlds that were loaded before and are not now.
    pub fn unloaded(&self) -> impl Iterator<Item = WorldId> + '_ {
        self.all().filter(|&w| !self.is_loaded(w))
    }

    /// The dimension keys of the loaded worlds in tick order.
    pub fn names(&self) -> impl Iterator<Item = &str> + '_ {
        self.worlds().filter_map(|w| self.name(w))
    }

    /// `(world, key, dimension type)` of every loaded world in tick order.
    pub fn iter(&self) -> impl Iterator<Item = (WorldId, &str, &str)> + '_ {
        self.worlds()
            .filter_map(|w| self.get(w).map(|d| (w, d.id.as_str(), d.kind.as_str())))
    }
}

/// What the server needs of the dimension type `kind` and the index of its default clock.
fn type_facts(packs: Option<&LoadedPacks>, kind: &str) -> (DimensionFacts, Option<usize>) {
    let json: Option<Value> = packs
        .and_then(|p| p.registry(names::registry::DIMENSION_TYPE))
        .and_then(|r| r.get(kind))
        .and_then(|e| serde_json::from_str(e.json.get()).ok());
    let field = |key: &str| json.as_ref().and_then(|v| v.get(key));
    let flag = |key: &str| field(key).and_then(Value::as_bool).unwrap_or(false);
    let facts = DimensionFacts {
        coordinate_scale: field("coordinate_scale")
            .and_then(Value::as_f64)
            .unwrap_or(1.0),
        logical_height: field("logical_height")
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
            // Without the registry: the Vanilla dimension types' heights.
            .unwrap_or(match kind {
                names::dimension::THE_NETHER => 128,
                names::dimension::THE_END => 256,
                _ => 384,
            }),
        // Without the registry: the Vanilla Nether's roof.
        has_ceiling: field("has_ceiling")
            .and_then(Value::as_bool)
            .unwrap_or(json.is_none() && kind == names::dimension::THE_NETHER),
        has_ender_dragon_fight: flag("has_ender_dragon_fight"),
        ..environment_facts(packs, kind, json.as_ref())
    };
    // A clock's index is its position in the world clock registry (`Clocks::index`).
    let clock = field("default_clock")
        .and_then(Value::as_str)
        .and_then(|c| {
            packs?
                .registry(names::registry::WORLD_CLOCK)?
                .entries()
                .iter()
                .position(|e| e.id == c)
        });
    (facts, clock)
}

/// The environment of a dimension type: its light rules, `gameplay` attributes and timelines.
/// Without the registry: the values of Vanilla's dimension types.
fn environment_facts(
    packs: Option<&LoadedPacks>,
    kind: &str,
    json: Option<&Value>,
) -> DimensionFacts {
    let mut facts = vanilla_environment(kind);
    let Some(json) = json else {
        return facts;
    };
    let field = |key: &str| json.get(key);
    let attribute = |name: &str| field("attributes").and_then(|a| a.get(name));
    let int = |v: &Value| v.as_i64().and_then(|v| i32::try_from(v).ok());
    facts.has_sky_light = field("has_skylight")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    facts.has_fixed_time = field("has_fixed_time")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    {
        facts.ambient_light = field("ambient_light")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32;
        facts.sky_light_level = attribute(names::environment_attribute::GAMEPLAY_SKY_LIGHT_LEVEL)
            .and_then(Value::as_f64)
            .map_or(15.0, |v| v.clamp(0.0, 15.0) as f32);
    }
    facts.monster_block_light_limit = field("monster_spawn_block_light_limit")
        .and_then(int)
        .unwrap_or(0);
    facts.monster_light_test = match field("monster_spawn_light_level") {
        Some(Value::Number(n)) => {
            let v = int(&Value::Number(n.clone())).unwrap_or(0);
            (v, v)
        }
        Some(p) => {
            let p = p.get("value").unwrap_or(p);
            (
                p.get("min_inclusive").and_then(int).unwrap_or(0),
                p.get("max_inclusive").and_then(int).unwrap_or(0),
            )
        }
        None => (0, 0),
    };
    let flag =
        |name: &str, default: bool| attribute(name).and_then(Value::as_bool).unwrap_or(default);
    facts.nether_portal_spawns_piglins = flag(
        names::environment_attribute::GAMEPLAY_NETHER_PORTAL_SPAWNS_PIGLIN,
        false,
    );
    facts.can_start_raid = flag(names::environment_attribute::GAMEPLAY_CAN_START_RAID, true);
    facts.piglins_zombify = flag(names::environment_attribute::GAMEPLAY_PIGLINS_ZOMBIFY, true);
    let mut timelines = DimensionTimelines::default();
    let mut add = |id: &str| match &*qualify(id) {
        names::timeline::DAY => timelines.day = true,
        names::timeline::MOON => timelines.moon = true,
        names::timeline::EARLY_GAME => timelines.early_game = true,
        _ => {}
    };
    let mut entry = |s: &str| match HolderSetRef::parse(s) {
        HolderSetRef::Tag(tag) => packs
            .and_then(|p| p.tags(names::registry::TIMELINE))
            .and_then(|t| t.get(&*tag))
            .into_iter()
            .flatten()
            .for_each(|id| add(id)),
        HolderSetRef::Id(id) => add(&id),
    };
    match field("timelines") {
        Some(Value::String(s)) => entry(s),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).for_each(&mut entry),
        _ => {}
    }
    facts.timelines = timelines;
    facts
}

/// The environment of Vanilla's dimension types, for servers without data packs.
fn vanilla_environment(kind: &str) -> DimensionFacts {
    let overworld = DimensionFacts {
        coordinate_scale: 1.0,
        logical_height: 384,
        has_ceiling: false,
        has_ender_dragon_fight: false,
        has_sky_light: true,
        has_fixed_time: false,
        ambient_light: 0.0,
        monster_block_light_limit: 0,
        monster_light_test: (0, 7),
        sky_light_level: 15.0,
        nether_portal_spawns_piglins: true,
        can_start_raid: true,
        piglins_zombify: true,
        timelines: DimensionTimelines {
            day: true,
            moon: true,
            early_game: true,
        },
    };
    match kind {
        names::dimension::THE_NETHER => DimensionFacts {
            has_sky_light: false,
            has_fixed_time: true,
            ambient_light: 0.1,
            monster_block_light_limit: 15,
            monster_light_test: (7, 7),
            sky_light_level: 4.0,
            nether_portal_spawns_piglins: false,
            can_start_raid: false,
            piglins_zombify: false,
            timelines: DimensionTimelines::default(),
            ..overworld
        },
        names::dimension::THE_END => DimensionFacts {
            has_fixed_time: true,
            ambient_light: 0.25,
            monster_light_test: (15, 15),
            nether_portal_spawns_piglins: false,
            timelines: DimensionTimelines::default(),
            ..overworld
        },
        _ => overworld,
    }
}

/// The facts of dimension type `kind` (Vanilla's values without data packs).
pub fn facts_of(packs: Option<&LoadedPacks>, kind: &str) -> DimensionFacts {
    type_facts(packs, kind).0
}

/// Vanilla's `DimensionType` checks of the build height: both multiples of 16, a height of
/// 16 to 4064 blocks, and `min_y` .. `min_y + height` within -2032 .. 2032.
pub fn check_bounds(min_y: i32, height: u32) -> Result<(), String> {
    const Y_SIZE: i64 = 4064;
    const MAX_Y: i64 = Y_SIZE / 2 - 1;
    const MIN_Y: i64 = MAX_Y - Y_SIZE + 1;
    let (min, size) = (i64::from(min_y), i64::from(height));
    if !(16..=Y_SIZE).contains(&size) {
        return Err(format!("height {height} is not between 16 and {Y_SIZE}"));
    }
    if size % 16 != 0 || min % 16 != 0 {
        return Err(format!(
            "min_y {min_y} and height {height} must be multiples of 16"
        ));
    }
    if min < MIN_Y || min + size > MAX_Y + 1 {
        return Err(format!(
            "min_y {min_y} with height {height} leaves the build limits {MIN_Y} to {}",
            MAX_Y + 1
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The environment follows the dimension type's data, not its key (#316): a custom type
    /// with the day timeline and its own light rules, and Vanilla's End without data packs.
    #[test]
    fn environment_from_the_dimension_type() {
        let json: Value = serde_json::json!({
            "ambient_light": 0.5,
            "has_skylight": true,
            "monster_spawn_block_light_limit": 3,
            "monster_spawn_light_level": {"type": "minecraft:uniform", "min_inclusive": 2, "max_inclusive": 9},
            "attributes": {
                "minecraft:gameplay/sky_light_level": 10.0,
                "minecraft:gameplay/can_start_raid": false,
                "minecraft:gameplay/nether_portal_spawns_piglin": true
            },
            "timelines": ["minecraft:day"]
        });
        let f = environment_facts(None, "example:lobby", Some(&json));
        assert_eq!(f.ambient_light, 0.5);
        assert_eq!(f.monster_block_light_limit, 3);
        assert_eq!(f.monster_light_test, (2, 9));
        assert_eq!(f.sky_light_level, 10.0);
        assert!(!f.can_start_raid && f.nether_portal_spawns_piglins && f.piglins_zombify);
        assert!(f.timelines.day && !f.timelines.moon);
        let end = facts_of(None, "minecraft:the_end");
        assert!(end.has_sky_light && !end.timelines.day);
        assert_eq!(
            (end.ambient_light, end.monster_light_test),
            (0.25, (15, 15))
        );
    }

    /// Timeline `#tag`s and ids without a namespace are `minecraft` ones.
    #[test]
    fn timelines_without_namespace() {
        use hybrid_platform::fs;
        let dir = std::env::temp_dir().join(format!("ss-timeline-tag-{}", std::process::id()));
        let data = dir.join("data/minecraft");
        fs::create_dir_all(data.join("timeline")).unwrap();
        fs::create_dir_all(data.join("tags/timeline")).unwrap();
        fs::write(data.join("timeline/day.json"), "{}").unwrap();
        fs::write(
            data.join("tags/timeline/daylight.json"),
            r#"{"values": ["minecraft:day"]}"#,
        )
        .unwrap();
        let packs = hybrid_datapack::load(&[dir.as_path()]).unwrap();
        fs::remove_dir_all(&dir).ok();
        let json = serde_json::json!({"timelines": ["#daylight", "moon"]});
        let f = environment_facts(Some(&packs), "example:lobby", Some(&json));
        assert!(f.timelines.day && f.timelines.moon && !f.timelines.early_game);
    }

    /// `logicalHeight` comes from the dimension type (chorus fruit clamp, I1-04 of #272).
    #[test]
    fn logical_height_by_dimension_type() {
        let dims = Dimensions::vanilla();
        assert_eq!(dims.logical_height_of("minecraft:overworld"), 384);
        assert_eq!(dims.logical_height_of("minecraft:the_nether"), 128);
        assert_eq!(dims.logical_height_of("minecraft:the_end"), 256);
        dims.register(
            "minecraft:caves",
            "minecraft:the_nether",
            Some("caves"),
            None,
            0,
        )
        .unwrap();
        assert_eq!(dims.logical_height_of("minecraft:caves"), 128);
    }

    /// A world publishes its players only once a broadcast asked, and forgets them unloaded.
    #[test]
    fn players_after_the_first_ask() {
        let dims = Dimensions::vanilla();
        let lobby = dims
            .register(
                "minecraft:lobby",
                "minecraft:overworld",
                Some("lobby"),
                None,
                0,
            )
            .unwrap();
        dims.set_loaded(lobby, true);
        assert!(!dims.players_wanted(lobby));
        assert!(dims.players(lobby).is_none());
        assert!(dims.players_wanted(lobby));
        let at = hybrid_base::Vec3::new(1.0, 2.0, 3.0);
        dims.publish_players(lobby, Arc::from([(7u128, at)]));
        assert_eq!(dims.players(lobby).as_deref(), Some(&[(7u128, at)][..]));
        dims.set_loaded(lobby, false);
        assert!(dims.players(lobby).is_none());
    }

    #[test]
    fn extra_worlds_keep_their_index() {
        let dims = Dimensions::vanilla();
        assert_eq!(dims.worlds().count(), 3);
        let lobby = dims
            .register(
                "minecraft:lobby",
                "minecraft:overworld",
                Some("lobby"),
                None,
                0,
            )
            .unwrap();
        assert_eq!(lobby, WorldId(3));
        assert!(!dims.is_loaded(lobby));
        assert_eq!(dims.world("minecraft:lobby"), None);
        dims.set_loaded(lobby, true);
        assert_eq!(dims.world("minecraft:lobby"), Some(lobby));
        assert_eq!(dims.extra_environment(lobby), Some(Environment::Normal));
        assert!(
            dims.register(
                "minecraft:lobby",
                "minecraft:overworld",
                Some("lobby"),
                None,
                0
            )
            .is_err()
        );
        dims.set_loaded(lobby, false);
        assert_eq!(dims.names().count(), 3);
        assert_eq!(
            dims.register(
                "minecraft:lobby",
                "minecraft:overworld",
                Some("lobby"),
                None,
                0
            ),
            Ok(lobby)
        );
        assert!(
            dims.register(
                "minecraft:lobby",
                "minecraft:the_nether",
                Some("lobby"),
                None,
                0
            )
            .is_err()
        );
        assert!(
            dims.register("minecraft:overworld", "minecraft:overworld", None, None, 0)
                .is_err()
        );
        let more: Vec<WorldId> = (0..40)
            .map(|i| {
                dims.register(
                    &format!("minecraft:w{i}"),
                    "minecraft:the_end",
                    Some("w"),
                    None,
                    0,
                )
                .unwrap()
            })
            .collect();
        assert_eq!(more.last(), Some(&WorldId(43)));
        assert_eq!(dims.name(WorldId(43)), Some("minecraft:w39"));
    }
}
