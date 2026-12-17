//! Compares Hybrid's generation of an area with a world a Vanilla server generated from the
//! same seed (ignored by default; it needs that world).
//!
//! `HYBRID_COMPARE_WORLD=<world>/dimensions/minecraft/overworld` (the folder with `region/`),
//! `HYBRID_COMPARE_SEED=<seed>`, `HYBRID_COMPARE_AREA=x0,z0,x1,z1` (chunk coordinates,
//! inclusive; every chunk of the area and one ring around it must be full in the Vanilla world),
//! `HYBRID_COMPARE_DIMENSION=overworld|the_nether|the_end` (default overworld; the folder must
//! be that dimension's), `HYBRID_COMPARE_AGREE=<the same dimension of further Vanilla worlds,
//! a PATH-like list>` (compare only blocks where all Vanilla worlds agree: Vanilla decorates
//! neighbouring chunks in a run-dependent order, so overlapping features differ from run to run),
//! `HYBRID_COMPARE_ORDERS=<n>` (default 64: Hybrid decorates the area in n chunk orders and
//! compares only blocks no order changes; a differing block within two blocks of one counts as
//! changed with it),
//! `HYBRID_COMPARE_VERBOSE=<n>` (print the first n differing blocks of each chunk).
//! Fails if any compared block differs (`scripts/reference-worlds.sh` makes the worlds).
//! The compared chunks are post-processed like chunks that become ticking (shape updates of the
//! marked blocks; fluid ticks are not run, so blocks next to marked fluids that differ by fluid
//! are not compared).
//! Structures are generated unless `HYBRID_COMPARE_STRUCTURES=0`; then chunks within one
//! chunk of a structure start or reference in the Vanilla world are skipped. Run with
//! `cargo test --release -p hybrid-worldgen --test vanilla_world_compare -- --ignored --nocapture`.
#![allow(
    clippy::cast_precision_loss,
    reason = "test data: golden counts, indices and hashes fit the target types"
)]

mod common;

use hybrid_base::jcast;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_block::BlockLevel;
use hybrid_chunk::slots::{self, ChunkGenerator, ChunkStatus, Neighbours, WorldInfo};
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_nbt::{Budget, Tag};
use hybrid_storage::region::RegionFile;
use hybrid_storage::{AnvilCodec, Compression};
use hybrid_worldgen::{DimensionSpec, TerrainGenerator, VanillaChunkGenerator};

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Whether the stored Vanilla chunk has structure starts or references.
fn has_structures(dir: &std::path::Path, pos: ChunkPos) -> bool {
    let (rx, rz) = pos.region();
    let path = dir.join(format!("region/r.{rx}.{rz}.mca"));
    let Ok(Some(mut region)) = RegionFile::open(&path, false) else {
        return false;
    };
    let Ok(Some((compression, data))) = region.read(pos) else {
        return false;
    };
    let bytes = compression.decompress(&data).expect("decompress");
    let root =
        hybrid_nbt::read::read_named(&mut bytes.as_slice(), &mut Budget::file()).expect("nbt");
    let Some(structures) = root.get("structures").and_then(Tag::as_compound) else {
        return false;
    };
    ["starts", "References"].iter().any(|key| {
        structures
            .get(key)
            .and_then(Tag::as_compound)
            .is_some_and(|c| !c.is_empty())
    })
}

/// The generated chunks as a level for shape updates.
#[derive(Clone, Copy)]
struct Grid<'a> {
    chunks: &'a [Arc<slots::ProtoChunk>],
    index: &'a dyn Fn(ChunkPos) -> usize,
}

impl BlockLevel for Grid<'_> {
    fn block(&self, pos: BlockPos) -> BlockState {
        let chunk = &self.chunks[(self.index)(ChunkPos::new(pos.x >> 4, pos.z >> 4))];
        chunk
            .chunk
            .block(
                (pos.x & 15).cast_unsigned(),
                pos.y,
                (pos.z & 15).cast_unsigned(),
            )
            .map_or(BlockState::AIR, BlockState)
    }

    fn raw_brightness(&self, _pos: BlockPos) -> i32 {
        0
    }

    fn random_int(&mut self, _bound: i32) -> i32 {
        0
    }

    fn schedule_block_tick(&mut self, _pos: BlockPos, _block: BlockId, _delay: i32) {}

    fn schedule_fluid_tick(&mut self, _pos: BlockPos, _fluid: u16) {}

    fn has_block_tick(&self, _pos: BlockPos, _block: BlockId) -> bool {
        false
    }
}

