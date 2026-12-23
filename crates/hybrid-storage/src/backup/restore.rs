//! Restoring a backup into the server folder or a new folder, exporting an incremental backup
//! as a zip archive, and the restore scheduled for the next start.
//!
//! A running world is never overwritten: `/hybrid backup restore` only schedules the
//! restore in [`PENDING_RESTORE`]; the server applies it at its next start, after locking the
//! world and before reading it, and keeps the replaced worlds as a named backup first.

use hybrid_platform::fs::{self, File};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use zip::ZipWriter;

use super::store::{self, hex};
use super::{BEFORE_RESTORE, BackupSettings, Format, Root, format_of};

/// The file in the server folder naming the backup restored at the next start.
pub const PENDING_RESTORE: &str = "restore-pending.txt";

/// The file in a folder that a restore has emptied and not filled again yet: such a folder is
/// no world. It names the backup.
pub const UNFINISHED_RESTORE: &str = "restore-unfinished.txt";

/// What a restore wrote.
#[derive(Clone, Debug, Default)]
pub struct RestoreStats {
    /// Files written.
    pub files: u64,
    /// Bytes written.
    pub bytes: u64,
    /// The folders restored.
    pub folders: Vec<PathBuf>,
    /// The backup of the replaced worlds, made before.
    pub saved: Option<PathBuf>,
}

fn invalid(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

/// `path` (`/`-separated, from a backup) as a relative path that stays inside its folder.
fn safe_rel(path: &str) -> io::Result<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':', '\0']) {
            return Err(invalid(format!("unsafe path {path:?} in the backup")));
        }
        out.push(part);
    }
    Ok(out)
}

/// The roots of the backup `backup` with their target folders below `base`.
fn targets(backup: &Path, base: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let roots: Vec<Root> = match format_of(&backup.to_string_lossy()) {
        Format::Incremental => store::read(backup)?.roots,
        Format::Zip => {
            let zip = zip::ZipArchive::new(File::open(backup)?).map_err(io::Error::other)?;
            let comment = String::from_utf8_lossy(zip.comment()).into_owned();
            let mut lines = comment.lines();
            if lines.next() == Some(super::ZIP_ROOTS) {
                lines
                    .map(|line| {
                        let (top, rel) = line
                            .split_once('\t')
                            .ok_or_else(|| invalid("bad list of folders in the backup"))?;
                        Ok(Root {
                            top: top.to_owned(),
                            rel: rel.to_owned(),
                        })
                    })
                    .collect::<io::Result<_>>()?
            } else {
                let mut tops: Vec<String> = zip
                    .file_names()
                    .filter_map(|n| n.ok()?.split('/').next().map(str::to_owned))
                    .filter(|t| !t.is_empty())
                    .collect();
                tops.sort();
                tops.dedup();
                tops.into_iter()
                    .map(|top| Root {
                        rel: top.clone(),
                        top,
                    })
                    .collect()
            }
        }
    };
    roots
        .into_iter()
        .map(|r| {
            safe_rel(&r.top)?;
            Ok((r.top, base.join(safe_rel(&r.rel)?)))
        })
        .collect()
}

/// The folders the backup `backup` restores, relative to the server folder.
pub fn folders(backup: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(targets(backup, Path::new(""))?.into_values().collect())
}

/// The target of the file `path` of a backup with these `targets`.
fn target(targets: &BTreeMap<String, PathBuf>, path: &str) -> io::Result<PathBuf> {
    targets
        .iter()
        .filter_map(|(top, dir)| Some((top, dir, path.strip_prefix(top)?.strip_prefix('/')?)))
        .max_by_key(|(top, ..)| top.len())
        .ok_or_else(|| invalid(format!("file {path:?} outside the backup's folders")))
        .and_then(|(_, dir, rest)| Ok(dir.join(safe_rel(rest)?)))
}

/// Reads the whole backup without writing anything: every file is there and undamaged, belongs
/// into one of `targets`, and all of them fit on the disk of `base` once the targets are
/// emptied.
fn verify(backup: &Path, base: &Path, targets: &BTreeMap<String, PathBuf>) -> io::Result<()> {
    let mut size = 0_u64;
    match format_of(&backup.to_string_lossy()) {
        Format::Incremental => {
            let dir = backup.parent().unwrap_or(Path::new("."));
            let mut buf = vec![0u8; 256 * 1024];
            let mut checked = std::collections::HashSet::new();
            for file in store::read(backup)?.files {
                target(targets, &file.path)?;
                size = size.saturating_add(file.size);
                if checked.contains(&file.hash) {
                    continue;
                }
                let damaged = |e: String| invalid(format!("{} is damaged: {e}", file.path));
                let mut content = store::open_object(dir, &file.hash)
                    .map_err(|e| damaged(e.to_string()))?
                    .take(file.size.saturating_add(1));
                let hash = store::hash_reader(&mut content, &mut buf)
                    .map_err(|e| damaged(e.to_string()))?;
                if hash != file.hash {
                    return Err(damaged("its content has changed".to_owned()));
                }
                checked.insert(file.hash);
            }
        }
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(File::open(backup)?).map_err(io::Error::other)?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i).map_err(io::Error::other)?;
                if entry.is_dir() {
                    continue;
                }
                let name = entry.name().map_err(io::Error::other)?.into_owned();
                target(targets, &name)?;
                // The end of the entry checks its checksum.
                let len = io::copy(&mut entry, &mut io::sink())
                    .map_err(|e| invalid(format!("{name} is damaged: {e}")))?;
                size = size.saturating_add(len);
            }
        }
    }
    let replaced = targets.values().map(|dir| super::folder_size(dir)).sum();
    if let Some(free) = fs::free_space(base)
        && size > free.saturating_add(replaced)
    {
        let missing = size.saturating_sub(free.saturating_add(replaced));
        return Err(io::Error::new(
            io::ErrorKind::StorageFull,
            format!("{} MiB more disk space are needed", (missing >> 20) + 1),
        ));
    }
    Ok(())
}

