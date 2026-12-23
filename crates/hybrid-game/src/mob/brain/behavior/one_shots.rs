//! One-shot behaviours (`BehaviorBuilder` triggers) and their helpers.

use crate::actions::{Game, RidingActions};

use super::super::memory::MemoryType as M;
use super::super::{MemValue, Tick, Tracker, WalkTarget, brain, brain_ref, sensing};
use super::{
    Behavior, FamBehavior, StrollMode, alive, can_attack, closer_than, dist_sqr, entity_pos,
    for_manhattan, holding_non_melee_weapon, is_alive, living_from_uuid, set_walk_and_look,
    swing_for_attack, tracker_pos, within_attack_range,
};
use crate::mob::{Kind, nav, randompos};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

/// `Animal.canMate(other)`: another animal of the same kind, both in love.
pub(super) fn can_mate(t: &Tick<'_, '_>, other: EntityId) -> bool {
    let me = t.mob_ref();
    let Some(o) = t.ents.mob(other) else {
        return false;
    };
    other != t.id
        && o.kind == me.kind
        && me.in_love > 0
        && o.in_love > 0
        && crate::mob::fam::brainy::can_mate(me, o)
}

/// `AnimalMakeLove.findValidBreedPartner`.
pub(super) fn find_breed_partner(t: &mut Tick<'_, '_>, partner: Kind) -> Option<EntityId> {
    sensing::visible_find_closest(t, |t, id| {
        t.ents.mob(id).is_some_and(|m| {
            m.kind == partner && !m.brain.as_deref().is_some_and(|b| b.has(M::IsPanicking))
        }) && can_mate(t, id)
    })
}

pub(super) fn one_shot(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::InteractWithDoor {
            last_node,
            cooldown,
        } => crate::mob::fam::village::ai::door(t, last_node, cooldown),
        Behavior::StartAttacking { cond, finder } => {
            if cond.is_some_and(|c| !c(t)) {
                return false;
            }
            let Some(target) = finder(t) else {
                return false;
            };
            if !can_attack(t, target) {
                return false;
            }
            let b = brain(t);
            b.set(M::AttackTarget, MemValue::Entity(target));
            b.erase(M::CantReachWalkTargetSince);
            true
        }
        Behavior::StopAttackingIfTargetInvalid {
            stop_when,
            on_erased,
            tired,
        } => {
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return false;
            };
            let tired_out = *tired
                && brain_ref(t)
                    .long(M::CantReachWalkTargetSince)
                    .is_some_and(|since| now - since > 200);
            let valid = can_attack(t, target)
                && !tired_out
                && is_alive(t, target)
                && !stop_when.is_some_and(|f| f(t, target));
            if !valid {
                if let Some(f) = on_erased {
                    f(t, target);
                }
                if alive(t) {
                    brain(t).erase(M::AttackTarget);
                }
            }
            true
        }
        Behavior::WalkToAttackTarget { speed, speed_fn } => {
            let speed = &speed_fn.map_or(*speed, |f| f(t));
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return false;
            };
            let visible = brain_ref(t).has(M::NearestVisibleLivingEntities)
                && sensing::visible_contains(t, target);
            if visible && within_attack_range(t, target, 1) {
                brain(t).erase(M::WalkTarget);
            } else {
                let b = brain(t);
                b.set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
                b.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::entity(target, *speed, 0)),
                );
            }
            true
        }
        Behavior::MeleeAttack { cond, cooldown } => {
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return false;
            };
            if cond.is_some_and(|c| !c(t))
                || holding_non_melee_weapon(t)
                || !crate::mob::goals::within_melee_range(t, target)
                || !sensing::visible_contains(t, target)
            {
                return false;
            }
            brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
            swing_for_attack(t);
            crate::mob::combat::mob_attack(t.level.game_data(), t, target);
            if alive(t) {
                brain(t).set_with_expiry(
                    M::AttackCoolingDown,
                    MemValue::Bool(true),
                    i64::from(*cooldown),
                );
            }
            true
        }
        Behavior::LookAtEntity { filter, max_dist } => {
            let max_sqr = f64::from(*max_dist * *max_dist);
            let filter = *filter;
            let me = t.id;
            let target = sensing::visible_find_closest(t, |t, id| {
                filter.is_none_or(|f| f(t, id))
                    && in_look_range(t, id, max_sqr)
                    && !t.ents.passengers_of(me).contains(&id)
            });
            match target {
                Some(id) => {
                    brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(id, true)));
                    true
                }
                None => false,
            }
        }
        Behavior::LookAtEntitySometimes {
            filter,
            max_dist,
            min,
            max,
            ticks,
        } => {
            let max_sqr = f64::from(*max_dist * *max_dist);
            let filter = *filter;
            let target = sensing::visible_find_closest(t, |t, id| {
                filter.is_none_or(|f| f(t, id)) && in_look_range(t, id, max_sqr)
            });
            let Some(id) = target else {
                return false;
            };
            // `Ticker.tickDownAndCheck` with the level random.
            if *ticks == 0 {
                *ticks = t.env.random.next_int_between_inclusive(*min, *max) - 1;
                return false;
            }
            *ticks -= 1;
            if *ticks != 0 {
                return false;
            }
            brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(id, true)));
            true
        }
        _ => one_shot_locomotion(t, b, now),
    }
}

