//! A batch of block changes ([`Level::block_batch`]) must leave every navigating mob exactly as
//! the same changes one by one do (`ServerLevel.sendBlockUpdated` per block). Each case runs
//! once with batches and once with them switched off ([`SINGLE_CHANGES`]) on identical worlds
//! and compares the whole navigation state of every mob. The cases change blocks near a path
//! early and late in one batch, so a batch that keeps a recomputed or delayed mob's old check
//! decides differently later in the batch.

use std::cell::Cell;

use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::{BlockState, ids};
use hybrid_world::entity::{EntityFlags, EntityId};

use crate::level::explosion::BlockInteraction;
use crate::level::{Level, update};
use crate::mob::fam::SpawnReason;
use crate::mob::{Kind, MobData, Tick};

thread_local! {
    /// Switches batches off on this thread: every change checks the mobs on its own.
    pub(super) static SINGLE_CHANGES: Cell<bool> = const { Cell::new(false) };
}

const NOW: i64 = 1000;
/// The floor of the tunnels (the flat world's grass is at -61).
const Y: i32 = -60;
/// Tunnels run east from x 0 to x 23.
const LENGTH: i32 = 24;
/// One tunnel per mob.
const TUNNELS: i32 = 6;

/// One tunnel per mob, one block wide and two high, every second z from 0; the cows stand at
/// x 1 and walk east by `reach` blocks. `blocked` closes the tunnels there before they walk;
/// `recent`: mobs whose last recomputation is 5 ticks ago (their next one is only delayed).
struct World {
    reach: i32,
    blocked: Option<i32>,
    recent: fn(i32) -> bool,
    /// Mobs that are off the ground once they walk (they cannot update their path).
    in_air: fn(i32) -> bool,
}

fn stone() -> BlockState {
    ids::STONE.default_state()
}

fn tunnel_z(tunnel: i32) -> i32 {
    2 * tunnel
}

impl World {
    fn build(&self) -> (Level, Vec<EntityId>) {
        let mut level = crate::level::tests::flat_level();
        level.set_game_time(NOW);
        for z in -1..=tunnel_z(TUNNELS) {
            for x in -1..=LENGTH {
                for y in Y..=Y + 2 {
                    let open = z.rem_euclid(2) == 0 && z < tunnel_z(TUNNELS) && x >= 0 && y < Y + 2;
                    if !open {
                        level.set_block(BlockPos::new(x, y, z), stone(), update::ALL);
                    }
                }
            }
        }
        if let Some(x) = self.blocked {
            for tunnel in 0..TUNNELS {
                level.set_block(BlockPos::new(x, Y, tunnel_z(tunnel)), stone(), update::ALL);
            }
        }
        let ids: Vec<EntityId> = (0..TUNNELS)
            .map(|tunnel| {
                let at = Vec3::new(1.5, f64::from(Y), f64::from(tunnel_z(tunnel)) + 0.5);
                let mob = MobData::new(Kind::Cow, i64::from(tunnel));
                let id = crate::mob::spawn::add_mob(&mut level, mob, at, 0.0, SpawnReason::Natural);
                if let Some(mut cow) = level.entities.store.get_mut(id) {
                    cow.set_flags(EntityFlags::ON_GROUND, true);
                }
                id
            })
            .collect();
        crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
            cx.path_budget = u64::MAX;
            for (tunnel, &id) in (0..).zip(&ids) {
                let mut t = Tick {
                    level,
                    ents: &mut *ents,
                    env: &mut *env,
                    cx: &mut *cx,
                    id,
                };
                let to = Vec3::new(
                    f64::from(1 + self.reach) + 0.5,
                    f64::from(Y),
                    f64::from(tunnel_z(tunnel)) + 0.5,
                );
                assert!(
                    crate::mob::nav::move_to_pos(&mut t, to, 1.0),
                    "cow {tunnel} walks"
                );
                if (self.recent)(tunnel) {
                    t.mob().nav.time_last_recompute = NOW - 5;
                }
            }
        });
        for (tunnel, &id) in (0..).zip(&ids) {
            if (self.in_air)(tunnel)
                && let Some(mut cow) = level.entities.store.get_mut(id)
            {
                cow.set_flags(EntityFlags::ON_GROUND, false);
            }
        }
        (level, ids)
    }
}