/// Chunks generated around the compared area: features for the compared area plus two rings
/// (Vanilla decorates the second ring to light the first, which is full), terrain one more,
/// references for those, and structure starts and biomes 8 chunks further out.
const MARGIN: i32 = 12;

/// Whether some order decorates a block within `near` blocks of `at` differently: a differing
/// block next to such blocks belongs to the same overlapping features (which Vanilla decorated in
/// its own order).
const NEAR: i32 = 2;

/// The generator and world of the compared dimension.
struct Setup {
    generator: VanillaChunkGenerator,
    world: WorldInfo,
    min_y: i32,
    height: i32,
    structures: bool,
}

/// Builds the generator of `HYBRID_COMPARE_DIMENSION` for `seed`.
fn setup(dir: &std::path::Path, seed: i64) -> Setup {
    let packs = common::packs();
    let dimension = format!(
        "minecraft:{}",
        env("HYBRID_COMPARE_DIMENSION").unwrap_or_else(|| "overworld".to_owned())
    );
    let (noise_settings, source, min_y, height, has_sky_light) = match dimension.as_str() {
        "minecraft:the_nether" => (
            "minecraft:nether",
            serde_json::json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"}),
            0,
            256,
            false,
        ),
        "minecraft:the_end" => (
            "minecraft:end",
            serde_json::json!({"type": "minecraft:the_end"}),
            0,
            256,
            false,
        ),
        _ => (
            "minecraft:overworld",
            serde_json::json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}),
            -64,
            384,
            true,
        ),
    };
    let spec = DimensionSpec {
        noise_settings,
        biome_source: &source,
        min_y,
        height,
        has_sky_light,
    };
    let terrain = TerrainGenerator::new(packs, spec, seed).expect("generator");
    let biomes: Arc<[String]> = terrain
        .biomes()
        .all()
        .iter()
        .map(|b| b.name.clone())
        .collect();
    let world = WorldInfo {
        dimension,
        dir: dir.to_path_buf(),
        min_y,
        height: height.cast_unsigned(),
        seed,
        has_sky_light,
        default_biome: terrain.biomes().id_of("minecraft:plains").unwrap(),
        biomes,
        air: 0,
    };
    let structures = env("HYBRID_COMPARE_STRUCTURES").as_deref() != Some("0");
    let generator = VanillaChunkGenerator::new(terrain, world.clone()).with_structures(structures);
    Setup {
        generator,
        world,
        min_y,
        height,
        structures,
    }
}

/// The generated area (chunk coordinates, inclusive) and its row width.
#[derive(Clone, Copy)]
struct GenArea {
    gx0: i32,
    gz0: i32,
    gx1: i32,
    gz1: i32,
    width: usize,
}

impl GenArea {
    /// The index of a chunk of the area in the generated chunks.
    fn index(self, p: ChunkPos) -> usize {
        jcast::index(p.z - self.gz0) * self.width + jcast::index(p.x - self.gx0)
    }
}

/// What generating and decorating the area needs.
struct Run<'a> {
    generator: &'a VanillaChunkGenerator,
    area: GenArea,
    /// The compared area `(x0, z0, x1, z1)`.
    compared: (i32, i32, i32, i32),
    threads: usize,
}

