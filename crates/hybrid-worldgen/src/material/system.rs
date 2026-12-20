//! `MaterialSystem`: builds the surface of a chunk by running the material rule tree down every
//! column, plus the eroded badlands pillars and frozen ocean icebergs.

use hybrid_base::jcast;
use hybrid_data::names;
use std::sync::{Arc, Mutex};

use rustc_hash::FxHashMap;

use hybrid_base::math::{floor, floor_div, java_min};
use hybrid_base::random::{PositionalRandomFactory, RandomSource};
use hybrid_base::scratch::ScratchPool;
use hybrid_chunk::BiomeId;
use hybrid_data::block::{BlockId, BlockState};
use hybrid_datapack::LoadedPacks;

use super::context::MaterialRuleContext;
use super::rule::{BelowSurface, FoldMode, FoldedRules, FoldedY, YBoundsInput};
use super::rules::MaterialRules;
use crate::Error;
use crate::anchor::WorldGenerationContext;
use crate::aquifer::Aquifer;
use crate::biome::{BiomeData, BiomeRegistry};
use crate::blocks::BlockSet;
use crate::blocks::default_state;
use crate::carver::CarvingMask;
use crate::density::{DensityCompiler, DensityParser, FnId, Program, SamplerContext};
use crate::noise::Noise;
use crate::proto::{ProtoChunk, WgHeightmap};
use crate::random::AnyPositional;
use crate::random_state::RandomState;
use crate::settings::NoiseGeneratorSettings;
use crate::volume::DensityVolume;

/// Number of clay bands (`generateBands`).
pub const CLAY_BAND_COUNT: usize = 192;
/// `DimensionType.WAY_BELOW_MIN_Y`.
const WAY_BELOW_MIN_Y: i32 = -2032 << 4;

/// What 26.4's `ChunkTerrainBuilder.fillColumn` does besides the material rules: the carving
/// mask applied while a column is filled, and the post-processing marks in its order.
#[derive(Debug)]
pub struct ColumnTerrain<'a> {
    /// The chunk's carving mask, if a carver reached it.
    pub mask: Option<&'a CarvingMask>,
    /// The chunk's aquifer: `computeSubstance` of carved blocks at density 0.
    pub aquifer: &'a mut Aquifer,
    /// `#minecraft:uncarvable`.
    pub uncarvable: &'a BlockSet,
    /// `minecraft:dirt`: evaluated again as a top block below a carved-out top block.
    pub dirt: BlockId,
    /// Per column (`x + z * 16`, local): one above the highest block of the noise (the noise
    /// chunk's column max Y + 1), before any rule or extension ran.
    pub tops: &'a [i32; 256],
    /// The noise fluids marked for post-processing (`scheduleFluidUpdateForIndex`): bit
    /// `(x * 16 + z) * height + (y - min_y)` (local x and z).
    pub fluid_marks: &'a [u64],
    /// Scratch for the states of a carved column.
    pub column: Vec<BlockState>,
}

/// The bit of the block at chunk-local `(x, z)` and height `y` in [`ColumnTerrain::fluid_marks`].
#[allow(
    clippy::cast_sign_loss,
    reason = "local x and z in 0..16 and y at or above min_y: never negative"
)]
pub(crate) fn fluid_mark_bit(x: i32, y: i32, z: i32, min_y: i32, height: i32) -> usize {
    ((x * 16 + z) * height + (y - min_y)) as usize
}

/// Calls `f` with every set bit of `words` in `from..=to` (bits past the words are clear),
/// highest first.
#[allow(
    clippy::cast_possible_truncation,
    reason = "bit offsets within a word: below 64"
)]
pub(crate) fn for_each_set_bit_rev(
    words: &[u64],
    from: usize,
    to: usize,
    mut f: impl FnMut(usize),
) {
    if from > to {
        return;
    }
    let (first, last) = (from / 64, to / 64);
    for index in (first..=last).rev() {
        let Some(&word) = words.get(index) else {
            continue;
        };
        let mut word = word;
        if index == last && to % 64 < 63 {
            word &= (1u64 << (to % 64 + 1)) - 1;
        }
        if index == first {
            word &= !0u64 << (from % 64);
        }
        while word != 0 {
            let bit = 63 - word.leading_zeros() as usize;
            f(index * 64 + bit);
            word &= !(1u64 << bit);
        }
    }
}

impl ColumnTerrain<'_> {
    fn fluid_marked(&self, x: i32, y: i32, z: i32, min_y: i32, height: i32) -> bool {
        let bit = fluid_mark_bit(x, y, z, min_y, height);
        self.fluid_marks
            .get(bit / 64)
            .is_some_and(|word| word >> (bit % 64) & 1 != 0)
    }

    /// `getSurfaceGradientX`/`Z` of the noise column tops.
    fn gradients(&self, x: usize, z: usize) -> (i32, i32) {
        let top = |x: usize, z: usize| self.tops[x + z * 16];
        (
            top((x + 1).min(15), z) - top(x.saturating_sub(1), z),
            top(x, (z + 1).min(15)) - top(x, z.saturating_sub(1)),
        )
    }
}

/// The compiled density functions of one ore vein occurrence.
#[derive(Clone, Copy, Debug)]
pub(super) struct OreVeinFns {
    pub density: FnId,
    pub richness: FnId,
    pub filler_gap: FnId,
    /// `[min, max)` block Y outside of which the density is a constant `<= 0` (the third
    /// value), so the vein never places a block and its richness is never read there.
    pub y_range: Option<(i32, i32, f32)>,
}

impl OreVeinFns {
    /// The part of `expected` the densities are prefilled on (`None` when empty): its Y extent
    /// is cut to the vein's Y range, widened to multiples of `y_period` so interpolation sees
    /// the same cells.
    pub(super) fn prefill_volume(
        &self,
        expected: &DensityVolume,
        y_period: i32,
    ) -> Option<DensityVolume> {
        let Some((min, max, _)) = self.y_range else {
            return Some(*expected);
        };
        let end = expected.min_y + expected.size_y;
        let from = expected.min_y.max(floor_div(min, y_period) * y_period);
        let to = end.min((floor_div(max - 1, y_period) + 1) * y_period);
        (to > from).then(|| {
            DensityVolume::new(
                expected.size_x,
                to - from,
                expected.size_z,
                expected.min_x,
                from,
                expected.min_z,
            )
        })
    }
}

