//! Plugin chunk generators in the server's chunk pipeline: the `chunk-generator` slot filled
//! by a plugin and the named generators worlds choose (`plugin:<name>[:<id>]`), adapters that
//! implement the slot's Rust trait over the plugin's generator
//! ([`hybrid_plugin_host::GeneratorInstance`]).
//!
//! The plugin fills its steps of a batch of chunks in one call, as dense arrays of numeric
//! block state ids; the adapter writes them into the chunks. The other steps are left to the
//! server (light, finishing). A world for which the slot's provider creates no generator keeps
//! the built-in one; a world whose named generator creates none does not start.
//!
//! An instance reports its steps ([`GenStepMask`](hybrid_abi::slots::GenStepMask)): the built-in parts that run (Bukkit's
//! `shouldGenerate*`; the adapter then wraps the world's built-in generator) and its own parts,
//! which `run_step` runs right after the built-in part of the same step (biomes, noise, surface
//! and bedrock, carvers, and the populators on the 3×3 area of each chunk after the features).
//!
//! A generator that fails stops only its world's generation ([`ChunkGenerator::failed`]); the
//! server keeps running and lists it in [`PluginHost::generator_failures`].

use std::sync::Arc;

use hybrid_abi::slots::{GenChunk, gen_step};
use hybrid_abi::{self as abi, ItemsMut};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::chunk::Chunk;
use hybrid_chunk::slots::{
    BuiltInChanges, CarverRule, ChunkGenerator, ChunkGeneratorProvider, ChunkStatus, DensitySource,
    FeatureFactors, FeatureRule, FeatureSteps, Neighbours, PluginDensity, ProtoChunk, TerrainChunk,
    TerrainStep, TerrainSteps, WorldInfo,
};
use hybrid_chunk::{Biomes, PalettedContainer, SectionBlocks};
use hybrid_data::block::BlockState;
use hybrid_nbt::Tag;
use hybrid_plugin_host::{
    GeneratorInstance, GeneratorProvider, GeneratorWorld, MissingGeneratorGuard, PluginHost,
};

mod population;
mod spare;

use population::{
    TileChanges, append_entities, block_kind, block_pos, existing_tiles, population_block,
    population_entity, prepare_tiles, prune_tiles,
};

/// The record of a world for a plugin generator: `name` its name and UUID.
pub fn generator_world<'a>(
    world: &'a WorldInfo,
    (name, uid): (&'a str, u128),
    id: &'a str,
) -> GeneratorWorld<'a> {
    GeneratorWorld {
        dimension: &world.dimension,
        min_y: world.min_y,
        height: world.height,
        seed: world.seed,
        biomes: &world.biomes,
        name,
        uid,
        id,
    }
}

/// The provider of a plugin, with the built-in provider for the worlds it leaves alone.
pub struct PluginGeneratorProvider {
    generator: GeneratorProvider,
    fallback: Box<dyn ChunkGeneratorProvider>,
}

impl std::fmt::Debug for PluginGeneratorProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginGeneratorProvider")
            .field("plugin", &self.generator.plugin())
            .finish_non_exhaustive()
    }
}

/// The plugin that fills the `chunk-generator` slot, if any: its id and the provider, which
/// falls back to `built_in` for worlds the plugin leaves alone.
pub fn take_chunk_generator(
    host: &PluginHost,
    built_in: impl FnOnce() -> Box<dyn ChunkGeneratorProvider>,
) -> Option<(String, PluginGeneratorProvider)> {
    let generator = host.take_chunk_generator()?;
    Some((
        generator.plugin().to_owned(),
        PluginGeneratorProvider {
            generator,
            fallback: built_in(),
        },
    ))
}

/// The generator of the world `name` (and its UUID) with the id `id` (`plugin:<generator>:<id>`) of a named
/// generator; `built_in` runs the built-in steps the plugin asks for ([`gen_step`]). An error
/// when the plugin fails or has no generator for the world: the world must not start then.
pub fn create_named(
    named: &GeneratorProvider,
    world: &WorldInfo,
    name: (&str, u128),
    id: &str,
    built_in: &dyn ChunkGeneratorProvider,
) -> Result<Arc<dyn ChunkGenerator>, String> {
    let Some(instance) = named.create(&generator_world(world, name, id))? else {
        return Err(format!(
            "plugin {} has no generator{} for {}",
            named.plugin(),
            if id.is_empty() {
                String::new()
            } else {
                format!(" {id:?}")
            },
            world.dimension
        ));
    };
    log::info!("Plugin {} generates {}", named.plugin(), world.dimension);
    PluginGenerator::create(instance, world, &generator_world(world, name, id), built_in)
}

impl ChunkGeneratorProvider for PluginGeneratorProvider {
    fn create(&self, world: &WorldInfo) -> Result<Arc<dyn ChunkGenerator>, String> {
        let Some(instance) = self
            .generator
            .create(&generator_world(world, ("", 0), ""))?
        else {
            log::info!(
                "Plugin {} keeps the built-in generator for {}",
                self.generator.plugin(),
                world.dimension
            );
            return self.fallback.create(world);
        };
        log::info!(
            "Plugin {} generates {}",
            self.generator.plugin(),
            world.dimension
        );
        PluginGenerator::create(
            instance,
            world,
            &generator_world(world, ("", 0), ""),
            &*self.fallback,
        )
    }
}

/// A stand-in for the plugin generator `generator` (`<name>:<id>`) of an existing world that is
/// not there (its plugin did not load, or created none): failed from the start, so the world
/// loads its saved chunks but generates none, and operators and `/plugins` are told like for a
/// generator that failed. `what` says why it is missing.
pub fn missing_generator(
    host: &PluginHost,
    world: &WorldInfo,
    generator: &str,
    what: String,
) -> Arc<dyn ChunkGenerator> {
    Arc::new(MissingGenerator {
        _failure: host.missing_generator(&world.dimension, generator, what),
        world: world.clone(),
    })
}

/// The built-in parts of the terrain step.
const TERRAIN_BUILT_IN: u32 = gen_step::NOISE | gen_step::SURFACE | gen_step::CAVES;
/// The plugin's parts of the terrain step, in order.
const TERRAIN_PLUGIN: [u32; 4] = [
    gen_step::NOISE,
    gen_step::SURFACE,
    gen_step::BEDROCK,
    gen_step::CAVES,
];
/// Chunks per populate call: each brings the arrays of its 3×3 area.
const POPULATE_BATCH: usize = 4;

