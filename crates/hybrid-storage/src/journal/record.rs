//! Append payloads while the group is open. Only the last version of each key enters
//! the index. Its digest covers keys, lengths, checksums and offsets, including deletes.
use super::{
    Arc, ChunkPos, File, FxHashMap, Path, PathBuf, RecordMeta, Stream, WorldFormat, files, fs, io,
};
use sha2::{Digest, Sha256};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Component;

const MAGIC: &[u8; 8] = b"SSWAL\0\0\x01";
const FOOTER: u64 = 48;

pub(super) fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or unsupported world recovery journal",
    )
}

#[derive(Clone, Debug)]
pub(super) struct Blob {
    pub file: Arc<File>,
    pub offset: u64,
    pub len: u32,
    pub hash: [u8; 32],
    pub meta: RecordMeta,
}

impl Blob {
    /// Whether both are the same version of a record, also as copies in different logs.
    pub fn same(&self, other: &Self) -> bool {
        self.len == other.len && self.hash == other.hash && self.meta == other.meta
    }

    pub fn read(&self) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; self.len as usize];
        fs::read_exact_at(&self.file, &mut bytes, self.offset)?;
        if <[u8; 32]>::from(Sha256::digest(&bytes)) != self.hash {
            return Err(invalid());
        }
        Ok(bytes)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) enum Key {
    Player(u128),
    Region(Arc<Path>, WorldFormat, Stream, ChunkPos),
}

impl Key {
    fn encode(&self, out: &mut Vec<u8>) -> io::Result<()> {
        match self {
            Self::Player(uuid) => {
                out.push(0);
                out.extend(uuid.to_le_bytes());
            }
            Self::Region(dir, format, stream, pos) => {
                out.push(if *format == WorldFormat::Anvil { 1 } else { 2 });
                out.push(*stream as u8);
                out.extend(pos.x.to_le_bytes());
                out.extend(pos.z.to_le_bytes());
                let name = dir.to_str().ok_or_else(invalid)?.as_bytes();
                out.extend(
                    u16::try_from(name.len())
                        .map_err(|_| invalid())?
                        .to_le_bytes(),
                );
                out.extend(name);
            }
        }
        Ok(())
    }

    fn decode(r: &mut impl Read) -> io::Result<Self> {
        let [kind] = take(r)?;
        let format = match kind {
            0 => return Ok(Self::Player(u128::from_le_bytes(take(r)?))),
            1 => WorldFormat::Anvil,
            2 => WorldFormat::Hybrid,
            _ => return Err(invalid()),
        };
        let stream = match take(r)? {
            [0] => Stream::Chunk,
            [1] => Stream::Entities,
            [2] => Stream::Poi,
            _ => return Err(invalid()),
        };
        let pos = ChunkPos::new(i32::from_le_bytes(take(r)?), i32::from_le_bytes(take(r)?));
        let mut path = vec![0; usize::from(u16::from_le_bytes(take(r)?))];
        r.read_exact(&mut path)?;
        let dir = PathBuf::from(String::from_utf8(path).map_err(|_| invalid())?);
        check_dir(&dir)?;
        Ok(Self::Region(dir.into(), format, stream, pos))
    }
}

fn take<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

pub(super) fn check_dir(dir: &Path) -> io::Result<()> {
    if dir.as_os_str().is_empty()
        || dir.components().any(|c| !matches!(c, Component::Normal(_)))
        || dir.to_str().is_some_and(|s| s.contains([':', '\0']))
        || dir.to_str().is_none_or(|s| s.len() > usize::from(u16::MAX))
    {
        return Err(invalid());
    }
    Ok(())
}

/// An open log is rewritten once it is this long and mostly replaced versions.
const COMPACT_FROM: u64 = 256 << 20;

pub(super) struct Log {
    pub file: Arc<File>,
    end: u64,
    /// The length at which to look for replaced versions again.
    compact_at: u64,
    pub entries: FxHashMap<Key, Blob>,
}

impl Log {
    pub fn create(path: &Path) -> io::Result<Self> {
        fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
        let file = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .open(path)?;
        Ok(Self {
            file: Arc::new(file),
            end: 0,
            compact_at: COMPACT_FROM,
            entries: FxHashMap::default(),
        })
    }

    /// A new log at `path` with a copy of `entries`.
    pub fn copy(path: &Path, entries: &FxHashMap<Key, Blob>) -> io::Result<Self> {
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut log = Self::create(path)?;
        for (key, b) in entries {
            log.put(key.clone(), b.meta, &b.read()?)?;
        }
        Ok(log)
    }