/// What the per-Y tables of `build_surface` depend on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FoldKey {
    biome_folds: Vec<Option<bool>>,
    ore_present: u32,
    min_y: i32,
    height: i32,
    max_y: i32,
}

/// The per-Y tables of `build_surface` (below the surface, deep in stone).
type FoldTables = Arc<(Vec<FoldedY>, Vec<FoldedY>)>;

/// Most fold tables kept; a full cache starts over.
const FOLD_CACHE_MAX: usize = 64;

/// The surface builder of one world's noise settings (`MaterialSystem`) together with its
/// parsed material rule (`NoiseGeneratorSettings.material_rule`).
///
/// Immutable after construction and shared by all chunk tasks; every call takes the chunk's
/// [`SamplerContext`] (`noiseChunk.cachingSamplers()`), which is used in Vanilla's order.
#[derive(Debug)]
pub struct MaterialSystem {
    default_block: BlockState,
    pub(super) sea_level: i32,
    generator_min_y: i32,
    generator_height: i32,
    /// `preliminarySurfaceFunction`: the router's `chunk_surface_level`.
    pub(super) preliminary_surface: FnId,
    clay_bands: [BlockState; CLAY_BAND_COUNT],
    clay_bands_offset_noise: Arc<Noise>,
    badlands_pillar_noise: Arc<Noise>,
    badlands_pillar_roof_noise: Arc<Noise>,
    badlands_surface_noise: Arc<Noise>,
    iceberg_pillar_noise: Arc<Noise>,
    iceberg_pillar_roof_noise: Arc<Noise>,
    iceberg_surface_noise: Arc<Noise>,
    noise_random: AnyPositional,
    surface_noise: Arc<Noise>,
    surface_secondary_noise: Arc<Noise>,
    pub(super) rules: MaterialRules,
    /// `rules` with no biome condition folded, for `topMaterial`.
    unfolded: FoldedRules,
    /// `rules.biome_folds(None)`.
    no_biome_folds: Vec<Option<bool>>,
    /// Noise instances of `rules.noises`.
    pub(super) noises: Vec<Arc<Noise>>,
    /// Random factories of `rules.random_names`.
    pub(super) gradient_randoms: Vec<AnyPositional>,
    /// Density functions of `rules.ore_veins`.
    pub(super) ore_vein_fns: Vec<OreVeinFns>,
    /// `getOrCreateRandomFactory("minecraft:ore")`.
    pub(super) ore_random: AnyPositional,
    /// [`Program::interpolation_y_period`] of the program the ore veins are compiled into.
    pub(super) ore_y_period: i32,
    /// Whether nothing but the ore vein functions reads their cache cells
    /// ([`Program::cells_private_to`]): then a vein that provably places nothing in a chunk
    /// need not be sampled there.
    pub(super) ore_cells_private: bool,
    /// The contexts the bounds of the ore vein densities are computed in, reused per chunk.
    pub(super) bounds_scratch: ScratchPool<SamplerContext>,
    /// The ore vein prefill buffers, reused per chunk.
    pub(super) ore_buffers: ScratchPool<Vec<f32>>,
    eroded_badlands: Option<BiomeId>,
    frozen_ocean: Option<BiomeId>,
    deep_frozen_ocean: Option<BiomeId>,
    water: BlockId,
    snow_block: BlockState,
    packed_ice: BlockState,
    /// The per-Y tables of `build_surface` by what they depend on.
    fold_cache: Mutex<FxHashMap<FoldKey, FoldTables>>,
}

