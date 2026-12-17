//! Ticking checks of a tile's chunks in one pass ([`Chunks::random_ticking_of`],
//! [`Chunks::block_ticking_of`]): every holder is looked up once, its neighbours not at all
//! ([`Holder::neighbours`]).

use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::ProtoChunk;

use super::{BLOCK_TICKING_LEVEL, Chunks, Holder, holder_neighbours_full};

impl Chunks {
    /// The chunks of `chunks` that tick randomly ([`Self::is_random_ticking`]), in their
    /// order, each with its full chunk ([`Self::chunk`]).
    pub fn random_ticking_of<'a>(
        &'a self,
        chunks: &[ChunkPos],
        out: &mut Vec<(ChunkPos, Option<&'a Arc<ProtoChunk>>)>,
    ) {
        self.ticking_of(
            chunks,
            |_, h| h.level <= BLOCK_TICKING_LEVEL,
            |pos, h| out.push((pos, h.chunk.as_ref())),
        );
    }

    /// The chunks of `chunks` where scheduled ticks run ([`Self::is_block_ticking`]), in their
    /// order, like [`Self::random_ticking_of`].
    pub fn block_ticking_of(&self, chunks: &[ChunkPos], out: &mut Vec<ChunkPos>) {
        self.ticking_of(
            chunks,
            |pos, h| {
                h.entities_loaded
                    && h.level <= BLOCK_TICKING_LEVEL
                    && self.simulation.level(pos) <= BLOCK_TICKING_LEVEL
            },
            |pos, _| out.push(pos),
        );
    }

    /// Calls `keep` for the chunks of `chunks`, in their order, that are full, pass `own` and
    /// whose eight neighbours are full ([`Holder::neighbours`]).
    fn ticking_of<'a>(
        &'a self,
        chunks: &[ChunkPos],
        own: impl Fn(ChunkPos, &Holder) -> bool,
        mut keep: impl FnMut(ChunkPos, &'a Holder),
    ) {
        for &pos in chunks {
            if let Some(holder) = self.holders.get(&pos)
                && own(pos, holder)
                && holder_neighbours_full(&self.holders, holder, pos)
            {
                keep(pos, holder);
            }
        }
    }
}
