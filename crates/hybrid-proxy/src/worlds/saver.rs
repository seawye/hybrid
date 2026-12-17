//! Writes `worlds.json` on a blocking thread, so no I/O worker waits for the disk and the
//! worlds' lock is held for the memory work only. The newest contents win: a write that was
//! overtaken by a later one is skipped.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::store;

#[derive(Default)]
struct Queue {
    /// Number of the last contents queued.
    seq: u64,
    /// Contents not written yet, with their number.
    next: Option<(u64, String)>,
    /// A thread is writing.
    busy: bool,
}

pub(super) struct Saver {
    file: PathBuf,
    queue: Mutex<Queue>,
    /// Number of the contents on disk; held while writing.
    written: Mutex<u64>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Saver {
    pub(super) fn new(file: PathBuf) -> Self {
        Self {
            file,
            queue: Mutex::new(Queue::default()),
            written: Mutex::new(0),
        }
    }

    /// Writes `text` soon (at once without a runtime).
    pub(super) fn queue(self: &Arc<Self>, text: String) {
        let start = {
            let mut q = lock(&self.queue);
            q.seq = q.seq.saturating_add(1);
            q.next = Some((q.seq, text));
            !std::mem::replace(&mut q.busy, true)
        };
        if !start {
            return;
        }
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let me = Arc::clone(self);
                drop(runtime.spawn_blocking(move || me.drain()));
            }
            Err(_) => self.drain(),
        }
    }

    /// Writes `text` now and waits for it.
    pub(super) fn now(&self, text: &str) {
        let seq = {
            let mut q = lock(&self.queue);
            q.seq = q.seq.saturating_add(1);
            q.seq
        };
        self.write(seq, text);
    }

    fn drain(&self) {
        loop {
            let next = {
                let mut q = lock(&self.queue);
                let next = q.next.take();
                if next.is_none() {
                    q.busy = false;
                }
                next
            };
            let Some((seq, text)) = next else {
                return;
            };
            self.write(seq, &text);
        }
    }

    fn write(&self, seq: u64, text: &str) {
        let mut written = lock(&self.written);
        if seq <= *written {
            return;
        }
        if let Err(e) = store::write(&self.file, text) {
            log::warn!("Cannot save the worlds: {e}");
        }
        *written = seq;
    }
}
