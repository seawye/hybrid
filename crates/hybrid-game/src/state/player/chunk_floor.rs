//! The pacing of `performance.chunks.min-chunks-per-tick`: the floor holds only while the
//! connection keeps up with it. Every chunk batch is timed from its send until the client
//! confirms it (`chunk_batch_received`); a batch that took clearly longer than the quickest one
//! waited behind earlier data on the way, and so did every packet sent with it (keep-alives,
//! movement, block changes). Then the floor halves; each batch confirmed in time raises it by
//! a chunk per tick again, up to the configured one. The sender adds the floor only while no
//! batch is unconfirmed, so at most one of its batches is ever on the way. A slow link thus
//! gets about what it carries without a queue, a fast one the whole floor; below it the
//! client's own request (Vanilla's pacing) always holds.

use hybrid_platform::time::{Duration, Instant};
use std::collections::VecDeque;

/// Delay of a batch beyond the quickest from which the floor shrinks: the longest packets
/// may wait behind the floor's chunks.
const TARGET_DELAY: Duration = Duration::from_millis(100);
/// Chunks per tick the floor grows by per batch confirmed in time.
const INCREASE: f32 = 1.0;
/// The most send times kept: the client has at most ten batches unconfirmed, and a tick
/// splits its chunks into at most five.
const MAX_TRACKED: usize = 32;
/// The highest floor (`PlayerChunkSender.MAX_CHUNKS_PER_TICK`).
const MAX_RATE: f32 = 64.0;

/// The floor in force for one connection.
#[derive(Debug)]
pub struct ChunkFloor {
    /// Chunks per tick, before the configured floor caps it.
    rate: f32,
    /// When the batches the client has not confirmed went out, oldest first.
    sent: VecDeque<Instant>,
    /// The shortest time a batch took until the client confirmed it.
    quickest: Option<Duration>,
    /// The last time the floor shrank: batches sent before it do not shrink it again.
    shrunk: Option<Instant>,
}

impl Default for ChunkFloor {
    fn default() -> Self {
        Self {
            rate: MAX_RATE,
            sent: VecDeque::new(),
            quickest: None,
            shrunk: None,
        }
    }
}

impl ChunkFloor {
    /// The floor now, for the configured floor `max`.
    pub fn rate(&self, max: f32) -> f32 {
        self.rate.min(max)
    }

    /// A batch went out `at`.
    pub fn sent(&mut self, at: Instant) {
        if self.sent.len() >= MAX_TRACKED {
            self.sent.pop_front();
        }
        self.sent.push_back(at);
    }

    /// The client confirmed the oldest batch `at`; `max` is the configured floor.
    pub fn confirmed(&mut self, at: Instant, max: f32) {
        let Some(sent) = self.sent.pop_front() else {
            return;
        };
        let took = at.saturating_duration_since(sent);
        let quickest = self.quickest.map_or(took, |q| q.min(took));
        self.quickest = Some(quickest);
        if took.saturating_sub(quickest) > TARGET_DELAY {
            // One shrink per round: the batches already on the way waited for the same queue.
            if self.shrunk.is_none_or(|shrunk| sent >= shrunk) {
                self.rate = self.rate.min(max) / 2.0;
                self.shrunk = Some(at);
            }
        } else {
            self.rate = (self.rate.min(max) + INCREASE).min(MAX_RATE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_link_that_keeps_up_keeps_the_whole_floor() {
        let mut floor = ChunkFloor::default();
        let start = Instant::now();
        for i in 0..100 {
            let at = start + ms(50 * i);
            floor.sent(at);
            floor.confirmed(at + ms(40 + (i % 3) * 20), 9.0);
        }
        assert_eq!(floor.rate(9.0), 9.0);
    }

    #[test]
    fn a_queue_halves_the_floor_once_per_round_and_it_recovers() {
        let mut floor = ChunkFloor::default();
        let start = Instant::now();
        floor.sent(start);
        floor.confirmed(start + ms(120), 9.0);
        // Three batches queue behind each other: the first shrinks, the others were sent
        // before that.
        for i in 0..3 {
            floor.sent(start + ms(200 + 50 * i));
        }
        floor.confirmed(start + ms(700), 9.0);
        floor.confirmed(start + ms(900), 9.0);
        floor.confirmed(start + ms(1100), 9.0);
        assert_eq!(floor.rate(9.0), 4.5);
        // Sent after the shrink and still late: shrinks again.
        floor.sent(start + ms(1150));
        floor.confirmed(start + ms(1500), 9.0);
        assert_eq!(floor.rate(9.0), 2.25);
        // In time again: back up by a chunk per batch.
        for i in 0..10 {
            let at = start + ms(2000 + 50 * i);
            floor.sent(at);
            floor.confirmed(at + ms(130), 9.0);
        }
        assert_eq!(floor.rate(9.0), 9.0);
    }

    #[test]
    fn confirmations_without_batches_change_nothing() {
        let mut floor = ChunkFloor::default();
        floor.confirmed(Instant::now(), 9.0);
        assert_eq!(floor.rate(9.0), 9.0);
    }
}