/// Generates `status` for the chunks of the area at least `ring` chunks inside its border, in
/// parallel.
fn step(run: &Run<'_>, chunks: &mut [Arc<slots::ProtoChunk>], status: ChunkStatus, ring: i32) {
    let GenArea {
        gx0, gz0, gx1, gz1, ..
    } = run.area;
    let (generator, threads) = (run.generator, run.threads);
    let index = |p: ChunkPos| run.area.index(p);
    let todo: Vec<ChunkPos> = chunks
        .iter()
        .map(|c| c.pos)
        .filter(|p| {
            p.x >= gx0 + ring && p.x <= gx1 - ring && p.z >= gz0 + ring && p.z <= gz1 - ring
        })
        .collect();
    let snapshot: Vec<Arc<slots::ProtoChunk>> = chunks.to_vec();
    let results: Vec<slots::ProtoChunk> = std::thread::scope(|s| {
        let handles: Vec<_> = todo
            .chunks(todo.len().div_ceil(threads))
            .map(|part| {
                let snapshot = &snapshot;
                s.spawn(move || {
                    part.iter()
                        .map(|&p| {
                            let mut target = [slots::ProtoChunk::clone(&snapshot[index(p)])];
                            let mut neighbours: Vec<Arc<slots::ProtoChunk>> = (-8..=8)
                                .flat_map(|dz| (-8..=8).map(move |dx| (dx, dz)))
                                .filter(|&(dx, dz)| {
                                    (dx, dz) != (0, 0)
                                        && (gx0..=gx1).contains(&(p.x + dx))
                                        && (gz0..=gz1).contains(&(p.z + dz))
                                })
                                .map(|(dx, dz)| {
                                    Arc::clone(&snapshot[index(ChunkPos::new(p.x + dx, p.z + dz))])
                                })
                                .collect();
                            generator.generate(
                                status,
                                &mut target,
                                &mut Neighbours::new(&mut neighbours),
                            );
                            let [mut t] = target;
                            t.status = status;
                            t
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    });
    for chunk in results {
        let i = index(chunk.pos);
        chunks[i] = Arc::new(chunk);
    }
}

/// Features one chunk at a time (they write into the 3×3 area) in the given order, then
/// `LevelChunk.postProcessGeneration` when the compared chunks become ticking: marked blocks
/// other than liquids update their shape (fluid ticks are not run).
fn decorate(
    run: &Run<'_>,
    base: &[Arc<slots::ProtoChunk>],
    order: &[ChunkPos],
) -> Vec<Arc<slots::ProtoChunk>> {
    let (x0, z0, x1, z1) = run.compared;
    let index = |p: ChunkPos| run.area.index(p);
    let mut chunks = base.to_vec();
    for &p in order {
        let mut target = [slots::ProtoChunk::clone(&chunks[index(p)])];
        let mut neighbours: Vec<Arc<slots::ProtoChunk>> = (-8..=8)
            .flat_map(|dz| (-8..=8).map(move |dx| (dx, dz)))
            .filter(|&d| d != (0, 0))
            .map(|(dx, dz)| Arc::clone(&chunks[index(ChunkPos::new(p.x + dx, p.z + dz))]))
            .collect();
        run.generator.generate(
            ChunkStatus::Features,
            &mut target,
            &mut Neighbours::new(&mut neighbours),
        );
        let [t] = target;
        chunks[index(p)] = Arc::new(t);
        for n in neighbours {
            let i = index(n.pos);
            chunks[i] = n;
        }
    }
    for z in z0..=z1 {
        for x in x0..=x1 {
            let pos = ChunkPos::new(x, z);
            let grid = Grid {
                chunks: &chunks,
                index: &index,
            };
            let mut changes = Vec::new();
            for &p in &chunks[index(pos)].post_processing {
                let state = grid.block(p);
                if state.block() == ids::WATER || state.block() == ids::LAVA {
                    continue;
                }
                let new = hybrid_block::update_from_neighbour_shapes(&mut { grid }, state, p);
                if new != state {
                    changes.push((p, new));
                }
            }
            let chunk = Arc::make_mut(&mut chunks[index(pos)]);
            for (p, state) in changes {
                chunk.chunk.set_block(
                    (p.x & 15).cast_unsigned(),
                    p.y,
                    (p.z & 15).cast_unsigned(),
                    state.0,
                );
            }
        }
    }
    chunks
}

/// The `n`th decoration order of the feature area.
#[allow(
    clippy::cast_possible_truncation,
    reason = "chunk, section and block coordinates of a small area"
)]
fn order(feature_area: &[ChunkPos], n: usize) -> Vec<ChunkPos> {
    let mut order = feature_area.to_vec();
    match n {
        0 => {}
        1 => order.reverse(),
        2 => order.sort_by_key(|p| (p.x, p.z)),
        3 => order.sort_by_key(|p| std::cmp::Reverse((p.x, p.z))),
        // A fixed shuffle (an LCG) per further order.
        _ => {
            let mut seed = n as u64;
            for i in (1..order.len()).rev() {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                order.swap(i, (seed >> 33) as usize % (i + 1));
            }
        }
    }
    order
}

/// The blocks of the compared area and one ring, one bit each.
#[derive(Clone, Copy)]
struct MaskLayout {
    mx0: i32,
    mz0: i32,
    mx1: i32,
    mz1: i32,
    mask_width: usize,
    sections: usize,
}

impl MaskLayout {
    /// The bit of block `i` of section `si` of chunk `pos`.
    #[allow(
        clippy::cast_sign_loss,
        reason = "chunk, section and block coordinates of a small area"
    )]
    fn bit(self, pos: ChunkPos, si: usize, i: usize) -> usize {
        (((pos.z - self.mz0) as usize * self.mask_width + (pos.x - self.mx0) as usize)
            * self.sections
            + si)
            * 4096
            + i
    }
}

/// Marks in `mask` the blocks of the mask's area that differ between `ours` and `other`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "chunk, section and block coordinates of a small area"
)]
fn mark_differences(
    layout: MaskLayout,
    area: GenArea,
    ours: &[Arc<slots::ProtoChunk>],
    other: &[Arc<slots::ProtoChunk>],
    mask: &mut [u64],
) {
    let MaskLayout {
        mx0,
        mz0,
        mx1,
        mz1,
        sections,
        ..
    } = layout;
    for z in mz0..=mz1 {
        for x in mx0..=mx1 {
            let pos = ChunkPos::new(x, z);
            let (a, b) = (&ours[area.index(pos)].chunk, &other[area.index(pos)].chunk);
            for si in 0..sections {
                let (a, b) = (a.section_blocks(si), b.section_blocks(si));
                for i in 0..4096usize {
                    let (lx, y, lz) = (i as u32 & 15, i as u32 >> 8, (i as u32 >> 4) & 15);
                    if a.block(lx, y, lz) != b.block(lx, y, lz) {
                        let at = layout.bit(pos, si, i);
                        mask[at / 64] |= 1 << (at % 64);
                    }
                }
            }
        }
    }
}

