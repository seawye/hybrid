//! A read-only view of the loaded chunks for other threads.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// A pure, read-only view of a world's full chunks (`getChunkNow` without the chunk cache):
/// its reads have no side effects, so it is `Send + Sync` and phases that only read (collision,
/// path finding, tracking, AI proposals) can share it across threads while the world thread
/// does not write. It does not touch tickets: a synchronous load's `unknown` ticket is kept
/// alive only by [`Chunks::block`].
#[derive(Clone, Copy)]
pub struct ChunkView<'a> {
    pub(super) holders: &'a Holders,
}

const _: () = {
    const fn shareable<T: Send + Sync>() {}
    shareable::<ChunkView<'static>>();
};

const _: () = {
    const fn shareable<T: Sync>() {}
    shareable::<Chunks>();
};

impl<'a> ChunkView<'a> {
    /// [`Chunks::change_epoch`] of the chunks this views.
    #[inline]
    pub fn change_epoch(&self) -> u64 {
        self.holders.epoch()
    }

    /// The block state at `pos`, `None` outside full chunks and the build height.
    #[inline(always)]
    pub fn block(&self, pos: BlockPos) -> Option<BlockStateId> {
        self.holders
            .full_block::<false>(pos)
            .map(|(state, _)| state)
    }

    /// [`ChunkView::block`] of every position in the box from `min` to `max` (inclusive), in
    /// X, then Z, then Y order (Y varies fastest), with one chunk lookup per chunk.
    #[inline]
    pub fn blocks_in(&self, min: BlockPos, max: BlockPos, f: impl FnMut(Option<BlockStateId>)) {
        full_blocks_in::<false>(self.holders, min, max, f);
    }

    /// The summary of section `section_y` of the full chunk at `chunk`, `None` outside full
    /// chunks and the build height.
    #[inline]
    pub fn section_summary(&self, chunk: ChunkPos, section_y: i32) -> Option<SectionSummary> {
        self.holders
            .full_section(chunk, section_y)
            .map(hybrid_chunk::Section::summary)
    }

    /// The block container of section `section_y` of the full chunk at `chunk`, `None` outside
    /// full chunks and the build height. Equal containers hold equal blocks.
    #[inline]
    pub fn section_blocks(
        &self,
        chunk: ChunkPos,
        section_y: i32,
    ) -> Option<&'a hybrid_chunk::PalettedContainer<hybrid_chunk::BlockStates>> {
        self.holders
            .full_section(chunk, section_y)
            .map(hybrid_chunk::Section::blocks)
    }

    /// Whether a block of section `section_y` of the full chunk at `chunk` may match `test`
    /// (`PalettedContainer::may_contain`: no false negatives); `None` outside full chunks and
    /// the build height.
    #[inline]
    pub fn section_may_contain(
        &self,
        chunk: ChunkPos,
        section_y: i32,
        test: impl Fn(BlockStateId) -> bool,
    ) -> Option<bool> {
        self.holders
            .full_section(chunk, section_y)
            .map(|section| section.blocks().may_contain(test))
    }

    /// The chunk table and its state: every change to a chunk, a block or the set of full
    /// chunks gives a new key, so reads under the same key see the same blocks. Unlike
    /// [`ChunkView::change_epoch`] it never stands still and tells worlds apart.
    #[inline]
    pub fn read_key(&self) -> (u64, u64) {
        self.holders.read_key()
    }

    /// Whether the chunk is loaded as a full chunk.
    #[inline]
    pub fn is_full(&self, pos: ChunkPos) -> bool {
        self.holders.contains_key(&pos)
    }
}

/// The block states of the full chunks in the box from `min` to `max` (inclusive), in X, then
/// Z, then Y order, with one chunk lookup per chunk; `None` outside full chunks and the build
/// height.
pub(super) fn full_blocks_in<const TRACK: bool>(
    holders: &Holders,
    min: BlockPos,
    max: BlockPos,
    mut f: impl FnMut(Option<BlockStateId>),
) {
    let mut last: Option<(ChunkPos, Option<&ProtoChunk>)> = None;
    for x in min.x..=max.x {
        for z in min.z..=max.z {
            let chunk_pos = ChunkPos::new(x >> 4, z >> 4);
            let chunk = match last {
                Some((pos, chunk)) if pos == chunk_pos => chunk,
                _ => {
                    let chunk = holders.get(&chunk_pos).and_then(|holder| {
                        let chunk = holder
                            .chunk
                            .as_ref()
                            .filter(|c| c.status == ChunkStatus::Full)?;
                        if TRACK && holder.level <= FULL_LEVEL {
                            holders.stamp(holder);
                        }
                        Some(&**chunk)
                    });
                    last = Some((chunk_pos, chunk));
                    chunk
                }
            };
            for y in min.y..=max.y {
                f(chunk.and_then(|c| {
                    c.chunk
                        .block((x & 15).cast_unsigned(), y, (z & 15).cast_unsigned())
                }));
            }
        }
    }
}

impl fmt::Debug for ChunkView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkView")
            .field("chunks", &self.holders.len())
            .finish()
    }
}
