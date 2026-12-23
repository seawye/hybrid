//! Features: the `features` stage (`ChunkGenerator.applyBiomeDecoration`).
//!
//! The data driven parts mirror Vanilla 26.3: a [`Feature`] (registry `worldgen/feature`) is a
//! typed configuration that places blocks at a position; a [`PlacedFeature`]
//! (`worldgen/placed_feature`) pairs a feature with [`PlacementModifier`]s that turn one origin
//! into the positions the feature is placed at. Biomes list placed features per decoration step;
//! [`sorter`] orders them globally like Vanilla's `FeatureSorter`, and [`FeatureSet::decorate`]
//! runs them for one chunk inside a [`WorldGenRegion`].
//!
//! Everything is parsed once per dimension into flat vectors; features refer to each other by
//! index, so placing a feature never touches JSON, strings or hash maps.

pub mod kinds;
pub mod mobs;
pub mod placement;
pub mod predicate;
pub mod region;
pub mod sorter;
pub mod state_provider;

use hybrid_base::BlockPos;
use hybrid_base::jcast;
use hybrid_base::random::{DecorationRandom, RandomSource, XoroshiroRandom};
use hybrid_chunk::BiomeId;
use hybrid_chunk::slots::{FeatureFactors, FeatureRule};
use hybrid_data::block::BlockState;
use hybrid_data::names;
use hybrid_datapack::LoadedPacks;
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::Value;

use crate::Error;
use crate::anchor::WorldGenerationContext;
use crate::biome::BiomeRegistry;
use crate::blocks::BlockSet;
use crate::random_state::RandomState;
use hybrid_data::registry::{HolderSetRef, qualify};

pub use placement::{PlacementContext, PlacementModifier};
pub use predicate::BlockPredicate;
pub use region::WorldGenRegion;
pub use state_provider::BlockStateProvider;

/// Index of a [`Feature`] in a [`FeatureRegistry`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FeatureId(pub u32);

/// Index of a [`PlacedFeature`] in a [`FeatureRegistry`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlacedFeatureId(pub u32);

