//! Saplings growing into trees (`TreeGrower.growTree`).
//!
//! The tree is Vanilla's configured feature from `hybrid-worldgen`, placed in the live
//! world like Vanilla places it into the `ServerLevel`: every block write goes to the level
//! with its neighbour and shape updates and scheduled ticks, in the feature's order. The
//! feature reads from a region of copies of the 3 × 3 chunks around the sapling, which follow
//! every block the level changes (`WorldGenRegion` in live mode). The level random is the
//! feature's random.

use hybrid_base::BlockPos;
use hybrid_base::hash::FxHashMap;
use hybrid_base::random::{DecorationRandom, LegacyRandom, RandomSource};
use hybrid_block::StateExt;
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, is_identifier, qualify};
use hybrid_datapack::LoadedPacks;
use hybrid_world::chunks::Chunks;
use hybrid_worldgen::anchor::WorldGenerationContext;
use hybrid_worldgen::biome::BiomeRegistry;
use hybrid_worldgen::feature::region::LiveLevel;
use hybrid_worldgen::feature::{
    FeatureContext, FeatureEnv, FeatureId, FeatureParser, WorldGenRegion,
};
use hybrid_worldgen::proto::ProtoChunk;
use hybrid_worldgen::random_state::RandomState;

use super::block_tags;
use crate::state::Level;

/// `ServerLevel.setBlock` flags of `removeSapling` (818) and `resetSaplings` (260).
const REMOVE_FLAGS: u32 = 818;
const RESET_FLAGS: u32 = 260;

/// A weighted list of configured features (`WeightedList<ResourceKey<ConfiguredFeature>>`).
type Weighted = &'static [(&'static str, i32)];

/// `TreeGrower`: the trees a sapling grows into.
#[derive(Debug)]
struct Grower {
    trees: Weighted,
    mega_trees: Weighted,
    flower_trees: Weighted,
}

/// The growers of Vanilla's saplings (`TreeGrower.OAK` …).
fn grower(block: BlockId) -> Option<&'static Grower> {
    static OAK: Grower = Grower {
        trees: &[
            (names::worldgen::feature::OAK, 9),
            (names::worldgen::feature::FANCY_OAK, 1),
        ],
        mega_trees: &[],
        flower_trees: &[
            (names::worldgen::feature::OAK_BEES_005, 9),
            (names::worldgen::feature::FANCY_OAK_BEES_005, 1),
        ],
    };
    static SPRUCE: Grower = Grower {
        trees: &[(names::worldgen::feature::SPRUCE, 1)],
        mega_trees: &[
            (names::worldgen::feature::MEGA_SPRUCE, 1),
            (names::worldgen::feature::MEGA_PINE, 1),
        ],
        flower_trees: &[],
    };
    static BIRCH: Grower = Grower {
        trees: &[(names::worldgen::feature::BIRCH, 1)],
        mega_trees: &[],
        flower_trees: &[(names::worldgen::feature::BIRCH_BEES_005, 1)],
    };
    static JUNGLE: Grower = Grower {
        trees: &[(names::worldgen::feature::JUNGLE_TREE_NO_VINE, 1)],
        mega_trees: &[(names::worldgen::feature::MEGA_JUNGLE_TREE, 1)],
        flower_trees: &[],
    };
    static ACACIA: Grower = Grower {
        trees: &[(names::worldgen::feature::ACACIA, 1)],
        mega_trees: &[],
        flower_trees: &[],
    };
    static CHERRY: Grower = Grower {
        trees: &[(names::worldgen::feature::CHERRY, 1)],
        mega_trees: &[],
        flower_trees: &[(names::worldgen::feature::CHERRY_BEES_005, 1)],
    };
    static DARK_OAK: Grower = Grower {
        trees: &[],
        mega_trees: &[(names::worldgen::feature::DARK_OAK, 1)],
        flower_trees: &[],
    };
    static PALE_OAK: Grower = Grower {
        trees: &[],
        mega_trees: &[(names::worldgen::feature::PALE_OAK_BONEMEAL, 1)],
        flower_trees: &[],
    };
    static MANGROVE: Grower = Grower {
        trees: &[
            (names::worldgen::feature::MANGROVE, 15),
            (names::worldgen::feature::TALL_MANGROVE, 85),
        ],
        mega_trees: &[],
        flower_trees: &[],
    };
    static POPLAR: Grower = Grower {
        trees: &[
            (names::worldgen::feature::RED_POPLAR, 1),
            (names::worldgen::feature::ORANGE_POPLAR, 1),
            (names::worldgen::feature::YELLOW_POPLAR, 1),
        ],
        mega_trees: &[],
        flower_trees: &[],
    };
    static AZALEA: Grower = Grower {
        trees: &[(names::worldgen::feature::AZALEA_TREE, 1)],
        mega_trees: &[],
        flower_trees: &[],
    };
    Some(match block {
        b if b == ids::OAK_SAPLING => &OAK,
        b if b == ids::SPRUCE_SAPLING => &SPRUCE,
        b if b == ids::BIRCH_SAPLING => &BIRCH,
        b if b == ids::JUNGLE_SAPLING => &JUNGLE,
        b if b == ids::ACACIA_SAPLING => &ACACIA,
        b if b == ids::CHERRY_SAPLING => &CHERRY,
        b if b == ids::DARK_OAK_SAPLING => &DARK_OAK,
        b if b == ids::PALE_OAK_SAPLING => &PALE_OAK,
        b if b == ids::MANGROVE_PROPAGULE => &MANGROVE,
        b if b == ids::POPLAR_SAPLING => &POPLAR,
        b if b == ids::AZALEA || b == ids::FLOWERING_AZALEA => &AZALEA,
        _ => return None,
    })
}

