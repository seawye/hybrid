//! The figures of the process: `/proc` on Linux, `proc_pidinfo` and `getrusage` on macOS,
//! `GetProcessMemoryInfo` and `GetProcessTimes` on Windows.
#![allow(
    clippy::cast_precision_loss,
    reason = "CPU times in seconds: the tick counts stay far below 2^52"
)]

#[cfg(windows)]
use std::time::Duration;

use crate::limits::ProcessStats;

#[cfg(target_os = "linux")]
/// Resident memory in transparent huge pages in bytes (Linux: `AnonHugePages`); `None` where
/// the system does not tell. Walks the process's page tables, only on demand.
pub(super) fn huge_page_memory() -> Option<u64> {
    let rollup = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    rollup
        .lines()
        .find_map(|line| line.strip_prefix("AnonHugePages:"))
        .and_then(|kib| kib.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        .map(|kib| kib << 10)
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) fn process() -> ProcessStats {
    let mut stats = std::fs::read_to_string("/proc/self/status")
        .map(|s| parse_status(&s))
        .unwrap_or_default();
    let ticks = clock_ticks_per_second();
    stats.cpu_seconds = std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|s| parse_stat_ticks(&s))
        .filter(|_| ticks > 0)
        .map(|t| t as f64 / ticks as f64);
    stats
}

#[cfg(target_os = "macos")]
pub(super) fn process() -> ProcessStats {
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_taskinfo>()).unwrap_or(0);
    // SAFETY: both are plain C structs for which all zero bytes are valid; `task` is a writable
    // buffer of `size` bytes for the `PROC_PIDTASKINFO` record and `usage` a writable rusage.
    let (task, read, usage, used) = unsafe {
        let (mut task, mut usage): (libc::proc_taskinfo, libc::rusage) =
            (std::mem::zeroed(), std::mem::zeroed());
        let read = libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            (&raw mut task).cast(),
            size,
        );
        let used = libc::getrusage(libc::RUSAGE_SELF, &raw mut usage);
        (task, read, usage, used)
    };
    let task = (size > 0 && read == size).then_some(task);
    let usage = (used == 0).then_some(usage);
    let seconds = |t: libc::timeval| t.tv_sec as f64 + f64::from(t.tv_usec) / 1e6;
    ProcessStats {
        rss: task.map(|t| t.pti_resident_size).filter(|&r| r > 0),
        owned: None,
        // `ru_maxrss` is in bytes on macOS.
        peak: usage
            .and_then(|u| u64::try_from(u.ru_maxrss).ok())
            .filter(|&p| p > 0),
        threads: task.and_then(|t| u64::try_from(t.pti_threadnum).ok()),
        cpu_seconds: usage.map(|u| seconds(u.ru_utime) + seconds(u.ru_stime)),
    }
}

#[cfg(windows)]
pub(super) fn process() -> ProcessStats {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).unwrap_or(0);
    // SAFETY: a plain C struct for which all zero bytes are valid; the pseudo handle of the
    // own process needs no closing; `counters` is writable and `size` bytes long.
    let (counters, ok) = unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        counters.cb = size;
        let ok = GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, size);
        (counters, ok)
    };
    let memory = (ok != 0).then_some(counters);
    let empty = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (empty, empty, empty, empty);
    // SAFETY: all four are valid, writable FILETIMEs.
    let times = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    } != 0;
    // FILETIME counts 100-nanosecond units.
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    ProcessStats {
        rss: memory.map(|m| m.WorkingSetSize as u64).filter(|&r| r > 0),
        owned: None,
        peak: memory
            .map(|m| m.PeakWorkingSetSize as u64)
            .filter(|&p| p > 0),
        threads: None,
        cpu_seconds: times.then(|| {
            Duration::from_nanos((ticks(kernel) + ticks(user)).saturating_mul(100)).as_secs_f64()
        }),
    }
}

/// `sysconf(_SC_CLK_TCK)`: the unit of the CPU times in `/proc/self/stat`.
#[cfg(all(unix, not(target_os = "macos")))]
#[allow(
    clippy::useless_conversion,
    reason = "`c_long` is `i32` on 32-bit targets"
)]
fn clock_ticks_per_second() -> i64 {
    nix::unistd::sysconf(nix::unistd::SysconfVar::CLK_TCK)
        .ok()
        .flatten()
        .map_or(0, i64::from)
}

/// `VmRSS`, `VmHWM` and `Threads` of `/proc/self/status`.
#[cfg(not(any(target_os = "macos", windows)))]
fn parse_status(text: &str) -> ProcessStats {
    let mut stats = ProcessStats::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let number = || value.split_whitespace().next()?.parse::<u64>().ok();
        match key {
            "VmRSS" => stats.rss = number().map(|kib| kib * 1024),
            "RssAnon" | "RssShmem" => {
                stats.owned = number().map(|kib| stats.owned.unwrap_or(0) + kib * 1024);
            }
            "VmHWM" => stats.peak = number().map(|kib| kib * 1024),
            "Threads" => stats.threads = number(),
            _ => {}
        }
    }
    stats
}

/// `utime + stime` (clock ticks) of `/proc/self/stat`: fields 14 and 15, counted after the
/// command name in parentheses (which may hold spaces).
#[cfg(not(any(target_os = "macos", windows)))]
fn parse_stat_ticks(text: &str) -> Option<u64> {
    let rest = text.get(text.rfind(')')? + 1..)?;
    let mut fields = rest.split_whitespace().skip(11);
    let user = fields.next()?.parse::<u64>().ok()?;
    let system = fields.next()?.parse::<u64>().ok()?;
    Some(user + system)
}

#[cfg(test)]
mod tests {
    #[cfg(not(any(target_os = "macos", windows)))]
    use super::{parse_stat_ticks, parse_status};

    #[test]
    #[cfg(not(any(target_os = "macos", windows)))]
    fn reads_proc_status_and_stat() {
        let status = "Name:\thybrid\nVmHWM:\t  2048 kB\nVmRSS:\t  1024 kB\nRssAnon:\t  600 kB\n\
                      RssFile:\t  400 kB\nRssShmem:\t  24 kB\nThreads:\t17\n";
        let s = parse_status(status);
        assert_eq!(s.rss, Some(1024 * 1024));
        assert_eq!(s.owned, Some(624 * 1024));
        assert_eq!(s.peak, Some(2048 * 1024));
        assert_eq!(s.threads, Some(17));
        let stat = "42 (my server) S 1 42 42 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 17 0";
        assert_eq!(parse_stat_ticks(stat), Some(300));
        assert_eq!(parse_stat_ticks("garbage"), None);
    }

    /// The live process answers on Linux, macOS and Windows (#565).
    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    fn reads_the_live_process() {
        let p = super::process();
        assert!(p.rss.is_some_and(|r| r > 0), "{p:?}");
        assert!(p.peak.is_some_and(|r| r > 0), "{p:?}");
        assert!(p.cpu_seconds.is_some(), "{p:?}");
    }
}