/// A feature type: parsed from its JSON configuration, placed at an origin.
///
/// Implementations port one Vanilla `Feature` record each (`place` is `Feature.place`).
pub trait FeatureType: Sized + std::fmt::Debug + Send + Sync {
    /// Parses the configuration (the feature's JSON object, `type` included).
    fn parse(json: &Value, parser: &mut FeatureParser<'_>) -> Result<Self, Error>;

    /// `place(level, generator, random, origin)`: whether anything was placed.
    fn place(&self, ctx: &mut FeatureContext<'_, '_>, origin: BlockPos) -> bool;
}

macro_rules! features {
    ($($name:literal => $variant:ident($ty:ty),)*) => {
        /// A configured feature (`worldgen/feature` entry).
        #[derive(Debug)]
        pub enum Feature {
            $(
                #[doc = concat!("`minecraft:", $name, "`.")]
                $variant($ty),
            )*
        }

        impl Feature {
            fn parse_typed(
                kind: &str,
                json: &Value,
                parser: &mut FeatureParser<'_>,
            ) -> Result<Self, Error> {
                match kind.strip_prefix("minecraft:").unwrap_or(kind) {
                    $($name => Ok(Self::$variant(<$ty as FeatureType>::parse(json, parser)?)),)*
                    other => Err(Error::new(format!("unknown feature type {other}"))),
                }
            }

            /// `Feature.place`.
            pub fn place(&self, ctx: &mut FeatureContext<'_, '_>, origin: BlockPos) -> bool {
                match self {
                    $(Self::$variant(f) => f.place(ctx, origin),)*
                }
            }
        }
    };
}

features! {
    "bamboo" => Bamboo(kinds::vegetation::BambooFeature),
    "block_blob" => BlockBlob(kinds::terrain::BlockBlobFeature),
    "block_column" => BlockColumn(kinds::vegetation::BlockColumnFeature),
    "block_pile" => BlockPile(kinds::vegetation::BlockPileFeature),
    "blue_ice" => BlueIce(kinds::terrain::BlueIceFeature),
    "bonus_chest" => BonusChest(kinds::end::BonusChestFeature),
    "chorus_plant" => ChorusPlant(kinds::end::ChorusPlantFeature),
    "coral_claw" => CoralClaw(kinds::tree::coral::CoralClawFeature),
    "coral_tree" => CoralTree(kinds::tree::coral::CoralTreeFeature),
    "crevasse" => Crevasse(kinds::terrain::CrevasseFeature),
    "delta_feature" => Delta(kinds::end::DeltaFeature),
    "disk" => Disk(kinds::terrain::DiskFeature),
    "end_gateway" => EndGateway(kinds::end::EndGatewayFeature),
    "end_island" => EndIsland(kinds::end::EndIslandFeature),
    "end_platform" => EndPlatform(kinds::end::EndPlatformFeature),
    "end_podium" => EndPodium(kinds::end::EndPodiumFeature),
    "end_spike" => EndSpike(kinds::end::EndSpikeFeature),
    "fallen_tree" => FallenTree(kinds::tree::fallen::FallenTreeFeature),
    "fill_layer" => FillLayer(kinds::terrain::FillLayerFeature),
    "fossil" => Fossil(kinds::template::FossilFeature),
    "freeze_top_layer" => FreezeTopLayer(kinds::terrain::SnowAndFreezeFeature),
    "geode" => Geode(kinds::terrain::GeodeFeature),
    "huge_brown_mushroom" => HugeBrownMushroom(kinds::tree::mushroom::HugeBrownMushroomFeature),
    "huge_fungus" => HugeFungus(kinds::tree::fungus::HugeFungusFeature),
    "huge_red_mushroom" => HugeRedMushroom(kinds::tree::mushroom::HugeRedMushroomFeature),
    "iceberg" => Iceberg(kinds::terrain::IcebergFeature),
    "lake" => Lake(kinds::terrain::LakeFeature),
    "large_speleothem" => LargeDripstone(kinds::terrain::LargeDripstoneFeature),
    "monster_room" => MonsterRoom(kinds::terrain::MonsterRoomFeature),
    "multiface_growth" => MultifaceGrowth(kinds::vegetation::MultifaceGrowthFeature),
    "netherrack_replace_blobs" => ReplaceBlobs(kinds::terrain::ReplaceBlobsFeature),
    "no_op" => NoOp(kinds::selector::NoOpFeature),
    "ore" => Ore(kinds::terrain::OreFeature),
    "overlay" => Overlay(kinds::terrain::OverlayFeature),
    "projected_random_patchy_square" => ProjectedRandomPatchySquare(kinds::vegetation::ProjectedRandomPatchySquare),
    "random_boolean_selector" => RandomBooleanSelector(kinds::selector::RandomBooleanSelectorFeature),
    "random_neighbor_spread" => RandomNeighborSpread(kinds::vegetation::RandomNeighborSpreadFeature),
    "random_selector" => RandomSelector(kinds::selector::RandomSelectorFeature),
    "replace_single_block" => ReplaceSingleBlock(kinds::terrain::ReplaceBlockFeature),
    "root_system" => RootSystem(kinds::terrain::RootSystemFeature),
    "scattered_ore" => ScatteredOre(kinds::terrain::ScatteredOreFeature),
    "sculk_patch" => SculkPatch(kinds::terrain::SculkPatchFeature),
    "sequence" => Sequence(kinds::selector::SequenceFeature),
    "simple_block" => SimpleBlock(kinds::vegetation::SimpleBlockFeature),
    "simple_random_selector" => SimpleRandomSelector(kinds::selector::SimpleRandomSelectorFeature),
    "single_block_pillar" => SingleBlockPillar(kinds::vegetation::SingleBlockPillarFeature),
    "speleothem" => Speleothem(kinds::terrain::SpeleothemFeature),
    "speleothem_cluster" => SpeleothemCluster(kinds::terrain::SpeleothemClusterFeature),
    "spike" => Spike(kinds::terrain::SpikeFeature),
    "spring_feature" => Spring(kinds::terrain::SpringFeature),
    "stepped_column_cluster" => SteppedColumnCluster(kinds::end::SteppedColumnClusterFeature),
    "template" => Template(kinds::template::TemplateFeature),
    "tree" => Tree(kinds::tree::TreeFeature),
    "underwater_magma" => UnderwaterMagma(kinds::terrain::UnderwaterMagmaFeature),
    "vegetation_patch" => VegetationPatch(kinds::vegetation::VegetationPatchFeature),
    "vines" => Vines(kinds::vegetation::VinesFeature),
    "void_start_platform" => VoidStartPlatform(kinds::end::VoidStartPlatformFeature),
    "waterlogged_vegetation_patch" => WaterloggedVegetationPatch(kinds::vegetation::WaterloggedVegetationPatchFeature),
    "weighted_random_selector" => WeightedRandomSelector(kinds::selector::WeightedRandomSelectorFeature),
}

/// A placed feature (`worldgen/placed_feature` entry or inline definition).
#[derive(Debug)]
pub struct PlacedFeature {
    /// Registry name, `None` for inline definitions.
    pub name: Option<String>,
    pub feature: FeatureId,
    pub placement: Vec<PlacementModifier>,
}

/// Every feature and placed feature of a dimension, parsed once.
#[derive(Debug, Default)]
pub struct FeatureRegistry {
    features: Vec<Feature>,
    feature_names: Vec<Option<String>>,
    placed: Vec<PlacedFeature>,
    /// Named placed features by registry name.
    placed_ids: FxHashMap<String, PlacedFeatureId>,
    /// Inline placed features of jigsaw `feature_pool_element`s by their JSON text (#501).
    pool_placed: FxHashMap<String, PlacedFeatureId>,
}

impl FeatureRegistry {
    /// A feature by id.
    pub fn feature(&self, id: FeatureId) -> &Feature {
        &self.features[id.0 as usize]
    }

    /// Registry name of a feature (`None` for inline ones).
    pub fn feature_name(&self, id: FeatureId) -> Option<&str> {
        self.feature_names[id.0 as usize].as_deref()
    }

    /// A placed feature by id.
    pub fn placed(&self, id: PlacedFeatureId) -> &PlacedFeature {
        &self.placed[id.0 as usize]
    }

    /// Number of placed features.
    pub fn placed_len(&self) -> usize {
        self.placed.len()
    }

    /// A named placed feature by registry name (namespace optional).
    pub fn placed_id(&self, name: &str) -> Option<PlacedFeatureId> {
        self.placed_ids.get(&*qualify(name)).copied()
    }

    /// The inline placed feature `json` of a template pool's `feature_pool_element` (#501).
    pub fn pool_placed_id(&self, json: &Value) -> Option<PlacedFeatureId> {
        self.pool_placed.get(&json.to_string()).copied()
    }
}

/// Parses features, placed features and everything they contain, resolving references to
/// registry entries once (each named entry is parsed exactly once).
#[derive(Debug)]
pub struct FeatureParser<'a> {
    packs: &'a LoadedPacks,
    biomes: &'a BiomeRegistry,
    random_state: &'a RandomState,
    registry: FeatureRegistry,
    feature_ids: FxHashMap<String, FeatureId>,
    placed_ids: FxHashMap<String, PlacedFeatureId>,
    /// Named block state providers (`worldgen/block_state_provider`), parsed on first use.
    providers: FxHashMap<String, BlockStateProvider>,
    /// Structure templates and processor lists (`fossil` and `template` features).
    templates: crate::template::TemplateLoader,
}

