//! The entity properties of hits, healing and visibility: `NO_DAMAGE_TICKS`, `LAST_DAMAGE`,
//! `MAX_NO_DAMAGE_TICKS` (`LivingEntity.getNoDamageTicks`, `getLastDamage`,
//! `getMaximumNoDamageTicks`), `HURT_DIRECTION` (`LivingEntity.getHurtDirection`), a player's
//! food rates (`HumanEntity.getSaturatedRegenRate`,
//! `getUnsaturatedRegenRate`, `getStarvationRate`) and `VISIBLE_BY_DEFAULT`
//! (`Entity.isVisibleByDefault`).

use hybrid_abi::entities::prop;
use hybrid_abi::status;
use hybrid_game::entities::Entities;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::PluginWorld;
use super::player_props::{float, whole};

type Result<T> = std::result::Result<T, i32>;

/// Vanilla's ticks of invulnerability after a full hit (`invulnerableDuration`).
const NO_DAMAGE_TICKS: i32 = 20;

/// Whether `prop` is one of this module's.
fn ours(prop: u32) -> bool {
    matches!(
        prop,
        prop::NO_DAMAGE_TICKS
            | prop::LAST_DAMAGE
            | prop::MAX_NO_DAMAGE_TICKS
            | prop::VISIBLE_BY_DEFAULT
            | prop::PLAYER_SATURATED_REGEN_RATE
            | prop::PLAYER_UNSATURATED_REGEN_RATE
            | prop::PLAYER_STARVATION_RATE
            | prop::HURT_DIRECTION
    )
}

/// Whether `prop` is one of a player's food rates.
fn food_rate(prop: u32) -> bool {
    matches!(
        prop,
        prop::PLAYER_SATURATED_REGEN_RATE
            | prop::PLAYER_UNSATURATED_REGEN_RATE
            | prop::PLAYER_STARVATION_RATE
    )
}

/// One of this module's properties, `None` for the others.
pub(super) fn get(entities: &Entities, id: EntityId, p: u32) -> Option<Result<f64>> {
    if !ours(p) {
        return None;
    }
    if p == prop::VISIBLE_BY_DEFAULT {
        let e = entities.store.get(id)?;
        let hidden = e.flags().contains(EntityFlags::HIDDEN_BY_DEFAULT);
        return Some(Ok(if hidden { 0.0 } else { 1.0 }));
    }
    if p == prop::HURT_DIRECTION {
        // Only a player's camera tilts on the server; the other living entities' stays 0.
        return Some(match (entities.player(id), entities.mob(id)) {
            (Some(player), _) => Ok(f64::from(player.survival.hurt_dir)),
            (None, Some(_)) => Ok(0.0),
            (None, None) => Err(status::INVALID_ARGUMENT),
        });
    }
    if food_rate(p) {
        let Some(player) = entities.player(id) else {
            return Some(Err(status::INVALID_ARGUMENT));
        };
        let rates = player.survival.food.rates;
        return Some(Ok(f64::from(match p {
            prop::PLAYER_SATURATED_REGEN_RATE => rates.saturated,
            prop::PLAYER_UNSATURATED_REGEN_RATE => rates.unsaturated,
            _ => rates.starvation,
        })));
    }
    let (cooldown, last, max) = if let Some(player) = entities.player(id) {
        let s = &player.survival;
        (s.damage_cooldown, s.last_hurt, s.max_damage_cooldown)
    } else if let Some(m) = entities.mob(id) {
        let max = entities
            .kinds_of(id)
            .and_then(|p| p.max_damage_cooldown.get(&id))
            .copied()
            .unwrap_or(NO_DAMAGE_TICKS);
        (m.damage_cooldown, m.last_hurt, max)
    } else {
        return Some(Err(status::INVALID_ARGUMENT));
    };
    Some(Ok(match p {
        prop::NO_DAMAGE_TICKS => f64::from(cooldown),
        prop::LAST_DAMAGE => f64::from(last),
        _ => f64::from(max),
    }))
}

/// Sets one of this module's properties, `None` for the others. A changed default visibility
/// makes the world's players check their views again with the next tracker update.
pub(super) fn set(w: &mut PluginWorld<'_>, id: EntityId, p: u32, value: f64) -> Option<Result<()>> {
    if !ours(p) {
        return None;
    }
    if p == prop::VISIBLE_BY_DEFAULT {
        return Some(set_visible_by_default(w, id, value));
    }
    let entities = w.0.entities_mut();
    if food_rate(p) {
        return Some(set_food_rate(entities, id, p, value));
    }
    if p == prop::HURT_DIRECTION {
        return Some(match entities.player_mut(id) {
            Some(player) => float(value, f32::MIN..=f32::MAX).map(|v| player.survival.hurt_dir = v),
            None => Err(status::INVALID_ARGUMENT),
        });
    }
    Some(set_hurt(entities, id, p, value))
}

