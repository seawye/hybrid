//! Soak runs (#166): long parity scenarios (one to several game days) against Vanilla.
//!
//! Soak scenarios are the files in `scenarios/soak/` (the scenario format of
//! [`crate::scenario`]); they run tens of thousands of ticks with the game rules of a real server
//! on (random ticks, mob spawning, day cycle, weather). No trace is held in memory: both sides
//! stream their frames, and frames compare by [`Trace::checksum`].
//!
//! 1. Vanilla's run is recorded once per scenario and golden key (Minecraft version, jar,
//!    harness version, scenario and recorder hash) into the bulk store `<bulk>/soak/`: `<name>-<sha>.sums`
//!    holds the checksum of every frame (little-endian `u64`, frame 0 first), `<name>-<sha>/`
//!    the full frame every [`SNAPSHOT`] ticks (one-frame traces, for looking at the state).
//!    The recorder streams the frames (`ScenarioRecorder --stream`).
//! 2. Hybrid runs the scenario (the server's parallel execution) and compares the checksum
//!    of every frame. At the first frame that differs it stops.
//! 3. Vanilla records again exactly up to that tick; its checksums on the way must equal the
//!    stored ones (else Vanilla's run is not reproducible, which the report says). The two
//!    frames of that tick are diffed in full ([`Trace::diff`]) and written to
//!    `<out>/<name>/{vanilla,hybrid}-<tick>.json`; `<out>/<name>.md` is the report.
//!
//! A known divergence (`scenarios/divergences/<name>.toml`, like for every scenario) marks a
//! first divergence at exactly its tick as known.
#![allow(
    clippy::cast_precision_loss,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

use std::fmt::Write as _;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::golden;
use crate::runner;
use crate::scenario::Scenario;
use crate::trace::{Frame, Trace};
use crate::world::Execution;

/// Every this many ticks the full Vanilla frame is kept next to its checksums.
pub const SNAPSHOT: u32 = 6000;

/// Differences written per divergence.
const DIFF_LIMIT: usize = 200;

/// Ticks of a game day.
const DAY: u32 = 24_000;

/// The Java recorder on the pinned jar (from `cargo xtask parity soak`).
#[derive(Clone, Debug)]
pub struct Java {
    pub java: PathBuf,
    pub agent: PathBuf,
    pub classpath: String,
    pub work_dir: PathBuf,
    /// The recorder JVM's `-Xmx`.
    pub heap: String,
}

/// How a soak scenario ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Every frame equals Vanilla's.
    Same,
    /// The first frame that differs.
    Diverges { tick: u32, known: bool },
    /// The time limit ended the run after this many ticks without a difference; `Stopped(0)`:
    /// before anything was compared (also while Vanilla was still recording).
    Stopped(u32),
    /// The run failed (recorder, Hybrid panic, ...).
    Error(String),
    /// Not started: the time limit was reached before its turn (a short budget leaves some
    /// scenarios for another night, #439).
    Skipped,
}

/// The result of one soak scenario.
#[derive(Clone, Debug)]
pub struct Report {
    pub name: String,
    pub ticks: u32,
    pub verdict: Verdict,
    /// Time of the Vanilla recording, if it was recorded in this run.
    pub vanilla: Option<Duration>,
    /// Time of the Hybrid run and the ticks it ran.
    pub hybrid: Duration,
    pub ran: u32,
    /// What changed in the region during Hybrid's run (up to the first divergence).
    pub activity: Activity,
}

/// What changes in the region from frame to frame: a run without any of it is idle, and its
/// "same as Vanilla" says little.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    /// Frames compared with the one before.
    pub ticks: u32,
    /// Blocks whose state changed.
    pub blocks: u64,
    /// Block entities whose data changed, came or went.
    pub block_entities: u64,
    /// Entities that came (per type, the rise of its count).
    pub spawns: u64,
    /// Entities that went.
    pub deaths: u64,
    /// Item entities that came.
    pub items: u64,
    /// Score and storage lines that changed, came or went (`"scores"` scenarios).
    pub scores: u64,
    /// Command blocks in the region (last frame) and those that ran a command during the run
    /// (`LastExecution` within the run's game time, #352).
    pub command_blocks: u32,
    pub command_blocks_run: u32,
}

impl Activity {
    /// Whether nothing changed but entities moving.
    pub fn idle(&self) -> bool {
        self.blocks == 0
            && self.block_entities == 0
            && self.spawns == 0
            && self.deaths == 0
            && self.scores == 0
            && self.command_blocks_run == 0
    }

