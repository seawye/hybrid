//! What the worlds need at startup: the block facts, each dimension's [`WorldInfo`], the
//! compute pool as the chunk runtime's executor.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_chunk::slots::{
    BuiltInChanges, ChunkGenerator, ChunkGeneratorProvider, FlatGenerator, WorldInfo,
};
use hybrid_datapack::LoadedPacks;
use hybrid_worldgen::settings::NoiseGeneratorSettings;
use hybrid_worldgen::{DimensionSpec, TerrainGenerator, VanillaChunkGenerator};

mod debug_generator;
mod executor;
mod flat_settings;
mod spawn_table;
use crate::server::StartError;
use debug_generator::DebugGenerator;
pub(crate) use executor::ComputeExecutor;
pub(crate) use hybrid_command_exec::nbt_json::nbt_to_json;
use hybrid_nbt::json::to_nbt as json_to_nbt;
pub use spawn_table::spawn_table;

/// Installs the per-state block facts the chunk format needs (once per process). Without data
/// packs (tests) the heightmap tags are empty and there is one biome.
pub(crate) fn install_facts(packs: Option<&LoadedPacks>) -> Result<(), StartError> {
    let Some(packs) = packs else {
        hybrid_chunk::facts::install_vanilla(&[], &[], 1);
        return Ok(());
    };
    let tag = |name: &str| {
        packs
            .tag_ids(names::registry::BLOCK, name)
            .map_err(|e| StartError::Io(format!("data packs: {e:?}")))
    };
    let biomes = packs
        .registry(names::registry::WORLDGEN_BIOME)
        .map_or(0, |r| r.entries().len());
    hybrid_chunk::facts::install_vanilla(
        &tag(hybrid_data::tags::block::BLOCKS_MOTION_IN_HEIGHTMAP.name())?,
        &tag(hybrid_data::tags::block::BLOCKS_MOTION_IN_HEIGHTMAP_NO_LEAVES.name())?,
        u32::try_from(biomes).unwrap_or(u32::MAX),
    );
    Ok(())
}

/// `level-seed`: a number, or any other text hashed like Java's `String.hashCode`; `None` if
/// empty.
pub(crate) fn parse_seed(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some(text.parse::<i64>().unwrap_or_else(|_| {
        let hash = text
            .encode_utf16()
            .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)));
        i64::from(hash)
    }))
}

/// A seed for a new world without `level-seed` (`WorldOptions.randomSeed`).
pub(crate) fn random_seed() -> i64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    if let Ok(now) = hybrid_platform::time::wall().duration_since(hybrid_platform::time::UNIX_EPOCH)
    {
        hasher.write_u128(now.as_nanos());
    }
    hasher.finish() as i64
}

/// Saved data id of Vanilla's `WorldGenSettings`.
pub(crate) const WORLD_GEN_SETTINGS: &str = "minecraft:world_gen_settings";

/// Vanilla's `WorldGenSettings` of a world: the seed and the dimensions (`LevelStem`s) the server
/// loads, with each one's dimension type and generator.
#[derive(Debug, Clone)]
pub(crate) struct WorldGen {
    /// World seed.
    pub(crate) seed: i64,
    /// `generate_structures`.
    pub(crate) generate_structures: bool,
    /// `bonus_chest` (Bukkit's `hasBonusChest`; this server places none).
    pub(crate) bonus_chest: bool,
    /// The dimensions in Vanilla's order (`WorldDimensions.keysInOrder`).
    stems: Vec<Stem>,
}

/// One dimension (`LevelStem`): its key, its dimension type and its generator JSON.
#[derive(Debug, Clone)]
struct Stem {
    id: String,
    kind: String,
    generator: Option<serde_json::Value>,
    /// The dimension's own seed: a plugin world of the default world saved with settings of
    /// its own in its dimension folder (Paper 26 keeps the worlds it creates there); `None`
    /// takes the world seed.
    seed: Option<i64>,
}

impl Stem {
    /// A stem from its JSON (`{"type": ..., "generator": ...}`); a type given inline is taken
    /// as the dimension's own key.
    fn from_json(id: &str, json: &serde_json::Value) -> Stem {
        Stem {
            id: id.to_owned(),
            kind: json
                .get("type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(id)
                .to_owned(),
            generator: json.get("generator").cloned(),
            seed: None,
        }
    }
}

impl WorldGen {
    /// Reads the world's `data/minecraft/world_gen_settings.dat` (Paper keeps it in the
    /// overworld's folder); `None` if there is none.
    pub(crate) fn load(level_dir: &Path) -> Result<Option<Self>, StartError> {
        let overworld = hybrid_storage::dimension_dir(level_dir, names::dimension::OVERWORLD);
        for dir in [level_dir, overworld.as_path()] {
            let data = hybrid_storage::read_saved_data(dir, WORLD_GEN_SETTINGS)
                .map_err(|e| StartError::io(dir, &e))?;
            if let Some(data) = data {
                return Ok(Some(Self::from_nbt(&data)));
            }
        }
        Ok(None)
    }

