//! Spear use goal of zombies.

use crate::actions::{Game, SpearActions};

use crate::mob::goals;
use crate::mob::nav;
use crate::mob::{Kind, Tick, kinds, randompos};
use hybrid_base::Vec3;

pub use crate::state::mob::fam::undead::zombies::spear::SpearUse;

impl SpearUse {
    /// `SpearUseGoal(mob, charging, repositioning, approachDistance, targetInRangeRadius)`.
    pub fn new(charge: f64, reposition: f64, approach: f32, in_range: f32) -> SpearUse {
        SpearUse {
            charge_speed: charge,
            reposition_speed: reposition,
            approach_sqr: approach * approach,
            in_range_sqr: in_range * in_range,
            active: false,
            engage_time: -1,
            fleeing_time: -1,
            away: None,
            done: false,
        }
    }
}

/// `SpearUseGoal.MAX_FLEEING_TIME` (`reducedTickDelay(100)`).
const SPEAR_MAX_FLEEING_TIME: i32 = 50;

/// `ableToAttack`: a target and a kinetic weapon in the main hand.
fn spear_able(t: &Tick<'_, '_>) -> bool {
    t.target().is_some() && Game::mob_holds_kinetic(t.mob_ref())
}

pub(super) fn spear_can_use(t: &Tick<'_, '_>) -> bool {
    spear_able(t) && t.mob_ref().using_item < 0
}

pub(super) fn spear_can_continue(t: &Tick<'_, '_>, s: &SpearUse) -> bool {
    s.active && !s.done && spear_able(t)
}

pub(super) fn spear_start(t: &mut Tick<'_, '_>, s: &mut SpearUse) {
    goals::set_aggressive(t, true);
    // `state = new SpearUseState()`.
    s.active = true;
    s.engage_time = -1;
    s.fleeing_time = -1;
    s.away = None;
    s.done = false;
}

pub(super) fn spear_stop(t: &mut Tick<'_, '_>, s: &mut SpearUse) {
    t.nav().stop();
    goals::set_aggressive(t, false);
    s.active = false;
    crate::mob::projectile::stop_using_item(t);
}

pub(super) fn spear_tick(t: &mut Tick<'_, '_>, s: &mut SpearUse) {
    if !s.active {
        return;
    }
    let Some(target) = t.target() else {
        return;
    };
    let Some(o) = t.other(target) else {
        return;
    };
    let p = t.pos();
    let dist_sqr = p.distance_to_sqr(o.pos);
    let mut root = t.id;
    while let Some(v) = t.ents.vehicle_of(root) {
        root = v;
    }
    // `chargeSpeedModifier` of the mob at the bottom of the stack the zombie rides.
    let speed = match t.ents.mob(root).map(|m| m.kind) {
        Some(Kind::ZombieHorse) if root != t.id => 1.4_f32,
        Some(Kind::CamelHusk) if root != t.id => 4.0,
        _ => 1.0,
    };
    let speed = f64::from(speed);
    let mount = if t.ents.vehicle_of(t.id).is_some() {
        2.0
    } else {
        0.0
    };
    kinds::look_at_entity(t, o, 30.0, 30.0);
    t.mob()
        .look
        .set_look_at(Vec3::new(o.pos.x, o.eye_y, o.pos.z), 30.0, 30.0);
    if s.engage_time < 0 {
        if dist_sqr > f64::from(s.approach_sqr) {
            nav::move_to_entity(t, o.pos, 1, speed * s.reposition_speed);
            return;
        }
        s.engage_time = goals::reduced(Game::mob_use_duration(t.mob_ref()));
        crate::mob::projectile::start_using_item(t);
    }
    // `tickAndCheckEngagement`.
    if s.engage_time > 0 {
        s.engage_time -= 1;
        if s.engage_time == 0 {
            crate::mob::projectile::stop_using_item(t);
            let d = dist_sqr.sqrt();
            s.away = randompos::land_pos_away(
                t,
                (9.0 + mount - d).max(0.0),
                (11.0 + mount - d).max(1.0),
                7,
                o.pos,
            );
            s.fleeing_time = 1;
        }
    }
    // `tickAndCheckFleeing`.
    if s.fleeing_time > 0 {
        s.fleeing_time += 1;
        if s.fleeing_time > SPEAR_MAX_FLEEING_TIME {
            s.done = true;
            return;
        }
    }
    if let Some(away) = s.away {
        nav::move_to_pos(t, away, speed * s.reposition_speed);
        if t.nav_ref().is_done() {
            if s.fleeing_time > 0 {
                s.done = true;
                return;
            }
            s.away = None;
        }
    } else {
        nav::move_to_entity(t, o.pos, 1, speed * s.charge_speed);
        if dist_sqr < f64::from(s.in_range_sqr) || t.nav_ref().is_done() {
            let d = dist_sqr.sqrt();
            s.away = randompos::land_pos_away(t, 6.0 + mount - d, 7.0 + mount - d, 7, o.pos);
        }
    }
}

/// `LivingEntity.updatingUsingItem` of the zombies (they only use spears): the use counts up
/// and the spear damages what it touches; another item in the hand stops the use.
pub fn spear_use_tick(t: &mut Tick<'_, '_>) {
    if t.mob_ref().using_item < 0 {
        return;
    }
    if !Game::mob_holds_kinetic(t.mob_ref()) {
        crate::mob::projectile::stop_using_item(t);
        return;
    }
    let m = t.mob();
    m.using_item += 1;
    let used = m.using_item - 1;
    Game::spear_mob_use_tick(t, used);
}

// --- Tick -------------------------------------------------------------------------------