impl MaterialSystem {
    /// The material system of `settings` for a world with `random_state`: creates the noises
    /// and clay bands (`new MaterialSystem(randomState, ...)`), parses `settings.material_rule`
    /// and compiles the density functions it references into `compiler`.
    pub fn new(
        packs: &LoadedPacks,
        settings: &NoiseGeneratorSettings,
        random_state: &RandomState,
        biomes: &BiomeRegistry,
        compiler: &mut DensityCompiler<'_>,
    ) -> Result<Self, Error> {
        let rules =
            MaterialRules::parse(packs, &settings.material_rule, &|name| biomes.id_of(name))?;
        let default_block = settings
            .default_block
            .or_else(|| rules.trailing_block())
            .ok_or_else(|| {
                Error::new("noise settings: no default_block and no trailing block material rule")
            })?;
        let mut parser = DensityParser::new(packs);
        let mut compile = |json: &serde_json::Value| -> Result<FnId, Error> {
            Ok(compiler.compile(&parser.parse(json)?))
        };
        let ore_vein_fns = rules
            .ore_veins
            .iter()
            .map(|vein| {
                Ok(OreVeinFns {
                    density: compile(&vein.density)?,
                    richness: compile(&vein.richness)?,
                    filler_gap: compile(&vein.filler_gap)?,
                    y_range: None,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let program = compiler.program();
        let ore_vein_fns: Vec<OreVeinFns> = ore_vein_fns
            .into_iter()
            .map(|fns| OreVeinFns {
                y_range: program
                    .y_range_choice(fns.density)
                    .filter(|&(_, _, outside)| outside <= 0.0),
                ..fns
            })
            .collect();
        let ore_y_period = program.interpolation_y_period();
        let ore_functions: Vec<FnId> = ore_vein_fns
            .iter()
            .flat_map(|fns| [fns.density, fns.richness, fns.filler_gap])
            .collect();
        let ore_cells_private = program.cells_private_to(&ore_functions);
        let preliminary_surface = compiler.compile(&settings.router.chunk_surface_level);
        let noise_random = *random_state.random();
        let noise = |id: &str| random_state.noise(id);
        Ok(Self {
            bounds_scratch: ScratchPool::default(),
            ore_buffers: ScratchPool::new(64),
            default_block,
            sea_level: settings.sea_level,
            generator_min_y: settings.min_y,
            generator_height: settings.height,
            preliminary_surface,
            clay_bands_offset_noise: noise(names::worldgen::noise::CLAY_BANDS_OFFSET),
            clay_bands: generate_bands(&mut noise_random.with_hash_of("minecraft:clay_bands")),
            surface_noise: noise(names::worldgen::noise::SURFACE),
            surface_secondary_noise: noise(names::worldgen::noise::SURFACE_SECONDARY),
            badlands_pillar_noise: noise(names::worldgen::noise::BADLANDS_PILLAR),
            badlands_pillar_roof_noise: noise(names::worldgen::noise::BADLANDS_PILLAR_ROOF),
            badlands_surface_noise: noise(names::worldgen::noise::BADLANDS_SURFACE),
            iceberg_pillar_noise: noise(names::worldgen::noise::ICEBERG_PILLAR),
            iceberg_pillar_roof_noise: noise(names::worldgen::noise::ICEBERG_PILLAR_ROOF),
            iceberg_surface_noise: noise(names::worldgen::noise::ICEBERG_SURFACE),
            noise_random,
            noises: rules.noises.iter().map(|key| noise(&key.id)).collect(),
            gradient_randoms: rules
                .random_names
                .iter()
                .map(|name| random_state.random_factory(name))
                .collect(),
            ore_vein_fns,
            ore_y_period,
            ore_cells_private,
            ore_random: random_state.random_factory(names::worldgen::feature_type::ORE),
            unfolded: FoldedRules::new(&rules, &rules.biome_folds(None), None),
            no_biome_folds: rules.biome_folds(None),
            rules,
            eroded_badlands: biomes.id_of(names::worldgen::biome::ERODED_BADLANDS),
            frozen_ocean: biomes.id_of(names::worldgen::biome::FROZEN_OCEAN),
            deep_frozen_ocean: biomes.id_of(names::worldgen::biome::DEEP_FROZEN_OCEAN),
            water: hybrid_data::block::ids::WATER,
            snow_block: default_state(names::block::SNOW_BLOCK),
            packed_ice: default_state(names::block::PACKED_ICE),
            fold_cache: Mutex::default(),
        })
    }

    /// The block solid noise fills (settings' `default_block`, else the material rule's
    /// trailing block).
    pub fn default_block(&self) -> BlockState {
        self.default_block
    }

    /// `getSeaLevel()`.
    pub fn sea_level(&self) -> i32 {
        self.sea_level
    }

    /// The clay bands of the badlands (`clayBands`).
    pub fn clay_bands(&self) -> &[BlockState; CLAY_BAND_COUNT] {
        &self.clay_bands
    }

    /// `new WorldGenerationContext(generator, chunk.getHeightAccessorForGeneration())`.
    pub fn generation_context(&self, chunk: &ProtoChunk) -> WorldGenerationContext {
        WorldGenerationContext::clamped(
            self.generator_min_y,
            self.generator_height,
            self.sea_level,
            chunk.min_y(),
            chunk.height(),
        )
    }

    /// Drops the reused bounds contexts (made again by the next chunk).
    pub fn release_scratch(&self) {
        self.bounds_scratch.release();
        self.ore_buffers.release();
    }

    /// A buffer of `len` values from the ore buffer pool (contents unspecified).
    pub(super) fn ore_buffer(&self, len: usize) -> Vec<f32> {
        let mut buffer = *self.ore_buffers.take_or(Vec::new);
        buffer.resize(len, 0.0);
        buffer
    }

    /// `buildSurface`: applies the material rule to every solid block of the chunk, top down per
    /// column, and adds eroded badlands pillars and frozen ocean icebergs.
    ///
    /// `noise_volume` is the noise chunk's volume (`noiseChunk.volume()`), `samplers` its caching
    /// context, `biome_at` the zoomed biome lookup (`biomeManager::getBiome`, block coordinates)
    /// and `possible_biomes` the biomes the chunk may contain.
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    pub fn build_surface(
        &self,
        program: &Program,
        samplers: &mut SamplerContext,
        chunk: &mut ProtoChunk,
        biomes: &BiomeRegistry,
        noise_volume: &DensityVolume,
        biome_at: &dyn Fn(i32, i32, i32) -> BiomeId,
        possible_biomes: &[BiomeId],
        terrain: &mut ColumnTerrain<'_>,
    ) {
        let chunk_pos = chunk.pos();
        let min_block_x = chunk_pos.min_block_x();
        let min_block_z = chunk_pos.min_block_z();
        let min_y = chunk.min_y();
        let max_y = chunk.max_y();
        // `NoiseChunk.volumeWithBlocks()`: up to the highest block of the noise.
        let max_block_y = terrain.tops.iter().copied().max().unwrap_or(min_y) - 1;
        let narrowed_volume = narrowed_volume(noise_volume, max_block_y);
        let generation = self.generation_context(chunk);
        let biome_folds = self.rules.biome_folds(Some(possible_biomes));
        let rules = FoldedRules::new(
            &self.rules,
            &biome_folds,
            Some(&YBoundsInput {
                generation: &generation,
                ore_veins: &self.ore_vein_fns,
            }),
        );
        let mut context = MaterialRuleContext::compile(
            self,
            program,
            samplers,
            biomes,
            biome_at,
            generation,
            narrowed_volume,
            &rules,
            biome_folds,
        );

        // What the rule tree does below a column's surface layers, per Y, as far as Y decides
        // it: nothing for most stone blocks (above the deepslate, outside ore veins), one fixed
        // block in others (deepslate). There the tree is not evaluated: it has no other effect.
        let end_y = chunk.min_y();
        let ore_present = context.ore_veins_present();
        // Both tables depend on the chunk's biome folds and ore veins alone: neighbouring
        // chunks share them.
        let key = FoldKey {
            biome_folds: context.biome_folds.clone(),
            ore_present,
            min_y,
            height: chunk.height(),
            max_y,
        };
        let tables = self.fold_tables(&rules, &generation, end_y, key);
        let below_surface = &tables.0;
        let [quiet_below, quiet_ore_free, place_below, place_ore_free] =
            surface_runs(below_surface, end_y, &context);
        // The same for blocks so deep in stone that every stone depth condition is false:
        // most blocks between a column's surface layers and its minimum surface level.
        let deep_in_stone = &tables.1;
        let mut column: Vec<BlockState> = Vec::new();
        let mut kinds: Vec<u8> = Vec::new();

        for x in 0..16 {
            for z in 0..16 {
                let block_x = min_block_x + jcast::len(x);
                let block_z = min_block_z + jcast::len(z);
                let starting_height = terrain.tops[x + z * 16];
                let surface_biome = biome_at(block_x, starting_height, block_z);
                if Some(surface_biome) == self.eroded_badlands {
                    self.eroded_badlands_extension(chunk, block_x, block_z, starting_height);
                }

                let height = chunk.height_at(WgHeightmap::WorldSurface, x, z) + 1;
                let (gradient_x, gradient_z) = terrain.gradients(x, z);
                context.update_xz(block_x, block_z, gradient_x, gradient_z);
                let (floor_reach, ceiling_reach) = context.stone_depth_reach(rules.stone_depths());
                let (quiet_runs, place_runs) = if context.column_ore_free() {
                    (&quiet_ore_free, &place_ore_free)
                } else {
                    (&quiet_below, &place_below)
                };
                let column_tables = ColumnTables {
                    end_y,
                    below_surface,
                    deep_in_stone,
                    quiet_runs,
                    place_runs,
                    block_x,
                    block_z,
                };
                let mut stone_above_depth = 0;
                let mut water_height = i32::MIN;
                let mut next_ceiling_stone_y = i32::MAX;

                // The column from one below the lowest block (air) up to `height`, as it is
                // before the rules run: every block is read before the rule of its own Y
                // replaces it, and the look-ahead only reads blocks below.
                column.clear();
                chunk.column_states(block_x, block_z, end_y - 1, height, &mut column);
                column_kinds(&column, &mut kinds);
                let kind_at = |y: i32| kinds[jcast::index(y - (end_y - 1))];
                // Set once skipping is allowed for this column (see `surface_level_is_free`).
                let mut min_surface_level = None;

                let mut y = height + 1;
                while y > end_y {
                    y -= 1;
                    match kind_at(y) {
                        AIR => {
                            stone_above_depth = 0;
                            water_height = i32::MIN;
                        }
                        FLUID => {
                            if water_height == i32::MIN {
                                water_height = y + 1;
                            }
                        }
                        _ => {
                            if next_ceiling_stone_y >= y {
                                next_ceiling_stone_y = ceiling_stone_below(&kinds, end_y, y);
                            }

                            stone_above_depth += 1;
                            if min_surface_level.is_none() && context.surface_level_is_free() {
                                min_surface_level = Some(context.min_surface_level());
                            }
                            // This block and the stone below it, down to the bottom of the
                            // run (`next_ceiling_stone_y`, where the look-ahead would find the
                            // same bottom again), as long as Y alone decides them.
                            if min_surface_level.is_some_and(|level| y < level)
                                && skip_stone_run(
                                    chunk,
                                    &context,
                                    &column,
                                    &column_tables,
                                    next_ceiling_stone_y,
                                    &mut y,
                                    &mut stone_above_depth,
                                )
                            {
                                continue;
                            }
                            let stone_below_depth = y - next_ceiling_stone_y + 1;
                            // Only once the surface level is free, as above: until then the
                            // rules run as they are, and sample it when they first need it.
                            if min_surface_level.is_some()
                                && y <= max_y
                                && stone_above_depth > floor_reach
                                && stone_below_depth > ceiling_reach
                                && place_deep_in_stone(chunk, &context, &column, &column_tables, y)
                            {
                                continue;
                            }
                            context.update_y(stone_above_depth, stone_below_depth, water_height, y);
                            if y >= min_y
                                && y <= max_y
                                && let Some(state) = context.try_apply(block_x, y, block_z)
                            {
                                set_rule_block(chunk, terrain, block_x, y, block_z, state);
                            }
                        }
                    }
                }

                Self::finish_column(&mut context, chunk, terrain, &kinds, block_x, block_z);
                if Some(surface_biome) == self.frozen_ocean
                    || Some(surface_biome) == self.deep_frozen_ocean
                {
                    let min_surface_level = context.min_surface_level();
                    self.frozen_ocean_extension(
                        min_surface_level,
                        biomes.get(surface_biome),
                        chunk,
                        terrain.mask,
                        block_x,
                        block_z,
                        starting_height,
                    );
                }
            }
        }
    }

    /// The rest of `fillColumn` after the rules ran down the column at `(block_x, block_z)`:
    /// carved solid blocks become what the aquifer has there (unless uncarvable), dirt below a
    /// carved-out top block is evaluated again as a top block, and the column's fluids are
    /// marked for post-processing top down, as Vanilla marks them while it fills the column.
    fn finish_column(
        context: &mut MaterialRuleContext<'_>,
        chunk: &mut ProtoChunk,
        terrain: &mut ColumnTerrain<'_>,
        noise_kinds: &[u8],
        block_x: i32,
        block_z: i32,
    ) {
        let (lx, lz) = (block_x & 15, block_z & 15);
        let (min_y, height) = (chunk.min_y(), chunk.height());
        let top = chunk.height_at(
            WgHeightmap::WorldSurface,
            lx.unsigned_abs() as usize,
            lz.unsigned_abs() as usize,
        );
        let carved = terrain
            .mask
            .and_then(|mask| Some((mask, mask.carved_range(lx, lz, min_y, top)?)));
        let Some((mask, (_, highest))) = carved else {
            // The marked fluids top down, straight from the set bits of the column.
            if top >= min_y {
                let base = fluid_mark_bit(lx, min_y, lz, min_y, height);
                let last = fluid_mark_bit(lx, top, lz, min_y, height);
                for_each_set_bit_rev(terrain.fluid_marks, base, last, |bit| {
                    chunk.mark_post_processing(block_x, min_y + jcast::len(bit - base), block_z);
                });
            }
            return;
        };
        // The column as it is before the walk: the walk only changes the block it is at, and
        // reads that one and those around it.
        let mut column = std::mem::take(&mut terrain.column);
        column.clear();
        chunk.column_states(block_x, block_z, min_y, top, &mut column);
        let state_at = |y: i32| column[jcast::index(y - min_y)];
        // The kinds of the noise's blocks (before the rules), which the walk goes by.
        let noise_kind = |y: i32| noise_kinds[jcast::index(y - (min_y - 1))];
        let is_fluid = |state: BlockState| !state.is_air() && !state.fluid_state().is_empty();
        let carved_at = mask.column(lx, lz);
        // The marked noise fluids from `to_y` down to `from_y`, as the walk meets them.
        let fluid_marks = terrain.fluid_marks;
        let mark_fluids = |chunk: &mut ProtoChunk, from_y: i32, to_y: i32| {
            if from_y <= to_y {
                let base = fluid_mark_bit(lx, min_y, lz, min_y, height);
                let (first, last) = (
                    fluid_mark_bit(lx, from_y, lz, min_y, height),
                    fluid_mark_bit(lx, to_y, lz, min_y, height),
                );
                for_each_set_bit_rev(fluid_marks, first, last, |bit| {
                    let y = min_y + jcast::len(bit - base);
                    if is_fluid(state_at(y)) {
                        chunk.mark_post_processing(block_x, y, block_z);
                    }
                });
            }
        };
        // `fillColumn`'s walk, top down. Its runs (solid blocks and the highest fluid since the
        // last air) are read back from the unchanged column where they are needed, so the walk
        // skips from carved block to carved block while no carved top is pending.
        let (mut y, mut carved_top) = (highest, false);
        mark_fluids(chunk, highest + 1, top);
        while y >= min_y {
            if !carved_top && !carved_at(y) {
                let next = mask.carved_range(lx, lz, min_y, y).map(|(_, high)| high);
                mark_fluids(chunk, next.map_or(min_y, |next| next + 1), y);
                let Some(next) = next else {
                    break;
                };
                y = next;
            }
            let state = state_at(y);
            let carved = carved_at(y);
            if noise_kind(y) != STONE {
                if !state.is_air() && terrain.fluid_marked(lx, y, lz, min_y, height) {
                    chunk.mark_post_processing(block_x, y, block_z);
                }
                carved_top &= carved;
                y -= 1;
                continue;
            }
            if carved && !terrain.uncarvable.contains(state) {
                let (program, samplers) = context.program_and_samplers();
                let substance = terrain
                    .aquifer
                    .compute_substance(program, samplers, block_x, y, block_z, 0.0);
                if let Some(substance) = substance {
                    // The first solid block below air (fluids between do not count).
                    let first_solid = (y + 1..=top)
                        .map(noise_kind)
                        .find(|&above| above != FLUID)
                        .is_none_or(|above| above == AIR);
                    carved_top |= first_solid;
                    chunk.set_block(block_x, y, block_z, substance);
                    if !substance.fluid_state().is_empty()
                        && terrain.aquifer.should_schedule_fluid_update()
                    {
                        chunk.mark_post_processing(block_x, y, block_z);
                    }
                    y -= 1;
                    continue;
                }
                if is_fluid(state) {
                    // A fluid of the rules that the aquifer left (see `set_rule_block`).
                    chunk.mark_post_processing(block_x, y, block_z);
                }
            }
            if carved_top {
                if state.block() == terrain.dirt {
                    // `getCeilingBelowIndex` and the top of the highest fluid below the last
                    // air, from the blocks around, which the walk has not changed.
                    let next_ceiling = (min_y..y)
                        .rev()
                        .find(|&below| noise_kind(below) != STONE)
                        .map_or(WAY_BELOW_MIN_Y, |below| below + 1);
                    let fluid_height = (y + 1..=top)
                        .take_while(|&above| noise_kind(above) != AIR)
                        .filter(|&above| noise_kind(above) == FLUID)
                        .last()
                        .map_or(i32::MIN, |above| above + 1);
                    context.update_y(1, y - next_ceiling + 1, fluid_height, y);
                    if let Some(state) = context.try_apply(block_x, y, block_z) {
                        set_column_block(chunk, block_x, y, block_z, state);
                    }
                }
                carved_top = false;
            }
            y -= 1;
        }
        terrain.column = column;
    }

    /// The per-Y tables of `build_surface` (below the surface, deep in stone; from `end_y` up),
    /// from the cache if a chunk with the same `key` folded them.
    fn fold_tables(
        &self,
        rules: &FoldedRules,
        generation: &WorldGenerationContext,
        end_y: i32,
        key: FoldKey,
    ) -> FoldTables {
        let (ore_present, max_y) = (key.ore_present, key.max_y);
        let fold = |mode| -> Vec<FoldedY> {
            (end_y..=max_y)
                .map(|y| rules.fold_at(&self.rules, generation, ore_present, mode, y))
                .collect()
        };
        let cached = self
            .fold_cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&key).cloned());
        cached.unwrap_or_else(|| {
            let tables = Arc::new((fold(FoldMode::BelowSurface), fold(FoldMode::DeepInStone)));
            if let Ok(mut cache) = self.fold_cache.lock() {
                if cache.len() >= FOLD_CACHE_MAX {
                    cache.clear();
                }
                cache.insert(key, tables.clone());
            }
            tables
        })
    }

    /// `topMaterial`: the block the material rule puts at the top of a column at `(x, y, z)`,
    /// as carvers use it to restore grass below carved-out blocks. Like Vanilla, the rule is
    /// compiled for this one position (ore vein densities and the preliminary surface are
    /// sampled through `samplers` for it).
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    pub fn top_material(
        &self,
        program: &Program,
        samplers: &mut SamplerContext,
        chunk: &ProtoChunk,
        biomes: &BiomeRegistry,
        biome_at: &dyn Fn(i32, i32, i32) -> BiomeId,
        x: i32,
        y: i32,
        z: i32,
        under_fluid: bool,
    ) -> Option<BlockState> {
        let mut context = MaterialRuleContext::compile(
            self,
            program,
            samplers,
            biomes,
            biome_at,
            self.generation_context(chunk),
            DensityVolume::new(1, 1, 1, x, y, z),
            &self.unfolded,
            self.no_biome_folds.clone(),
        );
        let (local_x, local_z) = (jcast::index(x & 15), jcast::index(z & 15));
        let gradient_x = surface_gradient_x(chunk, local_x, local_z);
        let gradient_z = surface_gradient_z(chunk, local_x, local_z);
        context.update_xz(x, z, gradient_x, gradient_z);
        let water_height = if under_fluid { y + 1 } else { i32::MIN };
        context.update_y(1, 1, water_height, y);
        context.try_apply(x, y, z)
    }

    /// `getSurfaceDepth(x, z)`: the depth of the surface layer of a column.
    pub fn surface_depth(&self, block_x: i32, block_z: i32) -> i32 {
        let noise_value = f64::from(self.surface_noise.get(
            f64::from(block_x),
            0.0,
            f64::from(block_z),
        ));
        self.surface_depth_of(noise_value, block_x, block_z)
    }

    /// The surface noise of the 16 × 16 columns from `min_x`, `min_z` in one batch (index
    /// `x + z * 16`): the values [`Self::surface_depth`] samples one by one.
    pub fn surface_noise_chunk(&self, min_x: i32, min_z: i32, out: &mut [f32; 256]) {
        out.fill(0.0);
        let volume = DensityVolume::new(16, 1, 16, min_x, 0, min_z);
        self.surface_noise
            .add_to_volume(out, &volume, 1.0, 1.0, 1.0);
    }

    /// `getSurfaceDepth` from the surface noise value of the column.
    pub fn surface_depth_of(&self, noise_value: f64, block_x: i32, block_z: i32) -> i32 {
        jcast::d2i(
            noise_value * 2.75
                + 3.0
                + self.noise_random.at(block_x, 0, block_z).next_double() * 0.25,
        )
    }

    /// `getSurfaceSecondary(x, z)`.
    pub fn surface_secondary(&self, block_x: i32, block_z: i32) -> f64 {
        f64::from(
            self.surface_secondary_noise
                .get(f64::from(block_x), 0.0, f64::from(block_z)),
        )
    }

    /// `getBand(x, y, z)`: the clay band at a position.
    pub fn band(&self, block_x: i32, y: i32, block_z: i32) -> BlockState {
        let offset = crate::mth::round_f(
            self.clay_bands_offset_noise
                .get(f64::from(block_x), 0.0, f64::from(block_z))
                * 4.0,
        );
        let len = jcast::len(CLAY_BAND_COUNT);
        self.clay_bands[jcast::index(y.wrapping_add(offset).wrapping_add(len) % len)]
    }

    /// `erodedBadlandsExtension`: terracotta pillars above eroded badlands.
    fn eroded_badlands_extension(
        &self,
        chunk: &mut ProtoChunk,
        block_x: i32,
        block_z: i32,
        height: i32,
    ) {
        let (x, z) = (f64::from(block_x), f64::from(block_z));
        let pillar_buffer = java_min(
            (f64::from(self.badlands_surface_noise.get(x, 0.0, z)) * 8.25).abs(),
            f64::from(self.badlands_pillar_noise.get(x * 0.2, 0.0, z * 0.2) * 15.0),
        );
        if pillar_buffer <= 0.0 {
            return;
        }
        let pillar_floor =
            (f64::from(self.badlands_pillar_roof_noise.get(x * 0.75, 0.0, z * 0.75)) * 1.5).abs();
        let extension_top = 64.0
            + java_min(
                pillar_buffer * pillar_buffer * 2.5,
                (pillar_floor * 50.0).ceil() + 24.0,
            );
        let start_y = floor(extension_top);
        if height > start_y {
            return;
        }
        let min_y = chunk.min_y();
        for y in (min_y..=start_y).rev() {
            let old = chunk.block(block_x, y, block_z).block();
            if old == self.default_block.block() {
                break;
            }
            if old == self.water {
                return;
            }
        }
        let mut y = start_y;
        while y >= min_y && chunk.block(block_x, y, block_z).is_air() {
            set_column_block(chunk, block_x, y, block_z, self.default_block);
            y -= 1;
        }
    }

    /// `frozenOceanExtension`: icebergs in frozen oceans.
    #[allow(
        clippy::too_many_arguments,
        reason = "hot per-column path: plain inputs"
    )]
    fn frozen_ocean_extension(
        &self,
        min_surface_level: i32,
        surface_biome: &BiomeData,
        chunk: &mut ProtoChunk,
        mask: Option<&CarvingMask>,
        block_x: i32,
        block_z: i32,
        height: i32,
    ) {
        let (x, z) = (f64::from(block_x), f64::from(block_z));
        let carved = |y: i32| mask.is_some_and(|mask| mask.get(block_x & 15, y, block_z & 15));
        let iceberg = java_min(
            (f64::from(self.iceberg_surface_noise.get(x, 0.0, z)) * 8.25).abs(),
            f64::from(self.iceberg_pillar_noise.get(x * 1.28, 0.0, z * 1.28) * 15.0),
        );
        if iceberg <= 1.8 {
            return;
        }
        let iceberg_roof =
            (f64::from(self.iceberg_pillar_roof_noise.get(x * 1.17, 0.0, z * 1.17)) * 1.5).abs();
        let mut top = java_min(iceberg * iceberg * 1.2, (iceberg_roof * 40.0).ceil() + 14.0);
        let sea_level = self.sea_level;
        if should_melt_frozen_ocean_iceberg_slightly(
            surface_biome,
            block_x,
            sea_level,
            block_z,
            sea_level,
        ) {
            top -= 2.0;
        }
        if top <= 2.0 {
            return;
        }
        let extension_bottom = f64::from(sea_level) - top - 7.0;
        top += f64::from(sea_level);
        let extension_top = top;
        let mut random = self.noise_random.at(block_x, 0, block_z);
        let max_snow_depth = 2 + random.next_int_bounded(4);
        let min_snow_height = sea_level + 18 + random.next_int_bounded(10);
        let mut snow_depth = 0;
        let start_y = height.max(jcast::d2i(top).wrapping_add(1));
        for y in (min_surface_level..=start_y).rev() {
            let place = (chunk.block(block_x, y, block_z).is_air()
                && y < jcast::d2i(extension_top)
                && random.next_double() > 0.01)
                || (chunk.block(block_x, y, block_z).block() == self.water
                    && y > jcast::d2i(extension_bottom)
                    && y < sea_level
                    && random.next_double() > 0.15);
            if place && !carved(y) {
                if snow_depth <= max_snow_depth && y > min_snow_height {
                    set_column_block(chunk, block_x, y, block_z, self.snow_block);
                    snow_depth += 1;
                } else {
                    set_column_block(chunk, block_x, y, block_z, self.packed_ice);
                }
            }
        }
    }
}