    /// No saved settings: seed 0, no saved dimensions.
    pub(crate) fn empty() -> Self {
        Self {
            seed: 0,
            generate_structures: true,
            bonus_chest: false,
            stems: Vec::new(),
        }
    }

    /// Adds the dimensions of the data packs (`minecraft:dimension`), which take precedence
    /// over the saved ones, and orders them like `WorldDimensions.bake`: the overworld, the
    /// nether and the end first (always present here), then the others by key.
    pub(crate) fn bake(mut self, packs: Option<&LoadedPacks>) -> Self {
        if let Some(registry) = packs.and_then(|p| p.registry(names::registry::DIMENSION)) {
            for entry in registry.entries() {
                let Ok(json) = serde_json::from_str::<serde_json::Value>(entry.json.get()) else {
                    log::warn!("dimension {}: invalid JSON, skipped", entry.id);
                    continue;
                };
                let stem = Stem::from_json(&entry.id, &json);
                match self.stems.iter_mut().find(|s| s.id == entry.id) {
                    Some(old) => *old = stem,
                    None => self.stems.push(stem),
                }
            }
        }
        for id in crate::server::VANILLA_DIMENSIONS {
            if !self.stems.iter().any(|s| s.id == id) {
                self.stems.push(Stem {
                    id: id.to_owned(),
                    kind: id.to_owned(),
                    generator: None,
                    seed: None,
                });
            }
        }
        let rank = |id: &str| {
            crate::server::VANILLA_DIMENSIONS
                .iter()
                .position(|d| *d == id)
                .unwrap_or(crate::server::VANILLA_DIMENSIONS.len())
        };
        self.stems
            .sort_by(|a, b| rank(&a.id).cmp(&rank(&b.id)).then_with(|| a.id.cmp(&b.id)));
        self
    }

    /// The dimensions the server loads, in tick order.
    pub(crate) fn dimensions(&self, packs: Option<&LoadedPacks>) -> crate::dimensions::Dimensions {
        crate::dimensions::Dimensions::new(
            self.stems
                .iter()
                .map(|s| (s.id.clone(), s.kind.clone(), s.seed.unwrap_or(self.seed)))
                .collect(),
            packs,
        )
    }

    pub(crate) fn load_or_create(
        level_dir: &Path,
        properties: &hybrid_config::ServerProperties,
        packs: Option<&LoadedPacks>,
    ) -> Result<Self, StartError> {
        let generator_settings =
            flat_settings::parse(&properties.generator_settings).map_err(|message| {
                StartError::Config(hybrid_config::ConfigError {
                    path: PathBuf::from("server.properties"),
                    message,
                })
            })?;
        if let Some(world_gen) = Self::load(level_dir)? {
            return world_gen.bake(packs).with_own_seeds(level_dir);
        }
        let seed = crate::world_format::new_world_seed(level_dir, &properties.level_seed);
        let preset = match properties.level_type.trim().to_lowercase().as_str() {
            "" | "default" | names::dispense_behavior::DEFAULT => {
                names::worldgen::world_preset::NORMAL.to_owned()
            }
            name => hybrid_data::registry::qualify(name).into_owned(),
        };
        let dimensions = packs
            .and_then(|p| p.registry(names::registry::WORLDGEN_WORLD_PRESET))
            .and_then(|r| r.get(&preset))
            .and_then(|entry| serde_json::from_str::<serde_json::Value>(entry.json.get()).ok())
            .and_then(|json| json.get("dimensions").cloned());
        let Some(serde_json::Value::Object(dimensions)) = dimensions else {
            // Without data packs (tests) there are no presets: the flat stand-in everywhere.
            return Ok(Self {
                seed,
                generate_structures: properties.generate_structures,
                bonus_chest: false,
                stems: Vec::new(),
            }
            .bake(packs));
        };
        let mut dimensions = dimensions;
        if preset == names::worldgen::world_preset::FLAT
            && let Some(generator) = flat_settings::flat_generator(&generator_settings, &|r, id| {
                flat_settings::registry_has(packs, r, id)
            })
            && let Some(serde_json::Value::Object(overworld)) =
                dimensions.get_mut(names::dimension::OVERWORLD)
        {
            overworld.insert("generator".to_owned(), generator);
        }
        let mut stems = hybrid_nbt::Compound::new();
        for (key, stem) in &dimensions {
            if let hybrid_nbt::Tag::Compound(stem) = json_to_nbt(stem) {
                stems.insert(key.clone(), stem);
            }
        }
        let data = hybrid_nbt::Compound::new()
            .with("generate_structures", properties.generate_structures)
            .with("bonus_chest", false)
            .with("seed", seed)
            .with("dimensions", stems);
        hybrid_storage::write_saved_data(level_dir, WORLD_GEN_SETTINGS, data.clone())
            .map_err(|e| StartError::io(level_dir, &e))?;
        log::info!("New world: preset {preset}, seed {seed}");
        Ok(Self::from_nbt(&data).bake(packs))
    }

