//! Every profile ticks the chunks around a player exactly as Vanilla does: entities within
//! the simulation distance (as far as the view distance reaches), blocks one ring further,
//! with the full chunks ticking needs around them. `full-ring-shape = "circle"` may save only
//! chunks beyond that.

use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{NullCodec, NullStore, WorldInfo};
use hybrid_config::{Profile, RuleSet, WorldRules};

use super::step_tests::{Blank, NoLight};
use crate::chunks::{
    BLOCK_TICKING_LEVEL, ChunkSettings, ChunkSlots, Chunks, ENTITY_TICKING_LEVEL, FULL_LEVEL,
    InlineExecutor, PlayerArea,
};

/// An empty world with one player at the origin: its load and simulation tickets.
fn world(profile: Profile, view: i32, simulation: i32) -> Chunks {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: 0,
        height: 16,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: 0,
    };
    let slots = ChunkSlots {
        store: Arc::new(NullStore),
        codec: Arc::new(NullCodec),
        generator: Arc::new(Blank(info.clone())),
        light: Arc::new(NoLight),
        executor: Arc::new(InlineExecutor),
    };
    let settings = ChunkSettings {
        view_distance: view,
        simulation_distance: simulation,
        player_area: PlayerArea::of(&WorldRules::for_profile(profile).chunks),
        ..ChunkSettings::default()
    };
    let mut chunks = Chunks::new(info, settings, slots);
    let origin = ChunkPos::new(0, 0);
    chunks.add_player_ticket(origin);
    let level = chunks.player_simulation_level();
    chunks.add_simulation_ticket(origin, level);
    chunks
}

/// Full chunks around a player, checking every chunk's ticking against Vanilla's.
fn full_chunks(chunks: &Chunks, view: i32, simulation: i32, profile: Profile) -> usize {
    let ticking = simulation.min(view);
    let reach = view + 6;
    let full = |x: i32, z: i32| chunks.level(ChunkPos::new(x, z)) <= FULL_LEVEL;
    let mut count = 0;
    for z in -reach..=reach {
        for x in -reach..=reach {
            let pos = ChunkPos::new(x, z);
            let d = x.abs().max(z.abs());
            let level = chunks.level(pos);
            let entities = level <= ENTITY_TICKING_LEVEL && chunks.in_entity_ticking_range(pos);
            let blocks =
                level <= BLOCK_TICKING_LEVEL && chunks.simulation.level(pos) <= BLOCK_TICKING_LEVEL;
            let at = format!("{profile:?} view {view} simulation {simulation} at {x} {z}");
            assert_eq!(entities, d <= ticking, "entity ticking {at}");
            assert_eq!(blocks, d <= ticking + 1, "block ticking {at}");
            if d <= ticking + 2 {
                assert!(full(x, z), "full {at}");
            }
            if d <= view {
                // Vanilla sends every chunk the client sees.
                let (sx, sz) = (
                    i64::from((x.abs() - 2).max(0)),
                    i64::from((z.abs() - 2).max(0)),
                );
                if sx * sx + sz * sz < i64::from(view * view) {
                    assert!(full(x, z), "sent {at}");
                }
            }
            count += usize::from(full(x, z));
        }
    }
    count
}

/// The ticking chunks of every profile are Vanilla's at view distance 10 with simulation
/// distance 10 and at view distance 12 with simulation distance 8; the circle loads fewer
/// chunks only where the simulation distance is below the view distance.
#[test]
fn every_profile_ticks_vanillas_chunks() {
    for profile in Profile::ALL {
        let circle = matches!(
            PlayerArea::of(&WorldRules::for_profile(profile).chunks),
            PlayerArea::Circle { .. }
        );
        for (view, simulation) in [(10, 10), (12, 8), (10, 12), (12, 4)] {
            let chunks = world(profile, view, simulation);
            let full = full_chunks(&chunks, view, simulation, profile);
            let square = usize::try_from((2 * view + 5) * (2 * view + 5)).unwrap_or(0);
            if circle && simulation < view {
                assert!(full < square, "{profile:?} {view} {simulation}: {full}");
            } else {
                assert_eq!(full, square, "{profile:?} {view} {simulation}");
            }
        }
    }
}