/// Orders `items` (chunks at `pos`) into runs of at most [`POPULATE_BATCH`] that lie at least
/// 3 chunks apart, so their 3×3 areas do not overlap, and returns the runs' lengths. A populate
/// call reads the areas of all its targets before it writes any back: a target in the area of
/// another target of its call would lose its changes to that target's older copy.
fn arrange_apart<T>(items: &mut [T], pos: impl Fn(&T) -> ChunkPos) -> Vec<usize> {
    let apart = |a: ChunkPos, b: ChunkPos| (a.x - b.x).abs().max((a.z - b.z).abs()) >= 3;
    let mut sizes = Vec::new();
    let mut start = 0;
    while start < items.len() {
        let mut end = start + 1;
        for i in start + 1..items.len() {
            if end - start == POPULATE_BATCH {
                break;
            }
            let (run, after) = items.split_at(i);
            let Some(candidate) = after.first().map(&pos) else {
                break;
            };
            if run
                .get(start..end)
                .is_some_and(|run| run.iter().all(|t| apart(pos(t), candidate)))
            {
                items.swap(end, i);
                end += 1;
            }
        }
        sizes.push(end - start);
        start = end;
    }
    sizes
}

/// `items` cut into consecutive runs of the lengths `sizes` (shorter where `items` ends).
fn runs_mut<'a, T>(mut items: &'a mut [T], sizes: &[usize]) -> Vec<&'a mut [T]> {
    let mut run = |size: usize| {
        items
            .split_off_mut(..size.min(items.len()))
            .unwrap_or_default()
    };
    sizes.iter().map(|&size| run(size)).collect()
}

/// The built-in parts of the features step for the built-in steps `built_in`, `None` without
/// any. Structures' pieces are placed with the decorations only, as Bukkit's
/// `addVanillaDecorations` places them: a generator with structures but no decorations (the
/// worlds of plot plugins) keeps the starts (`/locate`, structure spawns) but gets no
/// pieces in its terrain.
fn feature_steps(built_in: u32) -> Option<FeatureSteps> {
    (built_in & gen_step::DECORATIONS != 0).then_some(FeatureSteps {
        features: true,
        structures: built_in & gen_step::STRUCTURES != 0,
    })
}

/// The generator of one world, created by a plugin.
struct PluginGenerator {
    inner: Arc<GeneratorInstance>,
    world: WorldInfo,
    /// The world's built-in generator, for the built-in parts.
    built_in: Option<Arc<dyn ChunkGenerator>>,
}

impl std::fmt::Debug for PluginGenerator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginGenerator")
            .field("plugin", &self.inner.plugin())
            .field("world", &self.world.dimension)
            .finish_non_exhaustive()
    }
}

impl PluginGenerator {
    /// The adapter of a created instance; creates the world's built-in generator when the
    /// instance has built-in parts, with the plugin's density functions.
    fn create(
        inner: GeneratorInstance,
        world: &WorldInfo,
        generator_world: &GeneratorWorld<'_>,
        built_in: &dyn ChunkGeneratorProvider,
    ) -> Result<Arc<dyn ChunkGenerator>, String> {
        let mut generator = PluginGenerator {
            inner: Arc::new(inner),
            world: world.clone(),
            built_in: None,
        };
        let steps = generator.built_in_steps();
        if steps != 0 {
            log::info!(
                "Plugin {} generates {} with built-in steps {steps:#x}",
                generator.inner.plugin(),
                world.dimension,
            );
            let densities: Vec<PluginDensity> = generator
                .inner
                .densities(generator_world)?
                .into_iter()
                .map(|density| {
                    log::info!(
                        "{}: plugin density function {} replaces {}",
                        world.dimension,
                        density.function(),
                        density.target()
                    );
                    let (min, max) = density.bounds();
                    PluginDensity {
                        target: density.target().to_owned(),
                        function: density.function().to_owned(),
                        min,
                        max,
                        axes: u8::try_from(density.axes()).unwrap_or(0b111),
                        wraps: density.wraps(),
                        key: density.key(),
                        source: Arc::new(DensityFromPlugin(density)),
                    }
                })
                .collect();
            let features: Vec<FeatureRule> = generator
                .inner
                .feature_rules()?
                .into_iter()
                .map(|(feature, scale, factor)| {
                    match factor {
                        Some(i) => log::info!(
                            "{}: features {feature} placed {scale}× per-chunk factor {i}",
                            world.dimension
                        ),
                        None => {
                            log::info!("{}: features {feature} placed {scale}×", world.dimension);
                        }
                    }
                    FeatureRule {
                        feature,
                        scale,
                        factor,
                    }
                })
                .collect();
            let carvers: Vec<CarverRule> = generator
                .inner
                .carver_rules()?
                .into_iter()
                .map(|(carver, scale, factor)| {
                    match factor {
                        Some(i) => log::info!(
                            "{}: carvers {carver} start {scale}× per-chunk factor {i}",
                            world.dimension
                        ),
                        None => {
                            log::info!("{}: carvers {carver} start {scale}×", world.dimension);
                        }
                    }
                    CarverRule {
                        carver,
                        scale,
                        factor,
                    }
                })
                .collect();
            let feature_factors = (generator.inner.has_feature_factors()
                && (features.iter().any(|rule| rule.factor.is_some())
                    || carvers.iter().any(|rule| rule.factor.is_some())))
            .then(|| {
                Arc::new(FeatureFactorsFromPlugin(Arc::clone(&generator.inner)))
                    as Arc<dyn FeatureFactors>
            });
            let changes = BuiltInChanges {
                densities,
                features,
                feature_factors,
                carvers,
            };
            generator.built_in = Some(built_in.create_with(world, &changes)?);
        }
        let generator = Arc::new(generator);
        generator.share_biomes();
        Ok(generator)
    }

    /// As Bukkit's custom biome source: the built-in parts of a generator with its own biomes
    /// (structures, carvers) ask the plugin's biomes, when it can answer for single cells.
    fn share_biomes(self: &Arc<Self>) {
        if !self.inner.has_biomes_at() || self.plugin_steps() & gen_step::BIOMES == 0 {
            return;
        }
        if let Some(built_in) = &self.built_in {
            built_in.set_custom_biomes(Arc::new(PluginBiomes(Arc::downgrade(self))));
        }
    }

    /// The plugin's biomes of the cells `quarts` (the world's default biome where it has none
    /// or failed).
    fn cell_biomes(&self, quarts: &[[i32; 3]], out: &mut [u16]) {
        out.fill(self.world.default_biome);
        let positions: Vec<abi::BlockPos> = quarts
            .iter()
            .map(|&[x, y, z]| abi::BlockPos {
                x: x << 2,
                y: y << 2,
                z: z << 2,
            })
            .collect();
        let mut ids = vec![u32::from(self.world.default_biome); positions.len()];
        if !self.inner.biomes_at(&positions, &mut ids) {
            return;
        }
        let count = self.world.biomes.len();
        for (o, id) in out.iter_mut().zip(ids) {
            if let Some(id) = valid_biome(id, count) {
                *o = id;
            }
        }
    }

