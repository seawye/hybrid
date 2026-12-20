//! The entity properties of entities 1.10: the arrows and bee stingers stuck in a living
//! entity's body and their countdowns, Paper's freeze tick lock, the air drag, a pig's or
//! strider's boost, a mob's despawning in peaceful and burning in the sun, the movement input
//! of a living entity and whether a player counts for spawning. The game keeps them where
//! Vanilla or Paper does ([`hybrid_game::mob::StuckArrows`],
//! `hybrid_game::plugin_state::entity::PaperState`).

use hybrid_abi::Value;
use hybrid_abi::entities::prop;
use hybrid_abi::status;
use hybrid_data::names;
use hybrid_game::entities::Entities;
use hybrid_game::mob::{Family, Kind, MobData, StuckArrows};
use hybrid_world::entity::{EntityFlags, EntityId};

use super::entity_gaps::{boolean, flag, float, int, whole};
use super::player_props::any_entity;
use super::{PluginWorld, ReadWorld};

type Result<T> = std::result::Result<T, i32>;

fn ours(p: u32) -> bool {
    (prop::ARROWS_IN_BODY..=prop::PLAYER_AFFECTS_SPAWNING).contains(&p)
}

/// A `Mob` (no armor stand or mannequin).
fn mob(ents: &Entities, id: EntityId) -> Result<&MobData> {
    ents.mob(id)
        .filter(|m| m.kind.family() != Family::Decor)
        .ok_or(status::INVALID_ARGUMENT)
}

/// A pig or strider (`ItemBasedSteering`).
fn steered(ents: &Entities, id: EntityId) -> Result<&MobData> {
    ents.mob(id)
        .filter(|m| matches!(m.kind, Kind::Pig | Kind::Strider))
        .ok_or(status::INVALID_ARGUMENT)
}

/// The arrows and stingers of a living entity.
fn stuck(ents: &Entities, id: EntityId) -> Result<StuckArrows> {
    if let Some(p) = ents.player(id) {
        return Ok(p.survival.arrows);
    }
    if ents.mob(id).is_some() {
        return Ok(ents
            .kinds_of(id)
            .and_then(|p| p.stuck_arrows.get(&id))
            .copied()
            .unwrap_or_default());
    }
    Err(status::INVALID_ARGUMENT)
}

/// One of this module's properties, `None` for the others; `INVALID_ARGUMENT` for an entity
/// without it.
pub(super) fn get(w: &impl ReadWorld, entity: u128, p: u32) -> Option<Result<Value>> {
    ours(p).then(|| read(w, entity, p))
}

fn read(w: &impl ReadWorld, entity: u128, p: u32) -> Result<Value> {
    let ents = w.entities()?;
    let id = any_entity(ents, entity)?;
    let paper = ents.paper(id);
    Ok(match p {
        prop::ARROWS_IN_BODY => int(i64::from(stuck(ents, id)?.count)),
        prop::ARROW_REMOVE_TIME => int(i64::from(stuck(ents, id)?.remove_time)),
        prop::STINGERS_IN_BODY => int(i64::from(stuck(ents, id)?.stingers)),
        prop::STINGER_REMOVE_TIME => int(i64::from(stuck(ents, id)?.remove_stinger_time)),
        prop::FREEZE_LOCKED => flag(
            ents.store
                .get(id)
                .ok_or(status::NOT_FOUND)?
                .flags()
                .contains(EntityFlags::FREEZE_LOCKED),
        ),
        prop::AIR_DRAG => float(f64::from(air_drag(w, ents, id, entity)?)),
        prop::BOOST_TICKS => {
            let m = steered(ents, id)?;
            int(i64::from(if m.boosting { m.boost_total } else { 0 }))
        }
        prop::CURRENT_BOOST_TICKS => {
            let m = steered(ents, id)?;
            int(i64::from(if m.boosting { m.boost_time } else { 0 }))
        }
        prop::DESPAWN_IN_PEACEFUL => {
            mob(ents, id)?;
            int(paper.and_then(|s| s.peaceful_despawn).map_or(-1, i64::from))
        }
        prop::DESPAWNS_IN_PEACEFUL => {
            let kind = mob(ents, id)?.kind;
            flag(hybrid_game::mob::despawns_in_peaceful(ents, id, kind))
        }
        prop::BURNS_IN_DAY => {
            mob(ents, id)?;
            flag(paper.is_none_or(|s| s.burns_in_day))
        }
        prop::MOVE_SIDEWAYS | prop::MOVE_UPWARDS | prop::MOVE_FORWARDS => {
            float(f64::from(movement(ents, id, p)?))
        }
        prop::PLAYER_AFFECTS_SPAWNING => {
            ents.player(id).ok_or(status::INVALID_ARGUMENT)?;
            flag(ents.affects_spawning(id))
        }
        _ => return Err(status::INVALID_ARGUMENT),
    })
}

