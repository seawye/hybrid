//! Anvil region files (`r.<x>.<z>.mca`): 32 × 32 chunks in 4 KiB sectors.
//!
//! Vanilla: `RegionFile`. The header holds 1024 sector offsets (3 bytes offset, 1 byte count)
//! and 1024 timestamps. A chunk starts with its length (4 bytes, including the compression byte)
//! and its compression id; chunks above 255 sectors live in an external file `c.<x>.<z>.mcc`
//! and set bit 128 of the compression id. Older Spigot regions may instead use a count of
//! 255 for a larger inline record. Reserve its full span, but keep new writes standard.
//!
//! A record is what follows the length: the compression id and the compressed chunk NBT. All IO
//! is positional, so one open instance serves reads and writes without seeking. Sectors a write
//! replaces stay reserved until the next [`RegionFile::sync`] (or [`RegionFile::release_freed`]):
//! until the new header is durable, the old record on disk must not be overwritten.
#![allow(
    clippy::cast_possible_truncation,
    reason = "fixed-width fields of a file format: each length, index or hash is bounded to its field (or cut to it on purpose)"
)]

use hybrid_base::jcast;
use hybrid_platform::fs::{self, File, OpenOptions};
use hybrid_platform::time::UNIX_EPOCH;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hybrid_base::ChunkPos;
use hybrid_chunk::store::RecordMeta;

use crate::compression::Compression;

const SECTOR: usize = 4096;
const HEADER_SECTORS: usize = 2;
const MAX_SECTORS: usize = 255;
const EXTERNAL: u8 = 128;
/// Free sectors between two records that are still read in one go: 32 KiB more per read cost
/// less than a second read on IOPS-bound disks (#56 measurements).
const MAX_GAP_SECTORS: usize = 8;
/// Largest single read of neighbouring records.
const MAX_RUN_SECTORS: usize = 256;

/// Locks that keep a backup from copying a region file while a chunk is written into it, by
/// file name (the same name in other dimensions only shares the lock).
static GATES: [Mutex<()>; 64] = [const { Mutex::new(()) }; 64];

/// Holds the backup lock of the region file `name` (e.g. `r.0.-1.mca`).
pub fn gate(name: &str) -> MutexGuard<'static, ()> {
    let mut hasher = std::hash::DefaultHasher::new();
    name.hash(&mut hasher);
    let index = (hasher.finish() % GATES.len() as u64) as usize;
    GATES[index].lock().unwrap_or_else(PoisonError::into_inner)
}

/// One open region file.
#[derive(Debug)]
pub struct RegionFile {
    file: File,
    /// The file name, for [`gate`].
    name: String,
    dir: PathBuf,
    offsets: [u32; 1024],
    timestamps: [u32; 1024],
    /// Actual counts for legacy inline records larger than the header field.
    extended: HashMap<u32, usize>,
    used: Vec<bool>,
    /// Sectors of replaced records, free after the next sync.
    freed: Vec<(usize, usize)>,
    /// Header entries are written only by [`RegionFile::sync`], after the records they point
    /// to are durable ([`RegionFile::order_writes`]).
    ordered: bool,
    /// The header in memory differs from the one on disk (ordered writes).
    header_dirty: bool,
    /// External files of chunks stored in the region file again (or deleted), removed once
    /// the header no longer points to them (ordered writes).
    stale_external: Vec<ChunkPos>,
}

/// A read of [`RegionFile::read_many`].
#[derive(Debug)]
pub struct RecordRead {
    /// Slot of the chunk in the region (`x & 31 + (z & 31) * 32`).
    pub slot: usize,
    /// Read along with a wanted record (read-ahead).
    pub ahead: bool,
    /// What the file keeps about the record (Anvil: nothing, the status is unknown).
    pub meta: RecordMeta,
    /// The record, `None` if the chunk is not stored.
    pub record: io::Result<Option<Vec<u8>>>,
}

/// The metadata of Anvil records: Anvil keeps none.
const ANVIL_META: RecordMeta = RecordMeta {
    data_version: 0,
    raw_len: 0,
    checksum: 0,
    status: RecordMeta::STATUS_UNKNOWN,
    flags: 0,
};

