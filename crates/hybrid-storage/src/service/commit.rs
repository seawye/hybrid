//! Making the written records durable, and dropping writes another log keeps.

use std::io;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use super::{FileKey, RegionStore, StoreInner, Work, lock};

impl RegionStore {
    /// Writes and syncs everything submitted so far, on this thread. Returns the files whose
    /// sync failed with the first error.
    pub(crate) fn commit_files(&self) -> (Vec<FileKey>, Option<io::Error>) {
        self.inner
            .commit_round(self.inner.put_seq.load(Ordering::Relaxed))
    }

    /// Drops the writes that failed: the journal they came from keeps them and writes them
    /// again, maybe in a newer version that an older one must not follow.
    pub(crate) fn forget_failed(&self) {
        for shard in &self.inner.shards {
            for file in lock(&shard.state).files.values_mut() {
                file.writes.retain(|_, write| !write.failed);
            }
        }
        self.inner
            .pool
            .health()
            .report(&self.inner.source(), 0, None);
    }
}

impl StoreInner {
    pub(super) fn run_commit(self: &Arc<Self>, upto: u64) -> io::Result<()> {
        self.commit_round(upto).1.map_or(Ok(()), Err)
    }

    /// Writes every put with a sequence number up to `upto`, then syncs the touched files.
    /// Returns the files whose sync failed and the first error of any write or sync.
    fn commit_round(self: &Arc<Self>, upto: u64) -> (Vec<FileKey>, Option<io::Error>) {
        let mut first_error = None;
        // Files whose commit failed in this round: they stay dirty for the next round.
        let mut failed: Vec<FileKey> = Vec::new();
        // Writes that failed before are tried once more in this round.
        for shard in &self.shards {
            let mut state = lock(&shard.state);
            for file in state.files.values_mut() {
                for write in file.writes.values_mut() {
                    if write.failed && write.first <= upto {
                        write.failed = false;
                        self.backlog.fetch_add(write.len(), Ordering::Relaxed);
                    }
                }
            }
        }
        for shard in &self.shards {
            loop {
                let mut state = lock(&shard.state);
                let pending = state.files.iter().find_map(|(&fk, f)| {
                    f.writes
                        .values()
                        .any(|w| w.first <= upto && !w.failed)
                        .then_some((fk, f.busy))
                });
                if let Some((fk, busy)) = pending {
                    if busy {
                        drop(
                            shard
                                .idle
                                .wait(state)
                                .unwrap_or_else(PoisonError::into_inner),
                        );
                    } else {
                        drop(state);
                        self.run_file(fk);
                    }
                    continue;
                }
                let dirty = state
                    .files
                    .iter()
                    .find(|(fk, f)| {
                        f.dirty && (f.region.is_some() || f.busy) && !failed.contains(fk)
                    })
                    .map(|(&fk, f)| (fk, f.busy));
                let Some((fk, busy)) = dirty else {
                    break;
                };
                if busy {
                    drop(
                        shard
                            .idle
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner),
                    );
                    continue;
                }
                // `dirty` stays set until the commit is done, so a concurrent round waits.
                #[allow(
                    clippy::expect_used,
                    reason = "found above under the same lock; `dirty` files are open"
                )]
                let file = state.files.get_mut(&fk).expect("found above");
                file.busy = true;
                #[allow(
                    clippy::expect_used,
                    reason = "found above under the same lock; `dirty` files are open"
                )]
                let mut region = file.region.take().expect("dirty files are open");
                drop(state);
                let result = region.commit(self.settings.sync);
                let ok = result.is_ok();
                if let Err(e) = result {
                    log::error!("Couldn't sync {}: {e}", self.path(fk).display());
                    first_error.get_or_insert(e);
                    failed.push(fk);
                }
                let mut state = lock(&shard.state);
                #[allow(
                    clippy::expect_used,
                    reason = "a busy file stays in the table until its worker clears `busy`"
                )]
                let file = state
                    .files
                    .get_mut(&fk)
                    .expect("a busy file stays in the table");
                file.busy = false;
                file.dirty = !ok;
                file.region = Some(region);
                let requeue =
                    (file.has_work() && file.queued.is_none()).then(|| file.best_priority());
                if let Some(priority) = requeue {
                    file.queued = Some(priority);
                }
                drop(state);
                shard.idle.notify_all();
                if let Some(priority) = requeue {
                    self.pool.push(priority, Work::File(Arc::clone(self), fk));
                }
            }
        }
        let unwritten = self.unwritten();
        if unwritten + failed.len() == 0 {
            lock(&self.backoff).reset();
            self.pool.health().report(&self.source(), 0, None);
        } else {
            self.kept(first_error.as_ref());
        }
        if unwritten > 0 && first_error.is_none() {
            first_error = Some(io::Error::other(format!(
                "{unwritten} records of {} could not be written; they stay in memory and are \
                 written again with the next save",
                self.dir.display()
            )));
        }
        (failed, first_error)
    }
}
