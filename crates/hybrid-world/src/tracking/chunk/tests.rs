#![allow(
    clippy::cast_possible_truncation,
    reason = "test positions are a few chunks from the origin, far inside `i32`"
)]

use super::*;
use crate::entity::NewEntity;
use crate::tracking::{Fork, inline_fork};
use hybrid_config::{Profile, RuleSet, WorldRules};
use hybrid_data::entity::ids;

/// Runs the jobs of a fork in reverse order, as threads might finish them.
fn reverse_fork(n: usize, job: &(dyn Fn(usize) + Sync)) {
    for i in (0..n).rev() {
        job(i);
    }
}

#[test]
fn transfers_join_in_original_order_with_unloaded_destinations() {
    use crate::regions::RegionId;
    let mut out = Vec::new();
    let rows = [3, 1, 2, 0];
    transfer_checks(
        &|n, job| {
            assert_eq!(n, 2);
            reverse_fork(n, job);
        },
        &rows,
        |row| match row {
            0 => None,
            1 => Some(RegionId { x: -2, z: 0 }),
            _ => Some(RegionId { x: 2, z: 0 }),
        },
        &mut out,
        |queue, changes| {
            for &row in queue {
                changes.extend([(row, 4), (row, 1)]);
            }
        },
    );
    assert_eq!(
        out,
        rows.into_iter()
            .flat_map(|row| [(row, 4), (row, 1)])
            .collect::<Vec<_>>()
    );
}

/// A small deterministic generator (no draws from any Vanilla random).
fn next(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    f64::from(u32::try_from(*seed >> 40).unwrap_or(0)) / f64::from(1u32 << 24)
}

/// Stream identity (#269): the parallel visibility checks give the same messages in the
/// same order as the serial ones, update after update.
#[test]
fn parallel_checks_match_serial_order() {
    let settings =
        TrackerSettings::new(4, 100, &WorldRules::for_profile(Profile::Vanilla).tracking);
    let mut store = EntityStore::new();
    let mut seed = 7u64;
    let ids: Vec<EntityId> = (0..48u16)
        .map(|n| {
            let pos = Vec3::new(
                next(&mut seed) * 160.0 - 80.0,
                64.0,
                next(&mut seed) * 160.0 - 80.0,
            );
            let new = NewEntity::new(ids::PLAYER, NetworkId(i32::from(n) + 1), u128::from(n), pos);
            store.spawn(new, |_| u32::from(n))
        })
        .collect();
    let mut serial = ChunkTracker::new(settings.clone());
    let mut parallel = ChunkTracker::new(settings);
    for round in 0..12 {
        for &id in &ids {
            if next(&mut seed) < 0.5 {
                let pos = store.get(id).map_or(Vec3::ZERO, |e| e.pos());
                let step = Vec3::new(
                    next(&mut seed) * 40.0 - 20.0,
                    0.0,
                    next(&mut seed) * 40.0 - 20.0,
                );
                if let Some(mut e) = store.get_mut(id) {
                    e.set_pos(pos + step);
                }
            }
        }
        let viewers: Vec<Viewer> = ids
            .iter()
            .enumerate()
            .filter(|(n, _)| (n + round) % 5 != 0)
            .map(|(_, &entity)| {
                let pos = store.get(entity).map_or(Vec3::ZERO, |e| e.pos());
                let view_center =
                    ChunkPos::new((pos.x.floor() as i32) >> 4, (pos.z.floor() as i32) >> 4);
                Viewer {
                    entity,
                    view_center,
                    view_distance: 4,
                    sent_radius: 2,
                }
            })
            .collect();
        let moved: Vec<EntityId> = ids.iter().copied().skip(round % 3).step_by(3).collect();
        let pending = |player: EntityId, chunk: ChunkPos| {
            (index(player) + chunk.x.unsigned_abs()).is_multiple_of(4)
        };
        let mut outputs = [TrackerOutput::default(), TrackerOutput::default()];
        for (tracker, (threads, out)) in [&mut serial, &mut parallel]
            .into_iter()
            .zip([1usize, 4].into_iter().zip(outputs.iter_mut()))
        {
            let fork: &Fork<'_> = if threads == 1 {
                &inline_fork
            } else {
                &reverse_fork
            };
            let input = TrackerInput {
                entities: &store,
                viewers: &viewers,
                chunk_pending: &pending,
                moved_viewers: &moved,
                shown: &|_, _| None,
                update_scale: 1,
                threads,
                fork,
            };
            tracker.update(&input, out);
            tracker.send_changes(&input, out);
        }
        let [a, b] = &outputs;
        assert!(!a.messages.is_empty(), "round {round} sends nothing");
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "round {round}");
        let resolved = |out: &TrackerOutput, tracker: &ChunkTracker| {
            out.messages()
                .iter()
                .map(|m| out.viewers_of(m, tracker).to_vec())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            resolved(a, &serial),
            resolved(b, &parallel),
            "round {round}"
        );
    }
}

