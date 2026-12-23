//! The re-entrant lock of a serialized plugin, which refuses a call instead of deadlocking.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};
use std::sync::{Mutex, PoisonError};

use hybrid_handover::{
    LockWait, ThreadToken, Wait, Waker, offer_help, owner_wait_for, owner_wait_or_help, waker,
};

/// A token of the current thread, never 0 and unique among threads (for [`SerialLock`]).
fn thread_token() -> u64 {
    hybrid_handover::thread_token().get()
}

/// The lock of a serialized plugin, re-entrant for the thread holding it (nested calls).
///
/// Plugin A on one thread may call into B (an event, a command, a permission check) while B on
/// another thread calls into A. Blocking both would hang the server, so a thread that finds the
/// lock held registers in [`WAITS`] and refuses the call instead when the holder waits, directly
/// or through other threads, for a lock this thread holds. An uncontended lock never touches
/// [`WAITS`].
///
/// A thread that waits for the lock waits as a world owner
/// ([`hybrid_handover::owner_wait_or_help`] the holder): it lends what the call holds
/// ([`crate::context::Held`]), so a holder that waits for that world goes on. When the holder
/// waits for this thread and it cannot serve the holder, the call is handed to the holder
/// ([`Lock::Help`]), which runs it nested in its own call, as Paper nests events in a call.
/// The unlock wakes the waiters.
#[derive(Debug, Default)]
pub(crate) struct SerialLock {
    lock: Mutex<()>,
    /// [`thread_token`] of the holding thread, 0 when free.
    holder: AtomicU64,
    /// Whether threads may wait: the unlock then wakes them.
    contended: AtomicBool,
    /// The threads waiting for the lock.
    waiters: Mutex<Vec<Waker>>,
}

/// A held [`SerialLock`]; `None` inside for a nested call of the holding thread.
pub(crate) struct SerialGuard<'a> {
    lock: &'a SerialLock,
    guard: Option<std::sync::MutexGuard<'a, ()>>,
}

/// What [`SerialLock::lock`] got.
pub(crate) enum Lock<'a> {
    /// The lock.
    Held(SerialGuard<'a>),
    /// Waiting would deadlock (a cycle of plugin locks).
    Refused,
    /// The holder waits for this thread: hand the call to it ([`SerialLock::help`]); the
    /// thread still counts as waiting for the lock until then.
    Help(Waker),
}

#[cfg(test)]
impl Lock<'_> {
    /// Whether it got the lock.
    pub(crate) fn is_some(&self) -> bool {
        matches!(self, Lock::Held(_))
    }
}

/// What [`SerialLock::help`] ended with.
pub(crate) enum Helped<'a> {
    /// The holder ran the call.
    Ran,
    /// The lock came free first: the call runs here.
    Held(SerialGuard<'a>),
    /// The holder no longer held the lock when it took the call: wait again.
    Again,
}

/// Threads blocked on a held [`SerialLock`]: (thread token, the lock it waits for).
struct Waits(Vec<(u64, *const SerialLock)>);

// SAFETY: the pointers are only read under the mutex of [`WAITS`]; see [`closes_cycle`].
unsafe impl Send for Waits {}

static WAITS: Mutex<Waits> = Mutex::new(Waits(Vec::new()));

