//! Completion of a save across all loaded worlds.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::{FileWriter, Server, ServerHandle, lent::LentWorlds};
use hybrid_plugin_host::GlobalWorlds;

pub(crate) type AfterSave = Box<dyn FnOnce(bool) + Send + 'static>;

struct SaveDone {
    remaining: AtomicUsize,
    failed: AtomicBool,
    writer: FileWriter,
    flush: bool,
    group: Option<ServerHandle>,
    then: Mutex<Option<AfterSave>>,
    events: crate::events::Events,
}

impl SaveDone {
    fn world_saved(self: Arc<Self>, ok: bool) {
        if !ok {
            self.failed.store(true, Ordering::Relaxed);
        }
        if self.remaining.fetch_sub(1, Ordering::AcqRel) != 1 {
            return;
        }
        if let Some(handle) = self.group.clone()
            && !self.failed.load(Ordering::Relaxed)
        {
            handle.run_global(move |server| {
                server.publish_worlds(Some(Box::new(move |ok| self.finish(ok))));
            });
        } else if self.flush {
            self.finish(self.writer.barrier());
        } else {
            // Complete behind the queued writes without blocking the tick.
            self.writer.clone().submit(move || self.finish(true));
        }
    }

    fn finish(&self, drained: bool) {
        // A drained queue may still have files retained for retry.
        let saved = drained
            && !self.failed.load(Ordering::Relaxed)
            && self.writer.health().unwritten() == 0;
        let then = self
            .then
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(then) = then {
            then(saved);
        }
        if saved {
            self.events.saved(self.flush);
        }
    }
}

impl Server {
    /// Vanilla's `saveEverything`: the players, `level.dat`, the saved data and the chunks of
    /// every world; after `/save-off` the chunks only when `force`d. Each world saves between
    /// its ticks. `then` receives the result after the chunk commits and small file writes.
    pub(crate) fn save_everything(&mut self, flush: bool, force: bool, then: Option<AfterSave>) {
        let skip_chunks = !force && !self.global.world.level.auto_save.load(Ordering::Relaxed);
        self.global.systems.game.save(&self.global.world.level.data);
        self.global.world.level.save();
        let loaded = self.loaded_worlds();
        let done = Arc::new(SaveDone {
            group: (!skip_chunks && self.global.world.level.writer().journal().is_some())
                .then(|| self.handle()),
            remaining: AtomicUsize::new(loaded.len()),
            failed: AtomicBool::new(false),
            writer: self.global.world.level.writer().clone(),
            flush,
            then: Mutex::new(then),
            events: self.events.clone(),
        });
        for id in loaded {
            let done = Arc::clone(&done);
            // `then` (backups) waits until the world's save round is committed.
            self.run_in_world(
                id,
                Box::new(move |w| {
                    // The autosave writes the entities like a journal cut.
                    w.save(flush, skip_chunks, force);
                    w.when_saved(Box::new(move |ok| done.world_saved(ok)));
                }),
            );
        }
    }
}

impl Server {
    /// Capture the remaining changes together after the budgeted save rounds. This
    /// deliberately includes subsequent transfers, including into other worlds.
    /// Between ticks only the cut itself runs: the players' checkpoints and the chunks' capture.
    /// Their encoding and the publication follow on the pool and the writer, and the
    /// [`hybrid_world::chunks::SaveFence`] keeps every later chunk record out of this group.
    pub(crate) fn publish_worlds(&mut self, done: Option<AfterSave>) {
        let writer = self.global.world.level.writer().clone();
        let fence = Arc::clone(&self.factory.save_fence);
        let mut worlds = LentWorlds::new(self);
        worlds.lend();
        // Rare: the previous cut is still being written (a save right after it).
        worlds.wait_for_fence();
        let (begun, ready) = worlds.begin_group();
        // A job that failed before the cut leaves a record of it unsaved.
        if !ready | fence.take_failed() {
            worlds.finish_group(&begun);
            if let Some(j) = writer.journal() {
                j.request();
            }
            if let Some(done) = done {
                done(false);
            }
            return;
        }
        fence.hold();
        let (drained, complete) = (Arc::clone(&fence), Arc::clone(&fence));
        let journal = writer.journal().cloned();
        writer.publish_when(
            move || drained.drained(),
            move || {
                let failed = complete.take_failed();
                complete.release();
                if failed && let Some(j) = journal {
                    j.request();
                }
                !failed
            },
            move |ok| {
                if let Some(done) = done {
                    done(ok);
                }
            },
        );
        worlds.finish_group(&begun);
    }

    pub(super) fn commit_transfers(&mut self, advanced: bool) {
        // The previous cut is still being written; requests wait for it.
        if self.factory.save_fence.holding() {
            return;
        }
        if !self.pending_world_saves.is_empty() {
            let mut worlds = LentWorlds::new(self);
            worlds.lend();
            worlds.publish_pending();
        }
        let level = &self.global.world.level;
        let Some(j) = level.writer().journal() else {
            return;
        };
        if j.take_explicit() {
            let journal = Arc::clone(j);
            self.publish_worlds(Some(Box::new(move |ok| {
                if !ok {
                    journal.request_explicit();
                }
            })));
            return;
        }
        if !level.auto_save.load(Ordering::Relaxed) {
            return;
        }
        let interval = u64::from(self.config.server.storage.commit_interval).max(1) * 20;
        if j.take_request() || (advanced && self.tick_count.is_multiple_of(interval) && j.pending())
        {
            self.publish_worlds(None);
        } else if advanced && pre_round_due(self.tick_count, interval) {
            self.start_pre_rounds();
        }
    }

    /// Starts a save round in every loaded world ahead of the next cut, full chunks first: the
    /// ticks' remaining time captures what changed so far, and the cut captures only what
    /// changed since. Their records join the cut's group like every record written before it.
    fn start_pre_rounds(&mut self) {
        for id in self.loaded_worlds() {
            self.run_in_world(
                id,
                Box::new(|w| {
                    let level = w.level_mut();
                    level.chunks.start_save_round_full_first();
                    level.start_record_round();
                }),
            );
        }
    }
}

/// Ticks between the save rounds ahead of a cut ([`Server::start_pre_rounds`]), and in the
/// last [`PRE_ROUND_TICKS`] before it.
const PRE_ROUND_TICKS: u64 = 100;
const LAST_PRE_ROUND_TICKS: u64 = 20;

/// Whether a save round starts ahead of the cut due every `interval` ticks: every
/// [`PRE_ROUND_TICKS`] in the half of the interval before it, every [`LAST_PRE_ROUND_TICKS`]
/// close to it, so the cut captures about one second of changes.
fn pre_round_due(tick: u64, interval: u64) -> bool {
    let left = interval - tick % interval;
    let step = if left <= PRE_ROUND_TICKS {
        LAST_PRE_ROUND_TICKS
    } else {
        PRE_ROUND_TICKS
    };
    left < interval && left <= interval / 2 && left.is_multiple_of(step)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pre_rounds_run_in_the_half_interval_before_a_cut() {
        let due: Vec<u64> = (0..1200)
            .filter(|&t| super::pre_round_due(t, 600))
            .collect();
        assert_eq!(
            due,
            [
                300, 400, 500, 520, 540, 560, 580, 900, 1000, 1100, 1120, 1140, 1160, 1180
            ]
        );
        assert!(!(0..100).any(|t| super::pre_round_due(t, 20)));
    }
}
