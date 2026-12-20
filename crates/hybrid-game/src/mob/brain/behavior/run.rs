//! Running behaviours: start checks, ticking and stopping.

use super::super::memory::MemoryType as M;
use super::super::{MemValue, Tick, Tracker, WalkTarget, brain, brain_ref, sensing};
use super::{
    Behavior, FamBehavior, PanicMode, alive, can_mate, closer_than, dist_sqr, find_breed_partner,
    is_alive, lock_gaze_and_walk_to_each_other, other_brain, tracker_block, tracker_pos,
    tracker_visible,
};
use crate::mob::{Kind, nav, randompos};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};

pub(super) fn check_extra(t: &mut Tick<'_, '_>, b: &mut Behavior) -> bool {
    match b {
        Behavior::Swim { .. } => {
            let f = t.mob_ref().fluids;
            let threshold = crate::mob::living::fluid_jump_threshold(t);
            f.water_height > threshold || f.in_lava()
        }
        Behavior::MoveToTargetSink {
            cooldown,
            has_path,
            last_target,
            speed,
        } => {
            if *cooldown > 0 {
                *cooldown -= 1;
                return false;
            }
            let Some(walk) = brain_ref(t).walk_target() else {
                return false;
            };
            let reached = reached_target(t, &walk);
            if !reached && try_compute_path(t, &walk, has_path, speed) {
                *last_target = tracker_block(t, &walk.target);
                true
            } else {
                let b = brain(t);
                b.erase(M::WalkTarget);
                if reached {
                    b.erase(M::CantReachWalkTargetSince);
                }
                false
            }
        }
        Behavior::AnimalPanic { causes, .. } => {
            let hurt = match brain_ref(t).get(M::HurtBy) {
                Some(MemValue::Damage(kind, _)) => t.env.types.is(*kind, *causes),
                _ => false,
            };
            // `CamelPanic`: not while a mob rides a camel husk (`isMobControlled`).
            let mob_controlled = t.mob_ref().kind == Kind::CamelHusk
                && t.ents
                    .passengers_of(t.id)
                    .first()
                    .is_some_and(|&p| t.ents.mob(p).is_some());
            (hurt || brain_ref(t).has(M::IsPanicking)) && !mob_controlled
        }
        Behavior::AnimalMakeLove { partner, .. } => {
            let partner = *partner;
            t.mob_ref().in_love > 0 && find_breed_partner(t, partner).is_some()
        }
        Behavior::Fam(FamBehavior::Brainy(f)) => crate::mob::fam::brainy::behavior_check(t, f),
        Behavior::Fam(FamBehavior::Mount(f)) => crate::mob::fam::mount::behavior_check(t, f),
        Behavior::Fam(FamBehavior::Village(f)) => crate::mob::fam::village::behavior_check(t, f),
        Behavior::Fam(FamBehavior::Warden(f)) => crate::mob::boss::warden::ai::behavior_check(t, f),
        _ => true,
    }
}

pub(super) fn can_still_use(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::Swim { .. } => check_extra(t, b),
        Behavior::LookAtTargetSink => {
            let Some(tr) = brain_ref(t).look_target() else {
                return false;
            };
            tracker_visible(t, &tr)
        }
        Behavior::MoveToTargetSink {
            has_path,
            last_target,
            ..
        } => {
            if !*has_path || last_target.is_none() {
                return false;
            }
            let walk = brain_ref(t).walk_target();
            let spectator = walk
                .and_then(|w| w.target.entity_id())
                .and_then(|id| t.ents.player(id))
                .is_some_and(crate::state::PlayerData::unseen);
            !t.nav_ref().is_done() && walk.is_some_and(|w| !reached_target(t, &w)) && !spectator
        }
        Behavior::CountDownCooldown(m) => brain_ref(t).int(*m).is_some_and(|v| v > 0),
        Behavior::AnimalPanic { .. } => true,
        Behavior::AnimalMakeLove {
            partner, spawn_at, ..
        } => {
            let Some(target) = brain_ref(t).entity(M::BreedTarget) else {
                return false;
            };
            if t.ents.mob(target).map(|m| m.kind) != Some(*partner) {
                return false;
            }
            is_alive(t, target)
                && can_mate(t, target)
                && sensing::entity_is_visible(t, target)
                && now <= *spawn_at
                && !brain_ref(t).has(M::IsPanicking)
                && !t
                    .ents
                    .mob(target)
                    .and_then(|m| m.brain.as_deref())
                    .is_some_and(|b| b.has(M::IsPanicking))
        }
        Behavior::FollowTemptation { .. } => {
            let b = brain_ref(t);
            b.has(M::TemptingPlayer) && !b.has(M::BreedTarget) && !b.has(M::IsPanicking)
        }
        Behavior::Fam(FamBehavior::Brainy(f)) => {
            crate::mob::fam::brainy::behavior_can_still_use(t, f, now)
        }
        Behavior::Fam(FamBehavior::Mount(f)) => {
            crate::mob::fam::mount::behavior_can_still_use(t, f, now)
        }
        Behavior::Fam(FamBehavior::Village(f)) => {
            crate::mob::fam::village::behavior_can_still_use(t, f, now)
        }
        Behavior::Fam(FamBehavior::Warden(f)) => {
            crate::mob::boss::warden::ai::behavior_can_still_use(t, f, now)
        }
        _ => false,
    }
}

