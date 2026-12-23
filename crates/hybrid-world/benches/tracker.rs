//! The entity tracker's update with players that move every tick within their sections (the
//! common case of a server with walking players), among mobs, with the default profile's and
//! with Vanilla's tracking rules.

use std::hint::black_box;

use hybrid_base::{ChunkPos, Vec3};
use hybrid_config::{Profile, RuleSet, WorldRules};
use hybrid_data::entity::ids;
use hybrid_world::entity::{EntityId, EntityStore, NetworkId, NewEntity};
use hybrid_world::tracking::{
    ChunkTracker, EntityTracker, SeenBy, TrackerInput, TrackerOutput, TrackerSettings, Viewer,
    inline_fork,
};
use microbench::{Bench, bench_group, bench_main};

/// A small deterministic generator.
fn next(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    f64::from(u32::try_from(*seed >> 40).unwrap_or(0)) / f64::from(1u32 << 24)
}

/// A position at the centre of a random section within `half` blocks of the origin, so
/// small steps stay in it.
fn centre(seed: &mut u64, half: f64) -> Vec3 {
    let at = |v: f64| (v / 16.0).floor() * 16.0 + 8.0;
    Vec3::new(
        at(next(seed) * 2.0 * half - half),
        72.0,
        at(next(seed) * 2.0 * half - half),
    )
}

fn bench(c: &mut Bench, name: &str, profile: Profile, players: u16, mobs: u16, half: f64) {
    let settings = TrackerSettings::new(10, 100, &WorldRules::for_profile(profile).tracking);
    let mut store = EntityStore::new();
    let mut seed = 11u64;
    let mut network = 0i32;
    let mut spawn = |store: &mut EntityStore, kind, pos| {
        network += 1;
        let n = u32::try_from(network).unwrap_or(0);
        store.spawn(
            NewEntity::new(kind, NetworkId(network), u128::from(n), pos),
            |_| n,
        )
    };
    let players: Vec<EntityId> = (0..players)
        .map(|_| {
            let pos = centre(&mut seed, half);
            spawn(&mut store, ids::PLAYER, pos)
        })
        .collect();
    for _ in 0..mobs {
        let pos = centre(&mut seed, half);
        spawn(&mut store, ids::ZOMBIE, pos);
    }
    let viewers: Vec<Viewer> = players
        .iter()
        .map(|&entity| {
            let pos = store.get(entity).map_or(Vec3::ZERO, |e| e.pos());
            #[allow(clippy::cast_possible_truncation, reason = "positions near the origin")]
            let view_center =
                ChunkPos::new((pos.x.floor() as i32) >> 4, (pos.z.floor() as i32) >> 4);
            Viewer {
                entity,
                view_center,
                view_distance: 10,
                sent_radius: 10,
            }
        })
        .collect();
    let pending = |_: EntityId, _: ChunkPos| false;
    let mut tracker = (ChunkTracker::new(settings), SeenBy::default());
    let mut out = TrackerOutput::default();
    let run = |(tracker, seen): &mut (ChunkTracker, SeenBy),
               store: &EntityStore,
               moved: &[EntityId],
               out: &mut TrackerOutput| {
        let input = TrackerInput {
            entities: store,
            viewers: &viewers,
            chunk_pending: &pending,
            moved_viewers: moved,
            shown: &|_, _| None,
            update_scale: 1,
            threads: 1,
            fork: &inline_fork,
        };
        out.clear();
        tracker.update(&input, seen, out);
    };
    run(&mut tracker, &store, &[], &mut out);
    store.clear_changes();
    let mut step = 0.25;
    c.bench_function(name, |b| {
        b.iter(|| {
            step = -step;
            for &id in &players {
                if let Some(mut e) = store.get_mut(id) {
                    let pos = e.as_ref().pos();
                    e.set_pos(Vec3::new(pos.x + step, pos.y, pos.z + step));
                }
            }
            run(&mut tracker, &store, black_box(&players), &mut out);
            store.clear_changes();
            black_box(&out);
        });
    });
}

fn tracker(c: &mut Bench) {
    bench(
        c,
        "tracker_50_walking_players_500_mobs",
        Profile::Balanced,
        50,
        500,
        96.0,
    );
    bench(
        c,
        "tracker_200_walking_players_2000_mobs",
        Profile::Balanced,
        200,
        2000,
        160.0,
    );
    // Every move checks again which players see the mover (`move-rechecks-viewers`).
    bench(
        c,
        "tracker_50_walking_players_500_mobs_vanilla",
        Profile::Vanilla,
        50,
        500,
        96.0,
    );
    bench(
        c,
        "tracker_200_walking_players_2000_mobs_vanilla",
        Profile::Vanilla,
        200,
        2000,
        160.0,
    );
}

bench_group!(benches, tracker);
bench_main!(benches);
