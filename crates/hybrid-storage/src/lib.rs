//! Persistence providers: Anvil region files (deflate, LZ4, none), chunk NBT, player data,
//! `level.dat` and the import of older and Spigot world layouts.
//!
//! - [`service`] is the storage service (#47): the built-in `chunk-storage` slot
//!   ([`RegionStore`]) on the disk IO threads ([`IoPool`]), for both world formats.
//! - [`format`] knows the world formats (#25): Anvil and the own format, the default for new
//!   worlds ([`vwr`] files, [`OwnCodec`]); it detects them and converts, exports and upgrades
//!   worlds; [`upgrade`] maps the ids of records written by older Minecraft versions.
//! - [`AnvilCodec`] turns chunks into Anvil records and back on the compute pool.
//! - [`blocking`] waits for store results on the calling thread (tools, tests, import).
//! - [`player_data`] reads and writes `players/data/<uuid>.dat`.
//! - [`datafix`] (the crate `hybrid-datafix`) upgrades chunks, entity chunks and player data
//!   of older Minecraft versions (since 1.20) when they load, like Vanilla's data fixers.
//! - [`level_dat`] reads and writes `level.dat`, [`saved_data`] the files below `data/`.
//! - [`writer`] writes small files in the background, [`files`] makes every write atomic;
//!   [`new_world`] creates a world without waiting for the disk.
//! - [`health`] tells when writes fail (a full disk or quota) and when they work again.
//! - [`backup`] archives a running world; [`trim`] removes barely visited chunks with an undo
//!   store.
//! - [`world_fix`] upgrades the files of worlds saved before 26.1 (and the nether and end
//!   folders of Spigot and Paper before 26.1) like Vanilla's file fixer.
//! - [`layout`] places dimensions in Vanilla's or Spigot's folder layout.
//!
//! Stored files are untrusted input: decompression and NBT reads run under the file budgets
//! (SEC-26), and errors are reported per chunk instead of panicking.

#![forbid(unsafe_code)]

pub mod backup;
pub mod blocking;
pub mod chunk_nbt;
pub mod compression;
pub mod entities;
pub mod files;
pub mod format;
pub mod health;
pub mod journal;
pub mod layout;
pub mod level_dat;
pub mod new_world;
pub mod old_world;
pub mod own_codec;
pub mod player_data;
pub mod region;
pub mod saved_data;
pub mod service;
mod set_aside;
pub mod trim;
pub mod unreadable;
pub mod upgrade;
pub mod vwr;

pub use hybrid_datafix as datafix;

#[cfg(test)]
mod datafix_tests;
pub mod world_fix;
pub mod writer;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{ChunkCodec, Decoded, RecordMeta, WorldInfo};
use hybrid_chunk::{ChunkStatus, ProtoChunk};
use hybrid_data::version::DATA_VERSION;

pub use crate::chunk_nbt::Codec;
pub use crate::compression::Compression;
pub use crate::format::WorldFormat;
pub use crate::health::{StorageEvent, StorageHealth};
pub use crate::layout::WorldLayout;
pub use crate::own_codec::OwnCodec;
pub use crate::saved_data::{read_saved_data, saved_data_path, write_saved_data};
pub use crate::service::{IoPool, RegionStore, RegionStoreProvider, StoreSettings, StoreStats};
pub use crate::unreadable::KeepUnreadable;

/// The folder of a dimension inside a world folder (26.x layout):
/// `dimensions/<namespace>/<path>`. A key that is no valid dimension key
/// ([`valid_dimension_key`]) never becomes a path: it is kept hex-encoded in
/// `dimensions/invalid/`.
pub fn dimension_dir(world_dir: &Path, dimension: &str) -> PathBuf {
    let dimensions = world_dir.join("dimensions");
    if !valid_dimension_key(dimension) {
        return dimensions.join("invalid").join(hex_key(dimension));
    }
    let (namespace, path) = hybrid_data::registry::split_identifier(dimension);
    dimensions.join(namespace).join(path)
}