fn in_look_range(t: &Tick<'_, '_>, id: EntityId, max_sqr: f64) -> bool {
    t.ents
        .look_candidate(id)
        .is_some_and(|(_, pos)| t.pos().distance_to_sqr(pos) <= max_sqr)
}

/// `one_shot` continued: strolling, following and memory copies.
#[inline]
fn one_shot_locomotion(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::Stroll { speed, h, v, mode } => {
            let in_water = t.mob_ref().fluids.in_water();
            let pos = match *mode {
                StrollMode::Land { from_water } => {
                    if !from_water && in_water {
                        return false;
                    }
                    randompos::land_pos(t, *h, *v)
                }
                StrollMode::Swim => {
                    if !in_water {
                        return false;
                    }
                    swim_pos(t)
                }
                StrollMode::Fly => {
                    // `getTargetFlyPos`: within a quarter turn of the view direction.
                    let rot = t.core().rot();
                    let dir = randompos::view_vector(rot.x_rot, rot.y_head_rot);
                    let half = f64::from(std::f32::consts::FRAC_PI_2);
                    randompos::air_and_water_pos(t, *h, *v, -2, dir.x, dir.z, half)
                }
            };
            brain(t).set_opt(
                M::WalkTarget,
                pos.map(|p| MemValue::Walk(WalkTarget::at(p, *speed, 0))),
            );
            true
        }
        Behavior::WalkToLookTarget {
            cond,
            speed,
            close,
            speed_fn,
        } => {
            if cond.is_some_and(|c| !c(t)) {
                return false;
            }
            let speed = &speed_fn.map_or(*speed, |f| f(t));
            let Some(look) = brain_ref(t).look_target() else {
                return false;
            };
            brain(t).set(
                M::WalkTarget,
                MemValue::Walk(WalkTarget {
                    target: look,
                    speed: *speed,
                    close_enough: *close,
                }),
            );
            true
        }
        Behavior::BabyFollowAdult {
            min,
            max,
            speed,
            memory,
            target_eye,
            speed_fn,
        } => {
            if !t.mob_ref().baby {
                return false;
            }
            let speed = &speed_fn.map_or(*speed, |f| f(t));
            let Some(adult) = brain_ref(t).entity(*memory) else {
                return false;
            };
            if closer_than(t, adult, f64::from(*max + 1)) && !closer_than(t, adult, f64::from(*min))
            {
                let b = brain(t);
                b.set(
                    M::LookTarget,
                    MemValue::Look(Tracker::Entity {
                        id: adult,
                        track_eye: true,
                        target_eye: *target_eye,
                    }),
                );
                b.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget {
                        target: Tracker::Entity {
                            id: adult,
                            track_eye: *target_eye,
                            target_eye: *target_eye,
                        },
                        speed: *speed,
                        close_enough: *min - 1,
                    }),
                );
                true
            } else {
                false
            }
        }
        Behavior::BecomePassive { duration, .. } => {
            let b = brain(t);
            b.set_with_expiry(M::Pacified, MemValue::Bool(true), i64::from(*duration));
            b.erase(M::AttackTarget);
            true
        }
        Behavior::EraseMemoryIf { cond, memory } => {
            if cond(t) {
                if alive(t) {
                    brain(t).erase(*memory);
                }
                true
            } else {
                false
            }
        }
        Behavior::CopyMemoryWithExpiry {
            cond,
            source,
            target,
            min,
            max,
        } => {
            if !cond(t) {
                return false;
            }
            let Some(v) = brain_ref(t).get(*source).cloned() else {
                return false;
            };
            let ttl = t.env.random.next_int_between_inclusive(*min, *max);
            brain(t).set_with_expiry(*target, v, i64::from(ttl));
            true
        }
        _ => one_shot_items_and_avoid(t, b, now),
    }
}

