//! `cargo xtask callgrind`: instruction counts (valgrind's callgrind) of one test or bench
//! binary at a base commit and in this checkout, side by side (#527).
//!
//! The base commit is built in the worktree `<target>/callgrind/base` with its own target
//! directory, which stays: the next comparison rebuilds only what changed since the last base
//! (unchanged: nothing). This checkout is built in its usual target directory, both with the
//! same profile (default `release-fast`: symbols, no LTO, quick to rebuild). Every `--set`
//! (environment variables for the test) runs for both binaries, all runs in parallel. The
//! report shows the total instructions per set and, per function, what changed; with two or
//! more sets it uses the difference between the last and the first set, so setup cost drops
//! out (e.g. `--set TICKS=20 --set TICKS=40`: the cost of 20 ticks). Files and the report go
//! to `<target>/callgrind/<time>/`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::Result;

const USAGE: &str = "usage: cargo xtask callgrind -p <package> (--test <name> | --bench <name> | --lib) \
     [--base <rev>] [--profile <name>] [--set K=V[,K=V...]]... [--top N] [--jobs N] \
     [-- <test binary args>]";

struct Options {
    package: String,
    target: Vec<String>,
    base: String,
    profile: String,
    sets: Vec<Vec<(String, String)>>,
    top: usize,
    jobs: usize,
    test_args: Vec<String>,
}

fn parse(args: &[&str]) -> Result<Options> {
    let mut o = Options {
        package: String::new(),
        target: Vec::new(),
        base: "origin/dev".to_owned(),
        profile: "release-fast".to_owned(),
        sets: Vec::new(),
        top: 25,
        jobs: 4,
        test_args: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().map(|v| (*v).to_owned()).ok_or(USAGE.to_owned());
        match *arg {
            "-p" | "--package" => o.package = value()?,
            "--test" | "--bench" => o.target = vec![(*arg).to_owned(), value()?],
            "--lib" => o.target = vec!["--lib".to_owned()],
            "--base" => o.base = value()?,
            "--profile" => o.profile = value()?,
            "--top" => o.top = value()?.parse().map_err(|_| USAGE.to_owned())?,
            "--jobs" => o.jobs = value()?.parse().map_err(|_| USAGE.to_owned())?,
            "--set" => {
                let set = value()?;
                let vars = set
                    .split(',')
                    .filter(|kv| !kv.is_empty())
                    .map(|kv| {
                        kv.split_once('=')
                            .map(|(k, v)| (k.to_owned(), v.to_owned()))
                            .ok_or(format!("--set {set}: expected K=V"))
                    })
                    .collect::<Result<Vec<_>>>()?;
                o.sets.push(vars);
            }
            "--" => o.test_args = it.by_ref().map(|a| (*a).to_owned()).collect(),
            _ => return Err(USAGE.to_owned()),
        }
    }
    if o.package.is_empty() || o.target.is_empty() {
        return Err(USAGE.to_owned());
    }
    if o.sets.is_empty() {
        o.sets.push(Vec::new());
    }
    o.jobs = o.jobs.max(1);
    Ok(o)
}

/// `cargo xtask callgrind ...`, see the module docs.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let o = parse(args)?;
    let sha = git_output(
        root,
        &["rev-parse", "--verify", &format!("{}^{{commit}}", o.base)],
    )?;
    let out = crate::target_dir(root).join("callgrind");
    let tree = base_worktree(root, &out.join("base"), &sha)?;
    eprintln!(
        "== build base {} ({}) in {}",
        &sha[..12.min(sha.len())],
        o.base,
        tree.display()
    );
    let base = build(&tree, &o, true)?;
    eprintln!("== build this checkout");
    let head = build(root, &o, false)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let dir = out.join(stamp.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let cache = std::env::var_os("HYBRID_CACHE")
        .map_or_else(|| root.join("target/vanilla-cache"), PathBuf::from);
    let mut runs = Vec::new();
    for (i, set) in o.sets.iter().enumerate() {
        for (name, (bin, cwd)) in [("base", &base), ("head", &head)] {
            runs.push(Run {
                bin: bin.clone(),
                cwd: cwd.clone(),
                set: set.clone(),
                out: dir.join(format!("{name}.{i}.out")),
                log: dir.join(format!("{name}.{i}.log")),
            });
        }
    }
    eprintln!(
        "== {} callgrind runs ({} at a time) in {}",
        runs.len(),
        o.jobs,
        dir.display()
    );
    for batch in runs.chunks(o.jobs) {
        let results: Vec<Result<()>> = std::thread::scope(|s| {
            let handles: Vec<_> = batch
                .iter()
                .map(|r| s.spawn(|| r.run(&o.test_args, &cache)))
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err("callgrind run panicked".to_owned()))
                })
                .collect()
        });
        results.into_iter().collect::<Result<Vec<()>>>()?;
    }
    let report = report(&o, &sha, &runs)?;
    print!("{report}");
    crate::write(&dir.join("report.txt"), &report)
}

