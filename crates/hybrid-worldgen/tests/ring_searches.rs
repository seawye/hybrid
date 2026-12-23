//! The searches for ring positions (strongholds) in worlds whose climate a plugin's density
//! function computes: they are kept across starts for the same key only, nobody waits for all of
//! them, and a stop ends them.
//!
//! The plugin function wraps `continents` and returns it unchanged, so the positions are
//! Vanilla's (`structure_goldens.rs` compares those with Java's).

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::{DensitySource, PluginDensity};
use hybrid_worldgen::settings::NoiseGeneratorSettings;
use hybrid_worldgen::structure::placement::StructurePlacement;
use hybrid_worldgen::structure::rings::StillSearching;
use hybrid_worldgen::structure::state::StructureState;
use hybrid_worldgen::template::StructureTemplateManager;
use hybrid_worldgen::{DimensionSpec, SharedTerrain, TerrainGenerator, memo_key};
use serde_json::json;

const SEED: i64 = 914;

/// Returns the wrapped function's values, each call after a delay.
#[derive(Debug, Default)]
struct PassThrough {
    delay_ms: AtomicU64,
    calls: AtomicUsize,
    /// Fails from this call on (0: never).
    fails_at: AtomicUsize,
}

impl PassThrough {
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl DensitySource for PassThrough {
    fn sample(&self, _: [i32; 3], _: [i32; 3], _: [i32; 3], out: &mut [f32]) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(self.delay_ms.load(Ordering::SeqCst)));
        if self.failed() {
            out.fill(0.0);
        }
    }

    fn failed(&self) -> bool {
        let at = self.fails_at.load(Ordering::SeqCst);
        at != 0 && self.calls() >= at
    }
}

fn density(source: &Arc<PassThrough>, key: Option<u64>) -> PluginDensity {
    PluginDensity {
        target: "continents".to_owned(),
        function: "test:continents".to_owned(),
        min: 0.0,
        max: 0.0,
        axes: 0,
        wraps: true,
        key,
        source: Arc::clone(source) as Arc<dyn DensitySource>,
    }
}

/// The overworld with `densities`.
fn terrain(densities: Vec<PluginDensity>) -> SharedTerrain {
    SharedTerrain::rebuildable(move || {
        let packs = common::packs();
        let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
        let mut settings = NoiseGeneratorSettings::load(packs, "minecraft:overworld")?;
        settings.replace_densities(packs, &densities)?;
        let spec = DimensionSpec {
            noise_settings: "minecraft:overworld",
            biome_source: &source,
            min_y: -64,
            height: 384,
            has_sky_light: true,
        };
        let templates = Arc::new(StructureTemplateManager::new(packs));
        TerrainGenerator::with_settings(packs, spec, settings, SEED, templates)
    })
    .expect("generator")
}

/// What a tick gets for every ring position now.
fn positions(terrain: &SharedTerrain) -> Vec<Result<ChunkPos, StillSearching>> {
    let terrain = terrain.get();
    let state = StructureState::new(&terrain);
    let sets = terrain.structures().sets().iter();
    sets.filter_map(|set| match &set.placement {
        StructurePlacement::ConcentricRings { rings, .. } => Some(rings),
        _ => None,
    })
    .flat_map(|rings| state.rings(rings).map(|ring| ring.position_now()))
    .collect()
}

fn found(terrain: &SharedTerrain) -> usize {
    positions(terrain).iter().flatten().count()
}

fn memo_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-rings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("memo.bin")
}

#[test]
fn positions_are_kept_for_the_same_key_only() {
    let path = memo_file("reuse");
    let source = Arc::new(PassThrough::default());
    let start = |key| {
        let world = terrain(vec![density(&source, Some(1))]);
        world.persist_memo(path.clone(), key);
        world
    };
    let first = start(7);
    assert_eq!(found(&first), 0, "a tick never searches through a plugin");
    first.search_structures();
    first.finish_search();
    let searched = positions(&first);
    assert!(searched.len() == 128 && searched.iter().all(Result::is_ok));
    assert_eq!(searched, positions(&terrain(Vec::new())), "Vanilla's");

    let calls = source.calls();
    let second = start(7);
    assert_eq!(positions(&second), searched);
    second.search_structures();
    second.finish_search();
    assert_eq!(source.calls(), calls, "nothing is searched again");

    assert_eq!(found(&start(8)), 0, "another key takes nothing over");
}

#[test]
fn the_key_follows_the_plugin_the_settings_and_the_seed() {
    let source = Arc::new(PassThrough::default());
    let generator = json!({"type": "minecraft:noise"});
    let key = |seed, densities: &[PluginDensity]| {
        memo_key(common::packs(), &generator, seed, -64, 384, densities)
    };
    let base = density(&source, Some(1));
    let same = key(1, std::slice::from_ref(&base));
    assert!(same.is_some());
    assert_eq!(same, key(1, std::slice::from_ref(&base)));
    let other = |change: &dyn Fn(&mut PluginDensity)| {
        let mut density = base.clone();
        change(&mut density);
        key(1, &[density])
    };
    let changed = [
        key(2, std::slice::from_ref(&base)),
        key(1, &[]),
        other(&|d| d.key = Some(2)),
        other(&|d| "erosion".clone_into(&mut d.target)),
        other(&|d| "test:other".clone_into(&mut d.function)),
        other(&|d| d.max = 1.0),
    ];
    for (i, changed) in changed.into_iter().enumerate() {
        assert!(changed.is_some() && changed != same, "change {i}");
    }
    assert_eq!(key(1, &[base, density(&source, None)]), None);
}

