//! Libraries loaded at run time: native plugins.
//!
//! [`Library::open`] loads one. On Windows the libraries it imports come only from the
//! program's folder and the system folders, never from the working folder or `PATH`. Dropping
//! a [`Library`] unloads it; `Library::keep` keeps it for the life of the process. Where the
//! target loads none (WASI, the browser), [`DYNAMIC`] is false and `Library::open` fails with
//! [`std::io::ErrorKind::Unsupported`]: native plugins are off there, with a message.

pub use crate::backend::dylib::Library;

use crate::Current;

/// The libraries of a backend; its `Library` type loads them.
pub trait Libraries {
    /// Whether the target loads libraries at run time.
    const DYNAMIC: bool;
}

/// Whether the target loads libraries at run time (native plugins).
pub const DYNAMIC: bool = <Current as Libraries>::DYNAMIC;