pub use crate::state::block::tree::TreeFeatures;

/// The feature types of the configured features plugins place (`World.generateTree`).
const PLUGIN_FEATURE_TYPES: [&str; 5] = [
    names::worldgen::feature_type::TREE,
    names::worldgen::feature_type::HUGE_FUNGUS,
    names::worldgen::feature_type::HUGE_RED_MUSHROOM,
    names::worldgen::feature_type::HUGE_BROWN_MUSHROOM,
    names::worldgen::feature_type::CHORUS_PLANT,
];

/// The configured features bone meal places besides trees.
pub const BONEMEAL_FEATURES: [&str; 7] = [
    names::worldgen::feature::CRIMSON_FUNGUS_PLANTED,
    names::worldgen::feature::WARPED_FUNGUS_PLANTED,
    names::worldgen::feature::HUGE_BROWN_MUSHROOM,
    names::worldgen::feature::HUGE_RED_MUSHROOM,
    names::worldgen::feature::MOSS_PATCH_BONEMEAL,
    names::worldgen::feature::PALE_MOSS_PATCH_BONEMEAL,
    names::worldgen::feature::NYLIUM_BONEMEAL,
];

impl TreeFeatures {
    /// Plans a configured tree on a population snapshot, including earlier edits by
    /// populators. The area starts at `min` and stores 48 by 48 layers in row order.
    pub fn plan_feature(
        &self,
        name: &str,
        origin: BlockPos,
        seed: i64,
        min: BlockPos,
        states: &[u32],
    ) -> Option<Vec<(BlockPos, BlockState)>> {
        let id = *self.ids.get(&*qualify(name))?;
        let height = i32::try_from(states.len() / (48 * 48)).ok()?;
        if !states.len().is_multiple_of(48 * 48 * 16)
            || !(16..=4064).contains(&height)
            || min.y < -2032
            || min.y > 2032 - height
            || min.x.unsigned_abs() > 30_000_048
            || min.z.unsigned_abs() > 30_000_048
            || (min.x | min.y | min.z) & 15 != 0
            || !(min.x..min.x + 48).contains(&origin.x)
            || !(min.z..min.z + 48).contains(&origin.z)
            || !(min.y..min.y + height).contains(&origin.y)
        {
            return None;
        }
        let mut chunks = Vec::with_capacity(9);
        let corner = min.chunk();
        for dz in 0..3 {
            for dx in 0..3 {
                let pos = hybrid_base::ChunkPos::new(corner.x + dx, corner.z + dz);
                chunks.push(ProtoChunk::new(pos, min.y, height, 0));
            }
        }
        for (i, &raw) in states.iter().enumerate() {
            if raw == u32::from(BlockState::AIR.0) {
                continue;
            }
            let state = BlockState(u16::try_from(raw).ok()?);
            if !state.is_valid() {
                return None;
            }
            let (x, z) = (i % 48, i / 48 % 48);
            let y = min.y + i32::try_from(i / (48 * 48)).ok()?;
            chunks[z / 16 * 3 + x / 16].set_block_raw(
                min.x + i32::try_from(x).ok()?,
                y,
                min.z + i32::try_from(z).ok()?,
                state,
            );
        }
        for chunk in &mut chunks {
            chunk.finish_terrain();
        }
        let mut region = WorldGenRegion::new(
            chunks.iter_mut().collect(),
            1,
            1,
            &self.random_state,
            self.sea_level,
        );
        region.record_writes();
        let mut random = DecorationRandom::legacy(LegacyRandom::new(seed));
        let mut ctx = FeatureContext {
            level: &mut region,
            env: &self.env,
            random: &mut random,
        };
        if !ctx.place_feature(id, origin) {
            return Some(Vec::new());
        }
        let mut writes = Vec::new();
        let mut index = FxHashMap::default();
        for (pos, state, _) in region.take_writes() {
            let at = *index.entry(pos).or_insert_with(|| {
                writes.push((pos, state));
                writes.len() - 1
            });
            writes[at] = (pos, state);
        }
        Some(writes)
    }

