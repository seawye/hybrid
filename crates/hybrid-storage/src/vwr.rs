//! Region files of the own world format (`r.<x>.<z>.vwr`, #25): 32 × 32 chunks, like Anvil's
//! grid, so conversion is 1:1 per file.
//!
//! ```text
//! offset 0          header (4 KiB): magic "VWR\x01", format version
//! offset 4 KiB      index copy A: generation u64, checksum u32, reserved u32,
//!                   then 1024 entries of 24 B
//! offset INDEX_B    index copy B, the same
//! offset DATA_START records, 256 B aligned
//! ```
//!
//! An entry is offset u48, stored length u32, raw length u32, data version u32, checksum u32
//! (low 32 bits of xxh3-64 of the stored bytes), status u8 and flags u8 (§4.1 of the storage
//! design). Every read checks the record's checksum.
//!
//! Crash safety (copy on write, A/B index like LMDB's meta pages): a record is never written
//! over a record the index on disk points to. Writes change only the index in memory;
//! [`VwrFile::flush`] syncs the records, writes the index into the older copy with the next
//! generation and its checksum, and syncs again. An ambiguous generation or failed checksum
//! blocks access. The older copy may point at reused space and is never replayed.
#![allow(
    clippy::cast_possible_truncation,
    reason = "fixed-width fields of a file format: each length, index or hash is bounded to its field (or cut to it on purpose)"
)]

use hybrid_base::jcast;
use hybrid_platform::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use hybrid_base::ChunkPos;
use hybrid_chunk::store::RecordMeta;

use crate::compression::MAX_DECOMPRESSED;
use crate::region::{RecordRead, gate, slot};

/// Magic and format version at the start of every file.
const MAGIC: [u8; 4] = *b"VWR\x01";
const FORMAT_VERSION: u32 = 1;
const HEADER: u64 = 4096;
const ENTRIES: usize = 1024;
const ENTRY: usize = 24;
/// Generation, checksum and a reserved word in front of the entries of an index copy.
const TRAILER: usize = 16;
const INDEX_BYTES: usize = TRAILER + ENTRIES * ENTRY;
/// Space of one index copy, aligned.
const INDEX_SPACE: u64 = (INDEX_BYTES as u64).div_ceil(ALIGN) * ALIGN;
const INDEX_A: u64 = HEADER;
const INDEX_B: u64 = HEADER + INDEX_SPACE;
/// Where records start.
pub const DATA_START: u64 = HEADER + 2 * INDEX_SPACE;
/// Record alignment: ~128 B lost per record instead of Anvil's ~2 KiB.
const ALIGN: u64 = 256;
/// Free space between two records that are still read in one go.
const MAX_GAP: u64 = 32 * 1024;
/// Largest single read of neighbouring records.
const MAX_RUN: u64 = 1024 * 1024;

/// The checksum of stored bytes: the low 32 bits of xxh3-64 (88 ns for a 4.5 KB record).
pub fn checksum(bytes: &[u8]) -> u32 {
    twox_hash::XxHash3_64::oneshot(bytes) as u32
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Where a record lies and what is known about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Entry {
    /// 0 = no record.
    offset: u64,
    len: u32,
    meta: RecordMeta,
}

impl Entry {
    fn space(&self) -> u64 {
        u64::from(self.len).div_ceil(ALIGN) * ALIGN
    }

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.offset.to_le_bytes()[..6]);
        out.extend_from_slice(&self.len.to_le_bytes());
        out.extend_from_slice(&self.meta.raw_len.to_le_bytes());
        out.extend_from_slice(&self.meta.data_version.to_le_bytes());
        out.extend_from_slice(&self.meta.checksum.to_le_bytes());
        out.push(self.meta.status);
        out.push(self.meta.flags);
    }

    fn read(bytes: &[u8; ENTRY]) -> Entry {
        let &[
            o0,
            o1,
            o2,
            o3,
            o4,
            o5,
            l0,
            l1,
            l2,
            l3,
            r0,
            r1,
            r2,
            r3,
            d0,
            d1,
            d2,
            d3,
            c0,
            c1,
            c2,
            c3,
            status,
            flags,
        ] = bytes;
        Entry {
            offset: u64::from_le_bytes([o0, o1, o2, o3, o4, o5, 0, 0]),
            len: u32::from_le_bytes([l0, l1, l2, l3]),
            meta: RecordMeta {
                raw_len: u32::from_le_bytes([r0, r1, r2, r3]),
                data_version: u32::from_le_bytes([d0, d1, d2, d3]),
                checksum: u32::from_le_bytes([c0, c1, c2, c3]),
                status,
                flags,
            },
        }
    }
}