#[test]
fn a_stop_ends_the_search_and_the_next_start_goes_on() {
    let path = memo_file("stop");
    let source = Arc::new(PassThrough::default());
    // The whole search takes over a minute on 16 cores.
    source.delay_ms.store(100, Ordering::SeqCst);
    let world = terrain(vec![density(&source, Some(1))]);
    world.persist_memo(path.clone(), 7);
    world.search_structures();
    let deadline = Instant::now() + Duration::from_secs(60);
    while found(&world) == 0 {
        assert!(Instant::now() < deadline, "no position in a minute");
        std::thread::sleep(Duration::from_millis(5));
    }

    let stopping = Instant::now();
    world.stop_searches();
    assert!(stopping.elapsed() < Duration::from_secs(5));
    let before = positions(&world);
    let kept = before.iter().flatten().count();
    assert!((1..128).contains(&kept), "{kept} positions");
    let calls = source.calls();
    world.search_structures();
    assert_eq!(source.calls(), calls, "a stopped world searches nothing");

    // A step that needs an open position ends at once and says so.
    let generator = world.get();
    let open = before.iter().position(Result::is_err).expect("open");
    let at = positions(&terrain(Vec::new()))[open].expect("Vanilla's");
    assert!(!world.search_given_up());
    assert!(!is_stronghold_chunk(&generator, at));
    assert!(world.search_given_up());

    source.delay_ms.store(0, Ordering::SeqCst);
    let next = terrain(vec![density(&source, Some(1))]);
    next.persist_memo(path, 7);
    assert_eq!(found(&next), kept);
    next.search_structures();
    next.finish_search();
    assert_eq!(positions(&next), positions(&terrain(Vec::new())));
}

#[test]
fn nothing_found_with_a_failed_plugin_is_kept() {
    let path = memo_file("failed");
    let source = Arc::new(PassThrough::default());
    source.fails_at.store(400, Ordering::SeqCst);
    let world = terrain(vec![density(&source, Some(1))]);
    world.persist_memo(path.clone(), 7);
    world.search_structures();
    world.finish_search();
    world.stop_searches();

    source.fails_at.store(0, Ordering::SeqCst);
    let next = terrain(vec![density(&source, Some(1))]);
    next.persist_memo(path, 7);
    let vanilla = positions(&terrain(Vec::new()));
    let kept = positions(&next);
    assert!(kept.iter().any(Result::is_err), "the search went on");
    for (kept, vanilla) in kept.iter().zip(&vanilla) {
        assert!(kept.is_err() || kept == vanilla, "{kept:?}, {vanilla:?}");
    }
}

#[test]
fn a_stop_does_not_wait_for_a_long_plugin_call() {
    let source = Arc::new(PassThrough::default());
    let world = terrain(vec![density(&source, Some(1))]);
    source.delay_ms.store(30_000, Ordering::SeqCst);
    world.search_structures();
    while source.calls() == 0 {
        std::thread::sleep(Duration::from_millis(1));
    }
    let stopping = Instant::now();
    world.stop_searches();
    assert!(stopping.elapsed() < Duration::from_secs(10));
}

fn is_stronghold_chunk(terrain: &TerrainGenerator, at: ChunkPos) -> bool {
    let state = StructureState::new(terrain);
    let sets = terrain.structures().sets().iter();
    sets.map(|set| &set.placement)
        .filter(|p| matches!(p, StructurePlacement::ConcentricRings { .. }))
        .any(|p| p.is_structure_chunk(&state, at.x, at.z))
}

#[test]
fn a_chunk_waits_only_for_the_positions_near_it() {
    let source = Arc::new(PassThrough::default());
    let world = terrain(vec![density(&source, None)]);
    let generator = world.get();
    let vanilla = positions(&terrain(Vec::new()));
    let known: Vec<ChunkPos> = vanilla.into_iter().flatten().collect();

    // Every ring position is one, found alone; 15 chunks from it lies no other.
    let mut calls = source.calls();
    for (i, &at) in known.iter().enumerate() {
        assert!(is_stronghold_chunk(&generator, at), "{at:?}");
        assert_eq!(found(&world), i + 1, "only its own search ran");
        assert!(source.calls() > calls);
        calls = source.calls();
        assert!(!is_stronghold_chunk(
            &generator,
            ChunkPos::new(at.x + 15, at.z)
        ));
        assert_eq!(source.calls(), calls);
    }

    // No position is nearer than the bound a nearest search skips it by.
    let state = StructureState::new(&generator);
    let sets = generator.structures().sets().iter();
    for set in sets {
        let StructurePlacement::ConcentricRings { rings, .. } = &set.placement else {
            continue;
        };
        for ring in state.rings(rings) {
            let at = ring.position_now().expect("found above");
            for (x, z) in [(0, 0), (2500, -1700), (-19_000, 12_345)] {
                let (dx, dz) = (
                    f64::from((at.x << 4) + 8 - x),
                    f64::from((at.z << 4) + 8 - z),
                );
                let bound = ring.least_dist_sqr(BlockPos::new(x, 32, z), 32);
                assert!(bound <= dx * dx + dz * dz, "{at:?} from {x}, {z}");
            }
        }
    }
}