    /// Parses every tree a sapling grows into from the data packs.
    pub fn load(
        packs: &LoadedPacks,
        biomes: &BiomeRegistry,
        seed: i64,
        min_y: i32,
        height: i32,
        sea_level: i32,
    ) -> Result<Self, hybrid_worldgen::Error> {
        let random_state = RandomState::new(packs, seed, false)?;
        let mut parser = FeatureParser::new(packs, biomes, &random_state);
        let mut ids = FxHashMap::default();
        let all = [
            ids::OAK_SAPLING,
            ids::SPRUCE_SAPLING,
            ids::BIRCH_SAPLING,
            ids::JUNGLE_SAPLING,
            ids::ACACIA_SAPLING,
            ids::CHERRY_SAPLING,
            ids::DARK_OAK_SAPLING,
            ids::PALE_OAK_SAPLING,
            ids::MANGROVE_PROPAGULE,
            ids::POPLAR_SAPLING,
            ids::AZALEA,
        ];
        for block in all {
            let Some(g) = grower(block) else {
                continue;
            };
            for &(name, _) in g.trees.iter().chain(g.mega_trees).chain(g.flower_trees) {
                if !ids.contains_key(name) {
                    let id = parser.feature(&serde_json::Value::String(name.to_owned()))?;
                    ids.insert(name.into(), id);
                }
            }
        }
        for name in BONEMEAL_FEATURES {
            match parser.feature(&serde_json::Value::String(name.to_owned())) {
                Ok(id) => {
                    ids.insert(name.into(), id);
                }
                Err(e) => log::warn!("bone meal feature {name}: {e}"),
            }
        }
        for entry in packs
            .registry(names::registry::WORLDGEN_FEATURE)
            .map_or(&[][..], |r| r.entries())
        {
            let tree_like =
                serde_json::from_str::<serde_json::Value>(entry.json.get()).is_ok_and(|json| {
                    json.get("type")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|kind| {
                            PLUGIN_FEATURE_TYPES.iter().any(|t| is_identifier(t, kind))
                        })
                });
            if tree_like && !ids.contains_key(entry.id.as_str()) {
                match parser.feature(&serde_json::Value::String(entry.id.clone())) {
                    Ok(id) => {
                        ids.insert(entry.id.as_str().into(), id);
                    }
                    Err(e) => log::debug!("feature {}: {e}", entry.id),
                }
            }
        }
        let grass_bonemeal = parser
            .placed(&serde_json::Value::String(
                names::worldgen::placed_feature::GRASS_BONEMEAL.to_owned(),
            ))
            .ok();
        let biome_flowers = biome_flower_features(packs, biomes, &mut parser);
        let env = FeatureEnv {
            registry: parser.finish(),
            context: WorldGenerationContext::new(min_y, height, sea_level),
            biome_feature_sets: Vec::new(),
            java_math: std::sync::OnceLock::new(),
        };
        Ok(Self {
            env,
            random_state,
            ids,
            sea_level,
            grass_bonemeal,
            biome_flowers,
        })
    }
}

