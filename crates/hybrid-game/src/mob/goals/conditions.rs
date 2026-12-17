//! Start and continue conditions of the goals.

use super::super::kinds::Kind;
use super::super::living::has_line_of_sight;
use super::super::{Tick, animal, boss, common, fam, kinds, nav, tame};
use super::{
    Goal, MeleeKind, TargetState, bottom_center, can_attack, default_random_pos, distance_sqr,
    fluid_jump_threshold, is_creative_or_spectator, land_random_pos, nearest_player,
    nearest_player_with, other_pos, random_float, random_int, reduced, set_target, tempting_player,
    test_player, walk_target_value, within_melee_range,
};
use crate::rules::Rule;
use crate::state::damage::tag;
use hybrid_base::{BlockPos, Vec3};
use hybrid_world::entity::EntityId;

/// `canUse`.
pub(crate) fn can_use(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    if matches!(g, Goal::LookAtPlayer { .. }) && t.mob_ref().kind == Kind::Fox {
        // `FoxLookAtPlayerGoal.canUse`: `super.canUse()` first (it draws its chance).
        return can_use_goal(t, g) && fam::companion::fox::can_look(t.mob_ref());
    }
    if matches!(g, Goal::LookAtPlayer { .. }) && t.mob_ref().kind == Kind::Panda {
        // `PandaLookAtPlayerGoal.canUse`: the chance and the search, then `canPerformAction`.
        return can_use_goal(t, g) && fam::companion::panda::can_perform(t);
    }
    if matches!(g, Goal::FollowParent { .. }) && fam::companion::fox::is_defending(t.mob_ref()) {
        // `FoxFollowParentGoal.canUse`.
        return false;
    }
    if matches!(g, Goal::Melee { .. }) {
        match t.mob_ref().kind {
            // `BeeAttackGoal`: only an angry bee that has not stung yet.
            Kind::Bee => {
                return can_use_goal(t, g) && fam::wildlife::bee::can_attack(t);
            }
            // `FoxMeleeAttackGoal`: not while sitting, sleeping, crouching or faceplanted.
            Kind::Fox => {
                return fam::companion::fox::can_melee(t.mob_ref()) && can_use_goal(t, g);
            }
            // `PandaAttackGoal`: only when it can perform an action (the check comes first, so
            // the 20 tick throttle does not move while it sits, eats or rolls).
            Kind::Panda => {
                return fam::companion::panda::can_perform(t) && can_use_goal(t, g);
            }
            // `SpiderAttackGoal.canUse`: not while it carries a passenger.
            Kind::Spider | Kind::CaveSpider => {
                return can_use_goal(t, g) && t.ents.passengers_of(t.id).is_empty();
            }
            _ => {}
        }
    }
    can_use_goal(t, g)
}

