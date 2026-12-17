//! Incremental backups: a manifest per backup lists every file with the SHA-256 of its content;
//! the contents lie once in `objects/<2 hex digits>/<hash>[.zst]`. A file whose size and time
//! are those of the previous backup is not read again, so a backup reads only what changed.
//!
//! ```text
//! hybrid-backup 1
//! created <unix seconds>
//! size <bytes of all files>
//! added <objects> <bytes>          objects this backup stored first
//! root <top>\t<folder relative to the server folder>
//! file <sha-256 hex> <size> <modified, unix nanoseconds>\t<path, escaped>
//! ```

use hybrid_platform::fs::{self, File};
use hybrid_platform::time::{SystemTime, UNIX_EPOCH};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{BackupSettings, Root};

/// The folder of the objects in the backup folder.
pub const OBJECTS: &str = "objects";

const MAGIC: &str = "hybrid-backup 1";

/// A file whose time is this close to the previous backup may have changed within the time's
/// resolution, so it is read again.
const SETTLED_NS: u64 = 2_000_000_000;

/// A file of a backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileEntry {
    /// SHA-256 of the content, lower-case hex.
    pub(super) hash: String,
    pub(super) size: u64,
    /// Modification time, Unix nanoseconds.
    pub(super) modified: u64,
    /// `<top>/<path below the root>`.
    pub(super) path: String,
}

/// The head of a manifest.
#[derive(Clone, Debug, Default)]
pub(super) struct Head {
    pub(super) created: u64,
    pub(super) size: u64,
    pub(super) added_objects: u64,
    pub(super) added_bytes: u64,
}

/// A whole manifest.
#[derive(Clone, Debug, Default)]
pub(super) struct Manifest {
    pub(super) head: Head,
    pub(super) roots: Vec<Root>,
    pub(super) files: Vec<FileEntry>,
}

fn invalid(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

/// Escapes `\`, tabs and line breaks of a path.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(c) => out.push(c),
            None => {}
        }
    }
    out
}

/// Reads the head lines of `reader` into `head`; returns the first other line.
fn parse_head(reader: &mut impl BufRead, head: &mut Head) -> io::Result<Option<String>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 || line.trim_end() != MAGIC {
        return Err(invalid("not a backup manifest"));
    }
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let text = line.trim_end_matches(['\n', '\r']);
        let mut words = text.split(' ');
        let number = |w: Option<&str>| w.and_then(|w| w.parse::<u64>().ok()).unwrap_or(0);
        match words.next() {
            Some("created") => head.created = number(words.next()),
            Some("size") => head.size = number(words.next()),
            Some("added") => {
                head.added_objects = number(words.next());
                head.added_bytes = number(words.next());
            }
            _ => return Ok(Some(text.to_owned())),
        }
    }
}

/// The head of the manifest `path`, without reading its files.
pub(super) fn read_head(path: &Path) -> io::Result<Head> {
    let mut head = Head::default();
    parse_head(&mut BufReader::new(File::open(path)?), &mut head)?;
    Ok(head)
}

/// Reads the manifest `path`.
pub(super) fn read(path: &Path) -> io::Result<Manifest> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut manifest = Manifest::default();
    let mut next = parse_head(&mut reader, &mut manifest.head)?;
    let mut line = String::new();
    while let Some(text) = next.take() {
        if let Some(rest) = text.strip_prefix("root ") {
            let (top, rel) = rest
                .split_once('\t')
                .ok_or_else(|| invalid("bad root line"))?;
            manifest.roots.push(Root {
                top: unescape(top),
                rel: unescape(rel),
            });
        } else if let Some(rest) = text.strip_prefix("file ") {
            let (fields, path) = rest
                .split_once('\t')
                .ok_or_else(|| invalid("bad file line"))?;
            let mut fields = fields.split(' ');
            let hash = fields.next().unwrap_or_default();
            let number = |w: Option<&str>| w.and_then(|w| w.parse::<u64>().ok());
            let (Some(size), Some(modified)) = (number(fields.next()), number(fields.next()))
            else {
                return Err(invalid("bad file line"));
            };
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(invalid("bad hash"));
            }
            manifest.files.push(FileEntry {
                hash: hash.to_ascii_lowercase(),
                size,
                modified,
                path: unescape(path),
            });
        } else if !text.is_empty() {
            return Err(invalid(format!("unknown line {text:?}")));
        }
        line.clear();
        if reader.read_line(&mut line)? > 0 {
            next = Some(line.trim_end_matches(['\n', '\r']).to_owned());
        }
    }
    Ok(manifest)
}