/// `EntityFlags::POSITION_SYNC` sends the absolute position to the viewers on a tick the
/// update interval skips, and later moves are relative to it.
#[test]
fn position_sync_flag_sends_absolute_position() {
    let settings =
        TrackerSettings::new(4, 100, &WorldRules::for_profile(Profile::Vanilla).tracking);
    let mut store = EntityStore::new();
    let viewer = NewEntity::new(ids::PLAYER, NetworkId(1), 1, Vec3::new(0.0, 64.0, 0.0));
    let viewer = store.spawn(viewer, |_| 1);
    let ghast = NewEntity::new(ids::HAPPY_GHAST, NetworkId(2), 2, Vec3::new(3.0, 70.0, 3.0));
    let ghast = store.spawn(ghast, |_| 2);
    let mut tracker = ChunkTracker::new(settings);
    let viewers = [Viewer {
        entity: viewer,
        view_center: ChunkPos::new(0, 0),
        view_distance: 4,
        sent_radius: 4,
    }];
    let pending = |_: EntityId, _: ChunkPos| false;
    let mut run = |store: &EntityStore| {
        let mut out = TrackerOutput::default();
        let input = TrackerInput {
            entities: store,
            viewers: &viewers,
            chunk_pending: &pending,
            moved_viewers: &[],
            shown: &|_, _| None,
            update_scale: 1,
            threads: 1,
            fork: &inline_fork,
        };
        tracker.update(&input, &mut out);
        tracker.send_changes(&input, &mut out);
        out.messages()
            .iter()
            .filter(|m| m.entity == ghast)
            .map(|m| m.update)
            .collect::<Vec<_>>()
    };
    assert!(matches!(run(&store)[..], [EntityUpdate::Spawn { .. }, ..]));
    run(&store);
    let moved = Vec3::new(3.0, 70.5, 3.0);
    if let Some(mut e) = store.get_mut(ghast) {
        e.set_pos(moved);
        e.set_flags(EntityFlags::POSITION_SYNC, true);
    }
    let sent = run(&store);
    assert!(
        sent.iter()
            .any(|u| matches!(u, EntityUpdate::Sync { pos, .. } if *pos == moved)),
        "{sent:?}"
    );
    store.clear_sync_flags();
    let sent = run(&store);
    assert!(
        !sent.iter().any(|u| matches!(u, EntityUpdate::Sync { .. })),
        "{sent:?}"
    );
}