fn can_use_goal(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    match g {
        Goal::Fam(f) => fam::goal_can_use(t, f),
        Goal::Common(c) => common::can_use(t, c),
        Goal::Wither(w) => boss::wither::goal_can_use(t, w),
        Goal::Float => {
            let f = t.mob_ref().fluids;
            f.water_height > fluid_jump_threshold(t) || f.in_lava()
        }
        Goal::Panic { pos, .. } => panic_can_use(t, pos),
        Goal::Stroll {
            interval,
            probability,
            wanted,
            ..
        } => stroll_can_use(t, *interval, *probability, wanted),
        Goal::LookAtPlayer {
            distance,
            probability,
            look_at,
            ..
        } => {
            if random_float(t) >= *probability {
                return false;
            }
            if t.target().is_some() {
                *look_at = t.target();
            }
            *look_at = nearest_player(t, false, f64::from(*distance), true);
            look_at.is_some()
        }
        Goal::RandomLook { .. } => random_float(t) < 0.02,
        Goal::Melee { last_can_use, .. } => melee_can_use(t, last_can_use),
        Goal::Swell => {
            let m = t.mob_ref();
            fam::classic::creeper(m).swell_dir > 0
                || t.target().is_some_and(|target| {
                    other_pos(t, target).is_some_and(|p| distance_sqr(t, p) < 9.0)
                })
        }
        Goal::Leap { target, .. } => leap_can_use(t, target),
        Goal::FleeSun { wanted, .. } => flee_sun_can_use(t, wanted),
        // `RestrictSunGoal.canUse`: not with a helmet (ground navigation: every user walks).
        Goal::RestrictSun => {
            t.cx.env.is_bright_outside()
                && t.mob_ref()
                    .equipment
                    .get(crate::item::EquipmentSlot::Head)
                    .is_empty()
        }
        Goal::Bow { .. } => t.target().is_some() && holds_bow(t.mob_ref()),
        Goal::EatBlock { .. } => {
            let chance = if t.mob_ref().baby { 50 } else { 1000 };
            if random_int(t, g.adjusted(chance)) != 0 {
                return false;
            }
            let pos = t.block_pos();
            kinds::edible_for_sheep(t.level.game_data(), t.level.block(pos))
                || t.level
                    .block(BlockPos::new(pos.x, pos.y - 1, pos.z))
                    .block()
                    == hybrid_data::block::ids::GRASS_BLOCK
        }
        Goal::FollowParent { parent, .. } => follow_parent_can_use(t, parent),
        Goal::Breed { partner, .. } => {
            if t.mob_ref().in_love <= 0 {
                return false;
            }
            *partner = animal::free_partner(t);
            // `PandaBreedGoal`: only without unhappiness and with bamboo near.
            partner.is_some()
                && (t.mob_ref().kind != Kind::Panda || fam::companion::panda::breed_allowed(t))
        }
        Goal::Tempt {
            items,
            player,
            calm_down,
            ..
        } => {
            if *calm_down > 0 {
                *calm_down -= 1;
                return false;
            }
            *player = tempting_player(t, *items);
            player.is_some()
        }
        Goal::EndermanLeaveBlock => {
            fam::classic::enderman(t.mob_ref()).carried.is_some()
                && t.env.rules.bool(Rule::MOB_GRIEFING)
                && random_int(t, reduced(2000)) == 0
        }
        Goal::EndermanTakeBlock => {
            fam::classic::enderman(t.mob_ref()).carried.is_none()
                && t.env.rules.bool(Rule::MOB_GRIEFING)
                && random_int(t, reduced(20)) == 0
        }
        Goal::SitWhenOrdered => tame::sit_can_use(t),
        Goal::FollowOwner { start_distance, .. } => tame::follow_can_use(t, *start_distance),
        Goal::OwnerHurtBy {
            timestamp, found, ..
        } => tame::owner_hurt_by_can_use(t, *timestamp, found, true),
        Goal::OwnerHurt {
            timestamp, found, ..
        } => tame::owner_hurt_by_can_use(t, *timestamp, found, false),
        Goal::NearestTarget {
            interval,
            found,
            spider,
            ..
        } => {
            if *spider && t.light_magic_value() >= 0.5 {
                return false;
            }
            if *interval > 0 && random_int(t, *interval) != 0 {
                return false;
            }
            let range = t.mob_ref().attrs.follow_range;
            // `forCombat()` checks the line of sight whatever `mustSee` says.
            *found = nearest_player(t, true, range, true);
            found.is_some()
        }
        Goal::HurtBy { timestamp, .. } => hurt_by_can_use(t, *timestamp),
        Goal::EndermanFreeze { target } => enderman_freeze_can_use(t, target),
        Goal::EndermanStare { pending, state, .. } => {
            let range = t.mob_ref().attrs.follow_range;
            // `startAggroTargetConditions`: stared at or angry at the player.
            *pending = nearest_player_with(t, true, range, false, |t, id| {
                kinds::is_stared_at_by(t, id) || common::is_angry_at(t, id)
            });
            let _ = state;
            pending.is_some()
        }
        Goal::Guardian(g) => boss::guardian::goal_can_use(t, g),
    }
}

/// `Goal::Panic` of [`can_use_goal`].
fn panic_can_use(t: &mut Tick<'_, '_>, pos: &mut Vec3) -> bool {
    let panics = t
        .mob_ref()
        .last_damage_source(t.game_time())
        .is_some_and(|k| t.env.types.is(k, tag::PANIC_CAUSES));
    // `AbstractHorse.MountPanicGoal`: not while a mob steers the horse.
    let mount_panic = matches!(t.mob_ref().kind, Kind::Horse | Kind::Donkey | Kind::Mule);
    if !panics
        || mount_panic
            && super::super::controlling_mob_passenger(t.level.game_data(), t.ents, t.id).is_some()
    {
        return false;
    }
    match animal::panic_pos(t) {
        Some(p) => {
            *pos = p;
            true
        }
        None => false,
    }
}

