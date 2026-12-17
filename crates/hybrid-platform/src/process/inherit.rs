//! What a process inherits from the program that replaced itself with it (`exec`): environment
//! variables it takes out of its environment and descriptors it takes ownership of (sleep
//! mode, the control socket, updates and player handovers).
//!
//! Both are only sound while the process runs a single thread and nothing in it owns the
//! descriptors yet, so an [`Inheritance`] exists once, at the start of `main`, and is dropped
//! before the first thread starts.
use std::cell::RefCell;
use std::marker::PhantomData;
use std::os::fd::{AsFd, FromRawFd as _, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};

/// Set once the process made its [`Inheritance`].
static MADE: AtomicBool = AtomicBool::new(false);

/// The inheritance of this process: see the [module](self).
#[derive(Debug)]
pub struct Inheritance {
    /// The descriptors taken so far: each one is taken once.
    taken: RefCell<Vec<RawFd>>,
    /// Stays on the thread that made it (neither `Send` nor `Sync`).
    _thread: PhantomData<*const ()>,
}

impl Inheritance {
    /// The process's inheritance; `None` after the first call.
    ///
    /// # Safety
    ///
    /// No other thread may run while the value lives, and no value in the process may own a
    /// descriptor it did not open itself (call it first thing in `main`).
    pub unsafe fn new() -> Option<Self> {
        (!MADE.swap(true, Ordering::Relaxed)).then(|| Self {
            taken: RefCell::new(Vec::new()),
            _thread: PhantomData,
        })
    }

    /// The value of the environment variable `name`, which this removes from the environment
    /// (so programs this process starts do not inherit it); `None` if it is unset or no
    /// Unicode.
    pub fn take_var(&self, name: &str) -> Option<String> {
        let value = std::env::var_os(name)?;
        // SAFETY: the process runs one thread while `self` lives (see `new`).
        unsafe { std::env::remove_var(name) };
        value.into_string().ok()
    }

    /// Takes ownership of the inherited descriptor `fd` and marks it close-on-exec again (for
    /// the programs this process starts). `None` for standard input, output and error and for
    /// a descriptor taken before.
    pub fn take_fd(&self, fd: RawFd) -> Option<OwnedFd> {
        let mut taken = self.taken.borrow_mut();
        if fd <= 2 || taken.contains(&fd) {
            return None;
        }
        taken.push(fd);
        // SAFETY: the previous program handed `fd` over across `exec`; nothing in this process
        // owns it (see `new`), and it is taken only once (checked above).
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        let _ = nix::fcntl::fcntl(
            &owned,
            nix::fcntl::FcntlArg::F_SETFD(nix::fcntl::FdFlag::FD_CLOEXEC),
        );
        Some(owned)
    }
}

/// Lets `fd` survive `exec` (clears close-on-exec): for a program this process replaces itself
/// with.
///
/// # Errors
/// When the system refuses.
pub fn pass_on(fd: impl AsFd) -> std::io::Result<()> {
    nix::fcntl::fcntl(
        fd.as_fd(),
        nix::fcntl::FcntlArg::F_SETFD(nix::fcntl::FdFlag::empty()),
    )?;
    Ok(())
}