    /// The counts per 100 ticks.
    pub fn per_100(&self) -> String {
        let rate = |n: u64| n as f64 * 100.0 / f64::from(self.ticks.max(1));
        let mut s = format!(
            "{:.1} blocks, {:.1} block entities, +{:.1}/-{:.1} entities, {:.1} items",
            rate(self.blocks),
            rate(self.block_entities),
            rate(self.spawns),
            rate(self.deaths),
            rate(self.items)
        );
        if self.scores > 0 {
            let _ = std::fmt::Write::write_fmt(
                &mut s,
                format_args!(", {:.1} scores", rate(self.scores)),
            );
        }
        if self.command_blocks > 0 {
            let _ = std::fmt::Write::write_fmt(
                &mut s,
                format_args!(
                    ", {} of {} command blocks ran",
                    self.command_blocks_run, self.command_blocks
                ),
            );
        }
        s
    }
}

type LastFrame = (
    crate::trace::Blocks,
    std::collections::BTreeMap<String, u64>,
    Vec<String>,
    Vec<String>,
);

/// The entries only one of two sorted lists has.
fn sorted_changes(old: &[String], new: &[String]) -> u64 {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < old.len() || j < new.len() {
        match (old.get(i), new.get(j)) {
            (Some(x), Some(y)) if x == y => (i, j) = (i + 1, j + 1),
            (Some(x), Some(y)) if x < y => (i, n) = (i + 1, n + 1),
            (Some(_), None) => (i, n) = (i + 1, n + 1),
            _ => (j, n) = (j + 1, n + 1),
        }
    }
    n
}

/// The `LastExecution` of a command block's traced data, if it is one.
#[allow(
    clippy::option_option,
    reason = "None: no command block; Some(None): one that never ran"
)]
fn command_block_run(entry: &str) -> Option<Option<i64>> {
    const KEY: &str = "\"LastExecution\":";
    if !entry.contains("\"id\":\"minecraft:command_block\"") {
        return None;
    }
    Some(entry.find(KEY).and_then(|at| {
        entry[at + KEY.len()..]
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .next()
            .and_then(|n| n.parse().ok())
    }))
}

/// Counts the [`Activity`] of a stream of frames.
#[derive(Default)]
struct ActivityMeter {
    activity: Activity,
    /// The last frame's blocks, entities per type, block entities and scores.
    last: Option<LastFrame>,
    /// The command blocks (by position) that ran during the run.
    ran: std::collections::BTreeSet<String>,
}

impl ActivityMeter {
    fn frame(&mut self, frame: &Frame) {
        let mut kinds = std::collections::BTreeMap::new();
        for e in &frame.entities {
            *kinds.entry(e.kind.clone()).or_insert(0u64) += 1;
        }
        // Command blocks: the game time starts at 0, so a `LastExecution` up to this frame's
        // tick is a run of this scenario (saved worlds keep older, larger ones).
        let mut command_blocks = 0;
        for e in &frame.block_entities {
            if let Some(last) = command_block_run(e) {
                command_blocks += 1;
                if last.is_some_and(|t| (1..=i64::from(frame.tick) + 1).contains(&t)) {
                    let pos = e.split(' ').next().unwrap_or_default();
                    if !self.ran.contains(pos) {
                        self.ran.insert(pos.to_owned());
                    }
                }
            }
        }
        self.activity.command_blocks = command_blocks;
        self.activity.command_blocks_run = u32::try_from(self.ran.len()).unwrap_or(u32::MAX);
        if let Some((blocks, last_kinds, block_entities, scores)) = &self.last {
            let a = &mut self.activity;
            a.ticks += 1;
            a.blocks += blocks
                .iter()
                .zip(frame.blocks.iter())
                .filter(|(x, y)| x != y)
                .count() as u64;
            // Both lists are sorted: the entries only on one side.
            a.block_entities += sorted_changes(block_entities, &frame.block_entities);
            a.scores += sorted_changes(scores, &frame.scores);
            for (kind, n) in &kinds {
                let before = last_kinds.get(kind).copied().unwrap_or(0);
                let came = n.saturating_sub(before);
                a.spawns += came;
                if kind == "minecraft:item" {
                    a.items += came;
                }
            }
            for (kind, before) in last_kinds {
                a.deaths += before.saturating_sub(kinds.get(kind).copied().unwrap_or(0));
            }
        }
        self.last = Some((
            frame.blocks.clone(),
            kinds,
            frame.block_entities.clone(),
            frame.scores.clone(),
        ));
    }
}

