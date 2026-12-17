use crate::state::block::sculk_vibration::VibrationData;

/// The data of a `SculkSensorBlockEntity` (`CalibratedSculkSensorBlockEntity` if `calibrated`)
/// with its `VibrationSystem.Data`.
#[derive(Clone, Debug, PartialEq)]
pub struct SculkSensor {
    /// A calibrated sensor (listener radius 16, filtered by the signal behind it).
    pub calibrated: bool,
    /// `lastVibrationFrequency`.
    pub last_vibration_frequency: i32,
    /// `VibrationSystem.Data`.
    pub vibration: VibrationData,
    /// The entity UUIDs its `listener` data was loaded with.
    pub loaded: Option<Box<crate::state::block::sculk_vibration::LoadedUuids>>,
    /// Paper's listener range (a plugin's, saved as [`LISTENER_RANGE_KEY`]), `None`:
    /// Vanilla's.
    pub listener_range: Option<i32>,
}