impl SerialLock {
    /// Locks it for this thread. A wait lends what `held` has.
    pub(crate) fn lock(&self, held: &mut impl crate::context::Held) -> Lock<'_> {
        let me = thread_token();
        // Only this thread stores its own token, so equality cannot race.
        if self.holder.load(Ordering::Acquire) == me {
            return Lock::Held(SerialGuard {
                lock: self,
                guard: None,
            });
        }
        let guard = match self.lock.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                let mut waited = Waited::Cycle;
                held.hold(&mut || waited = self.wait(me));
                match waited {
                    Waited::Locked(guard) => guard,
                    Waited::Cycle => return Lock::Refused,
                    Waited::Help(holder) => return Lock::Help(holder),
                }
            }
        };
        Lock::Held(self.guard(me, guard))
    }

    /// Whether this thread holds the lock (the holder a waiter handed its call to).
    pub(crate) fn held_here(&self) -> bool {
        self.holder.load(Ordering::Acquire) == thread_token()
    }

    /// Hands the call `run` to `holder` after [`Lock::Help`] ([`hybrid_handover::offer_help`]).
    pub(crate) fn help(&self, holder: &Waker, run: &mut dyn FnMut() -> bool) -> Helped<'_> {
        let me = thread_token();
        let held = holder.token().get();
        // A new holder ends the offer too: the wait starts anew for it.
        let helped = offer_help(holder, || self.try_take(held), run);
        let guard = match helped.ready {
            Some(Try::Free(guard)) => Some(self.guard(me, guard)),
            Some(Try::Moved) | None => None,
        };
        match (helped.ran, guard) {
            // Released at once (waking the waiters): the call ran on the holder.
            (true, _) => Helped::Ran,
            (false, Some(guard)) => Helped::Held(guard),
            (false, None) => Helped::Again,
        }
        .waited(me)
    }

    fn guard<'a>(&'a self, me: u64, guard: std::sync::MutexGuard<'a, ()>) -> SerialGuard<'a> {
        self.holder.store(me, Ordering::Release);
        SerialGuard {
            lock: self,
            guard: Some(guard),
        }
    }

    /// Blocks until the lock is free, unless that closes a wait cycle or the holder waits for
    /// this thread ([`Waited::Help`]: it stays in [`WAITS`]).
    fn wait(&self, me: u64) -> Waited<'_> {
        {
            let mut waits = WAITS.lock().unwrap_or_else(PoisonError::into_inner);
            if closes_cycle(&waits.0, self, me) {
                return Waited::Cycle;
            }
            waits.0.push((me, std::ptr::from_ref(self)));
        }
        let guard = loop {
            // A new holder starts the wait anew.
            let holder = self.holder.load(Ordering::Acquire);
            let locked = match crate::crash::waker_of(holder) {
                Some(helper) => {
                    match owner_wait_or_help(Wait::PluginLock, &helper, || self.try_take(holder)) {
                        LockWait::Ready(locked) => locked,
                        LockWait::Help => return Waited::Help(helper),
                    }
                }
                // The wait declines the holder's requests it cannot serve.
                None => owner_wait_for(Wait::PluginLock, ThreadToken::from_raw(holder), || {
                    self.try_take(holder)
                }),
            };
            if let Try::Free(guard) = locked {
                break guard;
            }
        };
        Waited::Locked(guard).waited(me)
    }

    /// Takes the lock if it is free; `None` while `holder` holds it (this thread's waker is
    /// then woken by the unlock).
    fn try_take(&self, holder: u64) -> Option<Try<'_>> {
        let mut waiters = self.waiters.lock().unwrap_or_else(PoisonError::into_inner);
        // Dekker with the unlock: either this try sees it free, or the unlock sees
        // `contended` and wakes the waker pushed before it takes `waiters`.
        self.contended.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        match self.lock.try_lock() {
            Ok(guard) => Some(Try::Free(guard)),
            Err(std::sync::TryLockError::Poisoned(p)) => Some(Try::Free(p.into_inner())),
            Err(std::sync::TryLockError::WouldBlock)
                if self.holder.load(Ordering::Acquire) != holder =>
            {
                Some(Try::Moved)
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                waiters.push(waker());
                None
            }
        }
    }
}

/// A try of [`SerialLock::try_take`] that did not find `holder` holding the lock.
enum Try<'a> {
    /// The lock was free: taken.
    Free(std::sync::MutexGuard<'a, ()>),
    /// Another thread holds it now: the wait starts anew.
    Moved,
}

/// What [`SerialLock::wait`] ended with.
enum Waited<'a> {
    Locked(std::sync::MutexGuard<'a, ()>),
    Cycle,
    Help(Waker),
}

/// Ends a wait of this thread in [`WAITS`].
trait EndsWait: Sized {
    fn waited(self, me: u64) -> Self {
        WAITS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .retain(|&(thread, _)| thread != me);
        self
    }
}

impl EndsWait for Waited<'_> {}
impl EndsWait for Helped<'_> {}

/// Whether thread `me` waiting for `lock` closes a cycle: its holder waits for a lock whose
/// holder waits ... for a lock `me` holds. Every thread of a cycle registered in [`WAITS`]
/// after storing its holder tokens, so the last one to join a cycle sees all of it.
fn closes_cycle(waits: &[(u64, *const SerialLock)], mut lock: &SerialLock, me: u64) -> bool {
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
            fence(Ordering::SeqCst);
            if self.lock.contended.load(Ordering::SeqCst) {
                let mut waiters = self
                    .lock
                    .waiters
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                self.lock.contended.store(false, Ordering::SeqCst);
                for waiter in waiters.drain(..) {
                    waiter.wake();
                }
            }
        }
    }
}
