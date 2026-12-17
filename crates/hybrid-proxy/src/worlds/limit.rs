//! `max-changes-per-hour`: how often a player may create and delete a world, both counted
//! together over the last hour. Nothing is kept while the limit is off.

use hybrid_protocol::text::Component;
use hybrid_protocol::text::style;
use hybrid_protocol::types::Uuid;

use super::command::Outcome;
use super::text::err;
use super::{Book, Worlds, now_secs};

/// The window the limit counts in, in seconds.
pub(super) const HOUR: u64 = 3600;
/// From this change within the hour on, the player is told how many are left.
const WARN_FROM: usize = 3;

/// What a player is told after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Notice {
    /// This many changes are left this hour.
    Left(usize),
    /// None are left: the next is possible in this many minutes.
    Wait(u64),
}

/// Drops the changes older than an hour.
pub(super) fn prune(times: &mut Vec<u64>, now: u64) {
    times.retain(|t| now.saturating_sub(*t) < HOUR);
}

/// Minutes until another change is allowed, if `max` changes within the hour are reached.
pub(super) fn wait(times: &mut Vec<u64>, max: usize, now: u64) -> Option<u64> {
    prune(times, now);
    if max == 0 || times.len() < max {
        return None;
    }
    times.sort_unstable();
    // The change whose expiry brings the count below `max`.
    let free_at = times
        .get(times.len().saturating_sub(max))?
        .saturating_add(HOUR);
    Some(free_at.saturating_sub(now).div_ceil(60).max(1))
}

/// Notes a change at `now`; what to tell the player, from the third change on.
pub(super) fn record(times: &mut Vec<u64>, max: usize, now: u64) -> Option<Notice> {
    if max == 0 {
        return None;
    }
    prune(times, now);
    times.push(now);
    let count = times.len();
    if count < WARN_FROM.min(max) {
        return None;
    }
    match max.saturating_sub(count) {
        0 => wait(times, max, now).map(Notice::Wait),
        left => Some(Notice::Left(left)),
    }
}

fn wide(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// `n` and `one` or `many`.
fn count(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Worlds {
    /// `Err` with the answer if `owner` may not create or delete a world now.
    pub(super) fn may_change(&self, state: &mut Book, owner: Uuid) -> Result<(), Outcome> {
        let max = self.settings().max_changes_per_hour;
        let Some(times) = state.changes.get_mut(&owner) else {
            return Ok(());
        };
        match wait(times, max, now_secs()) {
            None => Ok(()),
            Some(minutes) => Err(err(&[
                "You can create or delete a world ",
                &count(wide(max), "time", "times"),
                " an hour. Please wait ",
                &count(minutes, "minute", "minutes"),
                ".",
            ])),
        }
    }

    /// Notes that `owner` created or deleted a world; the note to show, if any.
    pub(super) fn changed(&self, state: &mut Book, owner: Uuid) -> Option<Component> {
        let max = self.settings().max_changes_per_hour;
        if max == 0 {
            return None;
        }
        let times = state.changes.entry(owner).or_default();
        let text = match record(times, max, now_secs())? {
            Notice::Left(left) => format!(
                "You can create or delete a world {} more this hour, then you have to wait.",
                count(wide(left), "time", "times")
            ),
            Notice::Wait(minutes) => format!(
                "That was your last world change this hour: the next is possible in {}.",
                count(minutes, "minute", "minutes")
            ),
        };
        Some(style::colored(text, style::WARNING))
    }
}
