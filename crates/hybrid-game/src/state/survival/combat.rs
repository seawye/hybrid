use crate::state::damage::DamageSource;
use hybrid_protocol::text::Component;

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

/// `CombatEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct CombatEntry {
    pub source: DamageSource,
    pub damage: f32,
    pub fall_location: Option<FallLocation>,
    pub fall_distance: f32,
    /// The names of the source's entities.
    pub names: SourceNames,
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
