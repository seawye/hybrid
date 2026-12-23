//! Chunk compression of region files (Vanilla's `RegionFileVersion`): gzip, zlib (deflate),
//! none and LZ4 in lz4-java's `LZ4BlockOutputStream` format.
#![allow(
    clippy::cast_possible_truncation,
    reason = "fixed-width fields of a file format: each length, index or hash is bounded to its field (or cut to it on purpose)"
)]

use std::io::{self, Read, Write};

use hybrid_nbt::{Budget, read::Cursor};
use hybrid_platform::limits;

/// Up to this size (Vanilla's NBT file quota) a record is read without further checks. A larger
/// one is read only while the machine has the memory for it (SEC-26, [`large_fits`]).
pub const LARGE_RECORD: usize = 100 * 1024 * 1024;

/// Largest uncompressed record written and read. Vanilla has no limit of its own here; what
/// players store in one chunk or inventory has to be saved and loaded again.
pub const MAX_RECORD: usize = 1 << 30;

/// The uncompressed size as the index of the own format states it: a large record states
/// [`LARGE_RECORD`], so a server that only knows records up to that size refuses this record
/// instead of the whole region file. The frame itself states the exact size.
pub(crate) fn index_len(len: usize) -> u32 {
    len.min(LARGE_RECORD) as u32
}

/// Checks before `bytes` of a record above [`LARGE_RECORD`] are held in memory that the machine
/// has them, with as much again for what is built from them: a small file that inflates to a
/// huge record is an error, not the end of the process.
pub(crate) fn large_fits(bytes: usize) -> io::Result<()> {
    if bytes <= LARGE_RECORD {
        return Ok(());
    }
    let machine = limits::available_memory();
    let process = limits::memory_limit()
        .zip(limits::limited_memory())
        .map(|((limit, _), held)| limit.saturating_sub(held.own));
    let needed = (bytes as u64).saturating_mul(2);
    match machine.into_iter().chain(process).min() {
        Some(free) if free < needed => Err(io::Error::new(
            io::ErrorKind::OutOfMemory,
            format!(
                "a record of at least {} MiB needs {} MiB of free memory, only {} MiB are free; \
                 give the server more memory and start it again",
                bytes >> 20,
                needed >> 20,
                free >> 20
            ),
        )),
        _ => Ok(()),
    }
}

/// The reading budget of an uncompressed file NBT record. What a large one would take in memory
/// is worked out first, without building it.
pub(crate) fn record_budget(nbt: &[u8]) -> io::Result<Budget> {
    if nbt.len() > LARGE_RECORD {
        let mut budget = Budget::record(nbt.len());
        let mut cursor = Cursor::new(nbt, &mut budget);
        let walked = cursor.named_root().and_then(|()| {
            while let Some((ty, _)) = cursor.entry()? {
                cursor.skip(ty)?;
            }
            Ok(())
        });
        walked.map_err(|e| invalid(&format!("NBT: {e:?}")))?;
        // Vanilla's accounting states about twice what a value takes here.
        large_fits(usize::try_from(budget.usage() / 2).unwrap_or(usize::MAX))?;
    }
    Ok(Budget::record(nbt.len()))
}

/// A compression of chunk data, by its id in region files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    /// 1: gzip (read only in Vanilla).
    Gzip,
    /// 2: zlib, Vanilla's default (`deflate`).
    Deflate,
    /// 3: uncompressed.
    None,
    /// 4: LZ4 block stream.
    Lz4,
}

impl Compression {
    /// The id in region files.
    pub const fn id(self) -> u8 {
        match self {
            Self::Gzip => 1,
            Self::Deflate => 2,
            Self::None => 3,
            Self::Lz4 => 4,
        }
    }