pub(super) fn start(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::MoveToTargetSink { speed, .. } => {
            let speed = *speed;
            brain(t).set(M::Path, MemValue::Unit);
            let path = t.mob().goal_path.take();
            nav::move_to_path(t, path, f64::from(speed));
        }
        Behavior::AnimalPanic { on_start, .. } => {
            if let Some(f) = on_start {
                f(t);
            }
            let b = brain(t);
            b.set(M::IsPanicking, MemValue::Bool(true));
            b.erase(M::WalkTarget);
            t.nav().stop();
        }
        Behavior::AnimalMakeLove {
            partner,
            speed,
            close,
            spawn_at,
            on_start,
        } => {
            if let Some(f) = on_start {
                f(t);
            }
            let Some(p) = find_breed_partner(t, *partner) else {
                return;
            };
            let me = t.id;
            brain(t).set(M::BreedTarget, MemValue::Entity(p));
            other_brain(t, p, |b| b.set(M::BreedTarget, MemValue::Entity(me)));
            lock_gaze_and_walk_to_each_other(t, p, *speed, *close);
            let d = 60 + t.mob().random.next_int_bounded(50);
            *spawn_at = now + i64::from(d);
        }
        Behavior::FollowTemptation {
            on_start: Some(f), ..
        } => f(t),
        Behavior::RandomLookAround {
            min,
            max,
            max_yaw,
            min_pitch,
            max_pitch,
        } => {
            let y_rot = t.core().rot().y_rot;
            let r = &mut t.mob().random;
            let pitch =
                (r.next_float() * (*max_pitch - *min_pitch) + *min_pitch).clamp(-90.0, 90.0);
            let rotation = hybrid_base::math::wrap_degrees_f(
                y_rot + 2.0 * r.next_float() * *max_yaw - *max_yaw,
            );
            let cooldown = r.next_int_between_inclusive(*min, *max);
            let dir = direction_from_rotation(pitch, rotation);
            let p = t.pos();
            let eye = Vec3::new(p.x, t.eye_y(), p.z);
            let b = brain(t);
            b.set(
                M::LookTarget,
                MemValue::Look(Tracker::at(Vec3::new(
                    eye.x + dir.x,
                    eye.y + dir.y,
                    eye.z + dir.z,
                ))),
            );
            b.set(M::GazeCooldownTicks, MemValue::Int(cooldown));
        }
        Behavior::Fam(FamBehavior::Brainy(f)) => crate::mob::fam::brainy::behavior_start(t, f, now),
        Behavior::Fam(FamBehavior::Mount(f)) => crate::mob::fam::mount::behavior_start(t, f, now),
        Behavior::Fam(FamBehavior::Village(f)) => {
            crate::mob::fam::village::behavior_start(t, f, now);
        }
        Behavior::Fam(FamBehavior::Warden(f)) => {
            crate::mob::boss::warden::ai::behavior_start(t, f, now);
        }
        _ => {}
    }
}

/// `Vec3.directionFromRotation(xRot, yRot)`.
pub fn direction_from_rotation(x_rot: f32, y_rot: f32) -> Vec3 {
    use hybrid_base::math::{cos, sin};
    let rad = std::f64::consts::PI / 180.0;
    let ycos = cos(-f64::from(y_rot) * rad - std::f64::consts::PI);
    let ysin = sin(-f64::from(y_rot) * rad - std::f64::consts::PI);
    let xcos = -cos(-f64::from(x_rot) * rad);
    let xsin = sin(-f64::from(x_rot) * rad);
    Vec3::new(
        f64::from(ysin * xcos),
        f64::from(xsin),
        f64::from(ycos * xcos),
    )
}

