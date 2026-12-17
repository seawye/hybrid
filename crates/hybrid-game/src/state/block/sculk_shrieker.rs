use crate::state::block::sculk_vibration;
use crate::state::block::sculk_vibration::VibrationData;

/// The data of a `SculkShriekerBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shrieker {
    /// `warningLevel` of the last shriek.
    pub warning_level: i32,
    /// `VibrationSystem.Data`.
    pub vibration: VibrationData,
    /// The entity UUIDs its `listener` data was loaded with.
    pub loaded: Option<Box<sculk_vibration::LoadedUuids>>,
}

/// `WardenSpawnTracker` of a player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WardenSpawnTracker {
    pub ticks_since_last_warning: i32,
    pub warning_level: i32,
    pub cooldown_ticks: i32,
}
