//! `cargo xtask clean-stale`: removes build artifacts and outputs that nothing has used for a
//! while from cargo target directories, safely while other builds run.
//!
//! What to remove from a profile directory (`target/debug`, `target/<triple>/release`, ...) is
//! worked out without locks; it is then removed while this process holds cargo's own locks on
//! the directory, so no cargo build runs there meanwhile, and only if it was not written in
//! between. A profile directory cargo has locked is skipped; `--auto` first waits up to
//! [`AUTO_WAIT`] for a gap between builds. Nothing written within the last [`RECENT`] is
//! removed. What goes:
//! - `incremental/<crate>-<id>/`: whole directories whose newest session is older than
//!   `--incremental-hours` (another branch, feature set or toolchain); of the others every
//!   session but the newest finished one; then, while the incremental caches of the profile
//!   directory still exceed `--incremental-gib`, the least recently built ones. The next build
//!   of such a crate compiles it in full once.
//! - Build units (`.fingerprint/`, `build/`, `deps/`, `examples/` entries sharing one unit
//!   hash) none of whose files was read or written for `--unit-hours`. Cargo reads a unit's
//!   fingerprint on every build that includes it; with `relatime` mounts access times move at
//!   most once a day, so the default of 48 hours removes units unused for at least a day.
//!   Access times of directories do not count: looking for stale entries moves them itself.
//!   Cargo notices the missing outputs and rebuilds a unit should it be needed again.
//! - Split debug info (`split-debuginfo = "unpacked"`): `deps/<unit>.<cgu>.rcgu.dwo` files
//!   that no artifact of their unit (rlib, library, executable) names any more. Every rebuild of
//!   an incremental crate writes new ones under new codegen-unit names and cargo never removes
//!   the old ones (17 GB of a 48 GB target directory). A unit whose artifacts name none of its
//!   files keeps them all.
//! - In each given target directory: entries of `tmp/` (test scratch space) not written for
//!   `--tmp-hours`, then the oldest while `tmp/` exceeds `--tmp-gib`; and run outputs
//!   (`parity-*`, `loadtest*`, `*-sweep`, `worldgen-compare`) not written for `--output-hours`.
//!
//! `--auto` is what the other xtask commands and `scripts/quick-check.sh` run on the caller's
//! own target directory: at most once per [`AUTO_EVERY`] (a stamp file in the target
//! directory, which then holds the result), as a detached low-priority background process, so
//! the caller never waits for it. A sweep that found no gap between builds, or was killed, does
//! not count: the next command starts another. `HYBRID_NO_AUTO_CLEAN=1` turns it off.

use std::collections::HashMap;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use crate::Result;

/// Lock files cargo holds on a profile directory while it builds there.
const CARGO_LOCKS: [&str; 3] = [".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock"];
/// Per-unit directories of a profile directory, named `<name>-<unit hash>[.<ext>]`.
const UNIT_DIRS: [&str; 4] = [".fingerprint", "build", "deps", "examples"];
/// Bytes read at a time while looking for `.dwo` names in an artifact.
const SCAN_CHUNK: usize = 1 << 22;
/// When `plan_dwo` last looked at a profile directory (in it).
const DWO_STAMP: &str = ".clean-stale-dwo";
/// Longest `.dwo` file name looked for.
const MAX_DWO_NAME: usize = 256;
/// Directory depth searched below each root for profile directories.
const MAX_DEPTH: usize = 7;
/// Entries written this recently are never removed (a build or test may still use them).
const RECENT: Duration = Duration::from_mins(30);
/// Minimum time between two `--auto` sweeps of one target directory.
const AUTO_EVERY: Duration = Duration::from_mins(30);
/// Longest time an `--auto` sweep waits for cargo's locks.
const AUTO_WAIT: Duration = Duration::from_mins(20);
/// Time between two looks at cargo's locks while waiting for them.
const LOCK_POLL: Duration = Duration::from_millis(250);
/// The stamp file of `--auto` in the target directory.
const AUTO_STAMP: &str = ".clean-stale-stamp";

