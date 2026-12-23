//! `updates.auto-update` and `/hybrid update`: downloads a release (or development build)
//! for this platform, verifies it against the release's `SHA256SUMS` and puts it next to the
//! server program as `<name>.new`, where the next start or restart picks it up (`hybrid`
//! swaps it in, keeping `<name>.old`). A single program gets the release's bare binary (on
//! Linux with the bare `hybrid-gnu` when one lies next to it; a development build has only
//! archives, from which the same programs are taken); a Linux archive install (`hybrid`,
//! `hybrid-gnu`, `hybrid-x86-64-v3`) gets every build of the release archive.
//!
//! Also fetches the plugin build of this program's own release for the static Linux build
//! ([`plugin_build`]).

use hybrid_platform::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hybrid_net::handover;
use sha2::{Digest, Sha256};

use super::Source;
use super::version::Release;

/// Largest file downloaded.
const MAX_FILE: u64 = 1 << 30;
/// Largest `SHA256SUMS` read.
const MAX_SUMS: u64 = 1 << 20;
/// The program's name in the release archives.
const BASE: &str = "hybrid";
/// The glibc build that loads plugins next to a static Linux build.
const GNU: &str = "hybrid-gnu";
/// The builds a Linux release archive holds next to `hybrid`.
const SIBLINGS: [&str; 2] = [GNU, "hybrid-x86-64-v3"];

/// `updates.auto-update`: downloads `release` unless it already waits as `<program>.new` (the
/// program of `host`, see [`crate::Host::program`]) and logs how it went.
pub(super) fn update(release: &Release, host: &crate::Host, source: &Source) {
    let Some(program) = host.program.as_deref() else {
        log::warn!(
            "Cannot update automatically: the server program's path is unknown (or the \
             server is embedded)"
        );
        return;
    };
    if waiting(&handover::new_program(program), release).is_some() {
        return;
    }
    match prepare(release, host, source) {
        Ok((new, _)) => {
            let when = if host.hands_over() {
                "on the next restart, or now with /hybrid restart update"
            } else {
                "on the next start"
            };
            log::info!(
                "Hybrid {} is downloaded and checked ({}); it is used {when}",
                release.name(),
                new.display()
            );
        }
        Err(e) => log::warn!("Cannot download Hybrid {}: {e}", release.name()),
    }
}

/// Downloads and verifies `release` as `<program>.new` next to the program of `host` (unless it
/// waits there already) and runs it once; returns its path and what it said. The error says
/// plainly why it cannot be done.
pub(crate) fn prepare(
    release: &Release,
    host: &crate::Host,
    source: &Source,
) -> Result<(PathBuf, handover::Checked), String> {
    let program = host.program.as_deref().ok_or(
        "the server program's path is unknown (the server is embedded in another program): \
         update that program instead",
    )?;
    let new = handover::new_program(program);
    if let Some(checked) = waiting(&new, release) {
        return Ok((new, checked));
    }
    if let Some(dir) = program
        .parent()
        .filter(|dir| in_container() && !writable(dir))
    {
        return Err(format!(
            "the server runs in a container whose image holds the program ({} cannot be \
             written): pull the image of the new version and recreate the container",
            dir.display()
        ));
    }
    fetch(release, program, host.launcher.as_deref(), source)?;
    let checked = handover::check(&new).inspect_err(|_| {
        let _ = fs::remove_file(&new);
    })?;
    Ok((new, checked))
}

/// Whether this process runs in a Docker or Podman container.
fn in_container() -> bool {
    cfg!(target_os = "linux")
        && (Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists())
}

/// Whether a file can be created in `dir`.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(".hybrid-update-probe");
    let created = fs::File::create(&probe).is_ok();
    let _ = fs::remove_file(&probe);
    created
}

/// The file names of a release's downloads for this platform: `hybrid-<version>-mc<mc>-<os>-<arch>`.
fn stem(version: &str, minecraft: &str) -> String {
    format!(
        "hybrid-{version}-mc{minecraft}-{}-{}",
        std::env::consts::OS,
        if cfg!(target_arch = "x86") {
            "i686"
        } else {
            std::env::consts::ARCH
        }
    )
}

