//! Start, stop and tick of the goals, with melee and bow attacks.

use super::super::kinds::Kind;
use super::super::living::{self, has_line_of_sight};
use super::super::{Tick, animal, boss, combat, common, fam, kinds, nav, projectile, tame};
use super::{
    Goal, MeleeKind, alert, bow_power, closest_reason, distance_sqr, is_creative_or_spectator,
    other_pos, random_float, random_int, reduced, set_aggressive, set_target, set_target_why,
    within_melee_range,
};
use crate::hooks::codes::target_reason;
use alert::alert_others;
use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_data::names;

/// `start`.
pub(crate) fn start(t: &mut Tick<'_, '_>, g: &mut Goal) {
    if matches!(g, Goal::Melee { .. }) && t.mob_ref().kind == Kind::Fox {
        // `FoxMeleeAttackGoal.start`.
        fam::companion::fox::melee_start(t);
    }
    if t.mob_ref().kind == Kind::Fox {
        match g {
            // `FoxFollowParentGoal.start`.
            Goal::FollowParent { .. } => fam::companion::fox::clear_states(t),
            // `FoxBreedGoal.start`: both parents.
            Goal::Breed { partner, .. } => {
                fam::companion::fox::clear_states(t);
                if let Some(p) = *partner {
                    fam::companion::fox::clear_states_of(t.ents, p);
                }
            }
            _ => {}
        }
    }
    match g {
        Goal::Fam(f) => fam::goal_start(t, f),
        Goal::Common(c) => common::start(t, c),
        Goal::Wither(w) => boss::wither::goal_start(t, w),
        Goal::Panic { speed, pos } => {
            nav::move_to_pos(t, *pos, *speed);
        }
        Goal::Stroll { speed, wanted, .. } => {
            nav::move_to_pos(t, *wanted, *speed);
        }
        Goal::FleeSun { speed, wanted } => {
            nav::move_to_pos(t, *wanted, *speed);
        }
        Goal::LookAtPlayer { time, .. } => {
            let r = random_int(t, 40);
            *time = reduced(40 + r);
        }
        Goal::RandomLook { rel_x, rel_z, time } => {
            let rnd = std::f64::consts::TAU * t.mob().random.next_double();
            *rel_x = hybrid_base::jmath::cos(rnd);
            *rel_z = hybrid_base::jmath::sin(rnd);
            *time = 20 + random_int(t, 20);
        }
        Goal::Melee {
            speed,
            recalc,
            attack_in,
            raise_arm,
            ..
        } => {
            let path = t.mob().goal_path.take();
            nav::move_to_path(t, path, *speed);
            set_aggressive(t, true);
            *recalc = 0;
            *attack_in = 0;
            *raise_arm = 0;
        }
        Goal::Swell => {
            t.nav().stop();
        }
        Goal::Leap { target, .. } => {
            let Some(pos) = target.and_then(|id| other_pos(t, id)) else {
                return;
            };
            let Goal::Leap { yd, .. } = *g else {
                return;
            };
            let v = t.velocity();
            let p = t.pos();
            let mut d = Vec3::new(pos.x - p.x, 0.0, pos.z - p.z);
            if d.length_sqr() > 1.0e-7 {
                d = d.normalize() * 0.4 + v * 0.2;
            }
            t.set_velocity(Vec3::new(d.x, f64::from(yd), d.z));
        }
        Goal::RestrictSun => {
            t.mob().nav.avoid_sun = true;
        }
        Goal::Bow { .. } => set_aggressive(t, true),
        Goal::EatBlock { tick } => {
            *tick = reduced(40);
            let id = t.id;
            living::entity_event(t, id, living::event::EAT_GRASS);
            t.nav().stop();
        }
        Goal::FollowParent { recalc, .. } => *recalc = 0,
        Goal::Breed { .. }
        | Goal::Tempt { .. }
        | Goal::EndermanLeaveBlock
        | Goal::EndermanTakeBlock => {}
        Goal::SitWhenOrdered => {
            t.nav().stop();
            tame::set_in_sitting_pose(t, true);
        }
        Goal::FollowOwner { recalc, .. } => {
            *recalc = 0;
            t.mob().follow_water_free = true;
        }
        Goal::OwnerHurtBy {
            state,
            timestamp,
            found,
        } => {
            set_target_why(t, *found, target_reason::OWNER);
            state.unseen_ticks = 0;
            *timestamp = tame::owner_hurt_stamp(t, true);
        }
        Goal::OwnerHurt {
            state,
            timestamp,
            found,
        } => {
            set_target_why(t, *found, target_reason::OWNER);
            state.unseen_ticks = 0;
            *timestamp = tame::owner_hurt_stamp(t, false);
        }
        Goal::NearestTarget { state, found, .. } => {
            let reason = closest_reason(t, *found);
            set_target_why(t, *found, reason);
            state.unseen_ticks = 0;
        }
        Goal::HurtBy {
            state,
            timestamp,
            alert,
        } => {
            let by = t.mob_ref().last_hurt_by_mob;
            set_target_why(t, by, target_reason::RETALIATE);
            // `targetMob = mob.getTarget()`: none when the mob refused it (a creeper and a
            // goat) or a plugin cancelled it.
            state.target_mob = t.target();
            *timestamp = t.mob_ref().last_hurt_by_mob_time;
            state.unseen_memory = 300;
            if *alert && let Some(by) = by {
                alert_others(t, by);
            }
            state.unseen_ticks = 0;
        }
        Goal::EndermanFreeze { .. } => {
            t.nav().stop();
        }
        Goal::EndermanStare {
            aggro_time,
            teleport_time,
            ..
        } => {
            *aggro_time = reduced(5);
            *teleport_time = 0;
            // `setBeingStaredAt`: only `DATA_STARED_AT`; the screaming face (`DATA_CREEPY`)
            // comes with the target once the player kept staring for the aggro time (#699).
            kinds::set_stared_at(t, true);
        }
        Goal::Float => {}
        Goal::Guardian(g) => boss::guardian::goal_start(t, g),
    }
}

