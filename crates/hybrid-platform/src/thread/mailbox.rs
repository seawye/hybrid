//! Mailboxes: channels whose senders never take a lock the receiver takes.
//!
//! A std channel takes its receivers' waker mutex in `send` whenever the receiver sleeps in
//! `recv`. A sender at the idle CPU priority ([`super::ThreadClass::Idle`]) preempted while it
//! holds that mutex gets almost no CPU on a busy host, and the receiver's next `recv` (and every
//! other sender) waits for it, for seconds (a priority inversion). Here the receiver never
//! sleeps inside the channel: it polls it with `try_recv` and sleeps on an [`Event`], which
//! senders signal without a lock. Threads at different priorities that send to a thread a tick
//! waits for (the tick threads, the storage writer) use this instead of a std channel.

use std::fmt;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvError, RecvTimeoutError, SendError, TryRecvError};
use std::time::{Duration, Instant};

use super::Event;

/// A new mailbox: any number of senders, one receiver.
#[must_use]
pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let (tx, rx) = mpsc::channel();
    let event = Arc::new(Event::default());
    (
        Sender {
            tx: Some(tx),
            event: Arc::clone(&event),
        },
        Receiver { rx, event },
    )
}

/// The sending side of a [`channel`]: never blocks, never takes a lock the receiver takes.
pub struct Sender<T> {
    /// `None` only while dropping: the channel closes before the receiver is woken.
    tx: Option<mpsc::Sender<T>>,
    event: Arc<Event>,
}

/// The receiving side of a [`channel`].
pub struct Receiver<T> {
    rx: mpsc::Receiver<T>,
    event: Arc<Event>,
}

impl<T> Sender<T> {
    /// Queues `msg` and wakes the receiver; fails only when the receiver is gone.
    ///
    /// # Errors
    /// The receiver is gone: `msg` comes back.
    pub fn send(&self, msg: T) -> Result<(), SendError<T>> {
        match &self.tx {
            Some(tx) => tx.send(msg)?,
            None => return Err(SendError(msg)),
        }
        self.event.notify_one();
        Ok(())
    }
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Sender {
            tx: self.tx.clone(),
            event: Arc::clone(&self.event),
        }
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        // The last sender closes the channel: a receiver asleep must see that.
        drop(self.tx.take());
        self.event.notify_one();
    }
}

impl<T> fmt::Debug for Sender<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sender").finish_non_exhaustive()
    }
}

impl<T> fmt::Debug for Receiver<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Receiver").finish_non_exhaustive()
    }
}

impl<T> Receiver<T> {
    /// The next message if one is queued.
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        self.rx.try_recv()
    }

    /// Waits for the next message; fails when all senders are gone and nothing is queued.
    pub fn recv(&self) -> Result<T, RecvError> {
        loop {
            let listener = self.event.listen();
            match self.rx.try_recv() {
                Ok(msg) => return Ok(msg),
                Err(TryRecvError::Disconnected) => return Err(RecvError),
                Err(TryRecvError::Empty) => listener.wait(None),
            }
        }
    }

    /// Waits at most `timeout` for the next message.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<T, RecvTimeoutError> {
        let deadline = Instant::now().checked_add(timeout);
        loop {
            let listener = self.event.listen();
            match self.rx.try_recv() {
                Ok(msg) => return Ok(msg),
                Err(TryRecvError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
                Err(TryRecvError::Empty) => {}
            }
            let left = match deadline {
                Some(deadline) => deadline.saturating_duration_since(Instant::now()),
                None => Duration::MAX,
            };
            if left.is_zero() {
                return Err(RecvTimeoutError::Timeout);
            }
            listener.wait(Some(left));
        }
    }
}

impl<T> Receiver<T> {
    /// The messages until all senders are gone, waiting for each.
    pub fn iter(&self) -> Iter<'_, T> {
        Iter { receiver: self }
    }
}

impl<'a, T> IntoIterator for &'a Receiver<T> {
    type Item = T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

/// The messages of a [`Receiver`] until all senders are gone ([`Receiver::recv`]).
#[derive(Debug)]
pub struct Iter<'a, T> {
    receiver: &'a Receiver<T>,
}

impl<T> Iterator for Iter<'_, T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.receiver.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::channel;

    #[test]
    fn receiver_wakes_for_messages_and_for_the_last_sender_leaving() {
        let (tx, rx) = channel::<u32>();
        let tx2 = tx.clone();
        let handle = crate::thread::named("mailbox test".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(10));
                tx2.send(1).expect("send");
                drop(tx2);
                std::thread::sleep(Duration::from_millis(10));
                tx.send(2).expect("send");
            })
            .expect("thread");
        let got: Vec<u32> = (&rx).into_iter().collect();
        assert_eq!(got, [1, 2]);
        handle.join().expect("join");
        assert!(rx.recv_timeout(Duration::from_millis(1)).is_err());
    }
}
