//! `NoiseColumn`: one column of base terrain (`ChunkGenerator.getBaseColumn`).

use hybrid_data::block::BlockState;

/// `NoiseColumn`: the blocks of one column as `getBaseColumn` returns them.
#[derive(Clone, Debug)]
pub struct NoiseColumn {
    pub(super) min_y: i32,
    /// States bottom-up from `min_y`.
    pub(super) states: Vec<BlockState>,
}

impl NoiseColumn {
    /// `getBlock(pos)`: air outside the column.
    pub fn block(&self, y: i32) -> BlockState {
        usize::try_from(y - self.min_y)
            .ok()
            .and_then(|i| self.states.get(i))
            .copied()
            .unwrap_or(BlockState::AIR)
    }
}