    /// The built-in parts.
    fn built_in_steps(&self) -> u32 {
        self.inner.built_in_steps()
    }

    /// The plugin's parts.
    fn plugin_steps(&self) -> u32 {
        self.inner.plugin_steps()
    }

    /// The built-in generator when one of `steps` is a built-in part.
    fn built_in_for(&self, steps: u32) -> Option<&Arc<dyn ChunkGenerator>> {
        if self.built_in_steps() & steps != 0 {
            self.built_in.as_ref()
        } else {
            None
        }
    }

    /// Calls the plugin's `run_step` on `records`, adding the positions it marks for
    /// post-processing to `marks` (with the index of their record); `false` when it fails or
    /// failed before.
    fn run(&self, step: u32, records: &[GenChunk], marks: &mut Vec<(usize, BlockPos)>) -> bool {
        self.inner.run(
            step,
            records,
            Some(&mut |index, pos| marks.push((index, block_pos(pos)))),
        )
    }

    /// The plugin's terrain without built-in terrain parts: each of `steps` in order, on blocks
    /// pre-filled with air; blocks, biomes and marks are written back. `structures` holds the
    /// structure boxes of each target.
    fn terrain(
        &self,
        targets: &mut [ProtoChunk],
        steps: &[u32],
        structures: &[Vec<abi::BlockBox>],
    ) {
        let area = Area::new(0, &self.world);
        let air = u32::from(self.world.air);
        let mut blocks: Vec<Vec<u32>> = Vec::with_capacity(targets.len());
        let mut biomes: Vec<Vec<u32>> = Vec::with_capacity(targets.len());
        for t in targets.iter() {
            let mut q = vec![0; area.biomes_len()];
            area.read(&t.chunk, 0, 0, None, &mut q);
            blocks.push(vec![air; area.blocks_len()]);
            biomes.push(q);
        }
        let records: Vec<GenChunk> = targets
            .iter()
            .zip(blocks.iter_mut().zip(biomes.iter_mut()))
            .zip(structures)
            .map(|((t, (b, q)), boxes)| GenChunk {
                structures: abi::Items::new(boxes),
                ..area.record(t.pos, Some(b), q)
            })
            .collect();
        let mut marks = Vec::new();
        for &step in steps {
            if !self.run(step, &records, &mut marks) {
                return;
            }
        }
        drop(records);
        for (t, (b, q)) in targets.iter_mut().zip(blocks.iter().zip(&biomes)) {
            area.write(
                &mut t.chunk,
                0,
                0,
                Some(b),
                q,
                Some(air),
                self.world.biomes.len(),
            );
        }
        for t in targets.iter_mut() {
            t.note_plugin_blocks();
        }
        for (index, pos) in marks {
            if let Some(t) = targets.get_mut(index) {
                t.post_processing.push(pos);
            }
        }
    }

    /// The plugin's parts `steps` of one chunk inside the built-in terrain step: its blocks are
    /// copied out and the changed ones written back; biomes are read only. `structures` holds
    /// the chunk's structure boxes.
    fn terrain_hook(
        &self,
        chunk: &mut dyn TerrainChunk,
        steps: &[u32],
        structures: &[abi::BlockBox],
    ) {
        let area = Area::new(0, &self.world);
        let mut blocks = spare::take(area.blocks_len());
        let mut biomes = vec![0; area.biomes_len()];
        chunk.read_blocks(&mut blocks);
        chunk.read_biomes(&mut biomes);
        let records = [GenChunk {
            structures: abi::Items::new(structures),
            ..area.record(chunk.pos(), Some(&mut blocks), &mut biomes)
        }];
        let mut marks = Vec::new();
        for &step in steps {
            if !self.run(step, &records, &mut marks) {
                return;
            }
        }
        chunk.write_blocks(&blocks);
        spare::give([blocks]);
        for (_, pos) in marks {
            chunk.mark_post_processing(pos);
        }
    }

    /// The plugin's biomes: records with the chunks' noise biomes and no blocks.
    fn biomes(&self, targets: &mut [ProtoChunk]) {
        let area = Area::new(0, &self.world);
        let mut biomes: Vec<Vec<u32>> = targets
            .iter()
            .map(|t| {
                let mut q = vec![0; area.biomes_len()];
                area.read_noise(t, &mut q);
                q
            })
            .collect();
        let records: Vec<GenChunk> = targets
            .iter()
            .zip(biomes.iter_mut())
            .map(|(t, q)| area.record(t.pos, None, q))
            .collect();
        if !self.inner.run(gen_step::BIOMES, &records, None) {
            return;
        }
        drop(records);
        for (t, q) in targets.iter_mut().zip(&biomes) {
            area.write_noise(t, q, self.world.biomes.len());
        }
    }

    /// The plugin's populators on the 3×3 area of each target, a few targets per call; the
    /// chunks of the area that changed take the changes (nothing outside the area is kept).
    /// The targets of one call lie apart ([`arrange_apart`]), so no target's changes are written
    /// over by the area another target of its call read before; the order of `targets` stays.
    fn populate(&self, targets: &mut [ProtoChunk], neighbours: &mut Neighbours<'_>) {
        let order: Vec<ChunkPos> = targets.iter().map(|t| t.pos).collect();
        let sizes = arrange_apart(targets, |t| t.pos);
        let structures: Vec<Vec<abi::BlockBox>> = targets
            .iter()
            .map(|t| self.structure_boxes(t.pos, 1, targets, neighbours))
            .collect();
        self.populate_groups(targets, &sizes, &structures, neighbours);
        targets.sort_by_key(|t| order.iter().position(|&p| p == t.pos));
    }

    /// The boxes of the structure pieces that reach the chunks `radius` around `center` (the
    /// populate area, or the chunk itself in the terrain steps), when the built-in features
    /// step places structures.
    fn structure_boxes(
        &self,
        center: ChunkPos,
        radius: u32,
        targets: &[ProtoChunk],
        neighbours: &Neighbours<'_>,
    ) -> Vec<abi::BlockBox> {
        let mut pieces = Vec::new();
        if feature_steps(self.built_in_steps()).is_some_and(|s| s.structures)
            && let Some(built_in) = &self.built_in
        {
            built_in.structure_pieces(center, radius, targets, neighbours, &mut pieces);
        }
        let corner = |p: BlockPos| abi::BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        pieces
            .into_iter()
            .map(|(min, max)| abi::BlockBox {
                min: corner(min),
                max: corner(max),
            })
            .collect()
    }