/// `getEntitiesOfClass(mob.getClass(), ...)` minus `toIgnoreAlert` of the alerting goals: a
/// zombie's class also takes in its subclasses husk, drowned and zombie villager (the
/// zombified piglin is ignored); the other alerting kinds have no subclasses.
pub(super) fn alerts_kind(kind: Kind, other: Kind) -> bool {
    other == kind
        || kind == Kind::Zombie
            && matches!(
                other,
                Kind::Husk | Kind::Frostbite | Kind::Drowned | Kind::ZombieVillager
            )
}

/// `stop`.
pub(crate) fn stop(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::Fam(f) => fam::goal_stop(t, f),
        Goal::Common(c) => common::stop(t, c),
        Goal::Wither(w) => boss::wither::goal_stop(t, w),
        Goal::Stroll { .. } => t.nav().stop(),
        Goal::LookAtPlayer { look_at, .. } => *look_at = None,
        Goal::Melee { .. } => {
            if let Some(target) = t.target()
                && is_creative_or_spectator(t, target)
            {
                set_target(t, None);
            }
            set_aggressive(t, false);
            t.nav().stop();
        }
        Goal::Swell => {}
        Goal::RestrictSun => t.mob().nav.avoid_sun = false,
        Goal::Bow {
            see_time,
            attack_time,
            ..
        } => {
            set_aggressive(t, false);
            *see_time = 0;
            *attack_time = -1;
            projectile::stop_using_item(t);
        }
        Goal::EatBlock { tick } => *tick = 0,
        Goal::Breed {
            partner, love_time, ..
        } => {
            *partner = None;
            *love_time = 0;
        }
        Goal::Tempt {
            player, calm_down, ..
        } => {
            *player = None;
            t.nav().stop();
            *calm_down = reduced(100);
        }
        Goal::SitWhenOrdered => tame::set_in_sitting_pose(t, false),
        Goal::FollowOwner { .. } => {
            t.nav().stop();
            t.mob().follow_water_free = false;
        }
        Goal::OwnerHurtBy { state, .. } | Goal::OwnerHurt { state, .. } => {
            set_target(t, None);
            state.target_mob = None;
        }
        Goal::FollowParent { parent, .. } => *parent = None,
        Goal::NearestTarget { state, .. } | Goal::HurtBy { state, .. } => {
            set_target(t, None);
            state.target_mob = None;
        }
        Goal::EndermanStare { state, pending, .. } => {
            *pending = None;
            set_target(t, None);
            state.target_mob = None;
            kinds::set_creepy(t, false);
        }
        Goal::Guardian(g) => boss::guardian::goal_stop(t, g),
        _ => {}
    }
}