    /// The compression of an id.
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            1 => Some(Self::Gzip),
            2 => Some(Self::Deflate),
            3 => Some(Self::None),
            4 => Some(Self::Lz4),
            _ => None,
        }
    }

    /// The compression named like `region-file-compression` in `server.properties`.
    pub fn by_name(name: &str) -> Option<Self> {
        match name {
            "deflate" => Some(Self::Deflate),
            "lz4" => Some(Self::Lz4),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    /// Decompresses `data`.
    pub fn decompress(self, data: &[u8]) -> io::Result<Vec<u8>> {
        match self {
            Self::None => {
                if data.len() > MAX_RECORD {
                    return Err(too_large());
                }
                large_fits(data.len())?;
                Ok(data.to_vec())
            }
            Self::Deflate => inflate(data),
            Self::Gzip => read_limited(flate2::read::GzDecoder::new(data), MAX_RECORD),
            Self::Lz4 => lz4_decompress(data),
        }
    }

    /// Compresses `data`; refuses more than [`MAX_RECORD`] bytes, which
    /// [`Compression::decompress`] would refuse to read back.
    pub fn compress(self, data: &[u8]) -> io::Result<Vec<u8>> {
        check_size(data)?;
        match self {
            Self::None => Ok(data.to_vec()),
            Self::Deflate => deflate(data),
            Self::Gzip => {
                let mut out = flate2::write::GzEncoder::new(
                    Vec::with_capacity(data.len() / 4),
                    flate2::Compression::default(),
                );
                out.write_all(data)?;
                out.finish()
            }
            Self::Lz4 => Ok(lz4_compress(data)),
        }
    }
}

thread_local! {
    /// This thread's zstd compression context and its level ([`zstd_compress`]).
    static ZSTD_PACK: std::cell::RefCell<Option<(i32, zstd::bulk::Compressor<'static>)>> =
        const { std::cell::RefCell::new(None) };
    /// This thread's zstd decompression context ([`zstd_decompress`]).
    static ZSTD_UNPACK: std::cell::RefCell<Option<zstd::bulk::Decompressor<'static>>> =
        const { std::cell::RefCell::new(None) };
    /// This thread's deflate compressor ([`deflate`]).
    static DEFLATE: std::cell::RefCell<Option<libdeflater::Compressor>> =
        const { std::cell::RefCell::new(None) };
    /// This thread's inflate state and scratch ([`inflate`]).
    static INFLATE: std::cell::RefCell<Option<(libdeflater::Decompressor, Vec<u8>)>> =
        const { std::cell::RefCell::new(None) };
}

/// Frees this thread's compression contexts and inflate scratch (a few MiB with a large
/// scratch); the next record makes them again. For idle points, when the server hands memory
/// back.
pub fn release_thread_contexts() {
    let _ = ZSTD_PACK.try_with(|c| c.try_borrow_mut().map(|mut c| *c = None));
    let _ = ZSTD_UNPACK.try_with(|c| c.try_borrow_mut().map(|mut c| *c = None));
    let _ = DEFLATE.try_with(|c| c.try_borrow_mut().map(|mut c| *c = None));
    let _ = INFLATE.try_with(|c| c.try_borrow_mut().map(|mut c| *c = None));
}

/// Refuses to store a record that the reading side would refuse: the server never writes
/// what it cannot read back, and the stored record stays the last good one.
fn check_size(data: &[u8]) -> io::Result<()> {
    if data.len() > MAX_RECORD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} bytes are more than the {MAX_RECORD} bytes a record may hold",
                data.len()
            ),
        ));
    }
    Ok(())
}

/// Compresses one record of the own format with zstd at `level` (no dictionary). Every
/// thread keeps its compression context, so a record costs no context setup. Refuses more
/// than [`MAX_RECORD`] bytes, like [`zstd_decompress`].
pub fn zstd_compress(data: &[u8], level: i32) -> io::Result<Vec<u8>> {
    check_size(data)?;
    ZSTD_PACK.with_borrow_mut(|context| {
        let compressor = match context {
            Some((current, compressor)) if *current == level => compressor,
            _ => {
                &mut context
                    .insert((level, zstd::bulk::Compressor::new(level)?))
                    .1
            }
        };
        compressor.compress(data)
    })
}