/// `generateBands(random)`: the 192 terracotta bands of the badlands.
pub fn generate_bands(random: &mut impl RandomSource) -> [BlockState; CLAY_BAND_COUNT] {
    let terracotta = default_state(names::block::TERRACOTTA);
    let mut bands = [terracotta; CLAY_BAND_COUNT];
    let len = jcast::len(CLAY_BAND_COUNT);

    let orange = default_state(names::block::ORANGE_TERRACOTTA);
    let mut i = 0;
    while i < len {
        i += random.next_int_bounded(5) + 1;
        if i < len {
            bands[jcast::index(i)] = orange;
        }
        i += 1;
    }

    make_bands(
        random,
        &mut bands,
        1,
        default_state(names::block::YELLOW_TERRACOTTA),
    );
    make_bands(
        random,
        &mut bands,
        2,
        default_state(names::block::BROWN_TERRACOTTA),
    );
    make_bands(
        random,
        &mut bands,
        1,
        default_state(names::block::RED_TERRACOTTA),
    );

    let white = default_state(names::block::WHITE_TERRACOTTA);
    let light_gray = default_state(names::block::LIGHT_GRAY_TERRACOTTA);
    let white_band_count = random.next_int_between_inclusive(9, 15);
    let mut count = 0;
    let mut start = 0;
    while count < white_band_count && start < len {
        bands[jcast::index(start)] = white;
        if start - 1 > 0 && random.next_boolean() {
            bands[jcast::index(start) - 1] = light_gray;
        }
        if start + 1 < len && random.next_boolean() {
            bands[jcast::index(start) + 1] = light_gray;
        }
        count += 1;
        start += random.next_int_bounded(16) + 4;
    }
    bands
}

