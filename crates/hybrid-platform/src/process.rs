//! The process: its id, its end, the programs it starts, and what it hands to the program it
//! replaces itself with (a restart that keeps the players, sleep mode).
//!
//! The types for starting programs are std's on every target; where the target starts none
//! (WASI), starting one fails with [`std::io::ErrorKind::Unsupported`]. The process's own id
//! and program are the backend's. Handing descriptors across `exec` is Linux's
//! ([`HANDOVER`]); [`inherit`] is the receiving side.

/// The descriptor types, for the handover across `exec`.
#[cfg(unix)]
pub use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
pub use std::process::{
    Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitCode, ExitStatus, Output, Stdio,
    abort, exit,
};

#[cfg(unix)]
pub mod inherit;

#[cfg(unix)]
use std::io;
use std::path::PathBuf;

use crate::Current;

/// The process of a backend.
pub trait Process {
    /// Whether the process can replace itself with a program and hand it open descriptors
    /// (sockets of players, a memory file): the restart that keeps the players.
    const HANDOVER: bool;
    /// The id of this process, unique among the processes running on the machine.
    fn id() -> u32;
    /// The program file this process runs, where the target has one.
    fn program() -> Option<PathBuf>;
    /// A file only in memory with `data`, read from the start, that a program this process
    /// replaces itself with can take over.
    #[cfg(unix)]
    fn memory_file(data: &[u8]) -> io::Result<OwnedFd>;
    /// Replaces this process with `command`; every open descriptor but `keep` is closed by the
    /// exec, the ones in `keep` stay open in the new program. Returns only on failure.
    #[cfg(unix)]
    fn exec_keeping(command: &mut Command, keep: &[RawFd]) -> io::Error;
}

/// Whether the process can replace itself with a program and hand it open descriptors: the
/// restart that keeps the players connected (Linux).
pub const HANDOVER: bool = <Current as Process>::HANDOVER;

/// The id of this process (on targets without process ids, a random one drawn once): unique
/// names of temporary files.
#[inline]
pub fn id() -> u32 {
    <Current as Process>::id()
}

/// The program file this process runs; `None` where the target has none or does not tell.
/// After the file was replaced (`mv`), Linux names the running one `<path> (deleted)`: the
/// path returned is the same.
pub fn program() -> Option<PathBuf> {
    <Current as Process>::program()
}

/// A file only in memory (Linux `memfd`) with `data`, read from the start, for the program this
/// process replaces itself with. Fails with [`io::ErrorKind::Unsupported`] without
/// [`HANDOVER`].
#[cfg(unix)]
pub fn memory_file(data: &[u8]) -> io::Result<OwnedFd> {
    <Current as Process>::memory_file(data)
}

/// Replaces this process with `command`, which inherits the descriptors in `keep` and no
/// other (above standard error). Returns only if the exec failed;
/// [`io::ErrorKind::Unsupported`] without [`HANDOVER`].
#[cfg(unix)]
pub fn exec_keeping(command: &mut Command, keep: &[RawFd]) -> io::Error {
    <Current as Process>::exec_keeping(command, keep)
}
