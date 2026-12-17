//! Checkpoints of a session (`checkpoints/<tick>/`): each world with recorded players (and the
//! overworld, which gives the session's state) captures the chunks around its players at the
//! start of the tick and writes them into its dimension's folder in the background; the last
//! part written adds `state.json` and renames `<tick>.tmp/` to `<tick>/`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use hybrid_chunk::slots::WorldInfo;
use hybrid_storage::Compression;
use hybrid_world::entity::EntityId;

use super::SessionStart;

/// The parts of one checkpoint.
pub(crate) struct Parts {
    /// `checkpoints/` of the session.
    root: PathBuf,
    tick: u64,
    state: Mutex<PartsState>,
}

struct PartsState {
    /// Parts not written yet.
    remaining: usize,
    /// Whether a part failed or was left out.
    failed: bool,
    /// The session's state (from the overworld): `"day_time":...` up to `"settings":{...}`.
    head: Option<String>,
    players: Vec<String>,
    chunks: usize,
    bytes: u64,
    capture_ms: f64,
    write_ms: f64,
}

impl Parts {
    pub(crate) fn new(root: PathBuf, tick: u64, parts: usize) -> Parts {
        Parts {
            root,
            tick,
            state: Mutex::new(PartsState {
                remaining: parts,
                failed: false,
                head: None,
                players: Vec::new(),
                chunks: 0,
                bytes: 0,
                capture_ms: 0.0,
                write_ms: 0.0,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PartsState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tmp(&self) -> PathBuf {
        self.root.join(format!("{}.tmp", self.tick))
    }

    /// Whether every part is written (or the checkpoint was given up).
    pub(crate) fn is_done(&self) -> bool {
        self.lock().remaining == 0
    }

    /// The session's state at the checkpoint, from the overworld.
    pub(crate) fn set_head(&self, start: &SessionStart) {
        self.lock().head = Some(format!(
            "\"day_time\":{},\"game_time\":{},\"weather\":\"{}\",\"difficulty\":\"{}\",\
             \"settings\":{}",
            start.day_time, start.game_time, start.weather, start.difficulty, start.settings
        ));
    }

    /// A part that is not written: the checkpoint is given up.
    pub(crate) fn skip(&self) {
        self.done(None);
    }

    /// A part is written (`None`: failed); the last one finishes the checkpoint.
    fn done(&self, part: Option<(usize, u64, f64)>) {
        let mut s = self.lock();
        s.remaining = s.remaining.saturating_sub(1);
        match part {
            Some((chunks, bytes, write_ms)) => {
                s.chunks += chunks;
                s.bytes += bytes;
                s.write_ms = s.write_ms.max(write_ms);
            }
            None => s.failed = true,
        }
        if s.remaining > 0 {
            return;
        }
        let (tick, tmp) = (self.tick, self.tmp());
        let head = s.head.take().filter(|_| !s.failed);
        let Some(head) = head else {
            log::warn!("Session checkpoint at tick {tick} not written");
            let _ = hybrid_platform::fs::remove_dir_all(&tmp);
            return;
        };
        let state = format!(
            "{{\"tick\":{tick},{head},\"players\":[{}],\"chunks\":{},\"bytes\":{},\
             \"capture_ms\":{:.2},\"write_ms\":{:.1}}}\n",
            s.players.join(","),
            s.chunks,
            s.bytes,
            s.capture_ms,
            s.write_ms
        );
        let written = hybrid_platform::fs::write(tmp.join("state.json"), state)
            .and_then(|()| hybrid_platform::fs::rename(&tmp, self.root.join(tick.to_string())));
        match written {
            Ok(()) => log::info!(
                "Session checkpoint at tick {tick}: {} chunks, {} KiB, {:.2} ms on the world \
                 threads, {:.0} ms in the background",
                s.chunks,
                s.bytes / 1024,
                s.capture_ms,
                s.write_ms
            ),
            Err(e) => log::warn!("Session checkpoint at tick {tick}: {e}"),
        }
    }
}

/// The part of a checkpoint one world captures.
pub(crate) struct CheckpointPart {
    pub(super) parts: Arc<Parts>,
    /// Its folder in the checkpoint (`world`, `dimensions/<namespace>/<path>`).
    pub(super) folder: PathBuf,
    /// The recorded players in the world, whose surroundings it captures.
    pub(crate) players: Vec<EntityId>,
}

impl CheckpointPart {
    /// Writes `chunks` (taken on the world thread in `capture`) and adds `players` (their
    /// `state.json` objects) on a thread of its own.
    pub(super) fn write(
        self,
        info: &WorldInfo,
        chunks: Vec<hybrid_world::chunks::CheckpointChunk>,
        players: Vec<String>,
        capture: std::time::Duration,
    ) -> Result<JoinHandle<()>, String> {
        {
            let mut s = self.parts.lock();
            s.players.extend(players);
            s.capture_ms += capture.as_secs_f64() * 1000.0;
        }
        let codec = hybrid_storage::AnvilCodec::new(info, Compression::Deflate);
        let parts = Arc::clone(&self.parts);
        let world = self.parts.tmp().join(&self.folder);
        hybrid_platform::thread::named("session-checkpoint".to_owned())
            .spawn(move || {
                let started = hybrid_platform::time::now();
                match write_checkpoint(&codec, chunks, &world) {
                    Ok((count, bytes)) => {
                        let write_ms = started.elapsed().as_secs_f64() * 1000.0;
                        parts.done(Some((count, bytes, write_ms)));
                    }
                    Err(e) => {
                        log::warn!("Session checkpoint part {}: {e}", world.display());
                        parts.done(None);
                    }
                }
            })
            .map_err(|e| {
                self.parts.skip();
                e.to_string()
            })
    }
}

/// Encodes the checkpoint's chunks as Anvil into `world` (`region/`, `entities/`, `poi/`);
/// the number of chunks and the bytes written.
fn write_checkpoint(
    codec: &hybrid_storage::AnvilCodec,
    chunks: Vec<hybrid_world::chunks::CheckpointChunk>,
    world: &Path,
) -> std::io::Result<(usize, u64)> {
    use hybrid_chunk::store::ChunkCodec as _;
    use hybrid_storage::region::RegionFile;
    use std::collections::btree_map::{BTreeMap, Entry};
    let folders = ["region", "entities", "poi"];
    for folder in folders {
        hybrid_platform::fs::create_dir_all(world.join(folder))?;
    }
    let mut files: BTreeMap<(usize, i32, i32), RegionFile> = BTreeMap::new();
    let (mut count, mut bytes) = (0, 0u64);
    for chunk in chunks {
        // Dropped as soon as it is encoded: the world thread copies a chunk it changes only
        // while this holds it.
        let chunk = chunk.into_chunk();
        let records = [
            Some(codec.encode(&chunk)?),
            (!chunk.entities.is_empty())
                .then(|| codec.encode_entities(&chunk))
                .transpose()?,
            chunk
                .poi
                .is_some()
                .then(|| codec.encode_poi(&chunk))
                .transpose()?,
        ];
        let pos = chunk.pos;
        drop(chunk);
        for (stream, record) in records.into_iter().enumerate() {
            let Some((_, record)) = record else {
                continue;
            };
            let key = (stream, pos.x >> 5, pos.z >> 5);
            let file = match files.entry(key) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    let path = world
                        .join(folders[stream])
                        .join(format!("r.{}.{}.mca", key.1, key.2));
                    let file = RegionFile::open(&path, true)?.ok_or_else(|| {
                        std::io::Error::other(format!("cannot create {}", path.display()))
                    })?;
                    e.insert(file)
                }
            };
            file.write_record(pos, &record)?;
            bytes += record.len() as u64;
        }
        count += 1;
    }
    for file in files.values_mut() {
        file.sync()?;
    }
    Ok((count, bytes))
}