impl Report {
    /// One row of the summary table.
    pub fn row(&self) -> String {
        let result = match &self.verdict {
            Verdict::Same if self.activity.idle() => "inactive (same as Vanilla)".to_owned(),
            Verdict::Same => "same as Vanilla".to_owned(),
            Verdict::Diverges { tick, known } => format!(
                "{}diverges at tick {tick} (day {}, +{})",
                if *known { "known: " } else { "" },
                tick / DAY + 1,
                tick % DAY
            ),
            Verdict::Stopped(0) => "FAILED: time limit before anything was compared".to_owned(),
            Verdict::Stopped(t) => format!("time limit after {t} ticks, same so far"),
            Verdict::Error(e) => format!("ERROR: {}", e.lines().next().unwrap_or_default()),
            Verdict::Skipped => "not started (time limit reached)".to_owned(),
        };
        let tps = f64::from(self.ran) / self.hybrid.as_secs_f64().max(1e-3);
        format!(
            "| {} | {} | {result} | {} | {} | {:.0} s ({tps:.0} ticks/s) |",
            self.name,
            self.ticks,
            self.activity.per_100(),
            self.vanilla.map_or_else(
                || "cached".to_owned(),
                |d| format!("{:.1} min", d.as_secs_f64() / 60.0)
            ),
            self.hybrid.as_secs_f64()
        )
    }

    /// Whether the nightly should flag it: errors, divergences that are not known, and a run
    /// the time limit ended before anything was compared (a Vanilla recording that never
    /// finishes would otherwise pass every night, #1036).
    pub fn failed(&self) -> bool {
        matches!(
            self.verdict,
            Verdict::Error(_) | Verdict::Diverges { known: false, .. } | Verdict::Stopped(0)
        )
    }
}

/// The Java sources of the scenario recorder: a change to any of them re-records Vanilla (the
/// harness version is only bumped for changes to every golden, #302).
const RECORDER_SOURCES: &[&str] = &[
    include_str!(
        "../../../tools/extractor/src/dev/hybrid/extractor/golden/ScenarioRecorder.java"
    ),
    include_str!(
        "../../../tools/extractor/src/dev/hybrid/extractor/golden/ScenarioEntities.java"
    ),
    include_str!("../../../tools/extractor/src/dev/hybrid/extractor/golden/ParityServer.java"),
    include_str!("../../../tools/extractor/src/dev/hybrid/extractor/golden/ParityHooks.java"),
    include_str!("../../../tools/extractor/src/dev/hybrid/extractor/golden/ParityAgent.java"),
    include_str!("../../../tools/extractor/src/dev/hybrid/extractor/golden/BlockTags.java"),
];

/// The golden files of a scenario: checksums and snapshot directory, keyed by the scenario and
/// the recorder sources.
pub(crate) fn golden_paths(scenario: &Scenario) -> (PathBuf, PathBuf) {
    let dir = golden::bulk_dir().join("soak");
    let recorder = golden::text_sha1(&RECORDER_SOURCES.concat());
    let stem = format!(
        "{}-{}-r{}",
        scenario.name,
        &scenario.sha1[..12],
        &recorder[..12]
    );
    (dir.join(format!("{stem}.sums")), dir.join(stem))
}

/// Runs one soak scenario (file `file`); results go to `out`. Stops at `deadline`.
pub fn run(
    scenario: &Scenario,
    file: &Path,
    java: &Java,
    out: &Path,
    deadline: Option<Instant>,
) -> Report {
    let mut report = Report {
        name: scenario.name.clone(),
        ticks: scenario.ticks,
        verdict: Verdict::Same,
        vanilla: None,
        hybrid: Duration::ZERO,
        ran: 0,
        activity: Activity::default(),
    };
    if deadline.is_some_and(|d| Instant::now() >= d) {
        report.verdict = Verdict::Skipped;
        return report;
    }
    let dir = out.join(&scenario.name);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        report.verdict = Verdict::Error(format!("{}: {e}", dir.display()));
        return report;
    }
    let mut text = format!(
        "# {}\n\n{}\n\n{} ticks ({:.1} game days).\n\n",
        scenario.name,
        scenario.description,
        scenario.ticks,
        f64::from(scenario.ticks) / f64::from(DAY)
    );
    match soak(scenario, file, java, &dir, deadline, &mut report, &mut text) {
        Ok(()) => {}
        Err(e) => {
            let _ = writeln!(text, "ERROR: {e}");
            report.verdict = Verdict::Error(e);
        }
    }
    let _ = writeln!(text, "\n{}", report.row());
    if let Err(e) = std::fs::write(out.join(format!("{}.md", scenario.name)), text) {
        eprintln!("soak: {}: {e}", scenario.name);
    }
    report
}