struct Options {
    incremental: Duration,
    incremental_budget: u64,
    unit: Duration,
    tmp: Duration,
    tmp_budget: u64,
    output: Duration,
    dry_run: bool,
    quiet: bool,
    every: Option<Duration>,
    /// Until when to wait for cargo's locks; `None` skips a locked directory at once.
    wait_until: Option<Instant>,
    roots: Vec<PathBuf>,
}

impl Options {
    fn new() -> Self {
        Self {
            incremental: hours(2.0),
            incremental_budget: gib(6.0),
            unit: hours(48.0),
            tmp: hours(6.0),
            tmp_budget: gib(2.0),
            output: hours(72.0),
            dry_run: false,
            quiet: false,
            every: None,
            wait_until: None,
            roots: Vec::new(),
        }
    }
}

pub fn run(repo: &Path, args: &[&str]) -> Result<()> {
    let mut opts = Options::new();
    let mut auto = false;
    let mut auto_now = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| -> Result<f64> {
            it.next()
                .and_then(|v| v.parse().ok())
                .filter(|v: &f64| *v >= 0.0)
                .ok_or(format!("{name} needs a number"))
        };
        match *arg {
            "--incremental-hours" => opts.incremental = hours(value(arg)?),
            "--incremental-gib" => opts.incremental_budget = gib(value(arg)?),
            "--unit-hours" => opts.unit = hours(value(arg)?),
            "--tmp-hours" => opts.tmp = hours(value(arg)?),
            "--tmp-gib" => opts.tmp_budget = gib(value(arg)?),
            "--output-hours" => opts.output = hours(value(arg)?),
            "--every" => opts.every = Some(Duration::from_secs_f64(value(arg)?.max(1.0) * 60.0)),
            "--dry-run" => opts.dry_run = true,
            "--auto" => auto = true,
            "--auto-now" => auto_now = true,
            dir if !dir.starts_with('-') => opts.roots.push(PathBuf::from(dir)),
            _ => return Err(crate::USAGE.to_owned()),
        }
    }
    if auto_now {
        auto_sweep(&crate::target_dir(repo), opts, AUTO_WAIT);
        return Ok(());
    }
    if auto {
        self::auto(repo);
        return Ok(());
    }
    if opts.roots.is_empty() {
        opts.roots.push(crate::target_dir(repo));
    }
    loop {
        sweep_all(&opts);
        match opts.every {
            Some(every) => std::thread::sleep(every),
            None => return Ok(()),
        }
    }
}

/// The automatic sweep before other xtask commands: when one is due for the caller's own
/// target directory (one `stat` when not), starts it as a detached low-priority process.
pub fn auto(repo: &Path) {
    if std::env::var_os("HYBRID_NO_AUTO_CLEAN").is_some_and(|v| !v.is_empty() && v != "0") {
        return;
    }
    let target = crate::target_dir(repo);
    if !target.is_dir() || !claim_sweep(&target.join(AUTO_STAMP)) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = Command::new("nice")
        .args(["-n", "19"])
        .arg(exe)
        .args(["clean-stale", "--auto-now"])
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
}

/// Whether a sweep is due by `stamp` and none is running; the stamp then counts as fresh, which
/// keeps the next command from starting a second one.
fn claim_sweep(stamp: &Path) -> bool {
    let now = SystemTime::now();
    if modified(stamp).is_some_and(|time| age(now, time) < AUTO_EVERY) {
        return false;
    }
    // A running sweep holds the lock.
    File::options()
        .create(true)
        .append(true)
        .open(stamp)
        .is_ok_and(|file| file.try_lock().is_ok() && file.set_modified(now).is_ok())
}

