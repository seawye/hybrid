//! The native backend: Linux, macOS and Windows, through std and the system's C library.

pub(crate) mod dylib;
mod env;
mod fault;
mod fs;
mod http;
mod limits;
pub(crate) mod net;
mod process;
mod random;
mod stack;
pub(crate) mod thread;
mod time;

/// Native processes count no allocations ([`crate::embed::allocated_memory`]).
pub(crate) fn allocated_memory() -> Option<u64> {
    None
}

/// The native backend.
#[derive(Clone, Copy, Debug)]
pub struct Native;

/// Native processes have no host that takes status events ([`crate::embed::host_event`]).
pub(crate) fn host_event(_json: &str) -> bool {
    false
}

/// Native processes have no linear memory ([`crate::embed::memory_size`]).
pub(crate) fn memory_size() -> Option<u64> {
    None
}
