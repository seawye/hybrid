//! The A/B queue: one first-come-first-served queue over all A/B machines for every
//! `cargo xtask ab` of the team (one directory, `HYBRID_AB_QUEUE`, default
//! `~/.local/state/hybrid-ab`, which all members of the container share). A pair joins it
//! once both builds are done (the queue never waits for a build) and leaves it when it ends.
//! Only the earliest waiting pair that may use a machine asks for that machine's benchmark lock,
//! so the next free machine takes the next pair; a pair waits for all its machines at once and
//! keeps the first one granted. The machines' own lock (`hybrid-bench lock`) stays the
//! guard against everything outside the queue (the nightly series, `xtask bench`).
//!
//! An entry is a file `jobs/<ns>-<pid>.json`; an entry whose process is gone is dropped by the
//! next reader. `history.jsonl` keeps how long finished pairs measured, for the estimated start
//! that `cargo xtask ab status` shows.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::Result;
use crate::devenv::ab_hosts;

/// Estimated measuring time of a pair without history for its kind.
fn default_estimate(kind: &str) -> Duration {
    Duration::from_mins(match kind {
        "pregen" => 25,
        "micro" => 10,
        "bench" => 45,
        _ => 30,
    })
}

/// The time assumed for a lock holder outside the queue (its end is unknown).
const UNKNOWN_HOLDER: Duration = Duration::from_mins(30);
/// How long a nightly series is assumed to reserve its machine from its start (03:00-07:00
/// Europe/Berlin at most; a night's run takes about 2-3 h).
const NIGHT: Duration = Duration::from_hours(3);

fn dir() -> PathBuf {
    std::env::var_os("HYBRID_AB_QUEUE").map_or_else(
        || {
            let home = std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into());
            Path::new(&home).join(".local/state/hybrid-ab")
        },
        PathBuf::from,
    )
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A queue entry as read back: its file name orders the queue.
struct Entry {
    name: String,
    v: Value,
}

impl Entry {
    fn running_on(&self) -> Option<&str> {
        self.v["running_on"].as_str()
    }

    fn waits_for(&self, host: &str) -> bool {
        self.running_on().is_none()
            && self.v["waiting_on"]
                .as_array()
                .is_some_and(|a| a.iter().any(|h| h == host))
    }

    fn estimate(&self) -> u64 {
        self.v["estimate_s"].as_u64().unwrap_or(1800)
    }
}

/// The live entries in queue order; entries whose process is gone are deleted.
fn entries() -> Vec<Entry> {
    let jobs = dir().join("jobs");
    let mut out: Vec<Entry> = std::fs::read_dir(&jobs)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let pid = name
                .strip_suffix(".json")?
                .rsplit_once('-')?
                .1
                .parse::<u32>()
                .ok()?;
            let alive = std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|c| String::from_utf8_lossy(&c).contains("xtask"));
            if !alive {
                let _ = std::fs::remove_file(&path);
                return None;
            }
            let v = crate::read_json(&path).ok()?;
            Some(Entry { name, v })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// This pair's place in the queue; leaves the queue when dropped.
pub(super) struct Ticket {
    path: PathBuf,
    name: String,
    v: Value,
    /// What the last progress line said, so it is printed only when it changes.
    said: String,
}

impl Ticket {
    /// Joins the queue at its end. `key` names the measurement for the estimate (same kind and
    /// command, same estimate).
    pub(super) fn join(owner: &str, kind: &str, key: &str, hosts: &[String]) -> Result<Self> {
        let jobs = dir().join("jobs");
        std::fs::create_dir_all(&jobs).map_err(|e| format!("{}: {e}", jobs.display()))?;
        let ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let name = format!("{ns:020}-{}.json", std::process::id());
        let v = json!({
            "owner": owner,
            "kind": kind,
            "key": key,
            "hosts": hosts,
            "waiting_on": hosts,
            "running_on": null,
            "submitted": now(),
            "started": null,
            "estimate_s": estimate(kind, key).as_secs(),
        });
        let t = Self {
            path: jobs.join(&name),
            name,
            v,
            said: String::new(),
        };
        t.write()?;
        Ok(t)
    }

