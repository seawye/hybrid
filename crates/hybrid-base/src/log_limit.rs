//! The limit of the warnings one client can cause: packets that are refused with a warning come
//! as often as the client sends them.

use std::fmt;

use hybrid_platform::time::{Duration, Instant};

/// Time between two lines of the same warning.
const INTERVAL: Duration = Duration::from_secs(1);

/// The warnings one client caused lately: each is logged at most once per second, the rest is
/// counted. A client that causes none costs an empty list.
#[derive(Clone, Debug, Default)]
pub struct LogLimit(Vec<Entry>);

#[derive(Clone, Debug)]
struct Entry {
    what: &'static str,
    /// When its last line was logged.
    logged: Instant,
    /// How often it came since.
    held: u32,
}

impl LogLimit {
    /// Logs `line`, unless the warning `what` was logged within the last second: then it is
    /// counted for the next line of [`Self::flush`], which names it by `what`.
    pub fn warn(&mut self, what: &'static str, line: fmt::Arguments<'_>) {
        if self.admit(what, hybrid_platform::time::now()) {
            log::warn!("{line}");
        }
    }

    /// Logs the counts whose second is over. Called every tick.
    pub fn flush(&mut self) {
        if !self.0.is_empty() {
            self.due(hybrid_platform::time::now(), |what, held| {
                log::warn!("{what} ({held} more times in the last second)");
            });
        }
    }

    fn admit(&mut self, what: &'static str, now: Instant) -> bool {
        match self.0.iter_mut().find(|e| e.what == what) {
            Some(e) if e.held > 0 || now.saturating_duration_since(e.logged) < INTERVAL => {
                e.held = e.held.saturating_add(1);
                false
            }
            Some(e) => {
                e.logged = now;
                true
            }
            None => {
                self.0.push(Entry {
                    what,
                    logged: now,
                    held: 0,
                });
                true
            }
        }
    }

    fn due(&mut self, now: Instant, mut line: impl FnMut(&'static str, u32)) {
        self.0.retain_mut(|e| {
            if now.saturating_duration_since(e.logged) < INTERVAL {
                return true;
            }
            if e.held == 0 {
                return false;
            }
            line(e.what, e.held);
            e.logged = now;
            e.held = 0;
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_is_logged_once_per_second_and_the_rest_counted() {
        let mut limit = LogLimit::default();
        let start = hybrid_platform::time::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(limit.admit("a", at(0)));
        assert!(limit.admit("b", at(0)), "another warning");
        let mut lines = Vec::new();
        for ms in (10..2500).step_by(10) {
            assert!(!limit.admit("a", at(ms)));
            limit.due(at(ms), |what, held| lines.push((what, held)));
        }
        assert_eq!(lines, [("a", 100), ("a", 100)]);
        limit.due(at(3500), |what, held| lines.push((what, held)));
        assert_eq!(lines.last(), Some(&("a", 49)));
        limit.due(at(4500), |_, _| panic!("nothing held"));
        assert!(limit.0.is_empty());
        assert!(limit.admit("a", at(4500)));
    }
}