impl<'a> FeatureParser<'a> {
    /// A parser over the data packs.
    pub fn new(
        packs: &'a LoadedPacks,
        biomes: &'a BiomeRegistry,
        random_state: &'a RandomState,
    ) -> Self {
        Self {
            packs,
            biomes,
            random_state,
            registry: FeatureRegistry::default(),
            feature_ids: FxHashMap::default(),
            placed_ids: FxHashMap::default(),
            providers: FxHashMap::default(),
            templates: crate::template::TemplateLoader::new(packs),
        }
    }

    /// Reads templates through `templates` (the cache of the generator) instead of an own
    /// cache.
    #[must_use]
    pub fn with_templates(
        mut self,
        templates: &std::sync::Arc<crate::template::StructureTemplateManager>,
    ) -> Self {
        self.templates =
            crate::template::TemplateLoader::with_manager(std::sync::Arc::clone(templates));
        self
    }

    /// The data packs.
    pub fn packs(&self) -> &'a LoadedPacks {
        self.packs
    }

    /// The biome registry (for biome predicates).
    pub fn biomes(&self) -> &'a BiomeRegistry {
        self.biomes
    }

    /// The dimension's random state (for noise based providers that read its noises).
    pub fn random_state(&self) -> &'a RandomState {
        self.random_state
    }

    /// The structure template `id`, read when the feature places it.
    pub fn structure_template(&self, id: &str) -> crate::template::TemplateRef {
        self.templates.template(id)
    }

    /// A `Holder<StructureProcessorList>`: a registry id or an inline list.
    pub fn processor_list(
        &mut self,
        json: &Value,
    ) -> Result<std::sync::Arc<crate::template::ProcessorList>, Error> {
        self.templates.processor_list(self.packs, json)
    }

    /// The finished registry.
    pub fn finish(mut self) -> FeatureRegistry {
        self.registry.placed_ids = self.placed_ids;
        self.registry
    }

    fn registry_json(&self, registry: &str, id: &str) -> Result<Value, Error> {
        let entry = self
            .packs
            .registry(registry)
            .and_then(|r| r.get(id))
            .ok_or_else(|| Error::new(format!("unknown {registry} entry {id}")))?;
        serde_json::from_str(entry.json.get()).map_err(|e| Error::new(format!("{id}: {e}")))
    }

    /// A `Holder<Feature>`: a registry id or an inline definition.
    pub fn feature(&mut self, json: &Value) -> Result<FeatureId, Error> {
        if let Some(name) = json.as_str() {
            let name = qualify(name).into_owned();
            if let Some(&id) = self.feature_ids.get(&name) {
                return Ok(id);
            }
            let definition = self.registry_json(names::registry::WORLDGEN_FEATURE, &name)?;
            let feature = self
                .parse_feature(&definition)
                .map_err(|e| Error::new(format!("feature {name}: {e}")))?;
            let id = self.push_feature(feature, Some(name.clone()));
            self.feature_ids.insert(name, id);
            return Ok(id);
        }
        let feature = self.parse_feature(json)?;
        Ok(self.push_feature(feature, None))
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "registry, table and node indices stay far below the id type's range"
    )]
    fn push_feature(&mut self, feature: Feature, name: Option<String>) -> FeatureId {
        self.registry.features.push(feature);
        self.registry.feature_names.push(name);
        FeatureId(self.registry.features.len() as u32 - 1)
    }

    fn parse_feature(&mut self, json: &Value) -> Result<Feature, Error> {
        let kind = json
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::new("feature without type"))?;
        Feature::parse_typed(kind, json, self)
    }

    /// A `HolderSet<Feature>`: a list of holders, one holder or a `#tag`.
    pub fn feature_list(&mut self, json: &Value) -> Result<Vec<FeatureId>, Error> {
        self.holder_set(json, names::registry::WORLDGEN_FEATURE, Self::feature)
    }

    /// A `Holder<PlacedFeature>`: a registry id or an inline definition.
    pub fn placed(&mut self, json: &Value) -> Result<PlacedFeatureId, Error> {
        if let Some(name) = json.as_str() {
            let name = qualify(name).into_owned();
            if let Some(&id) = self.placed_ids.get(&name) {
                return Ok(id);
            }
            let definition = self.registry_json(names::registry::WORLDGEN_PLACED_FEATURE, &name)?;
            let placed = self
                .parse_placed(&definition, Some(name.clone()))
                .map_err(|e| Error::new(format!("placed feature {name}: {e}")))?;
            let id = self.push_placed(placed);
            self.placed_ids.insert(name, id);
            return Ok(id);
        }
        let placed = self.parse_placed(json, None)?;
        Ok(self.push_placed(placed))
    }

    /// Parses the inline placed features of the `feature_pool_element`s in a template pool's
    /// JSON (nested lists included) into the registry.
    fn pool_placed(&mut self, json: &Value) -> Result<(), Error> {
        match json {
            Value::Object(map) => {
                let feature_element =
                    map.get("element_type")
                        .and_then(Value::as_str)
                        .is_some_and(|t| {
                            qualify(t)
                                == names::worldgen::structure_pool_element::FEATURE_POOL_ELEMENT
                        });
                if let (true, Some(inline @ Value::Object(_))) =
                    (feature_element, map.get("feature"))
                {
                    let key = inline.to_string();
                    if !self.registry.pool_placed.contains_key(&key) {
                        let id = self.placed(inline)?;
                        self.registry.pool_placed.insert(key, id);
                    }
                    return Ok(());
                }
                map.values().try_for_each(|v| self.pool_placed(v))
            }
            Value::Array(items) => items.iter().try_for_each(|v| self.pool_placed(v)),
            _ => Ok(()),
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "registry, table and node indices stay far below the id type's range"
    )]
    fn push_placed(&mut self, placed: PlacedFeature) -> PlacedFeatureId {
        self.registry.placed.push(placed);
        PlacedFeatureId(self.registry.placed.len() as u32 - 1)
    }

    fn parse_placed(&mut self, json: &Value, name: Option<String>) -> Result<PlacedFeature, Error> {
        let feature = self.feature(field(json, "feature")?)?;
        let placement = self.placement_list(json.get("placement").unwrap_or(&Value::Null))?;
        Ok(PlacedFeature {
            name,
            feature,
            placement,
        })
    }

    /// A `HolderSet<PlacedFeature>`.
    pub fn placed_list(&mut self, json: &Value) -> Result<Vec<PlacedFeatureId>, Error> {
        self.holder_set(json, names::registry::WORLDGEN_PLACED_FEATURE, Self::placed)
    }

    /// A list of placement modifiers (missing = empty).
    pub fn placement_list(&mut self, json: &Value) -> Result<Vec<PlacementModifier>, Error> {
        match json {
            Value::Null => Ok(Vec::new()),
            Value::Array(items) => items.iter().map(|m| self.placement(m)).collect(),
            other => Ok(vec![self.placement(other)?]),
        }
    }

    /// One placement modifier.
    pub fn placement(&mut self, json: &Value) -> Result<PlacementModifier, Error> {
        PlacementModifier::parse(json, self)
    }

    /// A block predicate.
    pub fn block_predicate(&mut self, json: &Value) -> Result<BlockPredicate, Error> {
        BlockPredicate::parse(json, self)
    }

    /// A `Holder<BlockStateProvider>`: a registry id, a block state or an inline provider.
    pub fn state_provider(&mut self, json: &Value) -> Result<BlockStateProvider, Error> {
        if let Some(name) = json.as_str() {
            let name = qualify(name).into_owned();
            if let Some(provider) = self.providers.get(&name) {
                return Ok(provider.clone());
            }
            let exists = self
                .packs
                .registry(names::registry::WORLDGEN_BLOCK_STATE_PROVIDER)
                .and_then(|r| r.get(&name))
                .is_some();
            if exists {
                let definition =
                    self.registry_json(names::registry::WORLDGEN_BLOCK_STATE_PROVIDER, &name)?;
                let provider = BlockStateProvider::parse(&definition, self)
                    .map_err(|e| Error::new(format!("block state provider {name}: {e}")))?;
                self.providers.insert(name, provider.clone());
                return Ok(provider);
            }
        }
        BlockStateProvider::parse(json, self)
    }

    /// A block tag (`#` optional) resolved to a set.
    pub fn block_tag(&self, tag: &str) -> BlockSet {
        BlockSet::from_tag(self.packs, tag)
    }

    /// A `HolderSet<Block>`: a block id, a list of ids or a `#tag`.
    pub fn block_set(&self, json: &Value) -> Result<BlockSet, Error> {
        crate::blocks::parse_block_set(self.packs, json)
    }

    /// A `HolderSet<Biome>` resolved to biome ids.
    pub fn biome_set(&self, json: &Value) -> Result<Vec<BiomeId>, Error> {
        let names = self.resolve_set(json, names::registry::WORLDGEN_BIOME)?;
        names.iter().map(|n| self.biomes.require(n)).collect()
    }

    /// The entry names of a `HolderSet` of a dynamic registry given by name, list or `#tag`.
    pub fn resolve_set(&self, json: &Value, registry: &str) -> Result<Vec<String>, Error> {
        match json {
            Value::String(s) => match HolderSetRef::parse(s) {
                HolderSetRef::Tag(tag) => self
                    .packs
                    .tags(registry)
                    .and_then(|t| t.get(&*tag))
                    .cloned()
                    .ok_or_else(|| Error::new(format!("unknown tag #{tag} of {registry}"))),
                HolderSetRef::Id(id) => Ok(vec![id.into_owned()]),
            },
            Value::Array(items) => items
                .iter()
                .map(|i| {
                    i.as_str()
                        .map(|s| qualify(s).into_owned())
                        .ok_or_else(|| Error::new(format!("invalid holder set entry {i}")))
                })
                .collect(),
            other => Err(Error::new(format!("invalid holder set {other}"))),
        }
    }

    fn holder_set<T>(
        &mut self,
        json: &Value,
        registry: &str,
        mut one: impl FnMut(&mut Self, &Value) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        match json {
            Value::String(s) if s.starts_with('#') => {
                let names = self.resolve_set(json, registry)?;
                names
                    .iter()
                    .map(|n| one(self, &Value::String(n.clone())))
                    .collect()
            }
            Value::Array(items) => items.iter().map(|i| one(self, i)).collect(),
            other => Ok(vec![one(self, other)?]),
        }
    }
}