    fn write(&self) -> Result<()> {
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, self.v.to_string()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Records the machines this pair may wait for now and returns those it is first in the
    /// queue for (no earlier waiting pair may use them); prints its place when it changed.
    pub(super) fn first_for(&mut self, may: &[&str]) -> Result<Vec<String>> {
        if self.v["waiting_on"] != json!(may) {
            self.v["waiting_on"] = json!(may);
            self.write()?;
        }
        let all = entries();
        let ahead: Vec<&Entry> = all.iter().take_while(|e| e.name != self.name).collect();
        let first: Vec<String> = may
            .iter()
            .filter(|h| !ahead.iter().any(|e| e.waits_for(h)))
            .map(|h| (*h).to_owned())
            .collect();
        let waiting_ahead = ahead.iter().filter(|e| e.running_on().is_none()).count();
        let said = if first.is_empty() {
            format!(
                "queued: {waiting_ahead} pair(s) ahead (`cargo xtask ab status` shows the queue)"
            )
        } else {
            format!("next in the queue for {}", first.join(" and "))
        };
        if said != self.said {
            println!("{said}");
            self.said = said;
        }
        Ok(first)
    }

    /// The pair holds the lock of `host` and measures now.
    pub(super) fn running(&mut self, host: &str) -> Result<()> {
        self.v["running_on"] = json!(host);
        self.v["started"] = json!(now());
        self.write()
    }

    /// The pair gave `host` up (before the nightly series) and waits again.
    pub(super) fn requeue(&mut self) -> Result<()> {
        self.v["running_on"] = Value::Null;
        self.v["started"] = Value::Null;
        self.write()
    }

    /// Records how long the pair measured on `host` (for the estimates).
    pub(super) fn finished(&self, host: &str, measured: Duration) {
        let line = json!({
            "kind": self.v["kind"],
            "key": self.v["key"],
            "host": host,
            "seconds": measured.as_secs(),
            "finished": now(),
        });
        let path = dir().join("history.jsonl");
        let ok = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()));
        if let Err(e) = ok {
            println!("   {}: {e}", path.display());
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The estimated measuring time of a pair: the median of the last five pairs with the same
/// key, else of the same kind, else a default.
fn estimate(kind: &str, key: &str) -> Duration {
    let text = std::fs::read_to_string(dir().join("history.jsonl")).unwrap_or_default();
    let lines: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let pick = |f: &dyn Fn(&Value) -> bool| {
        let mut s: Vec<u64> = lines
            .iter()
            .rev()
            .filter(|l| f(l))
            .filter_map(|l| l["seconds"].as_u64())
            .take(5)
            .collect();
        s.sort_unstable();
        s.get(s.len() / 2).copied()
    };
    pick(&|l| l["key"] == key)
        .or_else(|| pick(&|l| l["kind"] == kind))
        .map_or_else(|| default_estimate(kind), Duration::from_secs)
}

/// What a machine says about its lock and nightly series.
struct Machine {
    host: String,
    /// `hybrid-bench queue`: holder, series, waiting runs (or "unreachable").
    lines: Vec<String>,
    /// `free-until`: `None` without nightly series, `Some(0)` while it reserves the machine.
    free_until: Option<u64>,
}

fn ask(host: &str) -> std::io::Result<std::process::Child> {
    let mut script = "hybrid-bench queue 2> /dev/null || echo unreachable".to_owned();
    if crate::devenv::runs_nightly(host) {
        script.push_str("; echo \"free-until $(hybrid-bench free-until 2> /dev/null)\"");
    }
    Command::new("ssh")
        .args(["-o", "ConnectTimeout=10", host, &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

fn machines() -> Vec<Machine> {
    let asks: Vec<_> = ab_hosts()
        .into_iter()
        .map(|host| {
            let child = ask(&host);
            (host, child)
        })
        .collect();
    asks.into_iter()
        .map(|(host, child)| {
            let text = match child.and_then(std::process::Child::wait_with_output) {
                Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
                Err(_) => String::new(),
            };
            let mut free_until = None;
            let mut lines = Vec::new();
            for l in text.lines() {
                match l.strip_prefix("free-until ") {
                    Some(v) => free_until = v.parse().ok(),
                    None => lines.push(l.to_owned()),
                }
            }
            if lines.is_empty() {
                lines.push("unreachable".into());
            }
            Machine {
                host,
                lines,
                free_until,
            }
        })
        .collect()
}

fn clock(at: u64) -> String {
    crate::loadtest::command_output(Command::new("date").args([
        "-u",
        "-d",
        &format!("@{at}"),
        "+%a %H:%M UTC",
    ]))
    .unwrap_or_else(|_| at.to_string())
}

/// When `m` is free for the queue at the earliest (its holder outside the queue assumed to need
/// [`UNKNOWN_HOLDER`], a pair of the queue its estimate).
fn free_at(m: &Machine, all: &[Entry], t: u64) -> u64 {
    if let Some(e) = all.iter().find(|e| e.running_on() == Some(m.host.as_str())) {
        let end = e.v["started"].as_u64().unwrap_or(t) + e.estimate();
        return end.max(t + 60);
    }
    match m.lines.first().map(String::as_str) {
        Some("free") => t,
        _ => t + UNKNOWN_HOLDER.as_secs(),
    }
}

/// The earliest start of a pair needing `need` seconds on `m` from `at`, outside its nightly
/// series: a pair starts there only with `need` plus [`super::MIN_WINDOW`] left before it.
fn start_on(m: &Machine, at: u64, need: u64, t: u64) -> u64 {
    let night_end = |start: u64| start + NIGHT.as_secs();
    match m.free_until {
        None => at,
        // Under way: assumed to have started an hour ago.
        Some(0) => at.max(night_end(t.saturating_sub(3600))),
        Some(series) if at + need.max(super::MIN_WINDOW.as_secs()) <= series => at,
        Some(series) => at.max(night_end(series)),
    }
}

/// `cargo xtask ab status`: the pairs measuring and waiting, each with its estimated start, and
/// every A/B machine's lock as it says itself.
pub(super) fn status() {
    let t = now();
    let all = entries();
    let ms = machines();
    println!("A/B queue ({}), now {}:", dir().display(), clock(t));
    let mut free: Vec<u64> = ms.iter().map(|m| free_at(m, &all, t)).collect();
    let mut place = 0;
    for e in &all {
        let owner = e.v["owner"].as_str().unwrap_or("?");
        let key = e.v["key"].as_str().unwrap_or("?");
        if let Some(host) = e.running_on() {
            let started = e.v["started"].as_u64().unwrap_or(t);
            println!(
                "  measuring on {host} since {}, expected end ~{}: {owner}: {key}",
                clock(started),
                clock((started + e.estimate()).max(t))
            );
            continue;
        }
        place += 1;
        let hosts: Vec<&str> = e.v["hosts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let best = ms
            .iter()
            .enumerate()
            .filter(|(_, m)| hosts.contains(&m.host.as_str()))
            .map(|(i, m)| (start_on(m, free[i], e.estimate(), t), i))
            .min();
        let at = best.map_or("unknown".to_owned(), |(s, i)| {
            free[i] = s + e.estimate();
            format!("~{} on {}", clock(s), ms[i].host)
        });
        println!(
            "  {place}. waiting, expected start {at} (~{} min): {owner}: {key}",
            e.estimate() / 60
        );
    }
    if all.is_empty() {
        println!("  empty");
    }
    println!("machines (their own lock, also runs outside the queue):");
    for m in &ms {
        let night = match m.free_until {
            None => String::new(),
            Some(0) => " [nightly series reserves it now]".into(),
            Some(s) => format!(" [nightly series from {}]", clock(s)),
        };
        println!("  {}{night}:", m.host);
        for l in &m.lines {
            println!("    {l}");
        }
    }
}
