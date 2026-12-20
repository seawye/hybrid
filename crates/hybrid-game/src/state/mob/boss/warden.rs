use crate::output::GameEventContext;
use crate::state::block::sculk_vibration::VibrationData;
use crate::state::game_event::Listener;
use crate::state::mob::boss::warden::anger::AngerManagement;
use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// The kind state.
#[derive(Debug, Default)]
pub struct State {
    /// `angerManagement`.
    pub anger: AngerManagement,
    /// `vibrationData`.
    pub vibration: VibrationData,
    /// The source and projectile owner UUIDs of its vibrations (`VibrationInfo`).
    pub vibration_uuids: Option<Box<crate::state::block::sculk_vibration::LoadedUuids>>,
    /// The registered game event listener.
    pub listener: Option<Listener>,
    /// `CLIENT_ANGER_LEVEL`.
    pub client_anger: i32,
}

/// Anger names entities and numbers, never stacks.
impl crate::state::cut::CutState for State {}

/// Level changes of the warden and sculk machinery, applied right after the mob tick that
/// queued them (the tick only reads the level).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LevelAction {
    /// `gameEvent(event, pos, context)`.
    GameEvent {
        event: u16,
        pos: Vec3,
        context: GameEventContext,
    },
    /// Moves a game event listener between sections.
    Listener {
        remove: Option<Listener>,
        add: Option<Listener>,
    },
    /// A mob died next to a sculk catalyst: the catalyst takes its experience.
    SculkDeath { pos: Vec3, experience: i32 },
    /// A lightning bolt at `pos` (`summon_entity` of Channeling); `cause` is the player who
    /// owns the enchanted item (`setCause`).
    Lightning { pos: Vec3, cause: Option<EntityId> },
}
pub(crate) mod ai {
    /// The warden's sensors (`SensorType.NEAREST_PLAYERS` is the brain's own).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Sensor {
        /// `SensorType.WARDEN_ENTITY_SENSOR`.
        WardenEntity,
    }

    /// The warden's own behaviours.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Behavior {
        /// `SetWardenLookTarget`.
        SetWardenLookTarget,
        /// `Emerging(EMERGE_DURATION)`.
        Emerging,
        /// `ForceUnmount` (wardens never ride).
        ForceUnmount,
        /// `Digging(DIGGING_DURATION)`.
        Digging,
        /// `SetRoarTarget(Warden::getEntityAngryAt)`.
        SetRoarTarget,
        /// `TryToSniff`.
        TryToSniff,
        /// `Roar`.
        Roar,
        /// `DIG_COOLDOWN_SETTER`.
        DigCooldownSetter,
        /// `StopAttackingIfTargetInvalid` of the fight activity.
        StopAttackingIfTargetInvalid,
        /// `SetEntityLookTarget(isTarget, followRange)`.
        SetEntityLookTarget,
        /// `SetWalkTargetFromAttackTargetIfTargetOutOfReach(1.2)`.
        SetWalkTargetFromAttackTarget,
        /// `SonicBoom`.
        SonicBoom,
        /// `MeleeAttack(18)`.
        MeleeAttack,
        /// `GoToTargetLocation(DISTURBANCE_LOCATION, 2, 0.7)`.
        GoToTargetLocation,
        /// `Sniffing(SNIFFING_DURATION)`.
        Sniffing,
    }
}

pub(crate) mod anger {
    use hybrid_world::entity::EntityId;

    /// One suspect: the entity, its UUID (for saving) and whether it is a player.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Suspect {
        pub id: EntityId,
        pub uuid: u128,
        pub player: bool,
        pub anger: i32,
    }

    /// `AngerManagement`: anger per suspect, sorted with the angriest (angry players first) on top,
    /// plus the anger of suspects that are not loaded (by UUID).
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct AngerManagement {
        /// `conversionDelay`.
        pub conversion_delay: i32,
        /// `highestAnger`.
        pub highest_anger: i32,
        /// `suspects` with `angerBySuspect`, sorted.
        pub suspects: Vec<Suspect>,
        /// `angerByUuid`.
        pub by_uuid: Vec<(u128, i32)>,
    }
}
