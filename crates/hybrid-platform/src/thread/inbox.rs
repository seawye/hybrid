//! [`Inbox`]: a lock-free list any thread adds to and one consumer at a time empties.

use std::marker::PhantomData;
use std::ptr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, Ordering};

/// Values handed from many threads to the consumers of a queue without a lock: [`Inbox::push`]
/// is one compare-and-swap that never waits for another thread (a preempted thread at a low
/// priority holds nothing the others need), [`Inbox::drain`] takes the whole list with one
/// swap. The order is lost; the consumers sort what they take.
pub struct Inbox<T> {
    head: AtomicPtr<Node<T>>,
    /// Owns the values; `Send` and `Sync` exactly when `T` is `Send`, like a channel.
    _owns: PhantomData<Mutex<T>>,
}

struct Node<T> {
    value: T,
    next: *mut Node<T>,
}

impl<T> Default for Inbox<T> {
    fn default() -> Self {
        Inbox {
            head: AtomicPtr::new(ptr::null_mut()),
            _owns: PhantomData,
        }
    }
}

impl<T> Inbox<T> {
    /// Adds `value`.
    pub fn push(&self, value: T) {
        let node = Box::into_raw(Box::new(Node {
            value,
            next: ptr::null_mut(),
        }));
        let mut head = self.head.load(Ordering::Relaxed);
        loop {
            // SAFETY: `node` is not shared before the exchange below succeeds.
            unsafe { (*node).next = head };
            match self
                .head
                .compare_exchange_weak(head, node, Ordering::SeqCst, Ordering::Relaxed)
            {
                Ok(_) => return,
                Err(current) => head = current,
            }
        }
    }

    /// Takes every value added so far, newest first.
    pub fn drain(&self, mut take: impl FnMut(T)) {
        let mut node = self.head.swap(ptr::null_mut(), Ordering::SeqCst);
        while !node.is_null() {
            // SAFETY: the swap took the list out of the inbox, so this thread alone owns its
            // nodes; each came from `Box::into_raw` in `push` and is freed exactly once here.
            let boxed = unsafe { Box::from_raw(node) };
            node = boxed.next;
            take(boxed.value);
        }
    }
}

impl<T> std::fmt::Debug for Inbox<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inbox").finish_non_exhaustive()
    }
}

impl<T> Drop for Inbox<T> {
    fn drop(&mut self) {
        self.drain(drop);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::Inbox;

    #[test]
    fn drain_takes_every_value_of_every_thread_once() {
        let inbox = Arc::new(Inbox::<u32>::default());
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let inbox = Arc::clone(&inbox);
                crate::thread::named(format!("inbox {t}"))
                    .spawn(move || {
                        for i in 0..1000 {
                            inbox.push(t * 1000 + i);
                        }
                    })
                    .expect("thread")
            })
            .collect();
        let mut got = Vec::new();
        for thread in threads {
            thread.join().expect("join");
            inbox.drain(|v| got.push(v));
        }
        inbox.drain(|v| got.push(v));
        got.sort_unstable();
        assert_eq!(got, (0..4000).collect::<Vec<_>>());
    }
}