/// `makeBands`: `6..=15` bands of `state`, each `base_width..base_width + 2` wide.
fn make_bands(
    random: &mut impl RandomSource,
    bands: &mut [BlockState; CLAY_BAND_COUNT],
    base_width: i32,
    state: BlockState,
) {
    let len = jcast::len(CLAY_BAND_COUNT);
    let band_count = random.next_int_between_inclusive(6, 15);
    for _ in 0..band_count {
        let width = base_width + random.next_int_bounded(3);
        let start = random.next_int_bounded(len);
        let mut p = 0;
        while start + p < len && p < width {
            bands[jcast::index(start + p)] = state;
            p += 1;
        }
    }
}

/// The noise chunk's volume up to the highest block of the chunk (`max_block_y`).
fn narrowed_volume(noise_volume: &DensityVolume, max_block_y: i32) -> DensityVolume {
    DensityVolume::new(
        noise_volume.size_x,
        (max_block_y - noise_volume.min_y + 1).max(1),
        noise_volume.size_z,
        noise_volume.min_x,
        noise_volume.min_y,
        noise_volume.min_z,
    )
}

/// The kind (`AIR`, `FLUID`, `STONE`) of every block of a column.
#[inline]
fn column_kinds(column: &[BlockState], kinds: &mut Vec<u8>) {
    kinds.clear();
    let mut last = (BlockState::AIR, AIR);
    kinds.extend(column.iter().map(|&state| {
        if state != last.0 {
            last = (state, kind_of(state));
        }
        last.1
    }));
}

