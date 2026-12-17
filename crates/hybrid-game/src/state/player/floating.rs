/// The floating state of one connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Vanilla's separate flags of the player and the vehicle it steers"
)]
pub struct Floating {
    /// `clientIsFloating`.
    pub(crate) player: bool,
    /// `verticalCollisionBelow` of the player's last move.
    pub(crate) player_below: bool,
    pub(crate) above_ground_ticks: i32,
    /// `clientVehicleIsFloating`.
    pub(crate) vehicle: bool,
    /// `verticalCollisionBelow` of the last move of the vehicle the player steers.
    pub(crate) vehicle_below: bool,
    pub(crate) above_ground_vehicle_ticks: i32,
    /// `allow-flight`, as of the last vehicle move.
    pub(crate) flight_allowed: bool,
}
