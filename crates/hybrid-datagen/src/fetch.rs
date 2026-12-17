//! Downloads of the build scripts and xtask with the system `curl`. An HTTP client crate here
//! would be compiled a second time for every build script that uses this crate, at the start of
//! every cold build.
//!
//! Neither a dropped connection nor a rate limit (HTTP 429 while many builds start at once) may
//! fail a build: a transient failure (no answer, 408, 425, 429, 5xx) is retried for several
//! minutes with a jittered, growing wait, at least as long as the server's `Retry-After` asks,
//! and an artifact with mirrors (Maven Central) is fetched from the next mirror on each try. Any
//! other answer drops that URL at once. Every caller checks the pinned checksum of what it got.
//!
//! Kept apart from `vanilla.rs`: a change here makes no new cache entries (`cache::PIPELINE`).

use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;

use crate::Result;
use crate::vanilla::progress;

/// Maven Central and its mirror on Google Cloud Storage (same paths and files).
const MAVEN_CENTRAL: &[&str] = &[
    "https://repo1.maven.org/maven2",
    "https://maven-central.storage-download.googleapis.com/maven2",
];

/// Tries per download, over all of its URLs.
const ATTEMPTS: usize = 10;
/// The first wait after a transient failure; it doubles up to [`MAX_WAIT`]. With the jitter
/// (half to all of it) the tries span about four to eight minutes.
const FIRST_WAIT: Duration = Duration::from_secs(2);
const MAX_WAIT: Duration = Duration::from_secs(120);
/// The longest `Retry-After` that is honoured.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(600);

/// The URLs of `path` (e.g. `org/ow2/asm/asm/9.9.1/asm-9.9.1.jar`) on Maven Central's mirrors.
pub fn maven_central(path: &str) -> Vec<String> {
    MAVEN_CENTRAL
        .iter()
        .map(|m| format!("{m}/{path}"))
        .collect()
}

/// Fetches JSON.
pub fn http_json(url: &str) -> Result<Value> {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let tmp = std::env::temp_dir().join(format!(
        "hybrid-fetch-{}-{}.json",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    ));
    let body = fetch(&[url], &tmp)
        .and_then(|()| std::fs::read(&tmp).map_err(|e| format!("{}: {e}", tmp.display())));
    let _ = std::fs::remove_file(&tmp);
    serde_json::from_slice(&body?).map_err(|e| format!("{url}: {e}"))
}

/// Downloads `url` to `to` (through `<to>.part`, renamed when complete).
pub fn download(url: &str, to: &Path) -> Result<()> {
    download_any(&[url], to)
}

/// Downloads the same file from the first of `urls` that answers (mirrors).
pub fn download_any<S: AsRef<str>>(urls: &[S], to: &Path) -> Result<()> {
    let tmp = to.with_extension("part");
    let urls: Vec<&str> = urls.iter().map(AsRef::as_ref).collect();
    fetch(&urls, &tmp)?;
    std::fs::rename(&tmp, to).map_err(|e| format!("{}: {e}", to.display()))
}

/// A failed try.
struct Failure {
    message: String,
    /// Worth trying again (no answer, 408, 425, 429, 5xx).
    transient: bool,
    /// The server's `Retry-After`, in seconds.
    retry_after: Option<Duration>,
}

/// Fetches one of `urls` into `to`, retried as the module documentation says.
fn fetch(urls: &[&str], to: &Path) -> Result<()> {
    let mut usable: Vec<&str> = urls.to_vec();
    let mut wait = FIRST_WAIT;
    let mut attempt: usize = 0;
    loop {
        let Some(&url) = usable.get(attempt % usable.len().max(1)) else {
            return Err("nothing to download".to_owned());
        };
        let failure = match curl(url, to) {
            Ok(()) => return Ok(()),
            Err(failure) => failure,
        };
        attempt += 1;
        if !failure.transient {
            usable.retain(|u| *u != url);
        }
        if usable.is_empty() || attempt >= ATTEMPTS {
            return Err(failure.message);
        }
        if !failure.transient {
            continue;
        }
        let pause = jitter(wait).max(failure.retry_after.unwrap_or_default().min(MAX_RETRY_AFTER));
        progress(&format!(
            "{}; trying again in {pause:.0?} ({attempt}/{ATTEMPTS})",
            failure.message
        ));
        std::thread::sleep(pause);
        wait = (wait * 2).min(MAX_WAIT);
    }
}

/// Half to all of `wait`, at random, so builds that failed together do not retry together.
fn jitter(wait: Duration) -> Duration {
    let random = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    let half = wait / 2;
    let span = u64::try_from(half.as_millis()).unwrap_or(u64::MAX).max(1);
    half + Duration::from_millis(random % span)
}

/// One try: `url` (following redirects) into `to`, with a connect timeout and an abort when the
/// transfer stalls, so a hung connection becomes a retry instead of a stuck build.
fn curl(url: &str, to: &Path) -> std::result::Result<(), Failure> {
    let headers = header_file(to);
    let out = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args([
            "--connect-timeout",
            "30",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
        ])
        .args(["--write-out", "%{http_code}"])
        .arg("--dump-header")
        .arg(&headers)
        .arg("--output")
        .arg(to)
        .arg(url)
        .output();
    let retry_after = std::fs::read_to_string(&headers)
        .ok()
        .and_then(|h| retry_after(&h));
    let _ = std::fs::remove_file(&headers);
    let out = out.map_err(|e| Failure {
        message: format!("curl (needed to download {url}): {e}"),
        transient: false,
        retry_after: None,
    })?;
    if out.status.success() {
        return Ok(());
    }
    let status: u16 = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .unwrap_or(0);
    Err(Failure {
        message: format!(
            "{url}: curl failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        transient: matches!(status, 0 | 408 | 425 | 429 | 500..=599),
        retry_after,
    })
}

/// `<to>.headers`.
fn header_file(to: &Path) -> PathBuf {
    let mut name = to.as_os_str().to_owned();
    name.push(".headers");
    PathBuf::from(name)
}

/// The `Retry-After` (in seconds) of the last response in curl's header dump.
fn retry_after(headers: &str) -> Option<Duration> {
    let mut found = None;
    for line in headers.lines() {
        if line.starts_with("HTTP/") {
            found = None;
        } else if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("retry-after")
        {
            found = value.trim().parse().ok().map(Duration::from_secs);
        }
    }
    found
}
