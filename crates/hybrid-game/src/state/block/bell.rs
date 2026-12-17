use hybrid_base::Direction;
use hybrid_world::entity::EntityId;

/// The data of a `BellBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bell {
    /// `lastRingTimestamp`.
    pub last_ring: i64,
    /// `nearbyEntities`: the living entities within 48 blocks at the last search.
    pub nearby: Option<Vec<EntityId>>,
    /// `resonating`.
    pub resonating: bool,
    /// `ticks`: ticks since the last ring while shaking.
    pub ticks: i32,
    /// `shaking`.
    pub shaking: bool,
    /// `clickDirection`.
    pub click_direction: Option<Direction>,
    /// `resonationTicks`.
    pub resonation_ticks: i32,
}
