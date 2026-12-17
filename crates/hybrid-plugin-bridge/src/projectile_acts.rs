//! The projectile actions of entities 1.13 of the world a plugin call runs on: a projectile
//! hitting an entity now, whether it could hit one, a thrown potion breaking, a TNT minecart
//! exploding with a given power and a fishing hook waiting anew or reeled in. Each runs the
//! game's own code path.

use hybrid_abi::Value;
use hybrid_abi::entities::{ActionSpec, entity_action as action};
use hybrid_abi::status;
use hybrid_base::Vec3;
use hybrid_game::entities::Entities;
use hybrid_game::level::Level;
use hybrid_game::mob::{self, MobContext};
use hybrid_game::survival::Env;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::EntityId;

use super::PluginWorld;
use super::entity_gaps::{flag, int};
use super::player_props::any_entity;

type Result<T> = std::result::Result<T, i32>;

/// Runs one of this module's actions, `None` for the others.
pub(super) fn act(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<Value>> {
    Some(match spec.action {
        action::POTION_SPLASH => run(w, entity, |level, ents, env, cx, id| {
            mob::splash_now(level, ents, env, cx, id).then_some(flag(true))
        }),
        action::EXPLODE_POWER => explode_power(w, entity, spec.arg),
        action::PROJECTILE_HIT => projectile_hit(w, entity, spec),
        action::PROJECTILE_CAN_HIT => can_hit(w, entity, spec),
        action::HOOK_RESET => run(w, entity, |_, ents, _, _, id| {
            hybrid_game::fishing::reset_fishing(ents, id).then_some(flag(true))
        }),
        action::HOOK_RETRIEVE => hook_retrieve(w, entity, spec.arg),
        _ => return None,
    })
}

/// Runs `f` on the entity in its world; none from `f` is [`status::INVALID_ARGUMENT`].
fn run(
    w: &mut PluginWorld<'_>,
    entity: u128,
    f: impl FnOnce(&Level, &mut Entities, &mut Env<'_>, &mut MobContext, EntityId) -> Option<Value>,
) -> Result<Value> {
    let id = any_entity(w.0.entities(), entity)?;
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    w_frame
        .with_entities(w_level, &dimension, |l, e, env, cx| f(l, e, env, cx, id))
        .ok_or(status::INVALID_ARGUMENT)
}

/// The entity `target` of the action in this world; [`status::INVALID_ARGUMENT`] when it is
/// not there (another world's or gone).
fn target_of(w: &PluginWorld<'_>, spec: &ActionSpec) -> Result<EntityId> {
    any_entity(w.0.entities(), spec.target.to_u128()).map_err(|_| status::INVALID_ARGUMENT)
}

/// The text an action takes ([`ActionSpec::data`]), empty when the record has none.
fn data(spec: &ActionSpec) -> Result<&str> {
    if spec.data.len == 0 {
        return Ok("");
    }
    // SAFETY: the plugin's string is valid for the call (the record holds `data`, checked
    // by the caller).
    let bytes = unsafe { spec.data.as_bytes() };
    std::str::from_utf8(bytes).map_err(|_| status::INVALID_ARGUMENT)
}

/// The hit location `x y z` of [`action::PROJECTILE_HIT`], none when empty.
fn hit_at(text: &str) -> Result<Option<Vec3>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let mut parts = text.split_ascii_whitespace();
    let mut next = || match parts.next().map(str::parse::<f64>) {
        Some(Ok(v)) if v.is_finite() => Ok(v),
        _ => Err(status::INVALID_ARGUMENT),
    };
    let at = Vec3::new(next()?, next()?, next()?);
    if parts.next().is_some() {
        return Err(status::INVALID_ARGUMENT);
    }
    Ok(Some(at))
}

/// `Projectile.hitEntity(entity[, vector])`: whether it hit (false when the hit event was
/// cancelled).
fn projectile_hit(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let at = hit_at(data(spec)?)?;
    let target = target_of(w, spec)?;
    run(w, entity, |level, ents, env, cx, id| {
        mob::plugin_hit(level, ents, env, cx, id, target, at).map(flag)
    })
}

/// `Projectile.canHitEntity(entity)`.
fn can_hit(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let id = any_entity(w.0.entities(), entity)?;
    let target = target_of(w, spec)?;
    mob::plugin_can_hit(w.0.entities(), id, target)
        .map(flag)
        .ok_or(status::INVALID_ARGUMENT)
}

/// `ExplosiveMinecart.explode(power)`: `arg` thousandths of the squared speed Vanilla passes.
fn explode_power(w: &mut PluginWorld<'_>, entity: u128, arg: i64) -> Result<Value> {
    if arg < 0 {
        return Err(status::INVALID_ARGUMENT);
    }
    #[allow(clippy::cast_precision_loss, reason = "thousandths of a power")]
    let power = arg as f64 / 1000.0;
    run(w, entity, |_, ents, env, cx, id| {
        hybrid_game::minecart::explode_tnt_with(ents, env, cx, id, power).then_some(flag(true))
    })
}

/// `FishHook.retrieve(hand)`: the owner reels in with the rod in hand `arg` (0 main, 1 off);
/// writes the damage the rod would take (it takes none).
fn hook_retrieve(w: &mut PluginWorld<'_>, entity: u128, arg: i64) -> Result<Value> {
    let hand = match arg {
        0 => Hand::MainHand,
        1 => Hand::OffHand,
        _ => return Err(status::INVALID_ARGUMENT),
    };
    run(w, entity, |level, ents, env, cx, id| {
        let ids = level.network_ids();
        hybrid_game::fishing::plugin_retrieve(level, ents, env, cx, ids, id, hand)
            .map(|damage| int(i64::from(damage)))
    })
}

#[cfg(test)]
mod tests {
    use super::hit_at;
    use hybrid_base::Vec3;

    #[test]
    fn hit_location_is_three_numbers_or_none() {
        assert_eq!(hit_at(""), Ok(None));
        assert_eq!(hit_at(" 1 2.5 -3 "), Ok(Some(Vec3::new(1.0, 2.5, -3.0))));
        assert!(hit_at("1 2").is_err());
        assert!(hit_at("1 2 3 4").is_err());
        assert!(hit_at("1 x 3").is_err());
        assert!(hit_at("1 NaN 3").is_err());
    }
}