/// Index of a chunk in its region.
#[inline]
pub fn slot(pos: ChunkPos) -> usize {
    jcast::index((pos.x & 31) + (pos.z & 31) * 32)
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

impl RegionFile {
    /// Opens a region file; creates it if `create` is set, otherwise returns `None` when it does
    /// not exist.
    pub fn open(path: &Path, create: bool) -> io::Result<Option<RegionFile>> {
        Self::open_with(path, create, true)
    }

    /// Opens a region file only for reading: the file is never written, not even a short
    /// header padded; `None` when it does not exist. Writes through it
    /// fail.
    pub fn open_read_only(path: &Path) -> io::Result<Option<RegionFile>> {
        Self::open_with(path, false, false)
    }

    fn open_with(path: &Path, create: bool, writable: bool) -> io::Result<Option<RegionFile>> {
        let file = match OpenOptions::new()
            .read(true)
            .write(writable)
            .create(create)
            .truncate(false)
            .open(path)
        {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !create => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut region = RegionFile {
            file,
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
            offsets: [0; 1024],
            timestamps: [0; 1024],
            extended: HashMap::new(),
            used: vec![true; HEADER_SECTORS],
            freed: Vec::new(),
            ordered: false,
            header_dirty: false,
            stale_external: Vec::new(),
        };
        let len = region.file.metadata()?.len();
        if len < (HEADER_SECTORS * SECTOR) as u64 {
            if len != 0 {
                return Err(invalid(format!("{}: truncated region header", region.name)));
            }
            if !writable {
                return Ok(Some(region));
            }
            // New: start with an empty header (Vanilla pads the same way).
            region.file.set_len((HEADER_SECTORS * SECTOR) as u64)?;
            fs::write_all_at(&region.file, &[0; HEADER_SECTORS * SECTOR], 0)?;
            return Ok(Some(region));
        }
        let mut header = vec![0u8; HEADER_SECTORS * SECTOR];
        fs::read_exact_at(&region.file, &mut header, 0)?;
        let sectors_in_file = usize::try_from(len.div_ceil(SECTOR as u64)).unwrap_or(usize::MAX);
        for i in 0..1024 {
            let offset =
                u32::from_be_bytes(header[i * 4..i * 4 + 4].try_into().unwrap_or_default());
            region.timestamps[i] = u32::from_be_bytes(
                header[SECTOR + i * 4..SECTOR + i * 4 + 4]
                    .try_into()
                    .unwrap_or_default(),
            );
            if offset == 0 {
                continue;
            }
            let start = (offset >> 8) as usize;
            let mut count = (offset & 255) as usize;
            if count == MAX_SECTORS && start >= HEADER_SECTORS && start + count <= sectors_in_file {
                let mut length = [0; 4];
                fs::read_exact_at(&region.file, &mut length, start as u64 * SECTOR as u64)?;
                let bytes = u64::from(u32::from_be_bytes(length));
                if bytes > crate::files::MAX_FILE + 1 {
                    return Err(invalid(format!("{}: oversized slot {i}", region.name)));
                }
                let span = (bytes as usize + 4).div_ceil(SECTOR);
                if span > count {
                    region.extended.insert(offset, span);
                    count = span;
                }
            }
            if start < HEADER_SECTORS
                || count == 0
                || start + count > sectors_in_file
                || !region.is_free(start, count)
            {
                return Err(invalid(format!(
                    "{}: invalid or overlapping slot {i}",
                    region.name
                )));
            }
            region.mark(start, count, true);
            region.offsets[i] = offset;
        }
        Ok(Some(region))
    }

    /// Orders the writes for durability (`sync-chunk-writes`): header entries reach the disk
    /// only in [`RegionFile::sync`], after the sectors they point to are synced, so a crash
    /// leaves the previous version of a chunk readable instead of a header pointing to sectors
    /// that never reached the disk.
    pub fn order_writes(&mut self) {
        self.ordered = true;
    }

    /// The file name (`r.<x>.<z>.mca`).
    pub fn name(&self) -> &str {
        &self.name
    }

    fn sector_count(&self, offset: u32) -> usize {
        let count = (offset & 255) as usize;
        if count == MAX_SECTORS {
            self.extended.get(&offset).copied().unwrap_or(count)
        } else {
            count
        }
    }

    fn is_free(&self, start: usize, count: usize) -> bool {
        (start..start + count).all(|s| !self.used.get(s).copied().unwrap_or(false))
    }

    fn mark(&mut self, start: usize, count: usize, used: bool) {
        if self.used.len() < start + count {
            self.used.resize(start + count, false);
        }
        self.used[start..start + count].fill(used);
    }

    fn free_start(&self, count: usize) -> io::Result<usize> {
        let mut start = HEADER_SECTORS;
        while !self.is_free(start, count) {
            start += 1;
        }
        // A region with many legacy inline records can outgrow a 24-bit sector address.
        if start > 0x00ff_ffff {
            return Err(invalid(format!(
                "{}: sector offset out of range",
                self.name
            )));
        }
        Ok(start)
    }

    fn external_path(&self, pos: ChunkPos) -> PathBuf {
        self.dir.join(format!("c.{}.{}.mcc", pos.x, pos.z))
    }

    /// The chunk position of `slot` in a region.
    fn pos_of(slot: usize, region: (i32, i32)) -> ChunkPos {
        ChunkPos::new(
            region.0 * 32 + jcast::len(slot & 31),
            region.1 * 32 + jcast::len(slot / 32),
        )
    }

    /// Whether a chunk is stored, without reading it.
    pub fn contains(&self, pos: ChunkPos) -> bool {
        self.offsets[slot(pos)] != 0
    }

    /// Reads the raw data of a chunk: its compression and the compressed bytes.
    pub fn read(&mut self, pos: ChunkPos) -> io::Result<Option<(Compression, Vec<u8>)>> {
        let Some(mut record) = self.read_record(pos)? else {
            return Ok(None);
        };
        let id = record.first().copied().unwrap_or(0);
        let compression = Compression::from_id(id)
            .ok_or_else(|| invalid(format!("chunk {pos:?}: unknown compression {id}")))?;
        record.remove(0);
        Ok(Some((compression, record)))
    }

    /// Reads the record of a chunk: its compression id and the compressed bytes.
    pub fn read_record(&self, pos: ChunkPos) -> io::Result<Option<Vec<u8>>> {
        let mut out = Vec::with_capacity(1);
        self.read_many(pos.region(), &[slot(pos)], &[], &mut out);
        out.pop().map_or(Ok(None), |r| r.record)
    }

    /// Reads the records of the `wanted` slots of region `region` with as few reads as
    /// possible: records in neighbouring sectors are read together. Records of `ahead` that
    /// lie next to a wanted one are read along (flagged `ahead`). Returns the number of reads
    /// and the bytes read.
    pub fn read_many(
        &self,
        region: (i32, i32),
        wanted: &[usize],
        ahead: &[usize],
        out: &mut Vec<RecordRead>,
    ) -> (usize, usize) {
        // (start, count, slot, ahead)
        let mut entries: Vec<(usize, usize, usize, bool)> = Vec::new();
        for &slot in wanted {
            let offset = self.offsets[slot & 1023];
            if offset == 0 {
                out.push(RecordRead {
                    slot,
                    ahead: false,
                    meta: ANVIL_META,
                    record: Ok(None),
                });
            } else {
                entries.push((
                    (offset >> 8) as usize,
                    self.sector_count(offset),
                    slot,
                    false,
                ));
            }
        }
        for &slot in ahead {
            let offset = self.offsets[slot & 1023];
            if offset != 0 && !wanted.contains(&slot) {
                entries.push((
                    (offset >> 8) as usize,
                    self.sector_count(offset),
                    slot,
                    true,
                ));
            }
        }
        entries.sort_unstable_by_key(|e| e.0);
        entries.dedup_by_key(|e| e.2);
        let (mut reads, mut bytes) = (0, 0);
        let mut index = 0;
        let mut buffer = Vec::new();
        while index < entries.len() {
            let run_start = entries[index].0;
            let mut run_end = run_start + entries[index].1;
            let mut end = index + 1;
            while end < entries.len() {
                let (start, count, ..) = entries[end];
                if start > run_end + MAX_GAP_SECTORS
                    || (start + count).max(run_end) - run_start > MAX_RUN_SECTORS
                {
                    break;
                }
                run_end = run_end.max(start + count);
                end += 1;
            }
            let run = &entries[index..end];
            index = end;
            // Runs of read-ahead records only are not read.
            if run.iter().all(|e| e.3) {
                continue;
            }
            buffer.clear();
            let size = (run_end - run_start) * SECTOR;
            let result = crate::compression::large_fits(size).and_then(|()| {
                buffer.resize(size, 0);
                reads += 1;
                bytes += size;
                read_sectors(&self.file, &mut buffer, run_start as u64 * SECTOR as u64)
            });
            for &(start, count, slot, ahead) in run {
                let record = match &result {
                    Ok(have) => {
                        let at = (start - run_start) * SECTOR;
                        let pos = Self::pos_of(slot, region);
                        let sectors = &buffer[at..(at + count * SECTOR).min(*have)];
                        let record = self.parse(pos, sectors, count).map(Some);
                        if record.is_err() && !ahead {
                            crate::unreadable::keep_raw(&self.dir, pos, sectors);
                        }
                        record
                    }
                    Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
                };
                // A damaged neighbour read ahead is simply not cached.
                if ahead && record.is_err() {
                    continue;
                }
                out.push(RecordRead {
                    slot,
                    ahead,
                    meta: ANVIL_META,
                    record,
                });
            }
        }
        (reads, bytes)
    }

    /// The record in the sectors of a chunk.
    fn parse(&self, pos: ChunkPos, sectors: &[u8], count: usize) -> io::Result<Vec<u8>> {
        if sectors.len() < 5 {
            return Err(invalid(format!("chunk {pos:?}: truncated record header")));
        }
        let length = u32::from_be_bytes([sectors[0], sectors[1], sectors[2], sectors[3]]) as usize;
        let id = sectors[4];
        if length == 0 || length > sectors.len() - 4 {
            return Err(invalid(format!(
                "chunk {pos:?}: invalid length {length} for {count} sectors"
            )));
        }
        if id & EXTERNAL != 0 {
            let path = self.external_path(pos);
            let data = crate::files::read_limited(&path, crate::files::MAX_FILE)?;
            let mut record = Vec::with_capacity(data.len() + 1);
            record.push(id & !EXTERNAL);
            record.extend_from_slice(&data);
            Ok(record)
        } else {
            Ok(sectors[4..4 + length].to_vec())
        }
    }

    /// Writes the compressed data of a chunk.
    pub fn write(
        &mut self,
        pos: ChunkPos,
        compression: Compression,
        data: &[u8],
    ) -> io::Result<()> {
        let mut record = Vec::with_capacity(data.len() + 1);
        record.push(compression.id());
        record.extend_from_slice(data);
        self.write_record(pos, &record)
    }

    /// Writes the record of a chunk (compression id, then the compressed bytes). New sectors
    /// are written before the header points to them, and the old ones stay reserved until the
    /// next sync, so a crash leaves the old version readable.
    pub fn write_record(&mut self, pos: ChunkPos, record: &[u8]) -> io::Result<()> {
        let Some((&id, data)) = record.split_first() else {
            return Err(invalid(format!("chunk {pos:?}: empty record")));
        };
        if id & EXTERNAL != 0 || Compression::from_id(id).is_none() {
            return Err(invalid(format!("chunk {pos:?}: unknown compression {id}")));
        }
        let _gate = gate(&self.name);
        let index = slot(pos);
        let external_path = self.external_path(pos);
        let needed = (data.len() + 5).div_ceil(SECTOR);
        let count = if needed > MAX_SECTORS { 1 } else { needed };
        let start = self.free_start(count)?;
        let (id, body): (u8, &[u8]) = if needed > MAX_SECTORS {
            crate::files::write_atomic(&external_path, data, false)?;
            self.stale_external.retain(|&p| p != pos);
            (id | EXTERNAL, &[])
        } else {
            (id, data)
        };
        self.mark(start, count, true);
        let mut buffer = Vec::with_capacity(count * SECTOR);
        buffer.extend_from_slice(&(body.len() as u32 + 1).to_be_bytes());
        buffer.push(id);
        buffer.extend_from_slice(body);
        buffer.resize(count * SECTOR, 0);
        if let Err(e) = fs::write_all_at(&self.file, &buffer, start as u64 * SECTOR as u64) {
            self.mark(start, count, false);
            return Err(e);
        }
        let offset = (start as u32) << 8 | count as u32;
        self.set_entry(index, offset)?;
        if id & EXTERNAL == 0 {
            self.drop_external(pos, external_path)?;
        }
        Ok(())
    }

    /// Removes a chunk.
    pub fn delete(&mut self, pos: ChunkPos) -> io::Result<()> {
        let _gate = gate(&self.name);
        if self.offsets[slot(pos)] == 0 {
            return Ok(());
        }
        self.set_entry(slot(pos), 0)?;
        let external_path = self.external_path(pos);
        self.drop_external(pos, external_path)
    }

    /// Removes the external file of a chunk the header no longer points to; with ordered
    /// writes once the header is durable.
    fn drop_external(&mut self, pos: ChunkPos, path: PathBuf) -> io::Result<()> {
        if self.ordered {
            if !self.stale_external.contains(&pos) && path.exists() {
                self.stale_external.push(pos);
            }
            return Ok(());
        }
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Points the header entry of `index` to `offset`; the old sectors wait for the next sync.
    fn set_entry(&mut self, index: usize, offset: u32) -> io::Result<()> {
        let now = hybrid_platform::time::wall()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as u32);
        if self.ordered {
            self.header_dirty = true;
        } else {
            fs::write_all_at(&self.file, &offset.to_be_bytes(), (index * 4) as u64)?;
            fs::write_all_at(&self.file, &now.to_be_bytes(), (SECTOR + index * 4) as u64)?;
        }
        let old = std::mem::replace(&mut self.offsets[index], offset);
        self.timestamps[index] = now;
        if old != 0 {
            let count = self.sector_count(old);
            if count > MAX_SECTORS {
                self.extended.remove(&old);
            }
            self.freed.push(((old >> 8) as usize, count));
        }
        Ok(())
    }

    /// Flushes written data to the disk and frees the sectors of replaced records. With
    /// ordered writes the records are synced first, then the header that points to them.
    pub fn sync(&mut self) -> io::Result<()> {
        self.file.sync_data()?;
        if self.header_dirty {
            let _gate = gate(&self.name);
            self.write_header()?;
            self.file.sync_data()?;
            for pos in std::mem::take(&mut self.stale_external) {
                match fs::remove_file(self.external_path(pos)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
        self.release_freed();
        Ok(())
    }

    /// Writes the header in memory (ordered writes).
    fn write_header(&mut self) -> io::Result<()> {
        let mut header = Vec::with_capacity(HEADER_SECTORS * SECTOR);
        for offset in self.offsets {
            header.extend_from_slice(&offset.to_be_bytes());
        }
        for time in self.timestamps {
            header.extend_from_slice(&time.to_be_bytes());
        }
        fs::write_all_at(&self.file, &header, 0)?;
        self.header_dirty = false;
        Ok(())
    }

    /// Frees the sectors of replaced records without syncing (`sync-chunk-writes=false`).
    pub fn release_freed(&mut self) {
        for (start, count) in std::mem::take(&mut self.freed) {
            self.mark(start, count, false);
        }
    }
}

impl Drop for RegionFile {
    /// A file closed without a sync still gets its header (without the ordering).
    fn drop(&mut self) {
        if self.header_dirty
            && let Err(e) = self.write_header()
        {
            log::error!("Couldn't write the header of {}: {e}", self.name);
        }
    }
}

/// Reads whole sectors at `offset`. The file may end inside its last sector: Vanilla pads the
/// last sector of a region file only when it closes the file cleanly, and its reader takes
/// such a record anyway. Return only the actual byte count: missing padding is fine, but
/// missing payload must not be silently filled with zeros.
fn read_sectors(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    match fs::read_exact_at(file, buf, offset) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
            let available = file.metadata()?.len().saturating_sub(offset);
            let have = available.min(buf.len() as u64) as usize;
            if have + SECTOR <= buf.len() {
                return Err(e);
            }
            fs::read_exact_at(file, &mut buf[..have], offset)?;
            Ok(have)
        }
        Ok(()) => Ok(buf.len()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "test data: small values built for the test"
)]
mod tests {
    use super::*;

    #[test]
    fn write_read_and_external() {
        let dir = std::env::temp_dir().join(format!("hybrid-region-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.0.0.mca");
        let _ = fs::remove_file(&path);
        let mut region = RegionFile::open(&path, true).unwrap().unwrap();
        let small = vec![7u8; 10_000];
        let big = vec![9u8; 2 * 1024 * 1024];
        region
            .write(ChunkPos::new(1, 2), Compression::None, &small)
            .unwrap();
        region
            .write(ChunkPos::new(3, 4), Compression::None, &big)
            .unwrap();
        region
            .write(ChunkPos::new(1, 2), Compression::Lz4, &small[..100])
            .unwrap();
        drop(region);
        let mut region = RegionFile::open(&path, false).unwrap().unwrap();
        assert_eq!(
            region.read(ChunkPos::new(1, 2)).unwrap(),
            Some((Compression::Lz4, small[..100].to_vec()))
        );
        assert_eq!(region.read(ChunkPos::new(3, 4)).unwrap().unwrap().1, big);
        assert_eq!(region.read(ChunkPos::new(5, 5)).unwrap(), None);
        fs::remove_dir_all(dir).unwrap();
    }

    /// With ordered writes the header on disk points to the new record only after the sync;
    /// until then the previous record stays readable from the file.
    #[test]
    fn ordered_writes_publish_the_header_after_the_sync() {
        let dir = std::env::temp_dir().join(format!("hybrid-region-o-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.0.0.mca");
        let _ = fs::remove_file(&path);
        let pos = ChunkPos::new(1, 2);
        let mut region = RegionFile::open(&path, true).unwrap().unwrap();
        region.write(pos, Compression::None, &[1; 100]).unwrap();
        region.sync().unwrap();
        region.order_writes();
        region.write(pos, Compression::None, &[2; 100]).unwrap();
        assert_eq!(region.read(pos).unwrap().unwrap().1, [2; 100]);
        let on_disk = |path: &Path| RegionFile::open(path, false).unwrap().unwrap().read(pos);
        assert_eq!(on_disk(&path).unwrap().unwrap().1, [1; 100]);
        region.sync().unwrap();
        assert_eq!(on_disk(&path).unwrap().unwrap().1, [2; 100]);
        drop(region);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Neighbouring records come in one read; read-ahead takes only those near a wanted one.
    #[test]
    fn neighbours_are_read_together() {
        let dir = std::env::temp_dir().join(format!("hybrid-region-n-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.0.0.mca");
        let _ = fs::remove_file(&path);
        let mut region = RegionFile::open(&path, true).unwrap().unwrap();
        for x in 0..8 {
            region
                .write(ChunkPos::new(x, 0), Compression::None, &vec![x as u8; 5000])
                .unwrap();
        }
        let mut out = Vec::new();
        let (reads, _) = region.read_many((0, 0), &[0, 1, 2], &[3, 5, 40], &mut out);
        assert_eq!(reads, 1);
        let mut slots: Vec<(usize, bool)> = out.iter().map(|r| (r.slot, r.ahead)).collect();
        slots.sort_unstable();
        // Slot 5 lies two sectors behind slot 3 (slot 4 between them is not wanted).
        assert_eq!(
            slots,
            [(0, false), (1, false), (2, false), (3, true), (5, true)]
        );
        for read in &out {
            let record = read.record.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(record.len(), 5001);
            assert_eq!(record[1], read.slot as u8);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    /// A file that ends inside its last sector (Vanilla pads it only on a clean close) reads
    /// all its records, also those read in one run with the last one.
    #[test]
    fn unpadded_last_sector_reads() {
        let dir = std::env::temp_dir().join(format!("hybrid-region-u-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.0.0.mca");
        let _ = fs::remove_file(&path);
        let mut region = RegionFile::open(&path, true).unwrap().unwrap();
        for x in 0..4 {
            region
                .write(ChunkPos::new(x, 0), Compression::None, &vec![x as u8; 5000])
                .unwrap();
        }
        drop(region);
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        let len = file.metadata().unwrap().len();
        file.set_len(len - (2 * SECTOR as u64 - 5005)).unwrap();
        drop(file);
        let region = RegionFile::open(&path, false).unwrap().unwrap();
        let mut out = Vec::new();
        region.read_many((0, 0), &[0, 1, 2, 3], &[], &mut out);
        assert_eq!(out.len(), 4);
        for read in &out {
            let record = read.record.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(record.len(), 5001);
            assert_eq!(record[1], read.slot as u8);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    /// A count of 255 can stand for a larger inline chunk in a Spigot world.
    fn extended_region(label: &str) -> (PathBuf, Vec<u8>) {
        let dir =
            std::env::temp_dir().join(format!("hybrid-region-{label}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.0.0.mca");
        let mut bytes = vec![0; HEADER_SECTORS * SECTOR];
        bytes[..4].copy_from_slice(&[0, 0, 2, 255]);
        let payload = vec![42; 256 * SECTOR - 5];
        bytes.extend_from_slice(&(payload.len() as u32 + 1).to_be_bytes());
        bytes.push(Compression::None.id());
        bytes.extend_from_slice(&payload);
        fs::write(&path, bytes).unwrap();
        (path, payload)
    }

    #[test]
    fn extended_inline_tail_survives_neighbour_write() {
        let (path, payload) = extended_region("extended");
        let mut region = RegionFile::open(&path, false).unwrap().unwrap();
        let neighbour = ChunkPos::new(1, 0);
        region.write(neighbour, Compression::None, &[7]).unwrap();
        region.sync().unwrap();
        drop(region);
        let bytes = fs::read(&path).unwrap();
        assert_eq!(bytes[(2 + 256) * SECTOR - 1], 42);
        let mut region = RegionFile::open(&path, false).unwrap().unwrap();
        let pos = ChunkPos::new(0, 0);
        assert_eq!(region.read(pos).unwrap().unwrap().1, payload);
        assert_eq!(region.read(neighbour).unwrap().unwrap().1, [7]);
        region.order_writes();
        region.write(pos, Compression::None, &[8]).unwrap();
        assert!(region.used[257]);
        region.sync().unwrap();
        assert!(!region.used[257]);
        assert_eq!(region.read(pos).unwrap().unwrap().1, [8]);
        drop(region);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn full_region_refuses_to_wrap_a_sector_offset() {
        let (path, _) = extended_region("full");
        let mut region = RegionFile::open(&path, false).unwrap().unwrap();
        region.used.resize(1 << 24, true);
        let neighbour = ChunkPos::new(1, 0);
        assert!(region.write(neighbour, Compression::None, &[7]).is_err());
        assert!(!region.contains(neighbour));
        drop(region);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn extended_inline_overlap_rejected_on_open() {
        let (path, _) = extended_region("overlap");
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        fs::write_all_at(&file, &[0, 1, 1, 1], 4).unwrap();
        drop(file);
        let result = RegionFile::open_read_only(&path);
        assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::InvalidData));
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn truncated_tail_is_not_zero_filled_in_a_batch() {
        let dir = std::env::temp_dir().join(format!("hybrid-region-tail-{}", std::process::id()));
        let folder = dir.join("region");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("r.0.0.mca");
        let _ = fs::remove_file(&path);
        let mut region = RegionFile::open(&path, true).unwrap().unwrap();
        for x in 0..2 {
            region
                .write(ChunkPos::new(x, 0), Compression::None, &[9; 4])
                .unwrap();
        }
        drop(region);
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        for remaining in [8, 4, 1] {
            file.set_len((3 * SECTOR + remaining) as u64).unwrap();
            let region = RegionFile::open_read_only(&path).unwrap().unwrap();
            let mut out = Vec::new();
            region.read_many((0, 0), &[0, 1], &[], &mut out);
            assert_eq!(
                out[0].record.as_ref().unwrap().as_ref().unwrap()[1..],
                [9; 4]
            );
            assert!(out[1].record.is_err(), "{remaining} bytes: {:?}", out[1]);
            assert!(
                fs::read_dir(dir.join("unreadable"))
                    .unwrap()
                    .any(|entry| { entry.unwrap().metadata().unwrap().len() == remaining as u64 })
            );
        }
        drop(file);
        fs::remove_dir_all(dir).unwrap();
    }
}
