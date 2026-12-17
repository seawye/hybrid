//! Downloads one entry of a zip file on a web server with HTTP range requests: the file's size
//! (`HEAD`), the end of the file (its central directory), then only the bytes of that entry. The
//! ranges have a first and a last byte and the answers need no `Content-Range`, so a browser
//! sends them without asking the server first (CORS) and the answers count where it hides the
//! header; the entry's SHA-256 checks the bytes in the end. Mojang's server jar is a
//! bundler whose inner server jar, the part with the data pack, is a third of its size.
//!
//! The entry is unpacked while it downloads: the inner jar's files are found one after another
//! from their local headers (its central directory comes last) and the wanted ones inflated and
//! written by several threads. Its SHA-256 is checked at the end; the caller uses the written
//! files only when it matches.

use std::fmt::Write as _;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};

use sha2::{Digest, Sha256};

use super::Sink;
use crate::Error;

/// Bytes fetched from the end of the file: the end record (at most 64 KiB of comment) and the
/// central directory of a jar with a few hundred entries.
const TAIL: u64 = 128 * 1024;
/// Size of a local file header without its name and extra field.
const LOCAL_HEADER: u64 = 30;
/// The largest extra field of a local header.
const MAX_EXTRA: u64 = 0xFFFF;
/// Files (and chunks of the inner jar) queued ahead of the threads that take them.
const QUEUE: usize = 512;
/// Bytes of the inner jar handed on at a time.
const CHUNK: usize = 256 * 1024;

/// Downloads the entry `name` of the zip file at `url` and writes its files that `wanted`
/// accepts (by their name in the entry) into `sink`, while it downloads, with `threads` writing
/// threads; returns how many files it wrote. Fails (and the files must not be used) when the
/// entry does not have the SHA-256 `sha256`.
pub(super) fn extract_entry(
    url: &str,
    name: &str,
    sha256: &str,
    sink: &Sink,
    wanted: fn(&str) -> bool,
    threads: usize,
) -> Result<usize, Error> {
    let fail = |e: String| Error::Download(format!("{url}: {e}"));
    let total = file_size(url)?;
    let tail_start = total.saturating_sub(TAIL);
    let tail = get_range(url, tail_start, total)?;
    let (offset, compressed) = find_entry(&tail, tail_start, name)
        .ok_or_else(|| fail(format!("{name} not found in the central directory")))?;
    let end = offset
        .saturating_add(LOCAL_HEADER + name.len() as u64 + MAX_EXTRA)
        .saturating_add(compressed)
        .min(total);
    let body = open_range(url, offset, end)?;
    let body = crate::download::Progress::new(
        body,
        format!(
            "the Minecraft {} server data",
            hybrid_data::version::VERSION_ID
        ),
        Some(end.saturating_sub(offset)),
    );
    extract_stream(body, name, sha256, sink, wanted, threads).map_err(fail)
}

/// [`extract_entry`] on the bytes of the zip file from the local header of `name` on.
///
/// Three stages run at the same time: one thread downloads, inflates and hashes the entry (the
/// inner jar), this one finds the inner jar's files in what has arrived (without inflating the
/// ones it skips), and `threads` threads inflate, check (CRC-32) and write the wanted ones.
fn extract_stream(
    body: impl Read + Send,
    name: &str,
    sha256: &str,
    sink: &Sink,
    wanted: fn(&str) -> bool,
    threads: usize,
) -> Result<usize, String> {
    let (send_chunk, chunks) = mpsc::sync_channel::<Vec<u8>>(QUEUE);
    let (send_file, files) = mpsc::sync_channel::<Packed>(QUEUE);
    let files = Mutex::new(files);
    let failed = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let download = scope.spawn(move || inflate_entry(body, name, &send_chunk));
        let writers: Vec<_> = (0..threads.max(1))
            .map(|_| scope.spawn(|| write_files(&files, sink, &failed)))
            .collect();
        let mut inner = Inner {
            chunks,
            bytes: Vec::new(),
        };
        let read = read_entries(&mut inner, sink.dir(), wanted, &send_file, &failed);
        if read.is_ok() {
            // The central directory and whatever follows count for the checksum too.
            inner.drain();
        }
        drop((inner, send_file));
        let mut written = Ok(());
        for writer in writers {
            let result = writer
                .join()
                .unwrap_or_else(|_| Err("a writing thread panicked".into()));
            written = written.and(result);
        }
        let actual = download
            .join()
            .unwrap_or_else(|_| Err("the downloading thread panicked".into()))?;
        if actual != sha256 {
            return Err(format!("{name}: SHA-256 is {actual}, expected {sha256}"));
        }
        let files = read?;
        written.map(|()| files)
    })
}

