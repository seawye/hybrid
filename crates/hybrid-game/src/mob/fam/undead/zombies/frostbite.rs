//! Frostbites (`Frostbite`, a `RangedZombie`): zombies of the cold that throw ice balls at
//! range and freeze what they hit in melee.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use super::super::{Goal, goal, sound};
use super::zs_mut;
use crate::effect::{EffectInstance, MobEffect};
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::common::{self, CommonGoal, RangedIntervals};
use crate::mob::goals::{self, MeleeKind};
use crate::mob::missile::{MissileData, MissileKind};
use crate::mob::{EntityId, MobData, Tick, nav};
use crate::rules::Difficulty;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::item::ids as items;
use hybrid_data::names;

/// `getMaxRangedAttackDistance`.
const MAX_RANGED_DISTANCE: f32 = 16.0;

/// `Frostbite.addBehaviourGoals` (after `Zombie.registerGoals`' own goals).
pub(in crate::mob::fam::undead) fn register_goals(m: &mut MobData) {
    let g = &mut m.goals;
    let tg = &mut m.targets;
    g.add(8, goals::Goal::look_at_player(8.0));
    g.add(8, goals::Goal::random_look());
    g.add(
        1,
        goal(Goal::FrostbiteRanged(CommonGoal::ranged_with(
            1.0,
            RangedIntervals::Of(intervals),
            MAX_RANGED_DISTANCE,
            false,
        ))),
    );
    g.add(
        2,
        goals::Goal::melee_with_interval(MeleeKind::Zombie, 1.0, false, 30),
    );
    g.add(3, crate::mob::movement::MoveGoal::random_stroll(1.0, 120));
    tg.add(1, goals::Goal::hurt_by(true));
    tg.add(2, goals::Goal::nearest_player(true));
    tg.add(
        3,
        goals::Goal::Common(
            CommonGoal::nearest(10, false, common::villager).of_kinds(&common::VILLAGERS),
        ),
    );
    tg.add(
        3,
        goals::Goal::Common(
            CommonGoal::nearest(10, true, common::iron_golem).of_kinds(&common::IRON_GOLEMS),
        ),
    );
    tg.add(
        5,
        goals::Goal::Common(
            CommonGoal::nearest(10, true, common::baby_turtle_on_land).of_kinds(&common::TURTLES),
        ),
    );
}

/// `getRangedAttackIntervalMin` and `Max`: 20 to 40 ticks, on easy 60, on hard 15 to 30.
fn intervals(t: &Tick<'_, '_>) -> (i32, i32) {
    let (lo, hi) = match t.env.difficulty {
        Difficulty::Easy => (3.0_f32, 3.0_f32),
        Difficulty::Hard => (0.75, 1.5),
        Difficulty::Peaceful | Difficulty::Normal => (1.0, 2.0),
    };
    ((20.0 * lo) as i32, (20.0 * hi) as i32)
}

/// `populateDefaultEquipmentSlots`: an ice ball in a quarter of the spawns, no armor.
pub(super) fn populate_equipment(m: &mut MobData, random: &mut crate::mob::fam::SpawnRandom) {
    if random.next_float() > 0.75 {
        m.equipment.set(
            EquipmentSlot::MainHand,
            ItemStack::new(items::ICE_BALL.0, 1),
        );
    }
}

/// `RangedZombie.shouldDoRangedAttack`: with an ice ball in hand, a living target within 16
/// blocks; from 5 blocks on (3 while already throwing), or nearer when it is out of melee reach
/// and the path to it ends short of it.
fn should_do_ranged_attack(t: &mut Tick<'_, '_>) -> bool {
    if !t.mob_ref().equipment.holds(items::ICE_BALL.0) {
        return false;
    }
    let Some(target) = t.target() else {
        return false;
    };
    let Some(o) = t.other(target) else {
        return false;
    };
    let dist = goals::distance_sqr(t, o.pos);
    let max = MAX_RANGED_DISTANCE * MAX_RANGED_DISTANCE;
    if dist > f64::from(max) {
        return false;
    }
    let threshold = if super::zs(t.mob_ref()).is_some_and(|z| z.ranged) {
        9.0
    } else {
        25.0
    };
    if dist >= threshold {
        return true;
    }
    if goals::within_melee_range(t, target) {
        return false;
    }
    let target_block = BlockPos::containing(o.pos.x, o.pos.y, o.pos.z);
    let path = match t.nav_ref().path.clone() {
        Some(p) => Some(p),
        None => nav::create_path_to(t, target_block, 0),
    };
    path.is_some_and(|p| p.target == target_block && !p.reached)
}

