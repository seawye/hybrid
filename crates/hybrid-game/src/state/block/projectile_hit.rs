use crate::state::callback::{World, WorldTypes};
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityId;

/// A projectile hit on a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectileHit {
    /// The projectile.
    pub projectile: EntityId,
    /// The hit location.
    pub at: Vec3,
    /// The face hit (`BlockHitResult.getDirection`).
    pub face: Direction,
    /// The projectile's speed when it hit (`getDeltaMovement().length()`).
    pub speed: f64,
}

/// `onProjectileHit(level, state, hitResult, projectile)`.
pub type ProjectileHitFn<C = World> =
    fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, &ProjectileHit);
