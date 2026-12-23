//! The WASI backend (`wasm32-wasip1-threads`): std's WASI support, threads through
//! `wasi-threads`. The host (wasmtime, or the browser's JS host) provides the clocks and the
//! files; it sets no limits the process could read, and threads have no scheduling classes.

pub mod alloc;
mod brk;
#[cfg(feature = "browser")]
mod browser;
pub(crate) mod dylib;
mod http;
pub(crate) mod net;

use std::fs::{File, Metadata, OpenOptions, TryLockError};
use std::io;
use std::num::NonZeroUsize;
use std::os::fd::AsRawFd as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use crate::env::Environment;
use crate::fault::Faults;
use crate::fs::Files;
use crate::limits::{Limits, ProcessStats};
use crate::process::Process;
use crate::random::Random;
use crate::thread::{STACK, ThreadClass, Threads};
use crate::time::Clock;

/// The browser's host takes status events ([`crate::embed::host_event`]).
#[cfg(feature = "browser")]
pub(crate) use browser::event as host_event;

/// Plain WASI hosts take no status events ([`crate::embed::host_event`]).
#[cfg(not(feature = "browser"))]
pub(crate) fn host_event(_json: &str) -> bool {
    false
}

/// The size of the linear memory in bytes ([`crate::embed::memory_size`]).
pub(crate) fn memory_size() -> Option<u64> {
    u64::try_from(core::arch::wasm32::memory_size(0))
        .ok()?
        .checked_mul(65536)
}

/// The bytes allocated through [`alloc::ThreadCache`] ([`crate::embed::allocated_memory`]).
pub(crate) fn allocated_memory() -> Option<u64> {
    u64::try_from(alloc::allocated()).ok()
}

/// The WASI backend.
#[derive(Clone, Copy, Debug)]
pub struct Wasi;

impl Clock for Wasi {
    #[inline(always)]
    fn now() -> Instant {
        Instant::now()
    }

    #[inline(always)]
    fn wall() -> SystemTime {
        SystemTime::now()
    }
}

impl Threads for Wasi {
    const CLASSES: bool = false;

    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that builds threads"
    )]
    #[inline]
    fn builder(name: String) -> std::thread::Builder {
        std::thread::Builder::new().name(name).stack_size(STACK)
    }

    #[inline]
    fn set_class(_class: ThreadClass) -> io::Result<()> {
        Ok(())
    }

    #[inline]
    fn nice() -> i32 {
        0
    }

    #[inline]
    fn cores() -> Option<NonZeroUsize> {
        static CORES: OnceLock<Option<NonZeroUsize>> = OnceLock::new();
        *CORES.get_or_init(|| {
            host_cores(std::env::var(CORES_VAR).ok().as_deref())
                .or_else(|| std::thread::available_parallelism().ok())
        })
    }

    #[inline]
    fn sleep(duration: Duration) {
        std::thread::sleep(duration);
    }

    fn os_name() -> Option<String> {
        None
    }
}

/// The variable the JavaScript host passes the machine's cores in
/// (`navigator.hardwareConcurrency`, under Node `os.availableParallelism()`): WASI itself tells
/// none, so `available_parallelism` fails there.
const CORES_VAR: &str = "HYBRID_CORES";

/// The cores in the host's [`CORES_VAR`]; a value that names none is logged and gives `None`
/// (the callers then count one core).
fn host_cores(value: Option<&str>) -> Option<NonZeroUsize> {
    let value = value?;
    let cores = crate::thread::parse_cores(value);
    if cores.is_none() {
        log::warn!(
            "Ignoring {CORES_VAR}={value:?} (not a number of cores in 1..={}); counting one core",
            crate::thread::MAX_CORES
        );
    }
    cores
}

impl Limits for Wasi {
    #[inline]
    fn memory_limit() -> Option<(u64, &'static str)> {
        None
    }

    #[inline]
    fn limited_memory() -> Option<crate::limits::HeldMemory> {
        None
    }

    #[inline]
    fn cpu_quota() -> Option<f64> {
        None
    }

    #[inline]
    fn allowed_cpus() -> Option<usize> {
        None
    }

    #[inline]
    fn process_cpu() -> Duration {
        Duration::ZERO
    }

    #[inline]
    fn total_memory() -> Option<u64> {
        None
    }

    #[inline]
    fn available_memory() -> Option<u64> {
        None
    }

    #[inline]
    fn process() -> ProcessStats {
        ProcessStats::default()
    }

    #[inline]
    fn huge_page_memory() -> Option<u64> {
        None
    }

    #[inline]
    fn cpu_model() -> Option<String> {
        None
    }

    #[inline]
    fn steal_share() -> f64 {
        0.0
    }

    #[inline]
    fn raise_open_files() -> Option<u64> {
        None
    }

    #[inline]
    fn page_out_program() {}

    #[inline]
    fn small_program_reads() {}

    #[inline]
    fn huge_pages_always() -> bool {
        false
    }

