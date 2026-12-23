//! The entity properties Paper adds to Vanilla's (entities 1.7): `COLLIDABLE`, `AWARE`,
//! `INCENDIARY`, `MAX_AIR` and the collidable exemptions (`COLLIDABLE_EXEMPT`), a horse's
//! maximum temper, an item's mob pickup, an armor stand's ticking and moving and a minecart's
//! speed and motion factors, and whether an entity is saved with its chunk (`SAVED`, 2.9). The
//! game keeps them in `hybrid_game::plugin_state::entity` and gives each its behaviour.

use hybrid_abi::Value;
use hybrid_abi::entities::{ActionSpec, prop};
use hybrid_abi::status;
use hybrid_data::entity::ids;
use hybrid_game::entities::Entities;
use hybrid_game::mob::{Family, Kind};
use hybrid_game::plugin_state::CartMods;
use hybrid_game::survival::MAX_AIR;
use hybrid_world::entity::EntityId;

use super::PluginWorld;
use super::player_props::{any_entity, whole};

type Result<T> = std::result::Result<T, i32>;

pub(super) fn ours(p: u32) -> bool {
    matches!(
        p,
        prop::COLLIDABLE
            | prop::AWARE
            | prop::INCENDIARY
            | prop::MAX_AIR
            | prop::MAX_DOMESTICATION
            | prop::MOB_PICKUP
            | prop::ARMOR_STAND_TICKS
            | prop::ARMOR_STAND_MOVES
            | prop::MINECART_MAX_SPEED
            | prop::MINECART_SLOW_WHEN_EMPTY
            | prop::MINECART_DERAILED_X
            | prop::MINECART_DERAILED_Y
            | prop::MINECART_DERAILED_Z
            | prop::MINECART_FLYING_X
            | prop::MINECART_FLYING_Y
            | prop::MINECART_FLYING_Z
            | prop::SAVED
    )
}

fn horse(entities: &Entities, id: EntityId) -> Option<Kind> {
    entities
        .mob(id)
        .map(|m| m.kind)
        .filter(|k| k.is_abstract_horse())
}

fn stand(entities: &Entities, id: EntityId) -> bool {
    entities.mob(id).is_some_and(|m| m.kind == Kind::ArmorStand)
}

/// One of the minecart properties, of a minecart.
fn minecart(entities: &Entities, id: EntityId, p: u32) -> bool {
    matches!(
        p,
        prop::MINECART_MAX_SPEED
            | prop::MINECART_SLOW_WHEN_EMPTY
            | prop::MINECART_DERAILED_X
            | prop::MINECART_DERAILED_Y
            | prop::MINECART_DERAILED_Z
            | prop::MINECART_FLYING_X
            | prop::MINECART_FLYING_Y
            | prop::MINECART_FLYING_Z
    ) && entities.minecart(id).is_some()
}

/// The component of a minecart's motion factors a property names.
fn cart_factor(c: &mut CartMods, p: u32) -> Option<&mut f64> {
    Some(match p {
        prop::MINECART_DERAILED_X => &mut c.derailed.x,
        prop::MINECART_DERAILED_Y => &mut c.derailed.y,
        prop::MINECART_DERAILED_Z => &mut c.derailed.z,
        prop::MINECART_FLYING_X => &mut c.flying.x,
        prop::MINECART_FLYING_Y => &mut c.flying.y,
        prop::MINECART_FLYING_Z => &mut c.flying.z,
        _ => return None,
    })
}

fn living(entities: &Entities, id: EntityId) -> bool {
    // Damage/tick callbacks can lend the mob or player component out while its live
    // entity and Paper side state remain here. Classify the identity, not that loan.
    entities
        .store
        .loc(id)
        .is_some_and(|loc| loc.kind.is_living())
}

/// A `Mob` (no armor stand or mannequin).
fn mob(entities: &Entities, id: EntityId) -> bool {
    entities
        .mob(id)
        .is_some_and(|m| m.kind.family() != Family::Decor)
}

/// A fireball (`AbstractHurtingProjectile`) or primed TNT: Bukkit's `Explosive`.
fn explosive(entities: &Entities, id: EntityId) -> bool {
    entities.store.get(id).is_some_and(|e| {
        let k = e.kind();
        k == ids::FIREBALL
            || k == ids::SMALL_FIREBALL
            || k == ids::DRAGON_FIREBALL
            || k == ids::WITHER_SKULL
            || k == ids::WIND_CHARGE
            || k == ids::BREEZE_WIND_CHARGE
            || k == ids::TNT
    })
}

fn flag(on: bool) -> f64 {
    if on { 1.0 } else { 0.0 }
}

/// One of this module's properties, `None` for the others; `INVALID_ARGUMENT` for an entity
/// without it.
pub(super) fn get(entities: &Entities, id: EntityId, p: u32) -> Option<Result<f64>> {
    if !ours(p) {
        return None;
    }
    let paper = entities.paper(id);
    Some(match p {
        prop::COLLIDABLE if living(entities, id) => Ok(flag(paper.is_none_or(|s| s.collidable))),
        prop::AWARE if mob(entities, id) => Ok(flag(entities.aware(id))),
        prop::INCENDIARY if explosive(entities, id) => {
            Ok(entities.incendiary(id).map_or(-1.0, flag))
        }
        prop::MAX_AIR => max_air(entities, id).map(f64::from),
        prop::MAX_DOMESTICATION => match horse(entities, id) {
            Some(kind) => Ok(f64::from(entities.max_temper(id, kind))),
            None => Err(status::INVALID_ARGUMENT),
        },
        prop::MOB_PICKUP if entities.item(id).is_some() => {
            Ok(flag(!entities.mob_pickup_blocked(id)))
        }
        prop::ARMOR_STAND_TICKS if stand(entities, id) => Ok(flag(paper.is_none_or(|s| s.ticks))),
        prop::ARMOR_STAND_MOVES if stand(entities, id) => Ok(flag(entities.moves(id))),
        prop::SAVED => Ok(flag(entities.saved(id))),
        _ if minecart(entities, id, p) => Ok(cart_get(entities.cart_mods(id), p)),
        _ => Err(status::INVALID_ARGUMENT),
    })
}

