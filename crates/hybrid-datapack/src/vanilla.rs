//! The Vanilla data pack, taken from Mojang's server jar on first start.
//!
//! Mojang content is never shipped with Hybrid. The server downloads `server.jar` from the
//! URL pinned in `hybrid_data::version` (the user has accepted the EULA) and extracts
//! `data/**` of the inner server jar into `<cache>/vanilla/<sha1>/`. Only the inner server jar
//! is downloaded (HTTP range requests) and checked against its pinned SHA-256; if that fails,
//! the whole jar and its SHA-1. Offline installs pass a local copy of the same jar instead.
//! The extracted folder is then also written as one bundle file and mounted ([`crate::files`]).

use hybrid_platform::fs::File;
use std::fmt::Write as _;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use sha1::{Digest, Sha1};
use hybrid_data::version::{
    SERVER_INNER_JAR_SHA256, SERVER_JAR_SHA1, SERVER_JAR_URL, VERSION_ID,
};

use crate::{Error, io_err};

mod partial;
mod sink;

use sink::Sink;

/// Marks a completely extracted pack.
const COMPLETE: &str = ".complete";
/// The fewest threads that extract the pack, also on one core: they mostly wait for the file
/// system.
const EXTRACT_THREADS: usize = 4;
/// Vanilla's English translations inside the pack directory (`Language.loadDefault`).
pub const LANGUAGE_FILE: &str = "assets/minecraft/lang/en_us.json";

/// Returns the directory of the extracted Vanilla data pack (it contains `data/minecraft/`),
/// extracting it first if needed.
///
/// `local_jar` is used instead of a download when given; it must be the pinned jar too.
///
/// Safe to call from several processes and threads at once (e.g. tests run in parallel): each
/// call works in its own temporary files, and the first complete pack to be renamed into place
/// wins.
pub fn ensure_vanilla_pack(cache_dir: &Path, local_jar: Option<&Path>) -> Result<PathBuf, Error> {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let root = cache_dir.join("vanilla");
    let pack = root.join(SERVER_JAR_SHA1);
    if pack.join(COMPLETE).exists() {
        crate::files::mount_pack(&pack, false);
        return Ok(pack);
    }
    // Unique per process and call, so parallel callers never share a temporary file.
    let unique = format!(
        "{}-{}",
        hybrid_platform::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    );
    hybrid_platform::fs::create_dir_all(&root).map_err(io_err(&root))?;

    let tmp = root.join(format!("{SERVER_JAR_SHA1}.{unique}.tmp"));
    let started = hybrid_platform::time::now();
    log::info!(
        "Unpacking the Vanilla data of Minecraft {VERSION_ID} into {} (first start only) ...",
        root.display()
    );
    let filled = with_retries(|| fill(&root, local_jar, &unique, &tmp, &pack));
    let (source, files, sink) = filled?;
    log::info!(
        "Vanilla data ready: {files} files from {source} in {:.1} s",
        started.elapsed().as_secs_f64()
    );
    sink.finish(&pack)?;
    crate::files::mount_pack(&pack, true);
    Ok(pack)
}

/// The waits (seconds) before the retries of a failed download: a dropped connection or a busy
/// server must not stop a first start or a test run. None without the `fetch` feature, whose
/// download always fails.
const RETRY_WAITS: &[u64] = if cfg!(feature = "fetch") {
    &[5, 15, 45, 90]
} else {
    &[]
};

/// Runs `f` again after a download error ([`RETRY_WAITS`]); any other result is returned at once.
fn with_retries<T>(mut f: impl FnMut() -> Result<T, Error>) -> Result<T, Error> {
    for &wait in RETRY_WAITS {
        match f() {
            Err(Error::Download(e)) => {
                log::warn!(
                    "Downloading the Minecraft server jar failed ({e}); trying again in {wait} s"
                );
                hybrid_platform::thread::sleep(std::time::Duration::from_secs(wait));
            }
            other => return other,
        }
    }
    f()
}

/// The bundler's entry with the server jar of this version.
fn inner_jar_name() -> String {
    format!("META-INF/versions/{VERSION_ID}/server-{VERSION_ID}.jar")
}

