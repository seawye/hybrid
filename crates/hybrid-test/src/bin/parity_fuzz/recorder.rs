//! The Vanilla side of `parity_fuzz`: the recorder JVMs (`ScenarioRecorder --serve`) and the
//! traces they record. A JVM that does not start or dies is a [`VanillaFailure::Recorder`],
//! never a rejected scenario (#1036).

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use hybrid_test::trace::Trace;

use super::{Args, Outcome, Stats};

/// A recorder JVM that stays up (`ScenarioRecorder --serve`): one Vanilla bootstrap for all
/// scenarios it records.
struct Recorder {
    child: std::process::Child,
    input: Option<std::process::ChildStdin>,
    output: std::io::BufReader<std::process::ChildStdout>,
    /// The last lines of its standard error (Vanilla's log), for the message when it dies.
    stderr: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>>,
    /// Reads `stderr`; ends with the pipe, when the JVM ends.
    stderr_reader: Option<std::thread::JoinHandle<()>>,
}

/// Standard error lines of a recorder kept for the message when it dies.
const RECORDER_STDERR_LINES: usize = 30;

impl Recorder {
    fn start(args: &Args) -> Result<Self, String> {
        let mut child = Command::new(&args.java)
            .current_dir(&args.work_dir)
            .arg(format!("-javaagent:{}", args.agent))
            .arg(format!("-Xmx{}", args.heap))
            .arg("-cp")
            .arg(&args.classpath)
            .arg("dev.hybrid.extractor.golden.ScenarioRecorder")
            .arg("--serve")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("the recorder JVM does not start: {}: {e}", args.java))?;
        let input = child.stdin.take().ok_or("no recorder stdin")?;
        let output = std::io::BufReader::new(child.stdout.take().ok_or("no recorder stdout")?);
        let stderr = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
        let err = child.stderr.take().ok_or("no recorder stderr")?;
        let tail = std::sync::Arc::clone(&stderr);
        let stderr_reader = std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                let mut tail = tail
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if tail.len() == RECORDER_STDERR_LINES {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
        });
        Ok(Self {
            child,
            input: Some(input),
            output,
            stderr,
            stderr_reader: Some(stderr_reader),
        })
    }

    /// Why the JVM is gone: its exit status and the last lines of its standard error.
    fn death(&mut self, what: &str) -> String {
        let end = Instant::now() + Duration::from_secs(2);
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    // The reader takes the last lines up to the closed pipe.
                    if let Some(reader) = self.stderr_reader.take() {
                        let _ = reader.join();
                    }
                    break status.to_string();
                }
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                Ok(None) => break "still running".to_owned(),
                Err(e) => break e.to_string(),
            }
        };
        let tail = self
            .stderr
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        format!(
            "{what} ({status}); its last standard error lines:\n{}",
            tail.join("\n")
        )
    }

    /// Records one scenario; `Err` if the JVM is gone. Its timing goes to `stats`.
    fn record(&mut self, scenario: &Path, trace: &Path, stats: &Stats) -> Result<(), String> {
        use std::io::{BufRead, Write};
        let input = self.input.as_mut().ok_or("recorder: no stdin")?;
        if let Err(e) = writeln!(input, "{}\t{}", scenario.display(), trace.display())
            .and_then(|()| input.flush())
        {
            return Err(self.death(&format!("the recorder JVM takes no input: {e}")));
        }
        let mut line = String::new();
        loop {
            line.clear();
            let n = match self.output.read_line(&mut line) {
                Ok(n) => n,
                Err(e) => return Err(self.death(&format!("the recorder's output broke: {e}"))),
            };
            if n == 0 {
                return Err(self.death("the recorder JVM ended"));
            }
            if let Some(times) = line.trim_end().strip_prefix("@@time ") {
                let ms: Vec<u64> = times.split(' ').filter_map(|t| t.parse().ok()).collect();
                if let [total, setup, observe] = ms[..] {
                    Stats::add(&stats.vanilla_ms, total);
                    Stats::add(&stats.vanilla_setup_ms, setup);
                    Stats::add(&stats.vanilla_observe_ms, observe);
                }
            }
            if line.starts_with("@@done ") {
                return Ok(());
            }
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // The end of its input ends the recorder normally, so a Java agent's shutdown hook
        // (the coverage of `cargo xtask parity coverage`) still writes its data.
        drop(self.input.take());
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The recorder JVMs, one per job; a JVM that died is started again.
pub(super) struct Recorders(Vec<std::sync::Mutex<Option<Recorder>>>);

impl Recorders {
    pub(super) fn new(jobs: usize) -> Self {
        Self(
            (0..jobs.max(1))
                .map(|_| std::sync::Mutex::new(None))
                .collect(),
        )
    }
}

/// Records the scenarios in Vanilla on the recorder JVMs into `<dir>/<name>.trace.json`;
/// returns per scenario whether it did ([`vanilla_trace`] reads one: the traces of a batch of
/// long session segments do not fit into memory at once, #675). With `cached` (and
/// `--vanilla-cache`) a trace recorded before for the same content is taken instead, and new
/// ones are kept.
pub(super) fn record_vanilla(
    args: &Args,
    recorders: &Recorders,
    dir: &Path,
    names: &[String],
    cached: bool,
) -> Vec<Result<(), VanillaFailure>> {
    // The recorder JVMs run in the Vanilla work directory: hand them absolute paths.
    let absolute = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    let dir = absolute.as_path();
    let cache = args.vanilla_cache.as_ref().filter(|_| cached);
    let keys: Vec<Option<String>> = names
        .iter()
        .map(|n| {
            let text = std::fs::read_to_string(dir.join(format!("{n}.json"))).ok()?;
            cache?.key(&text)
        })
        .collect();
    let todo: Vec<&String> = names
        .iter()
        .zip(&keys)
        .filter(|(n, key)| {
            let hit = key.as_ref().is_some_and(|k| {
                cache.is_some_and(|c| c.fetch(k, &dir.join(format!("{n}.trace.json"))))
            });
            if hit {
                Stats::add(&args.stats.vanilla_cached, 1);
            }
            !hit
        })
        .map(|(n, _)| n)
        .collect();
    let failed = record_all(args, recorders, dir, &todo);
    if let Some(cache) = cache {
        for (n, key) in names.iter().zip(&keys) {
            let trace = dir.join(format!("{n}.trace.json"));
            if let Some(key) = key
                && todo.contains(&n)
                && trace.is_file()
                && let Err(e) = cache.store(key, &trace)
            {
                eprintln!("parity-fuzz: vanilla cache: {e}");
            }
        }
    }
    names
        .iter()
        .map(|n| {
            let trace = dir.join(format!("{n}.trace.json"));
            let error = dir.join(format!("{n}.trace.json.error"));
            if let Some(e) = failed.get(n) {
                Err(VanillaFailure::Recorder(e.clone()))
            } else if let Ok(e) = std::fs::read_to_string(&error) {
                Err(VanillaFailure::Rejected(e))
            } else if trace.is_file() {
                Ok(())
            } else {
                Err(VanillaFailure::Recorder(
                    "the recorder reported the scenario done without a trace".to_owned(),
                ))
            }
        })
        .collect()
}

/// Why Vanilla has no trace of a scenario.
#[derive(Clone, Debug)]
pub(super) enum VanillaFailure {
    /// Vanilla rejected the scenario (an invalid input).
    Rejected(String),
    /// The recorder did not run it: its JVM did not start or died, or its trace is unreadable.
    Recorder(String),
}

impl VanillaFailure {
    pub(super) fn outcome(self) -> Outcome {
        match self {
            VanillaFailure::Rejected(e) => Outcome::VanillaError(e),
            VanillaFailure::Recorder(e) => Outcome::RecorderError(e),
        }
    }
}

impl std::fmt::Display for VanillaFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VanillaFailure::Rejected(e) => write!(f, "Vanilla rejects it: {e}"),
            VanillaFailure::Recorder(e) => write!(f, "the Vanilla recorder failed: {e}"),
        }
    }
}

