//! Scanning, trimming and undoing on a dimension's store, one region (or undo file) per call.
//! A live world's [`Guard`] asks the world's owner which chunks are free; [`Offline`] lets
//! every chunk change (tests). Everything runs on the calling thread with background IO
//! priority.
//!
//! A trim of a region: claim its chunks ([`Watch::claim`]), read them, judge them again,
//! write the ones to remove into the undo store and sync it, remove them where the world did
//! not write them meanwhile, compact the region files. A crash at any point leaves each chunk
//! either in the world or in the undo store; a resumed run redoes the region it was in.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::slots::ChunkCodec;
use hybrid_chunk::store::{
    ChunkStore, Completion, CompletionTarget, DimensionId, Priority, RecordKey, StoreOp,
    StoreResult, Stream, Token,
};

use super::rules::{self, Rules};
use super::trash::{self, Entry, RunDir};
use super::{Keep, Watch};

/// A dimension to trim.
pub struct Target {
    /// Its store, wrapped in a [`super::WatchedStore`].
    pub store: Arc<dyn ChunkStore>,
    /// The watch of that store.
    pub watch: Arc<Watch>,
    /// Its chunk codec.
    pub codec: Arc<dyn ChunkCodec>,
    /// Its id in the store.
    pub dimension: DimensionId,
    /// Its key, e.g. `minecraft:overworld`.
    pub name: String,
    /// Its folder.
    pub dir: PathBuf,
}

impl std::fmt::Debug for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Target")
            .field("name", &self.name)
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// What runs on the owner of the chunks: gets the positions that may change, returns those
/// it changed.
pub type Change = Box<dyn FnOnce(Vec<ChunkPos>) -> Vec<ChunkPos> + Send>;

/// The owner of a dimension's chunks.
pub trait Guard {
    /// Runs `change` with those of `candidates` that may change now (not loaded, no player
    /// near); `None` if the owner is gone.
    fn on_owner(&self, candidates: Vec<ChunkPos>, change: Change) -> Option<Vec<ChunkPos>>;
}

/// The guard of a stopped server: every chunk may change.
#[derive(Clone, Copy, Debug, Default)]
pub struct Offline;

impl Guard for Offline {
    fn on_owner(&self, candidates: Vec<ChunkPos>, change: Change) -> Option<Vec<ChunkPos>> {
        Some(change(candidates))
    }
}

