//! The generation jobs running and the heap bytes of the chunk copies they work on
//! (`hybrid memory`): a step works on copies of its chunks' sections (a feature step on the
//! nine chunks of its area), which the chunks' own count does not see until the results are
//! back. Two counters, touched once per job and once per copied chunk.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Default)]
pub(super) struct InFlight {
    jobs: AtomicUsize,
    bytes: AtomicUsize,
}

impl InFlight {
    /// Counts a job until the returned guard drops.
    pub(super) fn start(&self) -> Job<'_> {
        self.jobs.fetch_add(1, Ordering::Relaxed);
        Job {
            flight: self,
            bytes: Cell::new(0),
        }
    }

    /// The jobs running and the bytes of their chunk copies.
    pub(super) fn get(&self) -> (usize, usize) {
        (
            self.jobs.load(Ordering::Relaxed),
            self.bytes.load(Ordering::Relaxed),
        )
    }
}

/// One running job of [`InFlight`].
pub(super) struct Job<'a> {
    flight: &'a InFlight,
    /// What this job added to the bytes.
    bytes: Cell<usize>,
}

impl Job<'_> {
    /// Counts a chunk copy of `bytes` until the job ends.
    pub(super) fn hold(&self, bytes: usize) {
        self.bytes.set(self.bytes.get() + bytes);
        self.flight.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        self.flight.jobs.fetch_sub(1, Ordering::Relaxed);
        self.flight
            .bytes
            .fetch_sub(self.bytes.get(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::InFlight;

    #[test]
    fn a_job_counts_until_it_ends() {
        let flight = InFlight::default();
        {
            let job = flight.start();
            job.hold(100);
            job.hold(20);
            let _other = flight.start();
            assert_eq!(flight.get(), (2, 120));
        }
        assert_eq!(flight.get(), (0, 0));
    }
}
