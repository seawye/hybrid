//! What a listener does when `accept` fails: waits longer the longer it keeps failing, and
//! logs a lasting failure (a broken listener, no file descriptors left) only now and then.

use std::io;
use std::time::Duration;

/// The wait after the first failure; it doubles with each further one.
const FIRST_WAIT: Duration = Duration::from_millis(50);
/// The longest wait between two attempts.
const MAX_WAIT: Duration = Duration::from_secs(2);

/// The failures of one accept loop in a row.
#[derive(Debug, Default)]
pub struct AcceptRetry {
    failures: u32,
}

impl AcceptRetry {
    /// A connection was accepted: the next failure starts over.
    pub fn succeeded(&mut self) {
        self.failures = 0;
    }

    /// `accept` of `what` failed with `error`: logs it at `level` on the 1st, 2nd, 4th, 8th, ...
    /// failure in a row and waits before the next attempt.
    pub async fn failed(&mut self, what: &str, level: log::Level, error: &io::Error) {
        tokio::time::sleep(self.record(what, level, error)).await;
    }

    /// Counts a failure, logs it when due; the wait before the next attempt.
    fn record(&mut self, what: &str, level: log::Level, error: &io::Error) -> Duration {
        self.failures = self.failures.saturating_add(1);
        if self.failures.is_power_of_two() {
            match self.failures {
                1 => log::log!(level, "{what} accept failed: {error}"),
                n => log::log!(level, "{what} accept failed {n} times in a row: {error}"),
            }
        }
        let doublings = self.failures.saturating_sub(1).min(16);
        FIRST_WAIT
            .saturating_mul(1_u32.checked_shl(doublings).unwrap_or(u32::MAX))
            .min(MAX_WAIT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_grow_to_the_limit_and_start_over() {
        let mut retry = AcceptRetry::default();
        let error = io::Error::from(io::ErrorKind::InvalidInput);
        let waits: Vec<_> = (0..8)
            .map(|_| retry.record("Test", log::Level::Debug, &error))
            .collect();
        assert_eq!(waits.first(), Some(&FIRST_WAIT));
        assert_eq!(waits.get(1), Some(&(FIRST_WAIT * 2)));
        assert_eq!(waits.last(), Some(&MAX_WAIT));
        retry.succeeded();
        assert_eq!(retry.record("Test", log::Level::Debug, &error), FIRST_WAIT);
    }
}