/// A clean detached worktree of `sha` at `dir` (created on first use); its `target/` stays.
fn base_worktree(root: &Path, dir: &Path, sha: &str) -> Result<PathBuf> {
    if dir.join(".git").exists() {
        let git =
            |args: &[&str]| crate::devenv::run(Command::new("git").current_dir(dir).args(args));
        git(&["checkout", "--quiet", "--force", "--detach", sha])?;
        git(&["clean", "--quiet", "-fd"])?;
    } else {
        let _ = Command::new("git")
            .current_dir(root)
            .args(["worktree", "prune"])
            .status();
        let d = dir.to_str().ok_or("worktree path is not UTF-8")?;
        crate::devenv::run(
            Command::new("git")
                .current_dir(root)
                .args(["worktree", "add", "--quiet", "--detach", "--force", d, sha]),
        )?;
    }
    Ok(dir.to_path_buf())
}

/// Builds the test binary in `tree` and returns its path and package directory; `own_target`
/// builds in the tree's own `target/` (the base worktree) instead of `CARGO_TARGET_DIR`.
fn build(tree: &Path, o: &Options, own_target: bool) -> Result<(PathBuf, PathBuf)> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let mut cmd = Command::new(cargo);
    cmd.current_dir(tree)
        .args([
            "test",
            "--no-run",
            "--message-format=json-render-diagnostics",
        ])
        .args(["--profile", &o.profile, "-p", &o.package])
        .args(&o.target)
        .stderr(Stdio::inherit());
    if own_target {
        cmd.env_remove("CARGO_TARGET_DIR");
    }
    let output = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if !output.status.success() {
        return Err(format!("{cmd:?} failed: {}", output.status));
    }
    let name = o
        .target
        .get(1)
        .map_or(o.package.replace('-', "_"), String::clone);
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|m| m["target"]["name"].as_str() == Some(name.as_str()))
        .filter_map(|m| {
            let bin = PathBuf::from(m["executable"].as_str()?);
            let dir = Path::new(m["manifest_path"].as_str()?)
                .parent()?
                .to_path_buf();
            Some((bin, dir))
        })
        .next_back()
        .ok_or(format!("{cmd:?} built no test binary {name}"))
}

struct Run {
    bin: PathBuf,
    cwd: PathBuf,
    set: Vec<(String, String)>,
    out: PathBuf,
    log: PathBuf,
}

impl Run {
    fn run(&self, test_args: &[String], cache: &Path) -> Result<()> {
        let log =
            std::fs::File::create(&self.log).map_err(|e| format!("{}: {e}", self.log.display()))?;
        let err = log.try_clone().map_err(|e| e.to_string())?;
        let mut cmd = Command::new("valgrind");
        cmd.arg("--tool=callgrind")
            .arg(format!("--callgrind-out-file={}", self.out.display()))
            .arg(&self.bin)
            .args(test_args)
            .env("HYBRID_CACHE", cache)
            .envs(self.set.iter().map(|(k, v)| (k, v)))
            .stdout(log)
            .stderr(err);
        // Tests run in their package directory, like under cargo test.
        cmd.current_dir(&self.cwd);
        let status = cmd
            .status()
            .map_err(|e| format!("valgrind (is it installed?): {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "{} failed ({status}), see {}",
                self.bin.display(),
                self.log.display()
            ))
        }
    }

    fn total(&self) -> Result<i128> {
        let text = crate::read(&self.out)?;
        text.lines()
            .find_map(|l| {
                l.strip_prefix("summary:")
                    .or_else(|| l.strip_prefix("totals:"))
            })
            .and_then(|v| v.split_whitespace().next()?.parse::<i128>().ok())
            .ok_or(format!("{}: no totals", self.out.display()))
    }

    /// Self cost per function (`callgrind_annotate`), keyed by the function name without its
    /// file, so both trees match.
    fn functions(&self) -> Result<HashMap<String, i128>> {
        let output = Command::new("callgrind_annotate")
            .args(["--inclusive=no", "--threshold=100"])
            .arg(&self.out)
            .output()
            .map_err(|e| format!("callgrind_annotate: {e}"))?;
        let mut costs = HashMap::new();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let line = line.trim_start();
            let Some((count, rest)) = line.split_once(' ') else {
                continue;
            };
            let Ok(count) = count.replace(',', "").parse::<i128>() else {
                continue;
            };
            let rest = rest.trim_start();
            let rest = rest
                .strip_prefix('(')
                .and_then(|r| r.split_once(')'))
                .map_or(rest, |(_, r)| r);
            let name = rest.trim();
            if name.starts_with("PROGRAM TOTALS") {
                continue;
            }
            let name = name.rsplit_once(" [").map_or(name, |(n, _)| n);
            let name = name.split_once(':').map_or(name, |(_, f)| f);
            *costs.entry(name.to_owned()).or_insert(0) += count;
        }
        Ok(costs)
    }
}