/// The sweep `auto` starts, waiting up to `wait` for cargo's locks; writes its result into the
/// stamp file. The stamp is out of date until a sweep has looked at every profile directory.
fn auto_sweep(target: &Path, mut opts: Options, wait: Duration) {
    let Ok(mut stamp) = File::options()
        .create(true)
        .append(true)
        .open(target.join(AUTO_STAMP))
    else {
        return;
    };
    // The lock keeps two sweeps from running side by side.
    if stamp.try_lock().is_err() {
        return;
    }
    let mut report = |text: &str, done: bool| {
        let _ = stamp.set_len(0);
        let _ = writeln!(stamp, "clean-stale --auto: {text}");
        if !done && let Some(due) = SystemTime::now().checked_sub(AUTO_EVERY) {
            let _ = stamp.set_modified(due);
        }
    };
    report("running, or stopped before its end", false);
    opts.quiet = true;
    opts.wait_until = Instant::now().checked_add(wait);
    opts.roots = vec![target.to_path_buf()];
    let swept = sweep_all(&opts);
    let freed = format!("freed {}", size(swept.freed));
    if swept.busy == 0 {
        report(&freed, true);
    } else {
        let busy = swept.busy;
        report(
            &format!("busy (cargo is building), skipped {busy} profile directories; {freed}"),
            false,
        );
    }
}

fn hours(h: f64) -> Duration {
    Duration::from_secs_f64(h * 3600.0)
}

fn gib(g: f64) -> u64 {
    (g * (1u64 << 30) as f64) as u64
}

/// What a sweep did.
#[derive(Default)]
struct Swept {
    /// Bytes freed.
    freed: u64,
    /// Profile directories skipped because cargo had them locked.
    busy: usize,
}

/// Sweeps every root.
fn sweep_all(opts: &Options) -> Swept {
    let now = SystemTime::now();
    let mut profiles = Vec::new();
    let mut total = Swept::default();
    for root in &opts.roots {
        find_profiles(root, 0, &mut profiles);
        let freed = sweep_tmp(&root.join("tmp"), now, opts) + sweep_outputs(root, now, opts);
        if freed > 0 && !opts.quiet {
            println!("{}: {} of outputs and tmp", root.display(), size(freed));
        }
        total.freed += freed;
    }
    for profile in &profiles {
        match sweep_profile(profile, now, opts) {
            Ok(Some(freed)) => {
                if freed > 0 && !opts.quiet {
                    println!("{}: {}", profile.display(), size(freed));
                }
                total.freed += freed;
            }
            Ok(None) => {
                total.busy += 1;
                if !opts.quiet {
                    println!("{}: busy (cargo is building), skipped", profile.display());
                }
            }
            Err(e) if !opts.quiet => eprintln!("{}: {e}", profile.display()),
            Err(_) => {}
        }
    }
    if !opts.quiet {
        let verb = if opts.dry_run { "would free" } else { "freed" };
        println!(
            "clean-stale: {verb} {} in {} profile directories",
            size(total.freed),
            profiles.len()
        );
    }
    total
}

fn size(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64)
}

/// Collects the cargo profile directories (those with a `.fingerprint` directory) below `dir`.
fn find_profiles(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if dir.join(".fingerprint").is_dir() {
        out.push(dir.to_path_buf());
        return;
    }
    if depth >= MAX_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let skip = matches!(
            name.to_str(),
            Some(".git" | "node_modules" | "src" | "tests" | "data" | "tmp")
        );
        if !skip && entry.file_type().is_ok_and(|t| t.is_dir()) {
            find_profiles(&entry.path(), depth + 1, out);
        }
    }
}

/// An entry to remove: its path, its modification time when it was chosen, its size.
type Doomed = (PathBuf, Option<SystemTime>, u64);

/// Unreferenced `.dwo` files of one unit, with the unit's artifacts and their modification
/// times when they were read: a build since then may name the files again.
struct DwoUnit {
    artifacts: Vec<(PathBuf, Option<SystemTime>)>,
    doomed: Vec<Doomed>,
}

/// The entries of a build unit unused for `--unit-hours`, with its last use.
struct StaleUnit {
    used: SystemTime,
    doomed: Vec<Doomed>,
}