/// A required JSON field.
pub fn field<'v>(json: &'v Value, name: &str) -> Result<&'v Value, Error> {
    json.get(name)
        .ok_or_else(|| Error::new(format!("missing field {name}")))
}

/// A required integer field.
pub fn int_field(json: &Value, name: &str) -> Result<i32, Error> {
    field(json, name)?
        .as_i64()
        .map(jcast::l2i)
        .ok_or_else(|| Error::new(format!("field {name} is not an integer")))
}

/// An optional integer field with a default.
pub fn int_or(json: &Value, name: &str, default: i32) -> i32 {
    json.get(name)
        .and_then(Value::as_i64)
        .map_or(default, jcast::l2i)
}

/// A required float field (`float` in Java).
pub fn float_field(json: &Value, name: &str) -> Result<f32, Error> {
    field(json, name)?
        .as_f64()
        .map(jcast::d2f)
        .ok_or_else(|| Error::new(format!("field {name} is not a number")))
}

/// An optional float field with a default.
pub fn float_or(json: &Value, name: &str, default: f32) -> f32 {
    json.get(name)
        .and_then(Value::as_f64)
        .map_or(default, jcast::d2f)
}

/// An optional boolean field with a default.
pub fn bool_or(json: &Value, name: &str, default: bool) -> bool {
    json.get(name).and_then(Value::as_bool).unwrap_or(default)
}

