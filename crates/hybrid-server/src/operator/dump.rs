//! `/hybrid dump`: one zip for bug reports in `dumps/`, written in the background. It holds
//! the version, the system, the tick times, the worlds, the plugins and threads, the
//! configuration files with every secret (passwords, secrets, tokens, keys) replaced by
//! `<redacted>`, and the end of the log with IP addresses masked. Nothing is uploaded.

use hybrid_platform::time::UNIX_EPOCH;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::server::Server;

/// The folder of the dumps, in the server folder.
pub(crate) const DIR: &str = "dumps";

/// Lines of the log a dump keeps.
const LOG_LINES: usize = 5000;

/// The redacted value.
const REDACTED: &str = "<redacted>";

/// Whether a configuration key holds a secret.
fn is_secret(key: &str, secrets: &[&str]) -> bool {
    let key = key.trim().trim_matches('"').to_ascii_lowercase();
    let last = key.rsplit('.').next().unwrap_or(&key);
    secrets.contains(&last)
        || ["password", "secret", "token", "key"]
            .iter()
            .any(|word| last.contains(word))
}

/// A configuration file (`key = value` or `key=value` lines) with the values of secret keys
/// redacted; a redacted multi-line array is dropped up to its end.
pub(crate) fn redact_config(text: &str, secrets: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut skipping_array = false;
    for line in text.lines() {
        if skipping_array {
            if line.contains(']') {
                skipping_array = false;
            }
            continue;
        }
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
            && is_secret(key, secrets)
            && !value.trim().is_empty()
        {
            let value = value.trim();
            if value.starts_with('[') && !value.contains(']') {
                skipping_array = true;
            }
            let _ = writeln!(out, "{}= {REDACTED}", key.trim_end().to_owned() + " ");
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// IPv4 addresses (and the first part of IPv6 ones in `/…` form) masked.
pub(crate) fn mask_ips(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let mut groups = 0;
        let mut j = i;
        while groups < 4 {
            let digits = bytes[j..].iter().take_while(|b| b.is_ascii_digit()).count();
            if digits == 0 || digits > 3 {
                break;
            }
            j += digits;
            groups += 1;
            if groups < 4 {
                if bytes.get(j) == Some(&b'.') {
                    j += 1;
                } else {
                    break;
                }
            }
        }
        let boundary = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        if groups == 4 && boundary {
            out.push_str("x.x.x.x");
            i = j;
        } else {
            let ch = line[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// What the server tells a dump; the rest is read in the background.
struct Facts {
    dir: PathBuf,
    summary: String,
    secrets: Vec<&'static str>,
}

/// The server's part, on the server thread.
fn facts(server: &Server) -> Facts {
    let frame = std::sync::Arc::clone(server.frame());
    let global = server.global();
    let mut s = String::new();
    let _ = writeln!(s, "Version: {}", global.edge.version);
    let _ = writeln!(s, "Profile: {:?}", server.config().profile);
    let limits = server.limits();
    let _ = writeln!(
        s,
        "Cores: {:.1}, memory limit: {}",
        limits.cpu,
        limits
            .memory
            .map_or_else(|| "none".to_owned(), crate::diagnostics::bytes)
    );
    let _ = writeln!(
        s,
        "Available parallelism: {}",
        hybrid_platform::thread::cores().map_or(0, std::num::NonZero::get)
    );
    {
        let times = global
            .ticking
            .tick_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (label, ticks) in [("5s", 100), ("1m", 1200), ("5m", 6000)] {
            if let Some(w) = times.window(ticks) {
                let _ = writeln!(
                    s,
                    "Ticks {label}: {:.2} TPS, mean {:.1} ms, p95 {:.1} ms, max {:.1} ms",
                    w.tps, w.mean, w.p95, w.max
                );
            }
        }
    }
    let _ = writeln!(s, "Players online: {}", global.roster.players.count());
    let _ = writeln!(s, "\nWorlds:");
    for (world, name, kind) in global.world.dimensions.iter() {
        let loaded = global.world.dimensions.is_loaded(world);
        let _ = writeln!(
            s,
            "  {name} ({kind}){}",
            if loaded { "" } else { ", not loaded" }
        );
    }
    let _ = writeln!(s, "\nPlugins:");
    for p in global.plugin.plugins.list() {
        let _ = writeln!(
            s,
            "  {}{} {} ({})",
            p.group.map(|g| format!("[{g}] ")).unwrap_or_default(),
            p.name,
            p.version,
            if p.enabled { "enabled" } else { "disabled" }
        );
    }
    let jobs = frame.operator.pregen.list();
    if !jobs.is_empty() {
        let _ = writeln!(s, "\nPregeneration:");
        for job in jobs {
            let _ = writeln!(s, "  {}", super::pregen::progress_text(&job));
        }
    }
    Facts {
        dir: frame.operator.dir().to_owned(),
        summary: s,
        secrets: <hybrid_config::ServerRules as hybrid_config::RuleSet>::RULES
            .iter()
            .filter(|r| r.secret)
            .map(|r| r.key.rsplit('.').next().unwrap_or(r.key))
            .collect(),
    }
}

/// The threads of the process by name (Linux).
fn threads() -> String {
    let mut names: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    if let Ok(tasks) = hybrid_platform::fs::read_dir("/proc/self/task") {
        for task in tasks.flatten() {
            let name = hybrid_platform::fs::read_to_string(task.path().join("comm"))
                .unwrap_or_default();
            *names.entry(name.trim().to_owned()).or_default() += 1;
        }
    }
    let mut s = String::new();
    for (name, count) in names {
        let _ = writeln!(s, "{count:5}  {name}");
    }
    s
}

fn os_release() -> String {
    hybrid_platform::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines().find_map(|l| {
                l.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_owned())
            })
        })
        .unwrap_or_else(|| std::env::consts::OS.to_owned())
}

/// The last lines of `logs/latest.log` with IP addresses masked.
fn log_tail(dir: &Path) -> Option<String> {
    let text = hybrid_platform::fs::read_to_string(dir.join("logs").join("latest.log")).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(LOG_LINES);
    let mut out = String::new();
    for line in &lines[from..] {
        out.push_str(&mask_ips(line));
        out.push('\n');
    }
    Some(out)
}

fn write_zip(path: &Path, files: &[(&str, String)]) -> std::io::Result<()> {
    let tmp = path.with_extension("zip.tmp");
    let result = (|| {
        let mut zip = ZipWriter::new(std::io::BufWriter::new(
            hybrid_platform::fs::File::create(&tmp)?,
        ));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, text) in files {
            zip.start_file(*name, options)
                .map_err(std::io::Error::other)?;
            zip.write_all(text.as_bytes())?;
        }
        zip.finish().map_err(std::io::Error::other)?.flush()
    })();
    if let Err(e) = result {
        let _ = hybrid_platform::fs::remove_file(&tmp);
        return Err(e);
    }
    hybrid_platform::fs::rename(&tmp, path)
}

/// Writes a dump in the background; `then` gets its file or the error.
pub(crate) fn create(server: &Server, then: impl FnOnce(Result<PathBuf, String>) + Send + 'static) {
    let facts = facts(server);
    // Shared with the thread, so that the sender also hears when it cannot start.
    let then = std::sync::Arc::new(std::sync::Mutex::new(Some(then)));
    let in_thread = std::sync::Arc::clone(&then);
    let take = |slot: &std::sync::Mutex<Option<_>>| {
        slot.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    };
    let spawned = hybrid_platform::thread::named("Dump".to_owned()).spawn(move || {
        if let Some(then) = take(&in_thread) {
            then(write(&facts));
        }
    });
    if let Err(e) = spawned {
        log::error!("Cannot start the dump thread: {e}");
        if let Some(then) = take(&then) {
            then(Err(format!("cannot start the dump thread: {e}")));
        }
    }
}

fn write(facts: &Facts) -> Result<PathBuf, String> {
    let dir = &facts.dir;
    let now = hybrid_platform::time::wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, mo, d, h, mi, s) = hybrid_base::date::utc(now);
    let folder = dir.join(DIR);
    hybrid_platform::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(format!(
        "dump-{y:04}-{mo:02}-{d:02}_{h:02}-{mi:02}-{s:02}.zip"
    ));
    let mut summary = facts.summary.clone();
    let _ = writeln!(
        summary,
        "\nSystem: {}, {}",
        os_release(),
        std::env::consts::ARCH
    );
    let mut files: Vec<(&str, String)> = vec![("summary.txt", summary), ("threads.txt", threads())];
    for (name, file) in [
        ("hybrid.toml", hybrid_config::HYBRID_FILE),
        ("server.properties", "server.properties"),
    ] {
        if let Ok(text) = hybrid_platform::fs::read_to_string(dir.join(file)) {
            files.push((name, redact_config(&text, &facts.secrets)));
        }
    }
    if let Some(log) = log_tail(dir) {
        files.push(("latest.log", log));
    }
    write_zip(&path, &files).map_err(|e| e.to_string())?;
    log::info!("Wrote the dump {}", path.display());
    Ok(path)
}
