//! The clocks: the monotonic clock of timings and deadlines and the wall clock of timestamps
//! and seeds (Java's `System.nanoTime` and `System.currentTimeMillis`).
//!
//! The types are std's on every target (std implements them for each); the backend is the
//! source of the time. The core reads the clocks only through [`now`] and [`wall`], never
//! through `Instant::now` or `SystemTime::now`, so a target or a test can bring its own source.

pub use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use std::sync::OnceLock;

use jiff::Timestamp;
use jiff::tz::TimeZone;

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

/// The system's time zone, read once (Java's `ZoneId.systemDefault()`, fixed at start).
fn local_zone() -> &'static TimeZone {
    static ZONE: OnceLock<TimeZone> = OnceLock::new();
    ZONE.get_or_init(TimeZone::system)
}

/// How many seconds the system's time zone is ahead of UTC at Unix time `secs`; 0 outside
/// the supported range.
pub fn local_offset(secs: i64) -> i32 {
    offset_in(local_zone(), secs)
}

/// The short name of the system's time zone at Unix time `secs` (`z` of a Java date format,
/// `CET`, `CEST`, `UTC`).
pub fn local_zone_name(secs: i64) -> String {
    Timestamp::from_second(secs).map_or_else(
        |_| "UTC".to_owned(),
        |t| local_zone().to_offset_info(t).abbreviation().to_owned(),
    )
}

fn offset_in(zone: &TimeZone, secs: i64) -> i32 {
    Timestamp::from_second(secs).map_or(0, |t| zone.to_offset(t).seconds())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_follow_the_zone_rules() {
        let berlin = TimeZone::get("Europe/Berlin").unwrap_or(TimeZone::UTC);
        // 2026-12-19 21:45:53 UTC and 2026-07-01 12:00:00 UTC.
        assert_eq!(offset_in(&berlin, 1_797_716_753), 3600);
        assert_eq!(offset_in(&berlin, 1_782_907_200), 7200);
        assert_eq!(offset_in(&TimeZone::UTC, 1_797_716_753), 0);
        assert_eq!(local_offset(0), offset_in(&TimeZone::system(), 0));
    }
}