/// Generates the area up to terrain, decorates it in order 0 (into `chunks`) and marks in
/// `order_dependent_mask` the blocks the other `orders` decorate differently.
fn generate_and_decorate(
    run: &Run<'_>,
    layout: MaskLayout,
    chunks: &mut Vec<Arc<slots::ProtoChunk>>,
    feature_area: &[ChunkPos],
    orders: usize,
    order_dependent_mask: &mut [u64],
) {
    let threads = run.threads;
    step(run, chunks, ChunkStatus::StructureStarts, 0);
    step(run, chunks, ChunkStatus::StructureReferences, 8);
    step(run, chunks, ChunkStatus::Biomes, 8);
    step(run, chunks, ChunkStatus::Terrain, 9);
    let terrain = std::mem::take(chunks);
    *chunks = decorate(run, &terrain, &order(feature_area, 0));
    let ours = &*chunks;
    let mask_len = order_dependent_mask.len();
    let masks: Vec<Vec<u64>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads.min(orders.saturating_sub(1)))
            .map(|t| {
                let terrain = &terrain;
                let mut mask = vec![0u64; mask_len];
                s.spawn(move || {
                    for n in (1 + t..orders).step_by(threads) {
                        let other = decorate(run, terrain, &order(feature_area, n));
                        mark_differences(layout, run.area, ours, &other, &mut mask);
                    }
                    mask
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for mask in masks {
        for (all, m) in order_dependent_mask.iter_mut().zip(mask) {
            *all |= m;
        }
    }
}

/// The post-processing marks of the generated chunks that hold a fluid.
#[allow(
    clippy::cast_sign_loss,
    reason = "chunk, section and block coordinates of a small area"
)]
fn fluid_marks(
    chunks: &[Arc<slots::ProtoChunk>],
    area: GenArea,
) -> rustc_hash::FxHashSet<BlockPos> {
    chunks
        .iter()
        .flat_map(|c| c.post_processing.iter().copied())
        .filter(|&p| {
            let chunk = &chunks[area.index(ChunkPos::new(p.x >> 4, p.z >> 4))].chunk;
            chunk
                .block((p.x & 15) as u32, p.y, (p.z & 15) as u32)
                .is_some_and(|s| !BlockState(s).fluid_state().is_empty())
        })
        .collect()
}

/// Whether a differing block may come from ticking the marked fluids near it.
fn fluid_ticked(
    fluid_marks: &rustc_hash::FxHashSet<BlockPos>,
    p: BlockPos,
    ours: u16,
    vanilla: u16,
) -> bool {
    let fluid = |s: u16| {
        !BlockState(s).fluid_state().is_empty() || BlockState(s).block() == ids::BUBBLE_COLUMN
    };
    if BlockState(vanilla).block() == ids::BUBBLE_COLUMN && BlockState(ours).block() == ids::WATER {
        return true;
    }
    (fluid(ours) || fluid(vanilla))
        && (-2..=2).any(|dx: i32| {
            (-2..=2).any(|dz: i32| {
                (-2..=2).any(|dy: i32| {
                    dx.abs() + dy.abs() + dz.abs() <= 2
                        && fluid_marks.contains(&BlockPos::new(p.x + dx, p.y + dy, p.z + dz))
                })
            })
        })
}

/// Whether some order decorates a block within `near` blocks of `at` differently (see `NEAR`).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "chunk, section and block coordinates of a small area"
)]
fn depends_on_order(
    layout: MaskLayout,
    order_dependent_mask: &[u64],
    min_y: i32,
    at: BlockPos,
    near: i32,
) -> bool {
    let MaskLayout {
        mx0,
        mz0,
        mx1,
        mz1,
        sections,
        ..
    } = layout;
    (-near..=near).any(|dy| {
        (-near..=near).any(|dz| {
            (-near..=near).any(|dx| {
                let p = BlockPos::new(at.x + dx, at.y + dy, at.z + dz);
                let (cx, cz, si) = (p.x >> 4, p.z >> 4, (p.y - min_y) >> 4);
                if !(mx0..=mx1).contains(&cx)
                    || !(mz0..=mz1).contains(&cz)
                    || !(0..sections as i32).contains(&si)
                {
                    return false;
                }
                let i = (((p.y - min_y) & 15) * 256 + (p.z & 15) * 16 + (p.x & 15)) as usize;
                let at = layout.bit(ChunkPos::new(cx, cz), si as usize, i);
                order_dependent_mask[at / 64] & (1 << (at % 64)) != 0
            })
        })
    })
}

