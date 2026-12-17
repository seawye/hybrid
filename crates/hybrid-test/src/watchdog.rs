//! The scenario watchdog: a scenario that runs far longer than any scenario does is reported
//! by name, with the run and tick it reached and the stacks of all threads, and the process
//! aborts, instead of hanging silently until the test's timeout kills it without a word.
//!
//! The scenario workers each own a [`Slot`] (reached through a thread-local, so the runner's
//! functions need no extra arguments); the watchdog thread sleeps on a condition variable and
//! looks at the slots a few times per limit.

use std::cell::RefCell;
use std::io::Write as _;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::scenario::Tier;

/// A scenario's time limit in `tier`: `HYBRID_SCENARIO_LIMIT` (seconds, 0 = no watchdog),
/// else one by tier. The slowest fast scenario takes 16 s on four cores; the limit ends a hung
/// CI shard (about 110 s) with time left for the stacks before the test's timeout (300 s).
pub(crate) fn limit(tier: Tier) -> Result<Option<Duration>, String> {
    match std::env::var("HYBRID_SCENARIO_LIMIT") {
        Ok(v) => match v.trim().parse::<u64>() {
            Ok(0) => Ok(None),
            Ok(s) => Ok(Some(Duration::from_secs(s))),
            Err(_) => Err(format!("HYBRID_SCENARIO_LIMIT={v}: expected seconds")),
        },
        Err(_) => Ok(Some(match tier {
            Tier::Fast => Duration::from_mins(2),
            Tier::Bulk => Duration::from_mins(15),
        })),
    }
}

/// What one scenario worker runs now.
#[derive(Default)]
pub(crate) struct Slot {
    current: Mutex<Option<Current>>,
    /// The tick the running record reached.
    tick: AtomicU32,
}

struct Current {
    name: String,
    /// The run of the scenario (`serial`, `parallel`, `compare`).
    run: &'static str,
    since: Instant,
}

thread_local! {
    /// The slot of the scenario worker on this thread.
    static SLOT: RefCell<Option<Arc<Slot>>> = const { RefCell::new(None) };
}

/// The slots and the watchdog thread's wake-up.
pub(crate) struct Watchdog {
    slots: Vec<Arc<Slot>>,
    done: Mutex<bool>,
    wake: Condvar,
    limit: Duration,
}

impl Watchdog {
    /// Runs `f` with a watchdog over `slots` scenario workers that aborts the process when a
    /// scenario runs longer than `limit`; without a limit `f` runs alone.
    pub(crate) fn guard<R>(
        limit: Option<Duration>,
        slots: usize,
        f: impl FnOnce(Option<&Watchdog>) -> R,
    ) -> R {
        let Some(limit) = limit else {
            return f(None);
        };
        let watchdog = Watchdog {
            slots: (0..slots).map(|_| Arc::default()).collect(),
            done: Mutex::new(false),
            wake: Condvar::new(),
            limit,
        };
        std::thread::scope(|scope| {
            let watch = scope.spawn(|| watchdog.watch());
            let r = f(Some(&watchdog));
            *watchdog.done.lock().unwrap_or_else(PoisonError::into_inner) = true;
            watchdog.wake.notify_all();
            watch
                .join()
                .unwrap_or_else(|p| std::panic::resume_unwind(p));
            r
        })
    }

    /// Makes slot `i` the slot of the calling thread (a scenario worker).
    pub(crate) fn enter(&self, i: usize) {
        let slot = self.slots.get(i).map(Arc::clone);
        SLOT.with(|s| *s.borrow_mut() = slot);
    }

    /// Sleeps until the work is done, waking a few times per limit to look at the slots.
    fn watch(&self) {
        let period = (self.limit / 4).clamp(Duration::from_millis(100), Duration::from_secs(5));
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        while !*done {
            done = self
                .wake
                .wait_timeout(done, period)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            if !*done {
                self.check();
            }
        }
    }

