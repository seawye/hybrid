use crate::status::attribute::{Attribute, Modifiers};
use hybrid_world::entity::{Dimensions, Pose};

/// `Player.getDefaultDimensions(pose)`.
pub fn dimensions(pose: Pose) -> Dimensions {
    let (width, height) = match pose {
        Pose::Crouching => (0.6, 1.5),
        Pose::Swimming | Pose::FallFlying | Pose::SpinAttack => (0.6, 0.6),
        Pose::Sleeping | Pose::Dying => (0.2, 0.2),
        _ => (0.6, 1.8),
    };
    Dimensions { width, height }
}

/// `LivingEntity.getDimensions`: the pose's size scaled by `minecraft:scale` (sleeping and
/// dying are fixed).
pub fn scaled_dimensions(pose: Pose, scale: f64) -> Dimensions {
    let d = dimensions(pose);
    if matches!(pose, Pose::Sleeping | Pose::Dying) {
        return d;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::as_conversions,
        reason = "Java's primitive cast"
    )]
    let s = scale as f32;
    Dimensions {
        width: d.width * s,
        height: d.height * s,
    }
}

/// `Player.getEyeHeight(pose)`: the `EntityDimensions.eyeHeight` of the pose (`Avatar.POSES`)
/// scaled by `minecraft:scale` (`scale`); sleeping and dying have fixed dimensions.
pub fn eye_height(pose: Pose, scale: f64) -> f64 {
    let eye: f32 = match pose {
        Pose::Sleeping => return f64::from(0.2f32),
        Pose::Dying => return f64::from(1.62f32),
        Pose::Crouching => 1.27,
        Pose::Swimming | Pose::FallFlying | Pose::SpinAttack => 0.4,
        _ => 1.62,
    };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::as_conversions,
        reason = "Java's (float) getScale()"
    )]
    let s = scale as f32;
    f64::from(eye * s)
}

/// [`eye_height`] of the player `id` in its current pose and scale (0 without the entity).
pub fn player_eye_height(
    ents: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
) -> f64 {
    let Some(e) = ents.store.get(id) else {
        return 0.0;
    };
    let scale = ents
        .player(id)
        .map_or(1.0, |p| scale_of(&p.survival.effects.modifiers));
    eye_height(e.pose(), scale)
}

/// `LivingEntity.getScale` without the age: the `minecraft:scale` value of a mob or player
/// (1 for nearly every entity: one branch).
pub fn scale_of(m: &Modifiers) -> f64 {
    if m.is_empty() {
        return 1.0;
    }
    m.value(Attribute::SCALE, 1.0)
}
