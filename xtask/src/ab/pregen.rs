//! `cargo xtask ab <A> <B> -- pregen`: pre-generation throughput of two builds on the A/B
//! machine with the same driver for both (scripts/bench/pregen-ab.py): fresh world with a fixed
//! seed, the server pinned to the same CPUs, a warm-up area, then the measured square area per
//! worker count and radius. Each run of a side starts the server once per worker count and
//! radius; `ab` alternates the sides (A B, B A, ...) under its one hold of the lock. With
//! `--chunky` each also pregenerates the same areas with the Bukkit plugin Chunky (plugin chunk
//! requests through the Open Bukkit Layer, which the server sets up itself), with
//! `--chunky-working <n,...>` also with that many chunks in flight (Chunky's
//! `chunky.maxWorkingCount`). `--b-layer <dir>` gives side B's Chunky runs a layer build of its
//! own (the files of `plugins/openbukkit/`) instead of the released one, for layer changes.
//! `--generator <name>=<file.soul>` generates the overworld with the generator `plugin:<name>` of
//! that native plugin on both sides (not with Chunky).
//! `--trace` adds each run's memory over time to its line (one sample a second; the samples'
//! commands cost the server a little, so compare traced runs only with traced runs).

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
    /// `--chunky`: the Chunky jar, staged in the run directory by the caller.
    pub(super) chunky: Option<std::path::PathBuf>,
    /// Whether `--chunky` was given.
    pub(super) wants_chunky: bool,
    /// `--chunky-working`: Chunky's chunks in flight of the extra Chunky runs.
    working: Vec<String>,
    /// `--b-layer`: the layer build side B's Chunky runs install.
    pub(super) b_layer: Option<std::path::PathBuf>,
    /// The `--b-layer` files as a tar archive, staged in the run directory by the caller.
    pub(super) layer_tar: Option<std::path::PathBuf>,
    /// `--generator`: the generator's name and its plugin, staged in the run directory by the
    /// caller.
    pub(super) generator: Option<(String, std::path::PathBuf)>,
    /// `--trace`: memory samples over time in each run's line.
    trace: bool,
}

/// Reads `pregen [--workers <n,...>] [--radius <blocks,...>] [--cpus <list>|auto] [--chunky]
/// [--chunky-working <n,...>] [--b-layer <dir>] [--generator <name>=<file.soul>] [--trace]`.
pub(super) fn parse(inner: &[&str]) -> Result<Args> {
    let mut a = Args {
        workers: "1,4".into(),
        radius: "1024".into(),
        cpus: "auto".into(),
        chunky: None,
        wants_chunky: false,
        working: Vec::new(),
        b_layer: None,
        layer_tar: None,
        generator: None,
        trace: false,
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
        if *arg == "--chunky" {
            a.wants_chunky = true;
            continue;
        }
        if *arg == "--trace" {
            a.trace = true;
            continue;
        }
        let value = it
            .next()
            .copied()
            .ok_or(format!("pregen {arg} needs a value"))?;
        match *arg {
            "--workers" => a.workers = numbers(arg, value)?,
            "--radius" => a.radius = numbers(arg, value)?,
            "--chunky-working" => {
                a.working = numbers(arg, value)?.split(',').map(str::to_owned).collect();
                a.wants_chunky = true;
            }
            "--b-layer" => {
                let dir = std::path::PathBuf::from(value);
                if !dir.join("plugin.toml").is_file() {
                    return Err(format!(
                        "pregen --b-layer needs a layer build (plugin.toml in {value})"
                    ));
                }
                a.b_layer = Some(dir);
                a.wants_chunky = true;
            }
            "--generator" => {
                let named = value.split_once('=').filter(|(name, file)| {
                    let plain = |c: char| c.is_ascii_alphanumeric() || "_-.:".contains(c);
                    name.chars().all(plain) && Path::new(file).is_file()
                });
                let (name, file) = named.ok_or(format!(
                    "pregen --generator needs <name>=<file.soul>, got {value:?}"
                ))?;
                a.generator = Some((name.to_owned(), file.into()));
            }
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
                    "pregen: unknown argument {other} (--workers, --radius, --cpus, --chunky, \
                     --chunky-working, --b-layer, --generator, --trace)"
                ));
            }
        }
    }
    if a.generator.is_some() && a.wants_chunky {
        return Err("pregen: --generator does not go with Chunky runs".into());
    }
    Ok(a)
}

/// Packs the `--b-layer` files into `dest` (a tar archive).
pub(super) fn pack_layer(dir: &Path, dest: &Path) -> Result<()> {
    let status = Command::new("tar")
        .arg("-C")
        .arg(dir)
        .arg("-cf")
        .arg(dest)
        .arg(".")
        .status()
        .map_err(|e| format!("tar: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("tar of {} failed: {status}", dir.display()))
    }
}

/// Puts both builds, the driver, the Chunky jar of `--chunky` and the layer of `--b-layer`
/// (`run/B-layer`) on `host` (under the pair's lock): `run/A`, `run/B`, each with the shared
/// `cache`.
pub(super) fn prepare(host: &str, binaries: [&Path; 2], driver: &Path, args: &Args) -> Result<()> {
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
    if let Some(jar) = &args.chunky {
        ssh(host, &format!("cat > {REMOTE}/run/Chunky.jar"), Some(jar))?;
    }
    if let Some((_, plugin)) = &args.generator {
        ssh(
            host,
            &format!("cat > {REMOTE}/run/Generator.soul"),
            Some(plugin),
        )?;
    }
    if let Some(tar) = &args.layer_tar {
        ssh(
            host,
            &format!("mkdir -p {REMOTE}/run/B-layer && tar -xf - -C {REMOTE}/run/B-layer"),
            Some(tar),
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
    let mut modes = String::from("builtin");
    if a.chunky.is_some() {
        modes.push_str(",chunky");
        for n in &a.working {
            modes.push_str(",chunky");
            modes.push_str(n);
        }
    }
    let layer = if label == "B" && a.layer_tar.is_some() {
        format!(" {REMOTE}/run/B-layer")
    } else {
        String::new()
    };
    let trace = if a.trace { "PREGEN_AB_TRACE=1 " } else { "" };
    let generator = a.generator.as_ref().map_or(String::new(), |(name, _)| {
        format!("PREGEN_AB_GENERATOR='{name}' ")
    });
    let cmd = format!(
        "cd {REMOTE}/run && {trace}{generator}python3 pregen-ab.py {REMOTE}/run/{label} '{}' '{}' '{}' \
         '{modes}'{layer}",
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
        let mut n = format!("{} workers r{}", r["threads"], r["radius"]);
        if let Some(mode) = r["mode"].as_str().filter(|&m| m != "builtin") {
            n = format!("{mode} {n}");
        }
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