/// The per-dimension data the features stage reads besides the region.
#[derive(Debug)]
pub struct FeatureEnv {
    /// Parsed features.
    pub registry: FeatureRegistry,
    /// `WorldGenerationContext` of the generator and level (height providers, anchors).
    pub context: WorldGenerationContext,
    /// Placed features per biome id (`BiomeGenerationSettings.hasFeature`, for the biome filter).
    pub biome_feature_sets: Vec<FxHashSet<PlacedFeatureId>>,
    /// Java's own `Math` results for the decisions on their last ulp (#300); set once, only in
    /// the `vanilla` profile with a Java runtime at hand.
    pub java_math: std::sync::OnceLock<std::sync::Arc<dyn hybrid_base::jmath::MathOracle>>,
}

impl FeatureEnv {
    /// The Java `Math` oracle, if set.
    pub fn java_math(&self) -> Option<&dyn hybrid_base::jmath::MathOracle> {
        self.java_math
            .get()
            .map(|o| &**o as &dyn hybrid_base::jmath::MathOracle)
    }
}

/// What a placing feature works with: the region, the dimension's feature data and the
/// decoration random.
#[derive(Debug)]
pub struct FeatureContext<'r, 'a> {
    pub level: &'r mut WorldGenRegion<'a>,
    pub env: &'r FeatureEnv,
    pub random: &'r mut DecorationRandom,
}

impl FeatureContext<'_, '_> {
    /// `Holder<Feature>.value().place(level, generator, random, origin)`.
    pub fn place_feature(&mut self, id: FeatureId, origin: BlockPos) -> bool {
        let env = self.env;
        env.registry.feature(id).place(self, origin)
    }

    /// `PlacedFeature.place(level, generator, random, origin)`: without biome check.
    pub fn place_placed(&mut self, id: PlacedFeatureId, origin: BlockPos) -> bool {
        place_placed(self, id, origin, None)
    }
}

/// `FeaturePlacer.place`: runs the placement modifiers depth first, in Vanilla's order, and
/// places the feature at every resulting position.
pub fn place_placed(
    ctx: &mut FeatureContext<'_, '_>,
    id: PlacedFeatureId,
    origin: BlockPos,
    top_feature: Option<PlacedFeatureId>,
) -> bool {
    place_filtered(ctx, id, origin, top_feature, &mut || true)
}

/// [`place_placed`], placing the feature only at the resulting positions `keep` accepts (asked
/// once per position, in order).
fn place_filtered(
    ctx: &mut FeatureContext<'_, '_>,
    id: PlacedFeatureId,
    origin: BlockPos,
    top_feature: Option<PlacedFeatureId>,
    keep: &mut dyn FnMut() -> bool,
) -> bool {
    let env = ctx.env;
    let placed = env.registry.placed(id);
    let feature = env.registry.feature(placed.feature);
    if placed.placement.is_empty() {
        return keep() && feature.place(ctx, origin);
    }
    let mut placed_any = false;
    let mut stack: Vec<(BlockPos, usize)> = vec![(origin, 0)];
    let mut modified = Vec::new();
    while let Some((pos, index)) = stack.pop() {
        modified.clear();
        {
            let placement_ctx = PlacementContext {
                level: ctx.level,
                env,
                top_feature,
            };
            placed.placement[index].modify(&placement_ctx, ctx.random, pos, &mut modified);
        }
        let next = index + 1;
        if next < placed.placement.len() {
            stack.extend(modified.iter().rev().map(|&p| (p, next)));
        } else {
            for &p in &modified {
                if keep() {
                    placed_any |= feature.place(ctx, p);
                }
            }
        }
    }
    placed_any
}

/// Helper for kinds that keep their (unported) configuration: always places nothing.
///
/// Used as the body of feature types whose port is not finished yet, so the registry parses
/// every Vanilla feature.
#[macro_export]
macro_rules! unported_feature {
    ($ty:ident) => {
        #[doc = "Not ported yet: parses its configuration and places nothing."]
        #[derive(Debug)]
        pub struct $ty;

        impl $crate::feature::FeatureType for $ty {
            fn parse(
                _json: &serde_json::Value,
                _parser: &mut $crate::feature::FeatureParser<'_>,
            ) -> Result<Self, $crate::Error> {
                Ok(Self)
            }

            fn place(
                &self,
                _ctx: &mut $crate::feature::FeatureContext<'_, '_>,
                _origin: hybrid_base::BlockPos,
            ) -> bool {
                false
            }
        }
    };
}

/// The decoration steps (`GenerationStep.Decoration`) in order.
pub const DECORATION_STEPS: usize = 11;

