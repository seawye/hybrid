//! Which chunks may have become ready to be sent: a player checks only these and the chunks
//! that entered its view, instead of every chunk it waits for each tick.
//!
//! A chunk is ready to be sent once it is full (`performance.chunks.fast-view-fill`), or once
//! its 3 × 3 area is full and its post-processing ran ([`Chunks::is_ready_to_send`]). So a
//! chunk only becomes ready when it or a neighbour becomes full ([`Holder::sync_full`], which
//! takes the log, so no change of the full status can skip it) or its post-processing marks
//! are taken.
//!
//! [`Chunks::is_ready_to_send`]: super::Chunks::is_ready_to_send
//! [`Holder::sync_full`]: super::Holder

use hybrid_base::ChunkPos;

/// Most positions the log keeps between two takes: beyond it, it only says that anything may
/// have changed, and the players check every chunk they wait for once.
const MAX_LOGGED: usize = 16 * 1024;

/// The positions logged since the last [`ReadyLog::take`].
#[derive(Debug, Default)]
pub(super) struct ReadyLog {
    chunks: Vec<ChunkPos>,
    overflow: bool,
}

impl ReadyLog {
    /// `pos` became full: it and its eight neighbours may have become ready.
    pub(super) fn became_full(&mut self, pos: ChunkPos) {
        for dz in -1..=1 {
            for dx in -1..=1 {
                self.changed(ChunkPos::new(pos.x + dx, pos.z + dz));
            }
        }
    }

    /// `pos` may have become ready (its post-processing ran).
    pub(super) fn changed(&mut self, pos: ChunkPos) {
        if self.overflow {
            return;
        }
        if self.chunks.len() >= MAX_LOGGED {
            self.overflow = true;
            self.chunks = Vec::new();
            return;
        }
        self.chunks.push(pos);
    }

    /// What was logged since the last take, unsorted and with duplicates; `None` after an
    /// overflow.
    pub(super) fn peek(&self) -> Option<&[ChunkPos]> {
        (!self.overflow).then_some(self.chunks.as_slice())
    }

    /// Moves what was logged into `out` and starts a new log.
    pub(super) fn take(&mut self, out: &mut ReadyChanges) {
        out.chunks.clear();
        out.all = std::mem::take(&mut self.overflow);
        if !out.all {
            std::mem::swap(&mut out.chunks, &mut self.chunks);
            out.chunks.sort_unstable_by_key(|p| (p.x, p.z));
            out.chunks.dedup();
        }
        self.chunks.clear();
    }
}

/// The chunks that may have become ready to be sent since the last
/// [`Chunks::take_ready_changes`](super::Chunks::take_ready_changes).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ReadyChanges {
    /// Sorted by x, then z, without duplicates.
    chunks: Vec<ChunkPos>,
    /// Too many to list: any chunk may have become ready.
    all: bool,
}

impl ReadyChanges {
    /// Every chunk may have become ready: a receiver checks all it waits for.
    pub const ALL: ReadyChanges = ReadyChanges {
        chunks: Vec::new(),
        all: true,
    };

    /// These chunks (any order, duplicates allowed), for sources other than a world's chunks.
    pub fn listed(mut chunks: Vec<ChunkPos>) -> ReadyChanges {
        chunks.sort_unstable_by_key(|p| (p.x, p.z));
        chunks.dedup();
        ReadyChanges { chunks, all: false }
    }

    /// The listed chunks, sorted by x, then z.
    pub fn chunks(&self) -> &[ChunkPos] {
        &self.chunks
    }

    /// Whether any chunk may have become ready, listed or not.
    pub fn all(&self) -> bool {
        self.all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_chunk_logs_its_area_once_and_an_overflow_asks_for_everything() {
        let mut log = ReadyLog::default();
        log.became_full(ChunkPos::new(0, 0));
        log.became_full(ChunkPos::new(1, 0));
        let mut out = ReadyChanges::default();
        log.take(&mut out);
        assert!(!out.all());
        assert_eq!(out.chunks().len(), 12);
        assert!(
            out.chunks()
                .windows(2)
                .all(|w| (w[0].x, w[0].z) < (w[1].x, w[1].z))
        );
        log.take(&mut out);
        assert!(out.chunks().is_empty() && !out.all());
        for i in 0..=MAX_LOGGED {
            log.changed(ChunkPos::new(i32::try_from(i).unwrap_or(0), 0));
        }
        log.take(&mut out);
        assert!(out.all() && out.chunks().is_empty());
        log.take(&mut out);
        assert!(!out.all());
    }
}
