//! [`Event`]: a wake-up threads wait on without a lock between waker and waiter.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// A wake-up that threads sleep on until another thread signals it (an event count). Neither
/// [`Event::notify_one`] nor [`Event::notify_all`] takes a lock a waiting thread holds: on Linux
/// they are two atomic operations and, only while a thread sleeps, one futex call. So a thread
/// at a low scheduling priority ([`super::ThreadClass::Idle`]) that is preempted on its way to
/// sleep never holds up a tick thread that wakes it (a mutex, a condition variable's mutex or a
/// blocking channel would).
///
/// The waiting side registers first, then checks its condition, then sleeps:
///
/// ```
/// # use hybrid_platform::thread::Event;
/// # let event = Event::default();
/// # let ready = || true;
/// let listener = event.listen();
/// if !ready() {
///     listener.wait(None);
/// }
/// ```
///
/// The waking side makes the condition true, then calls [`Event::notify_one`] (or `_all`).
/// A notification between [`Event::listen`] and [`Listener::wait`] is never lost; a wait may
/// also end without one (the caller checks its condition again anyway).
#[derive(Debug, Default)]
pub struct Event {
    /// Bumped by every notification; a listener sleeps only while it is unchanged.
    epoch: AtomicU32,
    /// Registered listeners: a notification without any makes no system call.
    listeners: AtomicU32,
    #[cfg(not(target_os = "linux"))]
    fallback: Fallback,
}

/// A registration on an [`Event`] ([`Event::listen`]); ends when dropped or after its wait.
#[derive(Debug)]
#[must_use = "a listener only helps when it waits"]
pub struct Listener<'a> {
    event: &'a Event,
    epoch: u32,
}

impl Event {
    /// Registers the calling thread: a notification from now on ends its [`Listener::wait`].
    #[inline]
    pub fn listen(&self) -> Listener<'_> {
        self.listeners.fetch_add(1, Ordering::SeqCst);
        Listener {
            event: self,
            epoch: self.epoch.load(Ordering::SeqCst),
        }
    }

    /// Wakes one waiting thread (if any waits).
    #[inline]
    pub fn notify_one(&self) {
        self.notify(false);
    }

    /// Wakes every waiting thread.
    #[inline]
    pub fn notify_all(&self) {
        self.notify(true);
    }

    #[inline]
    fn notify(&self, all: bool) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        if self.listeners.load(Ordering::SeqCst) != 0 {
            self.wake(all);
        }
    }

    #[cfg(target_os = "linux")]
    fn wake(&self, all: bool) {
        crate::native::thread::futex_wake(&self.epoch, all);
    }

    #[cfg(target_os = "linux")]
    fn sleep(&self, epoch: u32, timeout: Option<Duration>) {
        crate::native::thread::futex_wait(&self.epoch, epoch, timeout);
    }

    #[cfg(not(target_os = "linux"))]
    fn wake(&self, all: bool) {
        self.fallback.wake(all);
    }

    #[cfg(not(target_os = "linux"))]
    fn sleep(&self, epoch: u32, timeout: Option<Duration>) {
        self.fallback.sleep(&self.epoch, epoch, timeout);
    }
}

impl Listener<'_> {
    /// Sleeps until a notification since [`Event::listen`], at most `timeout` (`None`: no
    /// limit). May also return early without one.
    #[inline]
    pub fn wait(self, timeout: Option<Duration>) {
        if self.event.epoch.load(Ordering::SeqCst) == self.epoch {
            self.event.sleep(self.epoch, timeout);
        }
    }
}

impl Drop for Listener<'_> {
    #[inline]
    fn drop(&mut self) {
        self.event.listeners.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Where the system has no futex: a mutex and a condition variable. Those systems have no
/// scheduling classes ([`super::CLASSES`]), so the lock costs no priority inversion there.
#[cfg(not(target_os = "linux"))]
#[derive(Debug, Default)]
struct Fallback {
    lock: std::sync::Mutex<()>,
    woken: std::sync::Condvar,
}

#[cfg(not(target_os = "linux"))]
impl Fallback {
    fn wake(&self, all: bool) {
        // Taken once after the epoch moved: a waiter that read the old epoch under the lock
        // waits on the condition variable before this notification.
        drop(
            self.lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        if all {
            self.woken.notify_all();
        } else {
            self.woken.notify_one();
        }
    }

    fn sleep(&self, word: &AtomicU32, epoch: u32, timeout: Option<Duration>) {
        let guard = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if word.load(Ordering::SeqCst) != epoch {
            return;
        }
        let _guard = match timeout {
            Some(timeout) => {
                self.woken
                    .wait_timeout(guard, timeout)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0
            }
            None => self
                .woken
                .wait(guard)
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        };
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::Event;

    #[test]
    fn notification_before_the_wait_is_not_lost() {
        let event = Event::default();
        let listener = event.listen();
        event.notify_one();
        let start = Instant::now();
        listener.wait(Some(Duration::from_secs(10)));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn wait_times_out_without_notification() {
        let event = Event::default();
        let start = Instant::now();
        event.listen().wait(Some(Duration::from_millis(20)));
        assert!(start.elapsed() >= Duration::from_millis(15));
    }

    #[test]
    fn notify_wakes_a_sleeping_thread() {
        let shared = Arc::new((Event::default(), AtomicBool::new(false)));
        let waiter = Arc::clone(&shared);
        let handle = crate::thread::named("event test".into())
            .spawn(move || {
                let (event, flag) = &*waiter;
                while !flag.load(Ordering::SeqCst) {
                    let listener = event.listen();
                    if flag.load(Ordering::SeqCst) {
                        break;
                    }
                    listener.wait(None);
                }
            })
            .expect("thread");
        std::thread::sleep(Duration::from_millis(20));
        shared.1.store(true, Ordering::SeqCst);
        shared.0.notify_all();
        handle.join().expect("join");
    }
}
