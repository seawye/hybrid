//! The bundle file: one pack folder's files in one file, read once from start to end with its
//! index kept in memory and the files' bytes read from the file when asked for.
//!
//! Layout (numbers little-endian):
//!
//! | Part | Contents |
//! |---|---|
//! | header (32 bytes) | [`MAGIC`], [`FORMAT`] (u32), CRC-32 of data and index (u32), records (u32), index length (u32), data length (u64) |
//! | data | the files' bytes, one after another in record order |
//! | index | the source (u16 length, UTF-8: the pack folder's name), then the records of the folder tree in walk order (a folder before its contents, the folder's entries in the order its listing gave them): kind (u8: 0 folder, 1 file), name (u16 length, UTF-8), then a folder's number of entries or a file's length (u32). The first record is the pack folder itself, with an empty name. |
//!
//! A file whose magic, format, length, CRC or source does not match is not used.

use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use hybrid_platform::fs::File;

/// The first bytes of a bundle.
const MAGIC: &[u8; 8] = b"SSBUNDLE";
/// The layout version; a bundle of another one is built again.
const FORMAT: u32 = 1;
/// Bytes of the header.
const HEADER_LEN: usize = 32;
/// [`HEADER_LEN`] as a file offset.
const HEADER: u64 = HEADER_LEN as u64;
/// The deepest folder nesting a bundle holds (the Vanilla pack has 7).
const MAX_DEPTH: usize = 32;
/// Smallest index record: kind, name length, a one-byte name, count or length.
const MIN_RECORD: usize = 1 + 2 + 1 + 4;

/// One folder or file of a bundle.
#[derive(Clone, Copy, Debug)]
struct Node {
    /// Its name in [`Bundle::names`].
    name_start: u32,
    name_len: u32,
    /// A folder's first entry in [`Bundle::order`] and [`Bundle::sorted`]; a file's first byte
    /// after the header.
    start: u64,
    /// A folder's number of entries; a file's length.
    len: u32,
    dir: bool,
}

/// An opened bundle: its index in memory, the files' bytes in the file.
#[derive(Debug)]
pub(crate) struct Bundle {
    file: File,
    index: Index,
}

/// The folder tree of a bundle.
#[derive(Debug)]
struct Index {
    /// The names of all folders and files, one after another.
    names: String,
    /// Node 0 is the pack folder.
    nodes: Vec<Node>,
    /// Each folder's entries (node numbers) in walk order, from its `start`.
    order: Vec<u32>,
    /// The same ranges sorted by name, for lookups.
    sorted: Vec<u32>,
}

impl Index {
    fn node(&self, item: Item) -> Option<Node> {
        self.nodes.get(item.0 as usize).copied()
    }

    fn name(&self, item: Item) -> &str {
        self.node(item)
            .and_then(|n| {
                let start = n.name_start as usize;
                self.names.get(start..start + n.name_len as usize)
            })
            .unwrap_or("")
    }

    /// The range of a folder's entries in `list` ([`Index::order`] or [`Index::sorted`]).
    fn range<'a>(&self, item: Item, list: &'a [u32]) -> &'a [u32] {
        self.node(item)
            .filter(|n| n.dir)
            .and_then(|n| {
                let start = usize::try_from(n.start).ok()?;
                list.get(start..start + n.len as usize)
            })
            .unwrap_or(&[])
    }
}

/// A folder or file of a bundle, by its node number.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Item(u32);