fn cart_get(mods: Option<&CartMods>, p: u32) -> f64 {
    let mut c = mods.cloned().unwrap_or_default();
    match p {
        prop::MINECART_MAX_SPEED => c.max_speed.unwrap_or(-1.0),
        prop::MINECART_SLOW_WHEN_EMPTY => flag(c.slow_when_empty),
        _ => cart_factor(&mut c, p).map_or(0.0, |v| *v),
    }
}

fn max_air(entities: &Entities, id: EntityId) -> Result<i32> {
    if let Some(p) = entities.player(id) {
        return Ok(p.survival.max_air.unwrap_or(MAX_AIR));
    }
    let kind = entities.store.get(id).map(|e| e.kind());
    match kind {
        Some(kind) if entities.mob(id).is_some() => {
            Ok(entities.max_air(id, hybrid_game::plugin_state::default_max_air(kind)))
        }
        _ => Err(status::INVALID_ARGUMENT),
    }
}

/// Sets one of this module's properties, `None` for the others. Flags take 0 or 1,
/// `INCENDIARY` also -1, `MAX_AIR` whole ticks.
pub(super) fn set(w: &mut PluginWorld<'_>, id: EntityId, p: u32, value: f64) -> Option<Result<()>> {
    if !ours(p) {
        return None;
    }
    let entities = w.0.entities_mut();
    Some(set_in(entities, id, p, value))
}

/// Sets one of this module's properties directly on `entities`.
pub(super) fn set_in(entities: &mut Entities, id: EntityId, p: u32, value: f64) -> Result<()> {
    let done = match p {
        prop::COLLIDABLE if living(entities, id) => {
            let on = whole(value, 0..=1)? == 1;
            entities.change_paper(id, |s| s.collidable = on)
        }
        prop::AWARE if mob(entities, id) => entities.set_aware(id, whole(value, 0..=1)? == 1),
        prop::INCENDIARY if explosive(entities, id) => {
            let on = match whole(value, -1..=1)? {
                -1 => None,
                v => Some(v == 1),
            };
            entities.change_paper(id, |s| s.incendiary = on)
        }
        prop::MAX_AIR => {
            let max = whole(value, 0..=i32::MAX)?;
            if let Some(p) = entities.player_mut(id) {
                p.survival.max_air = (max != MAX_AIR).then_some(max);
                true
            } else if entities.mob(id).is_some() {
                entities.set_max_air(id, max)
            } else {
                false
            }
        }
        prop::MAX_DOMESTICATION if horse(entities, id).is_some() => {
            entities.set_max_domestication(id, whole(value, 1..=i32::MAX)?)
        }
        prop::MOB_PICKUP if entities.item(id).is_some() => {
            let on = whole(value, 0..=1)? == 1;
            entities.change_paper(id, |s| s.mob_pickup = on)
        }
        prop::ARMOR_STAND_TICKS if stand(entities, id) => {
            entities.set_stand_ticks(id, whole(value, 0..=1)? == 1)
        }
        prop::ARMOR_STAND_MOVES if stand(entities, id) => {
            let on = whole(value, 0..=1)? == 1;
            entities.change_paper(id, |s| s.moves = on)
        }
        prop::SAVED => {
            let on = whole(value, 0..=1)? == 1;
            entities.change_paper(id, |s| s.saved = on)
        }
        _ if minecart(entities, id, p) => cart_set(entities, id, p, value)?,
        _ => false,
    };
    if done {
        Ok(())
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

fn cart_set(entities: &mut Entities, id: EntityId, p: u32, value: f64) -> Result<bool> {
    if !value.is_finite() {
        return Err(status::INVALID_ARGUMENT);
    }
    Ok(match p {
        prop::MINECART_MAX_SPEED => {
            let max = (value >= 0.0).then_some(value);
            entities.change_paper(id, |s| s.cart.max_speed = max)
        }
        prop::MINECART_SLOW_WHEN_EMPTY => {
            let on = whole(value, 0..=1)? == 1;
            entities.change_paper(id, |s| s.cart.slow_when_empty = on)
        }
        _ => entities.change_paper(id, |s| {
            if let Some(v) = cart_factor(&mut s.cart, p) {
                *v = value;
            }
        }),
    })
}

/// `COLLIDABLE_EXEMPT`: changes the exemptions of a living entity; writes whether anything
/// changed.
pub(super) fn exempt(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let entities = w.0.entities_mut();
    let id = any_entity(entities, entity)?;
    if !living(entities, id) {
        return Err(status::INVALID_ARGUMENT);
    }
    if !(0..=2).contains(&spec.arg) {
        return Err(status::INVALID_ARGUMENT);
    }
    let target = spec.target.to_u128();
    let mut changed = false;
    let known = entities.change_paper(id, |s| {
        let list = &mut s.exemptions;
        let before = list.len();
        match spec.arg {
            0 => list.retain(|&u| u != target),
            1 if !list.contains(&target) => list.push(target),
            2 => list.clear(),
            _ => {}
        }
        changed = list.len() != before;
    });
    if !known {
        return Err(status::NOT_FOUND);
    }
    Ok(super::entity_actions::flag(changed))
}
