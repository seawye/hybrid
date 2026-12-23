//! The packets on their way to a virtual client, bounded by number and by bytes: a client that
//! takes too little makes the sender wait, however large the packets are.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use tokio::sync::{Notify, mpsc};

#[derive(Debug)]
struct Held {
    bytes: AtomicUsize,
    max: usize,
    /// Tells the sender that there is room again.
    room: Notify,
}

/// The sending side of [`body_channel`].
#[derive(Debug)]
pub struct BodySender {
    tx: mpsc::Sender<Vec<u8>>,
    held: Arc<Held>,
}

/// The receiving side of [`body_channel`].
#[derive(Debug)]
pub struct BodyReceiver {
    rx: mpsc::Receiver<Vec<u8>>,
    held: Arc<Held>,
}

/// A channel for packet bodies that holds at most `packets` of them, and takes another one only
/// while it holds less than `bytes`.
pub fn body_channel(packets: usize, bytes: usize) -> (BodySender, BodyReceiver) {
    let (tx, rx) = mpsc::channel(packets.max(1));
    let held = Arc::new(Held {
        bytes: AtomicUsize::new(0),
        max: bytes.max(1),
        room: Notify::new(),
    });
    let receiver = BodyReceiver {
        rx,
        held: Arc::clone(&held),
    };
    (BodySender { tx, held }, receiver)
}

impl BodySender {
    /// Sends `body` once there is room; an error when the receiver is gone.
    pub async fn send(&mut self, body: Vec<u8>) -> Result<(), mpsc::error::SendError<Vec<u8>>> {
        // `notify_one` keeps its permit for a wait that starts late.
        while self.held.bytes.load(Ordering::Acquire) >= self.held.max && !self.tx.is_closed() {
            self.held.room.notified().await;
        }
        self.held.bytes.fetch_add(body.len(), Ordering::AcqRel);
        self.tx.send(body).await
    }
}

impl BodyReceiver {
    fn taken(&self, body: &[u8]) {
        let before = self.held.bytes.fetch_sub(body.len(), Ordering::AcqRel);
        if before >= self.held.max && before.saturating_sub(body.len()) < self.held.max {
            self.held.room.notify_one();
        }
    }

    /// The next body; `None` once the sender is gone and everything was taken.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        let body = self.rx.recv().await?;
        self.taken(&body);
        Some(body)
    }

    /// [`BodyReceiver::recv`] without waiting.
    pub fn try_recv(&mut self) -> Result<Vec<u8>, mpsc::error::TryRecvError> {
        let body = self.rx.try_recv()?;
        self.taken(&body);
        Ok(body)
    }

    /// [`BodyReceiver::recv`] for a thread outside the runtime.
    pub fn blocking_recv(&mut self) -> Option<Vec<u8>> {
        let body = self.rx.blocking_recv()?;
        self.taken(&body);
        Some(body)
    }

    /// [`BodyReceiver::recv`] as a poll function.
    pub fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Option<Vec<u8>>> {
        let body = std::task::ready!(self.rx.poll_recv(cx));
        if let Some(body) = &body {
            self.taken(body);
        }
        Poll::Ready(body)
    }
}

impl Drop for BodyReceiver {
    fn drop(&mut self) {
        self.rx.close();
        self.held.room.notify_one();
    }
}