    /// Whether most of a long log is versions that were replaced: while no group can be
    /// published, the file must not grow with every save.
    pub fn wasteful(&mut self) -> bool {
        if self.end < self.compact_at {
            return false;
        }
        let live: u64 = self.entries.values().map(|b| u64::from(b.len)).sum();
        self.compact_at = (live * 4).max(self.end + COMPACT_FROM);
        live * 4 <= self.end
    }

    pub fn put(&mut self, key: Key, meta: RecordMeta, bytes: &[u8]) -> io::Result<Blob> {
        if bytes.len() as u64 > files::MAX_FILE {
            return Err(invalid());
        }
        let blob = Blob {
            file: Arc::clone(&self.file),
            offset: self.end,
            len: u32::try_from(bytes.len()).map_err(|_| invalid())?,
            hash: Sha256::digest(bytes).into(),
            meta,
        };
        fs::write_all_at(&self.file, bytes, self.end)?;
        self.end += u64::from(blob.len);
        self.entries.insert(key, blob.clone());
        Ok(blob)
    }

    pub fn seal(&self) -> io::Result<()> {
        let mut out = std::io::BufWriter::new(&*self.file);
        out.seek(SeekFrom::Start(self.end))?;
        let mut digest = Sha256::new();
        let mut row = Vec::new();
        for (key, b) in &self.entries {
            row.clear();
            key.encode(&mut row)?;
            row.extend(b.offset.to_le_bytes());
            row.extend(b.len.to_le_bytes());
            row.extend(b.hash);
            row.extend(b.meta.data_version.to_le_bytes());
            row.extend(b.meta.raw_len.to_le_bytes());
            row.extend(b.meta.checksum.to_le_bytes());
            row.extend([b.meta.status, b.meta.flags]);
            digest.update(&row);
            out.write_all(&row)?;
        }
        digest.update(self.end.to_le_bytes());
        out.write_all(&self.end.to_le_bytes())?;
        out.write_all(&digest.finalize())?;
        out.write_all(MAGIC)?;
        out.flush()?;
        self.file.set_len(out.stream_position()?)?;
        self.file.sync_all()
    }

    pub fn load(file: File) -> io::Result<Self> {
        let file = Arc::new(file);
        let footer = file
            .metadata()?
            .len()
            .checked_sub(FOOTER)
            .ok_or_else(invalid)?;
        let mut input = BufReader::new(&*file);
        input.seek(SeekFrom::Start(footer))?;
        let end = u64::from_le_bytes(take(&mut input)?);
        let expected = take::<32>(&mut input)?;
        if take::<8>(&mut input)? != *MAGIC || end > footer {
            return Err(invalid());
        }
        input.seek(SeekFrom::Start(end))?;
        let mut digest = Sha256::new();
        let mut left = footer - end;
        let mut buf = [0; 8192];
        while left > 0 {
            let n = usize::try_from(left.min(8192)).map_err(|_| invalid())?;
            input.read_exact(&mut buf[..n])?;
            digest.update(&buf[..n]);
            left -= n as u64;
        }
        digest.update(end.to_le_bytes());
        if <[u8; 32]>::from(digest.finalize()) != expected {
            return Err(invalid());
        }
        input.seek(SeekFrom::Start(end))?;
        let mut r = input.take(footer - end);
        let mut entries = FxHashMap::default();
        while r.limit() > 0 {
            let key = Key::decode(&mut r)?;
            let offset = u64::from_le_bytes(take(&mut r)?);
            let len = u32::from_le_bytes(take(&mut r)?);
            if u64::from(len) > files::MAX_FILE
                || offset.checked_add(u64::from(len)).is_none_or(|e| e > end)
            {
                return Err(invalid());
            }
            let b = Blob {
                file: Arc::clone(&file),
                offset,
                len,
                hash: take(&mut r)?,
                meta: RecordMeta {
                    data_version: u32::from_le_bytes(take(&mut r)?),
                    raw_len: u32::from_le_bytes(take(&mut r)?),
                    checksum: u32::from_le_bytes(take(&mut r)?),
                    status: take::<1>(&mut r)?[0],
                    flags: take::<1>(&mut r)?[0],
                },
            };
            b.read()?;
            if entries.insert(key, b).is_some() {
                return Err(invalid());
            }
        }
        Ok(Self {
            file,
            end,
            compact_at: u64::MAX,
            entries,
        })
    }
}
