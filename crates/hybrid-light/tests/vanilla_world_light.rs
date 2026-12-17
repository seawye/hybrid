//! Compares the light engine with the light a Vanilla server stored in a world (ignored by
//! default; it needs that world).
//!
//! Every compared chunk is lit from scratch from the Vanilla world's own blocks (its 3 × 3 area,
//! which holds every source that reaches it) and compared with the light Vanilla saved, in the
//! sections Vanilla keeps light data for. `HYBRID_LIGHT_WORLD=<world>/dimensions/minecraft/overworld`,
//! `HYBRID_LIGHT_AREA=x0,z0,x1,z1` (chunks, inclusive; one ring around must exist too),
//! `HYBRID_LIGHT_AGREE=<the same dimension of further Vanilla worlds, a PATH-like list>`
//! (compare only cells whose stored light all Vanilla worlds agree on and which no block the
//! Vanilla worlds disagree on can reach: Vanilla lights chunks while their neighbours still
//! decorate, and a block placed into a chunk whose light was being initialised on another thread
//! can keep the light from before it, differently in every run; where such a block exists in
//! only some worlds, their stale light can agree while the blocks the light is computed from do
//! not),
//! `HYBRID_LIGHT_VERBOSE=<n>` (print the first n differing cells). Fails if any compared cell
//! differs (`scripts/reference-worlds.sh` makes the worlds). Run with
//! `cargo test --release -p hybrid-light --test vanilla_world_light -- --ignored --nocapture`.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use hybrid_base::ChunkPos;

#[test]
#[ignore = "needs a Vanilla world (HYBRID_LIGHT_WORLD, scripts/reference-worlds.sh)"]
fn compare_with_vanilla_world() {
    let dir = std::env::var_os("HYBRID_LIGHT_WORLD")
        .map(PathBuf::from)
        .expect("HYBRID_LIGHT_WORLD: make a world with scripts/reference-worlds.sh");
    let area: Vec<i32> = std::env::var("HYBRID_LIGHT_AREA")
        .unwrap_or_else(|_| "-8,-8,7,7".to_owned())
        .split(',')
        .map(|v| v.trim().parse().unwrap())
        .collect();
    let verbose: usize = std::env::var("HYBRID_LIGHT_VERBOSE")
        .ok()
        .map_or(0, |v| v.parse().unwrap());
    let world = common::World::open(&dir);
    let agree: Vec<common::World> = std::env::var_os("HYBRID_LIGHT_AGREE")
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| common::World::open(&dir))
        .collect();
    let mut unstable: HashMap<ChunkPos, Vec<[i32; 3]>> = HashMap::new();
    let mut run_dependent = 0u64;
    let mut skipped = [0u64; 2];
    let mut totals = common::Stats::default();
    let mut pairs: BTreeMap<(char, u8, u8), u64> = BTreeMap::new();
    let mut worst = Vec::new();
    let mut printed = 0;
    for z in area[1]..=area[3] {
        for x in area[0]..=area[2] {
            let pos = ChunkPos::new(x, z);
            let others: Vec<_> = agree
                .iter()
                .map(|w| w.chunk(pos).expect("chunk in further Vanilla world"))
                .collect();
            let near: Vec<[i32; 3]> = (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(x + dx, z + dz)))
                .flat_map(|p| {
                    unstable
                        .entry(p)
                        .or_insert_with(|| unstable_blocks(&world, &agree, p))
                        .clone()
                })
                .collect();
            let mut stats = world.compare(pos, common::Mode::Relight, |diff| {
                if others
                    .iter()
                    .any(|c| common::stored_light(c, diff.kind, diff.pos) != diff.vanilla)
                    || near.iter().any(|b| reaches(*b, diff.pos))
                {
                    skipped[usize::from(diff.kind == 'b')] += 1;
                    return;
                }
                *pairs
                    .entry((diff.kind, diff.ours, diff.vanilla))
                    .or_default() += 1;
                if printed < verbose {
                    printed += 1;
                    println!("{diff}");
                }
            });
            let [sky, block] = std::mem::take(&mut skipped);
            run_dependent += sky + block;
            stats.sky -= sky;
            stats.sky_differ -= sky;
            stats.block -= block;
            stats.block_differ -= block;
            stats.identical = u64::from(stats.differ() == 0);
            if stats.differ() > 0 {
                worst.push((stats.differ(), pos));
            }
            totals.add(&stats);
        }
    }
    worst.sort_by(|a, b| b.cmp(a));
    println!("{totals}");
    println!(
        "not compared: {run_dependent} cells the Vanilla worlds disagree on or that a block they \
         disagree on reaches"
    );
    println!("most different chunks: {:?}", &worst[..worst.len().min(20)]);
    let mut pairs: Vec<_> = pairs.into_iter().collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.1));
    for ((kind, ours, vanilla), n) in pairs.iter().take(30) {
        println!("{n:10}  {kind} ours {ours:2} vanilla {vanilla:2}");
    }
    assert_eq!(totals.differ(), 0, "light differs from the Vanilla world");
}

/// The blocks of `pos` that differ between `world` and any of `agree`.
fn unstable_blocks(world: &common::World, agree: &[common::World], pos: ChunkPos) -> Vec<[i32; 3]> {
    if agree.is_empty() {
        return Vec::new();
    }
    let missing = |p: ChunkPos| panic!("{p:?} missing");
    let ours = world.chunk(pos).unwrap_or_else(|| missing(pos));
    let others: Vec<_> = agree
        .iter()
        .map(|w| w.chunk(pos).unwrap_or_else(|| missing(pos)))
        .collect();
    let mut found = Vec::new();
    for si in 0..ours.chunk.section_count() {
        let a = ours.chunk.section_blocks(si);
        let cs: Vec<_> = others.iter().map(|c| c.chunk.section_blocks(si)).collect();
        for y in 0..16u32 {
            for lz in 0..16u32 {
                for lx in 0..16u32 {
                    let block = a.block(lx, y, lz);
                    if cs.iter().any(|c| c.block(lx, y, lz) != block) {
                        found.push([
                            pos.x * 16 + lx.cast_signed(),
                            ours.chunk.min_y()
                                + i32::try_from(si * 16).expect("section height")
                                + y.cast_signed(),
                            pos.z * 16 + lz.cast_signed(),
                        ]);
                    }
                }
            }
        }
    }
    found
}

/// Whether a change of the block at `block` can change the light at `cell`: block light and
/// sky light spread at most 15 steps, and sky light also runs down the whole column below a block
/// without losing a level before it spreads.
fn reaches(block: [i32; 3], cell: [i32; 3]) -> bool {
    (block[0] - cell[0]).abs() + (block[2] - cell[2]).abs() <= 15 && cell[1] <= block[1] + 15
}
