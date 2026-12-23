//! The synchronisation types, from std or, in the model-checked build (`--cfg loom`), from
//! loom, so the model checker sees every atomic access and every wait of the protocol.

#[cfg(not(loom))]
pub(crate) use std::sync::atomic::{
    AtomicBool, AtomicPtr, AtomicU8, AtomicU32, AtomicU64, Ordering, fence,
};
#[cfg(not(loom))]
pub(crate) use std::sync::{Arc, Mutex, MutexGuard};

#[cfg(loom)]
pub(crate) use loom::sync::atomic::{
    AtomicBool, AtomicPtr, AtomicU8, AtomicU32, AtomicU64, Ordering, fence,
};
#[cfg(loom)]
pub(crate) use loom::sync::{Arc, Mutex, MutexGuard};

pub(crate) use std::time::Duration;

#[cfg(not(loom))]
pub(crate) use hybrid_platform::time::Instant;

/// Locks `mutex`; a panic of another holder does not matter here (every holder leaves the
/// state consistent between its statements).
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Now on the monotonic clock.
#[cfg(not(loom))]
pub(crate) fn now() -> Instant {
    hybrid_platform::time::now()
}

/// A clock that stands still: the model checker replays every interleaving and needs each to
/// take the same branches, so no idle timeout and no long-wait report fires under loom.
#[cfg(loom)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Instant;

#[cfg(loom)]
impl Instant {
    pub(crate) fn duration_since(self, _earlier: Instant) -> Duration {
        Duration::ZERO
    }
}

#[cfg(loom)]
pub(crate) fn now() -> Instant {
    Instant
}

/// A wake-up one thread sleeps on: [`hybrid_platform::thread::Event`], whose waker never
/// takes a lock the sleeper holds.
#[cfg(not(loom))]
#[derive(Debug, Default)]
pub(crate) struct Sleep(hybrid_platform::thread::Event);

#[cfg(not(loom))]
impl Sleep {
    /// Registers the sleeper; a [`Sleep::notify`] from now on ends its [`Sleep::wait`].
    pub(crate) fn listen(&self) -> hybrid_platform::thread::Listener<'_> {
        self.0.listen()
    }

    /// Sleeps until notified since `listener` was taken, at most `timeout`.
    pub(crate) fn wait(listener: hybrid_platform::thread::Listener<'_>, timeout: Duration) {
        listener.wait(Some(timeout));
    }

    pub(crate) fn notify(&self) {
        self.0.notify_all();
    }
}

/// The model checker's wake-up: an epoch under a mutex and a condition variable. It ignores
/// timeouts, so a model that would only end by one is reported as a deadlock.
#[cfg(loom)]
#[derive(Debug, Default)]
pub(crate) struct Sleep {
    epoch: Mutex<u64>,
    woken: loom::sync::Condvar,
}

#[cfg(loom)]
impl Sleep {
    pub(crate) fn listen(&self) -> (&Self, u64) {
        (self, *lock(&self.epoch))
    }

    pub(crate) fn wait((sleep, epoch): (&Self, u64), _timeout: Duration) {
        let mut now = lock(&sleep.epoch);
        while *now == epoch {
            now = sleep
                .woken
                .wait(now)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    pub(crate) fn notify(&self) {
        *lock(&self.epoch) += 1;
        self.woken.notify_all();
    }
}
