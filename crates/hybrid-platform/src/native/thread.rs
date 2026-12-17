use std::io;
use std::num::NonZeroUsize;
use std::time::Duration;

use super::Native;
use crate::thread::{STACK, ThreadClass, Threads};

impl Threads for Native {
    const CLASSES: bool = cfg!(target_os = "linux");

    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that builds threads"
    )]
    #[inline]
    fn builder(name: String) -> std::thread::Builder {
        std::thread::Builder::new().name(name).stack_size(STACK)
    }

    #[inline]
    fn set_class(class: ThreadClass) -> io::Result<()> {
        match class {
            ThreadClass::Nice(nice) => set_nice(nice),
            ThreadClass::Idle => set_idle(),
        }
    }

    #[inline]
    fn nice() -> i32 {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: plain syscalls on the calling thread; `errno` is cleared first because -1
            // is also a valid result.
            unsafe {
                let tid = libc::syscall(libc::SYS_gettid);
                let Ok(tid) = libc::id_t::try_from(tid) else {
                    return 0;
                };
                *libc::__errno_location() = 0;
                let nice = libc::getpriority(libc::PRIO_PROCESS, tid);
                if *libc::__errno_location() == 0 {
                    return nice;
                }
            }
        }
        0
    }

    #[inline]
    fn cores() -> Option<NonZeroUsize> {
        std::thread::available_parallelism().ok()
    }

    #[inline]
    fn sleep(duration: Duration) {
        std::thread::sleep(duration);
    }

    fn os_name() -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            nix::sys::prctl::get_name()
                .ok()
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| !name.is_empty())
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }
}

/// Sets the calling thread's nice value (Linux; elsewhere nothing happens).
fn set_nice(nice: i32) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: plain syscalls on the calling thread.
        unsafe {
            let tid = libc::syscall(libc::SYS_gettid);
            let tid = libc::id_t::try_from(tid).map_err(io::Error::other)?;
            if libc::setpriority(libc::PRIO_PROCESS, tid, nice) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = nice;
    Ok(())
}

/// Moves the calling thread to the idle scheduling class (Linux `SCHED_IDLE`; elsewhere
/// nothing happens).
fn set_idle() -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        // Zeroed instead of a struct literal: musl's `sched_param` has more fields than glibc's.
        // SAFETY: `sched_param` is plain integers; all zeroes is a valid value (priority 0). A
        // plain syscall on the calling thread (pid 0) with that parameter.
        let set = unsafe {
            let param: libc::sched_param = std::mem::zeroed();
            libc::sched_setscheduler(0, libc::SCHED_IDLE, &raw const param)
        };
        if set != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Sleeps while `word` holds `expected`, at most `timeout`; may return early (Linux futex,
/// private to the process). For [`crate::thread::Event`].
#[cfg(target_os = "linux")]
pub(crate) fn futex_wait(
    word: &std::sync::atomic::AtomicU32,
    expected: u32,
    timeout: Option<Duration>,
) {
    #[allow(
        clippy::unnecessary_fallible_conversions,
        reason = "`c_long` is 32 bits wide on 32-bit targets"
    )]
    let timespec = timeout.map(|t| libc::timespec {
        tv_sec: libc::time_t::try_from(t.as_secs()).unwrap_or(libc::time_t::MAX),
        // Below 10^9, so it fits every `c_long`.
        tv_nsec: libc::c_long::try_from(t.subsec_nanos()).unwrap_or(0),
    });
    let timespec_ptr = timespec
        .as_ref()
        .map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: `word` is a live, aligned 32-bit atomic for the whole call; the kernel only reads
    // it and the optional relative timeout. A wake-up, a timeout, a signal or a changed value
    // all end the call; the caller checks its condition again either way.
    unsafe {
        libc::syscall(
            libc::SYS_futex,
            word.as_ptr(),
            libc::FUTEX_WAIT | libc::FUTEX_PRIVATE_FLAG,
            expected,
            timespec_ptr,
        );
    }
}

/// Wakes one or all threads sleeping in [`futex_wait`] on `word`.
#[cfg(target_os = "linux")]
pub(crate) fn futex_wake(word: &std::sync::atomic::AtomicU32, all: bool) {
    let count: libc::c_int = if all { libc::c_int::MAX } else { 1 };
    // SAFETY: `word` is a live, aligned 32-bit atomic; waking touches no memory.
    unsafe {
        libc::syscall(
            libc::SYS_futex,
            word.as_ptr(),
            libc::FUTEX_WAKE | libc::FUTEX_PRIVATE_FLAG,
            count,
        );
    }
}
