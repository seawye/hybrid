//! Packets plugins send to a connection while its received packet passes their listeners: they
//! go out ahead of every packet the connection's writer has not shown the listeners yet, as on
//! Netty, where a handler on the connection's own loop writes at once while the server's
//! packets wait in the loop's queue. Queued behind those packets instead, they would reach the
//! client after packets the listeners saw later: an anti-cheat that numbers its transactions
//! when the listeners see them (Grim's pings around entity packets, its setback teleport while
//! it handles a movement) would see them answered out of order (#619).

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

thread_local! {
    /// The connection whose received packet this thread shows the listeners; 0 for none.
    static INBOUND: Cell<u64> = const { Cell::new(0) };
}

/// One connection's urgent packets.
#[derive(Debug, Default)]
pub(crate) struct Urgent {
    /// Held while a received packet passes the listeners, and by the writer while a packet
    /// passes them and it takes the urgent bodies: what listeners send while a received packet
    /// passes goes out before the writer's packet exactly when the listeners saw it first.
    turn: Mutex<()>,
    /// Bodies (`id` + fields) past the listeners, in the order they were sent.
    bodies: Mutex<VecDeque<Vec<u8>>>,
    /// How many wait in `bodies`: the writer looks without locking.
    waiting: AtomicUsize,
}

/// Restores the thread's connection when the listeners are done, also when they panic.
struct Restore(u64);

impl Drop for Restore {
    fn drop(&mut self) {
        INBOUND.with(|c| c.set(self.0));
    }
}

impl Urgent {
    /// The connection's turn at the listeners.
    pub(crate) fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `f` (a received packet of `connection` through the listeners) in the
    /// connection's turn; what it sends to the connection past the listeners is urgent.
    pub(crate) fn inbound<R>(&self, connection: u64, f: impl FnOnce() -> R) -> R {
        let _turn = self.turn();
        let _restore = Restore(INBOUND.with(|c| c.replace(connection)));
        f()
    }

    /// Whether this thread shows the listeners a received packet of `connection` now.
    pub(crate) fn current(connection: u64) -> bool {
        connection != 0 && INBOUND.with(Cell::get) == connection
    }

    pub(crate) fn push(&self, body: Vec<u8>) {
        let mut bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        bodies.push_back(body);
        self.waiting.store(bodies.len(), Ordering::Release);
    }

    /// The bodies waiting, oldest first; empty (without locking) when none wait.
    pub(crate) fn take(&self) -> VecDeque<Vec<u8>> {
        if self.waiting.load(Ordering::Acquire) == 0 {
            return VecDeque::new();
        }
        let mut bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        self.waiting.store(0, Ordering::Release);
        std::mem::take(&mut *bodies)
    }
}