pub(super) fn tick(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::Swim { chance } => {
            if t.mob().random.next_float() < *chance {
                t.mob().jump = true;
            }
        }
        Behavior::LookAtTargetSink => {
            if let Some(tr) = brain_ref(t).look_target()
                && let Some(p) = tracker_pos(t, &tr)
            {
                nav::look_at(t, p);
            }
        }
        Behavior::MoveToTargetSink {
            has_path,
            last_target,
            speed,
            ..
        } => {
            let nav_has = t.nav_ref().path.is_some();
            if nav_has != *has_path
                || matches!(brain_ref(t).get(M::Path), Some(MemValue::ReplacedPath(_)))
            {
                *has_path = nav_has;
                if nav_has {
                    brain(t).set(M::Path, MemValue::Unit);
                } else {
                    brain(t).erase(M::Path);
                }
            }
            if nav_has && let Some(last) = *last_target {
                let Some(walk) = brain_ref(t).walk_target() else {
                    return;
                };
                let Some(pos) = tracker_block(t, &walk.target) else {
                    return;
                };
                if pos.dist_sqr(last) > 4.0 && try_compute_path(t, &walk, has_path, speed) {
                    *last_target = Some(pos);
                    let mut again = *b;
                    start(t, &mut again, now);
                    *b = again;
                }
            }
        }
        Behavior::CountDownCooldown(m) => {
            if let Some(v) = brain_ref(t).int(*m) {
                brain(t).set(*m, MemValue::Int(v - 1));
            }
        }
        Behavior::AnimalPanic { speed, mode, .. } => {
            if t.nav_ref().is_done()
                && let Some(p) = panic_pos(t, *mode)
            {
                brain(t).set(M::WalkTarget, MemValue::Walk(WalkTarget::at(p, *speed, 0)));
            }
        }
        Behavior::AnimalMakeLove {
            speed,
            close,
            spawn_at,
            ..
        } => {
            let Some(partner) = brain_ref(t).entity(M::BreedTarget) else {
                return;
            };
            lock_gaze_and_walk_to_each_other(t, partner, *speed, *close);
            if closer_than(t, partner, 3.0) && now >= *spawn_at {
                if !crate::mob::fam::brainy::custom_breed(t, partner) {
                    crate::mob::animal::breed(t.level, t.ents, t.env, t.id, partner);
                }
                if alive(t) {
                    brain(t).erase(M::BreedTarget);
                }
                other_brain(t, partner, |b| b.erase(M::BreedTarget));
            }
        }
        Behavior::FollowTemptation {
            speed,
            close,
            look_eyes,
            close_fn,
            ..
        } => {
            let Some(player) = brain_ref(t).entity(M::TemptingPlayer) else {
                return;
            };
            brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(player, true)));
            let close = close_fn.map_or(*close, |f| f(t));
            if dist_sqr(t, player) < close * close {
                brain(t).erase(M::WalkTarget);
            } else {
                let s = speed(t);
                brain(t).set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget {
                        target: Tracker::Entity {
                            id: player,
                            track_eye: *look_eyes,
                            target_eye: *look_eyes,
                        },
                        speed: s,
                        close_enough: 2,
                    }),
                );
            }
        }
        Behavior::Fam(FamBehavior::Brainy(f)) => crate::mob::fam::brainy::behavior_tick(t, f, now),
        Behavior::Fam(FamBehavior::Mount(f)) => crate::mob::fam::mount::behavior_tick(t, f, now),
        Behavior::Fam(FamBehavior::Village(f)) => {
            crate::mob::fam::village::behavior_tick(t, f, now);
        }
        Behavior::Fam(FamBehavior::Warden(f)) => {
            crate::mob::boss::warden::ai::behavior_tick(t, f, now);
        }
        _ => {}
    }
}

pub(super) fn stop(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::LookAtTargetSink => brain(t).erase(M::LookTarget),
        Behavior::MoveToTargetSink {
            cooldown, has_path, ..
        } => {
            let walk = brain_ref(t).walk_target();
            if let Some(w) = walk
                && !reached_target(t, &w)
                && t.nav_ref().is_stuck
            {
                *cooldown = t.env.random.next_int_bounded(40);
            }
            t.nav().stop();
            let b = brain(t);
            b.erase(M::WalkTarget);
            b.erase(M::Path);
            *has_path = false;
            t.mob().goal_path = None;
        }
        Behavior::CountDownCooldown(m) => brain(t).erase(*m),
        Behavior::AnimalPanic { .. } => brain(t).erase(M::IsPanicking),
        Behavior::AnimalMakeLove { spawn_at, .. } => {
            let b = brain(t);
            b.erase(M::BreedTarget);
            b.erase(M::WalkTarget);
            b.erase(M::LookTarget);
            *spawn_at = 0;
        }
        Behavior::FollowTemptation { .. } => {
            let b = brain(t);
            b.set(M::TemptationCooldownTicks, MemValue::Int(100));
            b.erase(M::WalkTarget);
            b.erase(M::LookTarget);
        }
        Behavior::Fam(FamBehavior::Brainy(f)) => crate::mob::fam::brainy::behavior_stop(t, f, now),
        Behavior::Fam(FamBehavior::Mount(f)) => crate::mob::fam::mount::behavior_stop(t, f, now),
        Behavior::Fam(FamBehavior::Village(f)) => {
            crate::mob::fam::village::behavior_stop(t, f, now);
        }
        Behavior::Fam(FamBehavior::Warden(f)) => {
            crate::mob::boss::warden::ai::behavior_stop(t, f, now);
        }
        _ => {}
    }
}

