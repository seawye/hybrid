//! Piglin behaviours: requirements, checks, start, tick, stop and triggers.

use crate::actions::{CrossbowActions, Game, SpearActions};

use super::super::hoglin::with_other;
use super::super::{state, state_mut};
use super::{
    Behavior, broadcast_anger_target, crossbow_use_tick, dont_hunt_for_a_while, has_crossbow,
    loved_by, set_anger_target, spear_able, spear_target, stop_holding_off_hand,
};
use crate::item::EquipmentSlot;
use crate::mob::brain::behavior::{self as bh, Shape};
use crate::mob::brain::memory::MemoryStatus as S;
use crate::mob::brain::{
    self, MemValue, MemoryStatus, MemoryType as M, Tracker, brain_ref, sensing,
};
use crate::mob::{Kind, MobData, Tick, nav, randompos};
use crate::rules::Rule;
use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;

pub fn duration(b: &Behavior) -> (i32, i32) {
    match b {
        Behavior::CrossbowAttack { .. } => (1200, 1200),
        Behavior::SpearRetreat { .. } => (100, 100),
        _ => (60, 60),
    }
}

pub fn shape(b: &Behavior) -> Shape {
    match b {
        Behavior::CrossbowAttack { .. }
        | Behavior::SpearApproach { .. }
        | Behavior::SpearAttack { .. }
        | Behavior::SpearRetreat { .. } => Shape::Timed,
        _ => Shape::OneShot,
    }
}

pub fn requirements(b: &Behavior) -> &'static [(M, MemoryStatus)] {
    match b {
        Behavior::StopHoldingItemIfNoLongerAdmiring => &[(M::AdmiringItem, S::ValueAbsent)],
        Behavior::StartAdmiringItemIfSeen { .. } => &[
            (M::NearestVisibleWantedItem, S::ValuePresent),
            (M::AdmiringItem, S::ValueAbsent),
            (M::AdmiringDisabled, S::ValueAbsent),
            (M::DisableWalkToAdmireItem, S::ValueAbsent),
        ],
        Behavior::StartCelebratingIfTargetDead { .. } => &[
            (M::AttackTarget, S::ValuePresent),
            (M::AngryAt, S::Registered),
            (M::CelebrateLocation, S::ValueAbsent),
            (M::Dancing, S::Registered),
        ],
        Behavior::StartHuntingHoglin => &[
            (M::NearestVisibleHuntableHoglin, S::ValuePresent),
            (M::AngryAt, S::ValueAbsent),
            (M::HuntedRecently, S::ValueAbsent),
            (M::NearestVisibleAdultPiglins, S::Registered),
        ],
        Behavior::RememberIfHoglinWasKilled => &[
            (M::AttackTarget, S::ValuePresent),
            (M::HuntedRecently, S::Registered),
        ],
        Behavior::StopAdmiringIfItemTooFarAway { .. } => &[
            (M::AdmiringItem, S::ValuePresent),
            (M::NearestVisibleWantedItem, S::Registered),
        ],
        Behavior::StopAdmiringIfTired { .. } => &[
            (M::AdmiringItem, S::ValuePresent),
            (M::NearestVisibleWantedItem, S::ValuePresent),
            (M::TimeTryingToReachAdmireItem, S::Registered),
            (M::DisableWalkToAdmireItem, S::Registered),
        ],
        Behavior::BabyRideBabyHoglin { .. } => &[
            (M::NearestVisibleBabyHoglin, S::ValuePresent),
            (M::RideTarget, S::ValueAbsent),
        ],
        Behavior::CrossbowAttack { .. } => &[
            (M::LookTarget, S::Registered),
            (M::AttackTarget, S::ValuePresent),
        ],
        Behavior::SpearApproach { .. } => &[(M::SpearStatus, S::ValueAbsent)],
        Behavior::SpearAttack { .. } | Behavior::SpearRetreat { .. } => {
            &[(M::SpearStatus, S::ValuePresent)]
        }
    }
}

pub fn no_timeout(b: &Behavior) -> bool {
    matches!(
        b,
        Behavior::SpearApproach { .. } | Behavior::SpearAttack { .. }
    )
}

/// `SpearAttack.SpearStatus` values in `SPEAR_STATUS`.
const APPROACH: i32 = 0;
const CHARGING: i32 = 1;
const RETREAT: i32 = 2;

