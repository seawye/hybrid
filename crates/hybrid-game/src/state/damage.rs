//! Damage types ([`hybrid_item::damage`]) and damage sources.

pub use hybrid_item::damage::*;

use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// `DamageSource`: a type with the entities and position that cause it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageSource {
    pub kind: DamageKind,
    /// The responsible entity (`causingEntity`), e.g. the shooter.
    pub cause: Option<EntityId>,
    /// The entity that hit (`directEntity`), e.g. the arrow.
    pub direct: Option<EntityId>,
    /// `damageSourcePosition`.
    pub position: Option<Vec3>,
    /// The causing entity is a living entity other than a player (difficulty scaling).
    pub cause_is_mob: bool,
    /// Translation key of the causing entity's type, for death messages (`death.attack.mob`).
    pub cause_name: Option<&'static str>,
    /// `getSecondsToDisableBlocking` of the attacker's weapon (axes disable shields).
    pub disable_shield_seconds: f32,
    /// The direct entity is an arrow with a pierce level: blocking items do not stop it.
    pub piercing_arrow: bool,
    /// The motion of the projectile that hit, which the knockback follows
    /// (`Projectile.calculateHorizontalHurtKnockbackDirection`).
    pub projectile_motion: Option<Vec3>,
    /// The player responsible for the damage (`resolvePlayerResponsibleForDamage`): the
    /// causing player, or the owner of a tame wolf that caused it. Set by the callers that
    /// have the entities ([`crate::mob::combat::hurt`]).
    pub responsible_player: Option<EntityId>,
    /// The direct attacker overrides `blockedByItem` (hoglins, zoglins, ravagers): a block
    /// does not push the defender back generically; [`crate::mob::combat::hurt`] runs the
    /// attacker's own reaction afterwards.
    pub own_blocked_by_item: bool,
    /// The causing entity is a player in another world (a projectile's owner found by
    /// `getEntityInAnyDimension`); `cause` is then `None`.
    pub remote: Option<RemoteCause>,
    /// `isCreativePlayer`: the causing entity is a player in creative mode, whose damage the
    /// `Invulnerable` tag does not stop. Set by the callers that have the entities.
    pub cause_creative_player: bool,
    /// Paper's `eventEntityDamager`: the entity the plugins' damage event shows where Vanilla's
    /// source has no direct entity (a wither skull or evoker fangs without an owner).
    pub event_damager: Option<EntityId>,
}

/// A player in another world that caused damage: its UUID, world number and which player
/// object it is ([`crate::state::presence::life`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, hybrid_macros::CutTracked)]
pub struct RemoteCause {
    pub uuid: u128,
    pub world: u16,
    pub life: u64,
}

/// The entities behind a damage source as the enchantments of a hurt player see them, read
/// before the player is borrowed ([`crate::mob::attack::attackers`]).
#[derive(Clone, Copy, Debug)]
pub struct Attackers {
    pub cause: Option<hybrid_gamedata::predicate::EntityFacts>,
    pub direct: Option<hybrid_gamedata::predicate::EntityFacts>,
}

impl DamageSource {
    /// A source without entities (environment damage).
    pub fn of(kind: DamageKind) -> DamageSource {
        DamageSource {
            kind,
            cause: None,
            direct: None,
            position: None,
            cause_is_mob: false,
            cause_name: None,
            disable_shield_seconds: 0.0,
            piercing_arrow: false,
            projectile_motion: None,
            responsible_player: None,
            own_blocked_by_item: false,
            remote: None,
            cause_creative_player: false,
            event_damager: None,
        }
    }

    /// `isDirect`: the causing entity is the direct one; also without any entity.
    pub fn is_direct(&self) -> bool {
        self.cause == self.direct
    }

    /// The horizontal direction towards the attacker for the default knockback
    /// (`hurtServer`): against the projectile's motion, else towards the source position.
    pub fn knockback_direction(&self, target: Vec3) -> (f64, f64) {
        if let Some(m) = self.projectile_motion {
            (-m.x, -m.z)
        } else {
            self.position
                .map_or((0.0, 0.0), |p| (p.x - target.x, p.z - target.z))
        }
    }

    /// `scalesWithDifficulty` for sources without a causing entity.
    pub fn scales_with_difficulty(
        &self,
        types: &DamageTypes,
        cause_is_living_non_player: bool,
    ) -> bool {
        match types.get(self.kind).scaling {
            Scaling::Never => false,
            Scaling::WhenCausedByLivingNonPlayer => cause_is_living_non_player,
            Scaling::Always => true,
        }
    }
}