pub(super) fn ranged_can_use(t: &mut Tick<'_, '_>, c: &mut CommonGoal) -> bool {
    common::can_use(t, c) && should_do_ranged_attack(t)
}

pub(super) fn ranged_can_continue(t: &mut Tick<'_, '_>, c: &mut CommonGoal) -> bool {
    common::can_continue(t, c) && should_do_ranged_attack(t)
}

pub(super) fn ranged_start(t: &mut Tick<'_, '_>, c: &mut CommonGoal) {
    common::start(t, c);
    goals::set_aggressive(t, true);
    zs_mut(t.mob()).ranged = true;
}

pub(super) fn ranged_stop(t: &mut Tick<'_, '_>, c: &mut CommonGoal) {
    common::stop(t, c);
    goals::set_aggressive(t, false);
    zs_mut(t.mob()).ranged = false;
}

/// `RangedZombie.performRangedAttack` and `Frostbite`'s swing: an ice ball from the eyes at the
/// lower third of the target, aimed higher by its gravity, with the throw sound.
pub fn frostbite_throw(t: &mut Tick<'_, '_>, target: EntityId) {
    let Some(o) = t.other(target) else {
        return;
    };
    let main = t.mob_ref().equipment.get(EquipmentSlot::MainHand).clone();
    let item = if !main.is_empty() && main.item == items::ICE_BALL.0 {
        main.with_count(1)
    } else {
        ItemStack::new(items::ICE_BALL.0, 1)
    };
    let p = t.pos();
    // `ThrowableItemProjectile(type, mob, level, stack)`: at the eyes, 0.1 lower.
    let start = Vec3::new(p.x, t.eye_y() - f64::from(0.1_f32), p.z);
    let xd = o.pos.x - p.x;
    let yd = o.pos.y + f64::from(o.height) * 0.333_333_333_333_333_3 - start.y;
    let zd = o.pos.z - p.z;
    let dist = (xd * xd + zd * zd).sqrt();
    // `getTrajectoryCorrectionFactor`: the gravity 0.03 times 4.
    let correction =
        crate::state::plugin_state::default_gravity(MissileKind::IceBall.type_id()) * 4.0;
    // `RangedAttackMob.rangedAttackUncertainty`.
    let uncertainty = (14 - t.env.difficulty as i32 * 4) as f32;
    let mut own = crate::mob::missile::new_projectile_random(&t.level.seeds);
    let (velocity, rot) = crate::mob::projectile::shoot(
        &mut own,
        Vec3::new(xd, yd + dist * correction, zd),
        1.6,
        uncertainty,
    );
    let mut data = MissileData::new(MissileKind::IceBall);
    *data.item = item;
    data.random_state = own.state();
    crate::mob::missile::spawn_shot(t, start, velocity, rot, data);
    let pitch = 0.4 / (t.mob().random.next_float() * 0.4 + 0.8);
    sound(t, names::sound_event::ENTITY_FROSTBITE_THROW, 1.0, pitch);
    crate::mob::brain::behavior::swing_for_attack(t);
}

/// `Frostbite.doHurtTarget`'s addition: a living target freezes for 3 seconds.
pub(super) fn freeze_target(t: &mut Tick<'_, '_>, target: EntityId) {
    if t.ents.mob(target).is_some() || t.ents.player(target).is_some() {
        let me = t.id;
        super::super::add_effect(
            t.level.game_data(),
            t.ents,
            target,
            EffectInstance::new(MobEffect::FREEZING, 60, 0),
            Some(me),
        );
    }
}