fn set_visible_by_default(w: &mut PluginWorld<'_>, id: EntityId, value: f64) -> Result<()> {
    let entities = w.0.entities_mut();
    let hidden = whole(value, 0..=1)? == 0;
    let mut e = entities.store.get_mut(id).ok_or(status::NOT_FOUND)?;
    if e.as_ref().flags().contains(EntityFlags::HIDDEN_BY_DEFAULT) == hidden {
        return Ok(());
    }
    e.set_flags(EntityFlags::HIDDEN_BY_DEFAULT, hidden);
    let uuid = e.as_ref().uuid();
    for (_, player) in entities.all_players_mut() {
        player.connection.movement.chunk_move = true;
    }
    // PlayerData may be lent to an event. The roster holds the same connection. What the
    // players were told about it goes, as `resetAndHideEntity` and `resetAndShowEntity` do.
    let players = &w.1.parts().roster.players;
    let own = players.presence(crate::player_list::Uuid(uuid));
    let tab = players.change_sight(uuid, |players| {
        if let Some((_, presence)) = &own {
            presence.set_hidden_by_default(hidden);
        }
        for p in players {
            p.presence.tell(uuid, None);
        }
    });
    if hidden {
        for viewer in w.0.viewers_now(id) {
            w.0.stop_showing(viewer, id);
        }
        for viewer in w.0.seen_by(id).to_vec() {
            w.0.stop_showing(viewer, id);
        }
    }
    tab.send();
    Ok(())
}

fn set_food_rate(entities: &mut Entities, id: EntityId, p: u32, value: f64) -> Result<()> {
    let player = entities.player_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    let rate = whole(value, 0..=i32::MAX)?;
    let rates = &mut player.survival.food.rates;
    match p {
        prop::PLAYER_SATURATED_REGEN_RATE => rates.saturated = rate,
        prop::PLAYER_UNSATURATED_REGEN_RATE => rates.unsaturated = rate,
        _ => rates.starvation = rate,
    }
    Ok(())
}

fn set_hurt(entities: &mut Entities, id: EntityId, p: u32, value: f64) -> Result<()> {
    if let Some(player) = entities.player_mut(id) {
        let s = &mut player.survival;
        match p {
            prop::NO_DAMAGE_TICKS => s.damage_cooldown = whole(value, 0..=i32::MAX)?,
            // Paper casts any value, Infinity and NaN included.
            prop::LAST_DAMAGE => s.last_hurt = value as f32,
            _ => s.max_damage_cooldown = whole(value, 0..=i32::MAX)?,
        }
        return Ok(());
    }
    if p == prop::MAX_NO_DAMAGE_TICKS {
        entities.mob(id).ok_or(status::INVALID_ARGUMENT)?;
        // Kept only while it differs from Vanilla's: no memory for the other mobs.
        match whole(value, 0..=i32::MAX)? {
            NO_DAMAGE_TICKS => entities
                .kinds_of_mut(id)
                .and_then(|p| p.max_damage_cooldown.remove(&id)),
            max => entities
                .kinds_of_mut(id)
                .and_then(|p| p.max_damage_cooldown.insert(id, max)),
        };
        return Ok(());
    }
    let m = entities.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    match p {
        prop::NO_DAMAGE_TICKS => m.damage_cooldown = whole(value, 0..=i32::MAX)?,
        _ => m.last_hurt = value as f32,
    }
    Ok(())
}

/// `Damageable.damage`: `hurtServer` with a source as the plugin describes it, on this world's
/// thread as `/damage` hurts. Whether the entity was hurt.
pub(super) fn damage(
    w: &mut PluginWorld<'_>,
    entity: u128,
    amount: f32,
    spec: &hybrid_abi::entities::DamageSpec,
) -> hybrid_plugin_host::api::Result<bool> {
    use hybrid_plugin_host::api::{Error, keys};
    if (spec.size as usize) < size_of::<hybrid_abi::entities::DamageSpec>() {
        return Err(Error::invalid("the damage record is too small"));
    }
    let position =
        (spec.has_pos != 0).then(|| hybrid_base::Vec3::new(spec.pos.x, spec.pos.y, spec.pos.z));
    if !amount.is_finite()
        || position.is_some_and(|p| !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()))
    {
        return Err(Error::invalid("the amount or the position is not finite"));
    }
    let global = w.1;
    let types = &global.parts().world.level.damage_types;
    let kind = match keys::name(spec.kind) {
        None => types.generic,
        Some(name) => types
            .kind(name)
            .ok_or_else(|| Error::not_found(format!("no damage type {name}")))?,
    };
    let entities = w.0.entities();
    let find = |uuid: hybrid_abi::Uuid| -> hybrid_plugin_host::api::Result<Option<EntityId>> {
        if uuid.is_nil() {
            return Ok(None);
        }
        entities
            .store
            .by_uuid(uuid.to_u128())
            .map(Some)
            .ok_or_else(|| Error::not_found("the causing or direct entity is not in this world"))
    };
    let target = entities
        .store
        .by_uuid(entity)
        .ok_or_else(|| Error::not_found("the entity is not in this world"))?;
    let (direct, cause) = (find(spec.direct)?, find(spec.causing)?);
    // The causing mob's kind (difficulty scaling, the death message's killer).
    let cause_kind = cause
        .or(direct)
        .and_then(|id| entities.store.get(id))
        .and_then(|e| hybrid_game::mob::Kind::by_name(e.kind().name()));
    let source = hybrid_game::survival::DamageSource {
        kind,
        cause: cause.or(direct),
        direct,
        position: position.or_else(|| {
            direct
                .and_then(|id| entities.store.get(id))
                .map(|e| e.pos())
        }),
        cause_is_mob: cause_kind.is_some(),
        cause_name: cause_kind.map(hybrid_game::mob::Kind::translation_key),
        ..hybrid_game::survival::DamageSource::of(kind)
    };
    let world = global.parts().world;
    let dimension = world.dimensions.name_or_overworld(w.0.id());
    let (w_level, w_frame) = w.0.level_and_frame();
    Ok(hybrid_command_exec::hurt_any(
        w_level, w_frame, dimension, target, source, amount,
    ))
}