/// The regions of a dimension that have a file in `folder` (`region`, `entities`, `poi`),
/// sorted.
pub fn region_files(dir: &Path, folder: &str) -> Vec<(i32, i32)> {
    let Ok(entries) = hybrid_platform::fs::read_dir(dir.join(folder)) else {
        return Vec::new();
    };
    let mut out: Vec<(i32, i32)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name();
            let name = name.to_str()?;
            let rest = name
                .strip_suffix(".mca")
                .or_else(|| name.strip_suffix(".vwr"))?
                .strip_prefix("r.")?;
            let (x, z) = rest.split_once('.')?;
            Some((x.parse().ok()?, z.parse().ok()?))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn ops(store: &dyn ChunkStore, ops: Vec<StoreOp>) -> Vec<StoreResult> {
    crate::blocking::run_with(store, ops, Priority::Background)
}

/// The chunks of a region that have a record in `stream`.
fn present(target: &Target, stream: Stream, region: (i32, i32)) -> io::Result<Vec<ChunkPos>> {
    let positions: Vec<ChunkPos> = (0..32 * 32)
        .map(|i| ChunkPos::new(region.0 * 32 + i % 32, region.1 * 32 + i / 32))
        .collect();
    let keys = positions.iter().map(|&pos| {
        StoreOp::Meta(RecordKey {
            dimension: target.dimension,
            pos,
            stream,
        })
    });
    let mut out = Vec::new();
    for (pos, result) in positions.iter().zip(ops(&*target.store, keys.collect())) {
        match result {
            StoreResult::Meta(_) | StoreResult::Record(..) => out.push(*pos),
            StoreResult::Failed(e) => return Err(e),
            _ => {}
        }
    }
    Ok(out)
}

/// The records of `positions` in the three streams.
fn read_streams(target: &Target, positions: &[ChunkPos]) -> Vec<[StoreResult; 3]> {
    let d = target.dimension;
    let list = positions
        .iter()
        .flat_map(|&p| {
            [
                StoreOp::Get(RecordKey::chunk(d, p)),
                StoreOp::Get(RecordKey::entities(d, p)),
                StoreOp::Get(RecordKey::poi(d, p)),
            ]
        })
        .collect();
    let mut results = ops(&*target.store, list).into_iter();
    let mut out = Vec::with_capacity(positions.len());
    while let (Some(a), Some(b), Some(c)) = (results.next(), results.next(), results.next()) {
        out.push([a, b, c]);
    }
    out
}

/// Whether a stored chunk may be trimmed.
fn judge_one(
    target: &Target,
    rules: Rules,
    pos: ChunkPos,
    records: &[StoreResult; 3],
) -> Result<(), Keep> {
    let StoreResult::Record(meta, bytes) = &records[0] else {
        return Err(Keep::Unreadable);
    };
    let chunk = target
        .codec
        .decode(pos, meta, bytes)
        .map_err(|_| Keep::Unreadable)?
        .value;
    let entities = match &records[1] {
        StoreResult::Record(meta, bytes) => {
            target
                .codec
                .decode_entities(pos, meta, bytes)
                .map_err(|_| Keep::Unreadable)?
                .value
        }
        StoreResult::Missing => Vec::new(),
        _ => return Err(Keep::Unreadable),
    };
    match &records[2] {
        StoreResult::Record(meta, bytes) => {
            target
                .codec
                .decode_poi(pos, meta, bytes)
                .map_err(|_| Keep::Unreadable)?;
        }
        StoreResult::Missing => {}
        _ => return Err(Keep::Unreadable),
    }
    rules::judge(&rules, &chunk, &entities)
}

fn record_len(result: &StoreResult) -> u64 {
    match result {
        StoreResult::Record(_, bytes) => bytes.len() as u64,
        _ => 0,
    }
}

/// A fingerprint of a chunk's records (chunk, entities, POI): FNV-1a over each stream's state
/// and bytes; never 0. A save of the chunk changes it (its `LastUpdate` at least).
pub fn stamp(records: &[StoreResult; 3]) -> u64 {
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            hash = (hash ^ u64::from(b)).wrapping_mul(PRIME);
        }
    };
    for record in records {
        match record {
            StoreResult::Record(_, bytes) => {
                eat(&[1]);
                eat(&(bytes.len() as u64).to_le_bytes());
                eat(bytes);
            }
            StoreResult::Missing => eat(&[0]),
            _ => eat(&[2]),
        }
    }
    hash.max(1)
}

/// A stored chunk as [`scan_region`] found it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scanned {
    /// The chunk.
    pub pos: ChunkPos,
    /// Why the rules keep it; `None` when they do not.
    pub keep: Option<Keep>,
    /// The ticks players spent near it, 0 when unreadable.
    pub inhabited_ticks: i64,
    /// Bytes of its records.
    pub bytes: u64,
    /// [`stamp`] of its records.
    pub stamp: u64,
}

/// Every stored chunk of a region with what the rules say about it; changes nothing.
///
/// # Errors
/// When the store cannot be read.
pub fn scan_region(target: &Target, rules: Rules, region: (i32, i32)) -> io::Result<Vec<Scanned>> {
    let positions = present(target, Stream::Chunk, region)?;
    let mut out = Vec::with_capacity(positions.len());
    for (&pos, records) in positions.iter().zip(read_streams(target, &positions)) {
        if matches!(records[0], StoreResult::Missing) {
            continue;
        }
        let inhabited_ticks = match &records[0] {
            StoreResult::Record(meta, bytes) => target
                .codec
                .decode(pos, meta, bytes)
                .map_or(0, |c| c.value.inhabited_time),
            _ => 0,
        };
        out.push(Scanned {
            pos,
            keep: judge_one(target, rules, pos, &records).err(),
            inhabited_ticks,
            bytes: records.iter().map(record_len).sum(),
            stamp: stamp(&records),
        });
    }
    Ok(out)
}

/// The places of players in the POI records of one region (lit portals, lodestones), and the
/// POI chunks that cannot be read.
///
/// # Errors
/// When the store cannot be read.
pub fn poi_places(
    target: &Target,
    region: (i32, i32),
) -> io::Result<(Vec<[i32; 3]>, Vec<ChunkPos>)> {
    let positions = present(target, Stream::Poi, region)?;
    let gets = positions
        .iter()
        .map(|&p| StoreOp::Get(RecordKey::poi(target.dimension, p)))
        .collect();
    let (mut places, mut unreadable) = (Vec::new(), Vec::new());
    for (&pos, result) in positions.iter().zip(ops(&*target.store, gets)) {
        let StoreResult::Record(meta, bytes) = result else {
            continue;
        };
        match target
            .codec
            .decode_poi(pos, &meta, &bytes)
            .map(|poi| poi.value)
        {
            Ok(Some(poi)) => places.extend(rules::player_places(&poi)),
            Ok(None) => {}
            Err(_) => unreadable.push(pos),
        }
    }
    Ok((places, unreadable))
}

