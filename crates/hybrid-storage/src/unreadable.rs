//! Keeps records that cannot be decoded (#142). The chunk stays unloaded. Keep the original bytes for diagnosis:
//! `<dimension>/unreadable/<stream>.<x>.<z>.<content hash>.bin`, exactly as stored (Anvil: the
//! compression byte and the compressed NBT; own format: the zstd frame). Records the region
//! file itself cannot read (a bad length, a failed checksum) are kept the same way by the file,
//! as `.raw` with the bytes found on disk ([`keep_raw`]).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::ProtoChunk;
use hybrid_chunk::store::{ChunkCodec, Decoded, RecordMeta, TooOldRecord};

use crate::files;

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
}

impl<C: ChunkCodec> KeepUnreadable<C> {
    /// `inner` with unreadable records kept in `dir` (created when needed).
    pub fn new(inner: C, dir: PathBuf) -> Self {
        KeepUnreadable {
            inner,
            dir,
            blocked: None,
        }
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
        if let Err(e) = &result
            && TooOldRecord::of(e).is_none()
        {
            write_kept(&self.dir, stream, pos, bytes, "bin");
        }
        result
    }
}

impl<C: ChunkCodec> ChunkCodec for KeepUnreadable<C> {
    fn decode(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<ProtoChunk>> {
        self.keep("chunk", pos, bytes, || self.inner.decode(pos, meta, bytes))
    }

    fn encode(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.inner.encode(chunk)
    }

    fn decode_entities(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        bytes: &[u8],
    ) -> io::Result<Decoded<Vec<Arc<[u8]>>>> {
        self.keep("entities", pos, bytes, || {
            self.inner.decode_entities(pos, meta, bytes)
        })
    }

    fn encode_entities(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        self.inner.encode_entities(chunk)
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
}
