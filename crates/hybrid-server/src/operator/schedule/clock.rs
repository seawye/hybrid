//! When a scheduled task runs next: its `when` in local wall-clock time of the schedule's time
//! zone, through daylight saving changes (cron's rules: a skipped time of a fixed task runs an
//! hour later, a repeated hour runs fixed tasks once and intervals twice).

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::{AmbiguousOffset, TimeZone};
use hybrid_config::schedule::When;

/// Days looked ahead for a next run; a `when` without one in this time never runs.
const SEARCH_DAYS: u32 = 8 * 366;

/// The time zone of `schedule.timezone` (empty: the system's), with a warning when the name
/// is unknown (then the system's).
pub(crate) fn zone(name: &str) -> (TimeZone, Option<String>) {
    if name.is_empty() {
        return (TimeZone::system(), None);
    }
    match TimeZone::get(name) {
        Ok(tz) => (tz, None),
        Err(e) => (
            TimeZone::system(),
            Some(format!(
                "schedule.timezone {name:?} is unknown ({e}); using the system's time zone"
            )),
        ),
    }
}

/// The name of a time zone: its IANA name, else its offset now.
pub(crate) fn zone_name(tz: &TimeZone) -> String {
    tz.iana_name()
        .map_or_else(|| tz.to_offset(Timestamp::now()).to_string(), str::to_owned)
}

/// The first time after `after` that `when` runs; `None` if none comes in eight years.
pub(crate) fn next_after(when: &When, tz: &TimeZone, after: Timestamp) -> Option<Timestamp> {
    let mut date = tz.to_datetime(after).date().yesterday().ok()?;
    for _ in 0..SEARCH_DAYS {
        let weekday = u8::try_from(date.weekday().to_sunday_zero_offset()).unwrap_or(0);
        let (month, day) = (
            u8::try_from(date.month()).unwrap_or(0),
            u8::try_from(date.day()).unwrap_or(0),
        );
        if when.day_matches(month, day, weekday) {
            // A time a gap moved may come after a later one: the earliest of the day counts.
            let mut best: Option<Timestamp> = None;
            for minute in when.minutes() {
                let (hour, minute) = (minute / 60, minute % 60);
                let dt = date.at(
                    i8::try_from(hour).unwrap_or(0),
                    i8::try_from(minute).unwrap_or(0),
                    0,
                    0,
                );
                for at in instants(tz, dt, when.repeats()).into_iter().flatten() {
                    if at > after && best.is_none_or(|b| at < b) {
                        best = Some(at);
                    }
                }
            }
            if best.is_some() {
                return best;
            }
        }
        date = date.tomorrow().ok()?;
    }
    None
}

/// The instants of the local time `dt`: one, none (skipped, for repeating tasks), two (a
/// repeated hour, for repeating tasks).
fn instants(tz: &TimeZone, dt: DateTime, repeats: bool) -> [Option<Timestamp>; 2] {
    match tz.to_ambiguous_timestamp(dt).offset() {
        AmbiguousOffset::Unambiguous { offset } => [offset.to_timestamp(dt).ok(), None],
        // The offset before the gap puts the time after it: 02:30 becomes 03:30.
        AmbiguousOffset::Gap { before, .. } => [
            (!repeats).then(|| before.to_timestamp(dt).ok()).flatten(),
            None,
        ],
        AmbiguousOffset::Fold { before, after } => [
            before.to_timestamp(dt).ok(),
            repeats.then(|| after.to_timestamp(dt).ok()).flatten(),
        ],
    }
}

/// `at` in local time, short: `04:00` today, `Mon 04:00` within a week, else `7 Dec 04:00`.
pub(crate) fn short_text(at: Timestamp, tz: &TimeZone, now: Timestamp) -> String {
    let zoned = at.to_zoned_datetime(tz.clone());
    let today = tz.to_datetime(now).date();
    let days = (zoned.date() - today).get_days();
    let format = match days {
        0 => "%H:%M",
        1..=6 => "%a %H:%M",
        _ => "%-d %b %Y %H:%M",
    };
    zoned.strftime(format).to_string()
}

/// `at` in local time with date and zone: `Sun 2026-12-06 04:00 CET`.
pub(crate) fn full_text(at: Timestamp, tz: &TimeZone) -> String {
    at.to_zoned_datetime(tz.clone())
        .strftime("%a %Y-%m-%d %H:%M %Z")
        .to_string()
}

/// `in 4h 20m`: whole minutes from one hour on, seconds below.
pub(crate) fn until_text(at: Timestamp, now: Timestamp) -> String {
    let secs = u64::try_from(at.as_second().saturating_sub(now.as_second())).unwrap_or(0);
    let secs = if secs >= 3600 {
        secs.div_ceil(60) * 60
    } else {
        secs
    };
    crate::operator::restart::duration_text(secs)
}