/// Reads the entry `name` (deflated) from its local header in `body` on, inflates it and hands
/// it on in chunks; returns its SHA-256.
fn inflate_entry(
    body: impl Read,
    name: &str,
    send: &mpsc::SyncSender<Vec<u8>>,
) -> Result<String, String> {
    let mut body = BufReader::with_capacity(CHUNK, body);
    let header = local_header(&mut body)?.ok_or("no local header")?;
    if header.name != name || header.method != DEFLATED {
        return Err(format!("{name}: unexpected local header {:?}", header.name));
    }
    let mut inflate = flate2::bufread::DeflateDecoder::new(body);
    let mut hasher = Sha256::new();
    loop {
        let mut chunk = Vec::with_capacity(CHUNK);
        (&mut inflate)
            .take(CHUNK as u64)
            .read_to_end(&mut chunk)
            .map_err(|e| format!("{name}: {e}"))?;
        if chunk.is_empty() {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&chunk);
        if send.send(chunk).is_err() {
            return Err("the extraction stopped".into());
        }
    }
}

/// The inner jar as far as it has arrived.
struct Inner {
    chunks: mpsc::Receiver<Vec<u8>>,
    bytes: Vec<u8>,
}

impl Inner {
    /// Waits for the first `len` bytes; `false` if the jar is shorter.
    fn has(&mut self, len: usize) -> bool {
        while self.bytes.len() < len {
            let Ok(chunk) = self.chunks.recv() else {
                return false;
            };
            self.bytes.extend_from_slice(&chunk);
        }
        true
    }

    /// `len` bytes from `from` on.
    fn get(&mut self, from: usize, len: usize) -> Result<&[u8], String> {
        let end = from.checked_add(len).ok_or("an entry is too large")?;
        if !self.has(end) {
            return Err("the inner jar ends early".into());
        }
        self.bytes
            .get(from..end)
            .ok_or_else(|| "out of range".into())
    }

    /// Receives the rest without keeping it.
    fn drain(&mut self) {
        while self.chunks.recv().is_ok() {}
    }

    /// The data descriptor of the entry whose data starts at `start`: the compressed size,
    /// CRC-32 and size it holds. It is the first descriptor signature whose compressed size
    /// matches its distance from `start` and that a header follows.
    fn descriptor(&mut self, start: usize) -> Result<(usize, u32, usize), String> {
        let mut from = start;
        loop {
            let found = self
                .bytes
                .get(from..)
                .and_then(|rest| rest.windows(4).position(|w| w == b"PK\x07\x08"));
            let Some(found) = found else {
                from = self.bytes.len().saturating_sub(3).max(from);
                if !self.has(self.bytes.len() + 1) {
                    return Err("no data descriptor".into());
                }
                continue;
            };
            let at = from + found;
            let record = self.get(at, 20)?;
            let compressed = u32_at(record, 8);
            let next = record.get(16..20);
            if usize::try_from(compressed).ok() == Some(at - start)
                && (next == Some(b"PK\x03\x04") || next == Some(b"PK\x01\x02"))
            {
                let size = usize::try_from(u32_at(record, 12)).map_err(|e| e.to_string())?;
                return Ok((at - start, u32_at(record, 4), size));
            }
            from = at + 1;
        }
    }
}

/// A wanted file of the inner jar, still compressed.
struct Packed {
    to: PathBuf,
    method: u16,
    data: Vec<u8>,
    crc: u32,
    size: usize,
}

