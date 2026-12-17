//! The clocks: the monotonic clock of timings and deadlines and the wall clock of timestamps
//! and seeds (Java's `System.nanoTime` and `System.currentTimeMillis`).
//!
//! The types are std's on every target (std implements them for each); the backend is the
//! source of the time. The core reads the clocks only through [`now`] and [`wall`], never
//! through `Instant::now` or `SystemTime::now`, so a target or a test can bring its own source.

pub use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::Current;

/// The clocks of a backend.
pub trait Clock {
    /// The monotonic clock.
    fn now() -> Instant;
    /// The wall clock.
    fn wall() -> SystemTime;
}

/// Now on the monotonic clock.
#[inline(always)]
pub fn now() -> Instant {
    <Current as Clock>::now()
}

/// Now on the wall clock.
#[inline(always)]
pub fn wall() -> SystemTime {
    <Current as Clock>::wall()
}

/// Milliseconds since the Unix epoch on the wall clock (Java's `System.currentTimeMillis`);
/// 0 before the epoch.
#[inline]
pub fn wall_millis() -> u64 {
    wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Nanoseconds since the Unix epoch on the wall clock; 0 before the epoch.
#[inline]
pub fn wall_nanos() -> u64 {
    wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
}
