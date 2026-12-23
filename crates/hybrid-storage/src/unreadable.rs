//! Keeps records that cannot be decoded (#142). The chunk stays unloaded. Keep the original bytes for diagnosis:
//! `<dimension>/unreadable/<stream>.<x>.<z>.<content hash>.bin`, exactly as stored (Anvil: the
//! compression byte and the compressed NBT; own format: the zstd frame). Records the region
//! file itself cannot read (a bad length, a failed checksum) are kept the same way by the file,
//! as `.raw` with the bytes found on disk ([`keep_raw`]).

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::store::{ChunkCodec, Decoded, RecordMeta, TooOldRecord};
use hybrid_chunk::{ChunkStatus, ProtoChunk};
use hybrid_data::registry::BLOCK_ENTITY_TYPE;
use hybrid_nbt::{Budget, Compound, List, Tag};

use crate::files;
use crate::set_aside::{self, MAX_VALUES, SetAside};

/// Copies the bytes of a record that the region file in `folder` (`<dimension>/region`,
/// `entities` or `poi`) cannot read into `<dimension>/unreadable/`, for diagnosis.
pub fn keep_raw(folder: &Path, pos: ChunkPos, bytes: &[u8]) {
    let stream = match folder.file_name().and_then(|n| n.to_str()) {
        Some("region") | None => "chunk",
        Some(name) => name,
    };
    let dir = folder.parent().unwrap_or(folder).join("unreadable");
    write_kept(&dir, stream, pos, bytes, "raw");
}

/// Keeps one copy per record content: the same unreadable record read again (each time the
/// chunk loads) is not copied again.
fn write_kept(dir: &Path, stream: &str, pos: ChunkPos, bytes: &[u8], extension: &str) {
    let hash = twox_hash::XxHash3_64::oneshot(bytes);
    let path = dir.join(format!(
        "{stream}.{}.{}.{hash:016x}.{extension}",
        pos.x, pos.z
    ));
    if path.exists() {
        return;
    }
    match files::write_atomic(&path, bytes, false) {
        Ok(()) => log::warn!(
            "Kept the unreadable {stream} record of chunk {}, {} in {}",
            pos.x,
            pos.z,
            path.display()
        ),
        Err(e) => log::error!(
            "Couldn't keep the unreadable {stream} record of chunk {}, {} in {}: {e}",
            pos.x,
            pos.z,
            path.display()
        ),
    }
}

/// A codec that copies every record it cannot decode into `dir` before it returns the error.
#[derive(Debug)]
pub struct KeepUnreadable<C> {
    inner: C,
    blocked: Option<Arc<crate::service::Blocked>>,
    dir: PathBuf,
    /// Most block entities or entities of a chunk a record holds together; the largest above
    /// it, and those that cannot be encoded, go to `aside`.
    limit: usize,
    aside: SetAside,
}

impl<C: ChunkCodec> KeepUnreadable<C> {
    /// `inner` with unreadable records kept in `dir` (created when needed).
    pub fn new(inner: C, dir: PathBuf) -> Self {
        KeepUnreadable {
            inner,
            aside: SetAside::new(set_aside::folder(dir.parent().unwrap_or(&dir))),
            dir,
            blocked: None,
            limit: MAX_VALUES,
        }
    }