/// Takes cargo's locks on a profile directory, all or none; `None` if a build still holds one
/// at `wait_until`.
fn lock_profile(profile: &Path, wait_until: Option<Instant>) -> Result<Option<Vec<File>>> {
    'retry: loop {
        let mut locks = Vec::new();
        for name in CARGO_LOCKS {
            let path = profile.join(name);
            if !path.exists() {
                continue;
            }
            let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if file.try_lock().is_err() {
                // Cargo never waits for a lock taken here while this waits for another.
                drop(locks);
                if wait_until.is_none_or(|end| Instant::now() >= end) {
                    return Ok(None);
                }
                std::thread::sleep(LOCK_POLL);
                continue 'retry;
            }
            locks.push(file);
        }
        return Ok(Some(locks));
    }
}

/// Sweeps one profile directory; `None` if a build holds cargo's locks on it.
fn sweep_profile(profile: &Path, now: SystemTime, opts: &Options) -> Result<Option<u64>> {
    let incremental = plan_incremental(&profile.join("incremental"), now, opts);
    let units = plan_units(profile, now, opts);
    let dwo = plan_dwo(profile, now, opts);
    if incremental.is_empty() && units.is_empty() && dwo.is_empty() {
        dwo_looked(profile, now, opts);
        return Ok(Some(0));
    }
    let Some(locks) = lock_profile(profile, opts.wait_until)? else {
        return Ok(None);
    };
    // A unit a build used since it was chosen stays: its test executable may be about to run.
    let units = units.into_iter().filter(|unit| {
        unit.doomed
            .iter()
            .all(|(path, _, _)| last_use(path, true) <= unit.used)
    });
    let mut freed = 0;
    for (path, seen, bytes) in incremental
        .into_iter()
        .chain(units.flat_map(|unit| unit.doomed))
    {
        // A build that ran since the entry was chosen keeps it.
        if modified(&path) == seen && remove(&path, opts.dry_run) {
            freed += bytes;
        }
    }
    for unit in dwo {
        if unit
            .artifacts
            .iter()
            .any(|(path, seen)| modified(path) != *seen)
        {
            continue;
        }
        for (path, seen, bytes) in unit.doomed {
            if modified(&path) == seen && remove(&path, opts.dry_run) {
                freed += bytes;
            }
        }
    }
    dwo_looked(profile, now, opts);
    drop(locks);
    Ok(Some(freed))
}

fn plan_incremental(dir: &Path, now: SystemTime, opts: &Options) -> Vec<Doomed> {
    let Ok(crates) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut doomed = Vec::new();
    // Kept crate directories: (newest session, path, bytes).
    let mut kept = Vec::new();
    for krate in crates.flatten() {
        let path = krate.path();
        let Ok(entries) = fs::read_dir(&path) else {
            continue;
        };
        let entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        // A rustc of a build outside cargo's locks still holds its session lock.
        let in_use = entries.iter().any(|p| {
            p.extension().is_some_and(|e| e == "lock")
                && File::open(p).is_ok_and(|f| f.try_lock().is_err())
        });
        if in_use {
            // Counts towards the budget; written now, so it stays.
            kept.push((now, path.clone(), disk_usage(&path)));
            continue;
        }
        let newest = entries
            .iter()
            .filter(|p| p.is_dir() && !name_of(p).ends_with("-working"))
            .filter_map(|p| Some((modified(p)?, p)))
            .max();
        match newest {
            Some((time, keep)) if age(now, time) <= opts.incremental => {
                // Sessions are `s-<time>-<id>-<hash>` with the lock file `s-<time>-<id>.lock`.
                let keep_name = name_of(keep);
                let keep_lock = keep_name.rsplit_once('-').map(|(p, _)| format!("{p}.lock"));
                for entry in &entries {
                    let name = name_of(entry);
                    if name != keep_name && Some(&name) != keep_lock.as_ref() && !recent(now, entry)
                    {
                        doomed.push(doom(entry));
                    }
                }
                kept.push((time, path, disk_usage(keep)));
            }
            _ if !entries.iter().any(|e| recent(now, e)) => doomed.push(doom(&path)),
            _ => {}
        }
    }
    doomed.extend(over_budget(kept, opts.incremental_budget, now));
    doomed
}

fn doom(path: &Path) -> Doomed {
    (path.to_path_buf(), modified(path), disk_usage(path))
}