/// `Goal::Stroll` of [`can_use_goal`].
fn stroll_can_use(
    t: &mut Tick<'_, '_>,
    interval: i32,
    probability: f32,
    wanted: &mut Vec3,
) -> bool {
    if super::super::has_controlling_passenger(t.level.game_data(), t.ents, t.id)
        || t.mob_ref().no_action_time >= 100
    {
        return false;
    }
    if random_int(t, reduced(interval)) != 0 {
        return false;
    }
    let pos = if t.mob_ref().fluids.in_water() {
        land_random_pos(t, 15, 7).or_else(|| default_random_pos(t, 10, 7))
    } else if random_float(t) >= probability {
        land_random_pos(t, 10, 7)
    } else {
        default_random_pos(t, 10, 7)
    };
    match pos {
        Some(p) => {
            *wanted = p;
            true
        }
        None => false,
    }
}

/// `Goal::Melee` of [`can_use_goal`].
fn melee_can_use(t: &mut Tick<'_, '_>, last_can_use: &mut i64) -> bool {
    let time = t.game_time();
    if time - *last_can_use < 20 {
        return false;
    }
    let last = std::mem::replace(last_can_use, time);
    let Some(target) = t.target() else {
        return false;
    };
    let Some(pos) = other_pos(t, target) else {
        return false;
    };
    let block = BlockPos::containing(pos.x, pos.y, pos.z);
    let Some(path) = nav::request_path_to(t, block, 0) else {
        // Parallel path finding: the search waits; ask again at the next evaluation.
        let ok = within_melee_range(t, target);
        if ok {
            t.mob().goal_path = None;
        } else {
            *last_can_use = last;
        }
        return ok;
    };
    let ok = path.is_some() || within_melee_range(t, target);
    t.mob().goal_path = path;
    ok
}

/// `Goal::Leap` of [`can_use_goal`].
fn leap_can_use(t: &mut Tick<'_, '_>, target: &mut Option<EntityId>) -> bool {
    if super::super::has_controlling_passenger(t.level.game_data(), t.ents, t.id) {
        return false;
    }
    *target = t.target();
    let Some(pos) = target.and_then(|id| other_pos(t, id)) else {
        return false;
    };
    let d = distance_sqr(t, pos);
    if !(4.0..=16.0).contains(&d) || !t.on_ground() {
        return false;
    }
    random_int(t, reduced(5)) == 0
}

/// `Goal::FleeSun` of [`can_use_goal`].
fn flee_sun_can_use(t: &mut Tick<'_, '_>, wanted: &mut Vec3) -> bool {
    if t.target().is_some()
        || !t.cx.env.is_bright_outside()
        || !t.mob_ref().is_on_fire()
        || !super::super::can_see_sky(t.level, t.block_pos())
    {
        return false;
    }
    let base = t.block_pos();
    for _ in 0..10 {
        let x = random_int(t, 20) - 10;
        let y = random_int(t, 6) - 3;
        let z = random_int(t, 20) - 10;
        let pos = base.offset(x, y, z);
        if !super::super::can_see_sky(t.level, pos) && walk_target_value(t, pos) < 0.0 {
            *wanted = bottom_center(pos);
            return true;
        }
    }
    false
}

/// `Goal::FollowParent` of [`can_use_goal`].
fn follow_parent_can_use(t: &mut Tick<'_, '_>, parent: &mut Option<EntityId>) -> bool {
    if t.mob_ref().age >= 0 {
        return false;
    }
    let kind = t.mob_ref().kind;
    let area = t.aabb().inflate(8.0, 4.0, 8.0);
    let mut ids = std::mem::take(&mut t.cx.ids);
    ids.clear();
    t.ents.store.for_each_in(&area, false, |id| ids.push(id));
    let mut closest: Option<(EntityId, f64)> = None;
    for &id in &ids {
        let Some(m) = t.ents.mob(id) else {
            continue;
        };
        if m.kind != kind || m.age < 0 || id == t.id {
            continue;
        }
        let Some(e) = t.ents.store.get(id) else {
            continue;
        };
        let d = distance_sqr(t, e.pos());
        if closest.is_none_or(|(_, c)| d <= c) {
            closest = Some((id, d));
        }
    }
    t.cx.ids = ids;
    match closest {
        Some((id, d)) if d >= 9.0 => {
            *parent = Some(id);
            true
        }
        _ => false,
    }
}

