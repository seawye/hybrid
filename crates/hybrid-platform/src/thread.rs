//! Threads: how they start and how the system schedules them.

use std::io;
use std::num::NonZeroUsize;
use std::time::Duration;

use crate::Current;

mod event;
mod inbox;
pub mod mailbox;
pub use event::{Event, Listener};
pub use inbox::Inbox;

/// Stack size of every thread the server starts. Plugin code runs on many of them (handlers,
/// tasks, generators), a JVM's too: HotSpot takes the stack bounds of a thread when it first
/// calls into Java and, on Windows, writes a fixed zone below the stack pointer at each entry,
/// so a thread needs room for that on top of its own work. Deep recursions (functions,
/// redstone, generation) run on them as well. Only touched pages take memory: the reservation
/// costs address space alone, which 32-bit systems have little of. WebAssembly has no guard
/// page below a thread's stack (an overflow silently overwrites the heap), so its threads get
/// the full size as well.
pub const STACK: usize = if cfg!(any(target_pointer_width = "64", target_family = "wasm")) {
    16 << 20
} else {
    4 << 20
};

/// How the system schedules a thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadClass {
    /// The normal class with this nice value (higher is lower priority). Raising it needs no
    /// rights; lowering it below the current value usually does.
    Nice(i32),
    /// The idle class: the thread runs only when no thread of a normal class wants the core,
    /// and a waking normal thread takes the core from it at once. Needs no rights.
    Idle,
}

/// The threads of a backend.
pub trait Threads {
    /// Whether [`set_class`] changes anything on this target.
    const CLASSES: bool;
    /// A builder for a thread named `name` with the stack of [`STACK`].
    fn builder(name: String) -> std::thread::Builder;
    /// Sets the scheduling class of the calling thread.
    ///
    /// # Errors
    /// When the system does not allow it (a sandbox or seccomp filter, or a lower nice value
    /// without the right to).
    fn set_class(class: ThreadClass) -> io::Result<()>;
    /// The calling thread's nice value (0 where it cannot be read).
    fn nice() -> i32;
    /// The CPUs the process can run threads on at once, where the system tells.
    fn cores() -> Option<NonZeroUsize>;
    /// Blocks the calling thread for at least `duration`.
    fn sleep(duration: Duration);
    /// The name the system knows the calling thread by, `None` where it has none.
    fn os_name() -> Option<String>;
}

/// Whether [`set_class`] changes anything on this target.
pub const CLASSES: bool = <Current as Threads>::CLASSES;

/// A builder for a thread named `name` with the stack of [`STACK`], on every system the same:
/// the server starts its threads only through it (clippy.toml disallows the others).
#[cfg(not(feature = "embedding"))]
pub fn named(name: String) -> std::thread::Builder {
    <Current as Threads>::builder(name)
}

/// Sets the scheduling class of the calling thread; where the target has none
/// (`CLASSES` is false) nothing happens.
///
/// # Errors
/// When the system does not allow it (a sandbox or seccomp filter, or a lower nice value
/// without the right to).
pub fn set_class(class: ThreadClass) -> io::Result<()> {
    <Current as Threads>::set_class(class)
}

/// The calling thread's nice value (0 where it cannot be read).
pub fn nice() -> i32 {
    <Current as Threads>::nice()
}

/// The CPUs the process can run threads on at once, where the system tells.
#[inline]
pub fn cores() -> Option<NonZeroUsize> {
    <Current as Threads>::cores()
}

/// Blocks the calling thread for at least `duration`.
#[inline]
pub fn sleep(duration: Duration) {
    <Current as Threads>::sleep(duration);
}

/// The name the system knows the calling thread by (Linux: a JVM names its threads there, at
/// most 15 bytes), for threads the server did not start; `None` elsewhere and for threads
/// without one.
pub fn os_name() -> Option<String> {
    <Current as Threads>::os_name()
}

/// The most cores a host may name ([`parse_cores`]): more is no real machine but a broken host.
#[cfg(any(target_os = "wasi", test))]
pub(crate) const MAX_CORES: usize = 1024;

/// A number of cores a host passes as text: a whole number in `1..=MAX_CORES`, else `None`.
#[cfg(any(target_os = "wasi", test))]
pub(crate) fn parse_cores(value: &str) -> Option<NonZeroUsize> {
    value
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| *n <= MAX_CORES)
        .and_then(NonZeroUsize::new)
}

#[cfg(test)]
mod tests {
    use super::parse_cores;

    #[test]
    fn parse_cores_takes_whole_numbers_in_range() {
        assert_eq!(parse_cores("8").map(usize::from), Some(8));
        assert_eq!(parse_cores(" 3\n").map(usize::from), Some(3));
        assert_eq!(parse_cores("1024").map(usize::from), Some(1024));
        for bad in [
            "0",
            "-2",
            "",
            "four",
            "1.5",
            "1025",
            "99999999999999999999999",
        ] {
            assert_eq!(parse_cores(bad), None, "{bad:?}");
        }
    }
}

#[cfg(feature = "embedding")]
pub mod group;
#[cfg(feature = "embedding")]
pub use group::named;
