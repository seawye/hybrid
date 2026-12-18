//! The `chunks` scenario: Hybrid's chunk throughput and how fast a teleport arrives, measured
//! every night and gated against its own last published nights (`benchmarks/gate.toml`).
//!
//! 1. Pre-generation like the A/B pregen driver (`scripts/bench/pregen-ab.py`): a fresh world, a
//!    warm-up square of radius 512 blocks around 0, 0, then the measured square of radius 1024
//!    blocks around 1 000 000, 1 000 000 with `/hybrid pregen`, once with 1 and once with 4
//!    compute workers; chunks per second from `confirm` until the finish line in the log.
//! 2. Teleports into that area after a restart (generated, nothing loaded): one bot sends
//!    `/tp` to [`TELEPORTS`] points 600 blocks apart; from the command until the first chunk of
//!    its new view arrived and until all of them did (loadbot `hop_first_ms`, `hop_view_ms`).
//! 3. Loading in fast flight, [`PASSES`] times after a restart each: [`LANES`] bots at the west
//!    edge of the area, 416 blocks apart (their views do not overlap), fly 1 664 blocks east at
//!    up to [`FLIGHT_SPEED`] blocks per second, waiting at every chunk they do not have yet
//!    (loadbot `to`); chunks received per second until the last of them is at its end with its
//!    whole view.

use super::{Ctx, commands, median, options, reset, start_with};
use crate::Result;
use crate::loadtest::{Session, Target, bench_cmd, bench_json, round};
use serde_json::{Value, json};
use std::time::Duration;

/// The measured square: center and radius in blocks; the warm-up square around 0, 0.
const CENTER: i32 = 1_000_000;
const RADIUS: i32 = 1024;
const WARM_UP: i32 = 512;
/// The compute workers of the two pre-generation runs.
const WORKERS: [u32; 2] = [1, 4];
/// Teleport targets: every combination of these offsets from the center.
const OFFSETS: [i32; 3] = [-600, 0, 600];
const TELEPORTS: usize = OFFSETS.len() * OFFSETS.len();
/// Flight: bots (one lane each), passes and the speed limit in blocks per second (far above
/// what any server delivers: the chunks set the pace).
const LANES: i32 = 5;
const PASSES: usize = 3;
const FLIGHT_SPEED: u32 = 1000;
/// Lanes start this far inside the area's west and south edges: the view (10 chunks) and a
/// chunk of margin stay in the generated square.
const EDGE: i32 = 192;
/// Cruise altitude of the bots, above all terrain.
const Y: i32 = 300;
/// Longest wait for one pre-generation, a teleport's whole view and a pass.
const PREGEN_TIMEOUT_S: u32 = 1800;
const TELEPORT_TIMEOUT: Duration = Duration::from_secs(60);
const PASS_TIMEOUT: Duration = Duration::from_secs(300);

/// [`super::Kind::Chunks`] on one Hybrid profile.
pub(super) fn chunks(
    ctx: &mut Ctx,
    server: &str,
    target: Target,
    profile: Option<&str>,
) -> Result<Value> {
    if target != Target::Hybrid {
        return Err("unsupported: Hybrid's pregen command and rule profiles only".into());
    }
    let mut r = json!({
        "method": format!(
            "/hybrid pregen: warm-up square radius {WARM_UP} around 0 0, then the square \
             radius {RADIUS} around {CENTER} {CENTER}, compute workers {WORKERS:?}; after a \
             restart {TELEPORTS} /tp of one bot 600 blocks apart in that area; {PASSES} passes \
             (restart each) of {LANES} bots flying 1664 blocks east through it at up to \
             {FLIGHT_SPEED} blocks/s"
        ),
    });
    for workers in WORKERS {
        let (rate, cpu, chunks) = pregen(ctx, server, profile, workers)?;
        r[format!("pregen_chunks_per_s_{workers}")] = round(Some(rate));
        r[format!("pregen_cpu_ms_per_chunk_{workers}")] = round(Some(cpu));
        r["pregen_chunks"] = json!(chunks);
    }
    // The world of the last pre-generation stays for the teleports and the flights.
    let (first, view) = in_session(ctx, profile, 1, teleports)?;
    r["teleports"] = json!(first.len());
    r["teleport_first_chunk_ms"] = round(median(first));
    r["teleport_full_view_ms_max"] = round(view.iter().copied().reduce(f64::max));
    r["teleport_full_view_ms"] = round(median(view));
    let mut rates = Vec::new();
    for _ in 0..PASSES {
        rates.push(in_session(ctx, profile, LANES as u64, flight)?);
    }
    r["flight_passes_chunks_per_s"] =
        json!(rates.iter().map(|v| round(Some(*v))).collect::<Vec<_>>());
    r["flight_load_chunks_per_s"] = round(median(rates));
    Ok(r)
}