/// Empties `dir` except its `session.lock`, the mark of the unfinished restore and the backup
/// folder `keep` (or a folder holding it).
fn clear(dir: &Path, keep: Option<&Path>) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_name() == "session.lock" || entry.file_name() == UNFINISHED_RESTORE {
            continue;
        }
        if keep.is_some_and(|k| fs::canonicalize(&path).is_ok_and(|p| k.starts_with(p))) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Writes `content` into `path` through a temp file; returns the bytes and their SHA-256.
fn write_file(path: &Path, content: &mut dyn Read, buf: &mut [u8]) -> io::Result<(u64, String)> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.restore.tmp", hybrid_platform::process::id()));
    let tmp = PathBuf::from(tmp);
    let result = (|| {
        let mut out = File::create(&tmp)?;
        let mut hasher = Sha256::new();
        let mut len = 0u64;
        loop {
            let n = match content.read(buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            len += n as u64;
        }
        out.sync_all()?;
        Ok((len, hex(&hasher.finalize())))
    })();
    match result {
        Ok(done) => {
            fs::rename(&tmp, path)?;
            Ok(done)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Restores the backup `backup` (a manifest or zip archive in the backup folder) below `base`:
/// every folder of the backup to its place relative to `base`. With `replace` the folders are
/// emptied first (their `session.lock` stays), once the whole backup was read without an
/// error; without, they must not exist or be empty. Incremental backups are checked against
/// their hashes while written.
pub fn restore(backup: &Path, base: &Path, replace: bool) -> io::Result<RestoreStats> {
    let targets = targets(backup, base)?;
    if replace {
        verify(backup, base, &targets)?;
    }
    write_out(backup, &targets, replace)
}

/// [`restore`] into `targets`, without reading the backup first.
fn write_out(
    backup: &Path,
    targets: &BTreeMap<String, PathBuf>,
    replace: bool,
) -> io::Result<RestoreStats> {
    let backup_dir = backup.parent().and_then(|d| fs::canonicalize(d).ok());
    for dir in targets.values() {
        if replace {
            fs::create_dir_all(dir)?;
            fs::write(
                dir.join(UNFINISHED_RESTORE),
                backup
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .as_bytes(),
            )?;
            clear(dir, backup_dir.as_deref())?;
        } else if fs::read_dir(dir).is_ok_and(|mut e| e.next().is_some()) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} is not empty", dir.display()),
            ));
        }
        fs::create_dir_all(dir)?;
    }
    let mut stats = RestoreStats {
        folders: targets.values().cloned().collect(),
        ..RestoreStats::default()
    };
    let mut buf = vec![0u8; 256 * 1024];
    match format_of(&backup.to_string_lossy()) {
        Format::Incremental => {
            let dir = backup.parent().unwrap_or(Path::new("."));
            for file in store::read(backup)?.files {
                let path = target(targets, &file.path)?;
                let mut content = store::open_object(dir, &file.hash)?;
                let (len, hash) = write_file(&path, &mut content, &mut buf)?;
                if hash != file.hash || len != file.size {
                    return Err(invalid(format!("{} is damaged in the backup", file.path)));
                }
                stats.files += 1;
                stats.bytes += len;
            }
        }
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(File::open(backup)?).map_err(io::Error::other)?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i).map_err(io::Error::other)?;
                if entry.is_dir() {
                    continue;
                }
                let path = target(targets, &entry.name().map_err(io::Error::other)?)?;
                let (len, _) = write_file(&path, &mut entry, &mut buf)?;
                stats.files += 1;
                stats.bytes += len;
            }
        }
    }
    if replace {
        for dir in targets.values() {
            fs::remove_file(dir.join(UNFINISHED_RESTORE))?;
        }
    }
    Ok(stats)
}

