//! Fatal faults: signal handlers on Unix, exception handlers on Windows.

#[cfg(windows)]
mod stack_growth;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix as os;
#[cfg(windows)]
use windows as os;

use std::path::Path;

use super::Native;
use crate::fault::Faults;

impl Faults for Native {
    type Path = os::FaultPath;
    const HANDLERS: bool = true;

    fn install() {
        os::install();
        #[cfg(windows)]
        stack_growth::install();
    }

    fn path(path: &Path) -> Option<Self::Path> {
        os::path(path)
    }

    fn append(path: &Self::Path, bytes: &[u8]) {
        os::append(path, bytes);
    }

    fn stderr(bytes: &[u8]) {
        os::stderr(bytes);
    }

    fn now() -> u64 {
        os::now()
    }
}
