use crate::state::damage::DamageSource;
use hybrid_world::entity::EntityId;

/// Damage or the death of a player or an effect applied by another entity, kept until the
/// world's entities are at hand (`LivingEntity.hurtServer`'s triggers, `awardKillScore`,
/// `EFFECTS_CHANGED`).
#[derive(Clone, Copy, Debug)]
pub enum PendingCombat {
    /// `ENTITY_HURT_PLAYER` and the causing player's `PLAYER_HURT_ENTITY`.
    Hurt {
        source: DamageSource,
        damage: f32,
        blocked: bool,
    },
    /// `ENTITY_KILLED_PLAYER` and the killing player's `PLAYER_KILLED_ENTITY`.
    Died {
        source: DamageSource,
        killer: EntityId,
    },
    /// `EFFECTS_CHANGED` of an effect another entity applied (`onEffectAdded`,
    /// `onEffectUpdated` with a source).
    EffectsChanged { source: EntityId },
}