fn invalid(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

impl Bundle {
    /// Opens the bundle `path` made from the folder named `source`: reads it once from start to
    /// end, checks it and keeps its index. Fails with [`io::ErrorKind::NotFound`] when there is
    /// none and [`io::ErrorKind::InvalidData`] when it is broken or stale.
    pub(crate) fn open(path: &Path, source: &str) -> io::Result<Bundle> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        if size < HEADER {
            return Err(invalid("bundle too short"));
        }
        let mut reader = BufReader::with_capacity(64 * 1024, &file);
        let mut header = [0u8; HEADER_LEN];
        reader.read_exact(&mut header)?;
        let (magic, rest) = header.split_at(MAGIC.len());
        if magic != MAGIC {
            return Err(invalid("not a bundle"));
        }
        let mut fields = Fields(rest);
        if fields.u32()? != FORMAT {
            return Err(invalid("bundle of another format"));
        }
        let crc = fields.u32()?;
        let records = fields.u32()?;
        let index_len = fields.u32()?;
        let data_len = fields.u64()?;
        if HEADER
            .checked_add(data_len)
            .and_then(|n| n.checked_add(u64::from(index_len)))
            != Some(size)
        {
            return Err(invalid("bundle has the wrong length"));
        }
        let mut hasher = flate2::Crc::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut left = data_len;
        while left > 0 {
            let n = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
            let chunk = buf.get_mut(..n).ok_or_else(|| invalid("buffer"))?;
            reader.read_exact(chunk)?;
            hasher.update(chunk);
            left -= n as u64;
        }
        drop(buf);
        let mut index = vec![0u8; index_len as usize];
        reader.read_exact(&mut index)?;
        hasher.update(&index);
        if hasher.sum() != crc {
            return Err(invalid("bundle checksum does not match"));
        }
        drop(reader);
        let index = parse(&index, source, data_len)?;
        if index.nodes.len() != records as usize {
            return Err(invalid("bundle record count does not match"));
        }
        Ok(Bundle { file, index })
    }

    /// The pack folder.
    pub(crate) fn root() -> Item {
        Item(0)
    }

    /// The name of `item`.
    pub(crate) fn name(&self, item: Item) -> &str {
        self.index.name(item)
    }

    /// Whether `item` is a folder.
    pub(crate) fn is_dir(&self, item: Item) -> bool {
        self.index.node(item).is_some_and(|n| n.dir)
    }

    /// The entry `name` of the folder `dir`.
    pub(crate) fn child(&self, dir: Item, name: &str) -> Option<Item> {
        let index = &self.index;
        let sorted = index.range(dir, &index.sorted);
        sorted
            .binary_search_by(|&i| index.name(Item(i)).cmp(name))
            .ok()
            .and_then(|at| sorted.get(at))
            .map(|&i| Item(i))
    }

    /// The entries of the folder `dir`, in the order its listing gave them.
    pub(crate) fn entries(&self, dir: Item) -> impl Iterator<Item = Item> + '_ {
        self.index
            .range(dir, &self.index.order)
            .iter()
            .map(|&i| Item(i))
    }

    /// The bytes of the file `item`.
    pub(crate) fn read(&self, item: Item) -> io::Result<Vec<u8>> {
        let node = self
            .index
            .node(item)
            .filter(|n| !n.dir)
            .ok_or_else(|| io::Error::from(io::ErrorKind::IsADirectory))?;
        let mut bytes = vec![0u8; node.len as usize];
        hybrid_platform::fs::read_exact_at(&self.file, &mut bytes, HEADER + node.start)?;
        Ok(bytes)
    }
}

/// Reads little-endian numbers from the front of a slice.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let (head, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or_else(|| invalid("bundle index ends early"))?;
        self.0 = rest;
        Ok(*head)
    }

    fn u8(&mut self) -> io::Result<u8> {
        self.take::<1>().map(|[b]| b)
    }

    fn u16(&mut self) -> io::Result<u16> {
        self.take().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> io::Result<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> io::Result<u64> {
        self.take().map(u64::from_le_bytes)
    }

    fn str(&mut self) -> io::Result<&'a str> {
        let len = usize::from(self.u16()?);
        if self.0.len() < len {
            return Err(invalid("bundle index ends early"));
        }
        let (text, rest): (&'a [u8], &'a [u8]) = self.0.split_at(len);
        self.0 = rest;
        std::str::from_utf8(text).map_err(|_| invalid("bundle name is not UTF-8"))
    }
}

