//! Stacks of running threads, for the watchdog's hang report: which function a thread that
//! does not finish its tick is in, without a debugger (containers often forbid `ptrace`).
//!
//! A sample interrupts the thread for a moment (Linux: a real-time signal whose handler walks
//! the thread's stack) and names the functions from the program's symbol table. Release
//! builds without symbols show module offsets, which the matching build with symbols names.

use std::time::Duration;

use crate::Current;

/// A thread of this process, as the system knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StackThread(pub u64);

/// The stack sampling of a backend.
pub trait Stacks {
    /// Whether this target can sample the stacks of other threads.
    const SAMPLES: bool;
    /// The calling thread.
    fn current() -> StackThread;
    /// The code addresses of `thread`'s stack, innermost first (the first one the
    /// instruction it was interrupted at, the others return addresses); `None` when the thread
    /// is gone or did not answer within `timeout`.
    fn sample(thread: StackThread, timeout: Duration) -> Option<Vec<usize>>;
    /// Every thread of the process with its name.
    fn threads() -> Vec<(StackThread, String)>;
    /// One line per address of [`Stacks::sample`]: the function and the module offset, where
    /// known.
    fn describe(addresses: &[usize]) -> Vec<String>;
}

/// Whether this target can sample the stacks of other threads.
pub const SAMPLES: bool = <Current as Stacks>::SAMPLES;

/// The calling thread, for a later [`sample`] from another thread.
pub fn current() -> StackThread {
    <Current as Stacks>::current()
}

/// Every thread of the process with its name (empty where the target cannot tell).
pub fn threads() -> Vec<(StackThread, String)> {
    <Current as Stacks>::threads()
}

/// The stack of `thread` as report lines (`#0 function+0x12 (module+0x3456)`), innermost
/// first; `None` when this target cannot sample, the thread is gone or it did not answer
/// within `timeout` (it may block the signal or be stopped).
pub fn dump(thread: StackThread, timeout: Duration) -> Option<Vec<String>> {
    if !SAMPLES {
        return None;
    }
    let addresses = <Current as Stacks>::sample(thread, timeout)?;
    Some(
        <Current as Stacks>::describe(&addresses)
            .into_iter()
            .enumerate()
            .map(|(i, frame)| format!("#{i} {frame}"))
            .collect(),
    )
}
