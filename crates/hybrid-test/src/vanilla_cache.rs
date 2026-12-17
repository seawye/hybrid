//! Vanilla traces by content (`parity_fuzz --vanilla-cache`): a scenario recorded once in
//! Vanilla is not recorded again, so a new Hybrid build replays every stored session at
//! the cost of its own side only.
//!
//! The key is a SHA-256 over what decides the Vanilla trace: the recorder (every file of its
//! class path, its Java agent and `java -version`) and the scenario text, in which each string
//! naming an existing file or folder (a world snapshot) stands for that file's content (region
//! files without the chunk timestamps of their header, which Vanilla never reads). A
//! scenario that writes Vanilla's state somewhere (`"checkpoint"`, a resync) is never taken
//! from the cache. Entries are `<dir>/v2-<key>.trace.json.zst`, written to a temporary file and
//! renamed (several replays may share the folder); a hit touches the file, so the oldest
//! entries are the ones least used.

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The cache folder with the recorder's identity.
#[derive(Debug)]
pub struct VanillaCache {
    dir: PathBuf,
    recorder: String,
    /// Content hashes of the files and folders scenarios named so far.
    contents: Mutex<HashMap<PathBuf, String>>,
}

impl VanillaCache {
    /// The cache in `dir` for the recorder that runs with `java`, `agent` and `classpath`.
    pub fn open(dir: &Path, java: &str, agent: &str, classpath: &str) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut hash = Sha256::new();
        let version = std::process::Command::new(java)
            .arg("-version")
            .output()
            .map_err(|e| format!("{java}: {e}"))?;
        if let Ok(identity) = std::env::var("HYBRID_REPLAY_IDENTITY") {
            hash.update(identity.as_bytes());
        }
        hash.update(&version.stdout);
        hash.update(&version.stderr);
        let sep = if cfg!(windows) { ';' } else { ':' };
        for entry in std::iter::once(agent).chain(classpath.split(sep)) {
            hash.update(entry.as_bytes());
            hash.update(content_hash(Path::new(entry))?.as_bytes());
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            recorder: hex(&hash.finalize()),
            contents: Mutex::new(HashMap::new()),
        })
    }

    /// The key of a scenario, `None` if it must be recorded every time.
    pub fn key(&self, scenario: &str) -> Option<String> {
        let mut json: Value = serde_json::from_str(scenario).ok()?;
        if json.get("checkpoint").is_some() {
            return None;
        }
        self.by_content(&mut json).ok()?;
        let mut hash = Sha256::new();
        hash.update(self.recorder.as_bytes());
        hash.update(json.to_string().as_bytes());
        Some(hex(&hash.finalize()))
    }

    /// Writes the cached trace of `key` to `trace`; whether there was one.
    pub fn fetch(&self, key: &str, trace: &Path) -> bool {
        let entry = self.entry(key);
        let Ok(file) = std::fs::File::open(&entry) else {
            return false;
        };
        let mut text = Vec::new();
        let read = zstd::Decoder::new(file).and_then(|mut d| d.read_to_end(&mut text));
        if read.is_err() || text.len() < 32 {
            return false;
        }
        let (expected, raw) = text.split_at(32);
        if Self::checksum(key, raw).as_slice() != expected || std::fs::write(trace, raw).is_err() {
            return false;
        }
        let _ = std::fs::File::options()
            .append(true)
            .open(&entry)
            .and_then(|f| f.set_modified(std::time::SystemTime::now()));
        true
    }

    /// Keeps the trace recorded for `key`.
    pub fn store(&self, key: &str, trace: &Path) -> Result<(), String> {
        let text = std::fs::read(trace).map_err(|e| format!("{}: {e}", trace.display()))?;
        let entry = self.entry(key);
        let tmp = entry.with_extension(format!("tmp{}", std::process::id()));
        let write = || -> std::io::Result<()> {
            let mut encoder = zstd::Encoder::new(std::fs::File::create(&tmp)?, 3)?;
            encoder.write_all(&Self::checksum(key, &text))?;
            encoder.write_all(&text)?;
            encoder.finish()?.sync_all()?;
            std::fs::rename(&tmp, &entry)
        };
        write().map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", entry.display())
        })
    }

    fn checksum(key: &str, data: &[u8]) -> [u8; 32] {
        Sha256::new()
            .chain_update(key)
            .chain_update(data)
            .finalize()
            .into()
    }

    fn entry(&self, key: &str) -> PathBuf {
        self.dir.join(format!("v2-{key}.trace.json.zst"))
    }

    /// Replaces every string naming an existing file or folder by its content hash.
    fn by_content(&self, value: &mut Value) -> Result<(), String> {
        match value {
            Value::String(s) if s.starts_with('/') && Path::new(s.as_str()).exists() => {
                let path = PathBuf::from(s.as_str());
                let mut known = self
                    .contents
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let hash = if let Some(h) = known.get(&path) {
                    h.clone()
                } else {
                    let h = content_hash(&path)?;
                    known.insert(path, h.clone());
                    h
                };
                *s = format!("content:{hash}");
            }
            Value::Array(items) => {
                for item in items {
                    self.by_content(item)?;
                }
            }
            Value::Object(map) => {
                for item in map.values_mut() {
                    self.by_content(item)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// The chunk timestamps in a region file's header: written with the wall clock whenever a
/// chunk is written (a segment's merged world gets new ones every run) and never read by
/// Vanilla, so they are left out of the content.
const REGION_TIMESTAMPS: std::ops::Range<usize> = 4096..8192;

/// SHA-256 of a file, or of a folder: its files' relative paths and contents in name order
/// (region files without their chunk timestamps).
fn content_hash(path: &Path) -> Result<String, String> {
    let mut hash = Sha256::new();
    let mut files = Vec::new();
    if path.is_dir() {
        collect(path, path, &mut files)?;
        files.sort();
    } else {
        files.push(PathBuf::new());
    }
    for rel in files {
        let file = if rel.as_os_str().is_empty() {
            path.to_path_buf()
        } else {
            path.join(&rel)
        };
        hash.update(rel.to_string_lossy().as_bytes());
        hash.update([0]);
        let mut bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        if file.extension().is_some_and(|e| e == "mca")
            && let Some(times) = bytes.get_mut(REGION_TIMESTAMPS)
        {
            times.fill(0);
        }
        hash.update(bytes.len().to_le_bytes());
        hash.update(bytes);
    }
    Ok(hex(&hash.finalize()))
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            collect(root, &path, out)?;
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_path_buf());
        }
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traces_cannot_be_substituted_between_keys() {
        let dir = std::env::temp_dir().join(format!("trace-integrity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cache = VanillaCache {
            dir: dir.clone(),
            recorder: String::new(),
            contents: Mutex::default(),
        };
        let trace = dir.join("trace");
        std::fs::write(&trace, b"recorded").unwrap();
        cache.store("original", &trace).unwrap();
        assert!(cache.fetch("original", &trace));
        std::fs::rename(cache.entry("original"), cache.entry("other")).unwrap();
        assert!(!cache.fetch("other", &trace));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A segment's merged world gets new chunk timestamps every run: the key must not change
    /// with them, but with every other byte.
    #[test]
    fn region_timestamps_are_not_content() {
        let dir = std::env::temp_dir().join(format!("vanilla-cache-test-{}", std::process::id()));
        let region = dir.join("region");
        std::fs::create_dir_all(&region).unwrap();
        let file = region.join("r.0.0.mca");
        let mut bytes = vec![0u8; 3 * 4096];
        bytes[3] = 1;
        std::fs::write(&file, &bytes).unwrap();
        let first = content_hash(&dir).unwrap();
        bytes[4096 + 7] = 0x5a;
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(content_hash(&dir).unwrap(), first);
        bytes[8192] = 1;
        std::fs::write(&file, &bytes).unwrap();
        assert_ne!(content_hash(&dir).unwrap(), first);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