/// `getAirDrag`: a living entity's with its `air_drag_modifier`, the type's for the others.
fn air_drag(w: &impl ReadWorld, ents: &Entities, id: EntityId, entity: u128) -> Result<f32> {
    if let Some(m) = ents.mob(id) {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Vanilla reads the attribute as a float"
        )]
        let modifier = m.attrs.air_drag_modifier as f32;
        return Ok(hybrid_game::plugin_state::living_air_drag(
            Some(m),
            modifier,
        ));
    }
    if ents.player(id).is_some() {
        let (_, modifier) =
            super::entity_props::attribute(w, entity, names::attribute::AIR_DRAG_MODIFIER)?;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Vanilla reads the attribute as a float"
        )]
        let modifier = modifier as f32;
        return Ok(hybrid_game::plugin_state::living_air_drag(
            None, modifier,
        ));
    }
    let kind = ents.store.get(id).ok_or(status::NOT_FOUND)?.kind();
    Ok(hybrid_game::plugin_state::default_air_drag(kind))
}

/// `xxa`, `yya`, `zza` of a living entity: a mob's own; a player's are 0, as the server takes
/// no movement input of theirs into them.
fn movement(ents: &Entities, id: EntityId, p: u32) -> Result<f32> {
    if ents.player(id).is_some() {
        return Ok(0.0);
    }
    let m = ents.mob(id).ok_or(status::INVALID_ARGUMENT)?;
    Ok(match p {
        prop::MOVE_SIDEWAYS => m.xxa,
        prop::MOVE_UPWARDS => m.yya,
        _ => m.zza,
    })
}

/// Sets one of this module's properties, `None` for the others.
pub(super) fn set(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Option<Result<()>> {
    ours(p).then(|| write(w.0.entities_mut(), entity, p, v))
}

fn write(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Result<()> {
    let id = any_entity(ents, entity)?;
    match p {
        prop::ARROWS_IN_BODY
        | prop::ARROW_REMOVE_TIME
        | prop::STINGERS_IN_BODY
        | prop::STINGER_REMOVE_TIME => set_stuck(ents, id, p, v),
        prop::FREEZE_LOCKED => {
            let on = boolean(v)?;
            let mut e = ents.store.get_mut(id).ok_or(status::NOT_FOUND)?;
            e.set_flags(EntityFlags::FREEZE_LOCKED, on);
            Ok(())
        }
        prop::BOOST_TICKS | prop::CURRENT_BOOST_TICKS => set_boost(ents, id, p, v),
        prop::DESPAWN_IN_PEACEFUL => {
            mob(ents, id)?;
            let state = match whole(v)? {
                -1 => None,
                0 => Some(false),
                1 => Some(true),
                _ => return Err(status::INVALID_ARGUMENT),
            };
            ents.change_paper(id, |s| s.peaceful_despawn = state);
            Ok(())
        }
        prop::BURNS_IN_DAY => {
            mob(ents, id)?;
            let on = boolean(v)?;
            ents.change_paper(id, |s| s.burns_in_day = on);
            Ok(())
        }
        prop::PLAYER_AFFECTS_SPAWNING => {
            ents.player(id).ok_or(status::INVALID_ARGUMENT)?;
            let on = boolean(v)?;
            ents.change_paper(id, |s| s.affects_spawning = on);
            Ok(())
        }
        _ => Err(status::INVALID_ARGUMENT),
    }
}

/// `setArrowCount`, `removeArrowTime`, `setStingerCount`, `removeStingerTime`; a count is
/// synced to the entity's viewers.
fn set_stuck(ents: &mut Entities, id: EntityId, p: u32, v: &Value) -> Result<()> {
    let value = whole(v)?;
    let count = || {
        Some(value)
            .filter(|c| *c >= 0)
            .ok_or(status::INVALID_ARGUMENT)
    };
    let time = || {
        i16::try_from(value)
            .ok()
            .filter(|t| *t >= 0)
            .ok_or(status::INVALID_ARGUMENT)
    };
    let mut stuck_now = stuck(ents, id)?;
    match p {
        prop::ARROWS_IN_BODY => stuck_now.count = count()?,
        prop::ARROW_REMOVE_TIME => stuck_now.remove_time = time()?,
        prop::STINGERS_IN_BODY => stuck_now.stingers = count()?,
        _ => stuck_now.remove_stinger_time = time()?,
    }
    if let Some(player) = ents.player_mut(id) {
        player.survival.arrows = stuck_now;
    } else if stuck_now.is_empty() {
        ents.kinds_of_mut(id)
            .and_then(|p| p.stuck_arrows.remove(&id));
    } else if let Some(kinds) = ents.kinds_of_mut(id) {
        kinds.stuck_arrows.insert(id, stuck_now);
    }
    let mut entity = ents.store.get_mut(id).ok_or(status::NOT_FOUND)?;
    entity.mark_data_dirty();
    Ok(())
}

/// Paper's `setBoostTicks` (a boost of that length starts) and `setCurrentBoostTicks` (within
/// the current boost).
fn set_boost(ents: &mut Entities, id: EntityId, p: u32, v: &Value) -> Result<()> {
    let ticks = whole(v)?;
    steered(ents, id)?;
    let mob = ents.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    if p == prop::BOOST_TICKS {
        if ticks < 0 {
            return Err(status::INVALID_ARGUMENT);
        }
        mob.boosting = true;
        mob.boost_time = 0;
        mob.boost_total = ticks;
    } else {
        let total = if mob.boosting { mob.boost_total } else { 0 };
        if !(0..=total).contains(&ticks) {
            return Err(status::INVALID_ARGUMENT);
        }
        if mob.boosting {
            mob.boost_time = ticks;
        }
    }
    let mut entity = ents.store.get_mut(id).ok_or(status::NOT_FOUND)?;
    entity.mark_data_dirty();
    Ok(())
}
