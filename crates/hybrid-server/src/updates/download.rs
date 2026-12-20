//! `updates.auto-update`: downloads a release for this platform, verifies it against the
//! release's `SHA256SUMS` and puts it next to the server program as `<name>.new`, where the
//! next start or restart picks it up (`hybrid` swaps it in, keeping `<name>.old`). A
//! single program gets the release's bare binary (on Linux with the bare `hybrid-gnu`
//! when one lies next to it); a Linux archive install (`hybrid`, `hybrid-gnu`,
//! `hybrid-x86-64-v3`) gets every build of the release archive.
//!
//! Also fetches the plugin build of this program's own release for the static Linux build
//! ([`plugin_build`]).

use hybrid_platform::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use hybrid_net::handover;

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

/// Downloads `release` unless it already waits as `<program>.new` (the program of `host`, see
/// [`crate::Host::program`]).
pub(super) fn update(release: &Release, host: &crate::Host) {
    let Some(program) = host.program.as_deref() else {
        log::warn!(
            "Cannot update automatically: the server program's path is unknown (or the \
             server is embedded)"
        );
        return;
    };
    let new = handover::new_program(program);
    if waiting(&new, release) {
        return;
    }
    match fetch(release, program, host.launcher.as_deref()) {
        Ok(()) => {
            let when = if host.hands_over() {
                "on the next restart, or now with /hybrid restart update"
            } else {
                "on the next start"
            };
            log::info!(
                "Hybrid {} is downloaded and checked ({}); it is used {when}",
                release.version_text,
                new.display()
            );
        }
        Err(e) => log::warn!("Cannot download Hybrid {}: {e}", release.version_text),
    }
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
    let (version, minecraft) = (
        env!("CARGO_PKG_VERSION"),
        hybrid_data::version::VERSION_ID,
    );
    PluginBuild {
        asset: format!("{}-gnu", stem(version, minecraft)),
        page: format!("{}/tag/v{version}%2Bmc{minecraft}", super::DOWNLOADS),
    }
}

impl PluginBuild {
    /// Downloads it from this program's own release (no other version) to `to`, checked against
    /// the release's `SHA256SUMS`; `to` is removed when that fails.
    pub fn fetch(&self, to: &Path) -> Result<(), String> {
        let (version, minecraft) = (
            env!("CARGO_PKG_VERSION"),
            hybrid_data::version::VERSION_ID,
        );
        let release = super::own_release(version, minecraft)?;
        let result = download_checked(&release, &self.asset, to);
        if result.is_err() {
            let _ = fs::remove_file(to);
        }
        result
    }
}

/// `new` exists and is `release`.
fn waiting(new: &Path, release: &Release) -> bool {
    new.is_file()
        && handover::check(new).is_ok_and(|checked| {
            checked.version.split_whitespace().nth(1) == Some(release.version_text.as_str())
        })
}

/// Downloads `release` for `program` (started by `launcher`, see [`crate::Host::launcher`]).
fn fetch(release: &Release, program: &Path, launcher: Option<&Path>) -> Result<(), String> {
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
    let archive = cfg!(target_os = "linux") && !siblings.is_empty() && !bare;
    if archive {
        return fetch_archive(release, &format!("{stem}.tar.xz"), dir, program, &siblings);
    }
    let asset = if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.clone()
    };
    if !release_build() && launcher.is_none() {
        return Err(format!(
            "this server program is not the release's {asset}; replace it yourself"
        ));
    }
    let mut files = vec![(asset, started.to_path_buf())];
    if cfg!(target_os = "linux") && siblings.contains(&GNU) {
        files.push((format!("{stem}-gnu"), dir.join(GNU)));
    }
    fetch_files(release, &files)
}