/// Waits for `n` results of a batch; returns how many failed.
fn wait(inbox: &Receiver<Completion>, n: usize) -> usize {
    let mut got = 0;
    let mut failed = 0;
    while got < n {
        match inbox.recv() {
            Ok(Completion::Op { result, .. }) => {
                got += 1;
                if let StoreResult::Failed(e) = result {
                    if failed == 0 {
                        log::warn!("Trim: a record could not be changed: {e}");
                    }
                    failed += 1;
                }
            }
            Ok(Completion::Commit { .. }) => {}
            Err(_) => return failed + (n - got),
        }
    }
    failed
}

/// Trims `chunks` of `region` with their [`stamp`] (0: any): claims them, reads them, keeps
/// those whose stamp differs or that the rules keep now, writes the others
/// into the undo store durably and removes them on the owner where they are free and nobody
/// wrote them since the claim; then compacts the region's files. Removed chunks and bytes
/// freed; `None` if the owner is gone.
///
/// # Errors
/// When the undo store cannot be written; nothing was removed then.
pub fn remove_region(
    target: &Target,
    rules: Rules,
    (region, chunks): ((i32, i32), &[(ChunkPos, u64)]),
    run: &RunDir,
    guard: &dyn Guard,
) -> io::Result<Option<(u64, u64)>> {
    let positions: Vec<ChunkPos> = chunks.iter().map(|&(pos, _)| pos).collect();
    target.watch.claim(&positions);
    let result = trim_region(target, rules, region, chunks, run, guard);
    target.watch.release(&positions);
    result
}

/// [`remove_region`] on claimed chunks.
fn trim_region(
    target: &Target,
    rules: Rules,
    region: (i32, i32),
    chunks: &[(ChunkPos, u64)],
    run: &RunDir,
    guard: &dyn Guard,
) -> io::Result<Option<(u64, u64)>> {
    let positions: Vec<ChunkPos> = chunks.iter().map(|&(pos, _)| pos).collect();
    let mut entries = Vec::new();
    let mut candidates = Vec::new();
    for (&(pos, expected), records) in chunks.iter().zip(read_streams(target, &positions)) {
        if records.iter().any(|r| matches!(r, StoreResult::Failed(_))) {
            continue;
        }
        // Changed since the scan (saved again, loaded and written, generated anew): it stays.
        if expected != 0 && stamp(&records) != expected {
            continue;
        }
        if !matches!(records[0], StoreResult::Record(..))
            || judge_one(target, rules, pos, &records).is_err()
        {
            continue;
        }
        candidates.push(pos);
        for (stream, record) in [Stream::Chunk, Stream::Entities, Stream::Poi]
            .into_iter()
            .zip(records)
        {
            if let StoreResult::Record(meta, bytes) = record {
                entries.push(Entry {
                    stream,
                    pos,
                    meta,
                    bytes,
                });
            }
        }
    }
    if candidates.is_empty() {
        return Ok(Some((0, 0)));
    }
    // Durable before anything is removed.
    run.write_batch(region, &entries)?;
    let (to, inbox) = CompletionTarget::channel();
    let watch = Arc::clone(&target.watch);
    let d = target.dimension;
    let change: Change = Box::new(move |free| {
        watch.change_untouched(
            &free,
            &mut |pos| {
                vec![
                    StoreOp::Delete(RecordKey::chunk(d, pos)),
                    StoreOp::Delete(RecordKey::entities(d, pos)),
                    StoreOp::Delete(RecordKey::poi(d, pos)),
                ]
            },
            Token(0),
            to,
        )
    });
    let Some(removed) = guard.on_owner(candidates, change) else {
        return Ok(None);
    };
    wait(&inbox, removed.len() * 3);
    let mut freed = 0;
    if !removed.is_empty() {
        for stream in [Stream::Chunk, Stream::Entities, Stream::Poi] {
            match target.store.compact(stream, region) {
                Ok(Some((before, after))) => freed += before.saturating_sub(after),
                Ok(None) => {}
                Err(e) => log::warn!(
                    "Trim: region {} {} of {} was not compacted: {e}",
                    region.0,
                    region.1,
                    target.name
                ),
            }
        }
    }
    Ok(Some((removed.len() as u64, freed)))
}