    fn check(&self) {
        for (i, slot) in self.slots.iter().enumerate() {
            let current = slot.current.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(c) = current.as_ref() else { continue };
            let elapsed = c.since.elapsed();
            if elapsed < self.limit {
                continue;
            }
            let message = format!(
                "\nscenario watchdog: scenario {} ({} run, tick {}, worker {i}) has run for {} s, \
                 its limit is {} s (HYBRID_SCENARIO_LIMIT): it hangs or loops. The stacks of \
                 all threads follow; the process aborts.\n",
                c.name,
                c.run,
                slot.tick.load(Ordering::Relaxed),
                elapsed.as_secs(),
                self.limit.as_secs(),
            );
            // Straight to the file descriptor: the test harness captures `eprintln!`, and
            // the capture is lost when the process aborts.
            let _ = std::io::stderr().write_all(message.as_bytes());
            dump_stacks();
            let _ = std::io::stderr().write_all(message.as_bytes());
            std::process::abort();
        }
    }
}

/// Marks the start of scenario `name` on this thread's slot until the returned guard drops.
pub(crate) fn begin(name: &str) -> Running {
    SLOT.with(|s| {
        if let Some(slot) = &*s.borrow() {
            slot.tick.store(0, Ordering::Relaxed);
            *slot.current.lock().unwrap_or_else(PoisonError::into_inner) = Some(Current {
                name: name.to_owned(),
                run: "setup",
                since: Instant::now(),
            });
        }
    });
    Running
}

/// Ends the scenario of this thread's slot when dropped.
pub(crate) struct Running;

impl Drop for Running {
    fn drop(&mut self) {
        SLOT.with(|s| {
            if let Some(slot) = &*s.borrow() {
                *slot.current.lock().unwrap_or_else(PoisonError::into_inner) = None;
            }
        });
    }
}

/// The run of the scenario on this thread now.
pub(crate) fn run(run: &'static str) {
    SLOT.with(|s| {
        if let Some(slot) = &*s.borrow() {
            slot.tick.store(0, Ordering::Relaxed);
            if let Some(c) = slot
                .current
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
            {
                c.run = run;
            }
        }
    });
}

/// The tick the scenario run on this thread reached.
pub(crate) fn tick(tick: u32) {
    SLOT.with(|s| {
        if let Some(slot) = &*s.borrow() {
            slot.tick.store(tick, Ordering::Relaxed);
        }
    });
}

/// Prints the stacks of all threads of this process through gdb (to standard error). CI
/// runners come without gdb: there it is installed first (only ever on a hang).
fn dump_stacks() {
    use std::process::{Command, Stdio};
    let quiet = |cmd: &mut Command| {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if !quiet(Command::new("gdb").arg("--version"))
        && std::env::var("CI").is_ok_and(|v| v == "true")
    {
        let apt = |args: &[&str]| quiet(Command::new("sudo").args(["-n", "apt-get"]).args(args));
        let install = ["install", "-y", "-qq", "--no-install-recommends", "gdb"];
        let _ = apt(&install) || (apt(&["update", "-qq"]) && apt(&install));
    }
    // gdb is no ancestor of this process: Yama's `ptrace_scope` 1 lets it attach as root (CI
    // runners: sudo without a password), else only where the scope is 0.
    let pid = std::process::id().to_string();
    let gdb = ["-p", &pid, "-batch", "-nx", "-ex", "thread apply all bt"];
    let stacks = |cmd: &mut Command| {
        cmd.stdin(Stdio::null())
            .stdout(std::io::stderr())
            .status()
            .map(|s| s.success())
    };
    let ran = match stacks(Command::new("sudo").arg("-n").arg("gdb").args(gdb)) {
        Ok(true) => Ok(true),
        _ => stacks(Command::new("gdb").args(gdb)),
    };
    if let Err(e) = ran {
        let _ = writeln!(std::io::stderr(), "scenario watchdog: no stacks: gdb: {e}");
    }
}