/// A folder whose entries are being read: the entries left, the next slot.
struct Open {
    left: u32,
    next: usize,
}

/// The index of a bundle of the folder `source` whose data has `data_len` bytes.
fn parse(index: &[u8], source: &str, data_len: u64) -> io::Result<Index> {
    let mut fields = Fields(index);
    if fields.str()? != source {
        return Err(invalid("bundle of another pack"));
    }
    let max_slots = index.len() / MIN_RECORD;
    let mut names = String::new();
    let mut nodes = Vec::new();
    let mut order: Vec<u32> = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut offset = 0u64;
    loop {
        while stack.last().is_some_and(|open| open.left == 0) {
            stack.pop();
        }
        let parent = stack.last_mut();
        let is_root = nodes.is_empty();
        if parent.is_none() && !is_root {
            break;
        }
        let number = u32::try_from(nodes.len()).map_err(|_| invalid("bundle too large"))?;
        if let Some(open) = parent {
            let slot = order
                .get_mut(open.next)
                .ok_or_else(|| invalid("bundle folder overflows"))?;
            *slot = number;
            open.next += 1;
            open.left -= 1;
        }
        let kind = fields.u8()?;
        let name = fields.str()?;
        let value = fields.u32()?;
        if is_root != name.is_empty() || name.contains('/') || name == "." || name == ".." {
            return Err(invalid(format!("bad bundle entry name {name:?}")));
        }
        let name_start = u32::try_from(names.len()).map_err(|_| invalid("bundle too large"))?;
        names.push_str(name);
        let mut node = Node {
            name_start,
            name_len: u32::try_from(name.len()).map_err(|_| invalid("bundle too large"))?,
            start: 0,
            len: value,
            dir: kind == 0,
        };
        match kind {
            0 => {
                let start = order.len();
                if start + value as usize > max_slots || stack.len() >= MAX_DEPTH {
                    return Err(invalid("bundle folder too large or too deep"));
                }
                node.start = start as u64;
                order.resize(start + value as usize, 0);
                stack.push(Open {
                    left: value,
                    next: start,
                });
            }
            1 if !is_root => {
                node.start = offset;
                offset += u64::from(value);
                if offset > data_len {
                    return Err(invalid("bundle file beyond its data"));
                }
            }
            _ => return Err(invalid("bad bundle entry kind")),
        }
        nodes.push(node);
    }
    if !fields.0.is_empty() || offset != data_len {
        return Err(invalid("bundle index does not match its data"));
    }
    let mut index = Index {
        names,
        nodes,
        sorted: order.clone(),
        order,
    };
    sort_entries(&mut index)?;
    Ok(index)
}

/// Sorts each folder's range of [`Index::sorted`] by name; two entries of one name are an
/// error.
fn sort_entries(index: &mut Index) -> io::Result<()> {
    let mut sorted = std::mem::take(&mut index.sorted);
    for (i, node) in index.nodes.iter().enumerate() {
        if !node.dir {
            continue;
        }
        let start = usize::try_from(node.start).map_err(|_| invalid("bundle too large"))?;
        let Some(range) = sorted.get_mut(start..start + node.len as usize) else {
            return Err(invalid("bundle folder overflows"));
        };
        range.sort_by(|&a, &b| index.name(Item(a)).cmp(index.name(Item(b))));
        let twice = range
            .iter()
            .zip(range.iter().skip(1))
            .any(|(&a, &b)| index.name(Item(a)) == index.name(Item(b)));
        if twice {
            return Err(invalid(format!("bundle folder {i} has a name twice")));
        }
    }
    index.sorted = sorted;
    Ok(())
}

/// Writes the bundle of the folder `dir` (named `source`) to `to`: into a temporary file next
/// to it, synced and then renamed, so `to` is complete or not there. The folder is read once,
/// its files in listing order.
pub(crate) fn build(dir: &Path, to: &Path, source: &str) -> io::Result<()> {
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let unique = format!(
        "{}-{}.tmp",
        hybrid_platform::process::id(),
        CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let mut tmp_name = to.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".{unique}"));
    let tmp = to.with_file_name(tmp_name);
    let written = write(dir, &tmp, source).and_then(|()| hybrid_platform::fs::rename(&tmp, to));
    if written.is_err() {
        let _ = hybrid_platform::fs::remove_file(&tmp);
    }
    written
}