    /// Takes the seeds of the plugin dimensions (not `minecraft:`) that saved world settings of
    /// their own in their dimension folder of `level_dir`: a world a plugin created there (a
    /// data pack dimension of the same key loads it at the next start) keeps its seed. A folder
    /// such a world was saved in before is moved there first
    /// ([`crate::worlds::adopt_old_plugin_world`]).
    fn with_own_seeds(mut self, level_dir: &Path) -> Result<Self, StartError> {
        for stem in &mut self.stems {
            if crate::worlds::plugin_key_dir(level_dir, &stem.id).is_none() {
                continue;
            }
            let server_dir = level_dir.parent().unwrap_or(Path::new(""));
            crate::worlds::adopt_old_plugin_world(server_dir, level_dir, &stem.id)
                .map_err(StartError::Io)?;
            let dir = hybrid_storage::dimension_dir(level_dir, &stem.id);
            hybrid_storage::new_world::recover(&dir).map_err(|e| StartError::io(&dir, &e))?;
            let data = hybrid_storage::read_saved_data(&dir, WORLD_GEN_SETTINGS)
                .map_err(|e| StartError::io(&dir, &e))?;
            stem.seed = data.map(|d| Self::from_nbt(&d).seed);
        }
        Ok(self)
    }

    /// The seed of `dimension`: its own (`with_own_seeds`), else the world seed.
    pub(crate) fn seed_of(&self, dimension: &str) -> i64 {
        self.stems
            .iter()
            .find(|s| s.id == dimension)
            .and_then(|s| s.seed)
            .unwrap_or(self.seed)
    }

    /// The settings of an extra world: one dimension `id` of type `kind` with `generator`
    /// (`None`: the classic flat layers), written to `level_dir` like Vanilla's
    /// `world_gen_settings.dat`.
    pub(crate) fn create_single(
        level_dir: &Path,
        (id, kind): (&str, &str),
        generator: Option<&serde_json::Value>,
        seed: i64,
        generate_structures: bool,
    ) -> Result<Self, StartError> {
        let mut stem = hybrid_nbt::Compound::new().with("type", kind);
        if let Some(generator) = &generator
            && let hybrid_nbt::Tag::Compound(generator) = json_to_nbt(generator)
        {
            stem.insert("generator", generator);
        }
        let data = hybrid_nbt::Compound::new()
            .with("generate_structures", generate_structures)
            .with("bonus_chest", false)
            .with("seed", seed)
            .with("dimensions", hybrid_nbt::Compound::new().with(id, stem));
        hybrid_storage::write_saved_data(level_dir, WORLD_GEN_SETTINGS, data.clone())
            .map_err(|e| StartError::io(level_dir, &e))?;
        Ok(Self::from_nbt(&data))
    }

    /// The dimension type of a saved dimension.
    pub(crate) fn kind_of(&self, dimension: &str) -> Option<&str> {
        self.stems
            .iter()
            .find(|s| s.id == dimension)
            .map(|s| s.kind.as_str())
    }

    /// The saved dimension `from` under the key `to` (an extra world whose files another
    /// server wrote under Vanilla's key).
    pub(crate) fn renamed(mut self, from: &str, to: &str) -> Self {
        self.stems.retain(|s| s.id == from);
        for stem in &mut self.stems {
            to.clone_into(&mut stem.id);
        }
        self
    }

    /// The generator JSON of a dimension, if it has one.
    pub(crate) fn generator_json(&self, dimension: &str) -> Option<serde_json::Value> {
        self.generator(dimension).cloned()
    }

    fn from_nbt(data: &hybrid_nbt::Compound) -> Self {
        let seed = data
            .get("seed")
            .and_then(hybrid_nbt::Tag::as_i64)
            .unwrap_or(0);
        let mut stems = Vec::new();
        if let Some(dimensions) = data
            .get("dimensions")
            .and_then(hybrid_nbt::Tag::as_compound)
        {
            for (key, stem) in dimensions.iter() {
                if !hybrid_storage::valid_dimension_key(key) {
                    log::error!("Skipping the dimension {key:?} of the world: not a valid key");
                    continue;
                }
                stems.push(Stem::from_json(key, &nbt_to_json(stem)));
            }
        }
        // Vanilla reads a missing or non-numeric value as `true`.
        let generate_structures = data.get_bool_or("generate_structures", true);
        Self {
            seed,
            generate_structures,
            bonus_chest: data.get_bool_or("bonus_chest", false),
            stems,
        }
    }

    /// The generator JSON of a dimension.
    fn generator(&self, dimension: &str) -> Option<&serde_json::Value> {
        self.stems
            .iter()
            .find(|s| s.id == dimension)?
            .generator
            .as_ref()
    }

    /// The total height of the overworld's flat layers (`FlatLevelSource.getSpawnHeight` takes
    /// it); `None` for other generators.
    pub(crate) fn flat_spawn_height(&self) -> Option<i32> {
        self.flat_spawn_height_of(names::dimension::OVERWORLD)
    }

    /// The total height of a dimension's flat layers; `None` for other generators.
    pub(crate) fn flat_spawn_height_of(&self, dimension: &str) -> Option<i32> {
        let generator = self.generator(dimension)?;
        if generator.get("type").and_then(|t| t.as_str())
            != Some(names::worldgen::world_preset::FLAT)
        {
            return None;
        }
        let layers = generator.get("settings")?.get("layers")?.as_array()?;
        Some(
            layers
                .iter()
                .filter_map(|l| l.get("height")?.as_i64())
                .map(|h| i32::try_from(h).unwrap_or(0))
                .sum(),
        )
    }

