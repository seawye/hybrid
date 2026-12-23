//! `/hybrid update`'s decisions against a test release list served over plain HTTP, as
//! `HYBRID_TEST_RELEASES_URL` would: the newest, a newer release, a development build,
//! a program built from source, a checksum that does not match and a development build the
//! beta channel passes over.

#![allow(
    clippy::panic,
    reason = "the test helpers fail the test that calls them"
)]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_config::UpdateChannel;
use sha2::{Digest, Sha256};

use super::{Manual, Outcome, Source, update_now};

/// A version newer than every real one.
const NEWER: &str = "99.0.0";

/// Serves `files` (path → body) on `listener` until the test process ends.
fn serve(listener: TcpListener, files: HashMap<String, Vec<u8>>) {
    let spawned = hybrid_platform::thread::named("Test releases".to_owned()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let mut header = String::new();
            while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                header.clear();
            }
            let path = line.split_whitespace().nth(1).unwrap_or_default();
            let (status, body) = match files.get(path) {
                Some(body) => ("200 OK", body.as_slice()),
                None => ("404 Not Found", &b""[..]),
            };
            let mut out = &stream;
            let _ = write!(
                out,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = out.write_all(body);
        }
    });
    spawned.unwrap_or_else(|e| panic!("{e}"));
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
}

/// A program that answers `version` like Hybrid `version` (with `extra` after the commit).
fn program(version: &str, extra: &str) -> Vec<u8> {
    format!(
        "#!/bin/sh\necho 'Hybrid {version} (Minecraft {}, 0000000{extra})'\n",
        hybrid_data::version::VERSION_ID
    )
    .into_bytes()
}

/// A release list with one entry, served locally: `tag`, its `notes` and `assets` (name →
/// body), with a `SHA256SUMS` over them (`bad_sums`: a wrong checksum).
fn release_list(tag: &str, notes: &str, assets: &[(&str, Vec<u8>)], bad_sums: bool) -> Source {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("bind: {e}"));
    let url = format!(
        "http://{}",
        listener.local_addr().unwrap_or_else(|e| panic!("{e}"))
    );
    let mut files = HashMap::new();
    let mut sums = String::new();
    let mut listed = Vec::new();
    for (name, body) in assets {
        let hash = if bad_sums {
            "0".repeat(64)
        } else {
            sha256(body)
        };
        let _ = writeln!(sums, "{hash}  {name}");
        files.insert(format!("/{name}"), body.clone());
        listed.push(serde_json::json!({
            "name": name, "browser_download_url": format!("{url}/{name}"),
        }));
    }
    files.insert("/SHA256SUMS".to_owned(), sums.into_bytes());
    listed.push(serde_json::json!({
        "name": "SHA256SUMS", "browser_download_url": format!("{url}/SHA256SUMS"),
    }));
    let list = serde_json::json!([{
        "tag_name": tag,
        "html_url": format!("{url}/page"),
        "published_at": "2999-01-01T00:00:00Z",
        "body": notes,
        "assets": listed,
    }]);
    files.insert("/list".to_owned(), list.to_string().into_bytes());
    serve(listener, files);
    Source {
        list: format!("{url}/list"),
        https_only: false,
    }
}

/// A server program in a fresh folder; `release`: started like the release's own binary (a
/// launcher is known, so the build check passes).
fn host(dir: &Path, release: bool) -> (Manual, PathBuf) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
    let path = dir.join("server-program");
    std::fs::write(&path, program("0.0.1", "")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| panic!("{e}"));
    let manual = Manual {
        host: Arc::new(crate::Host {
            program: Some(path.clone()),
            launcher: release.then(|| path.clone()),
        }),
        downloading: Arc::default(),
    };
    (manual, path)
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("hybrid-update-{}-{name}", std::process::id()))
}