pub fn check(b: &mut Behavior, t: &mut Tick<'_, '_>) -> bool {
    let using = t.mob_ref().using_item >= 0;
    match b {
        Behavior::CrossbowAttack { .. } => crossbow_usable(t),
        Behavior::SpearApproach { .. } => spear_able(t) && !using,
        Behavior::SpearAttack { .. } => {
            brain_ref(t).int(M::SpearStatus).unwrap_or(APPROACH) == CHARGING
                && spear_able(t)
                && !using
        }
        Behavior::SpearRetreat { .. } => {
            if !spear_able(t) || using {
                return false;
            }
            if brain_ref(t).int(M::SpearStatus).unwrap_or(APPROACH) != RETREAT {
                return false;
            }
            let Some(target) = spear_target(t) else {
                return false;
            };
            let Some(tp) = bh::entity_pos(t, target) else {
                return false;
            };
            let mount = if t.ents.vehicle_of(t.id).is_some() {
                2.0
            } else {
                0.0
            };
            let d = bh::dist_sqr(t, target).sqrt();
            let away = randompos::land_pos_away(
                t,
                (9.0 + mount - d).max(0.0),
                (11.0 + mount - d).max(1.0),
                7,
                tp,
            );
            match away {
                Some(a) => {
                    brain::brain(t).set(M::SpearFleeingPosition, MemValue::Vec3(a));
                    true
                }
                None => false,
            }
        }
        _ => true,
    }
}

/// `CrossbowAttack.checkExtraStartConditions`.
fn crossbow_usable(t: &mut Tick<'_, '_>) -> bool {
    let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
        return false;
    };
    has_crossbow(t)
        && brain_ref(t).has(M::NearestVisibleLivingEntities)
        && sensing::visible_contains(t, target)
        && bh::within_attack_range(t, target, 0)
}

pub fn can_still_use(b: &mut Behavior, t: &mut Tick<'_, '_>, _now: i64) -> bool {
    match b {
        Behavior::CrossbowAttack { .. } => brain_ref(t).has(M::AttackTarget) && crossbow_usable(t),
        Behavior::SpearApproach { distance_sqr, .. } => {
            spear_able(t)
                && spear_target(t).is_some_and(|tg| bh::dist_sqr(t, tg) > f64::from(*distance_sqr))
        }
        Behavior::SpearAttack { .. } => {
            brain_ref(t).int(M::SpearEngageTime).unwrap_or(0) > 0 && spear_able(t)
        }
        Behavior::SpearRetreat { .. } => {
            let b = brain_ref(t);
            b.int(M::SpearFleeingTime).unwrap_or(100) < 100
                && b.has(M::SpearFleeingPosition)
                && !t.nav_ref().is_done()
                && spear_able(t)
        }
        _ => false,
    }
}

pub fn start(b: &mut Behavior, t: &mut Tick<'_, '_>, _now: i64) {
    match b {
        Behavior::SpearApproach { .. } => {
            super::super::set_aggressive(t, true);
            brain::brain(t).set(M::SpearStatus, MemValue::Int(APPROACH));
        }
        Behavior::SpearAttack { .. } => {
            super::super::set_aggressive(t, true);
            // `KineticWeapon.computeDamageUseDuration` of the spear.
            let duration = Game::mob_use_duration(t.mob_ref());
            let b = brain::brain(t);
            b.set(M::SpearEngageTime, MemValue::Int(duration));
            b.erase(M::SpearChargePosition);
            crate::mob::projectile::start_using_item(t);
        }
        Behavior::SpearRetreat { .. } => {
            super::super::set_aggressive(t, true);
            brain::brain(t).set(M::SpearFleeingTime, MemValue::Int(0));
        }
        _ => {}
    }
}

