//! `network.compression-level = "auto"`: the level of a connection's large shared packets
//! (chunk packets). While the link is the bottleneck (the writer waits for the socket), bytes
//! cost more than CPU time: such packets get a slower, smaller level, the slowest that still
//! compresses several times as fast as the link carries the data, so compression never holds
//! the link up. Measured per connection: the rate the link drains while the writer waits, and
//! the writer's own compression speed.

use hybrid_platform::time::{Duration, Instant};

/// Shared packets from this size on (chunk packets) can get a slower level.
pub(crate) const MIN_BYTES: usize = 4096;
/// How long after its last wait for the socket a connection counts as link-bound.
const LINK_BOUND_FOR: Duration = Duration::from_secs(2);
/// Waits shorter than this tell nothing about the link's rate.
const MIN_WAIT: Duration = Duration::from_millis(5);
/// The slower levels with their speed relative to level 4 (libdeflate on chunk packets:
/// about 10 %, 5 % and 4 % fewer bytes than level 4), slowest first.
const LEVELS: [(i32, f64); 3] = [(10, 0.057), (9, 0.19), (6, 0.71)];
/// A level's speed relative to level 4 (measured on chunk packets; between them estimated).
fn speed_vs_4(level: i32) -> f64 {
    match level {
        ..=1 => 1.4,
        2..=3 => 1.15,
        4 => 1.0,
        5..=6 => 0.71,
        7..=8 => 0.4,
        9 => 0.19,
        _ => 0.057,
    }
}
/// A slower level is used when it compresses at least this many times as fast as the link
/// carries the data: compression takes at most a quarter of the link's time.
const HEADROOM: f64 = 4.0;
/// Weight of a new sample in the moving averages.
const NEW: f64 = 0.3;

/// The measurements of one connection.
#[derive(Debug)]
pub(crate) struct AutoLevel {
    /// The level of everything else.
    base: i32,
    /// Compressed bytes per second the link drained while the writer waited, 0 = unknown.
    link_rate: f64,
    /// Uncompressed bytes per compressed byte of large frames.
    ratio: f64,
    /// Uncompressed bytes per second level 4 compresses (derived from any level), 0 = unknown.
    speed_4: f64,
    /// The writer's last wait for the socket.
    waited: Option<Instant>,
}

/// The compression of a TCP writer: the base level and whether `auto` adapts it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Levels {
    pub(crate) base: i32,
    pub(crate) auto: bool,
}

/// A byte count as a float (saturating; only for rates).
fn float(n: usize) -> f64 {
    u32::try_from(n).map_or(f64::from(u32::MAX), f64::from)
}

fn average(old: f64, sample: f64) -> f64 {
    if old == 0.0 {
        sample
    } else {
        old * (1.0 - NEW) + sample * NEW
    }
}

impl AutoLevel {
    pub(crate) fn new(base: i32) -> Self {
        Self {
            base,
            link_rate: 0.0,
            ratio: 6.0,
            speed_4: 0.0,
            waited: None,
        }
    }

    /// A write that waited for the socket: `bytes` went out in `elapsed`.
    pub(crate) fn waited(&mut self, bytes: usize, elapsed: Duration) {
        self.waited = Some(hybrid_platform::time::now());
        if elapsed >= MIN_WAIT {
            self.link_rate = average(self.link_rate, float(bytes) / elapsed.as_secs_f64());
        }
    }

    /// A large frame compressed at `level`: `raw` bytes into `compressed` in `elapsed`.
    pub(crate) fn compressed(
        &mut self,
        level: i32,
        raw: usize,
        compressed: usize,
        elapsed: Duration,
    ) {
        if compressed > 0 {
            self.ratio = average(self.ratio, float(raw) / float(compressed));
        }
        let seconds = elapsed.as_secs_f64();
        if seconds > 0.0 {
            self.speed_4 = average(self.speed_4, float(raw) / seconds / speed_vs_4(level));
        }
    }

    /// The level for a large frame now: a slower one than the base only while the link is the
    /// bottleneck and the level keeps well ahead of it.
    pub(crate) fn level(&self) -> Option<i32> {
        let bound = self.waited.is_some_and(|t| t.elapsed() < LINK_BOUND_FOR);
        if !bound || self.link_rate == 0.0 || self.speed_4 == 0.0 {
            return None;
        }
        let link = self.link_rate * self.ratio;
        LEVELS
            .iter()
            .find(|&&(level, speed)| level > self.base && self.speed_4 * speed >= HEADROOM * link)
            .map(|&(level, _)| level)
    }

    /// The level of everything else.
    pub(crate) fn base(&self) -> i32 {
        self.base
    }
}
