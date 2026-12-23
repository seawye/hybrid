//! A biome search on a world's published generator (`plugin_locate_biome_in` with a copy of the
//! level's `Generation`, from a plugin's thread) finds what the search on the world finds, also
//! while the world's own thread searches the same generator at the same time.
//!
//! The Vanilla pack is extracted from the pinned server jar into `$HYBRID_CACHE` (default
//! `<workspace>/target/vanilla-cache`); `$HYBRID_SERVER_JAR` points at a local copy.

use std::path::PathBuf;

use hybrid_base::BlockPos;
use hybrid_game::level::Generation;
use hybrid_worldgen::{DimensionSpec, TerrainGenerator};
use serde_json::json;

const SEED: i64 = 4_711;
const HEIGHTS: (i32, i32) = (-64, 319);

fn generation() -> Generation {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cache = std::env::var_os("HYBRID_CACHE")
        .map_or_else(|| root.join("target/vanilla-cache"), PathBuf::from);
    let jar = std::env::var_os("HYBRID_SERVER_JAR").map(PathBuf::from);
    let pack = hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
        .expect("Vanilla data pack (set HYBRID_SERVER_JAR for an offline copy)");
    let packs = hybrid_datapack::load(&[pack.as_path()]).expect("load Vanilla data pack");
    let biome_source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
    let terrain = TerrainGenerator::new(
        &packs,
        DimensionSpec {
            noise_settings: "minecraft:overworld",
            biome_source: &biome_source,
            min_y: HEIGHTS.0,
            height: HEIGHTS.1 - HEIGHTS.0 + 1,
            has_sky_light: true,
        },
        SEED,
    )
    .expect("overworld generator");
    Generation {
        shared: terrain.into(),
        dimension: "minecraft:overworld".to_owned(),
        structures: false,
    }
}

#[test]
fn a_search_on_the_published_generator_finds_what_the_world_finds() {
    let level = generation();
    let published = level.clone();
    let tags = hybrid_datapack::Tags::new();
    let biomes = ["minecraft:mushroom_fields", "minecraft:jungle"];
    let search = |generation: &Generation, x: i32| {
        hybrid_command_exec::plugin_locate_biome_in(
            Some(generation),
            HEIGHTS,
            &tags,
            &biomes,
            BlockPos::new(x, 64, -x),
            (2048, 32, 64),
        )
    };
    for x in [0, 3_000, -6_000] {
        let (on_world, on_published) = std::thread::scope(|s| {
            let other = s.spawn(|| search(&published, x));
            let own = search(&level, x);
            (own, other.join().expect("plugin thread"))
        });
        assert_eq!(on_world, on_published, "search from x {x}");
    }
    assert!(
        search(&level, 0).is_some() || search(&level, 3_000).is_some(),
        "nothing found"
    );
}