pub fn tick(b: &mut Behavior, t: &mut Tick<'_, '_>, _now: i64) {
    match b {
        Behavior::CrossbowAttack { state, delay } => {
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return;
            };
            brain::brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
            match *state {
                0 => {
                    crate::mob::projectile::start_using_item(t);
                    *state = 1;
                    set_charging(t, true);
                }
                1 => {
                    if t.mob_ref().using_item < 0 {
                        *state = 0;
                    }
                    let pull = t.mob_ref().using_item;
                    let weapon = t.mob_ref().equipment.get(Game::mob_hand(t.mob_ref()));
                    let weapon = weapon.clone();
                    if pull
                        >= Game::charge_duration(t.level.game_data(), &weapon, &mut t.mob().random)
                    {
                        // `releaseUsingItem`: one more use tick (the load), then it stops.
                        crossbow_use_tick(t, pull);
                        crate::mob::projectile::stop_using_item(t);
                        *state = 2;
                        *delay = 20 + t.mob().random.next_int_bounded(20);
                        set_charging(t, false);
                    }
                }
                2 => {
                    *delay -= 1;
                    if *delay == 0 {
                        *state = 3;
                    }
                }
                _ => {
                    crate::mob::fam::perform_ranged_attack(t, target, 1.0);
                    *state = 0;
                }
            }
        }
        Behavior::SpearApproach { speed, .. } => {
            let Some(target) = spear_target(t) else {
                return;
            };
            brain::brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
            if let Some(tp) = bh::entity_pos(t, target) {
                nav::move_to_entity(t, tp, 1, *speed);
            }
        }
        Behavior::SpearAttack {
            charge,
            reposition,
            radius_sqr,
        } => {
            let Some(target) = spear_target(t) else {
                return;
            };
            let d_sqr = bh::dist_sqr(t, target);
            let mount = if t.ents.vehicle_of(t.id).is_some() {
                2.0
            } else {
                0.0
            };
            let engage = brain_ref(t).int(M::SpearEngageTime).unwrap_or(0) - 1;
            {
                let b = brain::brain(t);
                b.set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
                b.set(M::SpearEngageTime, MemValue::Int(engage));
            }
            if let Some(away) = brain_ref(t).vec3(M::SpearChargePosition) {
                nav::move_to_pos(t, away, *reposition);
                if t.nav_ref().is_done() {
                    brain::brain(t).erase(M::SpearChargePosition);
                }
            } else if let Some(tp) = bh::entity_pos(t, target) {
                nav::move_to_entity(t, tp, 1, *charge);
                if d_sqr < f64::from(*radius_sqr) || t.nav_ref().is_done() {
                    let d = d_sqr.sqrt();
                    let away = randompos::land_pos_away(t, 6.0 + mount - d, 7.0 + mount - d, 7, tp);
                    brain::brain(t).set_opt(M::SpearChargePosition, away.map(MemValue::Vec3));
                }
            }
        }
        Behavior::SpearRetreat { speed } => {
            let Some(target) = spear_target(t) else {
                return;
            };
            let time = brain_ref(t).int(M::SpearFleeingTime).unwrap_or(0) + 1;
            {
                let b = brain::brain(t);
                b.set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
                b.set(M::SpearFleeingTime, MemValue::Int(time));
            }
            if let Some(flee) = brain_ref(t).vec3(M::SpearFleeingPosition) {
                nav::move_to_pos(t, flee, *speed);
            }
        }
        _ => {}
    }
}

pub fn stop(b: &mut Behavior, t: &mut Tick<'_, '_>, _now: i64) {
    match b {
        Behavior::CrossbowAttack { state, .. } => {
            crate::mob::projectile::stop_using_item(t);
            if has_crossbow(t) {
                set_charging(t, false);
            }
            *state = 0;
        }
        Behavior::SpearApproach { .. } => {
            t.nav().stop();
            brain::brain(t).set(M::SpearStatus, MemValue::Int(CHARGING));
        }
        Behavior::SpearAttack { .. } => {
            t.nav().stop();
            crate::mob::projectile::stop_using_item(t);
            let b = brain::brain(t);
            b.erase(M::SpearChargePosition);
            b.erase(M::SpearEngageTime);
            b.set(M::SpearStatus, MemValue::Int(RETREAT));
        }
        Behavior::SpearRetreat { .. } => {
            t.nav().stop();
            super::super::set_aggressive(t, false);
            crate::mob::projectile::stop_using_item(t);
            let b = brain::brain(t);
            b.erase(M::SpearFleeingTime);
            b.erase(M::SpearFleeingPosition);
            b.erase(M::SpearStatus);
        }
        _ => {}
    }
}

fn set_charging(t: &mut Tick<'_, '_>, on: bool) {
    if state(t.mob_ref()).charging_crossbow != on {
        state_mut(t.mob()).charging_crossbow = on;
        t.core_mut().mark_data_dirty();
    }
}

