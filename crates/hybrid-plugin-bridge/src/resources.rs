//! The memory and CPU use of the server process for plugins (`hybrid.server`'s `resources`):
//! a thread of its own reads them once per second, from the first time a plugin asks until the
//! server ends, so no plugin call waits for the system and all plugins share one reading.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hybrid_abi::server::ServerResources;
use hybrid_platform::limits;
use hybrid_platform::time::{Duration, Instant, now};

/// The time between two readings.
const INTERVAL: Duration = Duration::from_secs(1);
/// The CPU use is the average over this many intervals.
const WINDOW: usize = 5;

/// The latest figures; `None` what the platform does not tell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Figures {
    /// Resident memory in bytes.
    memory_used: Option<u64>,
    /// The memory limit of the container, service or job in bytes.
    memory_limit: Option<u64>,
    /// Cores in use on average.
    cpu_used: Option<f64>,
    /// The cores the process may use.
    cpu_cores: Option<f64>,
}

impl Figures {
    /// The figures as plugins get them: -1 for what is not available.
    pub(crate) fn record(self) -> ServerResources {
        let bytes = |v: Option<u64>| v.map_or(-1, |v| i64::try_from(v).unwrap_or(i64::MAX));
        ServerResources {
            size: hybrid_abi::size_of::<ServerResources>(),
            memory_used: bytes(self.memory_used),
            memory_limit: bytes(self.memory_limit),
            cpu_used: self.cpu_used.unwrap_or(-1.0),
            cpu_cores: self.cpu_cores.unwrap_or(-1.0),
        }
    }
}

/// The readings, started by the first [`ResourceUse::latest`].
#[derive(Debug, Default)]
pub(crate) struct ResourceUse {
    latest: Arc<Mutex<Figures>>,
    /// Ends the reading thread when dropped; `None` when the thread could not start.
    reader: OnceLock<Option<Sender<()>>>,
}

impl ResourceUse {
    /// The latest figures; all `None` until the first reading.
    pub(crate) fn latest(&self) -> Figures {
        self.reader.get_or_init(|| start(self.latest.clone()));
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn start(latest: Arc<Mutex<Figures>>) -> Option<Sender<()>> {
    let (end, ended) = channel();
    hybrid_platform::thread::named("Resource use".to_owned())
        .spawn(move || run(&latest, &ended))
        .inspect_err(|e| log::warn!("Plugins cannot read the memory and CPU use: {e}"))
        .ok()
        .map(|_| end)
}

fn run(latest: &Mutex<Figures>, ended: &Receiver<()>) {
    let mut cpu = CpuWindow::default();
    loop {
        let figures = read(&mut cpu);
        *latest.lock().unwrap_or_else(PoisonError::into_inner) = figures;
        if ended.recv_timeout(INTERVAL) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

fn read(cpu: &mut CpuWindow) -> Figures {
    let process = limits::process();
    Figures {
        memory_used: process.rss,
        memory_limit: limits::memory_limit().map(|(bytes, _)| bytes),
        cpu_used: cpu.add(now(), process.cpu_seconds),
        cpu_cores: usable_cores(
            limits::cpu_quota(),
            limits::allowed_cpus().or_else(|| hybrid_platform::thread::cores().map(usize::from)),
        ),
    }
}

/// The quota, at most the CPUs the process may run on.
fn usable_cores(quota: Option<f64>, cpus: Option<usize>) -> Option<f64> {
    let cpus = cpus.and_then(|n| u32::try_from(n).ok()).map(f64::from);
    match (quota, cpus) {
        (Some(quota), Some(cpus)) => Some(quota.min(cpus)),
        (quota, cpus) => quota.or(cpus),
    }
}

/// The CPU time of the process at the last readings.
#[derive(Debug, Default)]
struct CpuWindow(VecDeque<(Instant, f64)>);

impl CpuWindow {
    /// Adds a reading (CPU seconds since the process started) and returns the cores in use on
    /// average since the oldest one kept; `None` for the first and without a reading.
    fn add(&mut self, at: Instant, cpu_seconds: Option<f64>) -> Option<f64> {
        let Some(cpu) = cpu_seconds else {
            self.0.clear();
            return None;
        };
        if self.0.len() > WINDOW {
            self.0.pop_front();
        }
        self.0.push_back((at, cpu));
        let &(since, before) = self.0.front()?;
        let wall = at.duration_since(since).as_secs_f64();
        (wall > 0.0).then(|| (cpu - before).max(0.0) / wall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_platform_does_not_tell_is_not_available() {
        let none = Figures {
            cpu_used: CpuWindow::default().add(now(), None),
            cpu_cores: usable_cores(None, None),
            ..Figures::default()
        }
        .record();
        assert_eq!((none.memory_used, none.memory_limit), (-1, -1));
        assert!(none.cpu_used < 0.0 && none.cpu_cores < 0.0, "{none:?}");
    }

    #[test]
    fn a_fraction_of_a_quota_stays() {
        assert_eq!(usable_cores(Some(2.5), Some(8)), Some(2.5));
        assert_eq!(usable_cores(Some(16.0), Some(8)), Some(8.0));
        assert_eq!(usable_cores(None, Some(8)), Some(8.0));
    }

    #[test]
    fn cpu_use_is_the_average_of_the_last_seconds() {
        let (start, mut cpu) = (now(), CpuWindow::default());
        let mut add = |second, used| cpu.add(start + Duration::from_secs(second), Some(used));
        assert_eq!(add(0, 100.0), None);
        assert_eq!(add(1, 103.0), Some(3.0));
        for second in 2..=6 {
            add(second, 103.0);
        }
        // The busy first second has left the window.
        assert_eq!(add(7, 105.5), Some(0.5));
    }
}