/// The features of a dimension: the registry plus Vanilla's global per-step order.
#[derive(Debug)]
pub struct FeatureSet {
    pub env: FeatureEnv,
    /// Per step: placed features in global order (`FeatureSorter.StepFeatureData.features`).
    pub steps: Vec<Vec<PlacedFeatureId>>,
    /// Per step: global index of each placed feature in that step.
    pub step_index: Vec<FxHashMap<PlacedFeatureId, i32>>,
    /// Per biome id, per step: the biome's placed features.
    pub biome_steps: Vec<Vec<Vec<PlacedFeatureId>>>,
    /// The biome source's possible biomes (`possibleBiomes()`), as a lookup.
    pub possible_biomes: FxHashSet<BiomeId>,
    /// `generation.feature-seed`: the seed the features are placed with instead of the world
    /// seed; 0 is the world seed (Vanilla).
    pub feature_seed: std::sync::atomic::AtomicI64,
    /// How often the decoration steps place a placed feature compared to Vanilla, where not 1
    /// ([`Self::apply_rules`]).
    scales: FxHashMap<PlacedFeatureId, Scale>,
    /// The per-chunk factors of the scales that have one.
    factors: Option<std::sync::Arc<dyn FeatureFactors>>,
    /// The number of per-chunk factors: one more than the greatest index a scale names.
    factor_count: usize,
}

/// The greatest [`FeatureRule::scale`]: each unit is a full run of the placement.
pub const MAX_FEATURE_SCALE: f32 = 64.0;

/// The number of per-chunk factors feature rules can name ([`FeatureRule::factor`]).
pub const MAX_FEATURE_FACTORS: u32 = 64;

/// How often the decoration steps place one placed feature ([`FeatureRule`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    scale: f32,
    factor: Option<u32>,
}

impl Scale {
    /// The scale in a chunk with the per-chunk `factors`.
    fn at(self, factors: &[f32]) -> f32 {
        let factor = self
            .factor
            .and_then(|i| factors.get(i as usize))
            .copied()
            .unwrap_or(1.0);
        let scale = self.scale * factor;
        // A factor that is not a number skips the feature.
        if scale.is_nan() {
            0.0
        } else {
            scale.clamp(0.0, MAX_FEATURE_SCALE)
        }
    }
}

/// `FlatLevelGeneratorSettings.adjustGenerationSettings` for the biome of a flat generator: the
/// features its biome gets instead of its own.
#[derive(Clone, Debug)]
pub struct FlatFeatures {
    /// The flat settings' biome.
    pub biome: BiomeId,
    /// `lakes`: the two lava lakes in the lakes step instead of the biome's lakes.
    pub lakes: bool,
    /// The biome's own features (all steps but the structure steps): `features`, unless the
    /// layers are all air and the biome is not `the_void`.
    pub decoration: bool,
    /// A `fill_layer` feature in the top layer step per layer that does not block motion: layer
    /// index and state.
    pub fill_layers: Vec<(i32, BlockState)>,
}

/// `GenerationStep.Decoration` indices the flat adjustment needs.
const LAKES_STEP: usize = 1;
const UNDERGROUND_STRUCTURES_STEP: usize = 3;
const SURFACE_STRUCTURES_STEP: usize = 4;
const TOP_LAYER_MODIFICATION_STEP: usize = 10;

impl FeatureSet {
    /// Parses every feature the biomes of `possible_biomes` reference and sorts them like
    /// `FeatureSorter.buildFeaturesPerStep(possibleBiomes, ...)`.
    pub fn load(
        packs: &LoadedPacks,
        biomes: &BiomeRegistry,
        random_state: &RandomState,
        possible_biomes: &[BiomeId],
        context: WorldGenerationContext,
        templates: &std::sync::Arc<crate::template::StructureTemplateManager>,
    ) -> Result<Self, Error> {
        Self::load_with(
            packs,
            biomes,
            random_state,
            possible_biomes,
            context,
            templates,
            None,
        )
    }