/// Movement goes to the tracker's own viewer list of the entity instead of a copy per
/// update: a crowd's lists, one entry per viewer and entity, are not copied every tick.
#[test]
fn movement_shares_the_trackers_viewer_list() {
    fn step(tracker: &mut ChunkTracker, store: &EntityStore, viewers: &[Viewer]) -> TrackerOutput {
        let mut out = TrackerOutput::default();
        let input = TrackerInput {
            entities: store,
            viewers,
            chunk_pending: &|_, _| false,
            moved_viewers: &[],
            shown: &|_, _| None,
            update_scale: 1,
            threads: 1,
            fork: &inline_fork,
        };
        tracker.update(&input, &mut out);
        tracker.send_changes(&input, &mut out);
        out
    }
    let settings =
        TrackerSettings::new(4, 100, &WorldRules::for_profile(Profile::Balanced).tracking);
    let mut store = EntityStore::new();
    let players: Vec<EntityId> = (0..3u16)
        .map(|n| {
            let pos = Vec3::new(f64::from(n) * 2.0, 64.0, 0.0);
            let new = NewEntity::new(ids::PLAYER, NetworkId(i32::from(n) + 1), u128::from(n), pos);
            store.spawn(new, |_| u32::from(n))
        })
        .collect();
    let viewers: Vec<Viewer> = players
        .iter()
        .map(|&entity| Viewer {
            entity,
            view_center: ChunkPos::new(0, 0),
            view_distance: 4,
            sent_radius: 4,
        })
        .collect();
    let mut tracker = ChunkTracker::new(settings);
    step(&mut tracker, &store, &viewers);
    let mover = players[0];
    if let Some(mut e) = store.get_mut(mover) {
        e.set_pos(Vec3::new(0.5, 64.0, 0.5));
    }
    // The update interval of players sends every other tick.
    let outs = [0; 2].map(|_| step(&mut tracker, &store, &viewers));
    let (out, movement) = outs
        .iter()
        .find_map(|out| {
            let m = out
                .messages()
                .iter()
                .find(|m| m.entity == mover && matches!(m.update, EntityUpdate::Pos { .. }))?;
            Some((out, m))
        })
        .expect("the move");
    let viewers = out.viewers_of(movement, &tracker);
    assert_eq!(viewers.len(), 2);
    assert!(std::ptr::eq(viewers, tracker.seen_by(mover)));
    assert!(out.viewers.is_empty(), "copied {:?}", out.viewers);
}

/// Synched data of an entity no one sees counts as sent (`packDirty` runs without viewers
/// too): the first update and a later change note it instead of dropping it, and a viewer
/// gets the change as data.
#[test]
fn data_without_viewers_is_noted_as_sent() {
    let settings =
        TrackerSettings::new(4, 100, &WorldRules::for_profile(Profile::Vanilla).tracking);
    let mut store = EntityStore::new();
    let viewer = NewEntity::new(ids::PLAYER, NetworkId(1), 1, Vec3::new(0.0, 64.0, 0.0));
    let viewer = store.spawn(viewer, |_| 1);
    let near = NewEntity::new(ids::BAT, NetworkId(2), 2, Vec3::new(3.0, 40.0, 3.0));
    let near = store.spawn(near, |_| 2);
    let far = NewEntity::new(ids::BAT, NetworkId(3), 3, Vec3::new(900.0, 40.0, 900.0));
    let far = store.spawn(far, |_| 3);
    let mut tracker = ChunkTracker::new(settings);
    let viewers = [Viewer {
        entity: viewer,
        view_center: ChunkPos::new(0, 0),
        view_distance: 4,
        sent_radius: 4,
    }];
    let pending = |_: EntityId, _: ChunkPos| false;
    let mut run = |store: &EntityStore| {
        let mut out = TrackerOutput::default();
        let input = TrackerInput {
            entities: store,
            viewers: &viewers,
            chunk_pending: &pending,
            moved_viewers: &[],
            shown: &|_, _| None,
            update_scale: 1,
            threads: 1,
            fork: &inline_fork,
        };
        tracker.update(&input, &mut out);
        tracker.send_changes(&input, &mut out);
        let data = |id| {
            out.messages()
                .iter()
                .any(|m| m.entity == id && matches!(m.update, EntityUpdate::Data))
        };
        let (near_data, far_data) = (data(near), data(far));
        (near_data, far_data, out.data_packed().to_vec())
    };
    assert_eq!(run(&store), (true, false, vec![far]));
    store.clear_sync_flags();
    assert_eq!(run(&store), (false, false, vec![]));
    for id in [near, far] {
        if let Some(mut e) = store.get_mut(id) {
            e.mark_data_dirty();
        }
    }
    assert_eq!(run(&store), (true, false, vec![far]));
}
