//! The environment of the process: its variables (overrides, test switches) and the folder for
//! temporary files.
//!
//! The variables are std's on every target (on WASI the host passes them). The folder for
//! temporary files is the backend's: WASI has none of its own.

pub use std::env::{VarError, consts, current_exe, split_paths, var, var_os, vars};

use std::path::PathBuf;

use crate::Current;

/// The environment of a backend.
pub trait Environment {
    /// The folder for temporary files.
    fn temp_dir() -> PathBuf;
}

/// The folder for temporary files (`TMPDIR`, else the system's; on WASI `TMPDIR`, else
/// `/tmp`, a folder the host has to grant).
pub fn temp_dir() -> PathBuf {
    <Current as Environment>::temp_dir()
}
