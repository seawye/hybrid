use hybrid_base::BlockPos;

// --- End gateways ------------------------------------------------------------------------

/// The data of an End gateway (`TheEndGatewayBlockEntity`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gateway {
    /// `age`: ticks since it was placed (the beam fades in over the first 200).
    pub age: i64,
    /// `teleportCooldown`.
    pub cooldown: i32,
    /// `exitPortal`.
    pub exit: Option<BlockPos>,
    /// `exactTeleport`: arrive exactly at the exit instead of on the tallest block near it.
    pub exact: bool,
}
