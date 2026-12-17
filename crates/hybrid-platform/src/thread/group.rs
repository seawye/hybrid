//! A library must also drain fire-and-forget workers before retiring data or host
//! callbacks. Count before spawn (including nested spawns), release on error or unwind.
use std::sync::{Condvar, Mutex, PoisonError};

type Active = (usize, fn(&str));
static COUNT: Mutex<Option<Active>> = Mutex::new(None);
static DONE: Condvar = Condvar::new();

#[derive(Debug)]
pub struct Group(());
struct Ticket(fn(&str));

impl Group {
    pub fn begin(failure: fn(&str)) -> Option<Self> {
        let mut count = COUNT.lock().unwrap_or_else(PoisonError::into_inner);
        if count.is_some() {
            return None;
        }
        *count = Some((0, failure));
        Some(Self(()))
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        let count = COUNT.lock().unwrap_or_else(PoisonError::into_inner);
        let mut count = DONE
            .wait_while(count, |n| n.is_some_and(|(v, _)| v > 0))
            .unwrap_or_else(PoisonError::into_inner);

        *count = None;
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        if std::thread::panicking() {
            (self.0)("server worker panicked");
        }
        if let Some((n, _)) = COUNT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            *n -= 1;
            if *n == 0 {
                DONE.notify_all();
            }
        }
    }
}

#[derive(Debug)]
pub struct Builder(std::thread::Builder);
pub fn named(name: String) -> Builder {
    use super::Threads;
    Builder(<crate::Current as Threads>::builder(name))
}
impl Builder {
    pub fn spawn<T: Send + 'static>(
        self,
        body: impl FnOnce() -> T + Send + 'static,
    ) -> std::io::Result<std::thread::JoinHandle<T>> {
        let ticket = COUNT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
            .map(|(n, failure)| {
                *n += 1;
                Ticket(*failure)
            });
        self.0.spawn(move || {
            let _ticket = ticket;
            body()
        })
    }
}