pub fn trigger(b: &mut Behavior, t: &mut Tick<'_, '_>, _now: i64) -> bool {
    match b {
        Behavior::StopHoldingItemIfNoLongerAdmiring => {
            let off = t.mob_ref().equipment.get(EquipmentSlot::OffHand);
            if off.is_empty() || crate::blocking::blocks_attacks(off).is_some() {
                return false;
            }
            stop_holding_off_hand(t, true);
            true
        }
        Behavior::StartAdmiringItemIfSeen { duration } => {
            let Some(item) = brain_ref(t).entity(M::NearestVisibleWantedItem) else {
                return false;
            };
            if !t
                .ents
                .item(item)
                .is_some_and(|d| loved_by(t.level.game_data(), t.mob_ref(), &d.stack))
            {
                return false;
            }
            brain::brain(t).set_with_expiry(
                M::AdmiringItem,
                MemValue::Bool(true),
                i64::from(*duration),
            );
            true
        }
        Behavior::StartCelebratingIfTargetDead { duration } => {
            start_celebrating_if_target_dead(t, *duration)
        }
        Behavior::StartHuntingHoglin => {
            if t.mob_ref().baby {
                return false;
            }
            let others = brain_ref(t)
                .entities(M::NearestVisibleAdultPiglins)
                .to_vec();
            let any_hunted = others.iter().any(|&o| {
                t.ents
                    .mob(o)
                    .and_then(|m| m.brain.as_deref())
                    .is_some_and(|b| b.has(M::HuntedRecently))
            });
            if any_hunted {
                return false;
            }
            let Some(target) = brain_ref(t).entity(M::NearestVisibleHuntableHoglin) else {
                return false;
            };
            set_anger_target(t, target);
            dont_hunt_for_a_while(t);
            broadcast_anger_target(t, target);
            for o in others {
                with_other(t, o, dont_hunt_for_a_while);
            }
            true
        }
        Behavior::RememberIfHoglinWasKilled => {
            let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
                return false;
            };
            if t.ents
                .mob(target)
                .is_some_and(|m| m.kind == Kind::Hoglin && m.is_dead_or_dying())
            {
                dont_hunt_for_a_while(t);
            }
            true
        }
        Behavior::StopAdmiringIfItemTooFarAway { distance } => {
            if !t.mob_ref().equipment.get(EquipmentSlot::OffHand).is_empty() {
                return false;
            }
            let range = f64::from(*distance);
            let near = match brain_ref(t).get(M::NearestVisibleWantedItem) {
                Some(&MemValue::Entity(item)) => bh::closer_than(t, item, range),
                // The item left the world at this position.
                Some(&MemValue::Vec3(pos)) => t.pos().distance_to_sqr(pos) < range * range,
                _ => false,
            };
            if near {
                return false;
            }
            brain::brain(t).erase(M::AdmiringItem);
            true
        }
        Behavior::StopAdmiringIfTired { max, disable } => {
            if !t.mob_ref().equipment.get(EquipmentSlot::OffHand).is_empty() {
                return false;
            }
            let b = brain::brain(t);
            match b.int(M::TimeTryingToReachAdmireItem) {
                None => b.set(M::TimeTryingToReachAdmireItem, MemValue::Int(0)),
                Some(time) if time > *max => {
                    b.erase(M::AdmiringItem);
                    b.erase(M::TimeTryingToReachAdmireItem);
                    b.set_with_expiry(
                        M::DisableWalkToAdmireItem,
                        MemValue::Bool(true),
                        i64::from(*disable),
                    );
                }
                Some(time) => b.set(M::TimeTryingToReachAdmireItem, MemValue::Int(time + 1)),
            }
            true
        }
        Behavior::BabyRideBabyHoglin { ticks } => {
            if !t.mob_ref().baby {
                return false;
            }
            // `Ticker(RIDE_START_INTERVAL).tickDownAndCheck` with the level random.
            let ready = if *ticks == 0 {
                *ticks = t.env.random.next_int_between_inclusive(200, 800) - 1;
                false
            } else {
                *ticks -= 1;
                *ticks == 0
            };
            if !ready {
                return false;
            }
            let Some(hoglin) = brain_ref(t).entity(M::NearestVisibleBabyHoglin) else {
                return false;
            };
            let ttl = t.env.random.next_int_between_inclusive(200, 600);
            brain::brain(t).set_with_expiry(
                M::RideTarget,
                MemValue::Entity(hoglin),
                i64::from(ttl),
            );
            true
        }
        _ => false,
    }
}

/// `StartCelebratingIfTargetDead`: dance and celebrate at a dead target, then forget it.
fn start_celebrating_if_target_dead(t: &mut Tick<'_, '_>, duration: i32) -> bool {
    let Some(target) = brain_ref(t).entity(M::AttackTarget) else {
        return false;
    };
    let dead = t
        .ents
        .mob(target)
        .map(MobData::is_dead_or_dying)
        .or_else(|| t.ents.player(target).map(|p| p.survival.is_dead_or_dying()))
        .unwrap_or(true);
    if !dead {
        return false;
    }
    let hoglin = t.ents.mob(target).is_some_and(|m| m.kind == Kind::Hoglin);
    // `wantsToDance`: a thread local random seeded with the game time.
    let dance = hoglin && {
        let mut r = hybrid_base::random::LegacyRandom::new(t.game_time());
        r.next_float() < 0.1
    };
    let pos = bh::entity_pos(t, target).map(|p| BlockPos::containing(p.x, p.y, p.z));
    let is_player = t.ents.player(target).is_some();
    let forgive = t.env.rules.bool(Rule::FORGIVE_DEAD_PLAYERS);
    let b = brain::brain(t);
    if dance {
        b.set_with_expiry(M::Dancing, MemValue::Bool(true), i64::from(duration));
    }
    if let Some(pos) = pos {
        b.set_with_expiry(
            M::CelebrateLocation,
            MemValue::Pos(pos),
            i64::from(duration),
        );
    }
    if !is_player || forgive {
        b.erase(M::AttackTarget);
        b.erase(M::AngryAt);
    }
    true
}

// --- Data ---------------------------------------------------------------------------------