/// Finds the inner jar's entries up to its central directory and queues the wanted ones;
/// returns how many it queued.
fn read_entries(
    inner: &mut Inner,
    dir: &Path,
    wanted: fn(&str) -> bool,
    send: &mpsc::SyncSender<Packed>,
    failed: &AtomicBool,
) -> Result<usize, String> {
    let mut at = 0;
    let mut files = 0;
    while inner.get(at, 4)? == b"PK\x03\x04" && !failed.load(Ordering::Relaxed) {
        let header: [u8; 30] = inner
            .get(at, 30)?
            .try_into()
            .map_err(|_| "short local header")?;
        let flags = u16_at(&header, 6);
        let method = u16_at(&header, 8);
        let name_len = usize::from(u16_at(&header, 26));
        let start = at + 30 + name_len + usize::from(u16_at(&header, 28));
        let name = String::from_utf8(inner.get(at + 30, name_len)?.to_vec())
            .map_err(|_| "an entry name is not UTF-8")?;
        let (compressed, crc, size, next) = if flags & 0x8 == 0 {
            let compressed = usize::try_from(u32_at(&header, 18)).map_err(|e| e.to_string())?;
            let size = usize::try_from(u32_at(&header, 22)).map_err(|e| e.to_string())?;
            (compressed, u32_at(&header, 14), size, start + compressed)
        } else {
            let (compressed, crc, size) = inner
                .descriptor(start)
                .map_err(|e| format!("{name}: {e}"))?;
            (compressed, crc, size, start + compressed + 16)
        };
        at = next;
        if name.ends_with('/') || !wanted(&name) {
            continue;
        }
        let Some(to) = enclosed(dir, &name) else {
            continue;
        };
        let data = inner.get(start, compressed)?.to_vec();
        let file = Packed {
            to,
            method,
            data,
            crc,
            size,
        };
        if send.send(file).is_err() {
            break;
        }
        files += 1;
    }
    Ok(files)
}

/// Inflates, checks and writes the queued files until the queue closes. After a failure it
/// takes the rest off the queue without writing it, so the reading side never waits.
fn write_files(
    receive: &Mutex<mpsc::Receiver<Packed>>,
    sink: &Sink,
    failed: &AtomicBool,
) -> Result<(), String> {
    let mut result = Ok(());
    let mut bytes = Vec::new();
    loop {
        let next = receive
            .lock()
            .map_err(|_| "the file queue is poisoned".to_owned())?
            .recv();
        let Ok(file) = next else {
            return result;
        };
        if result.is_err() {
            continue;
        }
        result =
            write_file(&file, sink, &mut bytes).map_err(|e| format!("{}: {e}", file.to.display()));
        if result.is_err() {
            failed.store(true, Ordering::Relaxed);
        }
    }
}

fn write_file(file: &Packed, sink: &Sink, bytes: &mut Vec<u8>) -> std::io::Result<()> {
    let bytes: &[u8] = match file.method {
        STORED => &file.data,
        DEFLATED => {
            bytes.clear();
            flate2::read::DeflateDecoder::new(file.data.as_slice()).read_to_end(bytes)?;
            bytes
        }
        method => {
            return Err(std::io::Error::other(format!(
                "compression method {method}"
            )));
        }
    };
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    if crc.sum() != file.crc || bytes.len() != file.size {
        return Err(std::io::Error::other("CRC-32 or size does not match"));
    }
    sink.put(&file.to, bytes)
}

/// `name` below `dir`, unless it is absolute or leaves `dir`.
fn enclosed(dir: &Path, name: &str) -> Option<PathBuf> {
    let parts = name.split('/');
    let plain = |part: &str| {
        !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':', '\0'])
    };
    parts.clone().all(plain).then(|| {
        let mut path = dir.to_path_buf();
        path.extend(parts);
        path
    })
}

const STORED: u16 = 0;
const DEFLATED: u16 = 8;

fn u16_at(bytes: &[u8], i: usize) -> u16 {
    let mut le = [0u8; 2];
    if let Some(b) = bytes.get(i..i + 2) {
        le.copy_from_slice(b);
    }
    u16::from_le_bytes(le)
}

fn u32_at(bytes: &[u8], i: usize) -> u32 {
    let mut le = [0u8; 4];
    if let Some(b) = bytes.get(i..i + 4) {
        le.copy_from_slice(b);
    }
    u32::from_le_bytes(le)
}

/// The outer entry's local file header.
struct LocalHeader {
    name: String,
    method: u16,
}