    #[inline]
    fn set_huge_pages_off(_off: bool) {}
}

impl Random for Wasi {
    type Rng = getrandom::SysRng;
}

impl Files for Wasi {
    #[inline]
    fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
        while !buf.is_empty() {
            let offset_arg =
                libc::off_t::try_from(offset).map_err(|_| io::ErrorKind::InvalidInput)?;
            // SAFETY: `buf` is valid for writes of its length and `file` stays open for the call.
            let n = unsafe {
                libc::pread(
                    file.as_raw_fd(),
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    offset_arg,
                )
            };
            match n {
                0 => return Err(io::ErrorKind::UnexpectedEof.into()),
                n if n < 0 => {
                    let e = io::Error::last_os_error();
                    if e.kind() != io::ErrorKind::Interrupted {
                        return Err(e);
                    }
                }
                n => {
                    let n = n.unsigned_abs();
                    buf = &mut buf[n..];
                    offset += n as u64;
                }
            }
        }
        Ok(())
    }

    #[inline]
    fn write_all_at(file: &File, mut buf: &[u8], mut offset: u64) -> io::Result<()> {
        while !buf.is_empty() {
            let offset_arg =
                libc::off_t::try_from(offset).map_err(|_| io::ErrorKind::InvalidInput)?;
            // SAFETY: `buf` is valid for reads of its length and `file` stays open for the call.
            let n = unsafe {
                libc::pwrite(file.as_raw_fd(), buf.as_ptr().cast(), buf.len(), offset_arg)
            };
            match n {
                0 => return Err(io::ErrorKind::WriteZero.into()),
                n if n < 0 => {
                    let e = io::Error::last_os_error();
                    if e.kind() != io::ErrorKind::Interrupted {
                        return Err(e);
                    }
                }
                n => {
                    let n = n.unsigned_abs();
                    buf = &buf[n..];
                    offset += n as u64;
                }
            }
        }
        Ok(())
    }

    #[inline]
    fn owner_only(_options: &mut OpenOptions) {}

    #[inline]
    fn no_follow(_options: &mut OpenOptions) {}

    #[inline]
    fn restrict_dir(_path: &Path) -> io::Result<()> {
        Ok(())
    }

    #[inline]
    fn readable_by_everyone(_metadata: &Metadata) -> bool {
        false
    }

    #[inline]
    fn symlink(_original: &Path, _link: &Path, _dir: bool) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[inline]
    fn copy_owner(_like: &Metadata, _file: &Path) {}

    #[inline]
    fn free_space(_path: &Path) -> Option<u64> {
        None
    }

    /// WASI has no file locks: the host gives the server folder to one server (the browser's
    /// host holds each open file's exclusive access handle).
    fn lock(_file: &File) -> io::Result<()> {
        Ok(())
    }

    fn try_lock(_file: &File) -> Result<(), TryLockError> {
        Ok(())
    }

    fn unlock(_file: &File) -> io::Result<()> {
        Ok(())
    }

    #[cfg(feature = "browser")]
    fn folder_archive(dir: &Path) -> Option<std::path::PathBuf> {
        browser::folder_archive(dir)
    }
}

impl Process for Wasi {
    const HANDOVER: bool = false;

    fn id() -> u32 {
        // WASI has no process ids: a random one, drawn once, keeps temporary names of two
        // instances sharing a folder apart.
        static ID: OnceLock<u32> = OnceLock::new();
        *ID.get_or_init(|| {
            let mut bytes = [0; 4];
            let _ = getrandom::fill(&mut bytes);
            u32::from_le_bytes(bytes)
        })
    }

    #[inline]
    fn program() -> Option<PathBuf> {
        None
    }
}

impl Environment for Wasi {
    fn temp_dir() -> PathBuf {
        std::env::var_os("TMPDIR").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
    }
}

impl Faults for Wasi {
    type Path = ();
    const HANDLERS: bool = false;

    #[inline]
    fn install() {}

    #[inline]
    fn path(_path: &Path) -> Option<()> {
        Some(())
    }

    #[inline]
    fn append(_path: &(), _bytes: &[u8]) {}

    fn stderr(bytes: &[u8]) {
        use std::io::Write as _;
        let _ = std::io::stderr().write_all(bytes);
    }

    #[inline]
    fn now() -> u64 {
        0
    }
}

impl crate::stack::Stacks for Wasi {
    const SAMPLES: bool = false;

    #[inline]
    fn current() -> crate::stack::StackThread {
        crate::stack::StackThread(0)
    }

    #[inline]
    fn sample(
        _thread: crate::stack::StackThread,
        _timeout: std::time::Duration,
    ) -> Option<Vec<usize>> {
        None
    }

    #[inline]
    fn threads() -> Vec<(crate::stack::StackThread, String)> {
        Vec::new()
    }

    fn describe(addresses: &[usize]) -> Vec<String> {
        addresses.iter().map(|a| format!("{a:#x}")).collect()
    }
}