/// `BiomeGenerationSettings.getBoneMealFeatures` of every biome: in step order, the feature of
/// each placed feature (and the features inside it) that is in `#can_spawn_from_bone_meal`.
fn biome_flower_features(
    packs: &LoadedPacks,
    biomes: &BiomeRegistry,
    parser: &mut FeatureParser<'_>,
) -> Vec<Vec<FeatureId>> {
    let tag: Vec<String> = packs
        .tags(names::registry::WORLDGEN_FEATURE)
        .and_then(|t| t.get(hybrid_data::tags::feature::CAN_SPAWN_FROM_BONE_MEAL.name()))
        .cloned()
        .unwrap_or_default();
    let placed_registry = packs.registry(names::registry::WORLDGEN_PLACED_FEATURE);
    let mut out = Vec::with_capacity(biomes.all().len());
    for biome in biomes.all() {
        let mut list = Vec::new();
        for step in &biome.features(packs).unwrap_or_default() {
            let names: Vec<String> = match step {
                serde_json::Value::Array(a) => a
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect(),
                serde_json::Value::String(s) => match HolderSetRef::parse(s) {
                    HolderSetRef::Tag(t) => packs
                        .tags(names::registry::WORLDGEN_PLACED_FEATURE)
                        .and_then(|tags| tags.get(&*t))
                        .cloned()
                        .unwrap_or_default(),
                    HolderSetRef::Id(_) => vec![s.clone()],
                },
                _ => Vec::new(),
            };
            for name in names {
                let Some(entry) = placed_registry.and_then(|r| r.get(&qualify(&name))) else {
                    continue;
                };
                let Ok(json) = serde_json::from_str::<serde_json::Value>(entry.json.get()) else {
                    continue;
                };
                if let Some(feature) = json.get("feature").and_then(serde_json::Value::as_str) {
                    let feature = qualify(feature).into_owned();
                    if tag.contains(&feature)
                        && let Ok(id) = parser.feature(&serde_json::Value::String(feature))
                    {
                        list.push(id);
                    }
                }
            }
        }
        out.push(list);
    }
    out
}

/// `Holder<Feature>.value().place(level, generator, level.random, origin)` of a bone meal
/// feature ([`BONEMEAL_FEATURES`]); `None` without it.
pub fn place_named(level: &mut Level, name: &str, origin: BlockPos) -> Option<bool> {
    let trees = level.tree_features().cloned()?;
    let id = *trees.ids.get(name)?;
    Some(place(level, &trees, id, origin))
}

/// `GRASS_BONEMEAL.place(level, generator, level.random, origin)`.
pub fn place_grass_bonemeal(level: &mut Level, origin: BlockPos) -> bool {
    let Some(trees) = level.tree_features().cloned() else {
        return false;
    };
    let Some(id) = trees.grass_bonemeal else {
        return false;
    };
    place_with(level, &trees, origin, |ctx| ctx.place_placed(id, origin))
}

/// `getBoneMealFeatures()` of the biome at `pos` is empty.
pub fn biome_flowers_empty(level: &Level, pos: BlockPos) -> bool {
    let biome = usize::from(level.biome(pos));
    level
        .tree_features()
        .and_then(|t| t.biome_flowers.get(biome))
        .is_none_or(Vec::is_empty)
}

/// `Util.getRandom(getBoneMealFeatures(), random).place(level, generator, random, pos)` of the
/// biome at `pos`.
pub fn place_biome_flower(level: &mut Level, pos: BlockPos) {
    let Some(trees) = level.tree_features().cloned() else {
        return;
    };
    let biome = usize::from(level.biome(pos));
    let Some(list) = trees.biome_flowers.get(biome).filter(|l| !l.is_empty()) else {
        return;
    };
    let len = i32::try_from(list.len()).unwrap_or(i32::MAX);
    let index = usize::try_from(level.random().next_int_bounded(len)).unwrap_or(0);
    let id = list[index];
    place(level, &trees, id, pos);
}

/// `WeightedList.getRandom(random)`.
fn pick(list: Weighted, random: &mut LegacyRandom) -> Option<&'static str> {
    let total: i32 = list.iter().map(|e| e.1).sum();
    if total == 0 {
        return None;
    }
    let mut selection = random.next_int_bounded(total);
    for &(name, weight) in list {
        selection -= weight;
        if selection < 0 {
            return Some(name);
        }
    }
    None
}

