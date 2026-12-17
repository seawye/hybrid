//! The undo store of trims: every record a trim removes is written here first, durably, so
//! `trim undo` can put it back. A trim of one dimension is a run in
//! `<trim folder>/<dimension, hex>/<run id>/`: `run.json` (its plan and progress) and one
//! batch file per region step, `r.<x>.<z>[.<n>].trash`.
//!
//! A batch file is a header, the records (stream, chunk, metadata, bytes) and a footer with
//! their count and an xxh3 checksum of everything before it; it is written to a temporary
//! file, synced and renamed, so it is complete or absent. A damaged batch is refused as a
//! whole.

use hybrid_platform::fs;
use hybrid_platform::time::UNIX_EPOCH;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::store::{RecordMeta, Stream};

const MAGIC: &[u8; 8] = b"SSTRASH1";
const END: &[u8; 4] = b"END1";
/// Bytes of an entry before its record.
const ENTRY_HEAD: usize = 1 + 4 + 4 + 4 + 4 + 4 + 1 + 1 + 4;
/// The file of a run's plan and progress.
pub const RUN_FILE: &str = "run.json";

/// A removed record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its stream.
    pub stream: Stream,
    /// Its chunk.
    pub pos: ChunkPos,
    /// Its metadata in the store.
    pub meta: RecordMeta,
    /// Its bytes in the store.
    pub bytes: Arc<[u8]>,
}

fn invalid(path: &Path, what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {what}", path.display()),
    )
}

/// Encodes a batch.
fn encode(entries: &[Entry]) -> Vec<u8> {
    let size = entries
        .iter()
        .map(|e| ENTRY_HEAD + e.bytes.len())
        .sum::<usize>();
    let mut out = Vec::with_capacity(MAGIC.len() + size + 16);
    out.extend_from_slice(MAGIC);
    for e in entries {
        out.push(e.stream as u8);
        out.extend_from_slice(&e.pos.x.to_le_bytes());
        out.extend_from_slice(&e.pos.z.to_le_bytes());
        out.extend_from_slice(&e.meta.data_version.to_le_bytes());
        out.extend_from_slice(&e.meta.raw_len.to_le_bytes());
        out.extend_from_slice(&e.meta.checksum.to_le_bytes());
        out.push(e.meta.status);
        out.push(e.meta.flags);
        out.extend_from_slice(
            &u32::try_from(e.bytes.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        out.extend_from_slice(&e.bytes);
    }
    let sum = twox_hash::XxHash3_64::oneshot(&out);
    out.extend_from_slice(
        &u32::try_from(entries.len())
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
    out.extend_from_slice(&sum.to_le_bytes());
    out.extend_from_slice(END);
    out
}

/// Takes `n` bytes from the front of `input`.
fn take<'a>(input: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if input.len() < n {
        return None;
    }
    let (head, rest) = input.split_at(n);
    *input = rest;
    Some(head)
}

fn u32_at(input: &mut &[u8]) -> Option<u32> {
    take(input, 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes)
}

fn i32_at(input: &mut &[u8]) -> Option<i32> {
    take(input, 4)
        .and_then(|b| b.try_into().ok())
        .map(i32::from_le_bytes)
}

fn u8_at(input: &mut &[u8]) -> Option<u8> {
    take(input, 1).and_then(|b| b.first().copied())
}

/// Decodes a batch; `None` if it is damaged.
fn decode(bytes: &[u8]) -> Option<Vec<Entry>> {
    let body_len = bytes.len().checked_sub(16)?;
    let (body, footer) = bytes.split_at(body_len);
    let (count, rest) = footer.split_at(4);
    let (sum, end) = rest.split_at(8);
    if end != END || !body.starts_with(MAGIC) {
        return None;
    }
    if twox_hash::XxHash3_64::oneshot(body).to_le_bytes() != sum {
        return None;
    }
    let count = u32::from_le_bytes(count.try_into().ok()?);
    let mut input = body.get(MAGIC.len()..)?;
    let mut out = Vec::new();
    while !input.is_empty() {
        let stream = match u8_at(&mut input)? {
            0 => Stream::Chunk,
            1 => Stream::Entities,
            2 => Stream::Poi,
            _ => return None,
        };
        let pos = ChunkPos::new(i32_at(&mut input)?, i32_at(&mut input)?);
        let meta = RecordMeta {
            data_version: u32_at(&mut input)?,
            raw_len: u32_at(&mut input)?,
            checksum: u32_at(&mut input)?,
            status: u8_at(&mut input)?,
            flags: u8_at(&mut input)?,
        };
        let len = usize::try_from(u32_at(&mut input)?).ok()?;
        let bytes = Arc::from(take(&mut input, len)?);
        out.push(Entry {
            stream,
            pos,
            meta,
            bytes,
        });
    }
    (u32::try_from(out.len()).ok()? == count).then_some(out)
}

/// One trim of one dimension and its undo store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunDir {
    /// Its folder.
    pub path: PathBuf,
}