/// Writes `manifest` into `path` and syncs it.
fn write(path: &Path, manifest: &Manifest) -> io::Result<()> {
    let mut out = io::BufWriter::new(File::create(path)?);
    let head = &manifest.head;
    writeln!(out, "{MAGIC}")?;
    writeln!(out, "created {}", head.created)?;
    writeln!(out, "size {}", head.size)?;
    writeln!(out, "added {} {}", head.added_objects, head.added_bytes)?;
    for root in &manifest.roots {
        writeln!(out, "root {}\t{}", escape(&root.top), escape(&root.rel))?;
    }
    for f in &manifest.files {
        writeln!(
            out,
            "file {} {} {}\t{}",
            f.hash,
            f.size,
            f.modified,
            escape(&f.path)
        )?;
    }
    out.flush()?;
    out.into_inner()
        .map_err(io::IntoInnerError::into_error)?
        .sync_all()
}

/// The stored object of `hash` in the backup folder `dir`, if it is there.
pub(super) fn object_path(dir: &Path, hash: &str) -> Option<PathBuf> {
    let folder = dir.join(OBJECTS).join(hash.get(..2)?);
    let packed = folder.join(format!("{hash}.zst"));
    if packed.is_file() {
        return Some(packed);
    }
    let plain = folder.join(hash);
    plain.is_file().then_some(plain)
}

/// The content of the object of `hash`, unpacked.
pub(super) fn open_object(dir: &Path, hash: &str) -> io::Result<Box<dyn Read>> {
    let path = object_path(dir, hash)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("object {hash}")))?;
    let file = File::open(&path)?;
    if path.extension().is_some_and(|e| e == "zst") {
        Ok(Box::new(zstd::stream::read::Decoder::new(file)?))
    } else {
        Ok(Box::new(io::BufReader::new(file)))
    }
}

/// Whether the backup folder `dir` holds objects.
pub(super) fn has_objects(dir: &Path) -> bool {
    dir.join(OBJECTS).is_dir()
}

/// Lower-case hex of `bytes`.
pub(super) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 15)]));
    }
    out
}