/// `TreeGrower.growTree(level, generator, pos, state, level.random)`.
pub fn grow_tree(level: &mut Level, pos: BlockPos, state: BlockState) -> bool {
    grow_tree_by(level, pos, state, 0)
}

/// Whether plugins let the sapling, mushroom or fungus `state` at `pos` grow into its tree or
/// huge plant (`STRUCTURE_GROW`, Bukkit's `StructureGrowEvent`); `player` (0 for none) used
/// bone meal on it. `true` when no plugin listens.
pub fn structure_may_grow(level: &Level, pos: BlockPos, state: BlockState, player: u128) -> bool {
    let Some(hooks) = level.hooks_for(crate::hooks::EventKind::StructureGrow) else {
        return true;
    };
    let mut ev = crate::hooks::Event {
        pos,
        key: super::hook_events::state_text(state),
        state: Some(state),
        player,
        ..crate::hooks::Event::new(crate::hooks::EventKind::StructureGrow)
    };
    hooks.event(crate::hooks::HookWorld::of(level), &mut ev);
    !ev.cancelled
}

/// [`grow_tree`] by `player`'s bone meal (0 for a random tick); plugins may cancel it
/// ([`structure_may_grow`]) after the tree is chosen: the sapling stays.
pub fn grow_tree_by(level: &mut Level, pos: BlockPos, state: BlockState, player: u128) -> bool {
    let Some(grower) = grower(state.block()) else {
        return false;
    };
    let Some(trees) = level.tree_features().cloned() else {
        return false;
    };
    let mega = pick(grower.mega_trees, level.random());
    if let Some(name) = mega
        && let Some(&id) = trees.ids.get(name)
        && let Some((dx, dz)) = two_by_two(level, state, pos)
    {
        if !structure_may_grow(level, pos, state, player) {
            return false;
        }
        let saplings: Vec<(BlockState, BlockPos)> = [(0, 0), (1, 0), (0, 1), (1, 1)]
            .iter()
            .map(|&(x, z)| {
                let p = pos.offset(dx + x, 0, dz + z);
                (level.block(p), p)
            })
            .collect();
        for &(_, p) in &saplings {
            remove_sapling(level, p);
        }
        if place(level, &trees, id, pos.offset(dx, 0, dz)) {
            return true;
        }
        for &(s, p) in &saplings {
            level.set_block(p, s, RESET_FLAGS);
        }
        return false;
    }
    let flowers = has_flowers(level, pos);
    let list = if flowers && !grower.flower_trees.is_empty() {
        grower.flower_trees
    } else {
        grower.trees
    };
    let Some(name) = pick(list, level.random()) else {
        return false;
    };
    let Some(&id) = trees.ids.get(name) else {
        return false;
    };
    if !structure_may_grow(level, pos, state, player) {
        return false;
    }
    remove_sapling(level, pos);
    if place(level, &trees, id, pos) {
        true
    } else {
        level.set_block(pos, state, RESET_FLAGS);
        false
    }
}

/// `TreeGrower.canGrow`: draws the tree and the mega tree like `growTree` would; a grower with
/// only mega trees needs a 2 × 2 of saplings.
pub fn can_grow(level: &mut Level, pos: BlockPos, state: BlockState) -> bool {
    let Some(grower) = grower(state.block()) else {
        return false;
    };
    let flowers = has_flowers(level, pos);
    let list = if flowers && !grower.flower_trees.is_empty() {
        grower.flower_trees
    } else {
        grower.trees
    };
    let feature = pick(list, level.random());
    let mega = pick(grower.mega_trees, level.random());
    if feature.is_none() && mega.is_some() {
        two_by_two(level, state, pos).is_some()
    } else {
        true
    }
}

/// `TreeGrower.getMinimumHeight`: the trunk base height of the grower's shortest tree (0 for
/// the growers without one).
pub fn minimum_height(block: BlockId) -> i32 {
    match block {
        b if b == ids::OAK_SAPLING || b == ids::JUNGLE_SAPLING => 4,
        b if b == ids::SPRUCE_SAPLING || b == ids::BIRCH_SAPLING || b == ids::ACACIA_SAPLING => 5,
        b if b == ids::CHERRY_SAPLING || b == ids::POPLAR_SAPLING => 7,
        b if b == ids::MANGROVE_PROPAGULE => 2,
        b if b == ids::AZALEA || b == ids::FLOWERING_AZALEA => 4,
        _ => 0,
    }
}