/// `tick`.
pub(crate) fn tick(t: &mut Tick<'_, '_>, g: &mut Goal) {
    match g {
        Goal::Fam(f) => fam::goal_tick(t, f),
        Goal::Common(c) => common::tick(t, c),
        Goal::Wither(w) => boss::wither::goal_tick(t, w),
        Goal::Float => {
            if random_float(t) < 0.8 {
                t.mob().jump = true;
            }
        }
        Goal::LookAtPlayer { look_at, time, .. } => {
            if let Some(o) = look_at.and_then(|id| t.other(id)) {
                nav::look_at(t, Vec3::new(o.pos.x, o.eye_y, o.pos.z));
                *time -= 1;
            }
        }
        Goal::RandomLook { rel_x, rel_z, time } => {
            *time -= 1;
            let p = t.pos();
            let at = Vec3::new(p.x + *rel_x, t.eye_y(), p.z + *rel_z);
            nav::look_at(t, at);
        }
        Goal::Melee { .. } => melee_tick(t, g),
        Goal::Swell => {
            let target = t.target();
            let dir = match target.and_then(|id| t.other(id).map(|o| (id, o))) {
                Some((id, o)) => {
                    if distance_sqr(t, o.pos) > 49.0 || !has_line_of_sight(t, id) {
                        -1
                    } else {
                        1
                    }
                }
                None => -1,
            };
            kinds::set_swell_dir(t, dir);
        }
        Goal::Bow { .. } => bow_tick(t, g),
        Goal::EatBlock { tick } => {
            *tick = (*tick - 1).max(0);
            if let Some(s) = fam::classic::try_sheep_mut(t.mob()) {
                s.eat_animation = *tick;
            }
            if *tick == reduced(4) {
                kinds::eat_block(t);
            }
        }
        Goal::FollowParent {
            speed,
            parent,
            recalc,
        } => {
            *recalc -= 1;
            if *recalc <= 0 {
                *recalc = reduced(10);
                if let Some(pos) = parent.and_then(|id| other_pos(t, id)) {
                    nav::move_to_entity(t, pos, 1, *speed);
                }
            }
        }
        Goal::Breed {
            speed,
            partner,
            love_time,
        } => {
            let Some(p) = *partner else {
                return;
            };
            let Some(o) = t.other(p) else {
                return;
            };
            let x_max = kinds::max_head_x_rot(t.mob_ref());
            t.mob()
                .look
                .set_look_at(Vec3::new(o.pos.x, o.eye_y, o.pos.z), 10.0, x_max);
            nav::move_to_entity(t, o.pos, 1, *speed);
            *love_time += 1;
            if *love_time >= reduced(60) && distance_sqr(t, o.pos) < 9.0 {
                let id = t.id;
                animal::breed(t.level, t.ents, t.env, id, p);
            }
        }
        Goal::Tempt { speed, player, .. } => {
            let Some(o) = player.and_then(|p| t.other(p)) else {
                return;
            };
            // `getMaxHeadYRot() + 20`, `getMaxHeadXRot()`.
            let y_max = kinds::max_head_y_rot(t.mob_ref()) + 20.0;
            let x_max = kinds::max_head_x_rot(t.mob_ref());
            t.mob()
                .look
                .set_look_at(Vec3::new(o.pos.x, o.eye_y, o.pos.z), y_max, x_max);
            if distance_sqr(t, o.pos) < 6.25 {
                t.nav().stop();
            } else {
                nav::move_to_entity(t, o.pos, 1, *speed);
            }
        }
        Goal::EndermanLeaveBlock => kinds::enderman_leave_block(t),
        Goal::EndermanTakeBlock => kinds::enderman_take_block(t),
        Goal::FollowOwner { speed, recalc, .. } => tame::follow_tick(t, *speed, recalc),
        Goal::EndermanFreeze { target } => {
            if let Some(o) = target.and_then(|id| t.other(id)) {
                nav::look_at(t, Vec3::new(o.pos.x, o.eye_y, o.pos.z));
            }
        }
        Goal::EndermanStare {
            pending,
            aggro_time,
            teleport_time,
            state,
        } => {
            if t.target().is_none() {
                state.target_mob = None;
            }
            if let Some(id) = *pending {
                *aggro_time -= 1;
                if *aggro_time <= 0 {
                    // Screams and takes the player as its target.
                    set_target_why(t, Some(id), target_reason::CLOSEST_PLAYER);
                    state.target_mob = Some(id);
                    *pending = None;
                    kinds::play_sound(t, names::sound_event::ENTITY_ENDERMAN_STARE, 2.5, 1.0);
                }
            } else if let Some(target) = state.target_mob
                && t.ents.vehicle_of(t.id).is_none()
                && let Some(o) = t.other(target)
            {
                // Stared at up close it teleports away; far off it follows every 30 ticks.
                let dist = o.pos.distance_to_sqr(t.pos());
                if kinds::is_stared_at_by(t, target) {
                    if dist < 16.0
                        && crate::gameplay_actions::enderman_escape(
                            t.ents,
                            t.id,
                            crate::gameplay_actions::escape_reason::STARE,
                        )
                    {
                        let id = t.id;
                        kinds::teleport_randomly(t.level, t.ents, t.env, t.cx, id);
                    }
                    *teleport_time = 0;
                } else if dist > 256.0 {
                    let due = *teleport_time >= reduced(30);
                    *teleport_time += 1;
                    if due && kinds::teleport_towards(t, o.pos, o.eye_y) {
                        *teleport_time = 0;
                    }
                }
            }
        }
        Goal::Guardian(g) => boss::guardian::goal_tick(t, g),
        _ => {}
    }
}