    /// [`Self::populate`] on the runs of `targets` of the lengths `sizes`, one call each;
    /// `structures` holds the structure boxes of each target.
    fn populate_groups(
        &self,
        targets: &mut [ProtoChunk],
        sizes: &[usize],
        structures: &[Vec<abi::BlockBox>],
        neighbours: &mut Neighbours<'_>,
    ) {
        let area = Area::new(1, &self.world);
        let air = u32::from(self.world.air);
        let count = self.world.biomes.len();
        let mut structures = structures.iter();
        for group in runs_mut(targets, sizes) {
            let mut blocks: Vec<Vec<u32>> = Vec::with_capacity(group.len());
            let mut biomes: Vec<Vec<u32>> = Vec::with_capacity(group.len());
            let mut existing = Vec::new();
            for (index, t) in (0_u32..).zip(group.iter()) {
                let mut b = spare::take(area.blocks_len());
                let mut q = vec![u32::from(self.world.default_biome); area.biomes_len()];
                for (ox, oz, pos) in area.chunks(t.pos) {
                    let chunk = if pos == t.pos {
                        Some(t)
                    } else {
                        neighbours.get(pos)
                    };
                    // Missing chunks and sections read as air.
                    let read = chunk.map_or(0, |chunk| {
                        if self.inner.reads_population_blocks() {
                            existing_tiles(chunk, index, &mut existing);
                        }
                        area.read(&chunk.chunk, ox, oz, Some(&mut b), &mut q)
                    });
                    area.fill_blocks(ox, oz, read, air, &mut b);
                }
                blocks.push(b);
                biomes.push(q);
            }
            let records: Vec<GenChunk> = group
                .iter()
                .zip(blocks.iter_mut().zip(biomes.iter_mut()))
                .zip(structures.by_ref())
                .map(|((t, (b, q)), boxes)| GenChunk {
                    structures: abi::Items::new(boxes),
                    ..area.record(t.pos, Some(b), q)
                })
                .collect();
            let mut entities = std::collections::BTreeMap::<ChunkPos, Vec<Tag>>::new();
            let mut tiles = std::collections::BTreeMap::<ChunkPos, TileChanges>::new();
            let mut marks = Vec::new();
            let mut mark = |_, pos| marks.push(block_pos(pos));
            if !self
                .inner
                .populate(&records, &existing, &mut mark, |bytes| {
                    let Some(mut data) = std::str::from_utf8(bytes)
                        .ok()
                        .and_then(|s| hybrid_nbt::snbt::parse_compound(s).ok())
                    else {
                        return false;
                    };
                    if self.inner.population_blocks() && data.get("id").is_none() {
                        let Some((at, kind, tile)) = population_block(&mut data, &records) else {
                            return false;
                        };
                        tiles
                            .entry(at.chunk())
                            .or_default()
                            .insert(at, (kind, tile));
                        return true;
                    }
                    let Some((pos, entity)) = population_entity(data, &records) else {
                        return false;
                    };
                    entities.entry(pos).or_default().push(Tag::Compound(entity));
                    true
                })
            {
                return;
            }
            drop(records);
            drop(existing);
            let Some(changes) = prepare_tiles(group, neighbours, tiles, &area, &blocks) else {
                self.inner.fail_population();
                return;
            };
            for (pos, added) in entities {
                let chunk = group
                    .iter_mut()
                    .find(|t| t.pos == pos)
                    .or_else(|| neighbours.get_mut(pos));
                if !chunk.is_some_and(|chunk| append_entities(chunk, added).is_some()) {
                    self.inner.fail_population();
                    return;
                }
            }
            for (t, (b, q)) in group.iter_mut().zip(blocks.iter().zip(&biomes)) {
                for (ox, oz, pos) in area.chunks(t.pos) {
                    if pos == t.pos {
                        if area.write(&mut t.chunk, ox, oz, Some(b), q, None, count) {
                            t.note_plugin_blocks();
                        }
                        if self.inner.population_blocks() {
                            prune_tiles(t);
                        }
                    } else if neighbours
                        .get(pos)
                        .is_some_and(|n| area.differs(&n.chunk, ox, oz, b, q, count))
                        && let Some(n) = neighbours.get_mut(pos)
                    {
                        if area.write(&mut n.chunk, ox, oz, Some(b), q, None, count) {
                            n.note_plugin_blocks();
                        }
                        if self.inner.population_blocks() {
                            prune_tiles(n);
                        }
                    }
                }
            }
            for (pos, added) in changes {
                let Some(chunk) = group
                    .iter_mut()
                    .find(|t| t.pos == pos)
                    .or_else(|| neighbours.get_mut(pos))
                else {
                    self.inner.fail_population();
                    return;
                };
                if added
                    .values()
                    .any(|tile| block_kind(&chunk.chunk, tile.pos) != tile.kind)
                {
                    self.inner.fail_population();
                    return;
                }
                chunk
                    .block_entities
                    .retain(|old| !added.contains_key(&old.pos));
                chunk.block_entities.extend(added.into_values());
                chunk.note_plugin_blocks();
            }
            // Finished neighbours take no marks, as Vanilla's `ImposterProtoChunk`.
            for pos in marks {
                if let Some(chunk) = group
                    .iter_mut()
                    .find(|t| t.pos == pos.chunk())
                    .or_else(|| neighbours.get_mut(pos.chunk()))
                    && chunk.status < ChunkStatus::Full
                {
                    chunk.post_processing.push(pos);
                }
            }
            spare::give(blocks);
        }
    }

    /// The terrain step: the built-in parts with the plugin's after each, or the plugin's
    /// alone.
    fn terrain_step(&self, targets: &mut [ProtoChunk], neighbours: &mut Neighbours<'_>) {
        let (built_in_steps, plugin_steps) = (self.built_in_steps(), self.plugin_steps());
        let plugin: Vec<u32> = TERRAIN_PLUGIN
            .into_iter()
            .filter(|s| plugin_steps & s != 0)
            .collect();
        // The structure boxes of each target, for the plugin's parts.
        let structures: Vec<Vec<abi::BlockBox>> = if plugin.is_empty() {
            Vec::new()
        } else {
            targets
                .iter()
                .map(|t| self.structure_boxes(t.pos, 0, targets, neighbours))
                .collect()
        };
        let Some(built_in) = self.built_in_for(TERRAIN_BUILT_IN) else {
            // Vanilla normally upscales the biome cells at the start of terrain.
            // A plugin may replace all terrain steps or leave the world empty.
            upscale_plugin_biomes(targets, neighbours, self.world.seed);
            if !plugin.is_empty() {
                self.terrain(targets, &plugin, &structures);
            }
            return;
        };
        let parts = TerrainSteps {
            noise: built_in_steps & gen_step::NOISE != 0,
            surface: built_in_steps & gen_step::SURFACE != 0,
            carvers: built_in_steps & gen_step::CAVES != 0,
        };
        let after = |part: TerrainStep| -> Vec<u32> {
            let ids: &[u32] = match part {
                TerrainStep::Noise => &[gen_step::NOISE],
                TerrainStep::Surface => &[gen_step::SURFACE, gen_step::BEDROCK],
                TerrainStep::Carvers => &[gen_step::CAVES],
            };
            ids.iter().copied().filter(|s| plugin.contains(s)).collect()
        };
        let parts_after = [
            after(TerrainStep::Noise),
            after(TerrainStep::Surface),
            after(TerrainStep::Carvers),
        ];
        let positions: Vec<ChunkPos> = targets.iter().map(|t| t.pos).collect();
        built_in.generate_terrain_steps(targets, neighbours, parts, &mut |part, chunk| {
            let ids = &parts_after[part as usize];
            if !ids.is_empty() {
                let boxes = positions
                    .iter()
                    .position(|&p| p == chunk.pos())
                    .and_then(|i| structures.get(i))
                    .map_or(&[][..], Vec::as_slice);
                self.terrain_hook(chunk, ids, boxes);
            }
        });
    }
}

