use std::io;
use std::path::Path;

use super::Native;
use crate::dylib::Libraries;

impl Libraries for Native {
    const DYNAMIC: bool = true;
}

/// A loaded library: unloaded when dropped, unless kept.
#[derive(Debug)]
pub struct Library(libloading::Library);

impl Library {
    /// Loads the library at `path` (see [the module](crate::dylib)).
    ///
    /// # Safety
    /// Loading a library runs its initialisers: it must be trusted code.
    pub unsafe fn open(path: &Path) -> io::Result<Self> {
        // SAFETY: guaranteed by the caller.
        let library = unsafe {
            #[cfg(windows)]
            {
                use libloading::os::windows;
                windows::Library::load_with_flags(path, windows::LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)
                    .map(Into::into)
            }
            #[cfg(not(windows))]
            {
                libloading::Library::new(path)
            }
        };
        library.map(Self).map_err(io::Error::other)
    }

    /// The address of the symbol `name` as a `T` (a function pointer), or `None` if the library
    /// exports no such symbol.
    ///
    /// # Safety
    /// The symbol must be of type `T`, and the value may not be used after the library is
    /// unloaded (see [`Library::keep`]).
    pub unsafe fn symbol<T: Copy>(&self, name: &[u8]) -> Option<T> {
        // SAFETY: guaranteed by the caller.
        unsafe { self.0.get::<T>(name).ok().map(|symbol| *symbol) }
    }

    /// Keeps the library loaded for the life of the process: what it handed out stays valid.
    pub fn keep(self) {
        std::mem::forget(self);
    }
}
