//! Fatal signal handlers: run the report, then hand the signal to the previous handler (Rust's
//! stack overflow handler or the default action). Only async-signal-safe work: reads of
//! atomics and thread-locals, `clock_gettime`, `open`, `write`, `close` and `sigaction`.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::sync::Once;

/// A path for the handler: a C string.
pub(crate) type FaultPath = CString;

const SIGNALS: [libc::c_int; 5] = [
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGILL,
    libc::SIGFPE,
    libc::SIGABRT,
];

static mut PREVIOUS: [Option<libc::sigaction>; 5] = [None; 5];
static INSTALL: Once = Once::new();

pub(super) fn install() {
    INSTALL.call_once(|| {
        for (i, &signal) in SIGNALS.iter().enumerate() {
            // SAFETY: plain sigaction calls with zero-initialised structs; `PREVIOUS` is
            // only written here, once, before any handler can run.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = handler as *const () as libc::sighandler_t;
                action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&raw mut action.sa_mask);
                let mut previous: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(signal, &raw const action, &raw mut previous) == 0 {
                    (*std::ptr::addr_of_mut!(PREVIOUS))[i] = Some(previous);
                }
            }
        }
    });
}

pub(super) fn path(path: &Path) -> Option<FaultPath> {
    CString::new(path.to_string_lossy().into_owned()).ok()
}

/// Writes `bytes` to stderr (async-signal-safe).
pub(super) fn stderr(bytes: &[u8]) {
    // SAFETY: a valid buffer; a failed write is ignored.
    unsafe { libc::write(libc::STDERR_FILENO, bytes.as_ptr().cast(), bytes.len()) };
}

/// Appends `bytes` to the file `path` (async-signal-safe).
pub(super) fn append(path: &CStr, bytes: &[u8]) {
    // SAFETY: valid C string and buffer; the descriptor is closed again.
    unsafe {
        let fd = libc::open(
            path.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_APPEND,
            0o644,
        );
        if fd >= 0 {
            libc::write(fd, bytes.as_ptr().cast(), bytes.len());
            libc::close(fd);
        }
    }
}

fn name(signal: libc::c_int) -> &'static [u8] {
    match signal {
        libc::SIGSEGV => b"SIGSEGV",
        libc::SIGBUS => b"SIGBUS",
        libc::SIGILL => b"SIGILL",
        libc::SIGFPE => b"SIGFPE",
        libc::SIGABRT => b"SIGABRT",
        _ => b"signal",
    }
}

/// Seconds since 1970 (async-signal-safe).
pub(super) fn now() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a valid, writable timespec.
    if unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &raw mut ts) } == 0 {
        u64::try_from(ts.tv_sec).unwrap_or(0)
    } else {
        0
    }
}

extern "C" fn handler(signal: libc::c_int, _: *mut libc::siginfo_t, _: *mut libc::c_void) {
    crate::fault::report(name(signal));
    let index = SIGNALS.iter().position(|&s| s == signal);
    // SAFETY: `PREVIOUS` is written once before handlers are installed. Restoring the
    // previous action and returning re-raises the fault (or lets `abort` finish) under it.
    unsafe {
        match index.and_then(|i| (*std::ptr::addr_of!(PREVIOUS))[i]) {
            Some(previous) => {
                libc::sigaction(signal, &raw const previous, std::ptr::null_mut());
            }
            None => {
                libc::signal(signal, libc::SIG_DFL);
            }
        }
    }
}