/// `one_shot` continued: wanted items, walking away, anger and finding land.
#[inline]
fn one_shot_items_and_avoid(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::GoToWantedItem {
            cond,
            speed,
            max_dist,
            ..
        } => {
            if brain_ref(t).has(M::ItemPickupCooldownTicks) || cond.is_some_and(|c| !c(t)) {
                return false;
            }
            let (pos, look, target) = match brain_ref(t).get(M::NearestVisibleWantedItem) {
                Some(MemValue::Entity(id)) => {
                    let Some(pos) = entity_pos(t, *id) else {
                        return false;
                    };
                    (pos, Tracker::entity(*id, true), Tracker::entity(*id, false))
                }
                Some(MemValue::Vec3(pos)) => (*pos, Tracker::item_eye(*pos), Tracker::at(*pos)),
                _ => return false,
            };
            let range = f64::from(*max_dist);
            if t.pos().distance_to_sqr(pos) >= range * range || !t.mob_ref().can_pick_up_loot {
                return false;
            }
            let b = brain(t);
            b.set(M::LookTarget, MemValue::Look(look));
            b.set(
                M::WalkTarget,
                MemValue::Walk(WalkTarget {
                    target,
                    speed: *speed,
                    close_enough: 0,
                }),
            );
            true
        }
        Behavior::WalkAwayFrom {
            memory,
            speed,
            distance,
            interrupt,
        } => {
            let current = brain_ref(t).walk_target();
            if current.is_some() && !*interrupt {
                return false;
            }
            let avoid = match brain_ref(t).get(*memory) {
                Some(MemValue::Pos(p)) => randompos::bottom_center(*p),
                Some(MemValue::Entity(e)) => {
                    let Some(p) = entity_pos(t, *e) else {
                        return false;
                    };
                    p
                }
                _ => return false,
            };
            let me = t.pos();
            let d = f64::from(*distance);
            if me.distance_to_sqr(avoid) >= d * d {
                return false;
            }
            if let Some(w) = current
                && w.speed == *speed
                && let Some(cur) = tracker_pos(t, &w.target)
            {
                let cd = Vec3::new(cur.x - me.x, cur.y - me.y, cur.z - me.z);
                let ad = Vec3::new(avoid.x - me.x, avoid.y - me.y, avoid.z - me.z);
                if cd.x * ad.x + cd.y * ad.y + cd.z * ad.z < 0.0 {
                    return false;
                }
            }
            for _ in 0..10 {
                if let Some(p) = randompos::land_pos_away(t, 0.0, 16.0, 7, avoid) {
                    brain(t).set(M::WalkTarget, MemValue::Walk(WalkTarget::at(p, *speed, 0)));
                    break;
                }
            }
            true
        }
        Behavior::StopBeingAngryIfTargetDead => {
            let Some(uuid) = brain_ref(t).uuid(M::AngryAt) else {
                return false;
            };
            if let Some(id) = living_from_uuid(t, uuid) {
                let dead = t
                    .ents
                    .mob(id)
                    .map(crate::state::MobData::is_dead_or_dying)
                    .or_else(|| t.ents.player(id).map(|p| p.survival.is_dead_or_dying()))
                    .unwrap_or(false);
                let is_player = t.ents.player(id).is_some();
                if dead
                    && (!is_player || t.env.rules.bool(crate::rules::Rule::FORGIVE_DEAD_PLAYERS))
                {
                    brain(t).erase(M::AngryAt);
                }
            }
            true
        }
        Behavior::TryFindLand {
            range,
            speed,
            next_ok,
        } => {
            if !crate::mob::is_water(t.level.block(t.block_pos())) {
                return false;
            }
            if now < *next_ok {
                *next_ok = now + 60;
                return true;
            }
            let me = t.block_pos();
            let mut found = None;
            for_manhattan(me, *range, *range, |p| {
                if p.x == me.x && p.z == me.z {
                    return false;
                }
                let state = t.level.block(p);
                if !state.fluid_state().is_empty() || !state.collision_shape().is_empty() {
                    return false;
                }
                let below = t.level.block(BlockPos::new(p.x, p.y - 1, p.z));
                if below.misc().sturdy_full & 2 == 0 {
                    return false;
                }
                found = Some(p);
                true
            });
            if let Some(p) = found {
                let b = brain(t);
                b.set(M::LookTarget, MemValue::Look(Tracker::block(p)));
                b.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::block(p, *speed, 1)),
                );
            }
            *next_ok = now + 60;
            true
        }
        _ => one_shot_water_and_poi(t, b, now),
    }
}