/// One pre-generation in a fresh world with `workers` compute workers: (chunks per second, CPU
/// ms per chunk, chunks) of the measured square.
fn pregen(
    ctx: &mut Ctx,
    server: &str,
    profile: Option<&str>,
    workers: u32,
) -> Result<(f64, f64, u64)> {
    let limits = ctx.profile.clone();
    reset(ctx, "hybrid", &limits)?;
    let env = format!("HYBRID_PERFORMANCE__THREADS__COMPUTE={workers}");
    let started = start_with(&ctx.host, Target::Hybrid, profile, &[&env])?;
    if let Some(v) = started["version"].as_str() {
        ctx.versions.insert(server.to_owned(), v.to_owned());
    }
    let result = (|| -> Result<(f64, f64, u64)> {
        area(ctx, 0, WARM_UP)?;
        // The finish line of the warm-up must lie in an earlier second than the measured
        // run's start (`timed` reads the log from that second on).
        std::thread::sleep(Duration::from_secs(2));
        let cpu = || -> Result<f64> {
            Ok(bench_json(&ctx.host, &["cpu", "hybrid"])?["cpu_s"]
                .as_f64()
                .unwrap_or(0.0))
        };
        let cpu0 = cpu()?;
        let (seconds, chunks) = area(ctx, CENTER, RADIUS)?;
        let cpu_ms = (cpu()? - cpu0) * 1000.0 / chunks as f64;
        Ok((chunks as f64 / seconds, cpu_ms, chunks))
    })();
    let _ = bench_cmd(&ctx.host, &["stop", "hybrid"]);
    result
}

/// `/hybrid pregen` of the square of `radius` blocks around `center`, `center`: (seconds from
/// `confirm` until the finish line, chunks).
fn area(ctx: &Ctx, center: i32, radius: i32) -> Result<(f64, u64)> {
    let sent = commands(
        &ctx.host,
        Target::Hybrid,
        &[format!(
            "hybrid pregen start center {center} {center} radius {radius} shape square"
        )],
    )?;
    if sent["failed"].as_u64() != Some(0) {
        return Err(format!("pregen start: {}", sent["errors"]));
    }
    std::thread::sleep(Duration::from_millis(500));
    let done = bench_json(
        &ctx.host,
        &[
            "timed",
            "hybrid",
            &PREGEN_TIMEOUT_S.to_string(),
            "Pregeneration of .* (finished|cancelled)",
            "hybrid",
            "pregen",
            "confirm",
        ],
    )?;
    let line = done["line"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            format!(
                "pregen: hybrid-bench timed returned no log line on {}. \
             Update the remote hybrid-bench helper",
                ctx.host
            )
        })?;
    let seconds = done["seconds"].as_f64().ok_or("pregen: no time")?;
    let chunks: String = line
        .split_once("finished: ")
        .ok_or_else(|| format!("pregen did not finish: {line}"))?
        .1
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .filter(char::is_ascii_digit)
        .collect();
    let chunks: u64 = chunks
        .parse()
        .map_err(|_| format!("pregen: no chunk count in {line}"))?;
    Ok((seconds, chunks))
}