/// Whether a dimension key (`namespace:path`, or a path in `minecraft`) is a resource
/// identifier whose folder stays below the world folder: namespace `[a-z0-9_.-]+`, path
/// `[a-z0-9_.-/]+` of non-empty segments that are not `.` or `..`.
pub fn valid_dimension_key(key: &str) -> bool {
    let (namespace, path) = hybrid_data::registry::split_identifier(key);
    let part = |s: &str, slash: bool| {
        !s.is_empty()
            && s.bytes().all(|b| {
                matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-') || (slash && b == b'/')
            })
    };
    part(namespace, false)
        && namespace != "."
        && namespace != ".."
        && part(path, true)
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// A key as lower-case hex, a name that is safe as one path segment.
pub(crate) fn hex_key(key: &str) -> String {
    use std::fmt::Write as _;
    key.bytes()
        .fold(String::with_capacity(key.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// The Anvil chunk codec: a record is the compression id followed by the compressed chunk NBT,
/// exactly what a region file keeps after the length.
#[derive(Debug)]
pub struct AnvilCodec {
    codec: Codec,
    compression: Compression,
}

impl AnvilCodec {
    /// The codec of a world; chunks are written with `compression`.
    pub fn new(world: &WorldInfo, compression: Compression) -> Self {
        AnvilCodec {
            codec: Codec::new(world),
            compression,
        }
    }

    /// The chunk NBT codec.
    pub fn nbt(&self) -> &Codec {
        &self.codec
    }
}

/// The root compound of uncompressed named NBT.
pub(crate) fn read_root(pos: ChunkPos, nbt: &[u8]) -> io::Result<hybrid_nbt::Compound> {
    hybrid_nbt::read::read_named(&mut &nbt[..], &mut compression::record_budget(nbt)?)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("chunk {pos:?}: {e:?}")))
}

impl AnvilCodec {
    /// The NBT of a record: a compression id byte, then the compressed NBT.
    fn read_nbt(pos: ChunkPos, record: &[u8]) -> io::Result<Vec<u8>> {
        let Some((&id, data)) = record.split_first() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("chunk {pos:?}: empty record"),
            ));
        };
        let compression = Compression::from_id(id).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("chunk {pos:?}: unknown compression {id}"),
            )
        })?;
        compression.decompress(data)
    }

    /// The root compound of a record.
    fn read_root(pos: ChunkPos, record: &[u8]) -> io::Result<hybrid_nbt::Compound> {
        read_root(pos, &Self::read_nbt(pos, record)?)
    }

    /// A record of a root compound and its metadata.
    fn write_root(
        &self,
        root: &hybrid_nbt::Compound,
        status: u8,
    ) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let mut bytes = Vec::with_capacity(16 * 1024);
        hybrid_nbt::write::write_named("", root, &mut bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
        let data = self.compression.compress(&bytes)?;
        let mut record = Vec::with_capacity(data.len() + 1);
        record.push(self.compression.id());
        record.extend_from_slice(&data);
        let meta = RecordMeta {
            data_version: DATA_VERSION as u32,
            raw_len: compression::index_len(bytes.len()),
            checksum: 0,
            status,
            flags: 0,
        };
        Ok((meta, Arc::from(record)))
    }
}

impl ChunkCodec for AnvilCodec {
    fn decode(
        &self,
        pos: ChunkPos,
        _: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<ProtoChunk>> {
        self.codec.read_bytes(pos, &Self::read_nbt(pos, record)?)
    }

    fn stored_status(
        &self,
        pos: ChunkPos,
        _: &RecordMeta,
        record: &[u8],
    ) -> io::Result<ChunkStatus> {
        let nbt = Self::read_nbt(pos, record)?;
        if let Some(status) = chunk_nbt::stored_status(&nbt) {
            return Ok(status);
        }
        self.codec
            .read_bytes(pos, &nbt)
            .map(|chunk| chunk.stored_status())
    }

    fn encode(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let root = self.codec.write(chunk)?;
        self.write_root(&root, chunk.status as u8)
    }

    fn decode_entities(
        &self,
        pos: ChunkPos,
        _: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<Vec<Arc<[u8]>>>> {
        let root = Self::read_root(pos, record)?;
        chunk_nbt::read_entities(pos, &root)
    }

    fn encode_entities(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let root = chunk_nbt::write_entities(chunk.pos, &chunk.entities)?;
        self.write_root(&root, RecordMeta::STATUS_UNKNOWN)
    }

    fn decode_poi(
        &self,
        pos: ChunkPos,
        _: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<Option<Arc<[u8]>>>> {
        let root = Self::read_root(pos, record)?;
        chunk_nbt::read_poi(pos, root).map(|poi| poi.map(Some))
    }

    fn encode_poi(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let root = chunk_nbt::write_poi(chunk.pos, chunk.poi.as_deref().unwrap_or_default())?;
        self.write_root(&root, RecordMeta::STATUS_UNKNOWN)
    }

    fn chunks_per_job(&self) -> usize {
        // Jobs of about 1 ms: deflate takes ~0.5 ms per chunk, LZ4 and none far less.
        match self.compression {
            Compression::Deflate => 2,
            _ => 8,
        }
    }
}