fn soak(
    scenario: &Scenario,
    file: &Path,
    java: &Java,
    dir: &Path,
    deadline: Option<Instant>,
    report: &mut Report,
    text: &mut String,
) -> Result<(), String> {
    let (sums_path, snapshots) = golden_paths(scenario);
    let sums = if let Some(s) = read_sums(&sums_path, scenario.ticks)? {
        s
    } else {
        let started = Instant::now();
        let sums = record_golden(scenario, file, java, dir, &sums_path, &snapshots, deadline)?;
        report.vanilla = Some(started.elapsed());
        let Some(sums) = sums else {
            report.verdict = Verdict::Stopped(0);
            let _ = writeln!(text, "The time limit ended the Vanilla recording.");
            return Ok(());
        };
        sums
    };

    // Hybrid, frame by frame against the checksums.
    let started = Instant::now();
    let mut names = Vec::new();
    let mut diverged: Option<Trace> = None;
    let mut stopped = false;
    let mut ran = 0;
    let mut meter = ActivityMeter::default();
    let factory = crate::server_world::factory;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runner::stream(
            scenario,
            factory,
            Execution::Parallel,
            &mut |trace, frame| {
                ran = frame.tick;
                meter.frame(&frame);
                if sums.get(frame.tick as usize) != Some(&trace.checksum(&frame, &mut names)) {
                    diverged = Some(one_frame(trace, frame));
                    return Ok(false);
                }
                // Not at frame 0: a run that started compares something (`Stopped(0)` fails).
                if frame.tick > 0
                    && frame.tick % 1000 == 0
                    && deadline.is_some_and(|d| Instant::now() >= d)
                {
                    stopped = true;
                    return Ok(false);
                }
                Ok(true)
            },
        )
    }));
    report.hybrid = started.elapsed();
    report.ran = ran;
    report.activity = meter.activity;
    match result {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => return Err(format!("Hybrid at tick {ran}: {e}")),
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            return Err(format!("Hybrid panicked at tick {ran}: {msg}"));
        }
    }
    let Some(actual) = diverged else {
        report.verdict = if stopped {
            Verdict::Stopped(ran)
        } else {
            Verdict::Same
        };
        return Ok(());
    };

    // Vanilla again, exactly up to the tick, for the full frame.
    let tick = ran;
    let mut expected = None;
    let mut vnames = Vec::new();
    let mut unreproducible = None;
    vanilla(
        java,
        file,
        Some(tick),
        &dir.join("vanilla-rerun.log"),
        &mut |trace, frame| {
            let t = frame.tick;
            if unreproducible.is_none()
                && sums.get(t as usize) != Some(&trace.checksum(&frame, &mut vnames))
            {
                unreproducible = Some(t);
            }
            if t == tick {
                expected = Some(one_frame(trace, frame));
            }
            Ok(true)
        },
    )?;
    let expected = expected.ok_or("the Vanilla re-run ended before the tick")?;
    let known = scenario.diverges.as_ref().is_some_and(|d| d.tick == tick);
    report.verdict = Verdict::Diverges { tick, known };
    let _ = writeln!(
        text,
        "First divergence at tick {tick} (game day {}, tick {} of the day).",
        tick / DAY + 1,
        tick % DAY
    );
    if let Some(d) = &scenario.diverges {
        let _ = writeln!(
            text,
            "\nKnown divergence at tick {} ({}, owner {}){}.",
            d.tick,
            d.cause,
            d.owner,
            if known { "" } else { ": this is another tick" }
        );
    }
    if let Some(t) = unreproducible {
        let _ = writeln!(
            text,
            "\nWARNING: Vanilla's re-run differs from its stored run at tick {t}: Vanilla's \
             run is not reproducible, the difference below may not be Hybrid's."
        );
    }
    let diff = expected.diff(&actual, DIFF_LIMIT);
    if diff.is_empty() {
        let _ = writeln!(
            text,
            "\nHybrid's frame equals the one of Vanilla's re-run at this tick."
        );
    } else {
        let _ = writeln!(text, "\n```");
        for line in diff {
            let _ = writeln!(text, "{line}");
        }
        let _ = writeln!(text, "```");
    }
    for (side, trace) in [("vanilla", &expected), ("hybrid", &actual)] {
        let path = dir.join(format!("{side}-{tick}.json"));
        std::fs::write(&path, trace.to_json()).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let _ = writeln!(
        text,
        "\nBoth full frames: `{}/{{vanilla,hybrid}}-{tick}.json`.",
        scenario.name
    );
    Ok(())
}

