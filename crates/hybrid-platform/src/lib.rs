//! The platform layer: besides the program shells, the one place of Hybrid that talks to the
//! operating system.
//!
//! Every area (the clock, threads, limits, ...) is a trait, a contract every backend implements
//! in full, so a new target is a checklist the compiler checks. The backend is chosen at
//! compile time ([`Current`]): `native` on Linux, macOS and Windows, `wasi` on WebAssembly with
//! WASI. The core calls the functions of the area modules ([`time`], [`thread`], [`limits`],
//! [`random`], [`fs`], [`net`], [`http`], [`env`], [`process`], [`dylib`], [`fault`], [`stack`], [`embed`]), which go straight to the backend: no `dyn`, no indirection, on native
//! the same machine code as before the layer. So a facade keeps the inlining of what it
//! replaces: one that stands for a std call (the clock) is `#[inline(always)]`, one that stands
//! for a function of the core (thread builder, limits, positional file IO) is a plain function;
//! the backend methods behind them are inline.
//!
//! What a target cannot do is a capability of its backend (a `const` such as
//! [`thread::Threads::CLASSES`]); the features that depend on it switch themselves off with a
//! clear message, never with a `cfg` in the core.
//!
//! The rule for the core (all library crates): no operating-system API outside this crate.
//! `cargo xtask lints` checks it (platform check).

pub mod dylib;
pub mod embed;
pub mod env;
pub mod fault;
pub mod fs;
pub mod http;
pub mod limits;
pub mod net;
pub mod process;
pub mod random;
pub mod stack;
pub mod thread;
pub mod time;

#[cfg(any(unix, windows))]
mod native;
#[cfg(target_os = "wasi")]
mod wasi;

/// The allocator of the WASI build; native program shells link their own.
#[cfg(target_os = "wasi")]
pub use wasi::alloc;

#[cfg(any(unix, windows))]
use native as backend;
#[cfg(target_os = "wasi")]
use wasi as backend;

/// The backend of the target this is built for.
#[cfg(any(unix, windows))]
pub use native::Native as Current;
/// The backend of the target this is built for.
#[cfg(target_os = "wasi")]
pub use wasi::Wasi as Current;