/// The look-ahead of `build_surface`: the bottom of the stone run that reaches down from `y`
/// (one above the first block below `y` that is no stone), `WAY_BELOW_MIN_Y` if there is none
/// (`getCeilingBelowIndex`: none below the lowest block).
#[inline]
fn ceiling_stone_below(kinds: &[u8], end_y: i32, y: i32) -> i32 {
    let kind_at = |y: i32| kinds[jcast::index(y - (end_y - 1))];
    let mut next_ceiling_stone_y = WAY_BELOW_MIN_Y;
    for lookahead_y in (end_y..y).rev() {
        if kind_at(lookahead_y) != STONE {
            next_ceiling_stone_y = lookahead_y + 1;
            break;
        }
    }
    next_ceiling_stone_y
}

/// What the columns of `build_surface` read: the chunk's per-Y tables (from `end_y` up), the
/// runs of the column's kind and the column's block X and Z.
struct ColumnTables<'t> {
    end_y: i32,
    below_surface: &'t [FoldedY],
    deep_in_stone: &'t [FoldedY],
    quiet_runs: &'t [u32],
    place_runs: &'t [u32],
    block_x: i32,
    block_z: i32,
}

/// The runs of `build_surface` per Y of `below_surface` (from `end_y` up): the quiet runs in
/// any column and in an ore free one, then the place runs in the same two kinds of column.
fn surface_runs(
    below_surface: &[FoldedY],
    end_y: i32,
    context: &MaterialRuleContext<'_>,
) -> [Vec<u32>; 4] {
    // Per Y: how many blocks from it down (itself included) the tree provably does nothing
    // to, whatever the column (no ore vein to test).
    // The same in a column where no ore vein may place a block inside the expected volume
    // (`MaterialRuleContext::column_ore_free`).
    let quiet_below = quiet_runs_of(below_surface, end_y, &|_, folded| folded.ores == 0);
    let quiet_ore_free = quiet_runs_of(below_surface, end_y, &|y, folded| {
        folded.ores == 0 || context.in_expected_rows(y)
    });
    // Per Y: how many blocks from it down (itself included) the tree places one and the
    // same block on, as Y alone decides it (no ore vein to test), in the two kinds of column.
    let place_below = place_runs_of(below_surface, end_y, &|_, folded| folded.ores == 0);
    let place_ore_free = place_runs_of(below_surface, end_y, &|y, folded| {
        folded.ores == 0 || context.in_expected_rows(y)
    });
    [quiet_below, quiet_ore_free, place_below, place_ore_free]
}