/// Whether the pack takes the entry `name` of the inner server jar.
fn wanted(name: &str) -> bool {
    name.starts_with("data/") || name == LANGUAGE_FILE
}

/// Threads that write the pack's files.
fn extract_threads() -> usize {
    hybrid_platform::thread::cores()
        .map_or(EXTRACT_THREADS, std::num::NonZeroUsize::get)
        .clamp(EXTRACT_THREADS, 4 * EXTRACT_THREADS)
}

/// Extracts the pack from the pinned server jar into `dir` (a [`Sink`] for the pack's folder
/// `pack`); returns where the jar came from, how many files it wrote and the sink to finish. The jar is `local_jar` or the one [`ensure_server_jar`] kept, else
/// a download: only the inner server jar (a third of the bundler jar), unpacked while it
/// downloads and checked against its pinned SHA-256, when the pin has it and the server answers
/// range requests; otherwise the whole jar, checked against its SHA-1 before it is unpacked.
fn fill(
    root: &Path,
    local_jar: Option<&Path>,
    unique: &str,
    dir: &Path,
    pack: &Path,
) -> Result<(String, usize, Sink), Error> {
    let sink = Sink::new(dir, pack)?;
    let kept = kept_jar(root);
    let local = local_jar
        .map(Path::to_path_buf)
        // A jar kept by `ensure_server_jar` saves the download.
        .or_else(|| kept.is_file().then_some(kept));
    if let Some(jar) = local {
        let files = check_jar(&jar, false)
            .and_then(|()| read_entry(&jar, &inner_jar_name()))
            .and_then(|inner| extract_data(&jar, &inner, &sink));
        return match files {
            Ok(files) => Ok((jar.display().to_string(), files, sink)),
            Err(e) => {
                sink.discard();
                Err(e)
            }
        };
    }
    let mut sink = Some(sink);
    if let Some(sha256) = SERVER_INNER_JAR_SHA256 {
        let name = inner_jar_name();
        if let Some(part) = sink.take() {
            match partial::extract_entry(
                SERVER_JAR_URL,
                &name,
                sha256,
                &part,
                wanted,
                extract_threads(),
            ) {
                Ok(files) => return Ok((format!("{SERVER_JAR_URL} (part)"), files, part)),
                Err(e) => {
                    log::info!(
                        "Downloading only the inner server jar failed, so the whole jar: {e}"
                    );
                    part.discard();
                }
            }
        }
    }
    let sink = match sink {
        Some(sink) => sink,
        None => Sink::new(dir, pack)?,
    };
    let jar = root.join(format!("server-{VERSION_ID}.{unique}.jar"));
    let inner = download(SERVER_JAR_URL, &jar)
        .and_then(|()| check_jar(&jar, true))
        .and_then(|()| read_entry(&jar, &inner_jar_name()));
    let _ = hybrid_platform::fs::remove_file(&jar);
    match inner.and_then(|inner| extract_data(&jar, &inner, &sink)) {
        Ok(files) => Ok((SERVER_JAR_URL.to_owned(), files, sink)),
        Err(e) => {
            sink.discard();
            Err(e)
        }
    }
}

/// Where [`ensure_server_jar`] keeps the downloaded server jar in the cache's `vanilla` folder.
fn kept_jar(root: &Path) -> PathBuf {
    root.join(format!("server-{SERVER_JAR_SHA1}.jar"))
}

