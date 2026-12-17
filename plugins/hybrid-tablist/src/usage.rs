//! Memory and CPU use of the server, read from its control group (cgroup v2: what a service
//! manager or container limits) or, without one, from the process (`/proc/self`). Elsewhere than
//! on Linux the files do not exist and every reading is `None`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CGROUP_ROOT: &str = "/sys/fs/cgroup";
/// Clock ticks per second of `/proc/<pid>/stat` (`USER_HZ`, 100 on every Linux platform).
const USER_HZ: u64 = 100;

/// Where the numbers come from, found once at the start.
#[derive(Debug)]
pub(crate) struct Source {
    /// The server's own control group with a memory controller; `None`: the process alone.
    cgroup: Option<PathBuf>,
}

/// CPU time used so far, and when it was read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    cpu_usec: u64,
    at: Instant,
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// The value of `key` in a `key value` per line file (`memory.stat`, `cpu.stat`).
fn stat(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(' ')?;
        (k == key).then(|| v.trim().parse().ok()).flatten()
    })
}

impl Source {
    /// The control group of this process (`0::<path>` of `/proc/self/cgroup`) when it accounts
    /// memory; the root of a cgroup namespace (a container) does not.
    pub(crate) fn find() -> Source {
        let cgroup = read(Path::new("/proc/self/cgroup"))
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("0::").map(str::to_owned))
            })
            .map(|p| Path::new(CGROUP_ROOT).join(p.trim().trim_start_matches('/')))
            .filter(|dir| dir.join("memory.current").is_file());
        Source { cgroup }
    }

    /// Memory in use in bytes and the tightest limit, if any. The control group's memory
    /// without its inactive file cache (what the kernel would reclaim first), against the
    /// lowest `memory.max` of it and its parents; else the resident memory of the process.
    pub(crate) fn memory(&self) -> Option<(u64, Option<u64>)> {
        if let Some(dir) = &self.cgroup {
            let current: u64 = read(&dir.join("memory.current"))?.trim().parse().ok()?;
            let inactive = read(&dir.join("memory.stat"))
                .and_then(|t| stat(&t, "inactive_file"))
                .unwrap_or(0);
            let limit = self
                .ancestors()
                .filter_map(|d| read(&d.join("memory.max"))?.trim().parse::<u64>().ok())
                .min();
            return Some((current.saturating_sub(inactive), limit));
        }
        let status = read(Path::new("/proc/self/status"))?;
        let kib: u64 = status
            .lines()
            .find_map(|l| l.strip_prefix("VmRSS:"))?
            .trim()
            .trim_end_matches("kB")
            .trim()
            .parse()
            .ok()?;
        Some((kib * 1024, None))
    }

    /// The CPU time used so far.
    pub(crate) fn sample(&self) -> Option<Sample> {
        let cpu_usec = if let Some(dir) = &self.cgroup {
            stat(&read(&dir.join("cpu.stat"))?, "usage_usec")?
        } else {
            let text = read(Path::new("/proc/self/stat"))?;
            // After the name in parentheses: state, ppid, ..., utime (12th), stime (13th).
            let mut fields = text.rsplit_once(')')?.1.split_whitespace().skip(11);
            let user: u64 = fields.next()?.parse().ok()?;
            let system: u64 = fields.next()?.parse().ok()?;
            (user + system) * (1_000_000 / USER_HZ)
        };
        Some(Sample {
            cpu_usec,
            at: Instant::now(),
        })
    }

    /// The cores the server may use: the lowest CPU quota (`cpu.max`) of its control group and
    /// its parents, else the machine's.
    pub(crate) fn cores(&self) -> f64 {
        let machine = std::thread::available_parallelism()
            .ok()
            .and_then(|n| u32::try_from(n.get()).ok())
            .map_or(1.0, f64::from);
        self.ancestors()
            .filter_map(|d| {
                let text = read(&d.join("cpu.max"))?;
                let (quota, period) = text.trim().split_once(' ')?;
                let quota: f64 = quota.parse().ok()?;
                let period: f64 = period.parse().ok()?;
                (period > 0.0).then_some(quota / period)
            })
            .fold(machine, f64::min)
    }

    /// The control group and its parents up to the root (none without a control group).
    fn ancestors(&self) -> impl Iterator<Item = &Path> {
        self.cgroup
            .as_deref()
            .into_iter()
            .flat_map(Path::ancestors)
            .take_while(|d| d.starts_with(CGROUP_ROOT) && *d != Path::new(CGROUP_ROOT))
    }
}

/// Cores in use on average between two samples; `None` when the second is not later.
pub(crate) fn cpu_between(old: Sample, new: Sample) -> Option<f64> {
    let seconds = new.at.checked_duration_since(old.at)?.as_secs_f64();
    let used = new.cpu_usec.checked_sub(old.cpu_usec)?;
    (seconds > 0.0).then(|| Duration::from_micros(used).as_secs_f64() / seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_files_are_read_by_key() {
        let text = "usage_usec 1234\nuser_usec 1000\n";
        assert_eq!(stat(text, "usage_usec"), Some(1234));
        assert_eq!(stat(text, "user"), None);
    }

    #[test]
    fn cpu_is_cores_over_wall_time() {
        let at = Instant::now();
        let old = Sample { cpu_usec: 0, at };
        let new = Sample {
            cpu_usec: 3_000_000,
            at: at + Duration::from_secs(2),
        };
        assert_eq!(cpu_between(old, new), Some(1.5));
        assert_eq!(cpu_between(new, old), None);
    }
}