/// The trace header of `trace` with `frame` as its only frame.
fn one_frame(trace: &Trace, frame: Frame) -> Trace {
    let mut t = trace.clone();
    t.frames = vec![frame];
    t
}

/// The stored checksums of a scenario, if they are complete.
fn read_sums(path: &Path, ticks: u32) -> Result<Option<Vec<u64>>, String> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if bytes.len() != (ticks as usize + 1) * 8 {
        return Ok(None);
    }
    Ok(Some(
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| u64::from_le_bytes(*c))
            .collect(),
    ))
}

/// Records Vanilla's checksums and snapshots of a scenario; `None` if the deadline ended it.
fn record_golden(
    scenario: &Scenario,
    file: &Path,
    java: &Java,
    dir: &Path,
    sums_path: &Path,
    snapshots: &Path,
    deadline: Option<Instant>,
) -> Result<Option<Vec<u64>>, String> {
    std::fs::create_dir_all(snapshots).map_err(|e| format!("{}: {e}", snapshots.display()))?;
    // A recorder the system kills (out of memory while other runs take the host's memory)
    // records once more before the scenario counts as failed.
    match record_sums(scenario, file, java, dir, snapshots, deadline) {
        Err(e) if e.contains("SIGKILL") => {
            eprintln!(
                "{}: the Vanilla recorder was killed, recording again",
                scenario.name
            );
            record_sums(scenario, file, java, dir, snapshots, deadline)
        }
        r => r,
    }
    .and_then(|sums| {
        let Some(sums) = sums else {
            return Ok(None);
        };
        let bytes: Vec<u8> = sums.iter().flat_map(|s| s.to_le_bytes()).collect();
        let tmp = sums_path.with_extension("sums.tmp");
        std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, sums_path).map_err(|e| format!("{}: {e}", sums_path.display()))?;
        Ok(Some(sums))
    })
}

/// One recording of [`record_golden`]: the checksums, `None` if the deadline ended it.
fn record_sums(
    scenario: &Scenario,
    file: &Path,
    java: &Java,
    dir: &Path,
    snapshots: &Path,
    deadline: Option<Instant>,
) -> Result<Option<Vec<u64>>, String> {
    let mut sums = Vec::with_capacity(scenario.ticks as usize + 1);
    let mut names = Vec::new();
    let mut stopped = false;
    vanilla(
        java,
        file,
        None,
        &dir.join("vanilla.log"),
        &mut |trace, frame| {
            if frame.tick as usize != sums.len() {
                return Err(format!("frame {} after {} frames", frame.tick, sums.len()));
            }
            sums.push(trace.checksum(&frame, &mut names));
            if frame.tick % SNAPSHOT == 0 {
                let path = snapshots.join(format!("{}.json", frame.tick));
                std::fs::write(&path, one_frame(trace, frame).to_json())
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            }
            if sums.len() % 1000 == 0 && deadline.is_some_and(|d| Instant::now() >= d) {
                stopped = true;
                return Ok(false);
            }
            Ok(true)
        },
    )?;
    if stopped {
        return Ok(None);
    }
    if sums.len() != scenario.ticks as usize + 1 {
        return Err(format!(
            "Vanilla recorded {} frames, expected {}",
            sums.len(),
            scenario.ticks + 1
        ));
    }
    Ok(Some(sums))
}

/// A recorder that writes no line for this long is stopped and the recording fails (#1036):
/// server start and world load take a few minutes at most, a tick far less.
pub(crate) const RECORDER_STALL: Duration = Duration::from_mins(10);

/// Runs the recorder on a scenario file (up to `ticks`, default all) and hands every frame
/// to `sink`; `false` from the sink ends the recording. The recorder's log goes to `log`. A
/// recorder silent for [`RECORDER_STALL`] is killed and the recording fails.
pub(crate) fn vanilla(
    java: &Java,
    file: &Path,
    ticks: Option<u32>,
    log: &Path,
    sink: &mut dyn FnMut(&Trace, Frame) -> Result<bool, String>,
) -> Result<(), String> {
    vanilla_within(java, file, ticks, log, RECORDER_STALL, sink)
}