fn melee_tick(t: &mut Tick<'_, '_>, g: &mut Goal) {
    let Goal::Melee {
        kind,
        speed,
        follow_unseen,
        interval,
        pathed,
        recalc,
        attack_in,
        raise_arm,
        ..
    } = g
    else {
        return;
    };
    let Some(target) = t.target() else {
        return;
    };
    let Some(o) = t.other(target) else {
        return;
    };
    t.mob()
        .look
        .set_look_at(Vec3::new(o.pos.x, o.eye_y, o.pos.z), 30.0, 30.0);
    *recalc = (*recalc - 1).max(0);
    let sees = *follow_unseen || has_line_of_sight(t, target);
    if sees
        && *recalc <= 0
        && (*pathed == Vec3::ZERO
            || o.pos.distance_to_sqr(*pathed) >= 1.0
            || random_float(t) < 0.05)
    {
        *pathed = o.pos;
        *recalc = 4 + random_int(t, 7);
        let d = distance_sqr(t, o.pos);
        if d > 1024.0 {
            *recalc += 10;
        } else if d > 256.0 {
            *recalc += 5;
        }
        if !nav::move_to_entity(t, o.pos, 0, *speed) {
            *recalc += 15;
        }
        // `adjustedTickDelay` of a goal that updates every tick.
    }
    *attack_in = (*attack_in - 1).max(0);
    if *attack_in <= 0 && within_melee_range(t, target) && has_line_of_sight(t, target) {
        *attack_in = *interval;
        // The foxes' and polar bears' own `checkAndPerformAttack` does not swing.
        if !matches!(t.mob_ref().kind, Kind::Fox | Kind::PolarBear) {
            crate::mob::brain::behavior::swing_for_attack(t);
        }
        combat::mob_attack(t.level.game_data(), t, target);
    }
    if !t.exists() {
        return;
    }
    if *kind == MeleeKind::Zombie {
        *raise_arm += 1;
        let up = *raise_arm >= 5 && *attack_in < *interval / 2;
        set_aggressive(t, up);
    }
}

fn bow_tick(t: &mut Tick<'_, '_>, g: &mut Goal) {
    let Goal::Bow {
        speed,
        interval_min,
        radius_sqr,
        attack_time,
        see_time,
        clockwise,
        backwards,
        strafing_time,
    } = g
    else {
        return;
    };
    let Some(target) = t.target() else {
        return;
    };
    let Some(o) = t.other(target) else {
        return;
    };
    let d = distance_sqr(t, o.pos);
    let sees = has_line_of_sight(t, target);
    if sees != (*see_time > 0) {
        *see_time = 0;
    }
    if sees {
        *see_time += 1;
    } else {
        *see_time -= 1;
    }
    let radius = f64::from(*radius_sqr);
    if d <= radius && *see_time >= 20 {
        t.nav().stop();
        *strafing_time += 1;
    } else {
        nav::move_to_entity(t, o.pos, 1, *speed);
        *strafing_time = -1;
    }
    if *strafing_time >= 20 {
        if random_float(t) < 0.3 {
            *clockwise = !*clockwise;
        }
        if random_float(t) < 0.3 {
            *backwards = !*backwards;
        }
        *strafing_time = 0;
    }
    if *strafing_time > -1 {
        if d > radius * f64::from(0.75_f32) {
            *backwards = false;
        } else if d < radius * f64::from(0.25_f32) {
            *backwards = true;
        }
        let fwd = if *backwards { -0.5 } else { 0.5 };
        let right = if *clockwise { 0.5 } else { -0.5 };
        t.move_ctl().strafe(fwd, right);
        if let Some(vehicle) =
            super::super::controlled_mob_vehicle(t.level.game_data(), t.ents, t.id)
        {
            kinds::look_at_entity_as(t, vehicle, o, 30.0, 30.0);
        }
        kinds::look_at_entity(t, o, 30.0, 30.0);
    } else {
        t.mob()
            .look
            .set_look_at(Vec3::new(o.pos.x, o.eye_y, o.pos.z), 30.0, 30.0);
    }
    let using = t.mob_ref().using_item;
    if using >= 0 {
        if !sees && *see_time < -60 {
            projectile::stop_using_item(t);
        } else if sees && using >= 20 {
            projectile::stop_using_item(t);
            projectile::skeleton_shoot(t, target, bow_power(using));
            *attack_time = *interval_min;
        }
    } else {
        *attack_time -= 1;
        if *attack_time <= 0 && *see_time >= -60 {
            projectile::start_using_item(t);
        }
    }
}
