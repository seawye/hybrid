//! Backups of a world's folders, made while the server runs: incremental ones (a manifest per
//! backup and content-addressed objects, so unchanged files are stored once) or zip archives.
//!
//! The server saves first, then a background thread reads the files. Small files are written
//! atomically (temp file and rename) and read as they are; region files are copied aside while
//! no chunk is written into them ([`gate`](crate::region::gate)), so every chunk in a backup is
//! complete. Ticks never wait for a backup.
//!
//! Every backup is a complete snapshot: [`restore`] puts it back, [`export`] writes an
//! incremental one as a zip archive, and [`remote`] mirrors the backups to S3-compatible storage.

pub mod remote;
mod restore;
mod store;
#[cfg(test)]
mod tests;

use hybrid_platform::fs::{self, File};
use hybrid_platform::time::{SystemTime, UNIX_EPOCH};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

pub use restore::{
    PENDING_RESTORE, RestoreStats, UNFINISHED_RESTORE, apply_pending, cancel_pending, export,
    folders, pending, restore, schedule,
};
pub use store::OBJECTS;
pub(crate) use store::hash_reader;

/// How backups are stored (`backup.format`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Format {
    /// A manifest per backup; the files are stored once by content in `objects/`.
    #[default]
    Incremental,
    /// A zip archive per backup with every file.
    Zip,
}

/// Where and how backups are written.
#[derive(Clone, Debug)]
pub struct BackupSettings {
    /// The folder of the backups.
    pub directory: PathBuf,
    /// Unnamed backups kept; older ones are deleted. 0 keeps all.
    pub keep: u32,
    /// Compression level 1..=9 (zip: deflate, incremental: zstd); 0 stores uncompressed.
    pub compression_level: u8,
    /// Incremental or zip.
    pub format: Format,
}

/// A folder of a backup: its name in the backup and where it lies relative to the server
/// folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    /// What the paths of its files in the backup start with: its path relative to the server
    /// folder (before Beta.38 only its last part), its name for a folder elsewhere.
    pub top: String,
    /// The folder relative to the server folder (`/`-separated).
    pub rel: String,
}

/// A backup in the backup folder.
#[derive(Clone, Debug)]
pub struct BackupEntry {
    /// The file (`<name>-<stamp>[-<label>].zip|.manifest`).
    pub path: PathBuf,
    /// `YYYY-MM-DD_HH-MM-SS` (UTC).
    pub stamp: String,
    /// The name given to it; named backups are never deleted by `keep`.
    pub label: Option<String>,
    /// Zip or incremental.
    pub format: Format,
    /// Bytes of the world it holds (incremental) or of the archive (zip).
    pub size: u64,
    /// Bytes this backup added to the folder: the archive, or the objects it stored first.
    pub added: u64,
    /// When the file was written.
    pub modified: Option<SystemTime>,
}

impl BackupEntry {
    /// The stamp with the label, e.g. `2026-12-05_15-00-00 [before-update]`.
    pub fn display(&self) -> String {
        match &self.label {
            Some(label) => format!("{} [{label}]", self.stamp),
            None => self.stamp.clone(),
        }
    }
}

/// The longest label of a named backup.
pub const MAX_LABEL: usize = 48;

/// The label of the backup made of the worlds a restore replaces.
pub const BEFORE_RESTORE: &str = "before-restore";

/// Length of the time stamp `YYYY-MM-DD_HH-MM-SS` in a backup name.
const STAMP_LEN: usize = 19;

/// File name suffix of incremental backups.
const MANIFEST: &str = ".manifest";

