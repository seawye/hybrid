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

use hybrid_abi::slots::{GenBlockEntity, GenChunk, gen_step};
use hybrid_abi::{self as abi, ItemsMut};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::chunk::Chunk;
use hybrid_chunk::slots::{
    ChunkGenerator, ChunkGeneratorProvider, ChunkStatus, FeatureSteps, Neighbours, ProtoChunk,
    TerrainChunk, TerrainStep, TerrainSteps, WorldInfo,
};
use hybrid_chunk::{Biomes, PalettedContainer};
use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_plugin_host::{
    GeneratorInstance, GeneratorProvider, GeneratorWorld, MissingGeneratorGuard, PluginHost,
};

/// The record of a world for a plugin generator.
pub fn generator_world<'a>(world: &'a WorldInfo, name: &'a str, id: &'a str) -> GeneratorWorld<'a> {
    GeneratorWorld {
        dimension: &world.dimension,
        min_y: world.min_y,
        height: world.height,
        seed: world.seed,
        biomes: &world.biomes,
        name,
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

/// The generator of the world `name` with the id `id` (`plugin:<generator>:<id>`) of a named
/// generator; `built_in` runs the built-in steps the plugin asks for ([`gen_step`]). An error
/// when the plugin fails or has no generator for the world: the world must not start then.
pub fn create_named(
    named: &GeneratorProvider,
    world: &WorldInfo,
    name: &str,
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
    PluginGenerator::create(instance, world, built_in)
}

impl ChunkGeneratorProvider for PluginGeneratorProvider {
    fn create(&self, world: &WorldInfo) -> Result<Arc<dyn ChunkGenerator>, String> {
        let Some(instance) = self.generator.create(&generator_world(world, "", ""))? else {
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
        PluginGenerator::create(instance, world, &*self.fallback)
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
    inner: GeneratorInstance,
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
    /// instance has built-in parts.
    fn create(
        inner: GeneratorInstance,
        world: &WorldInfo,
        built_in: &dyn ChunkGeneratorProvider,
    ) -> Result<Arc<dyn ChunkGenerator>, String> {
        let mut generator = PluginGenerator {
            inner,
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
            generator.built_in = Some(built_in.create(world)?);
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

    /// Calls the plugin's `run_step` on `records`; `false` when it fails or failed before.
    fn run(&self, step: u32, records: &[GenChunk]) -> bool {
        self.inner.run(step, records)
    }

    /// The plugin's terrain without built-in terrain parts: each of `steps` in order, on blocks
    /// pre-filled with air; blocks and biomes are written back.
    fn terrain(&self, targets: &mut [ProtoChunk], steps: &[u32]) {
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
            .map(|(t, (b, q))| area.record(t.pos, Some(b), q))
            .collect();
        for &step in steps {
            if !self.run(step, &records) {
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
    }

    /// The plugin's parts `steps` of one chunk inside the built-in terrain step: its blocks are
    /// copied out and the changed ones written back; biomes are read only.
    fn terrain_hook(&self, chunk: &mut dyn TerrainChunk, steps: &[u32]) {
        let area = Area::new(0, &self.world);
        let mut blocks = vec![0; area.blocks_len()];
        let mut biomes = vec![0; area.biomes_len()];
        chunk.read_blocks(&mut blocks);
        chunk.read_biomes(&mut biomes);
        let records = [area.record(chunk.pos(), Some(&mut blocks), &mut biomes)];
        for &step in steps {
            if !self.run(step, &records) {
                return;
            }
        }
        chunk.write_blocks(&blocks);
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
        if !self.run(gen_step::BIOMES, &records) {
            return;
        }
        drop(records);
        for (t, q) in targets.iter_mut().zip(&biomes) {
            area.write_noise(t, q, self.world.biomes.len());
        }
    }

    /// The plugin's populators on the 3×3 area of each target, a few targets per call; the
    /// chunks of the area that changed take the changes (nothing outside the area is kept).
    fn populate(&self, targets: &mut [ProtoChunk], neighbours: &mut Neighbours<'_>) {
        let area = Area::new(1, &self.world);
        let air = u32::from(self.world.air);
        let count = self.world.biomes.len();
        for group in targets.chunks_mut(POPULATE_BATCH) {
            let mut blocks: Vec<Vec<u32>> = Vec::with_capacity(group.len());
            let mut biomes: Vec<Vec<u32>> = Vec::with_capacity(group.len());
            let mut existing = Vec::new();
            for (index, t) in (0_u32..).zip(group.iter()) {
                let mut b = vec![air; area.blocks_len()];
                let mut q = vec![u32::from(self.world.default_biome); area.biomes_len()];
                for (ox, oz, pos) in area.chunks(t.pos) {
                    let chunk = if pos == t.pos {
                        Some(t)
                    } else {
                        neighbours.get(pos)
                    };
                    if let Some(chunk) = chunk {
                        area.read(&chunk.chunk, ox, oz, Some(&mut b), &mut q);
                        if self.inner.reads_population_blocks() {
                            existing_tiles(chunk, index, &mut existing);
                        }
                    }
                }
                blocks.push(b);
                biomes.push(q);
            }
            let records: Vec<GenChunk> = group
                .iter()
                .zip(blocks.iter_mut().zip(biomes.iter_mut()))
                .map(|(t, (b, q))| area.record(t.pos, Some(b), q))
                .collect();
            let mut entities = std::collections::BTreeMap::<ChunkPos, Vec<Tag>>::new();
            let mut tiles = std::collections::BTreeMap::<ChunkPos, TileChanges>::new();
            if !self.inner.populate(&records, &existing, |bytes| {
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
            }) {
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
                        area.write(&mut t.chunk, ox, oz, Some(b), q, None, count);
                        if self.inner.population_blocks() {
                            prune_tiles(t);
                        }
                    } else if neighbours
                        .get(pos)
                        .is_some_and(|n| area.differs(&n.chunk, ox, oz, b, q, count))
                        && let Some(n) = neighbours.get_mut(pos)
                    {
                        area.write(&mut n.chunk, ox, oz, Some(b), q, None, count);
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
            }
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
        let Some(built_in) = self.built_in_for(TERRAIN_BUILT_IN) else {
            if !plugin.is_empty() {
                self.terrain(targets, &plugin);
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
        built_in.generate_terrain_steps(targets, neighbours, parts, &mut |part, chunk| {
            let ids = &parts_after[part as usize];
            if !ids.is_empty() {
                self.terrain_hook(chunk, ids);
            }
        });
    }
}

/// Only positions in the batch's writable area can receive generation entities.
fn population_entity(entity: Compound, records: &[GenChunk]) -> Option<(ChunkPos, Compound)> {
    entity.get("id")?.as_str()?;
    let at = hybrid_game::mob::nbt_vec3(entity.get("Pos"))?;
    if !at.x.is_finite() || !at.y.is_finite() || !at.z.is_finite() {
        return None;
    }
    let pos = hybrid_base::BlockPos::containing(at.x, at.y, at.z).chunk();
    records
        .iter()
        .any(|r| {
            pos.x.abs_diff(r.x) <= r.radius
                && pos.z.abs_diff(r.z) <= r.radius
                && (f64::from(r.min_y)..f64::from(r.min_y) + f64::from(r.height)).contains(&at.y)
        })
        .then_some((pos, entity))
}

fn population_block(
    record: &mut Compound,
    records: &[GenChunk],
) -> Option<(BlockPos, u16, Compound)> {
    let int = |c: &Compound, k: &str| match c.get(k) {
        Some(Tag::Int(n)) => Some(*n),
        _ => None,
    };
    let (cx, cz) = (int(record, "cx")?, int(record, "cz")?);
    let r = records.iter().find(|r| r.x == cx && r.z == cz)?;
    let Tag::Compound(data) = record.remove("block_entity")? else {
        return None;
    };
    let pos = BlockPos::new(int(&data, "x")?, int(&data, "y")?, int(&data, "z")?);
    let chunk = pos.chunk();
    if chunk.x.abs_diff(cx) > r.radius
        || chunk.z.abs_diff(cz) > r.radius
        || pos.y < r.min_y
        || pos.y.abs_diff(r.min_y) >= r.height
    {
        return None;
    }
    let kind = hybrid_data::registry::BLOCK_ENTITY_TYPE.id(data.get("id")?.as_str()?)?;
    Some((pos, kind, data))
}

fn block_kind(chunk: &Chunk, at: BlockPos) -> Option<u16> {
    chunk
        .block(
            (at.x & 15).cast_unsigned(),
            at.y,
            (at.z & 15).cast_unsigned(),
        )
        .map(|state| BlockState(state).block().info().block_entity)
        .filter(|&kind| kind != u16::MAX)
}

/// Borrow only from the same proto chunks that supplied the block array. No chunk
/// is mutated or cloned until the synchronous callback has consumed the records.
fn existing_tiles(chunk: &ProtoChunk, area: u32, out: &mut Vec<GenBlockEntity>) {
    for tile in &chunk.block_entities {
        let pos = tile.pos;
        if pos.chunk() != chunk.pos || block_kind(&chunk.chunk, pos) != tile.kind {
            continue;
        }
        let Some(kind) = tile
            .kind
            .and_then(|k| hybrid_data::registry::BLOCK_ENTITY_TYPE.name(k))
        else {
            continue;
        };
        out.push(GenBlockEntity {
            size: abi::size_of::<GenBlockEntity>(),
            area,
            pos: abi::BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z,
            },
            kind: abi::Str::new(kind),
            nbt: abi::Bytes::new(&tile.nbt),
        });
    }
}

fn prune_tiles(chunk: &mut ProtoChunk) {
    chunk
        .block_entities
        .retain(|tile| tile.kind.is_none() || block_kind(&chunk.chunk, tile.pos) == tile.kind);
}

type TileChanges = std::collections::BTreeMap<BlockPos, (u16, Compound)>;
type StoredTiles = std::collections::BTreeMap<BlockPos, hybrid_chunk::slots::BlockEntityData>;

/// A populator sees the block array, not the contents of containers made by features.
/// Keep unmentioned fields on the current block entity. Loot and explicit items are exclusive.
fn prepare_tiles(
    group: &[ProtoChunk],
    neighbours: &Neighbours<'_>,
    tiles: std::collections::BTreeMap<ChunkPos, TileChanges>,
    area: &Area,
    blocks: &[Vec<u32>],
) -> Option<Vec<(ChunkPos, StoredTiles)>> {
    let mut changes = Vec::new();
    for (pos, mut added) in tiles {
        let chunk = group
            .iter()
            .find(|c| c.pos == pos)
            .or_else(|| neighbours.get(pos))?;
        // Check the returned array before altering any chunk, including its stored entities.
        let (ox, oz, states) = group.iter().zip(blocks).find_map(|(center, states)| {
            area.chunks(center.pos)
                .find(|&(_, _, p)| p == pos)
                .map(|(x, z, _)| (x, z, states))
        })?;
        for (at, (kind, data)) in &added {
            let y = at.y.abs_diff(area.min_y) as usize;
            let index = area.block_index(
                ox,
                oz,
                y / 16,
                (at.x & 15).cast_unsigned() as usize,
                y % 16,
                (at.z & 15).cast_unsigned() as usize,
            );
            let block = BlockState(valid_state(*states.get(index)?)?).block();
            if block.info().block_entity != *kind
                || (data.get("Items").is_some()
                    && data.get("LootTable").and_then(Tag::as_str).is_some())
            {
                return None;
            }
        }
        for old in &chunk.block_entities {
            let Some((kind, patch)) = added.get_mut(&old.pos) else {
                continue;
            };
            if *kind != old.kind? || old.kind != block_kind(&chunk.chunk, old.pos) {
                continue;
            }
            let mut input = &*old.nbt;
            let mut budget = hybrid_nbt::Budget::network();
            let Tag::Compound(mut data) =
                hybrid_nbt::read::read_network(&mut input, &mut budget).ok()??
            else {
                return None;
            };
            if patch.get("Items").is_some() {
                data.remove("LootTable");
                data.remove("LootTableSeed");
            } else if patch.get("LootTable").and_then(Tag::as_str).is_some() {
                data.remove("Items");
            }
            data.merge(patch);
            *patch = data;
        }
        let mut stored = StoredTiles::new();
        for (at, (kind, data)) in added {
            let mut bytes = Vec::new();
            hybrid_nbt::write::write_network_compound(&data, &mut bytes).ok()?;
            stored.insert(
                at,
                hybrid_chunk::slots::BlockEntityData {
                    pos: at,
                    kind: Some(kind),
                    nbt: bytes.into(),
                },
            );
        }
        changes.push((pos, stored));
    }
    Some(changes)
}

/// Use the same stored list as terrain features. The world consumes it once on
/// promotion to a full chunk, including when a partial chunk was saved and reloaded.
fn append_entities(chunk: &mut ProtoChunk, added: Vec<Tag>) -> Option<()> {
    let mut tags = match &chunk.extra {
        Some(bytes) => {
            let Tag::Compound(tags) = hybrid_nbt::read::read_network(
                &mut &bytes[..],
                &mut hybrid_nbt::read::Budget::record(bytes.len()),
            )
            .ok()??
            else {
                return None;
            };
            tags
        }
        None => Compound::new(),
    };
    match tags.get_mut("entities") {
        Some(Tag::List(list)) => list.0.extend(added),
        None => tags.insert("entities", List(added)),
        Some(_) => return None,
    }
    let mut bytes = Vec::new();
    hybrid_nbt::write::write_network_compound(&tags, &mut bytes).ok()?;
    chunk.extra = Some(bytes.into());
    Some(())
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

    fn failed(&self) -> bool {
        self.inner.failed()
    }

    fn set_structure_hook(&self, hook: Arc<dyn hybrid_chunk::slots::StructureHook>) {
        if let Some(built_in) = &self.built_in {
            built_in.set_structure_hook(hook);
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

    /// Copies the chunk at offset `ox`, `oz` into the arrays.
    fn read(
        &self,
        chunk: &Chunk,
        ox: usize,
        oz: usize,
        blocks: Option<&mut [u32]>,
        biomes: &mut [u32],
    ) {
        let sections = &chunk.sections()[..chunk.sections().len().min(self.height / 16)];
        if let Some(blocks) = blocks {
            for (s, section) in sections.iter().enumerate() {
                for y in 0..16 {
                    for z in 0..16 {
                        for x in 0..16 {
                            blocks[self.block_index(ox, oz, s, x, y, z)] =
                                u32::from(section.block(x as u32, y as u32, z as u32));
                        }
                    }
                }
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
        let sections = &chunk.sections()[..chunk.sections().len().min(self.height / 16)];
        for (s, section) in sections.iter().enumerate() {
            for y in 0..16 {
                for z in 0..16 {
                    for x in 0..16 {
                        let state = blocks[self.block_index(ox, oz, s, x, y, z)];
                        if valid_state(state)
                            .is_some_and(|id| id != section.block(x as u32, y as u32, z as u32))
                        {
                            return true;
                        }
                    }
                }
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
    /// equal to `skip` left alone.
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
    ) {
        let count = chunk.sections().len().min(self.height / 16);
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
                        if chunk.sections()[s].biome(x, y, z) != id {
                            let blocks = chunk.section_mut(s).biomes_mut();
                            for (dx, dy, dz) in (0..64u32).map(|j| (j & 3, j >> 4, (j >> 2) & 3)) {
                                blocks.set_at(x | dx, y | dy, z | dz, id);
                            }
                        }
                    }
                }
            }
        }
        let Some(blocks) = blocks else {
            return;
        };
        // A section at a time, the heightmaps once: as `set_block` on each block in this order.
        let mut any = false;
        for s in 0..count {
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