/// The plugin build (`hybrid-gnu`) of this program's own release, for the static Linux build
/// started from the release's bare binary, which has no `hybrid-gnu` next to it.
#[derive(Debug, Clone)]
pub struct PluginBuild {
    /// Its file in the release: `hybrid-<version>-mc<mc>-linux-<arch>-gnu`.
    pub asset: String,
    /// The release's page.
    pub page: String,
}

/// See [`PluginBuild`].
pub fn plugin_build() -> PluginBuild {
    let (version, minecraft) = (env!("CARGO_PKG_VERSION"), hybrid_data::version::VERSION_ID);
    PluginBuild {
        asset: format!("{}-gnu", stem(version, minecraft)),
        page: format!("{}/tag/v{version}%2Bmc{minecraft}", super::DOWNLOADS),
    }
}

impl PluginBuild {
    /// Downloads it from this program's own release (no other version) to `to`, checked against
    /// the release's `SHA256SUMS`; `to` is removed when that fails.
    pub fn fetch(&self, to: &Path) -> Result<(), String> {
        let (version, minecraft) = (env!("CARGO_PKG_VERSION"), hybrid_data::version::VERSION_ID);
        let source = Source::new();
        let release = super::own_release(version, minecraft, &source)?;
        let result = download_checked(&release, &self.asset, to, &source);
        if result.is_err() {
            let _ = fs::remove_file(to);
        }
        result
    }
}

/// What `new` says when it exists and is `release` (a development build names its tag in its
/// version line, a release none).
fn waiting(new: &Path, release: &Release) -> Option<handover::Checked> {
    if !new.is_file() {
        return None;
    }
    handover::check(new).ok().filter(|checked| {
        let line = &checked.version;
        line.split_whitespace().nth(1) == Some(release.version_text.as_str())
            && match &release.dev {
                Some(tag) => line.contains(tag.as_str()),
                None => !line.contains("dev-"),
            }
    })
}

/// The archive of a development build for this platform: `hybrid-<os>-<arch>.<tar.xz|zip>`.
fn dev_archive() -> String {
    format!(
        "hybrid-{}-{}.{}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if cfg!(windows) { "zip" } else { "tar.xz" }
    )
}

/// Downloads `release` for `program` (started by `launcher`, see [`crate::Host::launcher`]).
fn fetch(
    release: &Release,
    program: &Path,
    launcher: Option<&Path>,
    source: &Source,
) -> Result<(), String> {
    let dir = program
        .parent()
        .ok_or("the server program's folder is unknown")?;
    let stem = stem(&release.version_text, &release.minecraft_text);
    let siblings: Vec<&str> = SIBLINGS
        .into_iter()
        .filter(|name| dir.join(name).is_file())
        .collect();
    // The program the server is started with: a release archive's carries one of its names,
    // the release's bare binary any other.
    let started = launcher.unwrap_or(program);
    let bare = !started
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == BASE || SIBLINGS.contains(&n));
    let archive = match release.dev {
        Some(_) => dev_archive(),
        None => format!("{stem}.tar.xz"),
    };
    if cfg!(target_os = "linux") && !siblings.is_empty() && !bare {
        let mut names = siblings.clone();
        if dir.join(BASE).is_file() {
            names.push(BASE);
        }
        if !program
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| names.contains(&n))
        {
            return Err(format!(
                "{} is not one of the archive's programs; replace it yourself",
                program.display()
            ));
        }
        let files: Vec<_> = names.iter().map(|n| (*n, dir.join(n))).collect();
        return fetch_archive(release, &archive, dir, &files, source);
    }
    let exe = if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.clone()
    };
    if !release_build() && launcher.is_none() {
        return Err(format!(
            "this server program is built from source, not the release's {exe}: it is not \
             replaced. Build the new version yourself, or download it from {} and replace the \
             program",
            release.url
        ));
    }
    let gnu = cfg!(target_os = "linux") && siblings.contains(&GNU);
    if release.dev.is_some() {
        let name = if cfg!(windows) { "hybrid.exe" } else { BASE };
        let mut files = vec![(name, started.to_path_buf())];
        if gnu {
            files.push((GNU, dir.join(GNU)));
        }
        return fetch_archive(release, &archive, dir, &files, source);
    }
    let mut files = vec![(exe, started.to_path_buf())];
    if gnu {
        files.push((format!("{stem}-gnu"), dir.join(GNU)));
    }
    fetch_files(release, &files, source)
}

