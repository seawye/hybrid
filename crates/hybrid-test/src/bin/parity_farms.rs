//! Farm-rate and dupe check for non-`vanilla` profiles (#799, [`hybrid_test::farm`]);
//! started by `cargo xtask parity farms`, which prepares the farm worlds and passes the
//! recorder's class path.
//!
//! Runs every scenario of `--dir` (or the named ones) `--jobs` at a time: Vanilla's items
//! (bulk store, recorded once), Hybrid in the `vanilla` profile and in every `--variant`.
//! Writes `<out>/<name>.md` per world and `<out>/summary.md`; exit code 1 if an item kind of a
//! variant is out of the limits or a world failed to run.
//!
//! ```text
//! parity-farms --java <java> --agent <agent.jar> --classpath <cp> --work-dir <dir> --out <dir>
//!              --dir <scenario dir> [--jobs N] [--heap SIZE] [--tolerance PERCENT]
//!              [--slack ITEMS] --variant <name>=<profile>[:<toml file>]... [<scenario>...]
//! ```

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use hybrid_test::farm::{self, Limits, Variant, WorldResult};
use hybrid_test::scenario::Scenario;
use hybrid_test::soak::Java;

struct Args {
    java: Java,
    out: PathBuf,
    dir: PathBuf,
    jobs: usize,
    limits: Limits,
    variants: Vec<Variant>,
    only: Vec<String>,
}

fn variant(spec: &str) -> Result<Variant, String> {
    let (name, rest) = spec
        .split_once('=')
        .ok_or_else(|| format!("--variant {spec}: expected <name>=<profile>[:<toml file>]"))?;
    let (profile, config) = match rest.split_once(':') {
        Some((p, file)) => (
            p,
            std::fs::read_to_string(file).map_err(|e| format!("--variant {spec}: {file}: {e}"))?,
        ),
        None => (rest, String::new()),
    };
    Ok(Variant {
        name: name.to_owned(),
        profile: profile.to_owned(),
        config,
    })
}

fn args() -> Result<Args, String> {
    let mut java = Java {
        java: PathBuf::from("java"),
        agent: PathBuf::new(),
        classpath: String::new(),
        work_dir: PathBuf::from("."),
        heap: "4G".to_owned(),
    };
    let mut out = PathBuf::from("target/parity-farms");
    let mut dir = None;
    let mut jobs = 2;
    let mut limits = Limits {
        tolerance: 3.0,
        slack: 2,
    };
    let mut variants = Vec::new();
    let mut only = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--java" => java.java = value()?.into(),
            "--agent" => java.agent = value()?.into(),
            "--classpath" => java.classpath = value()?,
            "--work-dir" => java.work_dir = value()?.into(),
            "--heap" => java.heap = value()?,
            "--out" => out = value()?.into(),
            "--dir" => dir = Some(PathBuf::from(value()?)),
            "--jobs" => jobs = value()?.parse().map_err(|e| format!("--jobs: {e}"))?,
            "--tolerance" => {
                limits.tolerance = value()?.parse().map_err(|e| format!("--tolerance: {e}"))?;
            }
            "--slack" => limits.slack = value()?.parse().map_err(|e| format!("--slack: {e}"))?,
            "--variant" => variants.push(variant(&value()?)?),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s => only.push(s.to_owned()),
        }
    }
    if variants.is_empty() {
        return Err("no --variant".to_owned());
    }
    Ok(Args {
        java,
        out,
        dir: dir.ok_or("no --dir")?,
        jobs: jobs.max(1),
        limits,
        variants,
        only,
    })
}

fn main() -> std::process::ExitCode {
    let args = match args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("parity-farms: {e}");
            return std::process::ExitCode::from(2);
        }
    };
    let todo: Vec<Scenario> = match Scenario::all_in(&args.dir) {
        Ok(s) => s
            .into_iter()
            .filter(|s| args.only.is_empty() || args.only.contains(&s.name))
            .collect(),
        Err(e) => {
            eprintln!("parity-farms: {e}");
            return std::process::ExitCode::from(2);
        }
    };
    if todo.is_empty() {
        eprintln!(
            "parity-farms: no scenario in {} matches",
            args.dir.display()
        );
        return std::process::ExitCode::from(2);
    }
    let _ = std::fs::create_dir_all(&args.out);
    let started = Instant::now();
    let next = Mutex::new(0usize);
    let results: Mutex<Vec<(usize, WorldResult, f64)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..args.jobs.min(todo.len()) {
            scope.spawn(|| {
                loop {
                    let i = {
                        let mut n = next
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        *n += 1;
                        *n - 1
                    };
                    let Some(s) = todo.get(i) else { return };
                    let t = Instant::now();
                    println!("{}: {} ticks", s.name, s.ticks);
                    let file = args.dir.join(format!("{}.json", s.name));
                    let r = farm::run(
                        s,
                        &file,
                        &args.java,
                        &args.out.join(&s.name),
                        &args.variants,
                        args.limits,
                    );
                    let path = args.out.join(format!("{}.md", s.name));
                    if let Err(e) = std::fs::write(&path, &r.text) {
                        eprintln!("parity-farms: {}: {e}", path.display());
                    }
                    let secs = t.elapsed().as_secs_f64();
                    println!(
                        "{}: {} ({secs:.0} s)",
                        s.name,
                        r.error.as_deref().unwrap_or(if r.failures.is_empty() {
                            "ok"
                        } else {
                            "FAILED"
                        })
                    );
                    results
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push((i, r, secs));
                }
            });
        }
    });
    let mut results = results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    results.sort_by_key(|r| r.0);
    let names: Vec<&str> = args.variants.iter().map(|v| v.name.as_str()).collect();
    let mut summary = format!(
        "Farm-rate and dupe check (#799): {} against Vanilla ({} worlds, {:.1} min, tolerance \
         {} %, at least {} items)\n\n| world | result | seconds |\n|---|---|---|\n",
        names.join(", "),
        results.len(),
        started.elapsed().as_secs_f64() / 60.0,
        args.limits.tolerance,
        args.limits.slack
    );
    for (_, r, secs) in &results {
        let result = match (&r.error, r.failures.is_empty()) {
            (Some(e), _) => format!("ERROR: {}", e.lines().next().unwrap_or_default()),
            (None, true) => "ok".to_owned(),
            (None, false) => format!("**FAILED**: {}", r.failures.join("; ")),
        };
        let _ = writeln!(summary, "| {} | {result} | {secs:.0} |", r.name);
    }
    let failed = results
        .iter()
        .filter(|(_, r, _)| r.error.is_some() || !r.failures.is_empty())
        .count();
    let _ = write!(
        summary,
        "\n**{} of {} worlds within the limits.** Details per world: `<world>.md`.\n",
        results.len() - failed,
        results.len()
    );
    let path = args.out.join("summary.md");
    if let Err(e) = std::fs::write(&path, &summary) {
        eprintln!("parity-farms: {}: {e}", path.display());
    }
    print!("{summary}");
    if failed > 0 {
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}