/// Records the scenarios `names` on the recorder JVMs (see [`record_vanilla`]); the scenarios
/// the JVMs could not record (one that does not start, or dies twice on it) with the reason.
/// Each of them counts in [`Stats::recorder_failures`].
fn record_all(
    args: &Args,
    recorders: &Recorders,
    dir: &Path,
    names: &[&String],
) -> BTreeMap<String, String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        let workers: Vec<_> = recorders
            .0
            .iter()
            .map(|slot| {
                let next = &next;
                s.spawn(move || {
                    let mut failed = Vec::new();
                    let mut guard = slot
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(n) = names.get(i) else {
                            return failed;
                        };
                        if let Err(e) = record_one(args, &mut guard, dir, n) {
                            eprintln!("parity-fuzz: {n}: {e}");
                            Stats::add(&args.stats.recorder_failures, 1);
                            failed.push(((*n).clone(), e));
                        }
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    })
}

/// Records the scenario `name` on the recorder in `slot`, started (again) if needed; a JVM that
/// dies on it gets one more try on a fresh one.
fn record_one(
    args: &Args,
    slot: &mut Option<Recorder>,
    dir: &Path,
    name: &str,
) -> Result<(), String> {
    let scenario = dir.join(format!("{name}.json"));
    let trace = dir.join(format!("{name}.trace.json"));
    let mut last = String::new();
    for _attempt in 0..2 {
        let recorder = match slot {
            Some(r) => r,
            None => slot.insert(Recorder::start(args)?),
        };
        let watch = super::stall::watch(name, super::stall::SCENARIO_LIMIT, "Vanilla");
        let recorded = recorder.record(&scenario, &trace, &args.stats);
        drop(watch);
        match recorded {
            Ok(()) => {
                Stats::add(&args.stats.vanilla_recorded, 1);
                return Ok(());
            }
            Err(e) => {
                *slot = None;
                last = e;
            }
        }
    }
    Err(last)
}

/// The Vanilla trace [`record_vanilla`] recorded for `name` in `dir`.
pub(super) fn vanilla_trace(dir: &Path, name: &str) -> Result<Trace, VanillaFailure> {
    let text = std::fs::read_to_string(dir.join(format!("{name}.trace.json")))
        .map_err(|e| VanillaFailure::Recorder(format!("no Vanilla trace: {e}")))?;
    Trace::parse(&text).map_err(|e| VanillaFailure::Recorder(format!("bad trace: {e}")))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;

    /// A recorder JVM that dies at once is a recorder failure, not a rejected scenario.
    #[cfg(unix)]
    #[test]
    fn a_dying_recorder_is_reported_as_such() {
        let dir = std::env::temp_dir().join(format!("parity-fuzz-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let args = Args {
            java: "false".to_owned(),
            work_dir: dir.clone(),
            jobs: 1,
            ..Args::default()
        };
        let recorders = Recorders::new(1);
        let names = ["dead".to_owned()];
        std::fs::write(dir.join("dead.json"), "{}").unwrap();
        let result = record_vanilla(&args, &recorders, &dir, &names, false);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            matches!(&result[..], [Err(VanillaFailure::Recorder(e))] if e.contains("recorder JVM")),
            "{result:?}"
        );
        assert_eq!(args.stats.recorder_failures.load(Ordering::Relaxed), 1);
    }
}