/// Returns Mojang's server jar of this version (the bundler jar with the inner server jar and
/// its libraries): `local_jar` when given, else a copy kept in `<cache>/vanilla/`, downloaded
/// once from the pinned URL. Both are checked against the pinned SHA-1. Used by plugins that
/// load Mojang's classes on the user's machine (the Open Bukkit Layer's NMS mode); the server itself
/// only needs the extracted data pack.
///
/// Safe to call from several processes at once: the download goes to a temporary file that is
/// renamed into place.
pub fn ensure_server_jar(cache_dir: &Path, local_jar: Option<&Path>) -> Result<PathBuf, Error> {
    if let Some(jar) = local_jar {
        check_jar(jar, false)?;
        return Ok(jar.to_path_buf());
    }
    let root = cache_dir.join("vanilla");
    let kept = kept_jar(&root);
    if kept.is_file() && check_jar(&kept, false).is_ok() {
        return Ok(kept);
    }
    hybrid_platform::fs::create_dir_all(&root).map_err(io_err(&root))?;
    let tmp = root.join(format!(
        "server-{VERSION_ID}.{}.jar",
        hybrid_platform::process::id()
    ));
    with_retries(|| download(SERVER_JAR_URL, &tmp))?;
    check_jar(&tmp, true)?;
    hybrid_platform::fs::rename(&tmp, &kept).map_err(io_err(&kept))?;
    Ok(kept)
}

/// Checks the pinned SHA-1 of a server jar; a downloaded jar that fails is removed.
fn check_jar(jar: &Path, downloaded: bool) -> Result<(), Error> {
    let actual = sha1_hex(jar)?;
    if actual != SERVER_JAR_SHA1 {
        if downloaded {
            let _ = hybrid_platform::fs::remove_file(jar);
        }
        return Err(Error::Checksum {
            path: jar.to_path_buf(),
            expected: SERVER_JAR_SHA1,
            actual,
        });
    }
    Ok(())
}

/// Returns Vanilla's `en_us.json` of the extracted pack at `pack`, extracting it from the
/// server jar first if a pack of an older Hybrid lacks it (`local_jar` or a download).
pub fn ensure_language(pack: &Path, local_jar: Option<&Path>) -> Result<PathBuf, Error> {
    let file = pack.join(LANGUAGE_FILE);
    if file.exists() {
        return Ok(file);
    }
    let root = pack.parent().unwrap_or(pack);
    let kept = kept_jar(root);
    let (jar, downloaded) = match local_jar {
        Some(p) => (p.to_path_buf(), false),
        // A jar kept by `ensure_server_jar` saves the download.
        None if kept.is_file() => (kept, false),
        None => {
            let p = root.join(format!(
                "server-{VERSION_ID}.{}.jar",
                hybrid_platform::process::id()
            ));
            download(SERVER_JAR_URL, &p)?;
            (p, true)
        }
    };
    check_jar(&jar, downloaded)?;
    let inner = root.join(format!(
        "inner-{VERSION_ID}.{}.jar",
        hybrid_platform::process::id()
    ));
    let copied = copy_entry(&jar, &inner_jar_name(), &inner);
    if downloaded {
        let _ = hybrid_platform::fs::remove_file(&jar);
    }
    copied?;
    let tmp = file.with_extension(format!("{}.tmp", hybrid_platform::process::id()));
    if let Some(parent) = file.parent() {
        hybrid_platform::fs::create_dir_all(parent).map_err(io_err(parent))?;
    }
    let extracted = copy_entry(&inner, LANGUAGE_FILE, &tmp);
    let _ = hybrid_platform::fs::remove_file(&inner);
    extracted?;
    hybrid_platform::fs::rename(&tmp, &file).map_err(io_err(&file))?;
    // The pack's bundle lacks the new file; the next start builds it again.
    crate::files::unmount_pack(pack);
    Ok(file)
}

pub(crate) fn open_zip(jar: &Path) -> Result<zip::ZipArchive<File>, Error> {
    let file = File::open(jar).map_err(io_err(jar))?;
    zip::ZipArchive::new(file).map_err(|e| Error::Jar(jar.to_path_buf(), e.to_string()))
}

/// Copies one entry of a zip file to `to`.
fn copy_entry(jar: &Path, name: &str, to: &Path) -> Result<(), Error> {
    let mut zip = open_zip(jar)?;
    let mut entry = zip
        .by_name(name)
        .map_err(|e| Error::Jar(jar.to_path_buf(), format!("{name}: {e}")))?;
    let mut out = BufWriter::new(File::create(to).map_err(io_err(to))?);
    std::io::copy(&mut entry, &mut out).map_err(io_err(to))?;
    out.flush().map_err(io_err(to))
}

