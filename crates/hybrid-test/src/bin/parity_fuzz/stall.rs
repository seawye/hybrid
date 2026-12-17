//! The guard against a scenario that never finishes on either side: a Hybrid run or a
//! Vanilla recording that hangs (a loop without end, a tick that takes hours, a recorder JVM
//! that stops answering) ends the whole fuzz run loudly with exit code 3, like a side that does
//! not run, instead of waiting forever without output.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

/// The longest a scenario's Hybrid runs (all profiles, shrinking excluded) or its Vanilla
/// recording may take; the scenarios run a few hundred ticks at most, in seconds.
pub(crate) const SCENARIO_LIMIT: Duration = Duration::from_mins(15);

/// Watches one scenario while it lives; dropping it ends the watch.
pub(crate) struct Watch {
    _done: Sender<()>,
}

/// Starts watching scenario `name` on `side` (Hybrid or Vanilla) for `limit`.
pub(crate) fn watch(name: &str, limit: Duration, side: &'static str) -> Watch {
    let (done, finished) = mpsc::channel::<()>();
    let watched = name.to_owned();
    let spawned = std::thread::Builder::new()
        .name("parity-fuzz watch".to_owned())
        .spawn(move || {
            if finished.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                eprintln!(
                    "FAILED: {watched} did not finish in {side} within {} s: the run hangs",
                    limit.as_secs()
                );
                std::process::exit(3);
            }
        });
    if let Err(e) = spawned {
        eprintln!("parity-fuzz: cannot watch {name}: {e}");
    }
    Watch { _done: done }
}