/// Downloads each `(asset, program)` of `files` as `<program>.new`: all or none.
fn fetch_files(
    release: &Release,
    files: &[(String, PathBuf)],
    source: &Source,
) -> Result<(), String> {
    let mut written = Vec::new();
    let result = files.iter().try_for_each(|(asset, program)| {
        log::info!("Downloading Hybrid {} ({asset})", release.name());
        let new = handover::new_program(program);
        let part = PathBuf::from(format!("{}.part", new.display()));
        download_checked(release, asset, &part, source)
            .and_then(|()| {
                handover::keep_access(program, &part);
                fs::rename(&part, &new).map_err(|e| format!("{}: {e}", new.display()))
            })
            .inspect_err(|_| {
                let _ = fs::remove_file(&part);
            })?;
        written.push(new.clone());
        handover::check(&new).map(|_| ())
    });
    if result.is_err() {
        for new in written {
            let _ = fs::remove_file(new);
        }
    }
    result
}

/// Downloads the file `asset` of `release` to `to`, checked against the release's `SHA256SUMS`.
fn download_checked(
    release: &Release,
    asset: &str,
    to: &Path,
    source: &Source,
) -> Result<(), String> {
    let url = release
        .asset(asset)
        .ok_or_else(|| format!("the release has no {asset}"))?;
    let sums = release
        .asset("SHA256SUMS")
        .ok_or("the release has no SHA256SUMS")?;
    let expected = checksum(sums, asset, source)?;
    let got = download(url, to, source)?;
    if got != expected {
        return Err(format!(
            "{asset} does not match its checksum (SHA-256 {got}, SHA256SUMS {expected})"
        ));
    }
    Ok(())
}

/// Downloads the release archive `asset` and unpacks each `(name, program)` of `files` as
/// `<program>.new` (all or none); `files` holds the server program first.
fn fetch_archive(
    release: &Release,
    asset: &str,
    dir: &Path,
    files: &[(&str, PathBuf)],
    source: &Source,
) -> Result<(), String> {
    log::info!("Downloading Hybrid {} ({asset})", release.name());
    let part = dir.join(format!("{asset}.part"));
    let result =
        download_checked(release, asset, &part, source).and_then(|()| unpack(&part, files));
    let _ = fs::remove_file(&part);
    result?;
    for (_, program) in files {
        let new = handover::new_program(program);
        if let Err(e) = handover::check(&new) {
            for (_, program) in files {
                let _ = fs::remove_file(handover::new_program(program));
            }
            return Err(e);
        }
    }
    Ok(())
}

/// This program is the bare binary of its platform's release: on Linux the static baseline
/// build on 64-bit systems and the glibc build on i686.
fn release_build() -> bool {
    !cfg!(target_os = "linux")
        || (cfg!(any(
            all(target_arch = "x86", target_env = "gnu"),
            all(not(target_arch = "x86"), target_env = "musl")
        )) && !cfg!(target_feature = "avx2"))
}

/// The checksum (hex) `SHA256SUMS` at `url` gives for `name`.
fn checksum(url: &str, name: &str, source: &Source) -> Result<String, String> {
    let sums = super::agent(Duration::from_secs(15), source)
        .get(url)
        .call()
        .and_then(|r| r.read_to_string(MAX_SUMS))
        .map_err(|e| format!("SHA256SUMS: {e}"))?;
    sums.lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .find(|(_, file)| file.trim_start().trim_start_matches('*') == name)
        .map(|(hash, _)| hash.to_ascii_lowercase())
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("SHA256SUMS names no checksum of {name}"))
}

/// Downloads `url` to `to`; returns its SHA-256 (hex).
fn download(url: &str, to: &Path, source: &Source) -> Result<String, String> {
    let mut file = std::io::BufWriter::with_capacity(
        256 * 1024,
        fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?,
    );
    let mut body = super::agent(Duration::from_secs(60), source)
        .get(url)
        .call()
        .map_err(|e| e.to_string())?
        .into_reader(MAX_FILE);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        let Some(chunk) = buf.get(..n).filter(|c| !c.is_empty()) else {
            break;
        };
        hasher.update(chunk);
        file.write_all(chunk)
            .map_err(|e| format!("{}: {e}", to.display()))?;
    }
    file.flush().map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut hex, b| {
            use std::fmt::Write as _;
            let _ = write!(hex, "{b:02x}");
            hex
        }))
}