/// Whether `label` may name a backup: 1 to [`MAX_LABEL`] ASCII letters, digits, `-` and `_`.
#[must_use]
pub fn valid_label(label: &str) -> bool {
    (1..=MAX_LABEL).contains(&label.len())
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The time stamp and label of the backup `file` of `name`
/// (`<name>-<stamp>[-<label>].zip|.manifest`); `None` for other files.
#[must_use]
pub fn archive_parts<'a>(file: &'a str, name: &str) -> Option<(&'a str, Option<&'a str>)> {
    let rest = file.strip_prefix(name)?.strip_prefix('-')?;
    let rest = rest
        .strip_suffix(".zip")
        .or_else(|| rest.strip_suffix(".ZIP"))
        .or_else(|| rest.strip_suffix(MANIFEST))?;
    let stamp = rest.get(..STAMP_LEN)?;
    let stamp_ok = stamp.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 | 13 | 16 => b == b'-',
        10 => b == b'_',
        _ => b.is_ascii_digit(),
    });
    if !stamp_ok {
        return None;
    }
    match &rest[STAMP_LEN..] {
        "" => Some((stamp, None)),
        tail => tail
            .strip_prefix('-')
            .filter(|l| valid_label(l))
            .map(|l| (stamp, Some(l))),
    }
}

fn format_of(file: &str) -> Format {
    if has_ext(file, "manifest") {
        Format::Incremental
    } else {
        Format::Zip
    }
}

/// The backups of `name` in `dir`, newest first. Reads the head of every manifest.
pub fn list(dir: &Path, name: &str) -> Vec<BackupEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<BackupEntry> = entries
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let (stamp, label) = archive_parts(&file, name)?;
            let meta = e.metadata().ok()?;
            let format = format_of(&file);
            let (size, added) = match format {
                Format::Zip => (meta.len(), meta.len()),
                Format::Incremental => store::read_head(&e.path())
                    .map(|h| (h.size, h.added_bytes))
                    .unwrap_or_default(),
            };
            Some(BackupEntry {
                path: e.path(),
                stamp: stamp.to_owned(),
                label: label.map(str::to_owned),
                format,
                size,
                added,
                modified: meta.modified().ok(),
            })
        })
        .collect();
    list.sort_by(|a, b| b.path.cmp(&a.path));
    list
}

/// The backup of `name` that `arg` names: `latest`, its stamp, its label (the newest with it)
/// or its file name.
pub fn resolve(dir: &Path, name: &str, arg: &str) -> Option<BackupEntry> {
    let list = list(dir, name);
    if arg.eq_ignore_ascii_case("latest") {
        return list.into_iter().next();
    }
    list.into_iter().find(|b| {
        b.stamp == arg
            || b.label.as_deref() == Some(arg)
            || b.path.file_name().is_some_and(|f| f == arg)
    })
}

/// Bytes of the backup folder: the archives, manifests and objects.
pub fn folder_size(dir: &Path) -> u64 {
    fn walk(dir: &Path) -> u64 {
        fs::read_dir(dir).map_or(0, |entries| {
            entries
                .flatten()
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => walk(&e.path()),
                    _ => e.metadata().map_or(0, |m| m.len()),
                })
                .sum()
        })
    }
    walk(dir)
}

/// The roots of `sources`, each under its path relative to `base`: two folders with the same
/// last part (dimensions of two data packs) never mix. Two with the same path are an error.
fn roots(base: &Path, sources: &[PathBuf]) -> io::Result<Vec<(Root, PathBuf)>> {
    let mut roots: Vec<(Root, PathBuf)> = Vec::new();
    for source in sources.iter().filter(|s| s.is_dir()) {
        let Some(name) = source.file_name() else {
            continue;
        };
        let rel = source
            .strip_prefix(base)
            .ok()
            .map(|r| {
                r.components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| name.to_string_lossy().into_owned());
        if let Some((_, other)) = roots.iter().find(|(r, _)| r.rel == rel) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "{} and {} would be the same folder in the backup",
                    other.display(),
                    source.display()
                ),
            ));
        }
        let top = rel.clone();
        roots.push((Root { top, rel }, source.clone()));
    }
    Ok(roots)
}

/// The first line of a zip backup's comment that lists its roots, one per line. Only a backup
/// with a root deeper than one folder has it: else the first folders of the archive are the
/// roots.
const ZIP_ROOTS: &str = "hybrid-roots";

/// The comment of a zip backup of `roots`, `None` if its folders tell them.
fn zip_comment<'a>(roots: impl Iterator<Item = &'a Root> + Clone) -> Option<String> {
    roots.clone().any(|r| r.top.contains('/')).then(|| {
        roots.fold(ZIP_ROOTS.to_owned(), |text, r| {
            format!("{text}\n{}\t{}", r.top, r.rel)
        })
    })
}

