use crate::state::block::piston::resolver::Structure;
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityId;

/// Buffers the piston code reuses between moves (taken while in use, so a piston moved from
/// inside another move gets fresh ones).
#[derive(Debug, Default)]
pub struct Scratch {
    pub(crate) structure: Structure,
    /// `deleteAfterMove`: position, old state, still to delete.
    pub(crate) delete: Vec<(BlockPos, BlockState, bool)>,
    /// `toPushShapes`.
    pub(crate) shapes: Vec<BlockState>,
    /// `toUpdate`.
    pub(crate) to_update: Vec<BlockState>,
    /// Entities near a moving block.
    pub(crate) entities: Vec<EntityId>,
    /// Depth of running `finalTick`s (their landing removes a `moving_piston` legitimately).
    pub(crate) in_final_tick: u32,
    /// `Entity.pistonDeltas` of the entities pistons moved in game tick `deltas_time`.
    pub(crate) deltas: hybrid_base::hash::FxHashMap<EntityId, [f64; 3]>,
    pub(crate) deltas_time: i64,
    /// Collision boxes of a pushed entity's move.
    pub(crate) boxes: Vec<crate::state::motion::Collider>,
}
pub(crate) mod moving {
    use hybrid_base::Direction;
    use hybrid_data::block::BlockState;

    /// The data of a `PistonMovingBlockEntity`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct MovingPiston {
        /// `movedState`: the block that moves (the piston head of an extending piston, the piston
        /// base of a retracting one).
        pub moved_state: BlockState,
        /// `direction`: the piston's facing.
        pub direction: Direction,
        /// `extending`.
        pub extending: bool,
        /// `isSourcePiston`: the piston itself (its head or base), not a pushed block.
        pub source: bool,
        /// `progress`.
        pub progress: f32,
        /// `progressO`.
        pub progress_o: f32,
        /// `lastTicked`: the game time of the last tick.
        pub last_ticked: i64,
    }
}

pub(crate) mod resolver {
    use hybrid_base::BlockPos;

    /// A resolved structure; the lists are reused between resolutions.
    #[derive(Debug, Default)]
    pub struct Structure {
        /// `toPush`, in Vanilla's order.
        pub to_push: Vec<BlockPos>,
        /// `toDestroy`.
        pub to_destroy: Vec<BlockPos>,
        /// Scratch for `reorderListAtCollision`.
        pub(crate) reorder: Vec<BlockPos>,
    }
}