    /// The sea level of a dimension's generator (`ChunkGenerator.getSeaLevel`): its noise
    /// settings', Vanilla's -63 for flat and other generators.
    pub(crate) fn sea_level_of(&self, packs: Option<&LoadedPacks>, dimension: &str) -> i32 {
        self.noise_settings_of(packs, dimension)
            .and_then(|json| json.get("sea_level")?.as_i64())
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(-63)
    }

    /// `legacy_random_source` of a dimension's noise settings (the nether and the end): the
    /// algorithm of its `RandomState`, also of `WorldGenRegion.getRandom()`. Flat and other
    /// generators use `NoiseGeneratorSettings.dummy()`'s Xoroshiro.
    pub(crate) fn legacy_random_source_of(
        &self,
        packs: Option<&LoadedPacks>,
        dimension: &str,
    ) -> bool {
        self.noise_settings_of(packs, dimension)
            .and_then(|json| json.get("legacy_random_source")?.as_bool())
            .unwrap_or(false)
    }

    /// The noise settings of a dimension's generator, by id or inline.
    fn noise_settings_of(
        &self,
        packs: Option<&LoadedPacks>,
        dimension: &str,
    ) -> Option<serde_json::Value> {
        self.generator(dimension)
            .and_then(|g| match g.get("settings")? {
                serde_json::Value::String(id) => packs?
                    .registry(names::registry::WORLDGEN_NOISE_SETTINGS)?
                    .get(id)
                    .and_then(|entry| serde_json::from_str(entry.json.get()).ok()),
                inline => Some(inline.clone()),
            })
    }

    /// Whether the overworld uses the flat generator (`is_flat` of the login packet).
    pub(crate) fn is_flat(&self) -> bool {
        self.is_flat_of(names::dimension::OVERWORLD)
    }

    /// Whether a dimension's generator is Vanilla's flat one (Bukkit's `WorldType.FLAT`).
    pub(crate) fn has_flat_generator(&self, dimension: &str) -> bool {
        self.generator(dimension)
            .and_then(|g| g.get("type")?.as_str())
            .is_some_and(|t| {
                hybrid_data::registry::qualify(t) == names::worldgen::chunk_generator::FLAT
            })
    }

    /// Whether a dimension uses no noise generator (`is_flat` of the login packet).
    pub(crate) fn is_flat_of(&self, dimension: &str) -> bool {
        self.generator(dimension).is_none_or(|g| {
            g.get("type").and_then(|t| t.as_str()) != Some(names::worldgen::chunk_generator::NOISE)
        })
    }
}

/// The built-in `chunk-generator` slot: Vanilla's noise generator for `minecraft:noise`
/// dimensions, the classic flat layers for everything else.
#[derive(Debug)]
pub(crate) struct BuiltInGenerators {
    pub(crate) packs: Option<Arc<LoadedPacks>>,
    pub(crate) world_gen: WorldGen,
    /// The noise generators made, by dimension, for the levels (`/locate`).
    pub(crate) created: GeneratorsByDimension,
    /// The settings of the extra worlds, by dimension key.
    pub(crate) extra: ExtraWorldGens,
    /// The server's structure template cache.
    pub(crate) templates: Arc<hybrid_worldgen::template::StructureTemplateManager>,
    /// The configuration, for each world's `generation.feature-seed`.
    pub(crate) config: Arc<hybrid_config::Config>,
    /// Most chunks per world with dense blocks ([`crate::budget::MemoryPlan::dense_chunks`]).
    pub(crate) dense_chunks: usize,
    /// How much smaller the generators' shared caches are
    /// ([`crate::budget::MemoryPlan::worldgen_cache_shift`]).
    pub(crate) worldgen_cache_shift: u32,
    /// Java's own `Math` results for the ulp-sensitive decisions (#300): `vanilla` profile only.
    pub(crate) java_math: Option<Arc<dyn hybrid_base::jmath::MathOracle>>,
}

/// The generator settings of the extra worlds by dimension key, shared with the server.
pub(crate) type ExtraWorldGens =
    Arc<std::sync::Mutex<hybrid_base::hash::FxHashMap<String, WorldGen>>>;

/// Terrain generators by dimension, shared with the levels.
pub(crate) type GeneratorsByDimension =
    Arc<std::sync::Mutex<hybrid_base::hash::FxHashMap<String, hybrid_game::level::Generation>>>;

impl BuiltInGenerators {
    /// Refuses `changes` a generator of `kind` cannot make: density functions need the noise
    /// generator, feature rules one with a features step (noise, or flat with data packs).
    fn check_changes(
        &self,
        world: &WorldInfo,
        kind: Option<&str>,
        changes: &BuiltInChanges,
    ) -> Result<(), String> {
        use names::worldgen::chunk_generator::{FLAT, NOISE};
        if !changes.densities.is_empty() && kind != Some(NOISE) {
            return Err(format!(
                "{}: only a noise generator can use plugin density functions",
                world.dimension
            ));
        }
        let places_features = kind == Some(NOISE) || (kind == Some(FLAT) && self.packs.is_some());
        if !changes.features.is_empty() && !places_features {
            return Err(format!(
                "{}: only a noise or flat generator can use feature rules",
                world.dimension
            ));
        }
        Ok(())
    }
}

impl ChunkGeneratorProvider for BuiltInGenerators {
    fn create(&self, world: &WorldInfo) -> Result<Arc<dyn ChunkGenerator>, String> {
        self.create_with(world, &BuiltInChanges::default())
    }

