//! Locks no plugin code may run under, checked in debug builds.
//!
//! A plugin called while the host holds a lock can deadlock the server: it may call back into
//! the system that holds the lock (the same thread locks it again), or wait for another thread
//! (a generation thread, the tick thread) that waits for that lock. Every call into a plugin
//! ([`crate::Plugin`]'s `call*` and its providers) therefore asserts that this thread holds no
//! such lock and fails with the names of the held ones.
//!
//! The host's own locks are a [`CheckedMutex`] or [`CheckedRwLock`] (`cargo xtask lints` fails on
//! a plain `std::sync` lock in this crate); a server marks the locks of the systems its plugin
//! API reaches the same way, or holds a [`Held`] from [`hold`] beside a lock of its own. In
//! release builds the guards are the plain `std::sync` guards: no counter, no name, no check.

use std::ops::{Deref, DerefMut};
use std::sync::{
    LockResult, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
};

#[cfg(debug_assertions)]
thread_local! {
    /// The checked locks this thread holds, in the order it took them.
    static HELD: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Marks a lock as held by this thread until dropped (debug builds; nothing in release).
#[derive(Debug)]
#[must_use = "the lock counts as held only while this lives"]
pub struct Held {
    #[cfg(debug_assertions)]
    name: &'static str,
}

/// Marks the lock `name` as held by this thread until the returned value is dropped: no plugin
/// may be called meanwhile. For locks that are no [`CheckedMutex`] or [`CheckedRwLock`].
pub fn hold(name: &'static str) -> Held {
    #[cfg(debug_assertions)]
    HELD.with_borrow_mut(|held| held.push(name));
    #[cfg(not(debug_assertions))]
    let _ = name;
    Held {
        #[cfg(debug_assertions)]
        name,
    }
}

#[cfg(debug_assertions)]
impl Drop for Held {
    fn drop(&mut self) {
        // Guards may be dropped in any order: the last mark of this name goes.
        let _ = HELD.try_with(|held| {
            let mut held = held.borrow_mut();
            if let Some(at) = held.iter().rposition(|n| *n == self.name) {
                held.remove(at);
            }
        });
    }
}

/// The checked locks this thread holds now (always empty in release builds).
pub fn held() -> Vec<&'static str> {
    #[cfg(debug_assertions)]
    {
        HELD.try_with(|held| held.borrow().clone())
            .unwrap_or_default()
    }
    #[cfg(not(debug_assertions))]
    Vec::new()
}

/// Fails (debug builds) when this thread holds a checked lock while plugin code runs: `what`
/// of `plugin` (a call, a sink, a drop). A panic, as a failed debug assertion: the call would
/// deadlock sooner or later.
#[inline]
pub(crate) fn assert_free(plugin: &str, what: &str) {
    #[cfg(debug_assertions)]
    if !HELD
        .try_with(|held| held.borrow().is_empty())
        .unwrap_or(true)
    {
        let held = held();
        log::error!(
            "Plugin code ({what} of {plugin}) runs while this thread holds the host locks \
             {held:?}: plugin code must run outside every host lock"
        );
        #[allow(clippy::panic, reason = "a debug assertion of the locking rule")]
        {
            panic!("{what} of {plugin} called under the host locks {held:?}: release them first");
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = (plugin, what);
}

/// A guard of a checked lock: the `std::sync` guard and, in debug builds, its mark.
#[derive(Debug)]
pub struct Checked<G> {
    guard: G,
    _held: Held,
}

impl<G: Deref> Deref for Checked<G> {
    type Target = G::Target;
    fn deref(&self) -> &G::Target {
        &self.guard
    }
}

impl<G: DerefMut> DerefMut for Checked<G> {
    fn deref_mut(&mut self) -> &mut G::Target {
        &mut self.guard
    }
}

/// Wraps a lock result's guard, poisoned or not.
fn checked<G>(result: LockResult<G>, name: &'static str) -> LockResult<Checked<G>> {
    match result {
        Ok(guard) => Ok(Checked {
            guard,
            _held: hold(name),
        }),
        Err(poisoned) => Err(PoisonError::new(Checked {
            guard: poisoned.into_inner(),
            _held: hold(name),
        })),
    }
}

/// The guard of a [`CheckedMutex`].
pub type CheckedMutexGuard<'a, T> = Checked<MutexGuard<'a, T>>;
/// The read guard of a [`CheckedRwLock`].
pub type CheckedReadGuard<'a, T> = Checked<RwLockReadGuard<'a, T>>;
/// The write guard of a [`CheckedRwLock`].
pub type CheckedWriteGuard<'a, T> = Checked<RwLockWriteGuard<'a, T>>;

/// A [`Mutex`] no plugin code may run under while it is locked.
#[derive(Debug)]
pub struct CheckedMutex<T: ?Sized> {
    #[cfg(debug_assertions)]
    name: &'static str,
    inner: Mutex<T>,
}

impl<T> CheckedMutex<T> {
    /// A lock named `name` in the failure of the check.
    pub const fn new(name: &'static str, value: T) -> Self {
        #[cfg(not(debug_assertions))]
        let _ = name;
        Self {
            #[cfg(debug_assertions)]
            name,
            inner: Mutex::new(value),
        }
    }
}

impl<T: Default> Default for CheckedMutex<T> {
    fn default() -> Self {
        Self::new(std::any::type_name::<T>(), T::default())
    }
}

impl<T: ?Sized> CheckedMutex<T> {
    /// [`Mutex::lock`].
    ///
    /// # Errors
    /// When the lock is poisoned, as [`Mutex::lock`].
    pub fn lock(&self) -> LockResult<CheckedMutexGuard<'_, T>> {
        checked(self.inner.lock(), self.name())
    }

    /// [`Mutex::get_mut`]: no lock is taken.
    pub fn get_mut(&mut self) -> &mut T {
        self.inner.get_mut().unwrap_or_else(PoisonError::into_inner)
    }

    fn name(&self) -> &'static str {
        #[cfg(debug_assertions)]
        {
            self.name
        }
        #[cfg(not(debug_assertions))]
        ""
    }
}