/// One parsed index copy: generation and entries; `None` if its checksum fails.
fn parse_index(bytes: &[u8]) -> Option<(u64, Vec<Entry>)> {
    let generation = u64::from_le_bytes(bytes[..8].try_into().ok()?);
    let stored = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
    if generation == 0 || stored != index_checksum(generation, &bytes[TRAILER..INDEX_BYTES]) {
        return None;
    }
    let entries = bytes[TRAILER..INDEX_BYTES]
        .as_chunks::<ENTRY>()
        .0
        .iter()
        .map(Entry::read)
        .collect();
    Some((generation, entries))
}

fn index_checksum(generation: u64, entries: &[u8]) -> u32 {
    twox_hash::XxHash3_64::oneshot_with_seed(generation, entries) as u32
}

fn index_offset(copy: usize) -> u64 {
    if copy == 0 { INDEX_A } else { INDEX_B }
}

fn empty_header() -> Vec<u8> {
    let mut head = vec![0; DATA_START as usize];
    head[..4].copy_from_slice(&MAGIC);
    head[4..8].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    let index = &mut head[INDEX_A as usize..][..INDEX_BYTES];
    index[..8].copy_from_slice(&1u64.to_le_bytes());
    let sum = index_checksum(1, &index[TRAILER..]);
    index[8..12].copy_from_slice(&sum.to_le_bytes());
    head
}

fn initialize(path: &Path) -> io::Result<()> {
    let (tmp, file) = crate::files::create_temp(path)?;
    // Both indexes must be valid before extending the file with the first
    // payload. A crash before its flush must still leave an unambiguous pair.
    let mut head = empty_header();
    let index = &mut head[INDEX_B as usize..][..INDEX_BYTES];
    index[..8].copy_from_slice(&2u64.to_le_bytes());
    let sum = index_checksum(2, &index[TRAILER..]);
    index[8..12].copy_from_slice(&sum.to_le_bytes());
    let result = fs::write_all_at(&file, &head, 0)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::hard_link(&tmp, path));
    drop(file);
    let _ = fs::remove_file(tmp);
    result?;
    crate::files::sync_parent(path)
}

/// One open own-format region file.
#[derive(Debug)]
pub struct VwrFile {
    file: File,
    /// The file name, for the backup lock ([`gate`]).
    name: String,
    /// The folder of the file, for records kept when they are unreadable.
    dir: PathBuf,
    entries: Vec<Entry>,
    /// Generation of the newest valid index copy on disk and which copy it is.
    generation: u64,
    active: usize,
    /// Free gaps (start, length) between records, sorted by start.
    free: Vec<(u64, u64)>,
    /// End of the record space in use.
    end: u64,
    /// Space of replaced records the index on disk may still point to; free after a flush.
    freed: Vec<(u64, u64)>,
    /// Slots whose record was written since the last flush (no index on disk points to it).
    fresh: Vec<bool>,
    /// The index in memory differs from the one on disk.
    dirty: bool,
    /// Until the same index is successfully synced no pending record may be reused.
    publishing: bool,
    committed_end: u64,
}

