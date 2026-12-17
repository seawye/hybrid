//! Keeps a trim from removing what the game saved meanwhile. A world's store is wrapped in a
//! [`WatchedStore`]; a trim registers the chunks it reads ([`Watch::claim`]) before it reads
//! them. Every write of a registered chunk by anyone else marks it touched, and a trim's
//! removal (or an undo's write) happens under the same lock only for untouched chunks
//! ([`Watch::change_untouched`]). A save submitted before the claim is seen by the trim's read
//! (read-your-writes); one submitted after it either marks the chunk, which is then left
//! alone, or is ordered after the removal and wins. While no trim runs, a write costs one
//! uncontended lock per batch.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashSet;
use hybrid_chunk::store::{
    ChunkStore, CompletionTarget, Priority, RoundView, StoreOp, Stream, Token,
};

#[derive(Debug, Default)]
struct State {
    watched: FxHashSet<ChunkPos>,
    touched: FxHashSet<ChunkPos>,
}

/// The chunks a trim works on in one world, shared with the world's [`WatchedStore`].
pub struct Watch {
    state: Mutex<State>,
    /// The wrapped store: the trim's own writes bypass the watch.
    inner: Arc<dyn ChunkStore>,
}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

impl Watch {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Watches `positions` from now on (before they are read).
    pub fn claim(&self, positions: &[ChunkPos]) {
        let mut state = self.lock();
        for &pos in positions {
            state.watched.insert(pos);
            state.touched.remove(&pos);
        }
    }

    /// Stops watching `positions`.
    pub fn release(&self, positions: &[ChunkPos]) {
        let mut state = self.lock();
        for pos in positions {
            state.watched.remove(pos);
            state.touched.remove(pos);
        }
    }

    /// Submits `ops(pos)` to the store for each of `positions` that nobody else wrote since it
    /// was claimed, all under the lock; returns those positions. The results go to `to` with
    /// batch `token`, in the order of the returned positions.
    pub fn change_untouched(
        &self,
        positions: &[ChunkPos],
        ops: &mut dyn FnMut(ChunkPos) -> Vec<StoreOp>,
        token: Token,
        to: CompletionTarget,
    ) -> Vec<ChunkPos> {
        let state = self.lock();
        let free: Vec<ChunkPos> = positions
            .iter()
            .copied()
            .filter(|pos| state.watched.contains(pos) && !state.touched.contains(pos))
            .collect();
        let batch: Vec<StoreOp> = free.iter().flat_map(|&pos| ops(pos)).collect();
        if !batch.is_empty() {
            self.inner.submit(token, batch, Priority::Background, to);
        }
        drop(state);
        free
    }
}

/// A world's store that tells its [`Watch`] about writes ([`Watch`]).
pub struct WatchedStore {
    inner: Arc<dyn ChunkStore>,
    watch: Arc<Watch>,
}

impl std::fmt::Debug for WatchedStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchedStore").finish_non_exhaustive()
    }
}

impl WatchedStore {
    /// Wraps `inner`; trims of the world use the returned [`Watch`].
    pub fn wrap(inner: Arc<dyn ChunkStore>) -> (Arc<dyn ChunkStore>, Arc<Watch>) {
        let watch = Arc::new(Watch {
            state: Mutex::default(),
            inner: Arc::clone(&inner),
        });
        let store = Arc::new(WatchedStore {
            inner,
            watch: Arc::clone(&watch),
        });
        (store, watch)
    }
}

impl ChunkStore for WatchedStore {
    fn submit(&self, token: Token, ops: Vec<StoreOp>, priority: Priority, to: CompletionTarget) {
        let writes = ops
            .iter()
            .any(|op| matches!(op, StoreOp::Put { .. } | StoreOp::Delete(_)));
        if !writes {
            self.inner.submit(token, ops, priority, to);
            return;
        }
        let mut state = self.watch.lock();
        if !state.watched.is_empty() {
            for op in &ops {
                if let StoreOp::Put { key, .. } | StoreOp::Delete(key) = op
                    && state.watched.contains(&key.pos)
                {
                    state.touched.insert(key.pos);
                }
            }
        }
        // Submitted under the lock: a trim's removal is ordered before or after it as a whole.
        self.inner.submit(token, ops, priority, to);
        drop(state);
    }

    fn cancel(&self, token: Token) {
        self.inner.cancel(token);
    }

    fn commit(&self, round: u64, to: CompletionTarget) {
        self.inner.commit(round, to);
    }

    fn pin(&self, round: u64) -> io::Result<Box<dyn RoundView>> {
        self.inner.pin(round)
    }

    fn backlog(&self) -> usize {
        self.inner.backlog()
    }

    fn release_memory(&self) {
        self.inner.release_memory();
    }

    fn compact(&self, stream: Stream, region: (i32, i32)) -> io::Result<Option<(u64, u64)>> {
        self.inner.compact(stream, region)
    }
}