/// Materialize noise biomes before the standalone plugin path reads the block sections.
fn upscale_plugin_biomes(targets: &mut [ProtoChunk], neighbours: &Neighbours<'_>, seed: i64) {
    use hybrid_chunk::biome_zoom;
    let mut zoom_seed = None;
    for target in targets {
        if target.noise_biomes.is_some() {
            let seed = *zoom_seed.get_or_insert_with(|| biome_zoom::obfuscate_seed(seed));
            biome_zoom::retrogen(target, seed, |pos| neighbours.get(pos));
        }
    }
}

impl ChunkGenerator for PluginGenerator {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        match &self.built_in {
            Some(built_in) => built_in.new_chunk(pos),
            None => ProtoChunk::empty(pos, &self.world),
        }
    }

    fn generate(
        &self,
        status: ChunkStatus,
        targets: &mut [ProtoChunk],
        neighbours: &mut Neighbours<'_>,
    ) {
        if targets.is_empty() {
            return;
        }
        match status {
            ChunkStatus::StructureStarts | ChunkStatus::StructureReferences => {
                if let Some(built_in) = self.built_in_for(gen_step::STRUCTURES) {
                    built_in.generate(status, targets, neighbours);
                }
            }
            ChunkStatus::Biomes => {
                if let Some(built_in) = self.built_in_for(gen_step::BIOMES) {
                    built_in.generate(status, targets, neighbours);
                }
                if self.plugin_steps() & gen_step::BIOMES != 0 {
                    self.biomes(targets);
                }
            }
            ChunkStatus::Terrain => self.terrain_step(targets, neighbours),
            ChunkStatus::Features => {
                if let Some(steps) = feature_steps(self.built_in_steps())
                    && let Some(built_in) = &self.built_in
                {
                    built_in.generate_features_steps(targets, neighbours, steps);
                }
                if self.plugin_steps() & gen_step::POPULATE != 0 {
                    self.populate(targets, neighbours);
                }
            }
            _ => {}
        }
    }

    fn prepare(&self) {
        if let Some(built_in) = self.built_in_for(gen_step::STRUCTURES) {
            built_in.prepare();
        }
    }

    fn stop(&self) {
        if let Some(built_in) = &self.built_in {
            built_in.stop();
        }
    }

    fn release_memory(&self) {
        if let Some(built_in) = &self.built_in {
            built_in.release_memory();
        }
    }

    fn trim_idle(&self) {
        if let Some(built_in) = &self.built_in {
            built_in.trim_idle();
        }
    }

    fn jobs_in_flight(&self) -> (usize, usize) {
        self.built_in
            .as_ref()
            .map_or((0, 0), |built_in| built_in.jobs_in_flight())
    }

    fn spawns_original_mobs(&self) -> bool {
        self.built_in_for(gen_step::MOBS)
            .is_some_and(|g| g.spawns_original_mobs())
    }

    fn runs_plugin_code(&self) -> bool {
        true
    }

    fn spawn_origin(&self) -> Option<BlockPos> {
        self.inner
            .spawn()
            .map(|pos| BlockPos::new(pos.x, pos.y, pos.z))
    }

    fn failed(&self) -> bool {
        self.inner.failed() || self.built_in.as_ref().is_some_and(|g| g.failed())
    }

    fn set_structure_hook(&self, hook: Arc<dyn hybrid_chunk::slots::StructureHook>) {
        if let Some(built_in) = &self.built_in {
            built_in.set_structure_hook(hook);
        }
    }

    fn structure_pieces(
        &self,
        center: ChunkPos,
        radius: u32,
        targets: &[ProtoChunk],
        neighbours: &Neighbours<'_>,
        out: &mut Vec<(BlockPos, BlockPos)>,
    ) {
        if let Some(built_in) = &self.built_in {
            built_in.structure_pieces(center, radius, targets, neighbours, out);
        }
    }
}

/// The plugin's biomes for the built-in parts of its world ([`PluginGenerator::share_biomes`]);
/// weak, as the world's terrain generator (`/locate`) may outlive the plugin's instance.
struct PluginBiomes(std::sync::Weak<PluginGenerator>);

impl std::fmt::Debug for PluginBiomes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PluginBiomes")
    }
}

impl hybrid_chunk::slots::CustomBiomes for PluginBiomes {
    fn biomes(&self, quarts: &[[i32; 3]], out: &mut [u16]) {
        match self.0.upgrade() {
            Some(generator) => generator.cell_biomes(quarts, out),
            None => out.fill(0),
        }
    }
}

/// A plugin density function as the built-in generator samples it.
#[derive(Debug)]
struct DensityFromPlugin(hybrid_plugin_host::PluginDensity);

impl DensitySource for DensityFromPlugin {
    fn sample(&self, min: [i32; 3], step: [i32; 3], count: [i32; 3], out: &mut [f32]) {
        let count = count.map(|c| u32::try_from(c).unwrap_or(0));
        let grid = abi::slots::DensityGrid {
            size: abi::size_of::<abi::slots::DensityGrid>(),
            min_x: min[0],
            min_y: min[1],
            min_z: min[2],
            step_x: step[0],
            step_y: step[1],
            step_z: step[2],
            count_x: count[0],
            count_y: count[1],
            count_z: count[2],
        };
        if !self.0.sample(&grid, out) {
            // The generator failed and its step is dropped: values within the bounds keep
            // the rest of the step well-defined until then.
            out.fill(self.0.bounds().0);
        }
    }

    fn failed(&self) -> bool {
        self.0.failed()
    }
}

/// The per-chunk factors of a plugin generator's feature rules.
#[derive(Debug)]
struct FeatureFactorsFromPlugin(Arc<GeneratorInstance>);

