//! Chunk work done for nothing ([`ChunkWaste`]): jobs whose chunk nobody needed any more, chunks
//! unloaded before any player got them and chunks loaded again soon after their unload.

use std::collections::VecDeque;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;

use super::Chunks;

/// Ticks after its unload a chunk that loads again counts as reloaded (10 s).
pub const RELOAD_WINDOW_TICKS: u64 = 10 * 20;

/// Most unloads [`RecentUnloads`] remembers: a fast flight unloads a few hundred chunks per
/// second and player; beyond this the oldest are forgotten (and their reloads not counted), so
/// the memory stays under a megabyte.
const MAX_RECENT: usize = 32 * 1024;

/// Chunk work done for nothing, counted since the world started; the share of all work is
/// against [`ChunkWaste::made_full`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChunkWaste {
    /// Chunks that went live (generated or loaded full).
    pub made_full: u64,
    /// Generation and light steps skipped when they were due: nobody needed their chunk any more.
    pub steps_skipped: u64,
    /// Loads dropped before IO and decoding: nobody needed their chunk any more.
    pub loads_cancelled: u64,
    /// Steps and loads that ran, but nobody needed their chunk any more when they were done.
    pub done_unneeded: u64,
    /// Chunks unloaded before they were full (generation stages kept on disk only).
    pub unloaded_unfinished: u64,
    /// Full chunks unloaded without any player having been sent them.
    pub unloaded_unsent: u64,
    /// Chunks loaded again within [`RELOAD_WINDOW_TICKS`] of their unload.
    pub reloaded: u64,
}

impl ChunkWaste {
    /// What was counted since `start`.
    #[must_use]
    pub fn since(self, start: ChunkWaste) -> ChunkWaste {
        ChunkWaste {
            made_full: self.made_full.saturating_sub(start.made_full),
            steps_skipped: self.steps_skipped.saturating_sub(start.steps_skipped),
            loads_cancelled: self.loads_cancelled.saturating_sub(start.loads_cancelled),
            done_unneeded: self.done_unneeded.saturating_sub(start.done_unneeded),
            unloaded_unfinished: self
                .unloaded_unfinished
                .saturating_sub(start.unloaded_unfinished),
            unloaded_unsent: self.unloaded_unsent.saturating_sub(start.unloaded_unsent),
            reloaded: self.reloaded.saturating_sub(start.reloaded),
        }
    }

    /// Adds the counts of `other` (another world's).
    pub fn add(&mut self, other: ChunkWaste) {
        self.made_full += other.made_full;
        self.steps_skipped += other.steps_skipped;
        self.loads_cancelled += other.loads_cancelled;
        self.done_unneeded += other.done_unneeded;
        self.unloaded_unfinished += other.unloaded_unfinished;
        self.unloaded_unsent += other.unloaded_unsent;
        self.reloaded += other.reloaded;
    }
}

/// The chunks unloaded within the last [`RELOAD_WINDOW_TICKS`], to count reloads.
#[derive(Debug, Default)]
pub(super) struct RecentUnloads {
    /// Unloads in tick order.
    order: VecDeque<(u64, ChunkPos)>,
    /// The tick of each chunk's last unload.
    at: FxHashMap<ChunkPos, u64>,
}

impl RecentUnloads {
    /// `pos` unloaded at `tick`.
    pub(super) fn unloaded(&mut self, tick: u64, pos: ChunkPos) {
        if self.order.len() >= MAX_RECENT
            && let Some((t, p)) = self.order.pop_front()
            && self.at.get(&p) == Some(&t)
        {
            self.at.remove(&p);
        }
        self.order.push_back((tick, pos));
        self.at.insert(pos, tick);
    }

    /// Whether `pos`, loading at `tick`, unloaded within the window.
    pub(super) fn take(&mut self, tick: u64, pos: ChunkPos) -> bool {
        self.at
            .remove(&pos)
            .is_some_and(|t| tick.saturating_sub(t) <= RELOAD_WINDOW_TICKS)
    }

    /// Forgets the unloads older than the window.
    pub(super) fn expire(&mut self, tick: u64) {
        while let Some(&(t, p)) = self.order.front() {
            if tick.saturating_sub(t) <= RELOAD_WINDOW_TICKS {
                break;
            }
            self.order.pop_front();
            if self.at.get(&p) == Some(&t) {
                self.at.remove(&p);
            }
        }
        if self.order.is_empty() && self.order.capacity() > 0 {
            self.order = VecDeque::new();
            self.at = FxHashMap::default();
        }
    }
}

impl Chunks {
    /// Players were sent the chunks `sent` (their packets were encoded for a send): an unload of
    /// them is no [`ChunkWaste::unloaded_unsent`].
    pub fn note_sent(&mut self, sent: &[ChunkPos]) {
        for &pos in sent {
            self.holders.mark_sent(pos);
        }
    }
}