    /// [`Self::load`] with the features of a flat generator's biome adjusted.
    pub fn load_with(
        packs: &LoadedPacks,
        biomes: &BiomeRegistry,
        random_state: &RandomState,
        possible_biomes: &[BiomeId],
        context: WorldGenerationContext,
        templates: &std::sync::Arc<crate::template::StructureTemplateManager>,
        flat: Option<&FlatFeatures>,
    ) -> Result<Self, Error> {
        hybrid_block::init(packs);
        let mut parser = FeatureParser::new(packs, biomes, random_state).with_templates(templates);
        let mut biome_steps = vec![Vec::new(); biomes.all().len()];
        for biome in biomes.all() {
            let steps = biome.features(packs)?;
            let mut parsed = Vec::with_capacity(steps.len());
            for step in &steps {
                parsed.push(
                    parser
                        .placed_list(step)
                        .map_err(|e| Error::new(format!("biome {}: {e}", biome.name)))?,
                );
            }
            biome_steps[usize::from(biome.id)] = parsed;
        }
        if let Some(flat) = flat {
            let original = std::mem::take(&mut biome_steps[usize::from(flat.biome)]);
            // `BiomeGenerationSettings.PlainBuilder.addFeature(step, feature)`.
            let mut steps: Vec<Vec<PlacedFeatureId>> = Vec::new();
            let mut add = |step: usize, feature: PlacedFeatureId| {
                if steps.len() <= step {
                    steps.resize_with(step + 1, Vec::new);
                }
                steps[step].push(feature);
            };
            if flat.lakes {
                for lake in [
                    names::worldgen::placed_feature::LAKE_LAVA_UNDERGROUND,
                    names::worldgen::placed_feature::LAKE_LAVA_SURFACE,
                ] {
                    add(LAKES_STEP, parser.placed(&Value::String(lake.to_owned()))?);
                }
            }
            if flat.decoration {
                for (step, features) in original.iter().enumerate() {
                    if step != UNDERGROUND_STRUCTURES_STEP
                        && step != SURFACE_STRUCTURES_STEP
                        && !(flat.lakes && step == LAKES_STEP)
                    {
                        for &feature in features {
                            add(step, feature);
                        }
                    }
                }
            }
            for &(height, state) in &flat.fill_layers {
                let properties: serde_json::Map<String, Value> = state
                    .properties()
                    .map(|(k, v)| (k.to_owned(), Value::String(v.to_owned())))
                    .collect();
                let placed = serde_json::json!({
                    "feature": {
                        "type": names::worldgen::feature_type::FILL_LAYER,
                        "height": height,
                        "state": {"Name": state.block().name(), "Properties": properties},
                    },
                    "placement": [],
                });
                add(TOP_LAYER_MODIFICATION_STEP, parser.placed(&placed)?);
            }
            biome_steps[usize::from(flat.biome)] = steps;
        }
        // The placed features no biome lists (placed by other features or structures), so every
        // placed feature of the packs parses and has an id.
        if let Some(placed) = packs.registry(names::registry::WORLDGEN_PLACED_FEATURE) {
            for entry in placed.entries() {
                parser.placed(&Value::String(entry.id.clone()))?;
            }
        }
        // Inline placed features of jigsaw feature elements (#501), parsed while the registry
        // is open; the structures find them by their JSON.
        if let Some(pools) = packs.registry(names::registry::WORLDGEN_TEMPLATE_POOL) {
            for entry in pools.entries() {
                let json: Value = serde_json::from_str(entry.json.get())
                    .map_err(|e| Error::new(format!("template pool {}: {e}", entry.id)))?;
                parser
                    .pool_placed(&json)
                    .map_err(|e| Error::new(format!("template pool {}: {e}", entry.id)))?;
            }
        }
        let registry = parser.finish();
        let sources: Vec<&[Vec<PlacedFeatureId>]> = possible_biomes
            .iter()
            .map(|&b| biome_steps[usize::from(b)].as_slice())
            .collect();
        let steps = sorter::build_features_per_step(&sources)?;
        let step_index = steps
            .iter()
            .map(|features| {
                features
                    .iter()
                    .enumerate()
                    .map(|(i, &f)| (f, jcast::len(i)))
                    .collect()
            })
            .collect();
        let biome_feature_sets = biome_steps
            .iter()
            .map(|steps| steps.iter().flatten().copied().collect())
            .collect();
        Ok(Self {
            env: FeatureEnv {
                registry,
                context,
                biome_feature_sets,
                java_math: std::sync::OnceLock::new(),
            },
            steps,
            step_index,
            biome_steps,
            possible_biomes: possible_biomes.iter().copied().collect(),
            feature_seed: std::sync::atomic::AtomicI64::new(0),
            scales: FxHashMap::default(),
            factors: None,
            factor_count: 0,
        })
    }

    /// Makes the decoration steps place the placed features `rules` name as often as their
    /// scale says, times the per-chunk factor of `factors` a rule names, a later rule
    /// overriding an earlier one. An error for an unknown placed feature or tag, a scale that
    /// is not finite or outside 0 to [`MAX_FEATURE_SCALE`] or a factor index of
    /// [`MAX_FEATURE_FACTORS`] or more.
    pub fn apply_rules(
        &mut self,
        packs: &LoadedPacks,
        rules: &[FeatureRule],
        factors: Option<std::sync::Arc<dyn FeatureFactors>>,
    ) -> Result<(), Error> {
        for rule in rules {
            let err = |what: &str| Error::new(format!("feature rule for {}: {what}", rule.feature));
            if !(0.0..=MAX_FEATURE_SCALE).contains(&rule.scale) {
                return Err(err("the scale must be 0 to 64"));
            }
            if rule.factor.is_some_and(|i| i >= MAX_FEATURE_FACTORS) {
                return Err(err("the factor index must be below 64"));
            }
            let scale = Scale {
                scale: rule.scale,
                factor: rule.factor,
            };
            let keys = match HolderSetRef::parse(&rule.feature) {
                HolderSetRef::Tag(tag) => packs
                    .tags(names::registry::WORLDGEN_PLACED_FEATURE)
                    .and_then(|t| t.get(&*tag))
                    .ok_or_else(|| err("no such placed feature tag"))?
                    .clone(),
                HolderSetRef::Id(id) => vec![id.into_owned()],
            };
            for key in keys {
                let id = self
                    .env
                    .registry
                    .placed_id(&key)
                    .ok_or_else(|| err(&format!("no placed feature {key}")))?;
                self.scales.insert(id, scale);
            }
        }
        self.scales
            .retain(|_, scale| scale.scale != 1.0 || scale.factor.is_some());
        self.factor_count = self
            .scales
            .values()
            .filter_map(|scale| scale.factor)
            .max()
            .map_or(0, |i| i as usize + 1);
        self.factors = factors.filter(|_| self.factor_count > 0);
        Ok(())
    }

    /// `FeaturePlacer.placeWithBiomeCheck` (`biome_check`) or `FeaturePlacer.place`: one placed
    /// feature at `origin` with the caller's random, as `applyBiomeDecoration` places each
    /// feature (for parity tests and debugging).
    pub fn place_one(
        &self,
        level: &mut WorldGenRegion<'_>,
        id: PlacedFeatureId,
        origin: BlockPos,
        random: &mut DecorationRandom,
        biome_check: bool,
    ) -> bool {
        let mut ctx = FeatureContext {
            level,
            env: &self.env,
            random,
        };
        place_placed(&mut ctx, id, origin, biome_check.then_some(id))
    }