/// `findTwoByTwoSaplingPos`: the offset of a 2 × 2 of this sapling containing `pos`.
fn two_by_two(level: &Level, state: BlockState, pos: BlockPos) -> Option<(i32, i32)> {
    for dx in [0, -1] {
        for dz in [0, -1] {
            let all = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .all(|&(x, z)| level.block(pos.offset(dx + x, 0, dz + z)).is(state.block()));
            if all {
                return Some((dx, dz));
            }
        }
    }
    None
}

/// `removeSapling`: the sapling's fluid (water or air) replaces it.
fn remove_sapling(level: &mut Level, pos: BlockPos) {
    let fluid = level.block(pos).fluid_state();
    let empty = if fluid.is_empty() {
        BlockState::AIR
    } else {
        ids::WATER.default_state()
    };
    level.set_block(pos, empty, REMOVE_FLAGS);
}

/// `hasFlowers`: a flower within 2 blocks horizontally and 1 vertically.
fn has_flowers(level: &Level, pos: BlockPos) -> bool {
    let flowers = &block_tags().flowers;
    (-1..=1).any(|y| {
        (-2..=2).any(|z| (-2..=2).any(|x| flowers.contains(level.block(pos.offset(x, y, z)))))
    })
}

/// `ConfiguredFeature.place(level, generator, level.random, origin)` in the live level.
fn place(level: &mut Level, trees: &TreeFeatures, id: FeatureId, origin: BlockPos) -> bool {
    place_with(level, trees, origin, |ctx| ctx.place_feature(id, origin))
}

/// Runs `f` on a feature context of the live level around `origin` with the level random.
fn place_with(
    level: &mut Level,
    trees: &TreeFeatures,
    origin: BlockPos,
    f: impl FnOnce(&mut FeatureContext<'_, '_>) -> bool,
) -> bool {
    let Some(mut copies) = copy_area(level, origin) else {
        return false;
    };
    let random = std::mem::replace(level.random(), LegacyRandom::new(0));
    let mut random = DecorationRandom::legacy(random);
    let placed = {
        let live = LiveWorld {
            shared_random: true,
            mark: level.chunks.block_change_count(),
            level: &mut *level,
        };
        run_live(trees, &mut copies, Box::new(live), &mut random, f)
    };
    *level.random() = random.into_legacy().unwrap_or_else(|| LegacyRandom::new(0));
    placed
}

/// Copies of the 3 × 3 live chunks around `origin`; `None` when one is not loaded.
fn copy_area(level: &Level, origin: BlockPos) -> Option<Vec<ProtoChunk>> {
    let center = origin.chunk();
    let mut copies = Vec::with_capacity(9);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let pos = hybrid_base::ChunkPos::new(center.x + dx, center.z + dz);
            let chunk = level.chunks.chunk(pos)?;
            let sections = chunk.chunk.sections().to_vec();
            copies.push(ProtoChunk::from_sections(
                pos,
                chunk.chunk.min_y(),
                sections,
                true,
            ));
        }
    }
    Some(copies)
}

/// Runs `f` on a feature context over `copies` in live mode, writing into `live`.
fn run_live<'a>(
    trees: &TreeFeatures,
    copies: &'a mut [ProtoChunk],
    live: Box<dyn LiveLevel + 'a>,
    random: &mut DecorationRandom,
    f: impl FnOnce(&mut FeatureContext<'_, '_>) -> bool,
) -> bool {
    let mut region = WorldGenRegion::new(
        copies.iter_mut().collect(),
        1,
        1,
        &trees.random_state,
        trees.sea_level,
    );
    region.set_live(live);
    let mut ctx = FeatureContext {
        level: &mut region,
        env: &trees.env,
        random,
    };
    f(&mut ctx)
}

