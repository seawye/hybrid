//! `cargo xtask ab <A> <B> -- pregen`: pre-generation throughput of two builds on the A/B
//! machine with the same driver for both (scripts/bench/pregen-ab.py): fresh world with a fixed
//! seed, the server pinned to the same CPUs, a warm-up area, then the measured square area per
//! worker count and radius. Each run of a side starts the server once per worker count and
//! radius; `ab` alternates the sides (A B, B A, ...) under its one hold of the lock.

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::Result;

/// The working directory on the A/B machine: `run/` (both builds and the driver of the pair
/// being measured, deleted when it ends) and `cache/` (the Vanilla data and the hardware score
/// both builds share, kept between pairs).
pub(super) const REMOTE: &str = "/var/tmp/hybrid-ab";
/// The driver in the repository.
pub(super) const DRIVER: &str = "scripts/bench/pregen-ab.py";

/// What `pregen` measures.
pub(super) struct Args {
    workers: String,
    radius: String,
    cpus: String,
}

/// Reads `pregen [--workers <n,...>] [--radius <blocks,...>] [--cpus <list>|auto]`.
pub(super) fn parse(inner: &[&str]) -> Result<Args> {
    let mut a = Args {
        workers: "1,4".into(),
        radius: "1024".into(),
        cpus: "auto".into(),
    };
    let numbers = |arg: &str, v: &str| -> Result<String> {
        let ok = v.split(',').all(|n| n.parse::<u32>().is_ok_and(|n| n >= 1));
        if ok {
            Ok(v.to_owned())
        } else {
            Err(format!(
                "pregen {arg} needs numbers separated by commas, got {v:?}"
            ))
        }
    };
    let mut it = inner.iter().skip(1);
    while let Some(arg) = it.next() {
        let value = it
            .next()
            .copied()
            .ok_or(format!("pregen {arg} needs a value"))?;
        match *arg {
            "--workers" => a.workers = numbers(arg, value)?,
            "--radius" => a.radius = numbers(arg, value)?,
            "--cpus" => {
                let list = !value.is_empty()
                    && value
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == ',' || c == '-');
                if value != "auto" && !list {
                    return Err(format!(
                        "pregen --cpus needs a CPU list or auto, got {value:?}"
                    ));
                }
                a.cpus = value.into();
            }
            other => {
                return Err(format!(
                    "pregen: unknown argument {other} (--workers, --radius, --cpus)"
                ));
            }
        }
    }
    Ok(a)
}

/// Puts both builds and the driver on `host` (under the pair's lock): `run/A`, `run/B`, each
/// with the shared `cache`.
pub(super) fn prepare(host: &str, binaries: [&Path; 2], driver: &Path) -> Result<()> {
    ssh(
        host,
        &format!(
            "rm -rf {REMOTE}/run && mkdir -p {REMOTE}/cache {REMOTE}/run/A {REMOTE}/run/B && \
             ln -s ../../cache {REMOTE}/run/A/cache && ln -s ../../cache {REMOTE}/run/B/cache"
        ),
        None,
    )?;
    for (label, binary) in ["A", "B"].into_iter().zip(binaries) {
        let dest = format!("{REMOTE}/run/{label}/hybrid");
        ssh(
            host,
            &format!("cat > {dest} && chmod 755 {dest}"),
            Some(binary),
        )?;
    }
    ssh(
        host,
        &format!("cat > {REMOTE}/run/pregen-ab.py"),
        Some(driver),
    )
}

/// Deletes the pair's builds and worlds on `host` (the shared cache stays).
pub(super) fn cleanup(host: &str) {
    if let Err(e) = ssh(host, &format!("rm -rf {REMOTE}/run"), None) {
        println!("   {host}: could not delete {REMOTE}/run: {e}");
    }
}

/// One run of side `label` (A or B): every worker count and radius; `{"runs": [...]}` with
/// one driver line each. A failed run (crash, timeout) keeps the lines it got.
pub(super) fn measure(host: &str, a: &Args, label: &str) -> Result<Value> {
    let cmd = format!(
        "cd {REMOTE}/run && python3 pregen-ab.py {REMOTE}/run/{label} '{}' '{}' '{}'",
        a.cpus, a.workers, a.radius
    );
    let out = Command::new("ssh")
        .args([host, &cmd])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("ssh: {e}"))?;
    let runs: Vec<Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    for r in &runs {
        println!("   {r}");
    }
    if !out.status.success() {
        println!("   run failed: pregen-ab.py exited with {}", out.status);
    }
    Ok(if runs.is_empty() {
        Value::Null
    } else {
        json!({ "runs": runs })
    })
}

/// The compared numbers of one run.
pub(super) fn metrics(result: &Value) -> Vec<(String, Option<f64>)> {
    let mut out = Vec::new();
    for r in result["runs"].as_array().into_iter().flatten() {
        let n = format!("{} workers r{}", r["threads"], r["radius"]);
        let m = &r["measured"];
        out.push((format!("{n}: chunks/s"), m["chunks_per_s"].as_f64()));
        out.push((format!("{n}: CPU ms/chunk"), m["cpu_ms_per_chunk"].as_f64()));
        out.push((format!("{n}: peak RSS MiB"), r["peak_rss_mib"].as_f64()));
    }
    out
}

/// Runs `command` on `host`, with `input` as its stdin.
fn ssh(host: &str, command: &str, input: Option<&Path>) -> Result<()> {
    let stdin = match input {
        Some(p) => {
            Stdio::from(std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?)
        }
        None => Stdio::null(),
    };
    crate::devenv::run(Command::new("ssh").args([host, command]).stdin(stdin))
}