impl FeatureFactors for FeatureFactorsFromPlugin {
    fn factors(&self, chunk: ChunkPos, out: &mut [f32]) {
        // A failed generator drops its step: the factors left in `out` are never used.
        let _ = self.0.feature_factors(chunk.x, chunk.z, out);
    }
}

/// [`missing_generator`].
struct MissingGenerator {
    /// Clears the failure when the world is gone.
    _failure: MissingGeneratorGuard,
    world: WorldInfo,
}

impl std::fmt::Debug for MissingGenerator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MissingGenerator")
            .field("world", &self.world.dimension)
            .finish_non_exhaustive()
    }
}

impl ChunkGenerator for MissingGenerator {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        ProtoChunk::empty(pos, &self.world)
    }

    fn generate(&self, _: ChunkStatus, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}

    fn plugins_write_blocks(&self) -> bool {
        true
    }

    fn failed(&self) -> bool {
        true
    }
}

/// The geometry of a [`GenChunk`]'s arrays: `w` block columns per side (`2 * radius + 1`
/// chunks), the world's height.
#[derive(Clone, Copy, Debug)]
struct Area {
    radius: u32,
    w: usize,
    min_y: i32,
    height: usize,
    default_biome: u16,
}

impl Area {
    fn new(radius: u32, world: &WorldInfo) -> Self {
        Area {
            radius,
            w: 16 * (2 * radius as usize + 1),
            min_y: world.min_y,
            height: world.height as usize,
            default_biome: world.default_biome,
        }
    }

    fn blocks_len(&self) -> usize {
        self.w * self.w * self.height
    }

    fn biomes_len(&self) -> usize {
        (self.w / 4) * (self.w / 4) * (self.height / 4)
    }