/// The oldest of `entries` (last write, path, bytes), none of the [`RECENT`] ones, without
/// which the rest fit into `budget` bytes.
fn over_budget(
    mut entries: Vec<(SystemTime, PathBuf, u64)>,
    budget: u64,
    now: SystemTime,
) -> Vec<Doomed> {
    let mut total: u64 = entries.iter().map(|e| e.2).sum();
    entries.sort();
    let mut doomed = Vec::new();
    for (time, path, bytes) in entries {
        if total <= budget || age(now, time) < RECENT {
            break;
        }
        total -= bytes;
        let seen = modified(&path);
        doomed.push((path, seen, bytes));
    }
    doomed
}

fn plan_units(profile: &Path, now: SystemTime, opts: &Options) -> Vec<StaleUnit> {
    // Unit hash -> (last use, entries).
    let mut units: HashMap<String, (SystemTime, Vec<PathBuf>)> = HashMap::new();
    for sub in UNIT_DIRS {
        let Ok(entries) = fs::read_dir(profile.join(sub)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(hash) = unit_hash(&name_of(&path)) else {
                continue;
            };
            let used = last_use(&path, true);
            let unit = units
                .entry(hash)
                .or_insert((SystemTime::UNIX_EPOCH, Vec::new()));
            unit.0 = unit.0.max(used);
            unit.1.push(path);
        }
    }
    units
        .into_values()
        .filter(|(used, _)| age(now, *used) > opts.unit)
        .map(|(used, paths)| StaleUnit {
            used,
            doomed: paths.iter().map(|path| doom(path)).collect(),
        })
        .collect()
}

/// The `.dwo` files in `deps` that no artifact of their unit names, none of the [`RECENT`] ones.
/// Units unused for `--unit-hours` go whole (`plan_units`); units nothing in was written since
/// the last look (the stamp [`DWO_STAMP`], less [`RECENT`]) had their unnamed files removed then.
fn plan_dwo(profile: &Path, now: SystemTime, opts: &Options) -> Vec<DwoUnit> {
    let since = modified(&profile.join(DWO_STAMP)).map(|t| t.checked_sub(RECENT).unwrap_or(t));
    let Ok(entries) = fs::read_dir(profile.join("deps")) else {
        return Vec::new();
    };
    // Unit hash -> (`<crate>-<hash>` of its `.dwo` files, `.dwo` files, artifacts).
    let mut units: HashMap<String, (String, Vec<PathBuf>, Vec<PathBuf>)> = HashMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = name_of(&path);
        let Some(hash) = unit_hash(&name) else {
            continue;
        };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext == "dwo" {
            let unit = units.entry(hash).or_default();
            if unit.0.is_empty() {
                name.split('.')
                    .next()
                    .unwrap_or_default()
                    .clone_into(&mut unit.0);
            }
            unit.1.push(path);
        } else if !matches!(ext, "d" | "rmeta" | "o" | "dwp")
            && entry.file_type().is_ok_and(|t| t.is_file())
        {
            units.entry(hash).or_default().2.push(path);
        }
    }
    let mut planned = Vec::new();
    for (stem, dwos, artifacts) in units.into_values() {
        if dwos.is_empty() || artifacts.is_empty() {
            continue;
        }
        let artifacts: Vec<_> = artifacts
            .into_iter()
            .map(|p| (p.clone(), modified(&p)))
            .collect();
        let newest = artifacts
            .iter()
            .filter_map(|a| a.1)
            .chain(dwos.iter().filter_map(|p| modified(p)))
            .max();
        let used = artifacts.iter().map(|(p, _)| last_use(p, true)).max();
        if newest.zip(since).is_some_and(|(n, s)| n < s)
            || used.is_some_and(|u| age(now, u) > opts.unit)
        {
            continue;
        }
        let mut named = HashSet::new();
        let needle = format!("{stem}.");
        let finder = memchr::memmem::Finder::new(&needle);
        if artifacts
            .iter()
            .any(|(p, _)| dwo_names(p, &finder, &mut named).is_err())
            || named.is_empty()
        {
            continue;
        }
        let doomed: Vec<_> = dwos
            .iter()
            .filter(|p| !named.contains(&name_of(p)) && !recent(now, p))
            .map(|p| doom(p))
            .collect();
        if !doomed.is_empty() {
            planned.push(DwoUnit { artifacts, doomed });
        }
    }
    planned
}

