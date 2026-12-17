use hybrid_base::Vec3;
use hybrid_world::entity::EntityId;

/// What a falling block's damage is (`Fallable.getFallDamageSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallingDamage {
    /// `falling_block`.
    Block,
    /// `falling_anvil`.
    Anvil,
    /// `falling_stalactite`.
    Stalactite,
}

/// A living entity a landing falling block hurts, for the mob system to apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallingHurt {
    pub target: EntityId,
    /// The falling block (the direct and causing entity) and where it was.
    pub source: EntityId,
    pub pos: Vec3,
    pub kind: FallingDamage,
    pub amount: f32,
}
