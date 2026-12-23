//! Crash-safe file writes and NBT files.
//!
//! A file is written to a new `<name>.<pid>-<n>.tmp`, synced, and renamed over the old one, so a crash leaves
//! either the old or the new file complete. With `keep_old` the previous version stays as
//! `<name>_old` (Vanilla's `level.dat_old` and `<uuid>.dat_old`), and reads fall back to it when
//! the file itself is missing or damaged.

use hybrid_platform::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_nbt::Compound;

use crate::compression::{Compression, MAX_RECORD, record_budget};

/// `<path>` with `suffix` appended to its file name.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Writes `bytes` to `path` atomically. With `keep_old` the previous file becomes
/// `<path>_old`; it is linked before the new file replaces it, so `path` itself is never
/// missing.
///
/// Only the replacing rename is required: a target without `fsync` (`Unsupported`) writes
/// without it, and a previous version that cannot be kept (no links, no permission calls)
/// does not keep the new one from being saved. A failed write leaves no temp file behind.
pub fn write_atomic(path: &Path, bytes: &[u8], keep_old: bool) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let (tmp, file) = create_temp(path)?;
    // Through the platform's positional write: a fresh file, so offset 0 is a plain write.
    let written = fs::write_all_at(&file, bytes, 0).and_then(|()| {
        if crate::new_world::synced_later(path) {
            return Ok(());
        }
        sync(&file)
    });
    // Closed before the rename: some file systems cannot rename an open file.
    drop(file);
    if let Err(e) = written {
        // A full disk leaves a partial temp file; the old file is untouched.
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if keep_old && path.exists() {
        keep_previous(path);
    }
    let renamed = fs::rename(&tmp, path);
    if renamed.is_err() {
        // The caller keeps the bytes and writes them again; the temp file would only pile up.
        let _ = fs::remove_file(&tmp);
    }
    renamed
}

/// Syncs `file`; a target that has no sync (`ENOSYS`) writes without it.
pub(crate) fn sync(file: &File) -> io::Result<()> {
    match file.sync_all() {
        Err(e) if e.kind() == io::ErrorKind::Unsupported => Ok(()),
        other => other,
    }
}

/// Keeps `path` as `<path>_old`: a hard link, else a plain copy of its bytes (no permission
/// calls, which some file systems lack). A failure only loses the previous version.
fn keep_previous(path: &Path) {
    let old = with_suffix(path, "_old");
    let kept = match fs::remove_file(&old) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => fs::hard_link(path, &old).or_else(|_| fs::write(&old, fs::read(path)?)),
    };
    if let Err(e) = kept {
        log::warn!(
            "Cannot keep the previous version of {} as {}: {e}",
            path.display(),
            old.display()
        );
    }
}

/// A new temp file next to `path`: `<name>.<pid>-<n>.tmp`, created exclusively, so neither a
/// leftover file nor a symbolic link of that name is written through.
pub(crate) fn create_temp(path: &Path) -> io::Result<(PathBuf, File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = with_suffix(
            path,
            &format!(".{}-{n}.tmp", hybrid_platform::process::id()),
        );
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// Refuses a world folder that contains symbolic links, like Vanilla: saving would write
/// through them to places outside the world. `dir` itself may be a link; a missing `dir` is
/// fine.
pub fn refuse_links(dir: &Path) -> io::Result<()> {
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "{} is a symbolic link; a world may not contain links, put what it \
                         points to in its place",
                        entry.path().display()
                    ),
                ));
            }
            if kind.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    Ok(())
}

/// Writes `root` as a gzip-compressed named NBT file (Vanilla's `NbtIo.writeCompressed`).
pub fn write_gzip_nbt(path: &Path, root: &Compound, keep_old: bool) -> io::Result<()> {
    let mut raw = Vec::with_capacity(4096);
    hybrid_nbt::write::write_named("", root, &mut raw).map_err(io::Error::other)?;
    write_atomic(path, &Compression::Gzip.compress(&raw)?, keep_old)
}

/// Copies a file that cannot be read to `<name>.corrupted-<hash of its bytes>` next to it
/// (once per content), so a later save over it loses nothing (#167). Vanilla does the same for
/// player files only (`<uuid>_corrupted_<time>.dat`). Whether the copy exists now.
pub fn keep_damaged(path: &Path, bytes: &[u8]) -> bool {
    let hash = twox_hash::XxHash3_64::oneshot(bytes);
    let copy = with_suffix(path, &format!(".corrupted-{hash:016x}"));
    if copy.exists() {
        return true;
    }
    match write_atomic(&copy, bytes, false) {
        Ok(()) => {
            log::warn!(
                "{} is damaged; a copy is kept as {}",
                path.display(),
                copy.display()
            );
            true
        }
        Err(e) => {
            log::error!(
                "{} is damaged and couldn't be copied to {}: {e}",
                path.display(),
                copy.display()
            );
            false
        }
    }
}