    /// Lowers the size above which the largest values are set aside, for tests.
    #[doc(hidden)]
    #[must_use]
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// Encodes `chunk`; if that fails or its values are too large, with marks in place of those
    /// that do not fit or cannot be encoded, once each is kept in its own file. `values`: the
    /// lengths of the values this record holds; `only` leaves out all but the given ones; `keep`
    /// writes one to its file and puts its mark into the chunk.
    fn encode_or_split(
        &self,
        chunk: &ProtoChunk,
        values: &[usize],
        encode: impl Fn(&ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)>,
        only: impl Fn(&mut ProtoChunk, &dyn Fn(usize) -> bool),
        keep: impl Fn(&mut ProtoChunk, usize) -> io::Result<()>,
    ) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let encode = |chunk: &ProtoChunk| {
            catch_unwind(AssertUnwindSafe(|| encode(chunk))).unwrap_or_else(|_| {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "the record cannot be encoded",
                ))
            })
        };
        let some = |wanted: &dyn Fn(usize) -> bool| {
            let mut part = chunk.clone();
            only(&mut part, wanted);
            encode(&part)
        };
        let mut out = set_aside::largest_over(values, self.limit);
        if out.is_empty() {
            let error = match encode(chunk) {
                Ok(record) => return Ok(record),
                Err(e) => e,
            };
            // The rest of the chunk cannot be encoded either: no value is to blame.
            if some(&|_| false).is_err() {
                return Err(error);
            }
            out = (0..values.len())
                .filter(|&i| some(&|other| other == i).is_err())
                .collect();
        }
        let mut marked = chunk.clone();
        for &i in &out {
            keep(&mut marked, i)?;
        }
        encode(&marked)
    }

    /// Puts the contents of the block entities that were set aside back.
    fn restore_blocks(&self, chunk: &mut ProtoChunk) -> io::Result<()> {
        if !self.aside.used() {
            return Ok(());
        }
        for e in &mut chunk.block_entities {
            let Some((hash, version)) = set_aside::mark_in(&e.nbt) else {
                continue;
            };
            let (x, y, z) = (e.pos.x, e.pos.y, e.pos.z);
            e.nbt = match self.aside.read(&block_name(x, y, z), hash)? {
                Some(nbt) => upgraded(nbt, version, "block_entities")?,
                None => without_mark(&e.nbt)?,
            };
        }
        Ok(())
    }

    /// Puts the entities that were set aside back. One whose file is missing stays marked.
    fn restore_entities(&self, entities: &mut [Arc<[u8]>]) -> io::Result<()> {
        if !self.aside.used() {
            return Ok(());
        }
        for nbt in entities {
            if let Some((hash, version)) = set_aside::mark_in(nbt)
                && let Some(entity) = self.aside.read(&entity_file(nbt, hash), hash)?
            {
                *nbt = upgraded(entity, version, "Entities")?;
            }
        }
        Ok(())
    }

    pub(crate) fn guard(mut self, blocked: Arc<crate::service::Blocked>) -> Self {
        self.blocked = Some(blocked);
        self
    }

    /// Runs `decode`; a panic in it is an error too, so its record is kept as well.
    fn keep<T>(
        &self,
        stream: &str,
        pos: ChunkPos,
        bytes: &[u8],
        decode: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(decode)).unwrap_or_else(|_| {
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("chunk {pos:?}: the {stream} record cannot be decoded"),
                ))
            });
        if let Err(e) = &result
            && let Some(blocked) = &self.blocked
        {
            blocked.chunk(pos, e);
        }
        // A record too old to upgrade stays where it is: its chunk is never saved over it.
        // A lack of memory says nothing about the record.
        if let Err(e) = &result
            && TooOldRecord::of(e).is_none()
            && e.kind() != io::ErrorKind::OutOfMemory
        {
            write_kept(&self.dir, stream, pos, bytes, "bin");
        }
        result
    }
}

/// The file name of the content of a block that was set aside.
fn block_name(x: i32, y: i32, z: i32) -> String {
    format!("block.{x}.{y}.{z}")
}

/// The file name of an entity that was set aside, from it or its mark.
fn entity_file(nbt: &[u8], hash: u64) -> String {
    let name = set_aside::entity_name(nbt).unwrap_or_else(|| format!("{hash:016x}"));
    format!("entity.{name}")
}

fn invalid(e: impl std::fmt::Debug) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("set aside: {e:?}"))
}

/// The compound `nbt` in network form.
fn parse(nbt: &[u8]) -> io::Result<Compound> {
    let mut budget = Budget::record(nbt.len());
    match hybrid_nbt::read::read_network(&mut &nbt[..], &mut budget).map_err(invalid)? {
        Some(Tag::Compound(value)) => Ok(value),
        _ => Err(invalid("no compound")),
    }
}

fn network(value: &Compound) -> io::Result<Arc<[u8]>> {
    let mut out = Vec::new();
    hybrid_nbt::write::write_stored_compound(value, &mut out).map_err(invalid)?;
    Ok(out.into())
}

/// A block entity without its mark: as it is without the content.
fn without_mark(nbt: &[u8]) -> io::Result<Arc<[u8]>> {
    let mut value = parse(nbt)?;
    value.remove(set_aside::MARK);
    network(&value)
}

/// The value `nbt` written with data `version`, upgraded like the `list` of a chunk's record it
/// belongs to.
fn upgraded(nbt: Vec<u8>, version: i64, list: &str) -> io::Result<Arc<[u8]>> {
    if !crate::datafix::is_old(version) {
        return Ok(nbt.into());
    }
    let mut root = Compound::new()
        .with("DataVersion", version)
        .with(list, List(vec![Tag::Compound(parse(&nbt)?)]));
    if list == "Entities" {
        crate::datafix::upgrade_entity_chunk(&mut root);
    } else {
        crate::datafix::upgrade_chunk(&mut root, hybrid_data::names::dimension::OVERWORLD);
    }
    match root.get(list) {
        Some(Tag::List(List(values))) => match values.first().and_then(Tag::as_compound) {
            Some(value) => network(value),
            None => Err(invalid("gone after its upgrade")),
        },
        _ => Err(invalid("gone after its upgrade")),
    }
}