    /// The noise generator samples a plugin's density functions instead of the named density
    /// functions they replace; other generators take none. The noise and flat generators
    /// place features by the plugin's feature rules.
    fn create_with(
        &self,
        world: &WorldInfo,
        changes: &BuiltInChanges,
    ) -> Result<Arc<dyn ChunkGenerator>, String> {
        let extra = self
            .extra
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&world.dimension)
            .cloned();
        let world_gen = extra.as_ref().unwrap_or(&self.world_gen);
        let generator = world_gen.generator(&world.dimension);
        let kind = generator
            .and_then(|g| g.get("type"))
            .and_then(|t| t.as_str());
        self.check_changes(world, kind, changes)?;
        match kind {
            Some(names::worldgen::chunk_generator::FLAT) if self.packs.is_none() => {
                return Ok(Arc::new(flat_generator(
                    world,
                    generator.and_then(|g| g.get("settings")),
                )));
            }
            Some(names::worldgen::chunk_generator::DEBUG) => {
                return Ok(Arc::new(DebugGenerator::new(world)));
            }
            _ => {}
        }
        // `FlatLevelSource`: layers, the flat biome's adjusted features and the structure
        // overrides, through the same pipeline as the noise generator.
        let flat = match kind {
            Some(names::worldgen::chunk_generator::FLAT) => {
                Some(match generator.and_then(|g| g.get("settings")) {
                    Some(settings) => hybrid_worldgen::FlatSettings::from_json(settings)
                        .map_err(|e| format!("{}: {e}", world.dimension))?,
                    None => hybrid_worldgen::FlatSettings::classic(),
                })
            }
            _ => None,
        };
        let (Some(packs), Some(generator), true) = (
            self.packs.as_ref(),
            generator,
            flat.is_some() || kind == Some(names::worldgen::chunk_generator::NOISE),
        ) else {
            if let Some(kind) = kind {
                log::warn!(
                    "{}: generator {kind} is not supported, using flat",
                    world.dimension
                );
            }
            return Ok(Arc::new(FlatGenerator::classic(world)));
        };
        // A `worldgen/noise_settings` id or inline settings (`RegistryFileCodec`).
        let (noise_settings, biome_source) = if flat.is_some() {
            (serde_json::Value::Null, &serde_json::Value::Null)
        } else {
            (
                generator
                    .get("settings")
                    .ok_or("no noise settings")?
                    .clone(),
                generator.get("biome_source").ok_or("no biome source")?,
            )
        };
        let (min_y, has_sky_light) = (world.min_y, world.has_sky_light);
        let height = i32::try_from(world.height).map_err(|e| e.to_string())?;
        // Validate the packs while opening the world can still fail. After a memory release
        // the generator rebuilds from the same registries.
        let terrain = {
            let (packs, biome_source) = (Arc::clone(packs), biome_source.clone());
            let (seed, dimension) = (world_gen.seed_of(&world.dimension), world.dimension.clone());
            let templates = Arc::clone(&self.templates);
            let feature_seed = self.config.world_rules(&dimension).generation.feature_seed;
            let dense_chunks = self.dense_chunks;
            let cache_shift = self.worldgen_cache_shift;
            let java_math = self.java_math.clone();
            let changes = changes.clone();
            hybrid_worldgen::SharedTerrain::rebuildable(move || {
                let started = hybrid_platform::time::now();
                let spec = DimensionSpec {
                    noise_settings: noise_settings.as_str().unwrap_or_default(),
                    biome_source: &biome_source,
                    min_y,
                    height,
                    has_sky_light,
                };
                let mut terrain = match &flat {
                    Some(flat) => TerrainGenerator::flat_with_templates(
                        &packs,
                        flat,
                        min_y,
                        height,
                        has_sky_light,
                        seed,
                        Arc::clone(&templates),
                    ),
                    None => NoiseGeneratorSettings::from_holder(&packs, &noise_settings).and_then(
                        |mut settings| {
                            settings.replace_densities(&packs, &changes.densities)?;
                            TerrainGenerator::with_settings(
                                &packs,
                                spec,
                                settings,
                                seed,
                                Arc::clone(&templates),
                            )
                        },
                    ),
                };
                log::debug!(
                    "{dimension}: terrain generator built in {:.0?}",
                    started.elapsed()
                );
                if let Ok(t) = &mut terrain
                    && let Err(e) = apply_feature_rules(t, &packs, &changes)
                {
                    terrain = Err(e);
                }
                if let Ok(terrain) = &mut terrain {
                    terrain.limit_dense_chunks(dense_chunks);
                    terrain.shrink_caches(cache_shift);
                    let seed = &terrain.features().feature_seed;
                    seed.store(feature_seed, std::sync::atomic::Ordering::Relaxed);
                    if let Some(oracle) = &java_math {
                        let _ = terrain.features().env.java_math.set(Arc::clone(oracle));
                    }
                }
                terrain
            })
            .map_err(|e| format!("cannot load world generation data: {e}"))?
        };
        let key = hybrid_worldgen::memo_key(
            packs,
            generator,
            world_gen.seed_of(&world.dimension),
            min_y,
            height,
            &changes.densities,
        );
        // Without a key (a plugin's density function has none) it is searched anew each start.
        if let Some(key) = key {
            terrain.persist_memo(world.dir.join("data").join("hybrid-memo.bin"), key);
        }
        let generator = VanillaChunkGenerator::new(terrain, world.clone())
            .with_structures(world_gen.generate_structures);
        self.created
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(
                world.dimension.clone(),
                hybrid_game::level::Generation {
                    shared: generator.shared(),
                    dimension: world.dimension.clone(),
                    structures: generator.generates_structures(),
                },
            );
        Ok(Arc::new(generator))
    }
}