/// The local file header at the start of `from`; `None` if there is none.
fn local_header(from: &mut impl Read) -> Result<Option<LocalHeader>, String> {
    let mut fixed = [0u8; 30];
    from.read_exact(&mut fixed).map_err(|e| e.to_string())?;
    if fixed[..4] != *b"PK\x03\x04" {
        return Ok(None);
    }
    let mut name = vec![0u8; usize::from(u16_at(&fixed, 26))];
    from.read_exact(&mut name).map_err(|e| e.to_string())?;
    let extra = u64::from(u16_at(&fixed, 28));
    std::io::copy(&mut from.take(extra), &mut std::io::sink()).map_err(|e| e.to_string())?;
    let name = String::from_utf8(name).map_err(|_| "the entry name is not UTF-8".to_owned())?;
    Ok(Some(LocalHeader {
        name,
        method: u16_at(&fixed, 8),
    }))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The bytes `start..end` of the file at `url`.
fn get_range(url: &str, start: u64, end: u64) -> Result<Vec<u8>, Error> {
    let mut body = open_range(url, start, end)?;
    let mut bytes = Vec::new();
    body.read_to_end(&mut bytes)
        .map_err(|e| Error::Download(format!("{url} (bytes {start}-{end}): {e}")))?;
    Ok(bytes)
}

/// The size of the file at `url` (`Content-Length` of a `HEAD` request).
#[cfg(feature = "fetch")]
fn file_size(url: &str) -> Result<u64, Error> {
    let response =
        hybrid_platform::http::Client::new(&hybrid_platform::http::Config::default())
            .head(url)
            .call()
            .map_err(|e| Error::Download(format!("{url} (HEAD): {e}")))?;
    if response.status() != 200 {
        return Err(Error::Download(format!(
            "{url} (HEAD): status {}",
            response.status()
        )));
    }
    response
        .header("content-length")
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| Error::Download(format!("{url} (HEAD): no Content-Length")))
}

#[cfg(not(feature = "fetch"))]
fn file_size(url: &str) -> Result<u64, Error> {
    Err(Error::Download(format!(
        "built without the `fetch` feature; download {url} and pass it as a local jar"
    )))
}

/// The body of the bytes `start..end` (not empty) of the file at `url`. A `Content-Range` must
/// start at `start` and a `Content-Length` match, where the answer shows them.
#[cfg(feature = "fetch")]
fn open_range(url: &str, start: u64, end: u64) -> Result<impl Read + use<>, Error> {
    let range = format!("bytes={start}-{}", end.saturating_sub(1));
    let fail = |e: String| Error::Download(format!("{url} ({range}): {e}"));
    let client =
        hybrid_platform::http::Client::new(&hybrid_platform::http::Config::default());
    let response = client
        .get(url)
        .header("Range", &range)
        .call()
        .map_err(|e| fail(e.to_string()))?;
    if response.status() != 206 {
        return Err(fail(format!(
            "no range support (status {})",
            response.status()
        )));
    }
    // `bytes <first>-<last>/<total>`
    if let Some(content_range) = response.header("content-range") {
        let first = content_range
            .strip_prefix("bytes ")
            .and_then(|r| r.split_once('-'))
            .and_then(|(first, _)| first.parse::<u64>().ok())
            .ok_or_else(|| fail(format!("bad Content-Range {content_range:?}")))?;
        if first != start {
            return Err(fail(format!("asked for byte {start}, got byte {first}")));
        }
    }
    let length = response
        .header("content-length")
        .and_then(|v| v.trim().parse::<u64>().ok());
    if length.is_some_and(|length| length != end.saturating_sub(start)) {
        return Err(fail(format!(
            "{length:?} bytes instead of {}",
            end.saturating_sub(start)
        )));
    }
    Ok(response.into_reader(u64::MAX))
}

#[cfg(not(feature = "fetch"))]
fn open_range(url: &str, _start: u64, _end: u64) -> Result<std::io::Empty, Error> {
    Err(Error::Download(format!(
        "built without the `fetch` feature; download {url} and pass it as a local jar"
    )))
}