    /// The chunks of the area around `center`: offset in chunks from its lowest corner, and
    /// position.
    #[allow(
        clippy::cast_possible_wrap,
        reason = "the area is a few chunks wide (the radius of a generation step)"
    )]
    fn chunks(&self, center: ChunkPos) -> impl Iterator<Item = (usize, usize, ChunkPos)> {
        let side = 2 * self.radius as usize + 1;
        let r = self.radius as i32;
        (0..side * side).map(move |i| {
            let (ox, oz) = (i % side, i / side);
            (
                ox,
                oz,
                ChunkPos::new(center.x - r + ox as i32, center.z - r + oz as i32),
            )
        })
    }

    /// The record of the chunk at `pos` over the arrays.
    fn record(&self, pos: ChunkPos, blocks: Option<&mut Vec<u32>>, biomes: &mut [u32]) -> GenChunk {
        let (ptr, len) = blocks.map_or((std::ptr::null_mut(), 0), |b| (b.as_mut_ptr(), b.len()));
        GenChunk {
            size: abi::size_of::<GenChunk>(),
            x: pos.x,
            z: pos.z,
            radius: self.radius,
            min_y: self.min_y,
            height: self.height as u32,
            blocks: ItemsMut { ptr, len },
            biomes: ItemsMut {
                ptr: biomes.as_mut_ptr(),
                len: biomes.len(),
            },
            structures: abi::Items::EMPTY,
        }
    }

    /// Index of a block of the chunk at offset `ox`, `oz` (local `x`, `z`, section-relative `y`
    /// of section `s`).
    fn block_index(&self, ox: usize, oz: usize, s: usize, x: usize, y: usize, z: usize) -> usize {
        ((s * 16 + y) * self.w + oz * 16 + z) * self.w + ox * 16 + x
    }

    fn biome_index(&self, ox: usize, oz: usize, s: usize, x: usize, y: usize, z: usize) -> usize {
        let side = self.w / 4;
        ((s * 4 + y) * side + oz * 4 + z) * side + ox * 4 + x
    }

    /// The noise biomes of a chunk at its biomes step (Vanilla's 4³ cells; the default biome
    /// without them).
    fn read_noise(&self, chunk: &ProtoChunk, biomes: &mut [u32]) {
        let Some(noise) = chunk.noise_biomes.as_deref() else {
            biomes.fill(u32::from(self.default_biome));
            return;
        };
        for (s, cells) in noise.iter().enumerate().take(self.height / 16) {
            for i in 0u32..64 {
                let (x, z, y) = (i & 3, (i >> 2) & 3, i >> 4);
                let index = self.biome_index(0, 0, s, x as usize, y as usize, z as usize);
                biomes[index] = u32::from(cells.get_at(x, y, z));
            }
        }
    }

    /// Writes the valid entries back into the chunk's noise biomes.
    fn write_noise(&self, chunk: &mut ProtoChunk, biomes: &[u32], biome_count: usize) {
        let sections = chunk.chunk.section_count().min(self.height / 16);
        let mut noise: Vec<PalettedContainer<Biomes>> = chunk.noise_biomes.as_deref().map_or_else(
            || vec![PalettedContainer::new(self.default_biome); sections],
            <[_]>::to_vec,
        );
        for (s, cells) in noise.iter_mut().enumerate().take(sections) {
            for i in 0u32..64 {
                let (x, z, y) = (i & 3, (i >> 2) & 3, i >> 4);
                let index = self.biome_index(0, 0, s, x as usize, y as usize, z as usize);
                if let Some(id) = valid_biome(biomes[index], biome_count) {
                    cells.set_at(x, y, z, id);
                }
            }
        }
        chunk.noise_biomes = Some(noise.into());
    }

    /// Visits the contiguous X rows of a section in the wider population buffer.
    /// Unpack a mixed palette once, and reuse one row for a uniform section.
    fn block_rows(
        &self,
        ox: usize,
        oz: usize,
        s: usize,
        section: SectionBlocks<'_>,
        mut visit: impl FnMut(usize, [u32; 16]) -> bool,
    ) -> bool {
        let start = self.block_index(ox, oz, s, 0, 0, 0);
        let offset = |row: usize| start + ((row >> 4) * self.w + (row & 15)) * self.w;
        if let Some(state) = section.single() {
            let row = [u32::from(state); 16];
            return (0..256).all(|i| visit(offset(i), row));
        }
        let mut states = [0; 4096];
        section.copy_to(&mut states);
        states
            .as_chunks::<16>()
            .0
            .iter()
            .enumerate()
            .all(|(i, row)| visit(offset(i), row.map(u32::from)))
    }

    /// Copies the chunk at offset `ox`, `oz` into the arrays; returns the number of sections
    /// it has there.
    fn read(
        &self,
        chunk: &Chunk,
        ox: usize,
        oz: usize,
        blocks: Option<&mut [u32]>,
        biomes: &mut [u32],
    ) -> usize {
        // While the chunk is generated its blocks are dense: the sections hold only the biomes.
        let sections = &chunk.biome_sections()[..chunk.section_count().min(self.height / 16)];
        if let Some(blocks) = blocks {
            for s in 0..sections.len() {
                self.block_rows(ox, oz, s, chunk.section_blocks(s), |start, row| {
                    blocks[start..start + 16].copy_from_slice(&row);
                    true
                });
            }
        }
        for (s, section) in sections.iter().enumerate() {
            for y in 0..4 {
                for z in 0..4 {
                    for x in 0..4 {
                        // A cell's biome: its first block's (biomes are kept per block).
                        biomes[self.biome_index(ox, oz, s, x, y, z)] = u32::from(section.biome(
                            (x as u32) << 2,
                            (y as u32) << 2,
                            (z as u32) << 2,
                        ));
                    }
                }
            }
        }
        sections.len()
    }

    /// Fills the blocks of the chunk at offset `ox`, `oz` from section `from` up with `state`.
    fn fill_blocks(&self, ox: usize, oz: usize, from: usize, state: u32, blocks: &mut [u32]) {
        for s in from..self.height / 16 {
            for row in 0..256 {
                let start = self.block_index(ox, oz, s, 0, row >> 4, row & 15);
                blocks[start..start + 16].fill(state);
            }
        }
    }

    /// Whether the blocks of section `s` of the chunk at offset `ox`, `oz` differ from the
    /// chunk's (in valid entries).
    fn section_differs(
        &self,
        chunk: &Chunk,
        ox: usize,
        oz: usize,
        s: usize,
        blocks: &[u32],
    ) -> bool {
        !self.block_rows(ox, oz, s, chunk.section_blocks(s), |start, row| {
            let new = &blocks[start..start + 16];
            new == row
                || new
                    .iter()
                    .zip(row)
                    .all(|(&state, old)| state == old || valid_state(state).is_none())
        })
    }

    /// Whether the arrays differ from the chunk at offset `ox`, `oz` (in valid entries).
    fn differs(
        &self,
        chunk: &Chunk,
        ox: usize,
        oz: usize,
        blocks: &[u32],
        biomes: &[u32],
        biome_count: usize,
    ) -> bool {
        let sections = &chunk.biome_sections()[..chunk.section_count().min(self.height / 16)];
        for (s, section) in sections.iter().enumerate() {
            if self.section_differs(chunk, ox, oz, s, blocks) {
                return true;
            }
            for y in 0..4 {
                for z in 0..4 {
                    for x in 0..4 {
                        let biome = biomes[self.biome_index(ox, oz, s, x, y, z)];
                        let cell = section.biome((x as u32) << 2, (y as u32) << 2, (z as u32) << 2);
                        if valid_biome(biome, biome_count).is_some_and(|id| id != cell) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Writes the arrays into the chunk at offset `ox`, `oz`: changed valid entries, blocks
    /// equal to `skip` left alone. Whether a block changed.
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn write(
        &self,
        chunk: &mut Chunk,
        ox: usize,
        oz: usize,
        blocks: Option<&[u32]>,
        biomes: &[u32],
        skip: Option<u32>,
        biome_count: usize,
    ) -> bool {
        let count = chunk.section_count().min(self.height / 16);
        for s in 0..count {
            for y in 0..4 {
                for z in 0..4 {
                    for x in 0..4 {
                        let Some(id) =
                            valid_biome(biomes[self.biome_index(ox, oz, s, x, y, z)], biome_count)
                        else {
                            continue;
                        };
                        // A cell sets its 4³ blocks.
                        let (x, y, z) = ((x as u32) << 2, (y as u32) << 2, (z as u32) << 2);
                        if chunk.biome_sections()[s].biome(x, y, z) != id {
                            let blocks = chunk.biomes_mut(s);
                            for (dx, dy, dz) in (0..64u32).map(|j| (j & 3, j >> 4, (j >> 2) & 3)) {
                                blocks.set_at(x | dx, y | dy, z | dz, id);
                            }
                        }
                    }
                }
            }
        }
        let Some(blocks) = blocks else {
            return false;
        };
        // A section at a time, the heightmaps once: as `set_block` on each block in this order.
        let mut any = false;
        for s in 0..count {
            if let Some(skip) = skip
                && self.radius == 0
                && blocks[s * 4096..(s + 1) * 4096]
                    .iter()
                    .all(|&state| state == skip)
            {
                continue;
            }
            // A populate area changes few sections: comparing rows is much cheaper than
            // writing each entry.
            if skip.is_none() && !self.section_differs(chunk, ox, oz, s, blocks) {
                continue;
            }
            any |= chunk.write_section_blocks(s, |entry| {
                let (x, z, y) = (entry & 15, (entry >> 4) & 15, entry >> 8);
                let state = blocks[self.block_index(ox, oz, s, x, y, z)];
                if Some(state) == skip {
                    return None;
                }
                valid_state(state)
            });
        }
        if any {
            chunk.prime_live_heightmaps();
        }
        any
    }
}

/// A plugin's block state id, if it names one.
fn valid_state(state: u32) -> Option<u16> {
    u16::try_from(state)
        .ok()
        .filter(|&id| BlockState(id).is_valid())
}

/// A plugin's biome id, if the world has it.
fn valid_biome(biome: u32, count: usize) -> Option<u16> {
    u16::try_from(biome)
        .ok()
        .filter(|&id| usize::from(id) < count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_nbt::Compound;

    #[test]
    fn standalone_terrain_reads_provider_biomes_instead_of_world_default() {
        use hybrid_data::block::ids;
        hybrid_chunk::facts::install_vanilla(&[], &[], 2);
        let world = WorldInfo {
            dimension: String::new(),
            dir: std::path::PathBuf::new(),
            min_y: -16,
            height: 32,
            seed: 914,
            has_sky_light: false,
            biomes: Arc::from(["minecraft:plains".to_owned(), "minecraft:desert".to_owned()]),
            default_biome: 0,
            air: ids::AIR.default_state().0,
        };
        let mut chunk = ProtoChunk::empty(ChunkPos::new(-1, 0), &world);
        let area = Area::new(0, &world);
        let desert = vec![1; area.biomes_len()];
        area.write_noise(&mut chunk, &desert, world.biomes.len());
        let mut cells = vec![0; area.biomes_len()];
        area.read(&chunk.chunk, 0, 0, None, &mut cells);
        assert_ne!(cells, desert);
        upscale_plugin_biomes(
            std::slice::from_mut(&mut chunk),
            &Neighbours::new(&mut []),
            world.seed,
        );
        area.read(&chunk.chunk, 0, 0, None, &mut cells);
        assert_eq!(cells, desert);
        assert_eq!(chunk.chunk.biome_sections()[1].biome(15, 15, 15), 1);
        assert!(chunk.noise_biomes.is_some());
    }

    #[test]
    fn populate_calls_take_targets_whose_areas_do_not_overlap() {
        let mut targets: Vec<ChunkPos> = (0..6)
            .flat_map(|z| (0..6).map(move |x| ChunkPos::new(x, z)))
            .collect();
        let sizes = arrange_apart(&mut targets, |&p| p);
        assert_eq!(sizes.iter().sum::<usize>(), 36);
        assert!(sizes.iter().all(|&n| (1..=POPULATE_BATCH).contains(&n)));
        let runs = runs_mut(&mut targets, &sizes);
        let lens: Vec<usize> = runs.iter().map(|run| run.len()).collect();
        assert_eq!(lens, sizes);
        for run in runs {
            for (i, a) in run.iter().enumerate() {
                for b in &run[i + 1..] {
                    assert!((a.x - b.x).abs().max((a.z - b.z).abs()) >= 3, "{a:?} {b:?}");
                }
            }
        }
        targets.sort_unstable();
        targets.dedup();
        assert_eq!(targets.len(), 36);
    }

    #[test]
    fn population_rows_preserve_neighbours_and_ignore_invalid_states() {
        use hybrid_data::block::ids;
        hybrid_chunk::facts::install_vanilla(&[], &[], 1);
        let area = Area {
            radius: 1,
            w: 48,
            min_y: -16,
            height: 32,
            default_biome: 0,
        };
        let air = ids::AIR.default_state().0;
        let chest = ids::CHEST.default_state().0;
        let paletted = Chunk::new(-16, 32, 0, air);
        // A chunk being generated keeps its blocks dense until it is full.
        let dense = hybrid_chunk::DensePool::new(1)
            .from_columns(&vec![air; 256 * 32], 32, |_| true)
            .expect("dense blocks");
        let dense = Chunk::from_dense(
            -1,
            paletted.biome_sections().to_vec(),
            dense,
            hybrid_chunk::ChunkLight::new(2),
            Default::default(),
        );
        for mut chunk in [paletted, dense] {
            chunk.set_block(15, 2, 7, chest);
            let mut blocks = vec![u32::MAX; area.blocks_len()];
            let mut biomes = vec![u32::MAX; area.biomes_len()];
            area.read(&chunk, 2, 1, Some(&mut blocks), &mut biomes);
            let at = (18 * 48 + 23) * 48 + 47;
            assert_eq!(blocks[at], u32::from(chest));
            assert_eq!(blocks[at + 1], u32::MAX);
            assert_eq!(blocks[16 * 48 + 32], u32::from(air));
            assert!(!area.differs(&chunk, 2, 1, &blocks, &biomes, 2));
            blocks[at] = u32::MAX;
            assert!(!area.differs(&chunk, 2, 1, &blocks, &biomes, 2));
            blocks[at - 1] = u32::from(chest);
            assert!(area.differs(&chunk, 2, 1, &blocks, &biomes, 2));
            area.write(&mut chunk, 2, 1, Some(&blocks), &biomes, None, 2);
            assert_eq!(chunk.block(15, 2, 7), Some(chest));
            assert_eq!(chunk.block(14, 2, 7), Some(chest));
            assert!(!area.differs(&chunk, 2, 1, &blocks, &biomes, 2));
            biomes[4 * 12 + 8] = 1;
            assert!(area.differs(&chunk, 2, 1, &blocks, &biomes, 2));
            area.write(&mut chunk, 2, 1, Some(&blocks), &biomes, None, 2);
            assert!(!area.differs(&chunk, 2, 1, &blocks, &biomes, 2));
        }
    }

    #[test]
    fn population_reads_only_matching_owned_block_entities() {
        use hybrid_data::block::ids;
        hybrid_chunk::facts::install_vanilla(&[], &[], 1);
        let world = WorldInfo {
            dimension: String::new(),
            dir: std::path::PathBuf::new(),
            min_y: -16,
            height: 16,
            seed: 0,
            has_sky_light: false,
            biomes: Arc::from([]),
            default_biome: 0,
            air: ids::AIR.default_state().0,
        };
        let mut chunk = ProtoChunk::empty(ChunkPos::new(-1, 0), &world);
        let chest = ids::CHEST.default_state();
        chunk.chunk.set_block(0, -16, 15, chest.0);
        let mut bytes = Vec::new();
        assert!(
            hybrid_nbt::write::write_network_compound(
                &Compound::new().with("CustomName", "Box"),
                &mut bytes
            )
            .is_ok()
        );
        let tile = hybrid_chunk::slots::BlockEntityData {
            pos: BlockPos::new(-16, -16, 15),
            kind: Some(chest.block().info().block_entity),
            nbt: bytes.into(),
        };
        for pos in [
            tile.pos,
            BlockPos::new(0, -16, 15),
            BlockPos::new(-16, -17, 15),
            BlockPos::new(-16, -16, 14),
        ] {
            chunk
                .block_entities
                .push(hybrid_chunk::slots::BlockEntityData {
                    pos,
                    ..tile.clone()
                });
        }
        let mut views = Vec::new();
        existing_tiles(&chunk, 2, &mut views);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].area, 2);
        assert_eq!(views[0].pos.x, -16);
        assert_eq!(views[0].nbt.ptr, tile.nbt.as_ptr());
        assert_eq!(views[0].nbt.len, tile.nbt.len());
    }

    #[test]
    fn block_records_stay_in_their_own_population_area() {
        let area = Area {
            radius: 1,
            w: 48,
            min_y: -64,
            height: 384,
            default_biome: 0,
        };
        let records = [
            area.record(ChunkPos::new(0, 0), None, &mut []),
            area.record(ChunkPos::new(2, 0), None, &mut []),
        ];
        let valid = |x, y| {
            let mut data = Compound::new().with("cx", 0).with("cz", 0).with(
                "block_entity",
                Compound::new()
                    .with("id", "minecraft:chest")
                    .with("x", x)
                    .with("y", y)
                    .with("z", 0),
            );
            population_block(&mut data, &records).is_some()
        };
        assert!(valid(-16, -64) && valid(31, 319));
        assert!(!valid(32, 0) && !valid(-17, 0) && !valid(0, 320) && !valid(0, -65));
    }

    #[test]
    fn structure_pieces_come_only_with_the_decorations() {
        assert!(feature_steps(gen_step::STRUCTURES | gen_step::BIOMES).is_none());
        assert!(feature_steps(0).is_none());
        let only_features = feature_steps(gen_step::DECORATIONS).unwrap_or(FeatureSteps::ALL);
        assert!(only_features.features && !only_features.structures);
        let both = feature_steps(gen_step::DECORATIONS | gen_step::STRUCTURES)
            .unwrap_or(FeatureSteps::ALL);
        assert!(both.features && both.structures);
    }
}