/// `FlatLevelSource` of `settings` (`FlatLevelGeneratorSettings`) without data packs: its layers
/// from the bottom of the world up and its biome. Without settings, Vanilla's default layers.
/// Lakes, features and structures need the data packs (the terrain generator's flat mode).
/// Applies a plugin generator's feature and carver rules and their per-chunk factors to
/// `terrain`.
fn apply_feature_rules(
    terrain: &mut TerrainGenerator,
    packs: &LoadedPacks,
    changes: &BuiltInChanges,
) -> Result<(), hybrid_worldgen::Error> {
    let factors = changes.feature_factors.clone();
    terrain
        .features_mut()
        .apply_rules(packs, &changes.features, factors.clone())?;
    terrain.apply_carver_rules(packs, &changes.carvers, factors)
}

fn flat_generator(world: &WorldInfo, settings: Option<&serde_json::Value>) -> FlatGenerator {
    let Some(settings) = settings else {
        return FlatGenerator::classic(world);
    };
    let mut states = Vec::new();
    for layer in settings
        .get("layers")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        let block = layer
            .get("block")
            .and_then(serde_json::Value::as_str)
            .and_then(hybrid_data::block::BlockId::by_name);
        let height = layer
            .get("height")
            .and_then(serde_json::Value::as_u64)
            .and_then(|h| usize::try_from(h).ok())
            .unwrap_or(0);
        match block {
            Some(block) => states.extend(std::iter::repeat_n(block.default_state().0, height)),
            None => log::warn!("{}: unknown flat layer block {layer}", world.dimension),
        }
    }
    states.truncate(usize::try_from(world.height).unwrap_or(usize::MAX));
    let mut info = world.clone();
    if let Some(biome) = settings
        .get("biome")
        .and_then(serde_json::Value::as_str)
        .and_then(|b| world.biomes.iter().position(|id| id == b))
        .and_then(|i| u16::try_from(i).ok())
    {
        info.default_biome = biome;
    }
    FlatGenerator::new(&info, &states)
}

/// The [`WorldInfo`] of a dimension stored in `dir`; its height and sky light come from its
/// dimension type `kind` (Vanilla's overworld values without data packs).
pub(crate) fn world_info(
    packs: Option<&LoadedPacks>,
    dir: PathBuf,
    dimension: &str,
    kind: &str,
    seed: i64,
) -> Result<WorldInfo, StartError> {
    let json: serde_json::Value = match packs {
        Some(packs) => {
            let entry = packs
                .registry(names::registry::DIMENSION_TYPE)
                .and_then(|r| r.get(kind))
                .ok_or_else(|| {
                    StartError::Io(format!("{dimension}: unknown dimension type {kind}"))
                })?;
            serde_json::from_str(entry.json.get())
                .map_err(|e| StartError::Io(format!("dimension type {kind}: {e}")))?
        }
        None => serde_json::json!({ "min_y": -64, "height": 384, "has_skylight": true }),
    };
    let int = |key: &str| json.get(key).and_then(serde_json::Value::as_i64);
    let min_y = int("min_y")
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0);
    let height = int("height")
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(256);
    crate::dimensions::check_bounds(min_y, height)
        .map_err(|e| StartError::Io(format!("{dimension}: dimension type {kind}: {e}")))?;
    let has_sky_light = json
        .get("has_skylight")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let biome_registry = packs.and_then(|p| p.registry(names::registry::WORLDGEN_BIOME));
    let biomes: Arc<[String]> = biome_registry.map_or_else(
        || Arc::from([names::worldgen::biome::PLAINS.to_owned()]),
        |r| r.entries().iter().map(|e| e.id.clone()).collect(),
    );
    let default_biome = biomes
        .iter()
        .position(|b| b == names::worldgen::biome::PLAINS)
        .and_then(|i| u16::try_from(i).ok())
        .unwrap_or(0);
    Ok(WorldInfo {
        dimension: dimension.to_owned(),
        dir,
        min_y,
        height,
        seed,
        has_sky_light,
        biomes,
        default_biome,
        air: hybrid_data::block::BlockState::AIR.0,
    })
}