/// The region folder and codec of another world of the same dimension.
fn world_storage(world: &WorldInfo, dir: PathBuf) -> (PathBuf, AnvilCodec) {
    let info = WorldInfo {
        dir,
        ..world.clone()
    };
    (
        info.dir.clone(),
        AnvilCodec::new(&info, Compression::Deflate),
    )
}

/// Loads a stored chunk of a world.
fn load((dir, codec): &(PathBuf, AnvilCodec), pos: ChunkPos) -> Option<slots::ProtoChunk> {
    use hybrid_chunk::slots::{ChunkCodec, RecordMeta};
    let (rx, rz) = pos.region();
    let path = dir.join(format!("region/r.{rx}.{rz}.mca"));
    let region = RegionFile::open(&path, false).expect("open")?;
    let record = region.read_record(pos).expect("read")?;
    Some(
        codec
            .decode(pos, &RecordMeta::default(), &record)
            .expect("decode")
            .value,
    )
}

/// What comparing a chunk's blocks needs besides the chunks.
struct BlockCompare<'a> {
    layout: MaskLayout,
    order_dependent_mask: &'a [u64],
    fluid_marks: &'a rustc_hash::FxHashSet<BlockPos>,
    min_y: i32,
}

/// The comparison's totals.
#[derive(Default)]
struct Totals {
    pairs: BTreeMap<(String, String), u64>,
    total: u64,
    equal: u64,
    compared: u64,
    identical: u64,
    skipped: u64,
    unstable: u64,
    order_dependent: u64,
    fluid_ticks: u64,
    worst: Vec<(u64, ChunkPos)>,
}

/// A block state's name with its properties.
fn block_name(s: u16) -> String {
    let st = BlockState(s);
    let props: Vec<String> = st.properties().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{}[{}]", st.block().name(), props.join(","))
}

