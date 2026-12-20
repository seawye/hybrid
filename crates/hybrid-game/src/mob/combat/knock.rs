//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::names;

/// `LivingEntity.knockback(power, xd, zd)`: the new velocity, `None` when the resistance
/// absorbs it.
pub fn knockback(
    velocity: Vec3,
    on_ground: bool,
    power: f64,
    xd: f64,
    zd: f64,
    resistance: f64,
    random: &mut LegacyRandom,
) -> Option<Vec3> {
    let power = power * (1.0 - resistance);
    if power <= 0.0 {
        return None;
    }
    let (mut xd, mut zd) = (xd, zd);
    while xd * xd + zd * zd < f64::from(1.0e-5_f32) {
        xd = (random.next_double() - random.next_double()) * 0.01;
        zd = (random.next_double() - random.next_double()) * 0.01;
    }
    let d = Vec3::new(xd, 0.0, zd).normalize() * power;
    Some(Vec3::new(
        velocity.x / 2.0 - d.x,
        if on_ground {
            (velocity.y / 2.0 + power).min(0.4)
        } else {
            velocity.y
        },
        velocity.z / 2.0 - d.z,
    ))
}

/// Paper's `EntityKnockbackEvent` (`EntityKnockbackByEntityEvent` with an attacker `by`) of
/// `target` about to go from `velocity` to `v` with `power` (after the knockback resistance):
/// the velocity it gets, `None` when cancelled.
pub(super) fn knockback_event(
    ents: &Entities,
    target: EntityId,
    by: Option<EntityId>,
    power: f64,
    velocity: Vec3,
    v: Vec3,
) -> Option<Vec3> {
    use crate::gameplay_actions::{action, knockback_cause};
    let cause = if by.is_some() {
        knockback_cause::ENTITY_ATTACK
    } else {
        knockback_cause::DAMAGE
    };
    let Some(f) = crate::gameplay_actions::fire(ents, action::KNOCKBACK, target, |a| {
        a.other_of(ents, by)
            .cause(cause)
            .amount(power)
            .from(velocity, 0.0, 0.0)
            .to(v - velocity, 0.0, 0.0)
    }) else {
        return Some(v);
    };
    (!f.cancelled).then(|| velocity + f.to)
}

/// `knockback(power, xd, zd)` of a mob, by the attacker `by`.
pub fn apply_knockback_by(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    target: EntityId,
    power: f64,
    xd: f64,
    zd: f64,
    by: Option<EntityId>,
) {
    if super::super::boss::dragon::ignores_knockback(ents, target) {
        return;
    }
    // `Creaking.knockback`: only while it can move.
    if ents.mob(target).is_some_and(|m| {
        m.kind == super::super::Kind::Creaking && !super::super::fam::mount::creaking::can_move(m)
    }) {
        return;
    }
    let Some(resistance) = ents.mob(target).map(|m| {
        let base = m.attrs.knockback_resistance;
        super::super::equipment::attribute(
            data,
            m,
            names::attribute::KNOCKBACK_RESISTANCE,
            base,
            0.0,
            1.0,
        )
    }) else {
        return;
    };
    let Some((e, m)) = ents.mob_entity_mut(target) else {
        return;
    };
    let on_ground = e.as_ref().flags().contains(EntityFlags::ON_GROUND);
    let velocity = e.as_ref().velocity();
    let Some(v) = knockback(
        velocity,
        on_ground,
        power,
        xd,
        zd,
        resistance,
        &mut m.random,
    ) else {
        return;
    };
    let power = power * (1.0 - resistance);
    let Some(v) = knockback_event(ents, target, by, power, velocity, v) else {
        return;
    };
    if let Some(mut e) = ents.store.get_mut(target) {
        e.set_velocity(v);
        e.set_flags(EntityFlags::HAS_IMPULSE, true);
    }
}
