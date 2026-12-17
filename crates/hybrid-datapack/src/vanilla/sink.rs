//! Where the extracted Vanilla data pack goes: a folder of its files, or, where the platform
//! serves folders straight from archives ([`hybrid_platform::fs::folder_archive`]), one
//! archive of stored entries that becomes the pack's folder. Thousands of small files are slow
//! to write and to open there (a browser's storage); one archive is written at once.

use std::io::{self, Cursor, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hybrid_platform::fs::File;
use zip::write::SimpleFileOptions;

use super::COMPLETE;
use crate::{Error, io_err};

/// The files of one attempt to extract the pack, below the temporary folder `dir`.
pub(super) struct Sink {
    dir: PathBuf,
    archive: Option<Archive>,
}

/// The archive being built in place of the folder `dir`: in memory (about 10 MB), since each
/// entry would cost the storage several small writes and seeks; written at once when complete.
struct Archive {
    /// The temporary archive file, renamed to `target` when written.
    path: PathBuf,
    target: PathBuf,
    writer: Mutex<zip::ZipWriter<Cursor<Vec<u8>>>>,
}

impl Sink {
    /// An empty sink for the pack whose folder will be `pack`, extracted to the temporary
    /// folder `dir` (or to the archive `dir` with the ending `.zip`).
    pub(super) fn new(dir: &Path, pack: &Path) -> Result<Sink, Error> {
        let Some(target) = hybrid_platform::fs::folder_archive(pack) else {
            if dir.exists() {
                hybrid_platform::fs::remove_dir_all(dir).map_err(io_err(dir))?;
            }
            hybrid_platform::fs::create_dir_all(dir).map_err(io_err(dir))?;
            return Ok(Sink {
                dir: dir.to_owned(),
                archive: None,
            });
        };
        // Not named like a folder archive while it is incomplete.
        let path = dir.with_extension("zip");
        Ok(Sink {
            dir: dir.to_owned(),
            archive: Some(Archive {
                path,
                target,
                writer: Mutex::new(zip::ZipWriter::new(Cursor::new(Vec::new()))),
            }),
        })
    }

    /// The folder the files go below.
    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Whether the files go into an archive (no folders to create).
    pub(super) fn is_archive(&self) -> bool {
        self.archive.is_some()
    }

    /// Writes `bytes` as the file `to` below [`Sink::dir`], creating its folder if needed.
    pub(super) fn put(&self, to: &Path, bytes: &[u8]) -> io::Result<()> {
        let Some(archive) = &self.archive else {
            return hybrid_platform::fs::write(to, bytes).or_else(|e| {
                if e.kind() != io::ErrorKind::NotFound {
                    return Err(e);
                }
                if let Some(parent) = to.parent() {
                    hybrid_platform::fs::create_dir_all(parent)?;
                }
                hybrid_platform::fs::write(to, bytes)
            });
        };
        let name = entry_name(&self.dir, to)?;
        let mut writer = archive
            .writer
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        writer
            .start_file(name, stored())
            .map_err(io::Error::other)?;
        writer.write_all(bytes)
    }

    /// Marks the pack complete and puts it in place as `pack`, unless another process finished
    /// first.
    pub(super) fn finish(self, pack: &Path) -> Result<(), Error> {
        let Some(archive) = self.archive else {
            return finish_folder(&self.dir, pack);
        };
        let mut writer = archive
            .writer
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let path = &archive.path;
        writer
            .start_file(COMPLETE, stored())
            .map_err(|e| Error::Jar(path.clone(), e.to_string()))?;
        let bytes = writer
            .finish()
            .map_err(|e| Error::Jar(path.clone(), e.to_string()))?
            .into_inner();
        if pack.join(COMPLETE).exists() {
            return Ok(());
        }
        let mut file = File::create(path).map_err(io_err(path))?;
        file.write_all(&bytes).map_err(io_err(path))?;
        drop(file);
        hybrid_platform::fs::rename(path, &archive.target).map_err(io_err(&archive.target))
    }

    /// Removes what this attempt wrote (an archive is still only in memory).
    pub(super) fn discard(self) {
        if self.archive.is_none() {
            let _ = hybrid_platform::fs::remove_dir_all(&self.dir);
        }
    }
}

/// Stored entries: the host reads them without inflating.
fn stored() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
}

/// `to`'s name in the archive of the folder `dir`.
fn entry_name(dir: &Path, to: &Path) -> io::Result<String> {
    let rel = to
        .strip_prefix(dir)
        .map_err(|_| io::Error::other(format!("{} is outside the pack", to.display())))?;
    let parts: Option<Vec<&str>> = rel.iter().map(|p| p.to_str()).collect();
    parts
        .map(|p| p.join("/"))
        .ok_or_else(|| io::Error::other(format!("{} is not UTF-8", to.display())))
}

/// Marks the folder `tmp` complete and renames it to `pack`.
fn finish_folder(tmp: &Path, pack: &Path) -> Result<(), Error> {
    File::create(tmp.join(COMPLETE)).map_err(io_err(tmp))?;
    if pack.join(COMPLETE).exists() {
        // Another process finished first.
        let _ = hybrid_platform::fs::remove_dir_all(tmp);
        return Ok(());
    }
    if pack.exists() && !pack.join(COMPLETE).exists() {
        hybrid_platform::fs::remove_dir_all(pack).map_err(io_err(pack))?;
    }
    if let Err(e) = hybrid_platform::fs::rename(tmp, pack) {
        let _ = hybrid_platform::fs::remove_dir_all(tmp);
        if pack.join(COMPLETE).exists() {
            return Ok(());
        }
        return Err(io_err(pack)(e));
    }
    Ok(())
}