/// Writes the incremental backup `backup` as the zip archive `out` (deflate `level`, 0:
/// stored), with the same entries a zip backup has. Returns the archive's bytes.
pub fn export(backup: &Path, out: &Path, level: u8) -> io::Result<u64> {
    if format_of(&backup.to_string_lossy()) == Format::Zip {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the backup is a zip archive already",
        ));
    }
    let manifest = store::read(backup)?;
    let dir = backup.parent().unwrap_or(Path::new("."));
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = out.with_extension("zip.tmp");
    let result = (|| {
        let mut zip = ZipWriter::new(io::BufWriter::new(File::create(&tmp)?));
        for file in &manifest.files {
            let modified = hybrid_platform::time::UNIX_EPOCH
                .checked_add(std::time::Duration::from_nanos(file.modified));
            let options = super::zip_options(level, file.size, modified);
            zip.start_file(file.path.as_str(), options)
                .map_err(io::Error::other)?;
            io::copy(&mut store::open_object(dir, &file.hash)?, &mut zip)?;
        }
        if let Some(comment) = super::zip_comment(manifest.roots.iter()) {
            zip.set_comment(comment).map_err(io::Error::other)?;
        }
        let mut out = zip.finish().map_err(io::Error::other)?;
        out.flush()?;
        let file = out.into_inner().map_err(io::IntoInnerError::into_error)?;
        file.sync_all()?;
        Ok(file.metadata()?.len())
    })();
    match result {
        Ok(len) => {
            fs::rename(&tmp, out)?;
            Ok(len)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Schedules the restore of `backup` (its file name in the backup folder) for the next start
/// of the server in `base`.
pub fn schedule(base: &Path, backup: &str) -> io::Result<()> {
    let path = base.join(PENDING_RESTORE);
    let tmp = base.join(format!("{PENDING_RESTORE}.tmp"));
    fs::write(&tmp, format!("backup {backup}\n"))?;
    fs::rename(tmp, path)
}

/// The backup (file name) whose restore is scheduled in `base`.
pub fn pending(base: &Path) -> Option<String> {
    let text = fs::read_to_string(base.join(PENDING_RESTORE)).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("backup "))
        .map(|b| b.trim().to_owned())
}

/// Cancels the scheduled restore; whether one was scheduled.
pub fn cancel_pending(base: &Path) -> io::Result<bool> {
    match fs::remove_file(base.join(PENDING_RESTORE)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Applies the restore scheduled in the server folder `base` (the worlds must be locked and not
/// loaded): reads the whole backup, and only if nothing of it is damaged backs the folders it
/// replaces up as a named backup ([`BEFORE_RESTORE`]) of `name`, empties them and restores the
/// backup. The schedule is removed when done; an interrupted restore is done again at the next
/// call, without a second backup. `None` without a schedule.
pub fn apply_pending(
    base: &Path,
    name: &str,
    settings: &BackupSettings,
) -> io::Result<Option<RestoreStats>> {
    let marker = base.join(PENDING_RESTORE);
    let text = match fs::read_to_string(&marker) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let file = text
        .lines()
        .find_map(|l| l.strip_prefix("backup "))
        .map(str::trim)
        .filter(|f| !f.is_empty() && !f.contains(['/', '\\']))
        .ok_or_else(|| invalid(format!("{} names no backup", marker.display())))?;
    let backup = settings.directory.join(file);
    if !backup.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "the backup {} to restore is missing; delete {} to start without restoring",
                backup.display(),
                marker.display()
            ),
        ));
    }
    let mut saved = text
        .lines()
        .find_map(|l| l.strip_prefix("saved "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| settings.directory.join(s));
    let kept = |saved: &Option<PathBuf>| match saved {
        Some(saved) => format!(
            ". The worlds as they were before are in the backup {}",
            saved.display()
        ),
        None => String::new(),
    };
    let targets = targets(&backup, base)?;
    if let Err(e) = verify(&backup, base, &targets) {
        // A restore that was interrupted before has emptied folders already.
        let text = if targets
            .values()
            .any(|d| d.join(UNFINISHED_RESTORE).exists())
        {
            format!("{e}. Restore another backup{}", kept(&saved))
        } else {
            format!(
                "{e}. Nothing was changed. Delete {} to start without restoring, or restore \
                 another backup",
                marker.display()
            )
        };
        return Err(io::Error::new(e.kind(), text));
    }
    if !text.lines().any(|l| l.starts_with("saved")) {
        let folders: Vec<PathBuf> = targets
            .values()
            .filter(|d| fs::read_dir(d).is_ok_and(|mut e| e.next().is_some()))
            .cloned()
            .collect();
        if !folders.is_empty() {
            let path = super::write_backup(name, Some(BEFORE_RESTORE), base, &folders, settings)?;
            log::info!("Saved the worlds before the restore as {}", path.display());
            saved = Some(path);
        }
        let line = saved
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tmp = base.join(format!("{PENDING_RESTORE}.tmp"));
        fs::write(&tmp, format!("{text}saved {line}\n"))?;
        fs::rename(&tmp, &marker)?;
    }
    let mut stats = write_out(&backup, &targets, true).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!(
                "{e}. The restore is not finished and starts again at the next start{}",
                kept(&saved)
            ),
        )
    })?;
    stats.saved = saved;
    fs::remove_file(&marker)?;
    Ok(Some(stats))
}