/// Reads one entry of a zip file into memory.
fn read_entry(jar: &Path, name: &str) -> Result<Vec<u8>, Error> {
    let mut zip = open_zip(jar)?;
    let mut entry = zip
        .by_name(name)
        .map_err(|e| Error::Jar(jar.to_path_buf(), format!("{name}: {e}")))?;
    let mut bytes = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
    std::io::Read::read_to_end(&mut entry, &mut bytes).map_err(io_err(jar))?;
    Ok(bytes)
}

/// Extracts every file under `data/` and the English translations of the inner server jar
/// `inner` (read from `jar`) into `sink`; returns how many files it wrote.
///
/// The pack has about ten thousand small files: they are inflated and written by several
/// threads, because creating that many files one after another takes seconds on some file
/// systems.
fn extract_data(jar: &Path, inner: &[u8], sink: &Sink) -> Result<usize, Error> {
    let dir = sink.dir();
    let jar_err = |e: zip::result::ZipError| Error::Jar(jar.to_path_buf(), e.to_string());
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(inner)).map_err(jar_err)?;
    let mut files = Vec::new();
    let mut dirs = std::collections::BTreeSet::new();
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(jar_err)?;
        let name = entry.name().map_err(jar_err)?;
        if entry.is_dir() || !wanted(&name) {
            continue;
        }
        // `enclosed_name` rejects absolute paths and `..` components.
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let to = dir.join(rel);
        if let Some(parent) = to.parent().filter(|_| !sink.is_archive()) {
            dirs.insert(parent.to_path_buf());
        }
        files.push((i, to));
    }
    for parent in &dirs {
        hybrid_platform::fs::create_dir_all(parent).map_err(io_err(parent))?;
    }
    let threads = extract_threads();
    let next = AtomicUsize::new(0);
    let (next, files) = (&next, &files);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                let mut zip = zip.clone();
                scope.spawn(move || -> Result<(), Error> {
                    let mut buf = Vec::new();
                    while let Some((i, to)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let mut entry = zip.by_index(*i).map_err(jar_err)?;
                        buf.clear();
                        std::io::Read::read_to_end(&mut entry, &mut buf).map_err(io_err(to))?;
                        sink.put(to, &buf).map_err(io_err(to))?;
                    }
                    Ok(())
                })
            })
            .collect();
        workers.into_iter().try_for_each(|worker| {
            worker
                .join()
                .map_err(|_| Error::Jar(jar.to_path_buf(), "extraction thread panicked".into()))?
        })
    })?;
    Ok(files.len())
}

fn sha1_hex(path: &Path) -> Result<String, Error> {
    let mut file = File::open(path).map_err(io_err(path))?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).map_err(io_err(path))?;
        let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
            break;
        };
        hasher.update(chunk);
    }
    Ok(hasher.finalize().iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    }))
}

#[cfg(feature = "fetch")]
fn download(url: &str, to: &Path) -> Result<(), Error> {
    let part = to.with_extension("part");
    let response =
        hybrid_platform::http::Client::new(&hybrid_platform::http::Config::default())
            .get(url)
            .call()
            .map_err(|e| Error::Download(format!("{url}: {e}")))?;
    let total = response
        .header("content-length")
        .and_then(|v| v.parse().ok());
    let mut reader = crate::download::Progress::new(
        response.into_reader(u64::MAX),
        format!("the Minecraft {VERSION_ID} server jar"),
        total,
    );
    let mut out = BufWriter::new(File::create(&part).map_err(io_err(&part))?);
    std::io::copy(&mut reader, &mut out).map_err(|e| Error::Download(format!("{url}: {e}")))?;
    out.flush().map_err(io_err(&part))?;
    drop(out);
    hybrid_platform::fs::rename(&part, to).map_err(io_err(to))
}

#[cfg(not(feature = "fetch"))]
fn download(url: &str, _to: &Path) -> Result<(), Error> {
    Err(Error::Download(format!(
        "built without the `fetch` feature; download {url} and pass it as a local jar"
    )))
}