/// [`vanilla`] with the stall limit `stall`.
pub(crate) fn vanilla_within(
    java: &Java,
    file: &Path,
    ticks: Option<u32>,
    log: &Path,
    stall: Duration,
    sink: &mut dyn FnMut(&Trace, Frame) -> Result<bool, String>,
) -> Result<(), String> {
    let log_file = std::fs::File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let file = std::path::absolute(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut cmd = Command::new(&java.java);
    cmd.current_dir(&java.work_dir)
        .arg(format!("-javaagent:{}", java.agent.display()))
        // A bounded heap: without it the JVM grows towards a quarter of the host's memory, and
        // several recorders side by side (`parity worlds --jobs`) get OOM-killed.
        .arg(format!("-Xmx{}", java.heap))
        .arg("-cp")
        .arg(&java.classpath)
        .arg("dev.hybrid.extractor.golden.ScenarioRecorder")
        .arg("--stream")
        .arg(&file);
    if let Some(t) = ticks {
        cmd.arg(t.to_string());
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log_file)
        .spawn()
        .map_err(|e| format!("{}: {e}", java.java.display()))?;
    let stdout = child.stdout.take().ok_or("no recorder output")?;
    // The lines come through a thread, so a recorder that stops writing is noticed.
    let (tx, rx) = std::sync::mpsc::sync_channel::<std::io::Result<String>>(64);
    std::thread::spawn(move || {
        let mut reader = std::io::BufReader::with_capacity(1 << 20, stdout);
        loop {
            let mut line = String::new();
            let read = reader.read_line(&mut line);
            let end = !matches!(read, Ok(n) if n > 0);
            if tx.send(read.map(|_| line)).is_err() || end {
                return;
            }
        }
    });
    let result: Result<bool, String> = (|| {
        let mut trace: Option<Trace> = None;
        let mut last = crate::trace::Blocks::default();
        loop {
            let line = match rx.recv_timeout(stall) {
                Ok(read) => read.map_err(|e| format!("recorder: {e}"))?,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    return Err(format!(
                        "the Vanilla recorder wrote nothing for {} s and was stopped; see {}",
                        stall.as_secs(),
                        log.display()
                    ));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(true),
            };
            if line.is_empty() {
                return Ok(true);
            }
            let l = line.trim_end();
            let Some(t) = trace.as_mut() else {
                if l.starts_with("{\"format\"") {
                    trace = Some(Trace::stream_header(l)?);
                }
                continue;
            };
            let frame = t
                .stream_frame(l, &last)
                .map_err(|e| format!("recorder frame: {e}"))?;
            last.clone_from(&frame.blocks);
            if !sink(t, frame)? {
                return Ok(false);
            }
        }
    })();
    let complete = matches!(result, Ok(true));
    if !complete {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| format!("recorder: {e}"))?;
    result?;
    if complete && !status.success() {
        return Err(format!(
            "the Vanilla recorder failed ({status}); see {}",
            log.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(verdict: Verdict) -> Report {
        Report {
            name: "soak".to_owned(),
            ticks: 100,
            verdict,
            vanilla: None,
            hybrid: Duration::ZERO,
            ran: 0,
            activity: Activity::default(),
        }
    }

    #[test]
    fn a_run_that_compared_nothing_fails() {
        assert!(report(Verdict::Stopped(0)).failed());
        assert!(!report(Verdict::Stopped(1000)).failed());
        assert!(!report(Verdict::Same).failed());
        assert!(!report(Verdict::Skipped).failed());
        assert!(report(Verdict::Error("recorder".to_owned())).failed());
    }

    /// A recorder that stops writing is stopped instead of hanging the run.
    #[cfg(unix)]
    #[test]
    fn a_silent_recorder_fails_the_recording() {
        let dir = std::env::temp_dir().join(format!("soak-stall-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("java");
        std::fs::write(&fake, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let java = Java {
            java: fake,
            agent: dir.join("agent.jar"),
            classpath: String::new(),
            work_dir: dir.clone(),
            heap: "64m".to_owned(),
        };
        let started = Instant::now();
        let result = vanilla_within(
            &java,
            &dir.join("scenario.json"),
            None,
            &dir.join("vanilla.log"),
            Duration::from_millis(300),
            &mut |_, _| Ok(true),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            result.as_ref().is_err_and(|e| e.contains("wrote nothing")),
            "{result:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