/// Decompresses one zstd record; its frame must state its size, at most
/// [`MAX_RECORD`].
pub fn zstd_decompress(data: &[u8]) -> io::Result<Vec<u8>> {
    let size = match zstd::zstd_safe::get_frame_content_size(data) {
        Ok(Some(size)) => usize::try_from(size).unwrap_or(usize::MAX),
        _ => return Err(invalid("zstd: no frame size")),
    };
    if size > MAX_RECORD {
        return Err(too_large());
    }
    large_fits(size)?;
    ZSTD_UNPACK.with_borrow_mut(|context| {
        let decompressor = if let Some(decoder) = context {
            decoder
        } else {
            let mut decoder = zstd::bulk::Decompressor::new()?;
            decoder.window_log_max(27)?;
            context.insert(decoder)
        };
        let out = decompressor.decompress(data, size)?;
        if out.len() != size {
            return Err(invalid("zstd: wrong frame size"));
        }
        Ok(out)
    })
}

fn too_large() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "decompressed chunk too large")
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// zlib's default level, which Vanilla writes with.
const DEFLATE_LEVEL: i32 = 6;

/// Deflates a whole record into a zlib stream with libdeflate (one call, no streaming state).
/// Every thread keeps its compressor, so a record costs no table setup.
fn deflate(data: &[u8]) -> io::Result<Vec<u8>> {
    DEFLATE.with_borrow_mut(|compressor| {
        let compressor = compressor.get_or_insert_with(|| {
            libdeflater::Compressor::new(
                libdeflater::CompressionLvl::new(DEFLATE_LEVEL).unwrap_or_default(),
            )
        });
        let mut out = vec![0; compressor.zlib_compress_bound(data.len())];
        let len = compressor
            .zlib_compress(data, &mut out)
            .map_err(|e| invalid(&format!("deflate: {e}")))?;
        out.truncate(len);
        Ok(out)
    })
}

/// Scratch kept per thread for inflating; larger buffers are freed after use.
const INFLATE_SCRATCH_KEEP: usize = 4 << 20;

/// Inflates zlib data in memory with libdeflate. Region files do not store the raw size, so
/// it inflates into a reused per-thread scratch buffer (doubled while too small) and copies the
/// result out at its exact size.
fn inflate(data: &[u8]) -> io::Result<Vec<u8>> {
    INFLATE.with_borrow_mut(|state| {
        let (decompressor, scratch) =
            state.get_or_insert_with(|| (libdeflater::Decompressor::new(), Vec::new()));
        let mut size = scratch
            .len()
            .max(data.len().saturating_mul(8).clamp(64 << 10, LARGE_RECORD));
        let result = loop {
            // Grown once, then reused: no zeroing per record.
            if scratch.len() < size {
                scratch.resize(size, 0);
            }
            match decompressor.zlib_decompress(data, scratch) {
                Ok(len) => break Ok(scratch.get(..len).unwrap_or_default().to_vec()),
                Err(libdeflater::DecompressionError::InsufficientSpace) => {
                    if size >= MAX_RECORD {
                        break Err(too_large());
                    }
                    size = size.saturating_mul(2).min(MAX_RECORD);
                    if let Err(e) = large_fits(size) {
                        break Err(e);
                    }
                }
                Err(libdeflater::DecompressionError::BadData) => {
                    break Err(invalid("deflate: bad or truncated chunk"));
                }
            }
        };
        if scratch.len() > INFLATE_SCRATCH_KEEP {
            *scratch = Vec::new();
        }
        result
    })
}

/// Unpacks a gzip file that may hold more than a record, as far as the memory suffices.
pub(crate) fn gunzip_any(data: &[u8]) -> io::Result<Vec<u8>> {
    read_limited(flate2::read::GzDecoder::new(data), usize::MAX / 4)
}