/// `Entity.isInClouds` of a dimension type: its `visual/cloud_height` (default 192.33) where
/// its `visual/cloud_color` (default transparent) has some alpha; without data packs only the
/// Overworld has clouds.
fn cloud_height(
    color: Option<&serde_json::Value>,
    height: Option<&serde_json::Value>,
    without_data: bool,
) -> Option<f32> {
    let alpha = match color {
        Some(serde_json::Value::String(s)) => {
            let hex = s.trim_start_matches('#');
            match hex.len() {
                8 => u32::from_str_radix(hex, 16).map_or(0, |v| v >> 24),
                6 => 255,
                _ => 0,
            }
        }
        Some(serde_json::Value::Number(n)) => n
            .as_i64()
            .map_or(0, |v| u32::try_from((v >> 24) & 0xff).unwrap_or(0)),
        Some(serde_json::Value::Array(a)) => u32::from(
            a.get(3)
                .and_then(serde_json::Value::as_f64)
                .is_some_and(|w| w != 0.0),
        ),
        Some(_) => 0,
        None => u32::from(without_data),
    };
    let height = height
        .and_then(serde_json::Value::as_f64)
        .map_or(192.33, |h| h as f32);
    (alpha != 0).then_some(height)
}

/// The simulation settings of a world from its rules, `server.properties` and the
/// `gameplay` attributes of its dimension type. Game rules keep Vanilla's defaults until
/// game rules are stored. `stem` is the dimension whose level stem the world is (Bukkit's
/// `getTypeKey`): an extra world's environment's, else its own.
pub(crate) fn level_settings(
    packs: Option<&LoadedPacks>,
    info: &WorldInfo,
    (kind, stem): (&str, &str),
    rules: &hybrid_config::WorldRules,
    properties: &hybrid_config::ServerProperties,
) -> hybrid_game::level::LevelSettings {
    let attribute = |name: &str| {
        packs
            .and_then(|p| p.registry(names::registry::DIMENSION_TYPE))
            .and_then(|r| r.get(kind))
            .and_then(|entry| serde_json::from_str::<serde_json::Value>(entry.json.get()).ok())
            .and_then(|json| json.get("attributes")?.get(name)?.as_bool())
            .unwrap_or(false)
    };
    let infiniburn = packs
        .and_then(|p| p.registry(names::registry::DIMENSION_TYPE))
        .and_then(|r| r.get(kind))
        .and_then(|entry| serde_json::from_str::<serde_json::Value>(entry.json.get()).ok())
        .and_then(|json| Some(json.get("infiniburn")?.as_str()?.to_owned()))
        .map_or_else(Default::default, |tag| {
            hybrid_game::block::Infiniburn::from_tag(&tag)
        });
    let attribute_value = |name: &str| {
        packs
            .and_then(|p| p.registry(names::registry::DIMENSION_TYPE))
            .and_then(|r| r.get(kind))
            .and_then(|entry| serde_json::from_str::<serde_json::Value>(entry.json.get()).ok())
            .and_then(|json| json.get("attributes")?.get(name).cloned())
    };
    let bed_rule = |name: &str, default: hybrid_game::block::BedRule| {
        attribute_value(name)
            .and_then(|v| hybrid_game::block::BedRule::from_json(&v))
            .unwrap_or(default)
    };
    let mut settings = hybrid_game::level::LevelSettings {
        bed_rule: bed_rule(
            names::environment_attribute::GAMEPLAY_BED_RULE,
            hybrid_game::block::BedRule::can_sleep_when_dark(),
        ),
        straw_bed_rule: bed_rule(
            names::environment_attribute::GAMEPLAY_STRAW_BED_RULE,
            hybrid_game::block::BedRule::destroy_on_leave(),
        ),
        respawn_anchor_works: attribute(
            names::environment_attribute::GAMEPLAY_RESPAWN_ANCHOR_WORKS,
        ),
        dimension: info.dimension.clone(),
        infiniburn,
        fast_lava: attribute(names::environment_attribute::GAMEPLAY_FAST_LAVA),
        piglins_zombify: attribute_value(names::environment_attribute::GAMEPLAY_PIGLINS_ZOMBIFY)
            .and_then(|v| v.as_bool())
            .unwrap_or(packs.is_some() || info.dimension != names::dimension::THE_NETHER),
        water_evaporates: attribute(names::environment_attribute::GAMEPLAY_WATER_EVAPORATES),
        snow_golem_melts: attribute(names::environment_attribute::GAMEPLAY_SNOW_GOLEM_MELTS),
        cloud_height: cloud_height(
            attribute_value(names::environment_attribute::VISUAL_CLOUD_COLOR).as_ref(),
            attribute_value(names::environment_attribute::VISUAL_CLOUD_HEIGHT).as_ref(),
            packs.is_none() && info.dimension == names::dimension::OVERWORLD,
        ),
        increased_fire_burnout: attribute(
            names::environment_attribute::GAMEPLAY_INCREASED_FIRE_BURNOUT,
        ),
        has_sky_light: info.has_sky_light,
        // `BaseFireBlock.inPortalDimension` (Bukkit's `getTypeKey`).
        portal_dimension: matches!(
            stem,
            names::dimension::OVERWORLD | names::dimension::THE_NETHER
        ),
        end_stem: stem == names::dimension::THE_END,
        ..hybrid_game::level::LevelSettings::default()
    };
    apply_simulation_rules(
        &mut settings,
        rules,
        properties.max_chained_neighbor_updates,
    );
    settings
}

