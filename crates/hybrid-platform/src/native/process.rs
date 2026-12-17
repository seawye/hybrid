#[cfg(unix)]
use std::io;
#[cfg(unix)]
use std::os::fd::{OwnedFd, RawFd};
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;

use super::Native;
use crate::process::Process;

impl Process for Native {
    const HANDOVER: bool = cfg!(target_os = "linux");

    #[inline]
    fn id() -> u32 {
        std::process::id()
    }

    fn program() -> Option<PathBuf> {
        let path = std::env::current_exe().ok()?;
        match path.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
            Some(p) => Some(PathBuf::from(p)),
            None => Some(path),
        }
    }

    #[cfg(target_os = "linux")]
    fn memory_file(data: &[u8]) -> io::Result<OwnedFd> {
        use std::io::{Seek, Write};
        let fd = nix::sys::memfd::memfd_create(
            c"hybrid-handover",
            nix::sys::memfd::MFdFlags::empty(),
        )?;
        let mut file = std::fs::File::from(fd);
        file.write_all(data)?;
        file.rewind()?;
        Ok(file.into())
    }

    #[cfg(all(unix, not(target_os = "linux")))]
    fn memory_file(_data: &[u8]) -> io::Result<OwnedFd> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[cfg(target_os = "linux")]
    fn exec_keeping(command: &mut Command, keep: &[RawFd]) -> io::Error {
        use std::os::unix::process::CommandExt as _;
        if let Err(e) = close_on_exec_except(keep) {
            return e;
        }
        command.exec()
    }

    #[cfg(all(unix, not(target_os = "linux")))]
    fn exec_keeping(_command: &mut Command, _keep: &[RawFd]) -> io::Error {
        io::ErrorKind::Unsupported.into()
    }
}

/// Marks every open descriptor above standard error close-on-exec except `keep`, which lose
/// the mark.
#[cfg(target_os = "linux")]
fn close_on_exec_except(keep: &[RawFd]) -> io::Result<()> {
    let open: Vec<RawFd> = std::fs::read_dir("/proc/self/fd")?
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .collect();
    for fd in open.into_iter().filter(|fd| *fd > 2) {
        let flag = if keep.contains(&fd) {
            0
        } else {
            libc::FD_CLOEXEC
        };
        // SAFETY: fcntl only changes the descriptor flag; a descriptor closed meanwhile (the
        // directory listing's own) makes it fail harmlessly.
        unsafe { libc::fcntl(fd, libc::F_SETFD, flag) };
    }
    Ok(())
}