/// Writes a backup of the folders `sources` (each under its path relative to the server folder
/// `base`) into `<directory>/<name>-<UTC date and time>[-<label>]` in the
/// configured format, then deletes the oldest unnamed backups of `name` beyond `keep` and the
/// objects no backup needs any more; named backups (with a label) and the one whose restore is
/// scheduled in `base` are never deleted. Returns the backup's file.
pub fn create_backup(
    name: &str,
    label: Option<&str>,
    base: &Path,
    sources: &[PathBuf],
    settings: &BackupSettings,
) -> io::Result<PathBuf> {
    let path = write_backup(name, label, base, sources, settings)?;
    prune(
        &settings.directory,
        name,
        settings.keep,
        pending(base).as_deref(),
    )?;
    if (settings.format == Format::Incremental || store::has_objects(&settings.directory))
        && let Err(e) = store::collect_garbage(&settings.directory)
    {
        log::warn!("Cannot delete unused backup data: {e}");
    }
    Ok(path)
}

/// Writes a backup without deleting old ones.
fn write_backup(
    name: &str,
    label: Option<&str>,
    base: &Path,
    sources: &[PathBuf],
    settings: &BackupSettings,
) -> io::Result<PathBuf> {
    if label.is_some_and(|l| !valid_label(l)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid backup name",
        ));
    }
    fs::create_dir_all(&settings.directory)?;
    let now = hybrid_platform::time::wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, mo, d, h, mi, s) = utc(now);
    let label = label.map(|l| format!("-{l}")).unwrap_or_default();
    let suffix = match settings.format {
        Format::Zip => ".zip",
        Format::Incremental => MANIFEST,
    };
    let file_name = format!("{name}-{y:04}-{mo:02}-{d:02}_{h:02}-{mi:02}-{s:02}{label}{suffix}");
    let path = settings.directory.join(&file_name);
    let tmp = settings.directory.join(format!("{file_name}.tmp"));
    let skip = fs::canonicalize(&settings.directory).ok();
    let roots = roots(base, sources)?;
    let result = match settings.format {
        Format::Zip => write_zip(&tmp, &roots, settings, skip.as_deref()),
        Format::Incremental => {
            let previous = list(&settings.directory, name)
                .into_iter()
                .find(|b| b.format == Format::Incremental);
            store::create(
                &tmp,
                &roots,
                settings,
                skip.as_deref(),
                previous.as_ref().map(|b| b.path.as_path()),
            )
        }
    };
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, &path)?;
    Ok(path)
}

fn write_zip(
    tmp: &Path,
    roots: &[(Root, PathBuf)],
    settings: &BackupSettings,
    skip: Option<&Path>,
) -> io::Result<()> {
    let mut zip = ZipWriter::new(io::BufWriter::new(File::create(tmp)?));
    for (root, source) in roots {
        walk(source, &root.top, skip, &mut |path, inner, name| {
            add_file(&mut zip, path, inner, name, settings)
        })?;
    }
    if let Some(comment) = zip_comment(roots.iter().map(|(r, _)| r)) {
        zip.set_comment(comment).map_err(io::Error::other)?;
    }
    let mut out = zip.finish().map_err(io::Error::other)?;
    out.flush()?;
    out.into_inner()
        .map_err(io::IntoInnerError::into_error)?
        .sync_all()
}

/// Calls `f(path, inner name, file name)` for every file below `dir` that belongs into a
/// backup, sorted by name: not `session.lock`, temp files or the backup folder `skip`.
fn walk(
    dir: &Path,
    prefix: &str,
    skip: Option<&Path>,
    f: &mut dyn FnMut(&Path, &str, &str) -> io::Result<()>,
) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        // Removed since the folder was listed, like a file ([`add_file`]).
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let mut entries: Vec<_> = entries.collect::<Result<_, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let kind = entry.file_type()?;
        let inner = format!("{prefix}/{name}");
        if kind.is_dir() {
            if skip.is_some_and(|s| fs::canonicalize(&path).is_ok_and(|p| p == s)) {
                continue;
            }
            walk(&path, &inner, skip, f)?;
        } else if kind.is_file() && name != "session.lock" && !has_ext(&name, "tmp") {
            f(&path, &inner, &name)?;
        }
    }
    Ok(())
}

