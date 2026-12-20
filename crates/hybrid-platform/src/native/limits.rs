use std::time::Duration;

use super::Native;
use crate::limits::{HeldMemory, Limits, ProcessStats};

#[cfg(target_os = "linux")]
mod cgroup;
#[cfg(target_os = "linux")]
mod proc;
mod process;

impl Limits for Native {
    #[cfg(target_os = "linux")]
    #[inline]
    fn memory_limit() -> Option<(u64, &'static str)> {
        cgroup::memory_limit().map(|limit| (limit, "cgroup memory limit"))
    }

    /// The memory limit of the job object the process runs in (the smaller of its process and
    /// job limit), if any.
    #[cfg(windows)]
    #[inline]
    fn memory_limit() -> Option<(u64, &'static str)> {
        use windows_sys::Win32::System::JobObjects::{
            JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            QueryInformationJobObject,
        };

        let size =
            u32::try_from(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).ok()?;
        // SAFETY: a plain C struct for which all zero bytes are valid. A null handle asks for
        // the job of the calling process; `info` is writable and `size` bytes long. Outside a
        // job the call fails and nothing is written.
        let (info, ok) = unsafe {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            let ok = QueryInformationJobObject(
                std::ptr::null_mut(),
                JobObjectExtendedLimitInformation,
                (&raw mut info).cast(),
                size,
                std::ptr::null_mut(),
            ) != 0;
            (info, ok)
        };
        if !ok {
            return None;
        }
        let flags = info.BasicLimitInformation.LimitFlags;
        let process =
            (flags & JOB_OBJECT_LIMIT_PROCESS_MEMORY != 0).then_some(info.ProcessMemoryLimit);
        let job = (flags & JOB_OBJECT_LIMIT_JOB_MEMORY != 0).then_some(info.JobMemoryLimit);
        process
            .into_iter()
            .chain(job)
            .map(|limit| limit as u64)
            .filter(|&limit| limit > 0)
            .min()
            .map(|limit| (limit, "job object memory limit"))
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    #[inline]
    fn memory_limit() -> Option<(u64, &'static str)> {
        None
    }

    #[inline]
    fn limited_memory() -> Option<HeldMemory> {
        #[cfg(target_os = "linux")]
        return cgroup::held_memory();
        #[cfg(not(target_os = "linux"))]
        None
    }

    #[inline]
    fn cpu_quota() -> Option<f64> {
        #[cfg(target_os = "linux")]
        return cgroup::cpu_quota();
        #[cfg(not(target_os = "linux"))]
        None
    }

    #[inline]
    fn allowed_cpus() -> Option<usize> {
        #[cfg(target_os = "linux")]
        return proc::allowed_cpus();
        #[cfg(not(target_os = "linux"))]
        None
    }

    #[inline]
    fn process_cpu() -> Duration {
        #[cfg(unix)]
        {
            use nix::time::{ClockId, clock_gettime};
            if let Ok(ts) = clock_gettime(ClockId::CLOCK_PROCESS_CPUTIME_ID) {
                return Duration::new(
                    u64::try_from(ts.tv_sec()).unwrap_or(0),
                    u32::try_from(ts.tv_nsec()).unwrap_or(0),
                );
            }
        }
        Duration::ZERO
    }

    #[inline]
    fn total_memory() -> Option<u64> {
        #[cfg(target_os = "linux")]
        return proc::meminfo("MemTotal:");
        #[cfg(not(target_os = "linux"))]
        None
    }

    #[inline]
    fn available_memory() -> Option<u64> {
        #[cfg(target_os = "linux")]
        return proc::meminfo("MemAvailable:");
        #[cfg(not(target_os = "linux"))]
        None
    }

    #[inline]
    fn process() -> ProcessStats {
        process::process()
    }

    #[inline]
    fn huge_page_memory() -> Option<u64> {
        #[cfg(target_os = "linux")]
        return process::huge_page_memory();
        #[cfg(not(target_os = "linux"))]
        None
    }

    #[inline]
    fn cpu_model() -> Option<String> {
        #[cfg(target_os = "linux")]
        return proc::cpu_model();
        #[cfg(not(target_os = "linux"))]
        None
    }

    #[inline]
    fn steal_share() -> f64 {
        #[cfg(target_os = "linux")]
        return proc::steal_share();
        #[cfg(not(target_os = "linux"))]
        0.0
    }

    /// Shells and systemd start programs with a soft limit of 1024 while the hard limit is far
    /// higher; past the soft limit a server can neither accept a connection (clients wait in
    /// the kernel's backlog) nor open a file. The Java runtime raises the soft limit to the
    /// hard one when it starts (`-XX:+MaxFDLimit`), so Java servers never meet it. Windows has
    /// no such per-process limit for sockets.
    #[inline]
    fn raise_open_files() -> Option<u64> {
        #[cfg(unix)]
        #[allow(
            clippy::useless_conversion,
            reason = "`rlim_t` is u32 on i686 Linux with glibc and u64 on 64-bit Linux"
        )]
        return open_files::raise().map(u64::from);
        #[cfg(not(unix))]
        None
    }

    /// `MADV_PAGEOUT` on the read-only file mappings. The kernel does it for files the process
    /// owns or may write; for others nothing happens.
    #[inline]
    fn page_out_program() {
        #[cfg(target_os = "linux")]
        proc::page_out_program();
    }

    /// Linux reads executable code from the faulting page up to the device's read-ahead, but
    /// not past the end of the mapping: splitting the code into small mappings bounds the read.
    #[inline]
    fn small_program_reads() {
        #[cfg(target_os = "linux")]
        proc::small_program_reads();
    }

    #[inline]
    fn huge_pages_always() -> bool {
        #[cfg(target_os = "linux")]
        return std::fs::read_to_string("/sys/kernel/mm/transparent_hugepage/enabled")
            .is_ok_and(|mode| mode.contains("[always]"));
        #[cfg(not(target_os = "linux"))]
        false
    }

    #[inline]
    fn set_huge_pages_off(off: bool) {
        // A failure (an old kernel) changes nothing.
        #[cfg(target_os = "linux")]
        let _ = nix::sys::prctl::set_thp_disable(off);
        #[cfg(not(target_os = "linux"))]
        let _ = off;
    }
}