/// All of `reader`, at most `max` bytes.
fn read_limited(reader: impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut reader = reader;
    let mut out = Vec::new();
    let mut limit = LARGE_RECORD;
    loop {
        let room = (limit - out.len()) as u64 + 1;
        reader.by_ref().take(room).read_to_end(&mut out)?;
        if out.len() <= limit {
            return Ok(out);
        }
        if limit >= max {
            return Err(too_large());
        }
        limit = (limit * 2).min(max);
        large_fits(limit)?;
    }
}

const LZ4_MAGIC: &[u8; 8] = b"LZ4Block";
const LZ4_HEADER: usize = 8 + 1 + 4 + 4 + 4;
const LZ4_RAW: u8 = 0x10;
const LZ4_COMPRESSED: u8 = 0x20;
/// lz4-java's default block size (64 KiB): compression level 16 - 10.
const LZ4_LEVEL: u8 = 6;
const LZ4_BLOCK: usize = 1 << (10 + LZ4_LEVEL as usize);
const LZ4_SEED: u32 = 0x9747_b28c;

fn lz4_checksum(data: &[u8]) -> u32 {
    xxhash32(data, LZ4_SEED) & 0x0fff_ffff
}

fn lz4_compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2 + LZ4_HEADER * 2);
    let write_header =
        |out: &mut Vec<u8>, method: u8, compressed: usize, raw: usize, check: u32| {
            out.extend_from_slice(LZ4_MAGIC);
            out.push(method | LZ4_LEVEL);
            out.extend_from_slice(&(compressed as u32).to_le_bytes());
            out.extend_from_slice(&(raw as u32).to_le_bytes());
            out.extend_from_slice(&check.to_le_bytes());
        };
    for block in data.chunks(LZ4_BLOCK) {
        let check = lz4_checksum(block);
        let compressed = lz4_flex::block::compress(block);
        if compressed.len() < block.len() {
            write_header(
                &mut out,
                LZ4_COMPRESSED,
                compressed.len(),
                block.len(),
                check,
            );
            out.extend_from_slice(&compressed);
        } else {
            write_header(&mut out, LZ4_RAW, block.len(), block.len(), check);
            out.extend_from_slice(block);
        }
    }
    write_header(&mut out, LZ4_RAW, 0, 0, 0);
    out
}