/// The release binary's name for `version`.
fn bare(version: &str) -> String {
    format!(
        "hybrid-{version}-mc{}-{}-{}",
        hybrid_data::version::VERSION_ID,
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

fn release_tag(version: &str) -> String {
    format!("v{version}+mc{}", hybrid_data::version::VERSION_ID)
}

#[test]
fn newest_when_nothing_is_newer() {
    let old = "0.0.1";
    let source = release_list(&release_tag(old), "", &[], false);
    let (manual, _) = host(&scratch("newest"), true);
    let (outcome, other) = update_now(&manual, UpdateChannel::Beta, &source);
    assert!(matches!(outcome, Outcome::Newest), "{outcome:?}");
    assert!(other.is_none());
}

#[test]
fn a_newer_release_is_downloaded_verified_and_checked() {
    let name = bare(NEWER);
    let assets = [(name.as_str(), program(NEWER, ""))];
    let source = release_list(&release_tag(NEWER), "", &assets, false);
    let dir = scratch("newer");
    let (manual, path) = host(&dir, true);
    let (outcome, _) = update_now(&manual, UpdateChannel::Beta, &source);
    let Outcome::Ready {
        found,
        new,
        checked,
    } = outcome
    else {
        panic!("{outcome:?}");
    };
    assert_eq!(found.name, NEWER);
    assert!(!found.dev);
    assert_eq!(new, dir.join("server-program.new"));
    assert!(checked.version.starts_with(&format!("Hybrid {NEWER} ")));
    // The running program is untouched; the new one has its access.
    assert!(std::fs::read_to_string(&path).is_ok_and(|p| p.contains("0.0.1")));
    let mode = std::fs::metadata(&new).map(|m| m.permissions().mode() & 0o777);
    assert_eq!(mode.ok(), Some(0o755));
    // Asked again, the waiting program is taken as it is.
    let (again, _) = update_now(&manual, UpdateChannel::Beta, &source);
    assert!(matches!(again, Outcome::Ready { .. }), "{again:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_program_built_from_source_is_not_replaced() {
    let name = bare(NEWER);
    let assets = [(name.as_str(), program(NEWER, ""))];
    let source = release_list(&release_tag(NEWER), "", &assets, false);
    let dir = scratch("self-built");
    let (manual, _) = host(&dir, false);
    let (outcome, _) = update_now(&manual, UpdateChannel::Beta, &source);
    let Outcome::Failed { found, why } = outcome else {
        panic!("{outcome:?}");
    };
    // Test binaries are glibc builds, which no release ships as its single program.
    assert!(why.contains("built from source"), "{why}");
    assert_eq!(found.map(|f| f.name), Some(NEWER.to_owned()));
    assert!(!dir.join("server-program.new").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wrong_checksum_leaves_nothing_behind() {
    let name = bare(NEWER);
    let assets = [(name.as_str(), program(NEWER, ""))];
    let source = release_list(&release_tag(NEWER), "", &assets, true);
    let dir = scratch("checksum");
    let (manual, _) = host(&dir, true);
    let (outcome, _) = update_now(&manual, UpdateChannel::Beta, &source);
    let Outcome::Failed { why, .. } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(why.contains("does not match its checksum"), "{why}");
    let left: Vec<_> = std::fs::read_dir(&dir)
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert_eq!(left, ["server-program"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A development build's archive (`hybrid-<os>-<arch>.tar.xz`) with `hybrid` in a folder.
fn dev_archive(body: &[u8]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(body.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    tar.append_data(&mut header, "hybrid-dev/hybrid", body)
        .unwrap_or_else(|e| panic!("{e}"));
    let tar = tar.into_inner().unwrap_or_else(|e| panic!("{e}"));
    let mut xz = Vec::new();
    lzma_rs::xz_compress(&mut tar.as_slice(), &mut xz).unwrap_or_else(|e| panic!("{e}"));
    xz
}

#[test]
fn development_builds_only_on_the_dev_channel() {
    let tag = "dev-29991231-2359";
    let notes = format!(
        "Server: 0000000\nVersion: {NEWER}+mc{}\n",
        hybrid_data::version::VERSION_ID
    );
    let archive = format!(
        "hybrid-{}-{}.tar.xz",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let assets = [(
        archive.as_str(),
        dev_archive(&program(NEWER, ", dev-29991231-2359")),
    )];
    let source = release_list(tag, &notes, &assets, false);
    let dir = scratch("dev");
    let (manual, _) = host(&dir, true);
    // The beta channel (and the release channel) pass the dev tag over.
    for channel in [UpdateChannel::Release, UpdateChannel::Beta] {
        let (outcome, _) = update_now(&manual, channel, &source);
        assert!(
            matches!(outcome, Outcome::Newest),
            "{channel:?}: {outcome:?}"
        );
    }
    let (outcome, _) = update_now(&manual, UpdateChannel::Dev, &source);
    let Outcome::Ready { found, checked, .. } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(found.dev);
    assert_eq!(found.name, format!("development build {tag} ({NEWER})"));
    assert!(checked.version.contains(tag), "{}", checked.version);
    let _ = std::fs::remove_dir_all(&dir);
}
