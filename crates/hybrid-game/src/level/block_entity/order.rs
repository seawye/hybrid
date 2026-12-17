//! Test harnesses: the block entity tickers of chunks that load while their start of ticking is
//! held back ([`Level::set_defer_ticking`]) tick by chunk x, then z (`ScenarioRecorder
//! .orderNewTickers`). Vanilla adds a chunk's tickers when it becomes full, in the order its
//! loading threads complete the chunks, so the recorder fixes that order.

use super::BlockEntities;
use crate::state::Level;

impl BlockEntities {
    /// Marks where the tickers stand (the first mark until [`Self::order_new_tickers`] counts).
    fn mark_new_tickers(&mut self) {
        self.order_mark.get_or_insert(self.pending.len());
    }

    /// Sorts the tickers added since the mark by their chunk, x, then z; a chunk's own tickers
    /// keep their order.
    fn order_new_tickers(&mut self) {
        let Some(mark) = self.order_mark.take() else {
            return;
        };
        let from = mark.min(self.pending.len());
        self.pending[from..].sort_by_key(|(pos, _)| {
            let chunk = pos.chunk();
            (chunk.x, chunk.z)
        });
    }
}

impl Level {
    /// [`Chunks::set_defer_ticking`](hybrid_world::chunks::Chunks::set_defer_ticking); while
    /// held back, the tickers of the chunks that load are marked for
    /// [`Level::start_ticking_in_order`].
    pub fn set_defer_ticking(&mut self, defer: bool) {
        self.chunks.set_defer_ticking(defer);
        if defer {
            self.block_entities.mark_new_tickers();
        }
    }

    /// The tickers added since [`Level::set_defer_ticking`] by chunk x, then z.
    pub(in crate::level) fn order_new_tickers(&mut self) {
        self.block_entities.order_new_tickers();
    }
}
