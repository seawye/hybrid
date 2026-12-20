//! Start conditions and continue checks of the villager behaviours.

use super::super::state;
use super::super::villager::{self as v, profession, vs, vs_mut};
use super::{
    Behavior, closer_to_center, crop_at_max, crop_growing, global_pos, is_farmland, is_player,
    no_blocks_above, prof, same_dimension, target_is_villager,
};
use crate::mob::Tick;
use crate::mob::brain::behavior::{self as bh};
use crate::mob::brain::{Activity, MemoryType as M, brain_ref};
use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;
use hybrid_data::block::property::OCCUPIED;
use hybrid_data::item::ids as items;
use hybrid_item::effect::MobEffect;
use hybrid_world::entity::EntityId;

pub fn behavior_check(t: &mut Tick<'_, '_>, b: &mut Behavior) -> bool {
    match b {
        Behavior::FollowTradingPlayer => follow_ok(t),
        Behavior::GoToPotentialJobSite => brain_ref(t)
            .active_non_core()
            .is_none_or(|a| matches!(a, Activity::Idle | Activity::Work | Activity::Play)),
        Behavior::WorkAtPoi { last_check, .. } => {
            let now = t.game_time();
            if now - *last_check < 300 {
                return false;
            }
            if t.env.random.next_int_bounded(2) != 0 {
                return false;
            }
            *last_check = now;
            near_job_site(t)
        }
        Behavior::HarvestFarmland { target, .. } => {
            if !t.env.rules.bool(crate::rules::Rule::MOB_GRIEFING) {
                return false;
            }
            if prof(t) != profession::FARMER {
                return false;
            }
            let p = t.pos();
            let mut valid = Vec::new();
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        let pos = BlockPos::containing(
                            p.x + f64::from(x),
                            p.y + f64::from(y),
                            p.z + f64::from(z),
                        );
                        if valid_farm_pos(t, pos) {
                            valid.push(pos);
                        }
                    }
                }
            }
            vs_mut(t.mob()).farmland = valid;
            *target = pick_farmland(t);
            target.is_some()
        }
        Behavior::UseBonemeal {
            crop, last_session, ..
        } => {
            let tick_count = t.mob_ref().tick_count;
            if tick_count % 10 != 0 || !(*last_session == 0 || *last_session + 160 <= tick_count) {
                return false;
            }
            if v::count_item(&state(t.mob_ref()).merchant.inventory, items::BONE_MEAL.0) <= 0 {
                return false;
            }
            *crop = pick_crop(t);
            crop.is_some()
        }
        Behavior::ShowTrades { .. } => show_trades_ok(t),
        Behavior::GiveGift { until_next, .. } => {
            if nearest_hero(t).is_none() {
                return false;
            }
            if *until_next > 0 {
                *until_next -= 1;
                return false;
            }
            true
        }
        Behavior::JumpOnBed { .. } => {
            t.mob_ref().baby && (on_or_over_bed(t) || brain_ref(t).pos(M::NearestBed).is_some())
        }
        Behavior::SleepInBed { .. } => sleep_ok(t),
        Behavior::TradeWithVillager => target_is_villager(t, M::InteractionTarget).is_some(),
        Behavior::MakeLove { .. } => breeding_possible(t),
        Behavior::Celebrate => {
            let pos = t.block_pos();
            let victory = t
                .ents
                .raids
                .raid_at(pos)
                .is_some_and(crate::state::raid::Raid::is_victory);
            victory && no_blocks_above(t, pos)
        }
        _ => true,
    }
}

fn follow_ok(t: &Tick<'_, '_>) -> bool {
    let m = t.mob_ref();
    let Some(player) = state(m).merchant.trading_player else {
        return false;
    };
    m.is_alive()
        && !m.fluids.in_water()
        // `wasHurtRecently`.
        && m.hurt_time <= 0
        && bh::dist_sqr(t, player) <= 16.0
}

pub(crate) fn near_job_site(t: &Tick<'_, '_>) -> bool {
    global_pos(t, M::JobSite)
        .is_some_and(|g| same_dimension(t, &g) && closer_to_center(g.pos, t.pos(), 1.73))
}

fn valid_farm_pos(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    let state = t.level.block(pos);
    let below = t.level.block(pos.offset(0, -1, 0));
    crop_at_max(state) || (state.is_air() && is_farmland(below))
}

pub(super) fn pick_farmland(t: &mut Tick<'_, '_>) -> Option<BlockPos> {
    let n = vs(t.mob_ref()).farmland.len();
    if n == 0 {
        return None;
    }
    let i = t.env.random.next_int_bounded(n as i32);
    vs(t.mob_ref())
        .farmland
        .get(usize::try_from(i).unwrap_or(0))
        .copied()
}

