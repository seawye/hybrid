//! Light: a new chunk lit through its 3 × 3 area (world generation), recomputing a 3 × 3 chunk
//! area from its blocks, and the updates after block changes (a torch placed and removed, a
//! cluster of 40 changes like a build site or an explosion) on random terrain with caves,
//! overhangs and transparent and glowing blocks.

use std::sync::Arc;

use microbench::{Bench, bench_group, bench_main, black_box};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::{ChunkStatus, LightEngine, Neighbours, ProtoChunk, WorldInfo};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_light::BfsLightEngine;

const HEIGHT: i32 = 96;
/// The world is 7 × 7 chunks; blocks change in the 3 × 3 in its middle.
const RADIUS: i32 = 3;

struct Random(u64);

impl Random {
    fn below(&mut self, bound: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i32::try_from(self.0 % u64::from(bound.unsigned_abs())).unwrap_or(0)
    }
}

fn state(name: &str) -> u16 {
    BlockId::by_name(name).unwrap().default_state().0
}

fn info() -> WorldInfo {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::path::PathBuf::new(),
        min_y: 0,
        height: u32::try_from(HEIGHT).unwrap(),
        seed: 0,
        has_sky_light: true,
        default_biome: 0,
        biomes: Arc::from(Vec::<String>::new()),
        air: 0,
    }
}

fn world(info: &WorldInfo) -> Vec<Arc<ProtoChunk>> {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let palette = [
        state("minecraft:glass"),
        state("minecraft:water"),
        state("minecraft:oak_leaves"),
        state("minecraft:oak_slab"),
        state("minecraft:torch"),
        state("minecraft:glowstone"),
        state("minecraft:lava"),
    ];
    let stone = state("minecraft:stone");
    let mut chunks = Vec::new();
    for cz in -RADIUS..=RADIUS {
        for cx in -RADIUS..=RADIUS {
            let mut chunk = ProtoChunk::empty(ChunkPos::new(cx, cz), info);
            chunk.status = ChunkStatus::Full;
            chunk.light_on = true;
            for z in 0..16 {
                for x in 0..16 {
                    let top = 50 + random.below(6);
                    for y in 0..top {
                        let block = match random.below(40) {
                            0..=5 => continue,
                            6 => palette[usize::try_from(random.below(7)).unwrap()],
                            _ => stone,
                        };
                        chunk.chunk.set_block(x, y, z, block);
                    }
                    if random.below(12) == 0 {
                        let y = top + random.below(HEIGHT - top);
                        let block = palette[usize::try_from(random.below(7)).unwrap()];
                        chunk.chunk.set_block(x, y, z, block);
                    }
                }
            }
            chunks.push(Arc::new(chunk));
        }
    }
    chunks
}

fn lit(engine: &BfsLightEngine, chunks: &mut [Arc<ProtoChunk>]) {
    for cz in -1..=1 {
        for cx in -1..=1 {
            engine.relight_area(ChunkPos::new(cx, cz), &mut Neighbours::new(chunks));
        }
    }
}

/// Sets the blocks at `changes` to `block` and updates the light.
fn change(
    engine: &BfsLightEngine,
    chunks: &mut [Arc<ProtoChunk>],
    changes: &[BlockPos],
    block: u16,
) -> usize {
    for pos in changes {
        if let Some(chunk) = chunks.iter_mut().find(|c| c.pos == pos.chunk()) {
            Arc::make_mut(chunk).chunk.set_block(
                (pos.x & 15).cast_unsigned(),
                pos.y,
                (pos.z & 15).cast_unsigned(),
                block,
            );
        }
    }
    let light = engine.relight(changes, &Neighbours::new(chunks));
    let n = light.len();
    for (pos, light) in light {
        if let Some(chunk) = chunks.iter_mut().find(|c| c.pos == pos) {
            *Arc::make_mut(chunk).chunk.light_mut() = light;
        }
    }
    n
}

fn light(c: &mut Bench) {
    let mut group = c.benchmark_group("light");
    let info = info();
    let engine = BfsLightEngine::new(&info);
    let mut chunks = world(&info);
    lit(&engine, &mut chunks);
    group.bench_function("recompute_area_3x3", |b| {
        b.iter(|| engine.relight_area(ChunkPos::new(0, 0), &mut Neighbours::new(&mut chunks)));
    });
    // A new chunk as world generation lights it: its own sources through its 3 × 3 area, whose
    // chunks start with fresh light.
    let mut area: Vec<Arc<ProtoChunk>> = chunks
        .iter()
        .filter(|c| c.pos.chessboard_distance(ChunkPos::new(0, 0)) <= 1)
        .map(|c| {
            let mut c = ProtoChunk::clone(c);
            engine.initialize_light(std::slice::from_mut(&mut c));
            c.status = ChunkStatus::InitializeLight;
            c.light_on = false;
            Arc::new(c)
        })
        .collect();
    let center = area
        .iter()
        .position(|c| c.pos == ChunkPos::new(0, 0))
        .unwrap();
    let target = Arc::unwrap_or_clone(area.swap_remove(center));
    group.bench_function("light_new_chunk", |b| {
        b.iter(|| {
            let mut targets = [target.clone()];
            engine.light_chunks(&mut targets, &mut Neighbours::new(&mut area));
            targets
        });
    });
    let torch = state("minecraft:torch");
    let stone = state("minecraft:stone");
    let air = BlockState::AIR.0;
    let one = [BlockPos::new(8, 40, 8)];
    let mut on = false;
    group.bench_function("update_torch_in_cave", |b| {
        b.iter(|| {
            on = !on;
            change(
                &engine,
                &mut chunks,
                black_box(&one),
                if on { torch } else { air },
            )
        });
    });
    let mut random = Random(7);
    let cluster: Vec<BlockPos> = (0..40)
        .map(|_| {
            BlockPos::new(
                random.below(9) - 4,
                50 + random.below(9) - 4,
                random.below(9) - 4,
            )
        })
        .collect();
    group.bench_function("update_40_changes_near", |b| {
        b.iter(|| {
            on = !on;
            change(
                &engine,
                &mut chunks,
                black_box(&cluster),
                if on { air } else { stone },
            )
        });
    });
    group.finish();
}

bench_group!(benches, light);
bench_main!(benches);