/// The process's limit of open files: every connection, region file, log and library takes
/// one.
#[cfg(unix)]
mod open_files {
    /// The highest soft limit macOS accepts (`OPEN_MAX`) where the hard limit is unlimited.
    #[cfg(target_os = "macos")]
    const MACOS_OPEN_MAX: u64 = 10_240;

    pub(super) fn raise() -> Option<nix::sys::resource::rlim_t> {
        use nix::sys::resource::{Resource, getrlimit, setrlimit};
        let (soft, hard) = getrlimit(Resource::RLIMIT_NOFILE).ok()?;
        if soft >= hard {
            return Some(soft);
        }
        #[cfg(target_os = "macos")]
        let raised = hard.min(MACOS_OPEN_MAX).max(soft);
        #[cfg(not(target_os = "macos"))]
        let raised = hard;
        match setrlimit(Resource::RLIMIT_NOFILE, raised, hard) {
            Ok(()) => {
                log::debug!("Raised the limit of open files from {soft} to {raised}");
                Some(raised)
            }
            Err(e) => {
                log::debug!("Cannot raise the limit of open files from {soft}: {e}");
                Some(soft)
            }
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    mod tests {
        use nix::sys::resource::{Resource, getrlimit};

        #[test]
        fn the_soft_limit_reaches_the_hard_limit() {
            let raised = super::raise();
            let (soft, hard) = getrlimit(Resource::RLIMIT_NOFILE).expect("getrlimit");
            assert_eq!(soft, hard);
            assert_eq!(raised, Some(soft));
        }
    }
}
