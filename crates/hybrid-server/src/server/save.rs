//! Completion of a save across all loaded worlds.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::{FileWriter, Server};

pub(crate) type AfterSave = Box<dyn FnOnce(bool) + Send + 'static>;

struct SaveDone {
    remaining: AtomicUsize,
    failed: AtomicBool,
    writer: FileWriter,
    flush: bool,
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
        if self.flush {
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
                    w.save(flush, skip_chunks);
                    w.when_saved(Box::new(move |ok| done.world_saved(ok)));
                }),
            );
        }
    }
}