/// `ConfiguredFeature.place` of a plugin (`World.generateTree`): the feature `name` (one of
/// the saplings', bone meal's or [`PLUGIN_FEATURE_TYPES`]) at `origin` in the live level,
/// with the random of `seed` (Java's `Random`) or the level random. With `capture` nothing
/// changes. Answers each block it set once, in order, with its state after (empty when it did
/// not place); `None` for a feature that is not known.
pub fn place_feature(
    level: &mut Level,
    name: &str,
    origin: BlockPos,
    seed: Option<i64>,
    capture: bool,
) -> Option<Vec<(BlockPos, BlockState)>> {
    let trees = level.tree_features().cloned()?;
    let id = *trees.ids.get(&*qualify(name))?;
    let Some(mut copies) = copy_area(level, origin) else {
        return Some(Vec::new());
    };
    let own = seed.is_some();
    let random = match seed {
        Some(seed) => LegacyRandom::new(seed),
        None => std::mem::replace(level.random(), LegacyRandom::new(0)),
    };
    let mut random = DecorationRandom::legacy(random);
    let grow = |ctx: &mut FeatureContext<'_, '_>| ctx.place_feature(id, origin);
    let mut changes = Vec::new();
    let placed = if capture {
        let capture = Capture {
            level: &*level,
            writes: &mut changes,
            index: FxHashMap::default(),
            new: Vec::new(),
        };
        run_live(&trees, &mut copies, Box::new(capture), &mut random, grow)
    } else {
        let mark = level.chunks.block_change_count();
        let live = LiveWorld {
            shared_random: !own,
            mark,
            level: &mut *level,
        };
        let placed = run_live(&trees, &mut copies, Box::new(live), &mut random, grow);
        let mut listed = hybrid_base::hash::FxHashSet::default();
        for &pos in level.chunks.block_changes_from(mark) {
            if listed.insert(pos) {
                changes.push((pos, level.block(pos)));
            }
        }
        placed
    };
    if !own {
        *level.random() = random.into_legacy().unwrap_or_else(|| LegacyRandom::new(0));
    }
    if !placed {
        changes.clear();
    }
    Some(changes)
}

/// The level as the world of a feature that only records what it would set.
struct Capture<'l> {
    level: &'l Level,
    /// Each position once, in the order first set, with its last state.
    writes: &'l mut Vec<(BlockPos, BlockState)>,
    /// Index of each position in `writes`.
    index: FxHashMap<BlockPos, usize>,
    /// Writes the region has not mirrored yet.
    new: Vec<(BlockPos, BlockState)>,
}

impl LiveLevel for Capture<'_> {
    fn set_block(&mut self, pos: BlockPos, state: BlockState, _flags: i32) -> bool {
        if pos.y < self.level.min_y() || pos.y > self.level.max_y() {
            return false;
        }
        let now = self
            .index
            .get(&pos)
            .map_or_else(|| self.level.block(pos), |&i| self.writes[i].1);
        if now == state {
            return false;
        }
        if let Some(&i) = self.index.get(&pos) {
            self.writes[i].1 = state;
        } else {
            self.index.insert(pos, self.writes.len());
            self.writes.push((pos, state));
        }
        self.new.push((pos, state));
        true
    }

    fn schedule_block_tick(&mut self, _pos: BlockPos, _block: BlockId, _delay: i32) {}

    fn schedule_fluid_tick(&mut self, _pos: BlockPos, _fluid: u16, _delay: i32) {}

    fn take_changes(&mut self, out: &mut Vec<(BlockPos, BlockState)>) {
        out.append(&mut self.new);
    }
}

/// The level as the live world of a feature.
struct LiveWorld<'l> {
    shared_random: bool,
    level: &'l mut Level,
    /// Block changes of the level already mirrored.
    mark: usize,
}

impl LiveLevel for LiveWorld<'_> {
    fn shared_random(&mut self) -> Option<&mut LegacyRandom> {
        self.shared_random.then(|| self.level.random())
    }

    fn set_block(&mut self, pos: BlockPos, state: BlockState, flags: i32) -> bool {
        self.level.set_block(pos, state, flags.cast_unsigned())
    }

    fn schedule_block_tick(&mut self, pos: BlockPos, block: BlockId, delay: i32) {
        self.level.schedule_block_tick(pos, block, delay);
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, fluid: u16, delay: i32) {
        self.level.schedule_fluid_tick(pos, fluid, delay);
    }

    fn take_changes(&mut self, out: &mut Vec<(BlockPos, BlockState)>) {
        let chunks: &Chunks = &self.level.chunks;
        let changes = chunks.block_changes_from(self.mark);
        out.extend(changes.iter().map(|&p| (p, self.level.block(p))));
        self.mark = chunks.block_change_count();
    }
}