impl VwrFile {
    /// Only a missing path is absent. Publish a new, complete empty file without replacing one.
    pub fn open(path: &Path, create: bool) -> io::Result<Option<VwrFile>> {
        let open = || OpenOptions::new().read(true).write(true).open(path);
        let file = match open() {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !create => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                initialize(path)?;
                open()?
            }
            Err(e) => return Err(e),
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let length = file.metadata()?.len();
        let mut region = VwrFile {
            file,
            name,
            dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
            entries: vec![Entry::default(); ENTRIES],
            generation: 0,
            active: 1,
            free: Vec::new(),
            end: DATA_START,
            freed: Vec::new(),
            fresh: vec![false; ENTRIES],
            dirty: false,
            publishing: false,
            committed_end: DATA_START,
        };
        let mut head = vec![0u8; DATA_START as usize];
        if length < DATA_START {
            // The original writer stopped immediately after the first empty index.
            if length == INDEX_A + INDEX_BYTES as u64 {
                fs::read_exact_at(&region.file, &mut head[..length as usize], 0)?;
                if head == empty_header() {
                    region.active = 0;
                    region.generation = 1;
                    return Ok(Some(region));
                }
            }
            return Err(invalid(format!("{}: truncated header", region.name)));
        }
        fs::read_exact_at(&region.file, &mut head, 0)?;
        if head[..4] != MAGIC {
            return Err(invalid(format!(
                "{}: not a Hybrid region file",
                region.name
            )));
        }
        let version = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        if version != FORMAT_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("{}: format version {version} is not supported", region.name),
            ));
        }
        let ambiguous = || {
            invalid(format!(
                "{}: ambiguous or damaged VWR index",
                path.display()
            ))
        };
        if head[8..HEADER as usize].iter().any(|&v| v != 0) {
            return Err(ambiguous());
        }

        for copy in 0..2 {
            let at = index_offset(copy) as usize;
            let bytes = &head[at..at + INDEX_BYTES];
            if copy == 1
                && region.generation == 1
                && length == DATA_START
                && bytes.iter().all(|&b| b == 0)
            {
                break;
            }
            let (generation, entries) = parse_index(bytes).ok_or_else(ambiguous)?;
            if generation % 2 == copy as u64
                || (generation == 1 && entries.iter().any(|e| *e != Entry::default()))
                || bytes[12..TRAILER] != [0; 4]
                || (copy == 1 && generation.abs_diff(region.generation) != 1)
            {
                return Err(ambiguous());
            }
            if generation < region.generation {
                Self::validate(&entries, length, &region.name)?;
            } else {
                region.entries = entries;
                region.generation = generation;
                region.active = copy;
                region.rebuild_free(length)?;
            }
        }

        region.committed_end = region.end;
        Ok(Some(region))
    }

    /// Rebuilds the free space from the entries; checks that records lie inside the file, do
    /// not overlap and are not larger than a record may be.
    fn rebuild_free(&mut self, length: u64) -> io::Result<()> {
        let used = Self::validate(&self.entries, length, &self.name)?;
        let mut at = DATA_START;
        self.free.clear();
        for (start, space, _) in used {
            if start > at {
                self.free.push((at, start - at));
            }
            at = start + space;
        }
        self.end = at;
        Ok(())
    }

    fn validate(entries: &[Entry], length: u64, name: &str) -> io::Result<Vec<(u64, u64, u64)>> {
        for entry in entries {
            if (entry.offset == 0 && *entry != Entry::default())
                || (entry.offset != 0 && entry.len == 0)
                || entry.meta.raw_len as usize > MAX_DECOMPRESSED
                || entry.meta.flags & !7 != 0
                || (entry.meta.status != RecordMeta::STATUS_UNKNOWN
                    && entry.meta.status as usize >= hybrid_chunk::ChunkStatus::ALL.len())
            {
                return Err(invalid(format!("{name}: invalid record metadata")));
            }
        }
        let mut used: Vec<(u64, u64, u64)> = entries
            .iter()
            .filter(|e| e.offset != 0)
            .map(|e| (e.offset, e.space(), u64::from(e.len)))
            .collect();
        used.sort_unstable();
        let mut at = DATA_START;
        for &(start, space, len) in &used {
            if len > MAX_DECOMPRESSED as u64
                || start < at
                || start % ALIGN != 0
                || start + len > length
            {
                return Err(invalid(format!("{name}: invalid or overlapping records")));
            }
            at = start + space;
        }
        Ok(used)
    }

    /// The file name (`r.<x>.<z>.vwr`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether a chunk is stored.
    pub fn contains(&self, pos: ChunkPos) -> bool {
        self.entries[slot(pos)].offset != 0
    }

    /// The metadata of every stored record by slot.
    pub fn metas(&self) -> impl Iterator<Item = (usize, RecordMeta)> + '_ {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.offset != 0)
            .map(|(slot, e)| (slot, e.meta))
    }

    /// Bytes of the file not used by records (gaps and replaced records).
    pub fn free_bytes(&self) -> u64 {
        self.free.iter().map(|f| f.1).sum::<u64>() + self.freed.iter().map(|f| f.1).sum::<u64>()
    }

    fn allocate(&mut self, space: u64) -> u64 {
        if let Some(index) = self.free.iter().position(|f| f.1 >= space) {
            let (start, length) = self.free[index];
            if length == space {
                self.free.remove(index);
            } else {
                self.free[index] = (start + space, length - space);
            }
            return start;
        }
        let start = self.end;
        self.end += space;
        start
    }

    fn release(&mut self, start: u64, space: u64) {
        if start + space == self.end {
            self.end = start;
            // The gap before it may now end at the end too.
            if let Some(&(last, length)) = self.free.last()
                && last + length == self.end
            {
                self.end = last;
                self.free.pop();
            }
            return;
        }
        let index = self.free.partition_point(|f| f.0 < start);
        self.free.insert(index, (start, space));
        // Merge with the neighbours.
        if index + 1 < self.free.len() && start + space == self.free[index + 1].0 {
            self.free[index].1 += self.free[index + 1].1;
            self.free.remove(index + 1);
        }
        if index > 0 && self.free[index - 1].0 + self.free[index - 1].1 == start {
            self.free[index - 1].1 += self.free[index].1;
            self.free.remove(index);
        }
    }

    /// Writes a record; the checksum is computed here. It becomes durable with the next
    /// [`flush`](Self::flush).
    pub fn write_record(
        &mut self,
        pos: ChunkPos,
        meta: RecordMeta,
        record: &[u8],
    ) -> io::Result<()> {
        if self.publishing {
            self.flush(true)?;
        }
        if record.is_empty()
            || record.len() > MAX_DECOMPRESSED
            || meta.raw_len as usize > MAX_DECOMPRESSED
            || meta.flags & !7 != 0
            || (meta.status != RecordMeta::STATUS_UNKNOWN
                && meta.status as usize >= hybrid_chunk::ChunkStatus::ALL.len())
        {
            return Err(invalid(format!(
                "chunk {pos:?}: record of {} bytes",
                record.len()
            )));
        }
        // An older empty file may only have its first index.
        if self.generation == 1 {
            self.dirty = true;
            self.flush(true)?;
        }
        let _gate = gate(&self.name);
        let index = slot(pos);
        let entry = Entry {
            offset: 0,
            len: record.len() as u32,
            meta: RecordMeta {
                checksum: checksum(record),
                ..meta
            },
        };
        let space = entry.space();
        let start = self.allocate(space);
        if start >= 1 << 48 {
            self.release(start, space);
            return Err(invalid(format!("{}: offset overflow", self.name)));
        }
        if let Err(e) = fs::write_all_at(&self.file, record, start) {
            self.release(start, space);
            return Err(e);
        }
        self.replace(
            index,
            Entry {
                offset: start,
                ..entry
            },
        );
        Ok(())
    }

    /// Removes a chunk; durable with the next flush.
    pub fn delete(&mut self, pos: ChunkPos) -> io::Result<()> {
        let index = slot(pos);
        if self.publishing {
            self.flush(true)?;
        }
        if self.entries[index].offset != 0 {
            let _gate = gate(&self.name);
            self.replace(index, Entry::default());
        }
        Ok(())
    }

    fn replace(&mut self, index: usize, entry: Entry) {
        let old = std::mem::replace(&mut self.entries[index], entry);
        if old.offset != 0 {
            if self.fresh[index] {
                // No index on disk points to it.
                self.release(old.offset, old.space());
            } else {
                self.freed.push((old.offset, old.space()));
            }
        }
        self.fresh[index] = entry.offset != 0;
        self.dirty = true;
    }

    /// Makes every write durable: syncs the records (with `sync`), writes the index into the
    /// older copy with the next generation, syncs again, then frees replaced records. Without
    /// `sync` (`sync-chunk-writes=false`) the order on disk is left to the operating system.
    pub fn flush(&mut self, sync: bool) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let _gate = gate(&self.name);
        if sync || self.publishing {
            self.file.sync_data()?;
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| invalid(format!("{}: generation overflow", self.name)))?;
        let copy = 1 - self.active;
        let mut bytes = Vec::with_capacity(INDEX_BYTES);
        bytes.extend_from_slice(&generation.to_le_bytes());
        bytes.extend_from_slice(&[0; 8]);
        for entry in &self.entries {
            entry.write(&mut bytes);
        }
        let sum = index_checksum(generation, &bytes[TRAILER..]);
        bytes[8..12].copy_from_slice(&sum.to_le_bytes());
        let sync = sync || self.publishing;
        let retrying = self.publishing;
        self.publishing = true;
        fs::write_all_at(&self.file, &bytes, index_offset(copy))?;
        if sync {
            self.file.sync_data()?;
        }
        if retrying {
            let mut observed = vec![0; INDEX_BYTES];
            fs::read_exact_at(&self.file, &mut observed, index_offset(copy))?;
            if observed != bytes {
                return Err(invalid(format!("{}: index not confirmed", self.name)));
            }
        }
        self.publishing = false;
        self.generation = generation;
        self.active = copy;
        self.dirty = false;
        self.fresh.fill(false);
        for (start, space) in std::mem::take(&mut self.freed) {
            self.release(start, space);
        }
        let protected = self.end.max(self.committed_end);
        self.committed_end = self.end;
        if sync
            && let Ok(meta) = self.file.metadata()
            && meta.len() > protected
            && let Err(e) = self.file.set_len(protected)
        {
            log::warn!("Cannot shorten {}: {e}", self.name);
        }
        Ok(())
    }

    /// Whether writes wait for a flush.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Bound both retained frames and the work handed to decoders. One
    /// oversized (but legal) record always fits a job by itself.
    pub(crate) fn batch_len(&self, slots: impl Iterator<Item = usize>) -> usize {
        let mut bytes = 0;
        let mut count = 0;
        for slot in slots {
            let entry = self.entries[slot & 1023];
            let cost = entry.len.max(entry.meta.raw_len) as usize;
            if count != 0 && bytes + cost > MAX_DECOMPRESSED {
                break;
            }
            bytes += cost;
            count += 1;
        }
        count
    }

    /// Reads the record of a chunk with its metadata.
    pub fn read_record(&self, pos: ChunkPos) -> io::Result<Option<(RecordMeta, Vec<u8>)>> {
        let mut out = Vec::with_capacity(1);
        self.read_many(pos.region(), &[slot(pos)], &[], &mut out);
        match out.pop() {
            Some(read) => Ok(read.record?.map(|r| (read.meta, r))),
            None => Ok(None),
        }
    }

    /// Reads the records of the `wanted` slots with as few reads as possible: records close
    /// to each other are read together. Records of `ahead` that lie next to a wanted one are
    /// read along (flagged `ahead`). Returns the number of reads and the bytes read.
    pub fn read_many(
        &self,
        region: (i32, i32),
        wanted: &[usize],
        ahead: &[usize],
        out: &mut Vec<RecordRead>,
    ) -> (usize, usize) {
        // (offset, len, slot, ahead)
        let mut records: Vec<(u64, u64, usize, bool)> = Vec::new();
        for &slot in wanted {
            let entry = self.entries[slot & 1023];
            if entry.offset == 0 {
                out.push(RecordRead {
                    slot,
                    ahead: false,
                    meta: RecordMeta::default(),
                    record: Ok(None),
                });
            } else {
                records.push((entry.offset, u64::from(entry.len), slot, false));
            }
        }
        let n = self
            .batch_len(wanted.iter().chain(ahead).copied())
            .saturating_sub(wanted.len());
        for &slot in &ahead[..n] {
            let entry = self.entries[slot & 1023];
            if entry.offset != 0 && !wanted.contains(&slot) {
                records.push((entry.offset, u64::from(entry.len), slot, true));
            }
        }
        records.sort_unstable_by_key(|r| r.0);
        records.dedup_by_key(|r| r.2);
        let (mut reads, mut bytes) = (0, 0);
        let mut index = 0;
        let mut buffer = Vec::new();
        while index < records.len() {
            let run_start = records[index].0;
            let mut run_end = run_start + records[index].1;
            let mut end = index + 1;
            while end < records.len() {
                let (start, len, ..) = records[end];
                if start > run_end + MAX_GAP || (start + len).max(run_end) - run_start > MAX_RUN {
                    break;
                }
                run_end = run_end.max(start + len);
                end += 1;
            }
            let run = &records[index..end];
            index = end;
            if run.iter().all(|r| r.3) {
                continue;
            }
            buffer.clear();
            buffer.resize((run_end - run_start) as usize, 0);
            reads += 1;
            bytes += buffer.len();
            let result =
                crate::service::retry(|| fs::read_exact_at(&self.file, &mut buffer, run_start));
            for &(start, len, slot, ahead) in run {
                let entry = self.entries[slot & 1023];
                let record = match &result {
                    Ok(()) => {
                        let at = (start - run_start) as usize;
                        let record = &buffer[at..at + len as usize];
                        if checksum(record) == entry.meta.checksum {
                            Ok((entry.meta, record.to_vec()))
                        } else {
                            if !ahead {
                                crate::unreadable::keep_raw(
                                    &self.dir,
                                    ChunkPos::new(
                                        region.0 * 32 + jcast::len(slot & 31),
                                        region.1 * 32 + jcast::len(slot / 32),
                                    ),
                                    record,
                                );
                            }
                            Err(invalid(format!(
                                "{}: slot {slot} checksum mismatch; older index for offline recovery only",
                                self.name
                            )))
                        }
                    }
                    Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
                };
                // A damaged neighbour read ahead is simply not cached.
                if ahead && record.is_err() {
                    continue;
                }
                let (meta, record) = match record {
                    Ok((meta, record)) => (meta, Ok(Some(record))),
                    Err(e) => (RecordMeta::default(), Err(e)),
                };
                out.push(RecordRead {
                    slot,
                    ahead,
                    meta,
                    record,
                });
            }
        }
        (reads, bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hybrid-vwr-{name}-{}", std::process::id()));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        hybrid_platform::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn record(slot: usize, version: u8, len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| (i as u8).wrapping_mul(7) ^ slot as u8 ^ version)
            .collect()
    }

    fn meta(version: u8) -> RecordMeta {
        RecordMeta {
            data_version: 4000 + u32::from(version),
            raw_len: 1,
            status: 9,
            flags: 1,
            checksum: 0,
        }
    }

    fn pos(slot: usize) -> ChunkPos {
        ChunkPos::new(jcast::len(slot & 31), jcast::len(slot / 32))
    }

    /// Records survive a reopen with their metadata; neighbours come in one read.
    #[test]
    fn write_flush_reopen() {
        let dir = temp("basic");
        let path = dir.join("r.0.0.vwr");
        drop(VwrFile::open(&path, true).unwrap().unwrap());
        assert_eq!(fs::metadata(&path).unwrap().len(), DATA_START);
        let mut file = VwrFile::open(&path, false).unwrap().unwrap();
        for slot in 0..40 {
            file.write_record(pos(slot), meta(1), &record(slot, 1, 300 + slot * 50))
                .unwrap();
        }
        file.delete(pos(3)).unwrap();
        file.flush(true).unwrap();
        drop(file);
        let file = VwrFile::open(&path, false).unwrap().unwrap();
        let mut out = Vec::new();
        let (reads, _) = file.read_many((0, 0), &[0, 1, 2, 3, 4], &[5, 6], &mut out);
        assert_eq!(reads, 1);
        for read in &out {
            match read.slot {
                3 => assert!(read.record.as_ref().unwrap().is_none()),
                slot => {
                    assert_eq!(
                        read.record.as_ref().unwrap().as_deref(),
                        Some(&record(slot, 1, 300 + slot * 50)[..])
                    );
                    assert_eq!(read.meta.data_version, 4001);
                    assert_eq!(read.meta.status, 9);
                }
            }
        }
        assert_eq!(out.len(), 7);
        hybrid_platform::fs::remove_dir_all(dir).unwrap();
    }

    /// A crash before a flush leaves the file as of the last flush, whatever was written
    /// after it; a crash while the index copy is written (a torn copy) too.
    #[test]
    fn crash_leaves_the_last_flush() {
        let dir = temp("crash");
        let path = dir.join("r.0.0.vwr");
        let mut file = VwrFile::open(&path, true).unwrap().unwrap();
        for slot in 0..64 {
            file.write_record(pos(slot), meta(1), &record(slot, 1, 4000))
                .unwrap();
        }
        file.flush(true).unwrap();
        let flushed = hybrid_platform::fs::read(&path).unwrap();
        // Overwrite every chunk twice, then crash without a flush.
        for version in 2..4 {
            for slot in 0..64 {
                file.write_record(pos(slot), meta(version), &record(slot, version, 5000))
                    .unwrap();
            }
        }
        file.dirty = false;
        drop(file);
        let check = |version: u8, len: usize| {
            let file = VwrFile::open(&path, false).unwrap().unwrap();
            for slot in 0..64 {
                let (meta, bytes) = file.read_record(pos(slot)).unwrap().unwrap();
                assert_eq!(bytes, record(slot, version, len), "slot {slot}");
                assert_eq!(meta.data_version, 4000 + u32::from(version));
            }
        };
        check(1, 4000);
        // The new records never touched the flushed ones.
        let now = hybrid_platform::fs::read(&path).unwrap();
        assert_eq!(now[..flushed.len()], flushed[..]);

        // Flush a new version, but tear its index copy: the generation is ambiguous.
        let mut file = VwrFile::open(&path, false).unwrap().unwrap();
        for slot in 0..64 {
            file.write_record(pos(slot), meta(5), &record(slot, 5, 3000))
                .unwrap();
        }
        let copy = 1 - file.active;
        file.flush(true).unwrap();
        drop(file);
        check(5, 3000);
        let mut bytes = hybrid_platform::fs::read(&path).unwrap();
        bytes[index_offset(copy) as usize + TRAILER + 100] ^= 0xff;
        hybrid_platform::fs::write(&path, &bytes).unwrap();
        assert!(VwrFile::open(&path, false).is_err());
        hybrid_platform::fs::remove_dir_all(dir).unwrap();
    }

    /// A damaged record is reported, never returned.
    #[test]
    fn checksums_catch_damage() {
        let dir = temp("damage");
        let path = dir.join("r.0.0.vwr");
        let mut file = VwrFile::open(&path, true).unwrap().unwrap();
        file.write_record(pos(0), meta(1), &record(0, 1, 2000))
            .unwrap();
        file.write_record(pos(1), meta(1), &record(1, 1, 2000))
            .unwrap();
        file.flush(true).unwrap();
        file.write_record(pos(1), meta(2), &record(1, 2, 2000))
            .unwrap();
        file.flush(true).unwrap();
        let at = |slot: usize| file.entries[slot].offset as usize;
        let (first, second) = (at(0), at(1));
        drop(file);
        let mut bytes = hybrid_platform::fs::read(&path).unwrap();
        bytes[first + 10] ^= 1;
        bytes[second + 10] ^= 1;
        hybrid_platform::fs::write(&path, &bytes).unwrap();
        let file = VwrFile::open(&path, false).unwrap().unwrap();
        let error = file.read_record(pos(0)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("checksum"), "{error}");
        // Chunk 1 still has its version 1 in the older index copy.
        assert!(file.read_record(pos(1)).is_err());
        hybrid_platform::fs::remove_dir_all(dir).unwrap();
    }

    /// Replaced space is reused after a flush, so a file rewritten many times stays small.
    #[test]
    fn space_is_reused() {
        let dir = temp("reuse");
        let path = dir.join("r.0.0.vwr");
        let mut file = VwrFile::open(&path, true).unwrap().unwrap();
        for version in 0..50u8 {
            for slot in 0..32 {
                file.write_record(pos(slot), meta(version), &record(slot, version, 1000))
                    .unwrap();
            }
            file.flush(true).unwrap();
        }
        let length = hybrid_platform::fs::metadata(&path).unwrap().len();
        assert!(length <= DATA_START + 3 * 32 * 1024, "{length}");
        hybrid_platform::fs::remove_dir_all(dir).unwrap();
    }
}
