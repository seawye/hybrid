//! Fatal faults: a segfault, an abort, a Windows access violation or stack overflow. The
//! process dies, but first the report the core registered ([`on_fatal`]) runs on the faulting
//! thread: one line on the console and in the log, the plugin the thread was in.
//!
//! The report runs inside a signal or exception handler: it may only read what is set up
//! already (atomics, thread-locals that exist), write through [`FaultFile::append`] and
//! [`write_stderr`], and neither allocate nor lock. After it, the fault goes on to the handler
//! installed before (Rust's stack overflow message, a JVM's crash report, the default action).

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
#[cfg(any(unix, windows))]
use std::sync::atomic::{AtomicBool, Ordering};

use crate::Current;

/// The fault handling of a backend.
pub trait Faults {
    /// A path prepared for appending from a fault handler.
    type Path: Send + Sync + std::fmt::Debug + 'static;
    /// Whether the target lets the process see its fatal faults.
    const HANDLERS: bool;
    /// Installs the handlers (once); they call [`report`] on a fatal fault.
    fn install();
    /// The prepared form of `path`.
    fn path(path: &Path) -> Option<Self::Path>;
    /// Appends `bytes` to the file at `path`, creating it.
    fn append(path: &Self::Path, bytes: &[u8]);
    /// Writes `bytes` to the standard error.
    fn stderr(bytes: &[u8]);
    /// The seconds since 1970.
    fn now() -> u64;
}

/// The report of a fatal fault: called once, on the faulting thread, with the fault's name
/// (`SIGSEGV`, `access violation (0xC0000005)`) and the seconds since 1970 (UTC). See the
/// [module](self) for what it may do.
pub type Report = fn(what: &[u8], secs: u64);

/// Whether the target lets the process see its fatal faults: without, nothing is reported.
pub const HANDLERS: bool = <Current as Faults>::HANDLERS;

static REPORT: OnceLock<Report> = OnceLock::new();
#[cfg(any(unix, windows))]
static REPORTED: AtomicBool = AtomicBool::new(false);

/// Registers `report` for fatal faults (the first registration counts) and installs the
/// handlers (once).
pub fn on_fatal(report: Report) {
    let _ = REPORT.set(report);
    <Current as Faults>::install();
}

/// Runs the registered report, once per process: the handlers call it.
#[cfg(any(unix, windows))]
pub(crate) fn report(what: &[u8]) {
    if REPORTED.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Some(report) = REPORT.get() {
        report(what, <Current as Faults>::now());
    }
}

/// Writes `bytes` to the standard error from a fault handler.
pub fn write_stderr(bytes: &[u8]) {
    <Current as Faults>::stderr(bytes);
}

/// A file a fault handler appends to, prepared ahead (the handler allocates nothing).
#[derive(Debug)]
pub struct FaultFile {
    file: PathBuf,
    /// The path as shown in a report.
    shown: CString,
    path: <Current as Faults>::Path,
}

impl FaultFile {
    /// The file at `path`; `None` if the path cannot be prepared (a NUL in it).
    pub fn new(path: &Path) -> Option<Self> {
        Some(Self {
            file: path.to_owned(),
            shown: CString::new(path.to_string_lossy().into_owned()).ok()?,
            path: <Current as Faults>::path(path)?,
        })
    }

    /// The path.
    pub fn path(&self) -> &Path {
        &self.file
    }

    /// The path, as shown in a report.
    pub fn shown(&self) -> &[u8] {
        self.shown.as_bytes()
    }

    /// Appends `bytes` to the file, creating it (from a fault handler).
    pub fn append(&self, bytes: &[u8]) {
        <Current as Faults>::append(&self.path, bytes);
    }
}