/// Starts the server on the existing world (nothing loaded), lets `bots` op'd bots join at the
/// spawn and runs `work` with them; stops the server again.
fn in_session<T>(
    ctx: &mut Ctx,
    profile: Option<&str>,
    bots: u64,
    work: fn(&mut Session) -> Result<T>,
) -> Result<T> {
    start_with(&ctx.host, Target::Hybrid, profile, &[])?;
    let o = options(&[], 0, 0);
    let result = Session::open(&ctx.host, Target::Hybrid, &o, &["--movement", "still"]).and_then(
        |mut session| {
            let r = (|| {
                session.bot(&format!("target {bots}"))?;
                if !session.wait_online(bots)? {
                    return Err(format!("{bots} bots could not join"));
                }
                commands(
                    &ctx.host,
                    Target::Hybrid,
                    &[
                        "op @a".to_owned(),
                        "gamerule player_movement_check false".to_owned(),
                    ],
                )?;
                // The bots' first views at the spawn arrive before the measurement.
                std::thread::sleep(Duration::from_secs(5));
                work(&mut session)
            })();
            session.close();
            r
        },
    );
    let _ = bench_cmd(&ctx.host, &["stop", "hybrid"]);
    result
}

/// The loadbot's samples of `key` reported after `since` (session seconds).
fn samples(session: &Session, key: &str, since: f64) -> Result<Vec<f64>> {
    let d = session.data.lock().map_err(|_| "poisoned")?;
    Ok(d.bots
        .iter()
        .filter(|(t, _)| *t >= since)
        .flat_map(|(_, r)| r[key].as_array().cloned().unwrap_or_default())
        .filter_map(|v| v.as_f64())
        .collect())
}

/// Waits until `n` samples of `key` arrived after `since`.
fn wait_samples(
    session: &Session,
    key: &str,
    since: f64,
    n: usize,
    timeout: Duration,
) -> Result<Vec<f64>> {
    loop {
        let got = samples(session, key, since)?;
        if got.len() >= n {
            return Ok(got);
        }
        if session.now() - since > timeout.as_secs_f64() {
            return Err(format!(
                "{} of {n} `{key}` samples within {} s",
                got.len(),
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The teleports of the first bot: (first chunk ms, full view ms) of each.
fn teleports(session: &mut Session) -> Result<(Vec<f64>, Vec<f64>)> {
    let (mut first, mut view) = (Vec::new(), Vec::new());
    for dx in OFFSETS {
        for dz in OFFSETS {
            let since = session.now();
            session.bot(&format!(
                "say @bot00000 /tp @s {}.5 {Y} {}.5",
                CENTER + dx,
                CENTER + dz
            ))?;
            view.extend(wait_samples(
                session,
                "hop_view_ms",
                since,
                1,
                TELEPORT_TIMEOUT,
            )?);
            first.extend(samples(session, "hop_first_ms", since)?);
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    Ok((first, view))
}

/// One flight pass: chunks the bots received per second from the start until the last of
/// them is at the end of its lane with its whole view.
fn flight(session: &mut Session) -> Result<f64> {
    let west = CENTER - RADIUS + EDGE;
    let length = 2 * (RADIUS - EDGE);
    let since = session.now();
    for i in 0..LANES {
        let z = west + i * length / (LANES - 1);
        session.bot(&format!("say @bot{i:05} /tp @s {west}.5 {Y} {z}.5"))?;
        // `say` keeps only the newest text: every bot reads it before the next one (a tick).
        std::thread::sleep(Duration::from_millis(250));
    }
    wait_samples(
        session,
        "hop_view_ms",
        since,
        LANES as usize,
        TELEPORT_TIMEOUT,
    )?;
    std::thread::sleep(Duration::from_secs(2));
    let chunks = |session: &Session| -> Result<Option<(f64, u64)>> {
        let d = session.data.lock().map_err(|_| "poisoned")?;
        Ok(d.bots
            .last()
            .and_then(|(t, r)| Some((*t, r["chunks"].as_u64()?))))
    };
    let (_, before) = chunks(session)?.ok_or("no loadbot report")?;
    let start = session.now();
    session.bot(&format!("movement to:{FLIGHT_SPEED}:{length}:0"))?;
    let times = wait_samples(session, "to_ms", start, LANES as usize, PASS_TIMEOUT)?;
    let last = times.iter().copied().fold(0.0, f64::max) / 1e3;
    // The first report after the last bot was done counts every chunk of the pass.
    let done = session.now();
    let after = loop {
        if let Some((t, c)) = chunks(session)?
            && t > done
        {
            break c;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    session.bot("movement still")?;
    if last <= 0.0 {
        return Err("the flight took no time".into());
    }
    Ok(after.saturating_sub(before) as f64 / last)
}