fn lz4_decompress(mut data: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut limit = LARGE_RECORD;
    loop {
        let Some((header, rest)) = data.split_first_chunk::<LZ4_HEADER>() else {
            return Err(invalid("truncated LZ4 block header"));
        };
        if &header[..8] != LZ4_MAGIC {
            return Err(invalid("bad LZ4 block magic"));
        }
        let token = header[8];
        let int = |at: usize| {
            u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        let (compressed, raw, check) = (int(9) as usize, int(13) as usize, int(17));
        let block_size = 1usize << (10 + (token & 15));
        if raw > block_size || compressed > rest.len() {
            return Err(invalid("bad LZ4 block lengths"));
        }
        if raw == 0 && compressed == 0 {
            return Ok(out);
        }
        if out.len() + raw > limit {
            if limit >= MAX_RECORD {
                return Err(too_large());
            }
            limit = (limit * 2).min(MAX_RECORD);
            large_fits(limit)?;
        }
        let (block, rest) = rest.split_at(compressed);
        let start = out.len();
        match token & 0xf0 {
            LZ4_RAW if compressed == raw => out.extend_from_slice(block),
            LZ4_COMPRESSED => {
                out.resize(start + raw, 0);
                let written = lz4_flex::block::decompress_into(block, &mut out[start..])
                    .map_err(|e| invalid(&format!("LZ4: {e}")))?;
                if written != raw {
                    return Err(invalid("LZ4 block length mismatch"));
                }
            }
            _ => return Err(invalid("bad LZ4 block method")),
        }
        if lz4_checksum(&out[start..]) != check {
            return Err(invalid("LZ4 block checksum mismatch"));
        }
        data = rest;
    }
}

/// XXH32.
fn xxhash32(data: &[u8], seed: u32) -> u32 {
    const P1: u32 = 0x9e37_79b1;
    const P2: u32 = 0x85eb_ca77;
    const P3: u32 = 0xc2b2_ae3d;
    const P4: u32 = 0x27d4_eb2f;
    const P5: u32 = 0x1656_67b1;
    let round = |acc: u32, lane: u32| {
        acc.wrapping_add(lane.wrapping_mul(P2))
            .rotate_left(13)
            .wrapping_mul(P1)
    };
    let word = |bytes: &[u8]| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let mut rest = data;
    let mut hash = if data.len() >= 16 {
        let mut v = [
            seed.wrapping_add(P1).wrapping_add(P2),
            seed.wrapping_add(P2),
            seed,
            seed.wrapping_sub(P1),
        ];
        while rest.len() >= 16 {
            for (i, lane) in v.iter_mut().enumerate() {
                *lane = round(*lane, word(&rest[i * 4..]));
            }
            rest = &rest[16..];
        }
        v[0].rotate_left(1)
            .wrapping_add(v[1].rotate_left(7))
            .wrapping_add(v[2].rotate_left(12))
            .wrapping_add(v[3].rotate_left(18))
    } else {
        seed.wrapping_add(P5)
    };
    hash = hash.wrapping_add(data.len() as u32);
    while rest.len() >= 4 {
        hash = hash
            .wrapping_add(word(rest).wrapping_mul(P3))
            .rotate_left(17)
            .wrapping_mul(P4);
        rest = &rest[4..];
    }
    for &byte in rest {
        hash = hash
            .wrapping_add(u32::from(byte).wrapping_mul(P5))
            .rotate_left(11)
            .wrapping_mul(P1);
    }
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(P2);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(P3);
    hash ^ (hash >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xxhash_vectors() {
        assert_eq!(xxhash32(b"", 0), 0x02cc_5d05);
        assert_eq!(xxhash32(b"abc", 0), 0x32d1_53ff);
        assert_eq!(
            xxhash32(b"Nobody inspects the spammish repetition", 0),
            0xe229_3b2f
        );
    }

    /// Records above Vanilla's file quota are written and read back in every format; an index
    /// states them at the quota.
    #[test]
    fn large_records_read_back() {
        let mut data = vec![0u8; LARGE_RECORD + 5];
        for (i, byte) in data.iter_mut().enumerate().step_by(4096) {
            *byte = i as u8 ^ (i >> 12) as u8;
        }
        for kind in [
            Compression::Gzip,
            Compression::Deflate,
            Compression::None,
            Compression::Lz4,
        ] {
            let packed = kind.compress(&data).unwrap();
            assert!(kind.decompress(&packed).unwrap() == data, "{kind:?}");
        }
        let packed = zstd_compress(&data, 3).unwrap();
        assert!(zstd_decompress(&packed).unwrap() == data, "zstd");
        assert_eq!(index_len(data.len()) as usize, LARGE_RECORD);
        assert_eq!(index_len(7), 7);
    }

    /// What inflates to more than the machine has is an error before it is held.
    #[test]
    fn a_record_the_memory_does_not_hold_is_refused() {
        let error = large_fits(usize::MAX / 4).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
        assert!(large_fits(LARGE_RECORD).is_ok());
    }

    #[test]
    fn round_trips() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        for kind in [
            Compression::Gzip,
            Compression::Deflate,
            Compression::None,
            Compression::Lz4,
        ] {
            let packed = kind.compress(&data).unwrap();
            assert_eq!(kind.decompress(&packed).unwrap(), data, "{kind:?}");
        }
    }
}