/// The exploit switches of `exploits` (decision D1).
pub(crate) fn exploit_settings(
    rules: &hybrid_config::WorldRules,
) -> hybrid_game::level::ExploitSettings {
    let e = &rules.exploits;
    hybrid_game::level::ExploitSettings {
        tnt_duplication: e.tnt_duplication,
        carpet_duplication: e.carpet_duplication,
        rail_duplication: e.rail_duplication,
        headless_pistons: e.headless_pistons,
        break_unbreakable_blocks: e.break_unbreakable_blocks,
        string_duplication: e.string_duplication,
        gravity_block_duplication: e.gravity_block_duplication,
    }
}

/// Sets the budgets of `performance.simulation`; `max_chained` is
/// `max-chained-neighbor-updates` of `server.properties`.
pub fn apply_simulation_rules(
    settings: &mut hybrid_game::level::LevelSettings,
    rules: &hybrid_config::WorldRules,
    max_chained: i32,
) {
    let simulation = &rules.simulation;
    settings.max_block_ticks = usize::try_from(simulation.max_block_ticks).unwrap_or(usize::MAX);
    settings.max_fluid_ticks = usize::try_from(simulation.max_fluid_ticks).unwrap_or(usize::MAX);
    settings.max_chained_neighbor_updates = max_chained;
    settings.exploits = exploit_settings(rules);
    settings.item_obfuscation = (&rules.item_obfuscation).into();
    settings.hidden_below = (rules.anti_xray.engine_mode != hybrid_config::AntiXrayMode::Disabled)
        .then_some(rules.anti_xray.max_block_height);
    let writing = &rules.writing;
    let size = |v: u32| usize::try_from(v).unwrap_or(usize::MAX);
    settings.writing = hybrid_game::level::WritingSettings {
        book_page_max_bytes: size(writing.book_page_max_bytes),
        book_max_bytes: size(writing.book_max_bytes),
        sign_line_max_length: size(writing.sign_line_max_length),
    };
    settings.hopper_transfer_cooldown = i32::from(rules.hoppers.transfer_cooldown);
    settings.hopper_check_cooldown = i32::from(rules.hoppers.check_cooldown);
    settings.hopper_sleep = rules.hoppers.sleep;
    settings.report_partial_pickups = rules.items.report_partial_pickups;
    settings.invulnerable_heal_exhaustion = rules.hunger.invulnerable_heal_exhaustion;
    settings.dismount_releases_sneak = rules.movement.dismount_releases_sneak;
    settings.xp_merge_radius = rules.items.xp_merge_radius;
    settings.dragon_arena_in_background = rules.chunks.dragon_arena_in_background;
    settings.structure_searches = crate::server::structure_searches(rules);
}

/// The biome registry of the data packs, loaded once for the simulation of all worlds. `None`
/// without data packs.
pub(crate) fn biomes(
    packs: Option<&LoadedPacks>,
) -> Option<Arc<hybrid_worldgen::biome::BiomeRegistry>> {
    match hybrid_worldgen::biome::BiomeRegistry::load(packs?) {
        Ok(biomes) => Some(Arc::new(biomes)),
        Err(e) => {
            log::warn!("biomes for the simulation: {e}");
            None
        }
    }
}

/// The biomes of a world for the simulation: the biome registry, the seed's biome manager and
/// the sea level of the dimension's generator (Vanilla's -63 for flat worlds). `None` without
/// data packs.
pub(crate) fn climate(
    packs: Option<&LoadedPacks>,
    biomes: Option<&Arc<hybrid_worldgen::biome::BiomeRegistry>>,
    world_gen: &WorldGen,
    dimension: &str,
) -> Option<hybrid_game::block::Climate> {
    let packs = packs?;
    let biomes = Arc::clone(biomes?);
    let sea_level = world_gen.sea_level_of(Some(packs), dimension);
    Some(hybrid_game::block::Climate {
        biomes,
        manager: hybrid_worldgen::biome::BiomeManager::for_world_seed(world_gen.seed_of(dimension)),
        sea_level,
    })
}

/// The trees saplings grow into, from the data packs; `None` without them.
pub(crate) fn tree_features(
    packs: Option<&LoadedPacks>,
    biomes: Option<&hybrid_worldgen::biome::BiomeRegistry>,
    seed: i64,
) -> Option<Arc<hybrid_game::block::TreeFeatures>> {
    match hybrid_game::block::TreeFeatures::load(packs?, biomes?, seed, -64, 384, 63) {
        Ok(trees) => Some(Arc::new(trees)),
        Err(e) => {
            log::warn!("tree features: {e}");
            None
        }
    }
}
