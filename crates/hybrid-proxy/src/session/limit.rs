//! Limits on what a client makes the proxy do itself: commands and suggestions it answers
//! (Velocity has the same), and the bytes it sends after decompression.

use std::time::Duration;

use tokio::time::Instant;

/// Proxy commands at once, then this many per second.
const COMMAND_BURST: f32 = 10.0;
const COMMANDS_PER_SECOND: f32 = 4.0;
/// Proxy suggestions at once, then this many per second.
const SUGGEST_BURST: f32 = 30.0;
const SUGGESTIONS_PER_SECOND: f32 = 15.0;
/// Decompressed bytes a client may send within `WINDOW`: far above what a Vanilla client
/// sends, small enough that a stream of compressed bombs ends quickly.
const MAX_INBOUND: usize = 64 << 20;
const WINDOW: Duration = Duration::from_secs(5);
/// Time a client has to acknowledge the proxy's `start_configuration`.
pub(super) const ACK_TIMEOUT: Duration = Duration::from_secs(30);

/// A token bucket.
#[derive(Debug)]
pub(super) struct Bucket {
    tokens: f32,
    burst: f32,
    per_second: f32,
    last: Instant,
}

impl Bucket {
    pub(super) fn commands(now: Instant) -> Self {
        Self::new(COMMAND_BURST, COMMANDS_PER_SECOND, now)
    }

    pub(super) fn suggestions(now: Instant) -> Self {
        Self::new(SUGGEST_BURST, SUGGESTIONS_PER_SECOND, now)
    }

    fn new(burst: f32, per_second: f32, now: Instant) -> Self {
        Self {
            tokens: burst,
            burst,
            per_second,
            last: now,
        }
    }

    /// Takes one token at `now`; `false` if none is left.
    pub(super) fn take(&mut self, now: Instant) -> bool {
        let refill = now.saturating_duration_since(self.last).as_secs_f32() * self.per_second;
        self.tokens = (self.tokens + refill).min(self.burst);
        self.last = now;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

/// Messages held for a server at most; the oldest are dropped first.
const MAX_HELD: usize = 64;
/// Bytes of them at most.
const MAX_HELD_BYTES: usize = 1 << 20;

/// Messages for the player's server that wait until the player is in play there.
#[derive(Debug, Default)]
pub(super) struct Held {
    messages: std::collections::VecDeque<Vec<u8>>,
    bytes: usize,
}

impl Held {
    pub(super) fn push(&mut self, message: Vec<u8>) {
        self.bytes = self.bytes.saturating_add(message.len());
        self.messages.push_back(message);
        while self.messages.len() > MAX_HELD || self.bytes > MAX_HELD_BYTES {
            let Some(old) = self.messages.pop_front() else {
                return;
            };
            self.bytes = self.bytes.saturating_sub(old.len());
        }
    }

    /// The messages in order; none are held afterwards.
    pub(super) fn take(&mut self) -> std::collections::VecDeque<Vec<u8>> {
        self.bytes = 0;
        std::mem::take(&mut self.messages)
    }
}

/// Decompressed bytes a client sent in the current window.
#[derive(Debug)]
pub(super) struct Inbound {
    start: Instant,
    used: usize,
}

impl Inbound {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            start: now,
            used: 0,
        }
    }

    /// Starts a new window if the current one is over (after each read).
    pub(super) fn read_at(&mut self, now: Instant) {
        if now.saturating_duration_since(self.start) >= WINDOW {
            self.start = now;
            self.used = 0;
        }
    }

    /// Counts a packet of `len` bytes; `false` once the window's budget is spent.
    pub(super) fn add(&mut self, len: usize) -> bool {
        self.used = self.used.saturating_add(len);
        self.used <= MAX_INBOUND
    }
}

#[cfg(test)]
mod tests {
    use super::{Bucket, Inbound, MAX_INBOUND, WINDOW};
    use std::time::Duration;
    use tokio::time::Instant;

    #[test]
    fn bucket_refills_and_budget_resets() {
        let now = Instant::now();
        let mut b = Bucket::commands(now);
        assert_eq!((0..20).filter(|_| b.take(now)).count(), 10);
        assert!(b.take(now + Duration::from_millis(250)));
        assert!(!b.take(now + Duration::from_millis(250)));
        let mut i = Inbound::new(now);
        assert!(i.add(MAX_INBOUND));
        assert!(!i.add(1));
        i.read_at(now + WINDOW);
        assert!(i.add(1));
    }
}