/// Marks the `.dwo` files of `profile` as looked at `now` (see `plan_dwo`).
fn dwo_looked(profile: &Path, now: SystemTime, opts: &Options) {
    if !opts.dry_run {
        let _ = File::create(profile.join(DWO_STAMP)).and_then(|f| f.set_modified(now));
    }
}

/// Adds the `<crate>-<hash>.<cgu>.rcgu.dwo` file names that `file` contains (`finder` looks for
/// `<crate>-<hash>.`) to `named`, reading it in chunks (test executables reach hundreds of MB).
fn dwo_names(
    file: &Path,
    finder: &memchr::memmem::Finder,
    named: &mut HashSet<String>,
) -> std::io::Result<()> {
    let mut reader = File::open(file)?;
    let mut chunk = vec![0; SCAN_CHUNK];
    let mut buf = Vec::new();
    let keep = finder.needle().len() + MAX_DWO_NAME;
    loop {
        let n = match reader.read(&mut chunk) {
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        buf.extend_from_slice(&chunk[..n]);
        // A name that may run on into the next chunk is read with it.
        let limit = if n == 0 {
            buf.len()
        } else {
            buf.len().saturating_sub(keep)
        };
        for i in finder.find_iter(&buf).take_while(|i| *i < limit) {
            let len = buf[i..]
                .iter()
                .take(MAX_DWO_NAME)
                .position(|b| !(b.is_ascii_alphanumeric() || b"._-".contains(b)))
                .unwrap_or_else(|| (buf.len() - i).min(MAX_DWO_NAME));
            let name = &buf[i..i + len];
            if let Some(end) = memchr::memmem::find(name, b".rcgu.dwo") {
                named.insert(String::from_utf8_lossy(&name[..end + 9]).into_owned());
            }
        }
        if n == 0 {
            return Ok(());
        }
        buf.drain(..limit);
    }
}

/// `target/tmp`: entries not written for `--tmp-hours`, then the oldest of the rest (none of
/// the [`RECENT`] ones) while it exceeds `--tmp-gib`.
fn sweep_tmp(dir: &Path, now: SystemTime, opts: &Options) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut doomed = Vec::new();
    let mut kept = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let written = last_use(&path, false);
        if age(now, written) > opts.tmp {
            doomed.push(doom(&path));
        } else {
            let bytes = disk_usage(&path);
            kept.push((written, path, bytes));
        }
    }
    doomed.extend(over_budget(kept, opts.tmp_budget, now));
    remove_all(doomed, opts.dry_run)
}

fn remove_all(doomed: Vec<Doomed>, dry_run: bool) -> u64 {
    doomed
        .into_iter()
        .filter(|(path, _, _)| remove(path, dry_run))
        .map(|(_, _, bytes)| bytes)
        .sum()
}

/// Run outputs at the top of a target directory not written for `--output-hours`.
fn sweep_outputs(root: &Path, now: SystemTime, opts: &Options) -> u64 {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let mut doomed = Vec::new();
    for entry in entries.flatten() {
        let name = name_of(&entry.path());
        let output = name.starts_with("parity-")
            || name.starts_with("loadtest")
            || name.ends_with("-sweep")
            || name == "worldgen-compare";
        if output && age(now, last_use(&entry.path(), false)) > opts.output {
            doomed.push(doom(&entry.path()));
        }
    }
    remove_all(doomed, opts.dry_run)
}

/// The unit hash of `name-0123456789abcdef[.ext...]`.
fn unit_hash(name: &str) -> Option<String> {
    let stem = name.split('.').next()?;
    let (_, hash) = stem.rsplit_once('-')?;
    (hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_owned())
}

