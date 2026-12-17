//! Progress lines for the downloads of the first start (Mojang's server jar, the Open Bukkit Layer,
//! the Java runtime), so a slow download never looks like a hung server.

use hybrid_platform::time::{Duration, Instant};
use std::io::Read;

/// Time between two progress lines of one download.
const EVERY: Duration = Duration::from_secs(5);

/// A reader that logs how far the download it reads has come: a debug line when it starts (with
/// the size, if known), at most one every few seconds while it runs, and one when it ends (a
/// debug line for a [`quiet`](Progress::quiet) download, whose caller logs the result).
#[derive(Debug)]
pub struct Progress<R> {
    inner: R,
    what: String,
    total: Option<u64>,
    done: u64,
    started: Instant,
    last: Instant,
    finished: bool,
    end: log::Level,
}

impl<R: Read> Progress<R> {
    /// Wraps the body `inner` of the download `what` (e.g. "Eclipse Temurin 25"), `total`
    /// bytes long if known.
    pub fn new(inner: R, what: impl Into<String>, total: Option<u64>) -> Progress<R> {
        let what = what.into();
        match total {
            Some(total) => log::debug!("Downloading {what} ({})", megabytes(total)),
            None => log::debug!("Downloading {what}"),
        }
        let now = hybrid_platform::time::now();
        Progress {
            inner,
            what,
            total,
            done: 0,
            started: now,
            last: now,
            finished: false,
            end: log::Level::Info,
        }
    }

    /// Logs the end of the download at debug level only: the caller's own line says it is done.
    #[must_use]
    pub fn quiet(mut self) -> Progress<R> {
        self.end = log::Level::Debug;
        self
    }

    fn report(&mut self) {
        let now = hybrid_platform::time::now();
        if now.duration_since(self.last) < EVERY {
            return;
        }
        self.last = now;
        let speed = speed(self.done, now.duration_since(self.started));
        match self.total.filter(|&t| t > 0) {
            Some(total) => log::info!(
                "Downloading {}: {}% ({} of {}, {speed})",
                self.what,
                self.done.saturating_mul(100) / total,
                megabytes(self.done),
                megabytes(total)
            ),
            None => log::info!(
                "Downloading {}: {} ({speed})",
                self.what,
                megabytes(self.done)
            ),
        }
    }

    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let took = self.started.elapsed();
        log::log!(
            self.end,
            "Downloaded {} ({} in {:.1} s, {})",
            self.what,
            megabytes(self.done),
            took.as_secs_f64(),
            speed(self.done, took)
        );
    }
}

impl<R: Read> Read for Progress<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n == 0 && !buf.is_empty() {
            self.finish();
        } else {
            self.done += n as u64;
            if self.total.is_some_and(|t| self.done >= t) {
                self.finish();
            } else {
                self.report();
            }
        }
        Ok(n)
    }
}

/// `bytes` as megabytes with one decimal.
fn megabytes(bytes: u64) -> String {
    let tenths = bytes / 100_000;
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

fn speed(bytes: u64, took: Duration) -> String {
    let per_second = u128::from(bytes) * 1000 / took.as_millis().max(1);
    format!(
        "{}/s",
        megabytes(u64::try_from(per_second).unwrap_or(u64::MAX))
    )
}
