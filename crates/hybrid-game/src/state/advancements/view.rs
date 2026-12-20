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
    /// [`PendingCombat::Died`] by a player in another world (its UUID and world number):
    /// its `awardKillScore` runs there ([`crate::advancements::take_remote_kills`]).
    DiedElsewhere {
        source: DamageSource,
        killer: u128,
        world: u16,
    },
    /// `EFFECTS_CHANGED` of an effect another entity applied (`onEffectAdded`,
    /// `onEffectUpdated` with a source).
    EffectsChanged { source: EntityId },
}

/// A death credited to a player in another world ([`PendingCombat::DiedElsewhere`], a mob
/// killed by the projectile of a player there): what that world needs of the victim's for the
/// killer's `awardKillScore`.
#[derive(Debug)]
pub struct RemoteKill {
    /// The killer's UUID and world number.
    pub killer: u128,
    pub world: u16,
    /// The victim's UUID, score holder name, type and view (`PLAYER_KILLED_ENTITY`).
    pub victim: u128,
    pub victim_name: String,
    pub victim_kind: hybrid_data::entity::EntityTypeId,
    pub victim_view: Option<super::trigger::Snapshot>,
    /// The killing blow as the victim's world sees it.
    pub damage: hybrid_gamedata::advancements::predicate::DamageView,
    /// Whether the victim listens for `ENTITY_KILLED_PLAYER` (which needs the killer's view).
    pub victim_listens: bool,
}

/// What a world owes a player in another world that owns one of its projectiles
/// (`getEntityInAnyDimension`), sent there after the tick ([`crate::state::Entities`]'s
/// `remote_awards`).
#[derive(Debug)]
pub enum RemoteAward {
    /// `awardKillScore` of a mob it killed.
    Kill(RemoteKill),
    /// A criterion trigger of the player (`PLAYER_HURT_ENTITY`, `KILLED_BY_ARROW`): its UUID,
    /// world number and the event.
    Trigger {
        player: u128,
        world: u16,
        kind: super::trigger::TriggerKind,
        event: Box<super::trigger::Event>,
    },
    /// A packet to the player (`ARROW_HIT_PLAYER`).
    Packet {
        player: u128,
        packet: std::sync::Arc<hybrid_protocol::SharedPacket>,
    },
}