/// `Goal::HurtBy` of [`can_use_goal`].
fn hurt_by_can_use(t: &mut Tick<'_, '_>, timestamp: i32) -> bool {
    let m = t.mob_ref();
    let (Some(by), stamp) = (m.last_hurt_by_mob, m.last_hurt_by_mob_time) else {
        return false;
    };
    if stamp == timestamp {
        return false;
    }
    if t.ents.player(by).is_some() && t.env.rules.bool(Rule::UNIVERSAL_ANGER) {
        return false;
    }
    // `HurtByTargetGoal(this, Guardian.class)` of the dolphin.
    if m.kind == Kind::Dolphin
        && t.ents
            .mob(by)
            .is_some_and(|o| matches!(o.kind, Kind::Guardian | Kind::ElderGuardian))
    {
        return false;
    }
    // `HURT_BY_TARGETING` ignores line of sight and invisibility.
    if t.ents.player(by).is_some() {
        test_player(t, by, true, -1.0, false)
    } else {
        can_attack(t, by)
    }
}

/// `Goal::EndermanFreeze` of [`can_use_goal`].
fn enderman_freeze_can_use(t: &mut Tick<'_, '_>, target: &mut Option<EntityId>) -> bool {
    *target = t.target();
    let Some(id) = *target else {
        return false;
    };
    if t.ents.player(id).is_none() {
        return false;
    }
    let Some(pos) = other_pos(t, id) else {
        return false;
    };
    distance_sqr(t, pos) <= 256.0 && kinds::is_stared_at_by(t, id)
}

/// `canContinueToUse`.
pub(crate) fn can_continue(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    if matches!(g, Goal::Melee { .. }) && t.mob_ref().kind == Kind::Bee {
        // `BeeAttackGoal`: only an angry bee that has not stung yet.
        return can_continue_goal(t, g) && fam::wildlife::bee::can_attack(t);
    }
    if matches!(g, Goal::HurtBy { .. })
        && t.mob_ref().kind == Kind::Panda
        && let Some(r) = fam::companion::panda::hurt_by_can_continue(t)
    {
        return r;
    }
    if matches!(g, Goal::FollowParent { .. }) && fam::companion::fox::is_defending(t.mob_ref()) {
        // `FoxFollowParentGoal.canContinueToUse`.
        return false;
    }
    if matches!(g, Goal::LookAtPlayer { .. }) && t.mob_ref().kind == Kind::Fox {
        // `FoxLookAtPlayerGoal.canContinueToUse`.
        return can_continue_goal(t, g) && fam::companion::fox::can_look(t.mob_ref());
    }
    can_continue_goal(t, g)
}

