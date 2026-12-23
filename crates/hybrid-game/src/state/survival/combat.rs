use crate::state::damage::{DamageKind, DamageSource};
use hybrid_base::Vec3;
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

/// `FallLocation`: where a fall started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallLocation {
    Generic,
    Ladder,
    Vines,
    WeepingVines,
    TwistingVines,
    Scaffolding,
    OtherClimbable,
    Water,
}

/// `getDisplayName` of an entity behind a damage source and the display name of the item in
/// its main hand when that has a custom name (`getMainHandItem`, living entities only).
#[derive(Clone, Debug, PartialEq)]
pub struct AttackerName {
    pub name: Component,
    pub item: Option<Component>,
}

/// The names of a damage source's entities, resolved when the damage is taken by callers that
/// have the entities (the death message needs them after the entities may be gone). Boxed: a
/// tracker keeps one per hit, and most hits have no entity to name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceNames {
    /// The causing entity (`getEntity`).
    pub cause: Option<Box<AttackerName>>,
    /// The direct entity (`getDirectEntity`).
    pub direct: Option<Box<Component>>,
    /// The player responsible for the damage (`resolvePlayerResponsibleForDamage`).
    pub responsible: Option<Box<Component>>,
    /// Network ids of the causing and the direct entity (`ClientboundDamageEventPacket`).
    pub cause_id: Option<i32>,
    pub direct_id: Option<i32>,
    /// The causing entity's UUID (for the plugins' knockback event).
    pub cause_uuid: Option<u128>,
    /// The responsible player's UUID (`lastHurtByPlayer`'s `EntityReference`).
    pub responsible_uuid: Option<u128>,
    /// Which player objects the causing entity and the responsible player are
    /// ([`crate::state::presence::life`]; 0 for no player).
    pub lives: (u64, u64),
}

/// `CombatEntry`: a hit as the death messages and the plugins read it. A tracker keeps one per
/// hit, so it holds only that part of the damage source and the names of its entities.
#[derive(Clone, Debug, PartialEq)]
pub struct CombatEntry {
    /// The damage type.
    pub kind: DamageKind,
    pub fall_location: Option<FallLocation>,
    pub damage: f32,
    pub fall_distance: f32,
    /// The causing entity (`getEntity`).
    pub cause: Option<EntityId>,
    /// The direct entity (`getDirectEntity`).
    pub direct: Option<EntityId>,
    /// `damageSourcePosition`, else the direct entity's position at the hit.
    pub position: Option<Vec3>,
    /// Translation key of the causing entity's type ([`DamageSource::cause_name`]).
    pub cause_name: Option<&'static str>,
    /// The causing entity's name ([`SourceNames::cause`]).
    pub cause_display: Option<Box<AttackerName>>,
    /// The direct entity's name ([`SourceNames::direct`]).
    pub direct_display: Option<Box<Component>>,
}

impl CombatEntry {
    /// The entry of a hit of `damage` from `source`, whose entities have `names`.
    pub fn new(
        source: &DamageSource,
        damage: f32,
        fall_location: Option<FallLocation>,
        fall_distance: f32,
        names: SourceNames,
    ) -> Self {
        CombatEntry {
            kind: source.kind,
            fall_location,
            damage,
            fall_distance,
            cause: source.cause,
            direct: source.direct,
            position: source.position,
            cause_name: source.cause_name,
            cause_display: names.cause,
            direct_display: names.direct,
        }
    }
}

/// `CombatTracker`. `tick_count` is the owner's `tickCount`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CombatTracker {
    pub(crate) entries: Vec<CombatEntry>,
    pub(crate) last_damage_time: i32,
    pub(crate) combat_start_time: i32,
    pub(crate) combat_end_time: i32,
    pub(crate) in_combat: bool,
    pub(crate) taking_damage: bool,
}