/// Seconds since the Unix epoch.
pub(crate) fn now_secs() -> u64 {
    hybrid_platform::time::wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The folder of a dimension's runs.
pub fn dimension_dir(root: &Path, dimension: &str) -> PathBuf {
    root.join(crate::hex_key(dimension))
}

impl RunDir {
    /// A new run of `dimension` in the trim folder `root`.
    ///
    /// # Errors
    /// When the folder cannot be created.
    pub fn create(root: &Path, dimension: &str) -> io::Result<RunDir> {
        let parent = dimension_dir(root, dimension);
        fs::create_dir_all(&parent)?;
        let now = now_secs();
        for n in 0..1000 {
            let id = if n == 0 {
                now.to_string()
            } else {
                format!("{now}-{n}")
            };
            let path = parent.join(id);
            match fs::create_dir(&path) {
                Ok(()) => return Ok(RunDir { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("no free run folder"))
    }

    /// The runs of `dimension`, oldest first.
    pub fn list(root: &Path, dimension: &str) -> Vec<RunDir> {
        let Ok(entries) = fs::read_dir(dimension_dir(root, dimension)) else {
            return Vec::new();
        };
        let mut out: Vec<RunDir> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().join(RUN_FILE).is_file())
            .map(|e| RunDir { path: e.path() })
            .collect();
        out.sort_by_key(|r| (r.created(), r.id()));
        out
    }

    /// Its id (the folder name).
    pub fn id(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// When it was created, in seconds since the Unix epoch.
    pub fn created(&self) -> u64 {
        let id = self.id();
        id.split('-')
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }

    /// Its plan and progress.
    ///
    /// # Errors
    /// When `run.json` is missing or unreadable.
    pub fn read_meta(&self) -> io::Result<serde_json::Value> {
        let path = self.path.join(RUN_FILE);
        let text = fs::read_to_string(&path)?;
        serde_json::from_str(&text).map_err(|e| invalid(&path, &e.to_string()))
    }

    /// Writes its plan and progress atomically.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn write_meta(&self, value: &serde_json::Value) -> io::Result<()> {
        let text = serde_json::to_vec(value).map_err(io::Error::other)?;
        crate::files::write_atomic(&self.path.join(RUN_FILE), &text, false)
    }

    /// Writes the records removed from one region, durably (synced, renamed, folder synced);
    /// returns the file's bytes.
    ///
    /// # Errors
    /// When the file cannot be written; then nothing may be removed.
    pub fn write_batch(&self, region: (i32, i32), entries: &[Entry]) -> io::Result<u64> {
        let bytes = encode(entries);
        let mut n = 0;
        let path = loop {
            let name = if n == 0 {
                format!("r.{}.{}.trash", region.0, region.1)
            } else {
                format!("r.{}.{}.{n}.trash", region.0, region.1)
            };
            let path = self.path.join(name);
            if !path.exists() {
                break path;
            }
            n += 1;
        };
        crate::files::write_atomic(&path, &bytes, false)?;
        #[cfg(unix)]
        fs::File::open(&self.path)?.sync_all()?;
        Ok(bytes.len() as u64)
    }

    /// Its batch files, in the order they were written within each region.
    ///
    /// # Errors
    /// When the folder cannot be listed.
    pub fn batches(&self) -> io::Result<Vec<PathBuf>> {
        let mut out: Vec<(String, u32, PathBuf)> = Vec::new();
        for entry in fs::read_dir(&self.path)? {
            let path = entry?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(stem) = name.strip_suffix(".trash") else {
                continue;
            };
            let parts: Vec<&str> = stem.split('.').collect();
            let n = parts.get(3).and_then(|n| n.parse().ok()).unwrap_or(0);
            let region = parts.get(..3).map(|p| p.join(".")).unwrap_or_default();
            out.push((region, n, path));
        }
        out.sort();
        Ok(out.into_iter().map(|(_, _, p)| p).collect())
    }

    /// The bytes of its files.
    pub fn size(&self) -> u64 {
        fs::read_dir(&self.path).map_or(0, |entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        })
    }

    /// Removes the run and its undo store.
    ///
    /// # Errors
    /// When the folder cannot be removed.
    pub fn remove(&self) -> io::Result<()> {
        fs::remove_dir_all(&self.path)
    }
}

/// Reads a batch file.
///
/// # Errors
/// When it cannot be read or is damaged.
pub fn read_batch(path: &Path) -> io::Result<Vec<Entry>> {
    let bytes = fs::read(path)?;
    decode(&bytes).ok_or_else(|| invalid(path, "damaged undo file"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_round_trip_and_refuse_damage() {
        let dir = std::env::temp_dir().join(format!("hybrid-trash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let run = RunDir::create(&dir, "minecraft:overworld").unwrap();
        run.write_meta(&serde_json::json!({})).unwrap();
        let entries: Vec<Entry> = (0..5_u8)
            .map(|i| Entry {
                stream: [Stream::Chunk, Stream::Entities, Stream::Poi][usize::from(i % 3)],
                pos: ChunkPos::new(i32::from(i) - 2, 7),
                meta: RecordMeta {
                    data_version: 4000,
                    raw_len: 10,
                    checksum: u32::from(i),
                    status: 3,
                    flags: 1,
                },
                bytes: Arc::from(vec![i; 100 + usize::from(i)]),
            })
            .collect();
        run.write_batch((-1, 0), &entries).unwrap();
        run.write_batch((-1, 0), &entries[..2]).unwrap();
        let files = run.batches().unwrap();
        assert_eq!(files.len(), 2, "{files:?}");
        assert_eq!(read_batch(&files[0]).unwrap(), entries);
        assert_eq!(read_batch(&files[1]).unwrap(), entries[..2].to_vec());
        let mut bytes = fs::read(&files[0]).unwrap();
        bytes[20] ^= 1;
        fs::write(&files[0], &bytes).unwrap();
        assert!(read_batch(&files[0]).is_err());
        fs::write(&files[0], &bytes[..bytes.len() - 3]).unwrap();
        assert!(read_batch(&files[0]).is_err());
        assert_eq!(RunDir::list(&dir, "minecraft:overworld"), vec![run]);
        let _ = fs::remove_dir_all(&dir);
    }
}
