use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// The creaking a heart knows (`creakingInfo`): its UUID and, once resolved
/// (`Either.left`), the live entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub uuid: u128,
    pub entity: Option<EntityId>,
}

/// The data of a `CreakingHeartBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreakingHeart {
    /// `creakingInfo`.
    pub creaking: Option<Link>,
    /// `ticksExisted`.
    pub ticks_existed: i64,
    /// `ticker`: ticks until the next state and creaking check.
    pub ticker: i32,
    /// `emitter`: ticks left of the hurt effect.
    pub emitter: i32,
    /// `emitterTarget`.
    pub emitter_target: Option<Vec3>,
    /// `outputSignal`.
    pub output_signal: i32,
}