/// `one_shot` continued: finding water, POI strolls and interaction targets.
#[inline]
fn one_shot_water_and_poi(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::TryFindWater {
            range,
            speed,
            next_ok,
        } => {
            if crate::physics::is_water_source(t.level.block(t.block_pos())) {
                return false;
            }
            if now < *next_ok {
                *next_ok = now + 22;
                return true;
            }
            let me = t.block_pos();
            let pos = t.pos();
            let mut found = None;
            for_manhattan(me, *range, *range, |p| {
                if p.x == me.x && p.z == me.z {
                    return false;
                }
                let state = t.level.block(p);
                if !(crate::physics::is_water_source(state)
                    && state.block().name().ends_with("water"))
                {
                    return false;
                }
                if t.level.block(BlockPos::new(p.x, p.y + 1, p.z)).is_air() {
                    found = Some(p);
                    return true;
                }
                let c = randompos::bottom_center(p);
                let center = Vec3::new(c.x, c.y + 0.5, c.z);
                if found.is_none() && center.distance_to_sqr(pos) >= 1.5 * 1.5 {
                    found = Some(p);
                }
                false
            });
            if let Some(p) = found {
                let b = brain(t);
                b.set(M::LookTarget, MemValue::Look(Tracker::block(p)));
                b.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::block(p, *speed, 0)),
                );
            }
            *next_ok = now + 40;
            true
        }
        Behavior::StrollToPoi {
            memory,
            speed,
            close,
            max_dist,
            next_ok,
        } => {
            let Some(MemValue::GlobalPos(g)) = brain_ref(t).get(*memory).cloned() else {
                return false;
            };
            let c = g.pos;
            let center = Vec3::new(
                f64::from(c.x) + 0.5,
                f64::from(c.y) + 0.5,
                f64::from(c.z) + 0.5,
            );
            let max = f64::from(*max_dist);
            if *g.dimension != *t.env.dimension || center.distance_to_sqr(t.pos()) >= max * max {
                return false;
            }
            if now <= *next_ok {
                return true;
            }
            brain(t).set(
                M::WalkTarget,
                MemValue::Walk(WalkTarget::block(c, *speed, *close)),
            );
            *next_ok = now + 80;
            true
        }
        Behavior::StrollAroundPoi {
            memory,
            speed,
            max_dist,
            next_ok,
        } => {
            let Some(MemValue::GlobalPos(g)) = brain_ref(t).get(*memory).cloned() else {
                return false;
            };
            let c = g.pos;
            let center = Vec3::new(
                f64::from(c.x) + 0.5,
                f64::from(c.y) + 0.5,
                f64::from(c.z) + 0.5,
            );
            let max = f64::from(*max_dist);
            if *g.dimension != *t.env.dimension || center.distance_to_sqr(t.pos()) >= max * max {
                return false;
            }
            if now <= *next_ok {
                return true;
            }
            let p = randompos::land_pos(t, 8, 6);
            brain(t).set_opt(
                M::WalkTarget,
                p.map(|p| MemValue::Walk(WalkTarget::at(p, *speed, 1))),
            );
            *next_ok = now + 180;
            true
        }
        Behavior::InteractWith {
            filter,
            range,
            memory,
            speed,
            stop,
        } => {
            let filter = *filter;
            let r_sqr = f64::from(*range * *range);
            if sensing::visible_find_closest(t, filter).is_none() {
                return false;
            }
            if let Some(id) =
                sensing::visible_find_closest(t, |t, id| dist_sqr(t, id) <= r_sqr && filter(t, id))
            {
                let b = brain(t);
                b.set(*memory, MemValue::Entity(id));
                b.set(M::LookTarget, MemValue::Look(Tracker::entity(id, true)));
                b.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::entity(id, *speed, *stop)),
                );
            }
            true
        }
        _ => one_shot_misc(t, b, now),
    }
}