/// What [`restore_file`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRestored {
    /// The undo file is damaged; nothing was put back.
    Damaged,
    /// The owner is gone; nothing was put back.
    Gone,
    /// Chunks put back, and chunks left as they are (generated again, loaded, players near).
    Done {
        /// Chunks put back.
        restored: u64,
        /// Chunks left as they are.
        present: u64,
    },
}

/// Puts back the chunks of one undo file where the world holds none now (not committed).
///
/// # Errors
/// When the store fails.
pub fn restore_file(target: &Target, file: &Path, guard: &dyn Guard) -> io::Result<FileRestored> {
    let entries = match trash::read_batch(file) {
        Ok(entries) => entries,
        Err(e) => {
            log::error!("Trim undo: {e}; its chunks cannot be put back");
            return Ok(FileRestored::Damaged);
        }
    };
    let mut by_pos: FxHashMap<ChunkPos, Vec<Entry>> = FxHashMap::default();
    for entry in entries {
        by_pos.entry(entry.pos).or_default().push(entry);
    }
    let mut positions: Vec<ChunkPos> = by_pos.keys().copied().collect();
    positions.sort_unstable();
    target.watch.claim(&positions);
    let result = restore(target, &positions, by_pos, guard);
    target.watch.release(&positions);
    Ok(match result? {
        None => FileRestored::Gone,
        Some(restored) => FileRestored::Done {
            restored,
            present: positions.len() as u64 - restored,
        },
    })
}

/// Puts back the claimed chunks of one undo file that are missing; `None` if the owner is
/// gone.
fn restore(
    target: &Target,
    positions: &[ChunkPos],
    by_pos: FxHashMap<ChunkPos, Vec<Entry>>,
    guard: &dyn Guard,
) -> io::Result<Option<u64>> {
    let d = target.dimension;
    let metas = positions
        .iter()
        .flat_map(|&p| {
            [
                StoreOp::Meta(RecordKey::chunk(d, p)),
                StoreOp::Meta(RecordKey::entities(d, p)),
                StoreOp::Meta(RecordKey::poi(d, p)),
            ]
        })
        .collect();
    let mut missing = Vec::new();
    let mut results = ops(&*target.store, metas).into_iter();
    for &pos in positions {
        let mut empty = true;
        for _ in 0..3 {
            match results.next() {
                Some(StoreResult::Missing) => {}
                Some(StoreResult::Failed(e)) => return Err(e),
                _ => empty = false,
            }
        }
        if empty {
            // The undo file may predate a format switch.
            for entry in &by_pos[&pos] {
                match entry.stream {
                    Stream::Chunk => {
                        target.codec.decode(pos, &entry.meta, &entry.bytes)?;
                    }
                    Stream::Entities => {
                        target
                            .codec
                            .decode_entities(pos, &entry.meta, &entry.bytes)?;
                    }
                    Stream::Poi => {
                        target.codec.decode_poi(pos, &entry.meta, &entry.bytes)?;
                    }
                }
            }
            missing.push(pos);
        }
    }
    let counts: FxHashMap<ChunkPos, usize> = by_pos.iter().map(|(p, e)| (*p, e.len())).collect();
    let (to, inbox) = CompletionTarget::channel();
    let watch = Arc::clone(&target.watch);
    let change: Change = Box::new(move |free| {
        watch.change_untouched(
            &free,
            &mut |pos| {
                by_pos.get(&pos).map_or_else(Vec::new, |entries| {
                    entries
                        .iter()
                        .map(|e| StoreOp::Put {
                            key: RecordKey {
                                dimension: d,
                                pos,
                                stream: e.stream,
                            },
                            meta: e.meta,
                            bytes: Arc::clone(&e.bytes),
                        })
                        .collect()
                })
            },
            Token(0),
            to,
        )
    });
    let Some(restored) = guard.on_owner(missing, change) else {
        return Ok(None);
    };
    let n = restored
        .iter()
        .map(|p| counts.get(p).copied().unwrap_or(0))
        .sum();
    let failed = wait(&inbox, n);
    if failed > 0 {
        return Err(io::Error::other(format!(
            "{failed} records could not be put back"
        )));
    }
    Ok(Some(restored.len() as u64))
}

#[cfg(test)]
mod tests;
