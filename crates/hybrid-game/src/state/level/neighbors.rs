use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::{BlockId, BlockState};

/// One queued update (`CollectingNeighborUpdater.NeighborUpdates`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Update {
    /// `ShapeUpdate`.
    Shape {
        direction: Direction,
        neighbour_state: BlockState,
        pos: BlockPos,
        neighbour_pos: BlockPos,
        flags: u32,
        limit: i32,
    },
    /// `SimpleNeighborUpdate`.
    Simple { pos: BlockPos, source: BlockId },
    /// `FullNeighborUpdate`: the update of a given state.
    Full {
        state: BlockState,
        pos: BlockPos,
        source: BlockId,
        moved: bool,
    },
    /// `MultiNeighborUpdate`: the neighbours of `source_pos` except `skip`, one per step.
    Multi {
        source_pos: BlockPos,
        source: BlockId,
        skip: Option<Direction>,
        index: usize,
    },
}

/// The updater state of a level.
#[derive(Debug)]
pub struct NeighborUpdater {
    pub(crate) max_chained: i32,
    pub(crate) stack: Vec<Update>,
    pub(crate) added_this_layer: Vec<Update>,
    pub(crate) count: i32,
}