/// `one_shot` continued: look/interact, target locations, riding and family behaviours.
#[inline]
fn one_shot_misc(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::SetLookAndInteract { filter, range } => {
            let filter = *filter;
            let r_sqr = f64::from(*range * *range);
            let Some(id) =
                sensing::visible_find_closest(t, |t, id| dist_sqr(t, id) <= r_sqr && filter(t, id))
            else {
                return false;
            };
            let b = brain(t);
            b.set(M::InteractionTarget, MemValue::Entity(id));
            b.set(M::LookTarget, MemValue::Look(Tracker::entity(id, true)));
            true
        }
        Behavior::GoToTargetLocation {
            memory,
            close,
            speed,
        } => {
            let Some(loc) = brain_ref(t).pos(*memory) else {
                return false;
            };
            let me = t.block_pos();
            let c = f64::from(*close);
            if loc.dist_sqr(me) >= c * c {
                let r = &mut *t.env.random;
                let dx = r.next_int_bounded(3) - 1;
                let dz = r.next_int_bounded(3) - 1;
                let near = BlockPos::new(loc.x + dx, loc.y, loc.z + dz);
                set_walk_and_look(t, Tracker::block(near), *speed, *close);
            }
            true
        }
        Behavior::BackUpIfTooClose { distance, speed } => {
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return false;
            };
            if !(closer_than(t, target, f64::from(*distance))
                && sensing::visible_contains(t, target))
            {
                return false;
            }
            brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
            t.move_ctl().strafe(-*speed, 0.0);
            let rot = t.core().rot();
            let mut r = rot;
            r.y_rot = nav::rotate_if_necessary(rot.y_rot, rot.y_head_rot, 0.0);
            t.core_mut().set_rot(r);
            true
        }
        Behavior::Mount { speed } => {
            if t.ents.vehicle_of(t.id).is_some() {
                return false;
            }
            let Some(vehicle) = brain_ref(t).entity(M::RideTarget) else {
                return false;
            };
            if closer_than(t, vehicle, 1.0) {
                // `startRiding`: `canRide` (the boarding cooldown) and `canAddPassenger`.
                let me = t.id;
                Game::start_riding(t.ents, t.env, me, vehicle, false);
            } else {
                let b = brain(t);
                b.set(
                    M::LookTarget,
                    MemValue::Look(Tracker::entity(vehicle, true)),
                );
                b.set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::entity(vehicle, *speed, 1)),
                );
            }
            true
        }
        Behavior::Dismount {
            max_dist,
            dont_ride_if,
        } => {
            let current = t.ents.vehicle_of(t.id);
            let target = brain_ref(t).entity(M::RideTarget);
            let Some(vehicle) = current.or(target) else {
                return false;
            };
            let valid = is_alive(t, vehicle) && closer_than(t, vehicle, f64::from(*max_dist));
            if valid && !dont_ride_if(t, vehicle) {
                return false;
            }
            // `stopRiding`: off at the dismount location.
            let me = t.id;
            Game::stop_riding(t.ents, t.env, me);
            brain(t).erase(M::RideTarget);
            true
        }
        Behavior::Fam(FamBehavior::Brainy(f)) => {
            crate::mob::fam::brainy::behavior_trigger(t, f, now)
        }
        Behavior::Fam(FamBehavior::Mount(f)) => crate::mob::fam::mount::behavior_trigger(t, f, now),
        Behavior::Fam(FamBehavior::Village(f)) => {
            crate::mob::fam::village::behavior_trigger(t, f, now)
        }
        Behavior::Fam(FamBehavior::Warden(f)) => {
            crate::mob::boss::warden::ai::behavior_trigger(t, f, now)
        }
        _ => false,
    }
}

/// `RandomStroll.getTargetSwimPos`.
fn swim_pos(t: &mut Tick<'_, '_>) -> Option<Vec3> {
    const TIERS: [(i32, i32); 6] = [(1, 1), (3, 3), (5, 5), (6, 5), (7, 7), (10, 7)];
    let mut fallback: Option<Vec3> = None;
    let mut target = None;
    for (h, v) in TIERS {
        target = match fallback {
            None => randompos::swimmable_pos(t, h, v),
            Some(f) => {
                // `position().add(position().vectorTo(fallback).normalize().multiply(h, v, h))`.
                let p = t.pos();
                let n = (f - p).normalize();
                Some(Vec3::new(
                    p.x + n.x * f64::from(h),
                    p.y + n.y * f64::from(v),
                    p.z + n.z * f64::from(h),
                ))
            }
        };
        let restrict = randompos::mob_restricted(t, f64::from(h));
        let Some(tp) = target else {
            return fallback;
        };
        let block = BlockPos::containing(tp.x, tp.y, tp.z);
        if t.level.block(block).fluid_state().is_empty()
            || randompos::is_restricted(t, restrict, block)
        {
            return fallback;
        }
        fallback = target;
    }
    target
}
