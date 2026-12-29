//! The re-entrant lock of a serialized plugin, which refuses a call instead of deadlocking.

use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};

use hybrid_platform::time::Duration;

/// A token of the current thread, never 0 and unique among threads (for [`SerialLock`]).
fn thread_token() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    thread_local! {
        static TOKEN: usize = NEXT.fetch_add(1, Ordering::Relaxed);
    }
    TOKEN.with(|t| *t)
}

/// The lock of a serialized plugin, re-entrant for the thread holding it (nested calls).
///
/// Plugin A on one thread may call into B (an event, a command, a permission check) while B on
/// another thread calls into A. Blocking both would hang the server, so a thread that finds the
/// lock held registers in [`WAITS`] and refuses the call instead when the holder waits, directly
/// or through other threads, for a lock this thread holds. An uncontended lock never touches
/// [`WAITS`].
#[derive(Debug, Default)]
pub(crate) struct SerialLock {
    lock: Mutex<()>,
    /// [`thread_token`] of the holding thread, 0 when free.
    holder: std::sync::atomic::AtomicUsize,
}

/// A held [`SerialLock`]; `None` inside for a nested call of the holding thread.
pub(crate) struct SerialGuard<'a> {
    lock: &'a SerialLock,
    guard: Option<std::sync::MutexGuard<'a, ()>>,
    wait: Duration,
}

impl SerialGuard<'_> {
    /// How long acquiring this guard waited on contention (`Duration::ZERO` when uncontended).
    pub(crate) fn waited(&self) -> Duration {
        self.wait
    }
}

/// Threads blocked on a held [`SerialLock`]: (thread token, the lock it waits for).
struct Waits(Vec<(usize, *const SerialLock)>);

// SAFETY: the pointers are only read under the mutex of [`WAITS`]; see [`closes_cycle`].
unsafe impl Send for Waits {}

static WAITS: Mutex<Waits> = Mutex::new(Waits(Vec::new()));

impl SerialLock {
    /// Locks it for this thread; `None` when waiting for the holder would deadlock.
    pub(crate) fn lock(&self) -> Option<SerialGuard<'_>> {
        let me = thread_token();
        // Only this thread stores its own token, so equality cannot race.
        if self.holder.load(Ordering::Acquire) == me {
            return Some(SerialGuard {
                lock: self,
                guard: None,
                wait: Duration::ZERO,
            });
        }
        let (guard, wait) = match self.lock.try_lock() {
            Ok(guard) => (guard, Duration::ZERO),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                (poisoned.into_inner(), Duration::ZERO)
            }
            Err(std::sync::TryLockError::WouldBlock) => self.wait(me)?,
        };
        self.holder.store(me, Ordering::Release);
        Some(SerialGuard {
            lock: self,
            guard: Some(guard),
            wait,
        })
    }

    /// Blocks until the lock is free, unless that closes a wait cycle.
    fn wait(&self, me: usize) -> Option<(std::sync::MutexGuard<'_, ()>, Duration)> {
        struct WaitGuard(usize);
        impl Drop for WaitGuard {
            fn drop(&mut self) {
                WAITS
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
                    .retain(|&(thread, _)| thread != self.0);
            }
        }

        {
            let mut waits = WAITS.lock().unwrap_or_else(PoisonError::into_inner);
            if closes_cycle(&waits.0, self, me) {
                return None;
            }
            waits.0.push((me, std::ptr::from_ref(self)));
        }
        let _wait_guard = WaitGuard(me);
        let start = hybrid_platform::time::now();
        let guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = start.elapsed();
        Some((guard, waited))
    }
}

/// Whether thread `me` waiting for `lock` closes a cycle: its holder waits for a lock whose
/// holder waits ... for a lock `me` holds. Every thread of a cycle registered in [`WAITS`]
/// after storing its holder tokens, so the last one to join a cycle sees all of it.
fn closes_cycle(waits: &[(usize, *const SerialLock)], mut lock: &SerialLock, me: usize) -> bool {
    for _ in 0..=waits.len() {
        let holder = lock.holder.load(Ordering::Acquire);
        if holder == me {
            return true;
        }
        let Some(&(_, next)) = waits.iter().find(|&&(thread, _)| thread == holder) else {
            return false;
        };
        // SAFETY: a registered lock is borrowed by its waiting thread until that thread removes
        // the entry, which needs the mutex of `WAITS` the caller holds.
        lock = unsafe { &*next };
    }
    false
}

impl Drop for SerialGuard<'_> {
    fn drop(&mut self) {
        if let Some(guard) = self.guard.take() {
            // Cleared before the unlock, so the next holder's token is never overwritten.
            self.lock.holder.store(0, Ordering::Release);
            drop(guard);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn serial_lock_tracks_contention_wait_separately_from_uncontended_paths() {
        let lock = Arc::new(SerialLock::default());
        let outer = lock.lock();
        assert!(outer.as_ref().is_some_and(|g| g.waited() == Duration::ZERO));
        let nested = lock.lock();
        assert!(
            nested
                .as_ref()
                .is_some_and(|g| g.waited() == Duration::ZERO)
        );
        drop(nested);

        let other = Arc::clone(&lock);
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = hybrid_platform::thread::named("serial-lock-wait-test".to_owned())
            .spawn(move || {
                let waited = other.lock().map(|g| g.waited());
                let _ = tx.send(waited);
            })
            .ok();
        assert!(thread.is_some());
        hybrid_platform::thread::sleep(Duration::from_millis(15));
        drop(outer);

        let waited = rx.recv_timeout(Duration::from_secs(5)).ok().flatten();
        assert!(waited.is_some_and(|d| d >= Duration::from_millis(5)));
        if let Some(handle) = thread {
            assert!(handle.join().is_ok());
        }
    }

    #[test]
    fn serial_lock_refuses_deadlock_cycle() {
        use std::sync::Barrier;

        let a = Arc::new(SerialLock::default());
        let b = Arc::new(SerialLock::default());
        let ready = Arc::new(Barrier::new(2));

        let a_other = Arc::clone(&a);
        let b_other = Arc::clone(&b);
        let ready_other = Arc::clone(&ready);

        let (tx, rx) = std::sync::mpsc::channel();
        let handle = hybrid_platform::thread::named("serial-lock-cycle-test".to_owned())
            .spawn(move || {
                let _gb = b_other.lock();
                ready_other.wait();
                let got_a = a_other.lock().is_some();
                let _ = tx.send(got_a);
            })
            .ok();
        assert!(handle.is_some());

        let ga = a.lock();
        assert!(ga.is_some());
        ready.wait();
        hybrid_platform::thread::sleep(Duration::from_millis(10));
        // At least one side attempting to close the AB-BA wait cycle must refuse cleanly (`None`).
        let got_b = b.lock().is_some();
        drop(ga);

        let got_a = rx.recv_timeout(Duration::from_secs(5)).ok();
        assert!(got_a.is_some());
        assert!(
            !(got_a.unwrap_or(true) && got_b),
            "AB-BA wait cycle must refuse at least one side instead of deadlocking"
        );
        if let Some(handle) = handle {
            assert!(handle.join().is_ok());
        }
        // After the contention clears, both locks are usable again and WAITS is clean.
        assert!(a.lock().is_some());
        assert!(b.lock().is_some());
    }
}