/// Compares the blocks of one chunk; returns how many compared blocks differ.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "chunk, section and block coordinates of a small area"
)]
fn compare_chunk_blocks(
    c: &BlockCompare<'_>,
    totals: &mut Totals,
    pos: ChunkPos,
    ours: &slots::ProtoChunk,
    vanilla: &slots::ProtoChunk,
    agreed: &[slots::ProtoChunk],
) -> u64 {
    let (x, z, min_y) = (pos.x, pos.z, c.min_y);
    let mut diff = 0u64;
    // Through `section_blocks`: generated chunks may hold their blocks densely.
    for si in 0..ours
        .chunk
        .section_count()
        .min(vanilla.chunk.section_count())
    {
        let (a, b) = (
            ours.chunk.section_blocks(si),
            vanilla.chunk.section_blocks(si),
        );
        let cs: Vec<_> = agreed.iter().map(|c| c.chunk.section_blocks(si)).collect();
        for y in 0..16 {
            for lz in 0..16 {
                for lx in 0..16 {
                    let (sa, sb) = (a.block(lx, y, lz), b.block(lx, y, lz));
                    if cs.iter().any(|c| c.block(lx, y, lz) != sb) {
                        totals.unstable += 1;
                        continue;
                    }
                    let at = BlockPos::new(
                        x * 16 + lx as i32,
                        min_y + si as i32 * 16 + y as i32,
                        z * 16 + lz as i32,
                    );
                    if depends_on_order(
                        c.layout,
                        c.order_dependent_mask,
                        min_y,
                        at,
                        if sa == sb { 0 } else { NEAR },
                    ) {
                        totals.order_dependent += 1;
                        continue;
                    }
                    if sa != sb && fluid_ticked(c.fluid_marks, at, sa, sb) {
                        totals.fluid_ticks += 1;
                        continue;
                    }
                    totals.total += 1;
                    if sa == sb {
                        totals.equal += 1;
                        continue;
                    }
                    diff += 1;
                    *totals
                        .pairs
                        .entry((block_name(sa), block_name(sb)))
                        .or_default() += 1;
                    if env("HYBRID_COMPARE_VERBOSE")
                        .is_some_and(|n| diff <= n.parse().unwrap_or(3))
                    {
                        println!(
                            "{pos:?} {} {} {}: ours {} vanilla {}",
                            x * 16 + lx.cast_signed(),
                            min_y + jcast::len(si) * 16 + y.cast_signed(),
                            z * 16 + lz.cast_signed(),
                            block_name(sa),
                            block_name(sb)
                        );
                    }
                }
            }
        }
    }
    diff
}

/// Prints the comparison's totals, the most different chunks and the most frequent pairs.
fn print_totals(totals: Totals) {
    let Totals {
        pairs,
        total,
        equal,
        compared,
        identical,
        skipped,
        unstable,
        order_dependent,
        fluid_ticks,
        mut worst,
    } = totals;
    worst.sort_by(|a, b| b.cmp(a));
    println!(
        "compared {compared} chunks ({skipped} skipped near structures): {identical} identical, \
         {:.4} % of blocks equal ({} differ)",
        equal as f64 * 100.0 / total.max(1) as f64,
        total - equal
    );
    println!(
        "not compared: {unstable} blocks the Vanilla worlds disagree on, {order_dependent} that \
         depend on the decoration order, {fluid_ticks} fluid ticks of the post-processing"
    );
    println!("most different chunks: {:?}", &worst[..worst.len().min(15)]);
    let mut pairs: Vec<_> = pairs.into_iter().collect();
    pairs.sort_by_key(|a| std::cmp::Reverse(a.1));
    for ((ours, vanilla), n) in pairs.iter().take(
        env("HYBRID_COMPARE_PAIRS").map_or(40, |n| n.parse().expect("HYBRID_COMPARE_PAIRS")),
    ) {
        println!("{n:8}  ours {ours}  vanilla {vanilla}");
    }
}

