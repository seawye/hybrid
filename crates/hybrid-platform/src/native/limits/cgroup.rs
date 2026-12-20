//! Reading the limits of the process's cgroup (v2, and v1 as found in older containers).

use std::path::{Path, PathBuf};

use crate::limits::HeldMemory;

const ROOT: &str = "/sys/fs/cgroup";

/// The process's cgroup v2 directory and its ancestors up to the mount root.
fn v2_dirs() -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string("/proc/self/cgroup") else {
        return Vec::new();
    };
    let Some(path) = text.lines().find_map(|l| l.strip_prefix("0::")) else {
        return Vec::new();
    };
    let mut dir = Path::new(ROOT).join(path.trim_start_matches('/'));
    let mut dirs = Vec::new();
    loop {
        dirs.push(dir.clone());
        if dir == Path::new(ROOT) || !dir.pop() || !dir.starts_with(ROOT) {
            break;
        }
    }
    dirs
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
}

/// The smallest CPU quota in cores along the cgroup path.
pub(super) fn cpu_quota() -> Option<f64> {
    let v2 = v2_dirs()
        .iter()
        .filter_map(|dir| {
            let text = read(&dir.join("cpu.max"))?;
            let mut parts = text.split_whitespace();
            let quota: f64 = parts.next()?.parse().ok()?;
            let period: f64 = parts.next()?.parse().ok()?;
            (period > 0.0).then(|| quota / period)
        })
        .reduce(f64::min);
    v2.or_else(|| {
        let dir = Path::new(ROOT).join("cpu");
        let quota: f64 = read(&dir.join("cpu.cfs_quota_us"))?.parse().ok()?;
        let period: f64 = read(&dir.join("cpu.cfs_period_us"))?.parse().ok()?;
        (quota > 0.0 && period > 0.0).then(|| quota / period)
    })
}

/// The cgroup v2 directory with the smallest memory limit along the path, found once
/// (the cgroup of a process does not change while it runs).
fn limiting_dir() -> Option<&'static Path> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        v2_dirs()
            .into_iter()
            .filter_map(|dir| {
                let limit = ["memory.max", "memory.high"]
                    .iter()
                    .filter_map(|f| read(&dir.join(f))?.parse::<u64>().ok())
                    .min()?;
                Some((limit, dir))
            })
            .min_by_key(|(limit, _)| *limit)
            .map(|(_, dir)| dir)
    })
    .as_deref()
}

/// The memory the limiting cgroup holds itself: its own `anon` + `shmem` and its
/// `file_mapped` (v1 `total_rss` + `total_shmem`, `total_mapped_file`) of its `memory.stat`.
pub(super) fn held_memory() -> Option<HeldMemory> {
    let (stat, keys) = if let Some(dir) = limiting_dir() {
        (
            read(&dir.join("memory.stat"))?,
            ["anon", "shmem", "file_mapped"],
        )
    } else {
        v1_limit()?;
        (
            read(Path::new("/sys/fs/cgroup/memory/memory.stat"))?,
            ["total_rss", "total_shmem", "total_mapped_file"],
        )
    };
    let value = |key: &str| {
        stat.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
            .and_then(|v| v.trim().parse::<u64>().ok())
    };
    Some(HeldMemory {
        own: value(keys[0])? + value(keys[1]).unwrap_or(0),
        mapped: value(keys[2]).unwrap_or(0),
    })
}

/// The smallest memory limit in bytes along the cgroup path (`memory.max`, or
/// `memory.high` when lower).
pub(super) fn memory_limit() -> Option<u64> {
    let v2 = v2_dirs()
        .iter()
        .flat_map(|dir| ["memory.max", "memory.high"].map(|f| dir.join(f)))
        .filter_map(|file| read(&file)?.parse::<u64>().ok())
        .min();
    v2.or_else(v1_limit)
}

/// The cgroup v1 memory limit in bytes, if any.
fn v1_limit() -> Option<u64> {
    let limit: u64 = read(Path::new("/sys/fs/cgroup/memory/memory.limit_in_bytes"))?
        .parse()
        .ok()?;
    // v1 reports "no limit" as a huge number.
    (limit < 1 << 60).then_some(limit)
}