    /// `applyBiomeDecoration`: decorates the centre chunk of `level`. Each decoration step
    /// (at least the 11 of `GenerationStep.Decoration`) first calls
    /// `structures(level, random, decorationSeed, step)`, which places the structures of the
    /// step, then places the step's features (none without `features`).
    pub fn decorate(
        &self,
        level: &mut WorldGenRegion<'_>,
        features: bool,
        structures: &mut dyn FnMut(&mut WorldGenRegion<'_>, &mut DecorationRandom, i64, usize),
    ) {
        let center = level.center();
        let (origin_x, origin_z) = (center.min_block_x(), center.min_block_z());
        let origin = BlockPos::new(origin_x, level.min_y(), origin_z);
        let mut random = DecorationRandom::new(0);
        let decoration_seed = random.set_decoration_seed(level.seed(), origin_x, origin_z);
        let feature_seed = match self.feature_seed.load(std::sync::atomic::Ordering::Relaxed) {
            0 => decoration_seed,
            seed => DecorationRandom::new(0).set_decoration_seed(seed, origin_x, origin_z),
        };

        // `collectBiomesInPalette` of the 3×3 chunks: the palettes of their per-block biome
        // sections; a chunk without them (its generation state came from storage) gives its
        // noise biomes instead.
        let mut possible: Vec<BiomeId> = Vec::new();
        let mut add = |biome: BiomeId| {
            if self.possible_biomes.contains(&biome) && !possible.contains(&biome) {
                possible.push(biome);
            }
        };
        for dz in -1..=1 {
            for dx in -1..=1 {
                let chunk = level.chunk(BlockPos::new(origin_x + dx * 16, 0, origin_z + dz * 16));
                if let Some(biomes) = chunk.palette_biomes() {
                    for &biome in biomes {
                        add(biome);
                    }
                    continue;
                }
                for section in chunk.biome_sections() {
                    section.biomes().for_each_count(|biome, count| {
                        if count > 0 {
                            add(biome);
                        }
                    });
                }
            }
        }

        // The per-chunk factors of the feature rules, asked once the first feature needs them.
        let mut factors = [1.0; MAX_FEATURE_FACTORS as usize];
        let mut factors_known = self.factors.is_none();
        let mut indices: Vec<i32> = Vec::new();
        let generation_steps = DECORATION_STEPS.max(self.steps.len());
        for step in 0..generation_steps {
            let placed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                structures(level, &mut random, decoration_seed, step);
            }));
            if let Err(payload) = placed {
                log::error!(
                    "Structure pieces of decoration step {step} failed in chunk {}, {}; the chunk goes on without them: {}",
                    center.x,
                    center.z,
                    panic_message(payload.as_ref())
                );
            }
            if !features {
                continue;
            }
            let Some(features) = self.steps.get(step) else {
                continue;
            };
            indices.clear();
            for &biome in &possible {
                if let Some(list) = self.biome_steps[usize::from(biome)].get(step) {
                    for feature in list {
                        indices.push(self.step_index[step][feature]);
                    }
                }
            }
            indices.sort_unstable();
            indices.dedup();
            for &index in &indices {
                let id = features[jcast::index(index)];
                random.set_feature_seed(feature_seed, index, jcast::len(step));
                let mut ctx = FeatureContext {
                    level,
                    env: &self.env,
                    random: &mut random,
                };
                // Vanilla stops the server when a feature fails (a data pack feature reaching
                // outside the region, #607); here the chunk goes on without that feature.
                let scale = match self.scales.get(&id) {
                    None => 1.0,
                    Some(scale) => {
                        if !factors_known && let Some(source) = &self.factors {
                            source.factors(center, &mut factors[..self.factor_count]);
                            factors_known = true;
                        }
                        scale.at(&factors)
                    }
                };
                let placed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if scale == 1.0 {
                        place_placed(&mut ctx, id, origin, Some(id));
                    } else {
                        place_scaled(&mut ctx, id, origin, scale, feature_seed, index, step);
                    }
                }));
                if let Err(payload) = placed {
                    log::error!(
                        "Feature {} failed in chunk {}, {}; the chunk goes on without it: {}",
                        self.env
                            .registry
                            .placed(id)
                            .name
                            .as_deref()
                            .unwrap_or("(inline)"),
                        center.x,
                        center.z,
                        panic_message(payload.as_ref())
                    );
                }
            }
        }
    }
}

/// [`place_placed`] of a decoration step `scale` times as often as Vanilla
/// ([`FeatureSet::apply_rules`]): a full run per whole unit, then one run that places at each
/// resulting position with the probability of the fraction, drawn from its own random so the
/// placement's random goes on as in a full run.
fn place_scaled(
    ctx: &mut FeatureContext<'_, '_>,
    id: PlacedFeatureId,
    origin: BlockPos,
    scale: f32,
    feature_seed: i64,
    index: i32,
    step: usize,
) {
    let runs = scale.trunc();
    for _ in 0..jcast::f2i(runs) {
        place_placed(ctx, id, origin, Some(id));
    }
    let rest = scale - runs;
    if rest > 0.0 {
        // Salted so the draws do not repeat the placement's own random.
        let seed = feature_seed
            .wrapping_add(i64::from(index))
            .wrapping_add(10_000 * i64::from(jcast::len(step)))
            ^ 0x5EED_F0E5_7A11_0C47;
        let mut draws = XoroshiroRandom::new(seed);
        place_filtered(ctx, id, origin, Some(id), &mut || draws.next_float() < rest);
    }
}

/// The message of a caught panic.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned())
}
