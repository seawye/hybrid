use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// `VibrationInfo`: a vibration on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vibration {
    /// The game event.
    pub event: u16,
    /// Distance from its origin to the listener.
    pub distance: f32,
    /// Where it started.
    pub pos: Vec3,
    /// The entity that caused it.
    pub source: Option<EntityId>,
    /// The owner of the projectile that caused it (`projectileOwnerUuid`).
    pub projectile_owner: Option<EntityId>,
}

/// `VibrationSystem.Data` with its `VibrationSelector`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VibrationData {
    /// `currentVibration`.
    pub current: Option<Vibration>,
    /// `travelTimeInTicks`.
    pub travel_time: i32,
    /// `VibrationSelector.currentVibrationData`: the candidate and the game time it came.
    pub candidate: Option<(Vibration, i64)>,
    /// `reloadVibrationParticle`: loaded data shows its travelling vibration again.
    pub reload: bool,
}

/// The entity UUIDs a block listener's `listener` data was loaded with, for the vibrations
/// they belong to: `VibrationInfo` keeps its `source` and `projectile_owner` UUIDs and finds
/// the entities when it is used (`getEntity(level)`), so entities that load after the block
/// (or never) keep them across saves.
#[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
pub struct LoadedUuids(pub(crate) Vec<(Vibration, [Option<u128>; 2])>);