/// Unpacks each `(name, program)` of `files` from the release archive `archive` (`.tar.xz`, or
/// `.zip` on Windows) as `<program>.new`, with the access of `program`.
fn unpack(archive: &Path, files: &[(&str, PathBuf)]) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let written = if archive.extension().is_some_and(|e| e == "zip") {
        extract_zip(file, files)
    } else {
        unxz(file, files)
    };
    let result = written.and_then(|written| {
        if written.len() == files.len() {
            Ok(())
        } else {
            let names: Vec<&str> = files.iter().map(|(name, _)| *name).collect();
            Err(format!("the archive lacks one of {}", names.join(", ")))
        }
    });
    for (_, program) in files {
        let new = handover::new_program(program);
        let part = PathBuf::from(format!("{}.part", new.display()));
        if result.is_ok() {
            fs::rename(&part, &new).map_err(|e| format!("{}: {e}", new.display()))?;
        } else {
            let _ = fs::remove_file(part);
        }
    }
    result
}

/// Unpacks the `.tar.xz` `file`: one thread decompresses, this one writes. Returns the names
/// written.
fn unxz(file: fs::File, files: &[(&str, PathBuf)]) -> Result<Vec<String>, String> {
    let (reader, mut writer) = std::io::pipe().map_err(|e| e.to_string())?;
    let unxz = hybrid_platform::thread::named("Update unpack".to_owned())
        .spawn(move || {
            let mut input = std::io::BufReader::new(file);
            lzma_rs::xz_decompress(&mut input, &mut writer).map_err(|e| e.to_string())
        })
        .map_err(|e| e.to_string())?;
    // The reader is closed at the end of this block, so a decoder still writing stops.
    let (written, drained) = {
        let mut reader = reader;
        let written = extract(&mut reader, files);
        // Read to the end so the decoder finishes (and checks the archive's own checksum).
        let drained = written
            .as_ref()
            .ok()
            .map(|_| std::io::copy(&mut reader, &mut std::io::sink()));
        (written, drained)
    };
    let unxz_result = unxz
        .join()
        .unwrap_or_else(|_| Err("the unpacking thread panicked".to_owned()));
    let written = written?;
    if let Some(Err(e)) = drained {
        return Err(e.to_string());
    }
    unxz_result?;
    Ok(written)
}

/// The `(name, program)` of `files` that the archive entry `path` is.
fn wanted<'a>(path: &Path, files: &'a [(&str, PathBuf)]) -> Option<&'a (&'a str, PathBuf)> {
    let name = path.file_name()?.to_str()?;
    files.iter().find(|(wanted, _)| *wanted == name)
}

/// Writes `entry` (the file `name` of the archive) to `<program>.new.part`.
fn write_part(entry: &mut impl Read, program: &Path) -> Result<(), String> {
    let new = handover::new_program(program);
    let part = PathBuf::from(format!("{}.part", new.display()));
    let mut out = fs::File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    std::io::copy(entry, &mut out).map_err(|e| format!("{}: {e}", part.display()))?;
    out.sync_all()
        .map_err(|e| format!("{}: {e}", part.display()))?;
    handover::keep_access(program, &part);
    Ok(())
}

/// Writes the files of the tar stream `tar` named in `files`; returns the names written.
fn extract(tar: &mut impl Read, files: &[(&str, PathBuf)]) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    let mut archive = tar::Archive::new(tar);
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let Some((name, program)) = wanted(&path, files) else {
            continue;
        };
        if written.iter().any(|w| w == name) {
            continue;
        }
        write_part(&mut entry, program)?;
        written.push((*name).to_owned());
    }
    Ok(written)
}

/// Writes the files of the zip `file` named in `files`; returns the names written.
fn extract_zip(file: fs::File, files: &[(&str, PathBuf)]) -> Result<Vec<String>, String> {
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut written = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(path) = entry.enclosed_name().filter(|_| entry.is_file()) else {
            continue;
        };
        let Some((name, program)) = wanted(&path, files) else {
            continue;
        };
        if written.iter().any(|w| w == name) {
            continue;
        }
        write_part(&mut entry, program)?;
        written.push((*name).to_owned());
    }
    Ok(written)
}