/// Per Y (from `end_y` up): how many blocks from it down (itself included) the tree provably
/// does nothing to, in the columns `quiet` describes.
fn quiet_runs_of(
    below_surface: &[FoldedY],
    end_y: i32,
    quiet: &dyn Fn(i32, &FoldedY) -> bool,
) -> Vec<u32> {
    let mut runs: Vec<u32> = Vec::with_capacity(below_surface.len());
    for (y, folded) in (end_y..).zip(below_surface) {
        let run = if matches!(folded.outcome, BelowSurface::Nothing) && quiet(y, folded) {
            runs.last().map_or(1, |run| run + 1)
        } else {
            0
        };
        runs.push(run);
    }
    runs
}

/// Per Y (from `end_y` up): how many blocks from it down (itself included) the tree places one
/// and the same block on, as Y alone decides it, in the columns `quiet` describes.
fn place_runs_of(
    below_surface: &[FoldedY],
    end_y: i32,
    quiet: &dyn Fn(i32, &FoldedY) -> bool,
) -> Vec<u32> {
    let mut runs: Vec<u32> = Vec::with_capacity(below_surface.len());
    let mut last = None;
    for (y, folded) in (end_y..).zip(below_surface) {
        let placed = match folded.outcome {
            BelowSurface::Place(state) if quiet(y, folded) => Some(state),
            _ => None,
        };
        let run = match placed {
            Some(state) if last == Some(state) => runs.last().map_or(1, |run| run + 1),
            Some(_) => 1,
            None => 0,
        };
        last = placed;
        runs.push(run);
    }
    runs
}