/// The offset of the local header and the compressed size of the entry `name`, from the
/// central directory in `tail` (the end of the file from `tail_start` on). `None` if the
/// central directory is not all in `tail`, the entry is missing or needs ZIP64.
fn find_entry(tail: &[u8], tail_start: u64, name: &str) -> Option<(u64, u64)> {
    let u16_at = |b: &[u8], i: usize| -> Option<usize> {
        Some(usize::from(u16::from_le_bytes(
            b.get(i..i + 2)?.try_into().ok()?,
        )))
    };
    let u32_at = |b: &[u8], i: usize| -> Option<u32> {
        Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
    };
    // The end of central directory record: 22 bytes and a comment.
    let eocd = (0..=tail.len().checked_sub(22)?)
        .rev()
        .find(|&i| tail.get(i..i + 4) == Some(b"PK\x05\x06".as_slice()))?;
    let directory_size = usize::try_from(u32_at(tail, eocd + 12)?).ok()?;
    let directory = u64::from(u32_at(tail, eocd + 16)?);
    let mut at = usize::try_from(directory.checked_sub(tail_start)?).ok()?;
    let directory_end = at.checked_add(directory_size)?.min(eocd);
    while at < directory_end {
        if tail.get(at..at + 4) != Some(b"PK\x01\x02".as_slice()) {
            return None;
        }
        let compressed = u32_at(tail, at + 20)?;
        let name_len = u16_at(tail, at + 28)?;
        let extra_len = u16_at(tail, at + 30)?;
        let comment_len = u16_at(tail, at + 32)?;
        let offset = u32_at(tail, at + 42)?;
        if tail.get(at + 46..at + 46 + name_len)? == name.as_bytes() {
            return (compressed != u32::MAX && offset != u32::MAX)
                .then_some((u64::from(offset), u64::from(compressed)));
        }
        at += 46 + name_len + extra_len + comment_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn jar(
        writer: &mut zip::ZipWriter<impl std::io::Write + std::io::Seek>,
        files: &[(&str, &[u8])],
    ) {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in files {
            writer.start_file(*name, options).expect("start entry");
            writer.write_all(data).expect("write entry");
        }
    }

    #[test]
    fn unpacks_the_inner_jar_while_it_downloads() {
        // Mojang's inner jar has data descriptors: a jar written as a stream has them too.
        let mut inner = zip::ZipWriter::new_stream(Vec::new());
        let big: Vec<u8> = (0..70_000u32)
            .map(|i| u8::try_from(i * 7 % 251).unwrap_or(0))
            .collect();
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in [
            ("net/A.class", big.as_slice()),
            ("data/minecraft/", b"".as_slice()),
            ("data/minecraft/a.json", b"{}".as_slice()),
            ("data/minecraft/deep/b.json", big.as_slice()),
            ("data/../escape.json", b"x".as_slice()),
            (
                "assets/minecraft/lang/en_us.json",
                b"{\"a\":\"b\"}".as_slice(),
            ),
        ] {
            if name.ends_with('/') {
                inner.add_directory(name, options).expect("directory");
            } else {
                inner.start_file(name, options).expect("start entry");
                inner.write_all(data).expect("write entry");
            }
        }
        let inner = inner.finish().expect("finish inner jar").into_inner();
        let sha256 = hex(&Sha256::digest(&inner));

        let mut outer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        jar(
            &mut outer,
            &[
                ("a.txt", b"before"),
                ("inner.jar", &inner),
                ("z.txt", b"after"),
            ],
        );
        let outer = outer.finish().expect("finish jar").into_inner();
        let total = outer.len() as u64;
        let tail_start = total.saturating_sub(400);
        let at = |pos: u64| usize::try_from(pos).expect("test jar fits in memory");
        let (offset, _) =
            find_entry(&outer[at(tail_start)..], tail_start, "inner.jar").expect("entry");
        let body = &outer[at(offset)..];

        let dir = std::env::temp_dir().join(format!("hybrid-partial-{}", std::process::id()));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        let wanted = |name: &str| name.starts_with("data/") || name.ends_with("en_us.json");
        let sink = Sink::new(&dir, &dir).expect("sink");
        let files = extract_stream(body, "inner.jar", &sha256, &sink, wanted, 3);
        assert_eq!(files, Ok(3));
        let read = |path: &str| hybrid_platform::fs::read(dir.join(path)).ok();
        assert_eq!(
            read("data/minecraft/a.json").as_deref(),
            Some(b"{}".as_slice())
        );
        assert_eq!(read("data/minecraft/deep/b.json"), Some(big));
        assert!(read("assets/minecraft/lang/en_us.json").is_some());
        assert!(!dir.join("net").exists() && !dir.join("escape.json").exists());

        let wrong = extract_stream(body, "inner.jar", &"0".repeat(64), &sink, wanted, 1);
        assert!(wrong.is_err_and(|e| e.contains("SHA-256")));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
    }
}