/// Whether `name` is a region file, which changes in place.
fn is_region(name: &str) -> bool {
    has_ext(name, "mca") || has_ext(name, "vwr")
}

/// Whether the file `name` has the extension `ext`, in any case.
fn has_ext(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// Copies the region file `path` (named `name`) into `directory` while no chunk is written into
/// it; the caller removes the copy.
fn copy_region(path: &Path, name: &str, directory: &Path) -> io::Result<PathBuf> {
    let copy = directory.join(format!(
        "{name}.{}.copy.tmp",
        hybrid_platform::process::id()
    ));
    let _gate = crate::region::gate(name);
    fs::copy(path, &copy)?;
    Ok(copy)
}

fn add_file<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    path: &Path,
    inner: &str,
    name: &str,
    settings: &BackupSettings,
) -> io::Result<()> {
    // Region files change in place: they are copied aside on disk while no chunk is written
    // into them and archived from the copy, so the gate is held only for the copy and no file
    // is read into memory as a whole.
    let copy = if is_region(name) {
        match copy_region(path, name, &settings.directory) {
            Ok(copy) => Some(copy),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        }
    } else {
        None
    };
    let result = File::open(copy.as_deref().unwrap_or(path)).and_then(|mut file| {
        let modified = fs::metadata(path).and_then(|m| m.modified()).ok();
        let len = file.metadata()?.len();
        let options = zip_options(settings.compression_level, len, modified);
        zip.start_file(inner, options).map_err(io::Error::other)?;
        io::copy(&mut file, zip).map(drop)
    });
    if let Some(copy) = &copy {
        let _ = fs::remove_file(copy);
    }
    match result {
        // Renamed or removed since the folder was listed.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// The options of a zip entry of `len` bytes.
fn zip_options(level: u8, len: u64, modified: Option<SystemTime>) -> SimpleFileOptions {
    let modified = modified
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let (y, mo, d, h, mi, s) = utc(modified);
    let time = DateTime::from_date_and_time(u16::try_from(y).unwrap_or(1980), mo, d, h, mi, s)
        .unwrap_or_default();
    SimpleFileOptions::default()
        .compression_method(if level == 0 {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        })
        .compression_level((level > 0).then(|| i64::from(level)))
        .last_modified_time(time)
        .large_file(len >= 0xFFFF_FFFF)
}

/// Deletes the oldest unnamed backups `<name>-<stamp>.zip|.manifest` in `dir` so that `keep`
/// remain (0: all remain) besides the file `scheduled`, which the next start restores.
fn prune(dir: &Path, name: &str, keep: u32, scheduled: Option<&str>) -> io::Result<()> {
    if keep == 0 {
        return Ok(());
    }
    let mut backups: Vec<PathBuf> = list(dir, name)
        .into_iter()
        .filter(|b| b.label.is_none())
        .map(|b| b.path)
        .filter(|p| scheduled.is_none_or(|s| p.file_name().is_none_or(|f| f != s)))
        .collect();
    backups.sort();
    let excess = backups
        .len()
        .saturating_sub(usize::try_from(keep).unwrap_or(usize::MAX));
    for old in backups.into_iter().take(excess) {
        log::info!("Deleting old backup {}", old.display());
        fs::remove_file(old)?;
    }
    Ok(())
}

/// Year, month, day, hour, minute, second (UTC) of Unix time `secs`.
fn utc(secs: u64) -> (i64, u8, u8, u8, u8, u8) {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    // Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let small = |v: i64| u8::try_from(v).unwrap_or(0);
    let part = |v: u64| u8::try_from(v).unwrap_or(0);
    (
        year,
        small(month),
        small(day),
        part(rest / 3600),
        part(rest / 60 % 60),
        part(rest % 60),
    )
}