/// Largest compressed NBT file read: what the largest record the server writes
/// ([`MAX_RECORD`]) can take compressed, with room for incompressible data.
pub const MAX_FILE: u64 = (MAX_RECORD + MAX_RECORD / 8) as u64;

/// The bytes of `path`, at most `limit` of them; a larger file is an error and is not read.
pub fn read_limited(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    if len > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {len} bytes, more than {limit}", path.display()),
        ));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or_default());
    file.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Reads a gzip-compressed named NBT file; `None` if it does not exist. A damaged file is an
/// error and is kept as a copy ([`keep_damaged`]).
pub fn read_gzip_nbt(path: &Path) -> io::Result<Option<Compound>> {
    let bytes = match read_limited(path, MAX_FILE) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    match decode_gzip_nbt(path, &bytes) {
        Ok(root) => Ok(Some(root)),
        Err(e) => {
            keep_damaged(path, &bytes);
            Err(e)
        }
    }
}

/// Decodes the bytes of a gzip-compressed named NBT file read from `path`.
pub fn decode_gzip_nbt(path: &Path, bytes: &[u8]) -> io::Result<Compound> {
    Compression::Gzip.decompress(bytes).and_then(|raw| {
        hybrid_nbt::read::read_named(&mut raw.as_slice(), &mut record_budget(&raw)?).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {e:?}", path.display()),
            )
        })
    })
}

/// Reads `path` like [`read_gzip_nbt`], falling back to `<path>_old` when `path` is missing or
/// damaged (Vanilla does the same for `level.dat` and player files). An error only when neither
/// can be read and `path` exists.
pub fn read_gzip_nbt_or_old(path: &Path) -> io::Result<Option<Compound>> {
    let err = match read_gzip_nbt(path) {
        Ok(Some(root)) => return Ok(Some(root)),
        Ok(None) => None,
        Err(e) => Some(e),
    };
    let old = with_suffix(path, "_old");
    match read_gzip_nbt(&old) {
        Ok(Some(root)) => {
            log::warn!(
                "{} is {}, using {}",
                path.display(),
                if err.is_some() { "damaged" } else { "missing" },
                old.display()
            );
            Ok(Some(root))
        }
        _ => err.map_or(Ok(None), Err),
    }
}

pub(crate) fn sync_parent(path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        sync_directory(dir)?;
    }
    Ok(())
}

pub(crate) fn sync_directory(dir: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_keeps_old_and_falls_back() {
        let dir = hybrid_platform::env::temp_dir()
            .join(format!("hybrid-files-{}", hybrid_platform::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("level.dat");
        let one = Compound::new().with("n", 1);
        let two = Compound::new().with("n", 2);
        write_gzip_nbt(&path, &one, true).unwrap();
        assert!(!with_suffix(&path, "_old").exists());
        write_gzip_nbt(&path, &two, true).unwrap();
        assert_eq!(
            read_gzip_nbt(&with_suffix(&path, "_old")).unwrap(),
            Some(one)
        );
        assert_eq!(read_gzip_nbt_or_old(&path).unwrap(), Some(two.clone()));
        assert!(!with_suffix(&path, ".tmp").exists());
        // A damaged file: the previous version is read.
        fs::write(&path, b"garbage").unwrap();
        assert_eq!(
            read_gzip_nbt_or_old(&path).unwrap(),
            Some(Compound::new().with("n", 1))
        );
        // ... and kept aside once, so the next save over it loses nothing.
        assert!(read_gzip_nbt(&path).is_err());
        let kept: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.starts_with("level.dat.corrupted-"))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(fs::read(dir.join(&kept[0])).unwrap(), b"garbage");
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read_gzip_nbt_or_old(&path).unwrap(), None);
    }

    #[test]
    fn failed_write_leaves_no_temp_file() {
        let dir = hybrid_platform::env::temp_dir().join(format!(
            "hybrid-files-failed-{}",
            hybrid_platform::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        // A non-empty folder where the file should go: the rename fails.
        let path = dir.join("data").join("raids.dat");
        fs::create_dir_all(path.join("inside")).unwrap();
        assert!(write_atomic(&path, b"bytes", false).is_err());
        let left: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // A missing parent folder is created.
        let fresh = dir.join("new").join("data").join("weather.dat");
        write_atomic(&fresh, b"bytes", true).unwrap();
        assert_eq!(fs::read(&fresh).unwrap(), b"bytes");
        fs::remove_dir_all(&dir).unwrap();
    }
}