/// `UseBonemeal.pickNextTarget`.
pub(super) fn pick_crop(t: &mut Tick<'_, '_>) -> Option<BlockPos> {
    let center = t.block_pos();
    let mut result = None;
    let mut count = 0;
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let p = center.offset(x, y, z);
                if crop_growing(t.level.block(p)) {
                    count += 1;
                    if t.env.random.next_int_bounded(count) == 0 {
                        result = Some(p);
                    }
                }
            }
        }
    }
    result
}

fn show_trades_ok(t: &Tick<'_, '_>) -> bool {
    let Some(target) = brain_ref(t).entity(M::InteractionTarget) else {
        return false;
    };
    is_player(t, target)
        && t.mob_ref().is_alive()
        && bh::is_alive(t, target)
        && !t.mob_ref().baby
        && bh::dist_sqr(t, target) <= 17.0
}

/// `GiveGiftToHero.getNearestTargetableHero`.
pub(super) fn nearest_hero(t: &Tick<'_, '_>) -> Option<EntityId> {
    let p = brain_ref(t).entity(M::NearestVisiblePlayer)?;
    t.ents
        .player(p)
        .is_some_and(|d| d.survival.effects.has(MobEffect::HERO_OF_THE_VILLAGE))
        .then_some(p)
}

/// `#villager_babies_can_jump_on_bed`.
pub(super) fn is_jumpable(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    crate::block::place::tags::VILLAGER_BABIES_CAN_JUMP_ON_BED
        .has(t.level.game_data(), t.level.block(pos))
}

pub(super) fn on_or_over_bed(t: &Tick<'_, '_>) -> bool {
    let p = t.block_pos();
    is_jumpable(t, p) || is_jumpable(t, p.offset(0, -1, 0))
}

fn sleep_ok(t: &Tick<'_, '_>) -> bool {
    if t.ents.vehicle_of(t.id).is_some() {
        return false;
    }
    let Some(home) = global_pos(t, M::Home) else {
        return false;
    };
    if !same_dimension(t, &home) {
        return false;
    }
    if let Some(woken) = brain_ref(t).long(M::LastWoken) {
        let since = t.game_time() - woken;
        if since > 0 && since < 100 {
            return false;
        }
    }
    let state = t.level.block(home.pos);
    closer_to_center(home.pos, t.pos(), 2.0)
        && v::is_villager_bed(t.level.game_data(), state)
        && !state.flag(OCCUPIED)
}

fn breeding_possible(t: &mut Tick<'_, '_>) -> bool {
    let Some(target) = target_is_villager(t, M::BreedTarget) else {
        return false;
    };
    v::can_breed(t.mob_ref()) && t.ents.mob(target).is_some_and(v::can_breed)
}

pub fn behavior_can_still_use(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::PanicTrigger => {
            brain_ref(t).has(M::HurtBy) || brain_ref(t).has(M::NearestHostile)
        }
        Behavior::FollowTradingPlayer => follow_ok(t),
        Behavior::GoToPotentialJobSite => brain_ref(t).has(M::PotentialJobSite),
        Behavior::WorkAtPoi { .. } => near_job_site(t),
        Behavior::HarvestFarmland { worked, .. } => *worked < 200,
        Behavior::UseBonemeal { worked, crop, .. } => *worked < 80 && crop.is_some(),
        Behavior::ShowTrades { look_time, .. } => {
            show_trades_ok(t) && *look_time > 0 && brain_ref(t).has(M::InteractionTarget)
        }
        Behavior::GiveGift { given, .. } => nearest_hero(t).is_some() && !*given,
        Behavior::JumpOnBed {
            bed,
            time_to_reach,
            jumps,
            ..
        } => {
            let over = on_or_over_bed(t);
            t.mob_ref().baby
                && bed.is_some_and(|b| is_jumpable(t, b))
                && !(!over && *time_to_reach <= 0)
                && !(over && *jumps <= 0)
        }
        Behavior::SleepInBed { .. } => {
            let Some(home) = global_pos(t, M::Home) else {
                return false;
            };
            brain_ref(t).is_active(Activity::Rest)
                && t.pos().y > f64::from(home.pos.y) + 0.4
                && closer_to_center(home.pos, t.pos(), 1.14)
        }
        Behavior::TradeWithVillager => target_is_villager(t, M::InteractionTarget).is_some(),
        Behavior::MakeLove { birth } => now <= *birth && breeding_possible(t),
        Behavior::Celebrate => {
            let pos = t.block_pos();
            t.ents.raids.raid_at(pos).is_some_and(|r| !r.is_stopped())
        }
        _ => false,
    }
}

// --- Start, tick, stop ------------------------------------------------------------------------