/// The block at `y` below the minimum surface level and the stone below it, down to the bottom
/// of the run (`next_ceiling_stone_y`, where the look-ahead would find the same bottom again),
/// as long as Y alone decides them. Moves `y` and `stone_above_depth` past the blocks done;
/// whether the block at `y` is done.
#[inline(always)]
fn skip_stone_run(
    chunk: &mut ProtoChunk,
    context: &MaterialRuleContext<'_>,
    column: &[BlockState],
    tables: &ColumnTables<'_>,
    next_ceiling_stone_y: i32,
    y_at: &mut i32,
    depth: &mut i32,
) -> bool {
    let ColumnTables {
        end_y,
        below_surface,
        quiet_runs,
        place_runs,
        block_x,
        block_z,
        ..
    } = *tables;
    let mut y = *y_at;
    let mut stone_above_depth = *depth;
    let mut handled = false;
    loop {
        // A run of blocks the tree does nothing to: stepped over
        // at once, to its bottom or to the end of the stone run.
        let quiet = quiet_runs[jcast::index(y - end_y)].cast_signed();
        if quiet > 0 {
            let limit = next_ceiling_stone_y.max(end_y);
            let lowest = y - quiet + 1;
            if lowest <= limit {
                let to = limit.min(y);
                stone_above_depth += y - to;
                y = to;
                handled = true;
                break;
            }
            stone_above_depth += y - lowest + 1;
            y = lowest - 1;
        }
        let folded = below_surface[jcast::index(y - end_y)];
        if folded.ores != 0 && context.ore_may_place(folded.ores, y) {
            break;
        }
        match folded.outcome {
            BelowSurface::Nothing => {}
            BelowSurface::Place(state) => {
                // The run of the same block below, down to the
                // bottom of the stone run: placed at once.
                let run = place_runs[jcast::index(y - end_y)].cast_signed();
                let lowest = (y - run + 1).max(next_ceiling_stone_y).max(end_y);
                let from = jcast::index(lowest.min(y) - (end_y - 1));
                let to = jcast::index(y - (end_y - 1));
                if to - from < 1
                    || !chunk.replace_solid_run(block_x, block_z, lowest, &column[from..=to], state)
                {
                    for at in (lowest.min(y)..=y).rev() {
                        let old = column[jcast::index(at - (end_y - 1))];
                        if !chunk.replace_solid(block_x, at, block_z, old, state) {
                            set_column_block(chunk, block_x, at, block_z, state);
                        }
                    }
                }
                stone_above_depth += y - lowest.min(y);
                y = lowest.min(y);
            }
            BelowSurface::Unknown => break,
        }
        handled = true;
        if y <= next_ceiling_stone_y || y <= end_y {
            break;
        }
        handled = false;
        y -= 1;
        stone_above_depth += 1;
    }
    *y_at = y;
    *depth = stone_above_depth;
    handled
}

/// A block deep in stone (every stone depth condition false), as far as Y alone decides it:
/// whether the tree is done with it.
#[inline(always)]
fn place_deep_in_stone(
    chunk: &mut ProtoChunk,
    context: &MaterialRuleContext<'_>,
    column: &[BlockState],
    tables: &ColumnTables<'_>,
    y: i32,
) -> bool {
    let ColumnTables {
        end_y,
        deep_in_stone,
        block_x,
        block_z,
        ..
    } = *tables;
    let folded = deep_in_stone[jcast::index(y - end_y)];
    if folded.ores == 0 || !context.ore_may_place(folded.ores, y) {
        match folded.outcome {
            BelowSurface::Nothing => return true,
            BelowSurface::Place(state) => {
                let old = column[jcast::index(y - (end_y - 1))];
                if !chunk.replace_solid(block_x, y, block_z, old, state) {
                    set_column_block(chunk, block_x, y, block_z, state);
                }
                return true;
            }
            BelowSurface::Unknown => {}
        }
    }
    false
}

/// `getSurfaceGradientX`.
fn surface_gradient_x(chunk: &ProtoChunk, x: usize, z: usize) -> i32 {
    chunk.height_at(WgHeightmap::WorldSurface, (x + 1).min(15), z)
        - chunk.height_at(WgHeightmap::WorldSurface, x.saturating_sub(1), z)
}

/// `getSurfaceGradientZ`.
fn surface_gradient_z(chunk: &ProtoChunk, x: usize, z: usize) -> i32 {
    chunk.height_at(WgHeightmap::WorldSurface, x, (z + 1).min(15))
        - chunk.height_at(WgHeightmap::WorldSurface, x, z.saturating_sub(1))
}

/// What `buildSurface` distinguishes in a column: air, fluid, or anything else (`isStone`).
const AIR: u8 = 0;
const FLUID: u8 = 1;
const STONE: u8 = 2;

/// The kind of a block state (`AIR`, `FLUID` or `STONE`).
fn kind_of(state: BlockState) -> u8 {
    if state.is_air() {
        AIR
    } else if !state.fluid_state().is_empty() {
        FLUID
    } else {
        STONE
    }
}

/// Places the rules' `state` like [`set_column_block`], except a fluid in a carved block that is
/// not uncarvable: `fillColumn` gives that block the aquifer's block instead, so it is placed
/// unmarked and `MaterialSystem::finish_column` replaces it or marks it.
fn set_rule_block(
    chunk: &mut ProtoChunk,
    terrain: &ColumnTerrain<'_>,
    x: i32,
    y: i32,
    z: i32,
    state: BlockState,
) {
    if !state.fluid_state().is_empty()
        && terrain
            .mask
            .is_some_and(|mask| mask.column(x & 15, z & 15)(y))
        && !terrain.uncarvable.contains(state)
    {
        chunk.set_block(x, y, z, state);
    } else {
        set_column_block(chunk, x, y, z, state);
    }
}

/// The `BlockColumn.setBlock` of `buildSurface`: sets blocks inside the chunk's height and
/// marks fluids for post-processing.
fn set_column_block(chunk: &mut ProtoChunk, x: i32, y: i32, z: i32, state: BlockState) {
    if y >= chunk.min_y() && y <= chunk.max_y() {
        chunk.set_block(x, y, z, state);
        if !state.fluid_state().is_empty() {
            chunk.mark_post_processing(x, y, z);
        }
    }
}

/// `Biome.coldEnoughToSnow(pos, seaLevel)`.
pub(super) fn cold_enough_to_snow(
    biome: &BiomeData,
    x: i32,
    y: i32,
    z: i32,
    sea_level: i32,
) -> bool {
    biome.cold_enough_to_snow(x, y, z, sea_level)
}

/// `Biome.shouldMeltFrozenOceanIcebergSlightly(pos, seaLevel)`.
fn should_melt_frozen_ocean_iceberg_slightly(
    biome: &BiomeData,
    x: i32,
    y: i32,
    z: i32,
    sea_level: i32,
) -> bool {
    biome.should_melt_frozen_ocean_iceberg_slightly(x, y, z, sea_level)
}
