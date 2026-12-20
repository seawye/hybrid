//! Checks that the light a Hybrid world stored is the light its stored blocks give (ignored
//! by default; it needs that world). Every chunk of the area is lit again from the blocks of its
//! 3 × 3 area (`relight_area`) and compared cell by cell with its stored light.
//! `HYBRID_STORED_LIGHT_WORLD=<world>/dimensions/minecraft/overworld`,
//! `HYBRID_STORED_LIGHT_AREA=x0,z0,x1,z1` (chunks, inclusive; one ring around must exist too),
//! `HYBRID_LIGHT_VERBOSE=<n>` (print the first n differing cells). Fails if any cell differs.
//! `cargo xtask light-check` pregenerates worlds and runs it on each.

mod common;

use std::path::PathBuf;

use hybrid_base::ChunkPos;

#[test]
#[ignore = "needs a world (HYBRID_STORED_LIGHT_WORLD, cargo xtask light-check)"]
fn stored_light_matches_blocks() {
    let dir = std::env::var_os("HYBRID_STORED_LIGHT_WORLD")
        .map(PathBuf::from)
        .expect("HYBRID_STORED_LIGHT_WORLD: the dimension folder of a world");
    let area: Vec<i32> = std::env::var("HYBRID_STORED_LIGHT_AREA")
        .expect("HYBRID_STORED_LIGHT_AREA: x0,z0,x1,z1 in chunks")
        .split(',')
        .map(|v| {
            v.trim()
                .parse()
                .expect("HYBRID_STORED_LIGHT_AREA: numbers")
        })
        .collect();
    assert_eq!(area.len(), 4, "HYBRID_STORED_LIGHT_AREA: x0,z0,x1,z1");
    let verbose: usize = std::env::var("HYBRID_LIGHT_VERBOSE")
        .ok()
        .map_or(0, |v| v.parse().expect("HYBRID_LIGHT_VERBOSE: a number"));
    let world = common::World::open(&dir);
    let mut totals = common::Stats::default();
    let mut differing = Vec::new();
    let mut printed = 0;
    for z in area[1]..=area[3] {
        for x in area[0]..=area[2] {
            let pos = ChunkPos::new(x, z);
            let stats = world.compare(pos, common::Mode::Relight, |diff| {
                if printed < verbose {
                    printed += 1;
                    println!("{diff}");
                }
            });
            if stats.differ() > 0 {
                differing.push((stats.differ(), pos));
            }
            totals.add(&stats);
        }
    }
    differing.sort_by(|a, b| b.cmp(a));
    println!("{totals}");
    println!("differing chunks: {}", differing.len());
    println!(
        "most different chunks: {:?}",
        &differing[..differing.len().min(20)]
    );
    assert!(
        differing.is_empty(),
        "stored light differs from the light of the stored blocks"
    );
}