fn report(o: &Options, sha: &str, runs: &[Run]) -> Result<String> {
    let mut r = String::new();
    let _ = writeln!(
        r,
        "callgrind: base {} ({}) vs this checkout, profile {}",
        &sha[..12.min(sha.len())],
        o.base,
        o.profile
    );
    let _ = writeln!(
        r,
        "{:<28} {:>18} {:>18} {:>9}",
        "set", "base Ir", "head Ir", "change"
    );
    let mut totals = Vec::new();
    for (i, pair) in runs.chunks(2).enumerate() {
        let [base, head] = pair else { continue };
        let (b, h) = (base.total()?, head.total()?);
        let _ = writeln!(
            r,
            "{:<28} {:>18} {:>18} {:>9}",
            set_name(o.sets.get(i)),
            group(b),
            group(h),
            percent(h - b, b)
        );
        totals.push((b, h));
    }
    let (first, last) = (runs.first(), runs.chunks(2).last());
    let (Some(first_base), Some([last_base, last_head])) = (first, last) else {
        return Ok(r);
    };
    let first_head = runs.get(1).ok_or("no head run")?;
    let mut base = last_base.functions()?;
    let mut head = last_head.functions()?;
    if let (Some(&(b0, h0)), Some(&(b1, h1)), true) =
        (totals.first(), totals.last(), totals.len() > 1)
    {
        let _ = writeln!(
            r,
            "{:<28} {:>18} {:>18} {:>9}",
            "step (last - first set)",
            group(b1 - b0),
            group(h1 - h0),
            percent((h1 - h0) - (b1 - b0), b1 - b0)
        );
        subtract(&mut base, &first_base.functions()?);
        subtract(&mut head, &first_head.functions()?);
    }
    let mut diff: Vec<(i128, i128, i128, &String)> = base
        .keys()
        .chain(head.keys().filter(|k| !base.contains_key(*k)))
        .map(|k| {
            let (b, h) = (
                base.get(k).copied().unwrap_or(0),
                head.get(k).copied().unwrap_or(0),
            );
            (h - b, b, h, k)
        })
        .filter(|(d, ..)| *d != 0)
        .collect();
    diff.sort_by_key(|(d, ..)| std::cmp::Reverse(*d));
    let _ = writeln!(
        r,
        "\nFunctions (self cost{}), most more first:",
        if totals.len() > 1 { ", step" } else { "" }
    );
    let _ = writeln!(
        r,
        "{:>16} {:>16} {:>16}  function",
        "change", "base", "head"
    );
    let more = diff.iter().filter(|(d, ..)| *d > 0).take(o.top);
    let less = diff.iter().rev().filter(|(d, ..)| *d < 0).take(o.top);
    for (d, b, h, k) in more {
        let _ = writeln!(
            r,
            "{:>16} {:>16} {:>16}  {k}",
            group(*d),
            group(*b),
            group(*h)
        );
    }
    let _ = writeln!(r, "Most fewer:");
    for (d, b, h, k) in less {
        let _ = writeln!(
            r,
            "{:>16} {:>16} {:>16}  {k}",
            group(*d),
            group(*b),
            group(*h)
        );
    }
    Ok(r)
}

fn subtract(a: &mut HashMap<String, i128>, b: &HashMap<String, i128>) {
    for (k, v) in b {
        *a.entry(k.clone()).or_insert(0) -= v;
    }
}

fn set_name(set: Option<&Vec<(String, String)>>) -> String {
    let name = set
        .map(|s| {
            s.iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    if name.is_empty() {
        "(no --set)".to_owned()
    } else {
        name
    }
}

/// `1234567` as `1,234,567`.
fn group(n: i128) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `part` of `whole` as a signed percentage with two decimals.
fn percent(part: i128, whole: i128) -> String {
    if whole == 0 {
        return "-".to_owned();
    }
    let hundredths = part * 10_000 / whole;
    let sign = if hundredths < 0 { "-" } else { "+" };
    let abs = hundredths.unsigned_abs();
    format!("{sign}{}.{:02} %", abs / 100, abs % 100)
}

fn git_output(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
