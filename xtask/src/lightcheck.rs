//! `cargo xtask light-check`: the guard that generated light depends only on the blocks. Each run
//! pregenerates a fresh Anvil world with a release-fast server (fixed seed, a square of
//! `--radius` blocks around 1000000, 1000000, `--workers` compute threads), stops the server and
//! runs `stored_world_light` (hybrid-light) on it: every chunk of the area but the outer ring
//! is lit again from its stored blocks and compared cell by cell with its stored light. Light
//! steps, light updates and feature writes into neighbours interleave differently in every run,
//! hence several runs. Fails when a chunk differs in any run. World and log of the last run in
//! `target/light-check/`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::Result;
use crate::robustness::free_port;
use crate::roundtrip::{Server, clean_env};
use crate::vanilla::remove_dir;

const SEED: &str = "114862964781274189";
/// The center of the area, in blocks (far from spawn: no chunks the start generated).
const CENTER: i32 = 1_000_000;
const START_LIMIT: Duration = Duration::from_secs(300);
const PREGEN_LIMIT: Duration = Duration::from_secs(3600);
const STOP_LIMIT: Duration = Duration::from_secs(120);

struct Args {
    runs: u32,
    radius: i32,
    workers: u32,
    binary: Option<PathBuf>,
    prepare: Option<PathBuf>,
}

fn parse(args: &[&str]) -> Result<Args> {
    let mut a = Args {
        runs: 4,
        radius: 384,
        workers: 4,
        binary: None,
        prepare: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let value = it
            .next()
            .copied()
            .ok_or_else(|| format!("light-check: {arg} needs a value"))?;
        let number = |v: &str| -> Result<u32> {
            v.parse::<u32>()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or_else(|| format!("light-check: {arg} needs a number from 1, got {v:?}"))
        };
        match *arg {
            "--runs" => a.runs = number(value)?,
            "--radius" => {
                a.radius = i32::try_from(number(value)?.max(48))
                    .map_err(|_| format!("light-check: --radius {value} is too large"))?;
            }
            "--workers" => a.workers = number(value)?,
            "--prepare" => a.prepare = Some(PathBuf::from(value)),
            "--binary" => a.binary = Some(PathBuf::from(value)),
            other => {
                return Err(format!(
                    "light-check: unknown argument {other} (--runs, --radius, --workers, --binary, --prepare)"
                ));
            }
        }
    }
    Ok(a)
}

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let a = parse(args)?;
    if a.binary.is_none() {
        crate::idlecpu::build(root, true, false)?;
    }
    let binary = a.binary.clone().unwrap_or_else(|| {
        crate::target_dir(root)
            .join("release-fast")
            .join("hybrid")
    });
    let out = crate::target_dir(root).join("light-check");
    // The compared chunks: the pregenerated square without its outer ring.
    let (low, high) = ((CENTER - a.radius) >> 4, (CENTER + a.radius) >> 4);
    let area = format!("{},{},{},{}", low + 1, low + 1, high - 1, high - 1);
    let mut failed = Vec::new();
    for run in 1..=a.runs {
        let t = Instant::now();
        remove_dir(&out)?;
        std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let chunks = pregen(&binary, &out, &a)?;
        let pregen_s = t.elapsed().as_secs_f64();
        let world = out.join("world/dimensions/minecraft/overworld");
        if let Some(path) = &a.prepare {
            // The nightly runs the same test in nextest alongside the Vanilla comparison.
            return std::fs::write(
                path,
                format!(
                    "HYBRID_STORED_LIGHT_WORLD={}\nHYBRID_STORED_LIGHT_AREA={area}\n",
                    world.display()
                ),
            )
            .map_err(|e| format!("{}: {e}", path.display()));
        }
        let (ok, summary) = check(root, &world, &area)?;
        println!(
            "light-check run {run}/{}: {chunks} chunks pregenerated in {pregen_s:.0} s; {summary}",
            a.runs
        );
        if !ok {
            failed.push(run);
        }
    }
    if failed.is_empty() {
        println!(
            "light-check: stored light matches the blocks in all {} runs",
            a.runs
        );
        Ok(())
    } else {
        Err(format!(
            "light-check: stored light differs from the light of the blocks in runs {failed:?} \
             (world of the last run in {})",
            out.display()
        ))
    }
}

/// Pregenerates the square into a fresh world in `dir`; returns the server's chunk count.
fn pregen(binary: &Path, dir: &Path, a: &Args) -> Result<String> {
    let mut cmd = Command::new(binary);
    clean_env(&mut cmd);
    cmd.current_dir(dir)
        .env("HYBRID_EULA", "true")
        .env("HYBRID_COLOR", "never")
        .env("HYBRID_SERVER_IP", "127.0.0.1")
        .env("HYBRID_SERVER_PORT", free_port()?.to_string())
        .env("HYBRID_ONLINE_MODE", "false")
        .env("HYBRID_LEVEL_SEED", SEED)
        .env("HYBRID_STORAGE__WORLD_FORMAT", "anvil")
        .env(
            "HYBRID_PERFORMANCE__THREADS__COMPUTE",
            a.workers.to_string(),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    let mut console = child.stdin.take().ok_or("no server stdin")?;
    let mut server = Server::attach(child, &dir.join("run.log"))?;
    let result = (|| {
        server.wait_for("Done (", START_LIMIT)?;
        for line in [
            format!(
                "hybrid pregen start center {CENTER} {CENTER} radius {} shape square",
                a.radius
            ),
            "hybrid pregen confirm".to_owned(),
        ] {
            writeln!(console, "{line}").map_err(|e| format!("server console: {e}"))?;
            server.pause(Duration::from_millis(200));
        }
        server.wait_for("Pregeneration of ", PREGEN_LIMIT)?;
        let finished = |l: &&String| l.contains("Pregeneration of ") && l.contains(" finished: ");
        let until = Instant::now() + PREGEN_LIMIT;
        while !server.seen.iter().any(|l| finished(&l)) {
            if !server.pump() || Instant::now() > until {
                return Err("the pregeneration did not finish".to_owned());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let done = server
            .seen
            .iter()
            .rev()
            .find(finished)
            .ok_or("the pregeneration did not finish")?;
        let chunks = done
            .split(" finished: ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap_or("?")
            .to_owned();
        writeln!(console, "stop").map_err(|e| format!("server console: {e}"))?;
        let until = Instant::now() + STOP_LIMIT;
        while server.pump() {
            if Instant::now() > until {
                return Err("the server did not stop in time".to_owned());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(chunks)
    })();
    let _ = server.child.kill();
    let _ = server.child.wait();
    server.pump();
    result.map_err(|e| format!("{e}; see {}", dir.join("run.log").display()))
}

/// Runs `stored_world_light` on `world`; whether it passed and its summary.
fn check(root: &Path, world: &Path, area: &str) -> Result<(bool, String)> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(&cargo)
        .current_dir(root)
        .args(["test", "--profile", "release-fast", "--locked"])
        .args(["-p", "hybrid-light", "--test", "stored_world_light"])
        .args(["--", "--ignored", "--nocapture"])
        .env("HYBRID_STORED_LIGHT_WORLD", world)
        .env("HYBRID_STORED_LIGHT_AREA", area)
        .env("HYBRID_LIGHT_VERBOSE", "20")
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("cargo test: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let ok = output.status.success();
    if !ok {
        print!("{text}");
    }
    let summary = text
        .lines()
        .filter(|l| l.starts_with("differing chunks:") || l.contains(" identical;"))
        .collect::<Vec<_>>()
        .join("; ");
    Ok((ok, summary))
}