impl<C: ChunkCodec> ChunkCodec for KeepUnreadable<C> {
    fn decode(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<ProtoChunk>> {
        self.keep("chunk", pos, bytes, || {
            let mut chunk = self.inner.decode(pos, meta, bytes)?;
            self.restore_blocks(&mut chunk.value)?;
            Ok(chunk)
        })
    }

    fn stored_status(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<ChunkStatus> {
        // Not kept aside: only a load does that.
        self.inner.stored_status(pos, meta, bytes)
    }

    fn encode(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let sizes: Vec<usize> = chunk.block_entities.iter().map(|e| e.nbt.len()).collect();
        self.encode_or_split(
            chunk,
            &sizes,
            |chunk| self.inner.encode(chunk),
            |part, wanted| {
                let mut i = 0..;
                part.block_entities.retain(|_| i.next().is_some_and(wanted));
            },
            |marked, i| {
                let Some(e) = marked.block_entities.get_mut(i) else {
                    return Ok(());
                };
                let (x, y, z) = (e.pos.x, e.pos.y, e.pos.z);
                let what = format!("The content of the block at {x} {y} {z}");
                let hash = self.aside.write(&block_name(x, y, z), &what, &e.nbt)?;
                let mut mark = Compound::new()
                    .with("x", x)
                    .with("y", y)
                    .with("z", z)
                    .with(set_aside::MARK, set_aside::mark(hash));
                if let Some(id) = e.kind.and_then(|k| BLOCK_ENTITY_TYPE.name(k)) {
                    mark.insert("id", id);
                }
                e.nbt = network(&mark)?;
                Ok(())
            },
        )
    }

    fn decode_entities(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<Vec<Arc<[u8]>>>> {
        self.keep("entities", pos, bytes, || {
            let mut entities = self.inner.decode_entities(pos, meta, bytes)?;
            self.restore_entities(&mut entities.value)?;
            Ok(entities)
        })
    }

    fn encode_entities(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let sizes: Vec<usize> = chunk.entities.iter().map(|e| e.len()).collect();
        self.encode_or_split(
            chunk,
            &sizes,
            |chunk| self.inner.encode_entities(chunk),
            |part, wanted| {
                let mut i = 0..;
                part.entities.retain(|_| i.next().is_some_and(wanted));
            },
            |marked, i| {
                let ChunkPos { x, z } = marked.pos;
                let Some(nbt) = marked.entities.get_mut(i) else {
                    return Ok(());
                };
                let uuid = set_aside::entity_uuid(nbt);
                let name = entity_file(nbt, twox_hash::XxHash3_64::oneshot(nbt));
                let what = format!("The {name} in chunk {x}, {z}");
                let hash = self.aside.write(&name, &what, nbt)?;
                let mut mark = Compound::new()
                    .with("id", set_aside::MARK)
                    .with(set_aside::MARK, set_aside::mark(hash));
                if let Some(uuid) = uuid {
                    mark.insert("UUID", Tag::uuid(uuid));
                }
                *nbt = network(&mark)?;
                Ok(())
            },
        )
    }

    fn decode_poi(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<Option<Arc<[u8]>>>> {
        self.keep("poi", pos, bytes, || {
            self.inner.decode_poi(pos, meta, bytes)
        })
    }

    fn encode_poi(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.inner.encode_poi(chunk)
    }

    fn chunks_per_job(&self) -> usize {
        self.inner.chunks_per_job()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk_nbt::tests::{codec, golden};
    use crate::own_codec::{DEFAULT_LEVEL, OwnCodec};

    /// A record that does not decode is copied aside unchanged, once; the error is passed on.
    #[test]
    fn unreadable_records_are_kept() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let dir = std::env::temp_dir().join(format!("hybrid-unreadable-{}", std::process::id()));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        let keeping = KeepUnreadable::new(OwnCodec::new(anvil.info(), DEFAULT_LEVEL), dir.clone());
        let pos = ChunkPos::new(-8, -15);
        let bytes = b"not a zstd frame";
        // Asking for its status only leaves it alone.
        let status = keeping.stored_status(pos, &RecordMeta::default(), bytes);
        assert!(status.is_err());
        assert!(!dir.exists());
        assert!(keeping.decode(pos, &RecordMeta::default(), bytes).is_err());
        // Read again (the chunk loads again): no second copy.
        assert!(keeping.decode(pos, &RecordMeta::default(), bytes).is_err());
        let kept: Vec<_> = hybrid_platform::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(kept.len(), 1);
        let name = kept[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("chunk.-8.-15.") && name.ends_with(".bin"),
            "{name}"
        );
        assert_eq!(hybrid_platform::fs::read(&kept[0]).unwrap(), bytes);
        hybrid_platform::fs::remove_dir_all(dir).unwrap();
    }

    /// What does not fit into a chunk's record goes to a file of its own, the rest is saved.
    #[test]
    fn the_largest_values_are_set_aside() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let dimension = std::env::temp_dir().join(format!("hybrid-aside-{}", std::process::id()));
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        let anvil = crate::AnvilCodec::new(anvil.info(), crate::Compression::Deflate);
        let (pos, bytes, _) = &chunks[0];
        let mut chunk = anvil.nbt().read_bytes(*pos, bytes).unwrap().value;
        let value = |uuid: i32, size: usize| -> Arc<[u8]> {
            let nbt = hybrid_nbt::Compound::new()
                .with("id", "minecraft:chest")
                .with("UUID", vec![0, 0, 0, uuid])
                .with("x", pos.x * 16 + uuid)
                .with("y", 70)
                .with("z", pos.z * 16)
                .with("data", hybrid_nbt::Tag::ByteArray(vec![1; size]));
            let mut out = Vec::new();
            hybrid_nbt::write::write_stored_compound(&nbt, &mut out).unwrap();
            out.into()
        };
        let at = |i: i32| hybrid_base::BlockPos::new(pos.x * 16 + i, 70, pos.z * 16);
        chunk.block_entities = [100, 9000, 200]
            .iter()
            .zip(0..)
            .map(|(&size, i)| hybrid_chunk::slots::BlockEntityData {
                pos: at(i),
                kind: None,
                nbt: value(i, size),
            })
            .collect();
        chunk.entities = vec![value(1, 100), value(2, 9000)];
        let codecs: [Box<dyn ChunkCodec>; 2] = [
            Box::new(KeepUnreadable::new(anvil, dimension.join("unreadable")).with_limit(5000)),
            Box::new(KeepUnreadable::new(own, dimension.join("unreadable")).with_limit(5000)),
        ];
        for codec in codecs {
            let _ = std::fs::remove_dir_all(&dimension);
            let (meta, record) = codec.encode(&chunk).unwrap();
            let read = codec.decode(*pos, &meta, &record).unwrap().value;
            // The codec may add its own keys behind the others.
            assert_eq!(read.block_entities.len(), 3);
            for (read, kept) in read.block_entities.iter().zip(&chunk.block_entities) {
                assert_eq!(read.pos, kept.pos);
                assert!(read.nbt.starts_with(&kept.nbt[..kept.nbt.len() - 1]));
            }
            let (entity_meta, entities) = codec.encode_entities(&chunk).unwrap();
            let read = codec
                .decode_entities(*pos, &entity_meta, &entities)
                .unwrap()
                .value;
            assert_eq!(read, chunk.entities);
            let aside = dimension.join("set-aside");
            let hybrid_base::BlockPos { x, y, z } = at(1);
            for name in [
                format!("block.{x}.{y}.{z}.nbt"),
                "entity.00000000-0000-0000-0000-000000000002.nbt".to_owned(),
            ] {
                let kept = files::read_gzip_nbt(&aside.join(&name)).unwrap().unwrap();
                assert!(
                    matches!(kept.get("data"), Some(hybrid_nbt::Tag::ByteArray(b)) if b.len() == 9000),
                    "{name}"
                );
            }
            assert_eq!(std::fs::read_dir(&aside).unwrap().count(), 2);
            // Other content of the same name is not this record's: nothing appears twice.
            let mut other = chunk.clone();
            other.block_entities[1].nbt = value(1, 8000);
            codec.encode(&other).unwrap();
            let again = codec.decode(*pos, &meta, &record).unwrap().value;
            assert!(again.block_entities[1].nbt.len() > 9000);
            other.block_entities[1].nbt = value(1, 7000);
            codec.encode(&other).unwrap();
            let gone = codec.decode(*pos, &meta, &record).unwrap().value;
            assert!(set_aside::mark_in(&gone.block_entities[1].nbt).is_none());
            assert!(gone.block_entities[1].nbt.len() < 100);
        }
        std::fs::remove_dir_all(&dimension).unwrap();
    }
}