fn navigation(level: &Level, ids: &[EntityId]) -> Vec<String> {
    ids.iter()
        .map(|&id| format!("{:?}", level.entities.mob(id).map(|m| &m.nav)))
        .collect()
}

/// Runs `changes` on two copies of `world`, one by one and as batches; asserts the same
/// navigation of every mob and returns it (from the one-by-one run).
fn same_as_single(world: &World, changes: fn(&mut Level)) -> (Level, Vec<EntityId>) {
    let (mut single, ids) = world.build();
    SINGLE_CHANGES.set(true);
    changes(&mut single);
    SINGLE_CHANGES.set(false);
    let (mut batched, batched_ids) = world.build();
    assert_eq!(ids, batched_ids);
    changes(&mut batched);
    assert!(
        batched.path_batch.is_none(),
        "a batch ends with its changes"
    );
    let expected = navigation(&single, &ids);
    let got = navigation(&batched, &ids);
    for (i, (expected, got)) in expected.iter().zip(&got).enumerate() {
        assert_eq!(expected, got, "mob {i}");
    }
    (single, ids)
}

fn mobs<'a>(
    level: &'a Level,
    ids: &'a [EntityId],
) -> impl Iterator<Item = &'a super::super::Navigation> + 'a {
    ids.iter()
        .filter_map(|&id| level.entities.mob(id).map(|m| &m.nav))
}

/// Sets the floor cells at `xs` in every tunnel to `state`, as one batch (a `fill`).
fn fill_tunnels(level: &mut Level, xs: &[i32], state: BlockState) {
    level.block_batch(|level| {
        for &x in xs {
            for z in (0..TUNNELS).map(tunnel_z) {
                level.set_block(BlockPos::new(x, Y, z), state, update::ALL);
            }
        }
    });
}

/// A fill that closes the paths near their start, then blocks further along: the first block
/// recomputes each path to a short one (it ends in front of the block); the later blocks lie
/// near the old path only, so the mobs must not be delayed by them.
#[test]
fn a_path_closed_early_is_not_delayed_by_blocks_near_its_old_course() {
    let world = World {
        reach: 14,
        blocked: None,
        recent: |_| false,
        in_air: |_| false,
    };
    let (level, ids) = same_as_single(&world, |level| {
        fill_tunnels(level, &[4, 11, 12, 13], stone());
    });
    let navs: Vec<_> = mobs(&level, &ids).collect();
    assert!(
        navs.iter().all(|n| n.time_last_recompute == NOW),
        "every path recomputed"
    );
    assert!(
        navs.iter().any(|n| !n.has_delayed_recomputation),
        "a recomputed path far from the later blocks"
    );
}

/// A fill that opens the first closed tunnel, then closes it again far down: the opening
/// recomputes that mob's short path to a long one, which the later block crosses, so it
/// delays the mob; the short old path would not have reached it.
#[test]
fn a_path_opened_early_is_delayed_by_blocks_on_its_new_course() {
    let world = World {
        reach: 14,
        blocked: Some(5),
        recent: |_| false,
        in_air: |_| false,
    };
    let (level, ids) = same_as_single(&world, |level| {
        level.block_batch(|level| {
            level.set_block(BlockPos::new(5, Y, 0), BlockState::AIR, update::ALL);
            level.set_block(BlockPos::new(14, Y, 0), stone(), update::ALL);
        });
    });
    let first = mobs(&level, &ids).next().expect("mob 0");
    assert!(
        first.time_last_recompute == NOW && first.has_delayed_recomputation,
        "the opened path recomputed, then delayed by the far block"
    );
}