/// Downloads each `(asset, program)` of `files` as `<program>.new`: all or none.
fn fetch_files(release: &Release, files: &[(String, PathBuf)]) -> Result<(), String> {
    let mut written = Vec::new();
    let result = files.iter().try_for_each(|(asset, program)| {
        log::info!("Downloading Hybrid {} ({asset})", release.version_text);
        let new = handover::new_program(program);
        let part = PathBuf::from(format!("{}.part", new.display()));
        download_checked(release, asset, &part)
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
fn download_checked(release: &Release, asset: &str, to: &Path) -> Result<(), String> {
    let url = release
        .asset(asset)
        .ok_or_else(|| format!("the release has no {asset}"))?;
    let sums = release
        .asset("SHA256SUMS")
        .ok_or("the release has no SHA256SUMS")?;
    let expected = checksum(sums, asset)?;
    let got = download(url, to)?;
    if got != expected {
        return Err(format!(
            "{asset} does not match its checksum (SHA-256 {got}, SHA256SUMS {expected})"
        ));
    }
    Ok(())
}

/// Downloads the release archive `asset` and unpacks the builds `dir` holds as `<name>.new`.
fn fetch_archive(
    release: &Release,
    asset: &str,
    dir: &Path,
    program: &Path,
    siblings: &[&str],
) -> Result<(), String> {
    log::info!("Downloading Hybrid {} ({asset})", release.version_text);
    let part = dir.join(format!("{asset}.part"));
    let result = download_checked(release, asset, &part)
        .and_then(|()| unpack(&part, dir, program, siblings));
    let _ = fs::remove_file(&part);
    result?;
    let new = handover::new_program(program);
    if let Err(e) = handover::check(&new) {
        let _ = fs::remove_file(&new);
        return Err(e);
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
fn checksum(url: &str, name: &str) -> Result<String, String> {
    let sums = super::agent(Duration::from_secs(15))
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
fn download(url: &str, to: &Path) -> Result<String, String> {
    let mut file = std::io::BufWriter::with_capacity(
        256 * 1024,
        fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?,
    );
    let mut body = super::agent(Duration::from_secs(60))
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

/// Unpacks the builds of the release archive `archive` that `dir` holds (`hybrid` and
/// `siblings`) as `<name>.new`; `program` must be one of them.
#[cfg(target_os = "linux")]
fn unpack(archive: &Path, dir: &Path, program: &Path, siblings: &[&str]) -> Result<(), String> {
    let mut names: Vec<&str> = siblings.to_vec();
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
    let file = fs::File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let (reader, mut writer) = std::io::pipe().map_err(|e| e.to_string())?;
    let unxz = hybrid_platform::thread::named("Update unpack".to_owned())
        .spawn(move || {
            let mut input = std::io::BufReader::new(file);
            lzma_rs::xz_decompress(&mut input, &mut writer).map_err(|e| e.to_string())
        })
        .map_err(|e| e.to_string())?;
    let mut reader = reader;
    let written = extract(&mut reader, dir, &names);
    // Read to the end so the decoder finishes (and checks the archive's own checksum).
    let drained = written
        .as_ref()
        .ok()
        .map(|_| std::io::copy(&mut reader, &mut std::io::sink()));
    drop(reader);
    let unxz_result = unxz
        .join()
        .unwrap_or_else(|_| Err("the unpacking thread panicked".to_owned()));
    let result = written.and_then(|written| {
        if let Some(Err(e)) = drained {
            return Err(e.to_string());
        }
        unxz_result?;
        if written.len() != names.len() {
            return Err(format!("the archive lacks one of {}", names.join(", ")));
        }
        Ok(written)
    });
    for name in &names {
        let part = dir.join(format!("{name}.new.part"));
        if result.is_ok() {
            let new = dir.join(format!("{name}.new"));
            fs::rename(&part, &new).map_err(|e| format!("{}: {e}", new.display()))?;
        } else {
            let _ = fs::remove_file(part);
        }
    }
    result.map(|_| ())
}

#[cfg(not(target_os = "linux"))]
fn unpack(_archive: &Path, _dir: &Path, _program: &Path, _siblings: &[&str]) -> Result<(), String> {
    Err("release archives are unpacked only on Linux".to_owned())
}

/// Writes the files of the tar stream `tar` named in `names` to `<dir>/<name>.new.part`;
/// returns the names written.
#[cfg(target_os = "linux")]
fn extract(tar: &mut impl Read, dir: &Path, names: &[&str]) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    let mut archive = tar::Archive::new(tar);
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(|e| e.to_string())?;
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| names.contains(n))
            .map(str::to_owned)
        else {
            continue;
        };
        if written.contains(&name) {
            continue;
        }
        let part = dir.join(format!("{name}.new.part"));
        let mut out = fs::File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("{}: {e}", part.display()))?;
        out.sync_all()
            .map_err(|e| format!("{}: {e}", part.display()))?;
        handover::keep_access(&dir.join(&name), &part);
        written.push(name);
    }
    Ok(written)
}