/// `MoveToTargetSink.reachedTarget`: within the close enough Manhattan distance.
fn reached_target(t: &Tick<'_, '_>, walk: &WalkTarget) -> bool {
    tracker_block(t, &walk.target).is_some_and(|p| {
        let me = t.block_pos();
        (p.x - me.x).abs() + (p.y - me.y).abs() + (p.z - me.z).abs() <= walk.close_enough
    })
}

/// `MoveToTargetSink.tryComputePath`; the path is kept in the mob's `goal_path`.
fn try_compute_path(
    t: &mut Tick<'_, '_>,
    walk: &WalkTarget,
    has_path: &mut bool,
    speed: &mut f32,
) -> bool {
    let Some(target) = tracker_block(t, &walk.target) else {
        return false;
    };
    let path = nav::create_path_to(t, target, 0);
    *speed = walk.speed;
    let reached = reached_target(t, walk);
    let now = t.game_time();
    if reached {
        brain(t).erase(M::CantReachWalkTargetSince);
    } else {
        let can_reach = path.as_ref().is_some_and(|p| p.reached);
        let b = brain(t);
        if can_reach {
            b.erase(M::CantReachWalkTargetSince);
        } else if !b.has(M::CantReachWalkTargetSince) {
            b.set(M::CantReachWalkTargetSince, MemValue::Long(now));
        }
        if path.is_some() {
            t.mob().goal_path = path;
            *has_path = true;
            return true;
        }
        let towards = randompos::bottom_center(target);
        if let Some(step) = randompos::default_pos_towards(t, 10, 7, towards, randompos::half_pi())
        {
            let p = nav::create_path_to(t, BlockPos::containing(step.x, step.y, step.z), 0);
            let ok = p.is_some();
            t.mob().goal_path = p;
            *has_path = ok;
            return ok;
        }
    }
    t.mob().goal_path = path;
    *has_path = t.mob_ref().goal_path.is_some();
    false
}

/// `AnimalPanic.getPanicPos`: water nearby when burning, else a random position.
fn panic_pos(t: &mut Tick<'_, '_>, mode: PanicMode) -> Option<Vec3> {
    if t.mob_ref().is_on_fire()
        && let Some(w) = look_for_water(t)
    {
        return Some(randompos::bottom_center(w));
    }
    match mode {
        PanicMode::Land => randompos::land_pos(t, 5, 4),
        PanicMode::Fly(_) => randompos::default_pos(t, 5, 4),
    }
}

/// `AnimalPanic.lookForWater`: the nearest water by Manhattan distance (5 wide, 1 high).
fn look_for_water(t: &Tick<'_, '_>) -> Option<BlockPos> {
    let me = t.block_pos();
    if !t.level.block(me).collision_shape().is_empty() {
        return None;
    }
    let wide = t.core().dims().width.ceil() >= 2.0;
    let water = |p: BlockPos| crate::mob::is_water(t.level.block(p));
    let mut found = None;
    for_manhattan(me, 5, 1, |p| {
        if !water(p) {
            return false;
        }
        if wide {
            let s = BlockPos::new(p.x, p.y, p.z + 1);
            let e = BlockPos::new(p.x + 1, p.y, p.z);
            let se = BlockPos::new(p.x + 1, p.y, p.z + 1);
            if !(water(s) && water(e) && water(se)) {
                return false;
            }
        }
        found = Some(p);
        true
    });
    found
}

/// `BlockPos.withinBoxByManhattanDistance(center, h, v, h)` order: by increasing Manhattan
/// distance, x, then y, then z and its mirror; stops when `f` returns `true`.
pub fn for_manhattan(center: BlockPos, h: i32, v: i32, f: impl FnMut(BlockPos) -> bool) {
    manhattan_ordered(center, h, v, h, h + v + h, f);
}

/// `BlockPos.manhattanOrdered(origin, reachX, reachY, reachZ, maxDepth)`.
pub fn manhattan_ordered(
    center: BlockPos,
    rx: i32,
    ry: i32,
    rz: i32,
    max_depth: i32,
    mut f: impl FnMut(BlockPos) -> bool,
) {
    for d in 0..=max_depth {
        let mx = rx.min(d);
        for x in -mx..=mx {
            let my = ry.min(d - x.abs());
            for y in -my..=my {
                let z = d - x.abs() - y.abs();
                if z > rz {
                    continue;
                }
                if f(BlockPos::new(center.x + x, center.y + y, center.z + z)) {
                    return;
                }
                if z != 0 && f(BlockPos::new(center.x + x, center.y + y, center.z - z)) {
                    return;
                }
            }
        }
    }
}
