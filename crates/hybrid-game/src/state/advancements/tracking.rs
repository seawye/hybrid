use hybrid_base::Vec3;

/// A player's remembered positions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tracking {
    /// `levitationStartPos` and `levitationStartTime`.
    pub levitation: Option<(Vec3, i32)>,
    /// `startingToFallPosition`.
    pub falling_from: Option<Vec3>,
    /// `enteredNetherPosition` (saved as `entered_nether_pos`).
    pub entered_nether: Option<Vec3>,
    /// `enteredLavaOnVehiclePosition`.
    pub lava_vehicle_from: Option<Vec3>,
    /// `currentExplosionImpactPos` (saved as `last_explosion_impact_pos`); the cause is
    /// [`super::PlayerAdvancements::explosion_cause`].
    pub explosion: Option<Vec3>,
}