/// Mobs that recomputed recently are only delayed; the others recompute: one batch of
/// blocks along all the paths.
#[test]
fn recent_paths_are_delayed_and_the_others_recomputed() {
    let world = World {
        reach: 12,
        blocked: None,
        recent: |tunnel| tunnel % 2 == 0,
        in_air: |_| false,
    };
    let (level, ids) = same_as_single(&world, |level| fill_tunnels(level, &[3, 8, 12], stone()));
    for (tunnel, nav) in (0..).zip(mobs(&level, &ids)) {
        if tunnel % 2 == 0 {
            assert!(
                nav.has_delayed_recomputation && nav.time_last_recompute == NOW - 5,
                "mob {tunnel}"
            );
        } else {
            assert_eq!(nav.time_last_recompute, NOW, "mob {tunnel}");
        }
    }
}

/// A mob in the air cannot update its path (`recomputePath`: `!canUpdatePath()`): a block on
/// its path only delays the recomputation; the mobs on the ground recompute.
#[test]
fn paths_of_mobs_in_the_air_are_delayed() {
    let world = World {
        reach: 12,
        blocked: None,
        recent: |_| false,
        in_air: |tunnel| tunnel % 2 == 0,
    };
    let (level, ids) = same_as_single(&world, |level| fill_tunnels(level, &[8], stone()));
    for (tunnel, nav) in (0..).zip(mobs(&level, &ids)) {
        if tunnel % 2 == 0 {
            assert!(
                nav.has_delayed_recomputation && nav.time_last_recompute == 0,
                "mob {tunnel}"
            );
        } else {
            assert_eq!(nav.time_last_recompute, NOW, "mob {tunnel}");
        }
    }
}

/// The blocks of one explosion over the tunnels are one batch: it opens some paths and closes
/// none, in the explosion's random order.
#[test]
fn an_explosion_changes_the_paths_like_its_blocks_one_by_one() {
    let world = World {
        reach: 14,
        blocked: Some(6),
        recent: |tunnel| tunnel == 3,
        in_air: |_| false,
    };
    let (level, ids) = same_as_single(&world, |level| {
        // In the tunnel at z 4, in front of its block.
        let center = Vec3::new(5.5, f64::from(Y) + 0.5, 4.5);
        level.explode(None, None, center, 4.0, BlockInteraction::Destroy);
        level.finish_explosion();
    });
    assert!(
        level.block(BlockPos::new(6, Y, 4)).is_air(),
        "the explosion broke the blocked tunnel"
    );
    assert!(
        mobs(&level, &ids).any(|n| n.time_last_recompute == NOW),
        "a path recomputed"
    );
}

#[test]
fn path_fall_distance_keeps_the_player_target_during_packet_handling() {
    let mut level = crate::level::tests::flat_level();
    level.spawner_env.difficulty = crate::rules::Difficulty::Easy;
    let pos = Vec3::new(1.5, f64::from(Y), 1.5);
    let network_ids = std::sync::Arc::clone(level.network_ids_arc());
    let player = level.entities.spawn_player(
        &network_ids,
        123,
        pos,
        hybrid_world::entity::Rotation::default(),
        crate::state::PlayerData::placeholder(),
    );
    let mut husk = MobData::new(Kind::Husk, 1);
    husk.health = 19.0;
    husk.target = Some(player);
    let id = crate::mob::spawn::add_mob(&mut level, husk, pos, 0.0, SpawnReason::Natural);
    let distance = |level: &mut Level| {
        crate::level::mob_env::with_mob_env(level, |level, ents, env, cx| {
            crate::mob::living::max_fall_distance(&Tick {
                level,
                ents,
                env,
                cx,
                id,
            })
        })
    };
    assert_eq!(distance(&mut level), 7);
    let mut players = level.entities.lend_players();
    let data = players.get_mut(0).expect("player");
    level.begin_path_target_loan();
    level.update_lent_path_target(player, data);
    assert_eq!(distance(&mut level), 7);
    data.game_mode = hybrid_config::GameMode::Creative;
    level.update_lent_path_target(player, data);
    assert_eq!(distance(&mut level), 3);
    data.game_mode = hybrid_config::GameMode::Survival;
    level.entities.restore_players(players);
    assert_eq!(distance(&mut level), 7);
    level.end_path_target_loan();
}