/// What [`build`] collects while it writes the data.
struct Writer {
    out: BufWriter<File>,
    crc: flate2::Crc,
    index: Vec<u8>,
    records: u32,
    data_len: u64,
}

impl Writer {
    fn record(&mut self, dir: bool, name: &str, value: u32) -> io::Result<()> {
        let len =
            u16::try_from(name.len()).map_err(|_| invalid(format!("name too long: {name}")))?;
        self.index.push(u8::from(!dir));
        self.index.extend_from_slice(&len.to_le_bytes());
        self.index.extend_from_slice(name.as_bytes());
        self.index.extend_from_slice(&value.to_le_bytes());
        self.records = self
            .records
            .checked_add(1)
            .ok_or_else(|| invalid("too many files"))?;
        Ok(())
    }

    /// The folder `dir` (named `name`) with everything below it, `depth` folders deep.
    fn folder(&mut self, dir: &Path, name: &str, depth: usize) -> io::Result<()> {
        if depth > MAX_DEPTH {
            return Err(invalid(format!("{} is nested too deep", dir.display())));
        }
        let mut entries = Vec::new();
        for entry in hybrid_platform::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let Some(entry_name) = entry.file_name().to_str().map(str::to_owned) else {
                return Err(invalid(format!("{} is not UTF-8", path.display())));
            };
            let meta = hybrid_platform::fs::metadata(&path)?;
            if meta.is_dir() || meta.is_file() {
                entries.push((entry_name, path, meta.is_dir()));
            }
        }
        let count = u32::try_from(entries.len()).map_err(|_| invalid("too many files"))?;
        self.record(true, name, count)?;
        for (entry_name, path, is_dir) in entries {
            if is_dir {
                self.folder(&path, &entry_name, depth + 1)?;
                continue;
            }
            let bytes = hybrid_platform::fs::read(&path)?;
            let len = u32::try_from(bytes.len())
                .map_err(|_| invalid(format!("{} is too large", path.display())))?;
            self.record(false, &entry_name, len)?;
            self.out.write_all(&bytes)?;
            self.crc.update(&bytes);
            self.data_len += u64::from(len);
        }
        Ok(())
    }
}

fn write(dir: &Path, tmp: &Path, source: &str) -> io::Result<()> {
    let source_len =
        u16::try_from(source.len()).map_err(|_| invalid("pack folder name too long"))?;
    let mut out = BufWriter::with_capacity(256 * 1024, File::create(tmp)?);
    out.write_all(&[0u8; HEADER_LEN])?;
    let mut index = Vec::with_capacity(1 << 20);
    index.extend_from_slice(&source_len.to_le_bytes());
    index.extend_from_slice(source.as_bytes());
    let mut writer = Writer {
        out,
        crc: flate2::Crc::new(),
        index,
        records: 0,
        data_len: 0,
    };
    writer.folder(dir, "", 0)?;
    let Writer {
        mut out,
        mut crc,
        index,
        records,
        data_len,
    } = writer;
    let index_len = u32::try_from(index.len()).map_err(|_| invalid("index too large"))?;
    out.write_all(&index)?;
    crc.update(&index);
    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(MAGIC);
    header.extend_from_slice(&FORMAT.to_le_bytes());
    header.extend_from_slice(&crc.sum().to_le_bytes());
    header.extend_from_slice(&records.to_le_bytes());
    header.extend_from_slice(&index_len.to_le_bytes());
    header.extend_from_slice(&data_len.to_le_bytes());
    let mut file = out.into_inner().map_err(io::IntoInnerError::into_error)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&header)?;
    file.sync_all()
}
