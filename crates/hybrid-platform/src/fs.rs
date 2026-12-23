//! Files and folders.
//!
//! The types and functions are std's on every target (std implements them for each, on WASI
//! through the host's file system), so the core uses `hybrid_platform::fs` exactly like
//! `std::fs`. What std offers only per operating system is here as one function each, served
//! by the backend: positional reads and writes (the region files), files and folders only the
//! owner may read (keys, secrets), and symbolic links.

pub use std::fs::*;

use std::io;
use std::path::{Path, PathBuf};

use crate::Current;

/// What a backend does with files beyond std's common API.
pub trait Files {
    /// Fills `buf` from `file` at `offset`, without moving a shared cursor.
    fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()>;
    /// Writes all of `buf` into `file` at `offset`, without moving a shared cursor.
    fn write_all_at(file: &File, buf: &[u8], offset: u64) -> io::Result<()>;
    /// Makes `options` create a file only its owner may read and write, where the target has
    /// such permissions.
    fn owner_only(options: &mut OpenOptions);
    /// Makes `options` open a symbolic link itself or fail, where the target has such a flag.
    fn no_follow(options: &mut OpenOptions);
    /// Lets only the owner into the folder `path`, where the target has such permissions.
    fn restrict_dir(path: &Path) -> io::Result<()>;
    /// Whether every user of the machine may read the file of `metadata`.
    fn readable_by_everyone(metadata: &Metadata) -> bool;
    /// Makes `link` a symbolic link to `original`, which is a folder if `dir`.
    fn symlink(original: &Path, link: &Path, dir: bool) -> io::Result<()>;
    /// Gives `file` the owner of `like`, where the target has owners and allows it.
    fn copy_owner(like: &Metadata, file: &Path);
    /// Bytes free on the disk of the existing path `path`, where the target tells.
    fn free_space(path: &Path) -> Option<u64>;
    /// Waits for the exclusive lock of `file`.
    fn lock(file: &File) -> io::Result<()>;
    /// Takes the exclusive lock of `file` for this process without waiting.
    fn try_lock(file: &File) -> Result<(), TryLockError>;
    /// Releases the lock of `file` at once.
    fn unlock(file: &File) -> io::Result<()>;
    /// The archive whose files the target serves as the read-only folder `dir`, where it has
    /// such folders ([`folder_archive`]).
    fn folder_archive(_dir: &Path) -> Option<PathBuf> {
        None
    }
}

/// Fills `buf` from `file` at `offset`, without moving a shared cursor (several threads may
/// read one file at once).
pub fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    <Current as Files>::read_exact_at(file, buf, offset)
}

/// Writes all of `buf` into `file` at `offset`, without moving a shared cursor.
pub fn write_all_at(file: &File, buf: &[u8], offset: u64) -> io::Result<()> {
    #[cfg(feature = "fault-injection")]
    faults::check()?;
    <Current as Files>::write_all_at(file, buf, offset)
}

/// Makes `options` create a file only its owner may read and write (mode 600 on Unix); a file
/// that exists keeps its permissions.
pub fn owner_only(options: &mut OpenOptions) -> &mut OpenOptions {
    <Current as Files>::owner_only(options);
    options
}

/// Opens the file `path` for reading unless it is a symbolic link (or no plain file): for a
/// folder somebody else writes to.
pub fn open_plain(path: &Path) -> io::Result<File> {
    let refused = || io::Error::new(io::ErrorKind::InvalidInput, "it is a link or no plain file");
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err(refused());
    }
    let mut options = OpenOptions::new();
    <Current as Files>::no_follow(options.read(true));
    let file = options.open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(refused())
    }
}

/// Lets only the owner into the folder `path` (mode 700 on Unix).
pub fn restrict_dir(path: &Path) -> io::Result<()> {
    <Current as Files>::restrict_dir(path)
}

/// Whether every user of the machine may read the file of `metadata` (false where the target
/// has no such permissions).
pub fn readable_by_everyone(metadata: &Metadata) -> bool {
    <Current as Files>::readable_by_everyone(metadata)
}

/// Makes `link` a symbolic link to `original`, which is a folder if `dir` (Windows tells the
/// two kinds apart). Fails with [`io::ErrorKind::Unsupported`] where the target has none.
pub fn symlink(original: &Path, link: &Path, dir: bool) -> io::Result<()> {
    <Current as Files>::symlink(original, link, dir)
}

/// Gives `file` the owner (user and group) of the file of `like`, where the target has owners
/// and the process may (an update keeps the program's owner). Does nothing otherwise.
pub fn copy_owner(like: &Metadata, file: &Path) {
    <Current as Files>::copy_owner(like, file);
}

/// Waits for the exclusive lock of `file` where the host allows shared folders.
pub fn lock(file: &File) -> io::Result<()> {
    <Current as Files>::lock(file)
}

/// Takes the exclusive lock of `file` for this process without waiting (`session.lock`). Where
/// the target has no file locks, the host gives the folder to one server and this succeeds.
pub fn try_lock(file: &File) -> Result<(), TryLockError> {
    <Current as Files>::try_lock(file)
}

/// Releases the lock of `file` at once. Closing the file alone keeps it locked as long as a
/// child process that is just starting still has its copy of the open file.
pub fn unlock(file: &File) -> io::Result<()> {
    <Current as Files>::unlock(file)
}

/// Where the target serves folders straight from a ZIP archive of stored (uncompressed) entries:
/// the archive file that makes `dir` such a folder once it exists, read-only, with the archive's
/// files. The web shell's host does, since its browser storage writes and opens each small file
/// slowly; `None` elsewhere, where a folder of many files is written as one.
pub fn folder_archive(dir: &Path) -> Option<PathBuf> {
    <Current as Files>::folder_archive(dir)
}

/// Bytes free on the disk of `path` (or of its nearest existing parent); `None` where the
/// target does not tell.
pub fn free_space(path: &Path) -> Option<u64> {
    let mut existing = path;
    while !existing.exists() {
        existing = existing.parent()?;
    }
    <Current as Files>::free_space(existing)
}

/// Writes that fail on purpose, for tests of what a full disk or quota does (feature
/// `fault-injection`, never in a release build): while set, [`write_all_at`] fails with the
/// chosen error before it writes anything. The setting is for the whole process, so a test
/// that uses it runs alone in its test binary.
#[cfg(feature = "fault-injection")]
pub mod faults {
    use std::io;
    use std::sync::Mutex;

    static FAIL: Mutex<Option<io::ErrorKind>> = Mutex::new(None);

    /// Makes every write fail with `kind` from now on (`ErrorKind::StorageFull` is `ENOSPC`),
    /// or work again with `None`.
    pub fn fail_writes(kind: Option<io::ErrorKind>) {
        *FAIL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = kind;
    }

    pub(super) fn check() -> io::Result<()> {
        match *FAIL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            Some(kind) => Err(kind.into()),
            None => Ok(()),
        }
    }
}