/// A [`RwLock`] no plugin code may run under while it is read or written.
#[derive(Debug)]
pub struct CheckedRwLock<T: ?Sized> {
    #[cfg(debug_assertions)]
    name: &'static str,
    inner: RwLock<T>,
}

impl<T> CheckedRwLock<T> {
    /// A lock named `name` in the failure of the check.
    pub const fn new(name: &'static str, value: T) -> Self {
        #[cfg(not(debug_assertions))]
        let _ = name;
        Self {
            #[cfg(debug_assertions)]
            name,
            inner: RwLock::new(value),
        }
    }
}

impl<T: Default> Default for CheckedRwLock<T> {
    fn default() -> Self {
        Self::new(std::any::type_name::<T>(), T::default())
    }
}

impl<T: ?Sized> CheckedRwLock<T> {
    /// [`RwLock::read`].
    ///
    /// # Errors
    /// When the lock is poisoned, as [`RwLock::read`].
    pub fn read(&self) -> LockResult<CheckedReadGuard<'_, T>> {
        checked(self.inner.read(), self.name())
    }

    /// [`RwLock::write`].
    ///
    /// # Errors
    /// When the lock is poisoned, as [`RwLock::write`].
    pub fn write(&self) -> LockResult<CheckedWriteGuard<'_, T>> {
        checked(self.inner.write(), self.name())
    }

    /// [`RwLock::get_mut`]: no lock is taken.
    pub fn get_mut(&mut self) -> &mut T {
        self.inner.get_mut().unwrap_or_else(PoisonError::into_inner)
    }

    fn name(&self) -> &'static str {
        #[cfg(debug_assertions)]
        {
            self.name
        }
        #[cfg(not(debug_assertions))]
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guards_mark_their_locks_while_they_live() {
        let a = CheckedMutex::new("a", 1);
        let b = CheckedRwLock::new("b", 2);
        assert_eq!(held(), Vec::<&str>::new());
        let ga = a.lock().unwrap_or_else(PoisonError::into_inner);
        let gb = b.read().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(*ga + *gb, 3);
        if cfg!(debug_assertions) {
            assert_eq!(held(), ["a", "b"]);
        }
        drop(ga);
        if cfg!(debug_assertions) {
            assert_eq!(held(), ["b"]);
        }
        drop(gb);
        assert_eq!(held(), Vec::<&str>::new());
        assert_free("p", "a test");
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "under the host locks")]
    fn a_plugin_call_under_a_checked_lock_fails() {
        let lock = CheckedMutex::new("restart", ());
        let _guard = lock.lock();
        assert_free("p", "disable");
    }
}