/// SHA-256 (hex) of the rest of `reader`, read through `buf`.
pub(crate) fn hash_reader(reader: &mut impl Read, buf: &mut [u8]) -> io::Result<String> {
    let mut hasher = Sha256::new();
    loop {
        match reader.read(buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(hex(&hasher.finalize()))
}

fn nanos(time: io::Result<SystemTime>) -> u64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
}

/// Writes an incremental backup of `roots` into the manifest `tmp`. `previous` is the newest
/// manifest of the same name: files unchanged since then are not read again.
pub(super) fn create(
    tmp: &Path,
    roots: &[(Root, PathBuf)],
    settings: &BackupSettings,
    skip: Option<&Path>,
    previous: Option<&Path>,
) -> io::Result<()> {
    let dir = &settings.directory;
    let previous = previous.and_then(|p| match read(p) {
        Ok(manifest) => Some(manifest),
        Err(e) => {
            log::warn!("Reading every file: cannot read {}: {e}", p.display());
            None
        }
    });
    let settled_before = previous
        .as_ref()
        .map_or(0, |m| m.head.created.saturating_mul(1_000_000_000))
        .saturating_sub(SETTLED_NS);
    let known: HashMap<&str, &FileEntry> = previous
        .iter()
        .flat_map(|m| m.files.iter().map(|f| (f.path.as_str(), f)))
        .collect();
    let created = hybrid_platform::time::wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut manifest = Manifest {
        head: Head {
            created,
            ..Head::default()
        },
        roots: roots.iter().map(|(r, _)| r.clone()).collect(),
        files: Vec::new(),
    };
    let mut buf = vec![0u8; 256 * 1024];
    for (root, source) in roots {
        super::walk(source, &root.top, skip, &mut |path, inner, name| {
            let reused = known.get(inner).copied().filter(|old| {
                old.modified < settled_before && object_path(dir, &old.hash).is_some()
            });
            let entry = add_file(path, inner, name, reused, settings, &mut buf)?;
            if let Some((entry, added)) = entry {
                manifest.head.size += entry.size;
                if let Some(bytes) = added {
                    manifest.head.added_objects += 1;
                    manifest.head.added_bytes += bytes;
                }
                manifest.files.push(entry);
            }
            Ok(())
        })?;
    }
    write(tmp, &manifest)
}

/// The entry of one file and the bytes of its object if it was stored now; `None` if the file
/// is gone. `reused` is the previous backup's entry, taken if the file did not change since.
fn add_file(
    path: &Path,
    inner: &str,
    name: &str,
    reused: Option<&FileEntry>,
    settings: &BackupSettings,
    buf: &mut [u8],
) -> io::Result<Option<(FileEntry, Option<u64>)>> {
    let region = super::is_region(name);
    let unchanged = |meta: &fs::Metadata| {
        reused
            .filter(|old| old.size == meta.len() && old.modified == nanos(meta.modified()))
            .cloned()
    };
    let (file, copy, modified) = if region {
        // The size and time are read, and the file copied, while no chunk is written into it.
        let gate = crate::region::gate(name);
        let meta = match fs::metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        if let Some(entry) = unchanged(&meta) {
            return Ok(Some((entry, None)));
        }
        drop(gate);
        let copy = match super::copy_region(path, name, &settings.directory) {
            Ok(copy) => copy,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        (File::open(&copy), Some(copy), nanos(meta.modified()))
    } else {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let meta = file.metadata()?;
        if let Some(entry) = unchanged(&meta) {
            return Ok(Some((entry, None)));
        }
        (Ok(file), None, nanos(meta.modified()))
    };
    let result = file.and_then(|mut file| {
        let size = file.metadata()?.len();
        let hash = hash_reader(&mut file, buf)?;
        let added = if object_path(&settings.directory, &hash).is_some() {
            None
        } else {
            file.rewind()?;
            let level = settings.compression_level;
            Some(store_object(&settings.directory, &hash, &mut file, level)?)
        };
        let entry = FileEntry {
            hash,
            size,
            modified,
            path: inner.to_owned(),
        };
        Ok((entry, added))
    });
    if let Some(copy) = &copy {
        let _ = fs::remove_file(copy);
    }
    result.map(Some)
}

/// Stores `content` as the object `hash`, compressed with zstd at `level` (0: as it is).
/// Returns the bytes written.
fn store_object(dir: &Path, hash: &str, content: &mut impl Read, level: u8) -> io::Result<u64> {
    let folder = dir.join(OBJECTS).join(hash.get(..2).unwrap_or("00"));
    fs::create_dir_all(&folder)?;
    let name = if level == 0 {
        hash.to_owned()
    } else {
        format!("{hash}.zst")
    };
    let tmp = folder.join(format!("{name}.{}.tmp", hybrid_platform::process::id()));
    let result = (|| {
        let mut out = File::create(&tmp)?;
        if level == 0 {
            io::copy(content, &mut out)?;
        } else {
            let mut encoder = zstd::stream::write::Encoder::new(&mut out, i32::from(level))?;
            io::copy(content, &mut encoder)?;
            encoder.finish()?;
        }
        out.sync_all()?;
        Ok(out.metadata()?.len())
    })();
    match result {
        Ok(len) => {
            fs::rename(&tmp, folder.join(name))?;
            Ok(len)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// The manifests in the backup folder `dir`, of every name.
pub(super) fn manifests(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut list: Vec<PathBuf> = fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| super::has_ext(n, "manifest"))
        })
        .collect();
    list.sort();
    Ok(list)
}

/// The objects every manifest in `dir` needs.
pub(super) fn referenced(dir: &Path) -> io::Result<HashSet<String>> {
    let mut hashes = HashSet::new();
    for path in manifests(dir)? {
        let manifest = read(&path)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        hashes.extend(manifest.files.into_iter().map(|f| f.hash));
    }
    Ok(hashes)
}

/// Deletes the objects no manifest in `dir` needs, and left-over temp files. Deletes nothing if
/// a manifest cannot be read. Returns the objects and bytes deleted.
pub(super) fn collect_garbage(dir: &Path) -> io::Result<(u64, u64)> {
    let objects = dir.join(OBJECTS);
    if !objects.is_dir() {
        return Ok((0, 0));
    }
    let needed = referenced(dir)?;
    let (mut count, mut bytes) = (0, 0);
    for folder in fs::read_dir(&objects)?.flatten() {
        let Ok(entries) = fs::read_dir(folder.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let hash = name.strip_suffix(".zst").unwrap_or(&name);
            if super::has_ext(&name, "tmp") || !needed.contains(hash) {
                let len = entry.metadata().map_or(0, |m| m.len());
                if fs::remove_file(entry.path()).is_ok() {
                    count += 1;
                    bytes += len;
                }
            }
        }
        let _ = fs::remove_dir(folder.path());
    }
    if count > 0 {
        log::info!(
            "Deleted {count} backup objects no backup needs ({} KiB)",
            bytes / 1024
        );
    }
    Ok((count, bytes))
}