fn can_continue_goal(t: &mut Tick<'_, '_>, g: &mut Goal) -> bool {
    match g {
        Goal::Fam(f) => fam::goal_can_continue(t, f),
        Goal::Common(c) => common::can_continue(t, c),
        Goal::Wither(w) => boss::wither::goal_can_continue(t, w),
        Goal::Float | Goal::RestrictSun => can_use(t, g),
        Goal::Stroll { .. } => {
            !t.nav_ref().is_done()
                && !super::super::has_controlling_passenger(t.level.game_data(), t.ents, t.id)
        }
        Goal::Panic { .. } | Goal::FleeSun { .. } => !t.nav_ref().is_done(),
        Goal::LookAtPlayer {
            distance,
            look_at,
            time,
            ..
        } => {
            let Some(pos) = look_at.and_then(|id| other_pos(t, id)) else {
                return false;
            };
            let d = f64::from(*distance);
            distance_sqr(t, pos) <= d * d && *time > 0
        }
        Goal::RandomLook { time, .. } => *time >= 0,
        Goal::Melee {
            kind,
            follow_unseen,
            ..
        } => {
            if *kind == MeleeKind::Spider && t.light_magic_value() >= 0.5 && random_int(t, 100) == 0
            {
                set_target(t, None);
                return false;
            }
            let Some(target) = t.target() else {
                return false;
            };
            if t.other(target).is_none() {
                return false;
            }
            if !*follow_unseen {
                return !t.nav_ref().is_done();
            }
            !is_creative_or_spectator(t, target)
        }
        Goal::Swell => can_use(t, g),
        Goal::Leap { .. } => !t.on_ground(),
        Goal::Bow { .. } => {
            (t.target().is_some() || !t.nav_ref().is_done()) && holds_bow(t.mob_ref())
        }
        Goal::EatBlock { tick } => *tick > 0,
        Goal::FollowParent { parent, .. } => {
            if t.mob_ref().age >= 0 {
                return false;
            }
            let Some(pos) = parent.and_then(|id| other_pos(t, id)) else {
                return false;
            };
            let d = distance_sqr(t, pos);
            (9.0..=256.0).contains(&d)
        }
        Goal::Breed {
            partner, love_time, ..
        } => {
            partner.is_some_and(|p| {
                t.ents
                    .mob(p)
                    .is_some_and(|m| m.is_alive() && m.in_love > 0 && !animal::is_panicking(m))
            }) && *love_time < 60
        }
        Goal::Tempt { .. } => can_use(t, g),
        Goal::EndermanLeaveBlock | Goal::EndermanTakeBlock => can_use(t, g),
        Goal::SitWhenOrdered => t.mob_ref().order_to_sit,
        Goal::FollowOwner { stop_distance, .. } => tame::follow_can_continue(t, *stop_distance),
        Goal::OwnerHurtBy { state, .. } | Goal::OwnerHurt { state, .. } => {
            target_can_continue(t, state)
        }
        // `BeeHurtByOtherGoal.canContinueToUse`: only while the bee is angry.
        Goal::HurtBy { .. }
            if t.mob_ref().kind == Kind::Bee && !common::is_angry(t.mob_ref(), t.env.game_time) =>
        {
            false
        }
        Goal::NearestTarget { state, .. } | Goal::HurtBy { state, .. } => {
            target_can_continue(t, state)
        }
        Goal::EndermanFreeze { .. } => can_use(t, g),
        Goal::EndermanStare {
            state,
            pending,
            aggro_time,
            ..
        } => {
            if pending.is_some() {
                // `EndermanLookForPlayerGoal`: still waiting to scream while the player keeps
                // staring (or it is angry at it).
                if let Some(id) = *pending
                    && t.ents.player(id).is_some()
                    && *aggro_time > 0
                    && (kinds::is_stared_at_by(t, id) || common::is_angry_at(t, id))
                {
                    // `enderman.lookAt(pendingTarget, 10, 10)`.
                    if let Some(o) = t.other(id) {
                        kinds::look_at_entity(t, o, 10.0, 10.0);
                    }
                    return true;
                }
                return false;
            }
            target_can_continue(t, state)
        }
        Goal::Guardian(g) => boss::guardian::goal_can_continue(t, g),
    }
}

/// `RangedBowAttackGoal.isHoldingBow`: a bow in either hand.
fn holds_bow(m: &super::super::MobData) -> bool {
    let bow = hybrid_data::item::ids::BOW.0;
    let off = m.equipment.get(crate::item::EquipmentSlot::OffHand);
    m.equipment.holds(bow) || (!off.is_empty() && off.item == bow)
}

/// `TargetGoal.canContinueToUse`.
pub(crate) fn target_can_continue(t: &mut Tick<'_, '_>, state: &mut TargetState) -> bool {
    let Some(target) = t.target().or(state.target_mob) else {
        return false;
    };
    if !can_attack(t, target) {
        return false;
    }
    let Some(pos) = other_pos(t, target) else {
        return false;
    };
    let range = t.mob_ref().attrs.follow_range;
    if distance_sqr(t, pos) > range * range {
        return false;
    }
    if state.must_see {
        if has_line_of_sight(t, target) {
            state.unseen_ticks = 0;
        } else {
            state.unseen_ticks += 1;
            if state.unseen_ticks > reduced(state.unseen_memory) {
                return false;
            }
        }
    }
    set_target(t, Some(target));
    true
}