#[test]
#[ignore = "needs a Vanilla world (HYBRID_COMPARE_WORLD, scripts/reference-worlds.sh)"]
#[allow(
    clippy::cast_sign_loss,
    reason = "chunk, section and block coordinates of a small area"
)]
fn compare_with_vanilla_world() {
    let dir = env("HYBRID_COMPARE_WORLD")
        .map(PathBuf::from)
        .expect("HYBRID_COMPARE_WORLD: make a world with scripts/reference-worlds.sh");
    let seed: i64 = env("HYBRID_COMPARE_SEED")
        .expect("HYBRID_COMPARE_SEED")
        .parse()
        .unwrap();
    let area: Vec<i32> = env("HYBRID_COMPARE_AREA")
        .unwrap_or_else(|| "-8,-8,7,7".to_owned())
        .split(',')
        .map(|v| v.trim().parse().unwrap())
        .collect();
    let (x0, z0, x1, z1) = (area[0], area[1], area[2], area[3]);
    let Setup {
        generator,
        world,
        min_y,
        height,
        structures,
    } = setup(&dir, seed);

    // Generated area: see `MARGIN`.
    let (gx0, gz0, gx1, gz1) = (x0 - MARGIN, z0 - MARGIN, x1 + MARGIN, z1 + MARGIN);
    let gen_area = GenArea {
        gx0,
        gz0,
        gx1,
        gz1,
        width: jcast::index(gx1 - gx0 + 1),
    };
    let index = |p: ChunkPos| gen_area.index(p);
    let mut chunks: Vec<Arc<slots::ProtoChunk>> = (gz0..=gz1)
        .flat_map(|z| (gx0..=gx1).map(move |x| ChunkPos::new(x, z)))
        .map(|p| Arc::new(generator.new_chunk(p)))
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let run = Run {
        generator: &generator,
        area: gen_area,
        compared: (x0, z0, x1, z1),
        threads,
    };
    // Features that overlap depend on the order neighbouring chunks are decorated in, which
    // differs from run to run in Vanilla: blocks are compared only where every order agrees.
    let feature_area: Vec<ChunkPos> = (gz0 + MARGIN - 2..=gz1 - MARGIN + 2)
        .flat_map(|z| (gx0 + MARGIN - 2..=gx1 - MARGIN + 2).map(move |x| ChunkPos::new(x, z)))
        .collect();
    let orders: usize = env("HYBRID_COMPARE_ORDERS")
        .map_or(64, |n| n.parse().expect("HYBRID_COMPARE_ORDERS"));
    // Per block of the compared area and one ring: whether some other order decorates it
    // differently.
    let (mx0, mz0, mx1, mz1) = (x0 - 1, z0 - 1, x1 + 1, z1 + 1);
    let layout = MaskLayout {
        mx0,
        mz0,
        mx1,
        mz1,
        mask_width: (mx1 - mx0 + 1) as usize,
        sections: (height / 16) as usize,
    };
    let mut order_dependent_mask =
        vec![0u64; layout.bit(ChunkPos::new(mx0, mz1 + 1), 0, 0).div_ceil(64)];
    if env("HYBRID_COMPARE_OTHER").is_none() {
        generate_and_decorate(
            &run,
            layout,
            &mut chunks,
            &feature_area,
            orders,
            &mut order_dependent_mask,
        );
    }
    // `postProcessGeneration` also ticks the marked fluids once (the game does, this test does
    // not): they flow, form sources, and bubble columns above magma or soul sand.
    let fluid_marks = fluid_marks(&chunks, gen_area);
    let storage = (
        world.dir.clone(),
        AnvilCodec::new(&world, Compression::Deflate),
    );
    // A second Vanilla world instead of Hybrid's generation (how much two Vanilla runs differ).
    let other = env("HYBRID_COMPARE_OTHER").map(|dir| world_storage(&world, PathBuf::from(dir)));
    let agree: Vec<_> = env("HYBRID_COMPARE_AGREE")
        .iter()
        .flat_map(|list| std::env::split_paths(list).collect::<Vec<_>>())
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| world_storage(&world, dir))
        .collect();
    let block_compare = BlockCompare {
        layout,
        order_dependent_mask: &order_dependent_mask,
        fluid_marks: &fluid_marks,
        min_y,
    };
    let mut totals = Totals::default();
    for z in z0..=z1 {
        for x in x0..=x1 {
            let pos = ChunkPos::new(x, z);
            if !structures
                && (-1..=1).any(|dz| {
                    (-1..=1).any(|dx| has_structures(&dir, ChunkPos::new(x + dx, z + dz)))
                })
            {
                totals.skipped += 1;
                continue;
            }
            let vanilla = load(&storage, pos).expect("chunk in Vanilla world");
            assert_eq!(
                vanilla.status,
                ChunkStatus::Full,
                "{pos:?} not full in Vanilla"
            );
            let loaded;
            let ours = match &other {
                Some(other) => {
                    loaded = load(other, pos).expect("chunk in other world");
                    &loaded
                }
                None => &*chunks[index(pos)],
            };
            let agreed: Vec<_> = agree
                .iter()
                .map(|agree| load(agree, pos).expect("chunk in further Vanilla world"))
                .collect();
            let diff =
                compare_chunk_blocks(&block_compare, &mut totals, pos, ours, &vanilla, &agreed);
            totals.compared += 1;
            if diff == 0 {
                totals.identical += 1;
            } else {
                totals.worst.push((diff, pos));
            }
        }
    }
    let (total, equal) = (totals.total, totals.equal);
    print_totals(totals);
    if other.is_none() {
        assert_eq!(total, equal, "blocks differ from the Vanilla world");
    }
}