/// The latest modification (with `reads`, also access of files) of `path` and everything below
/// it. Reading a directory here moves its access time, so that says nothing about builds.
fn last_use(path: &Path, reads: bool) -> SystemTime {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return SystemTime::UNIX_EPOCH;
    };
    let mut latest = meta.modified().ok();
    if reads && !meta.is_dir() {
        latest = latest.max(meta.accessed().ok());
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path).into_iter().flatten().flatten() {
            latest = latest.max(Some(last_use(&entry.path(), reads)));
        }
    }
    latest.unwrap_or(SystemTime::UNIX_EPOCH)
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::symlink_metadata(path).ok()?.modified().ok()
}

/// Whether `path` itself was written within [`RECENT`].
fn recent(now: SystemTime, path: &Path) -> bool {
    modified(path).is_some_and(|t| age(now, t) < RECENT)
}

/// Removes a file or directory tree; whether it is gone.
fn remove(path: &Path, dry_run: bool) -> bool {
    if dry_run {
        return true;
    }
    let result = if fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Ok(()) => true,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            false
        }
    }
}

fn disk_usage(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    let mut bytes = meta.blocks() * 512;
    if meta.is_dir() {
        for entry in fs::read_dir(path).into_iter().flatten().flatten() {
            bytes += disk_usage(&entry.path());
        }
    }
    bytes
}

fn age(now: SystemTime, time: SystemTime) -> Duration {
    now.duration_since(time).unwrap_or_default()
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A target directory below the system's temporary one, removed on drop.
    struct Target(PathBuf);

    impl Target {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("clean-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("debug/.fingerprint")).unwrap();
            File::create(root.join("debug/.cargo-lock")).unwrap();
            Self(root)
        }

        /// Writes a file, it and its new directories last used four days ago.
        fn stale(&self, file: &str) -> PathBuf {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, [1; 5000]).unwrap();
            let old = SystemTime::now() - hours(96.0);
            let times = fs::FileTimes::new().set_accessed(old).set_modified(old);
            for p in path.ancestors().take_while(|p| *p != self.0.join("debug")) {
                File::open(p).unwrap().set_times(times).unwrap();
            }
            path
        }
    }

    impl Drop for Target {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn auto_sweep_waits_for_a_build_and_retries_soon_when_it_stays_busy() {
        let target = Target::new("busy");
        let cache = target.stale("debug/incremental/foo-1/s-1-1-a/dep-graph.bin");
        let stamp = target.0.join(AUTO_STAMP);
        let build = File::open(target.0.join("debug/.cargo-lock")).unwrap();
        build.lock().unwrap();

        assert!(claim_sweep(&stamp));
        assert!(!claim_sweep(&stamp), "claimed by the first");
        auto_sweep(&target.0, Options::new(), Duration::ZERO);
        assert!(cache.exists());
        let text = fs::read_to_string(&stamp).unwrap();
        assert!(text.contains("busy"), "{text}");
        assert!(claim_sweep(&stamp), "a skipped sweep is due again");

        std::thread::scope(|s| {
            s.spawn(|| auto_sweep(&target.0, Options::new(), Duration::from_mins(1)));
            while !fs::read_to_string(&stamp).unwrap().contains("running") {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(!claim_sweep(&stamp), "one sweep at a time");
            assert!(cache.exists());
            drop(build);
        });
        assert!(!cache.exists());
        let text = fs::read_to_string(&stamp).unwrap();
        assert!(text.contains("auto: freed"), "{text}");
        assert!(!claim_sweep(&stamp));
    }

    #[test]
    fn looking_at_a_stale_unit_does_not_keep_it() {
        let target = Target::new("unit");
        let unit = target.stale("debug/.fingerprint/a-0123456789abcdef/lib-a");
        let mut opts = Options::new();
        opts.quiet = true;
        opts.dry_run = true;
        opts.roots = vec![target.0.clone()];
        assert!(sweep_all(&opts).freed > 0);
        opts.dry_run = false;
        assert!(sweep_all(&opts).freed > 0);
        assert!(!unit.exists());
    }
}
