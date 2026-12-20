//! The watchdog: detects a hanging server, warns early and stops the process at the hard limit
//! (`max-tick-time`), like Vanilla's `ServerWatchdog` with Paper-style early warnings. Before
//! it stops the process it writes a crash report and saves what still responds, bounded in
//! time. Plugins that set a hang report (a runtime's thread dump) add it to each warning and
//! to the hang report.
//!
//! Each report names the tick phase of the busy threads and of the worlds and, where the
//! platform can sample stacks ([`hybrid_platform::stack`]), the busy threads' stacks; the
//! hang report at the hard limit also has every thread's stack. So a hang can be told without a
//! debugger.
#![allow(
    clippy::cast_precision_loss,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use hybrid_platform::stack::{self, StackThread};

use crate::clock::Clock;
use crate::profiler::Phase;
use crate::tick_rate::NANOS_PER_SECOND;

/// How long a stack sample may take: a thread that does not answer in time is reported so.
const STACK_TIMEOUT: Duration = Duration::from_millis(500);
/// How long the hang report may take for the stacks of all threads.
const ALL_STACKS_TIME: Duration = Duration::from_secs(3);

/// The part of the server tick the server thread is in (Vanilla's `tickServer`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerPhase {
    /// The tick's start: pause check, memory release, plugin reloads.
    Start = 1,
    /// G1: console commands and global tasks, then the joint input and the plugin tasks.
    Commands,
    /// Replays, clocks and the joins.
    Joins,
    /// The world phase: the worlds tick (here or on their threads).
    Worlds,
    /// G2: player list, autosave, backups.
    Post,
}

impl ServerPhase {
    const ALL: [ServerPhase; 5] = [
        ServerPhase::Start,
        ServerPhase::Commands,
        ServerPhase::Joins,
        ServerPhase::Worlds,
        ServerPhase::Post,
    ];

    fn label(self) -> &'static str {
        match self {
            ServerPhase::Start => "the tick's start (pause check, memory release, plugin reloads)",
            ServerPhase::Commands => "console commands, global and plugin tasks",
            ServerPhase::Joins => "replays, clocks and joins",
            ServerPhase::Worlds => "the world phase",
            ServerPhase::Post => "player list, autosave and backups",
        }
    }
}

/// The world tick phase a world is in, for the hang report: the world marks its tick's start,
/// every phase it finishes ([`Phase`], the laps of the tick profiler) and its end.
#[derive(Debug, Default)]
pub struct WorldPhase(AtomicU8);

impl WorldPhase {
    /// The world starts its tick.
    #[inline]
    pub(crate) fn start(&self) {
        self.0.store(1, Ordering::Relaxed);
    }

    /// The world finished `phase` of its tick.
    #[inline]
    pub(crate) fn finished(&self, phase: Phase) {
        self.0.store(phase as u8 + 2, Ordering::Relaxed);
    }

    /// The world's tick ended.
    #[inline]
    pub(crate) fn end(&self) {
        self.0.store(0, Ordering::Relaxed);
    }

    fn describe(&self) -> Option<String> {
        match self.0.load(Ordering::Relaxed) {
            0 => None,
            1 => Some("at the start of its tick".to_owned()),
            n => Phase::ALL
                .get(usize::from(n - 2))
                .map(|phase| format!("in its tick, after {}", phase.label())),
        }
    }
}

/// Marks a thread as busy with a tick or a task, so the watchdog can name the culprit.
#[derive(Debug)]
pub struct Heartbeat {
    name: String,
    busy_since: AtomicU64,
    /// The working thread ([`StackThread`]); 0 before its first unit of work.
    thread: AtomicU64,
    /// The [`ServerPhase`] of the unit of work (index + 1); 0 = none.
    phase: AtomicU8,
}

impl Heartbeat {
    /// A heartbeat for the thread or world `name`.
    pub fn new(name: impl Into<String>) -> Heartbeat {
        Heartbeat {
            name: name.into(),
            busy_since: AtomicU64::new(0),
            thread: AtomicU64::new(0),
            phase: AtomicU8::new(0),
        }
    }

    /// Starts a unit of work. On the working thread: a watchdog kill blames the plugins this
    /// thread is in, and the watchdog samples this thread's stack.
    pub fn enter(&self, clock: &Clock) {
        if self.thread.load(Ordering::Relaxed) == 0 {
            self.thread.store(stack::current().0, Ordering::Relaxed);
        }
        if self.busy_since.swap(clock.now(), Ordering::Relaxed) == 0 {
            hybrid_plugin_host::crash::tick_enter();
        }
    }

    /// The unit of work reached `phase` (the server thread's tick).
    #[inline]
    pub fn phase(&self, phase: ServerPhase) {
        self.phase.store(phase as u8, Ordering::Relaxed);
    }

    /// Ends the unit of work, on the thread that started it.
    pub fn leave(&self) {
        self.phase.store(0, Ordering::Relaxed);
        if self.busy_since.swap(0, Ordering::Relaxed) != 0 {
            hybrid_plugin_host::crash::tick_leave();
        }
    }

    fn phase_label(&self) -> Option<&'static str> {
        let phase = self.phase.load(Ordering::Relaxed);
        ServerPhase::ALL
            .iter()
            .find(|&&p| p as u8 == phase)
            .map(|p| p.label())
    }
}

/// State the tick loop publishes for the watchdog.
#[derive(Debug)]
pub struct WatchState {
    /// Clock time of the last tick start or end; 0 = nothing to watch (before the first tick,
    /// during shutdown). An overloaded server that falls behind still makes progress; only a
    /// tick that does not finish (or a server thread that never starts the next one) counts.
    pub progress: AtomicU64,
    /// Nanoseconds after the deadline before the first warning; 0 = no early warnings.
    pub early_warning: AtomicU64,
    /// Nanoseconds between further warnings.
    pub warning_interval: AtomicU64,
    heartbeats: Mutex<Vec<Arc<Heartbeat>>>,
    worlds: Mutex<Vec<(String, Arc<WorldPhase>)>>,
}

impl WatchState {
    /// New state with the given warning settings in seconds.
    pub fn new(early_warning_secs: Option<u32>, interval_secs: u32) -> WatchState {
        let state = WatchState {
            progress: AtomicU64::new(0),
            early_warning: AtomicU64::new(0),
            warning_interval: AtomicU64::new(0),
            heartbeats: Mutex::new(Vec::new()),
            worlds: Mutex::new(Vec::new()),
        };
        state.configure(early_warning_secs, interval_secs);
        state
    }

    /// Changes the warning settings (config reload).
    pub fn configure(&self, early_warning_secs: Option<u32>, interval_secs: u32) {
        let early = early_warning_secs.map_or(0, |s| u64::from(s) * NANOS_PER_SECOND);
        self.early_warning.store(early, Ordering::Relaxed);
        self.warning_interval.store(
            u64::from(interval_secs) * NANOS_PER_SECOND,
            Ordering::Relaxed,
        );
    }

    /// Registers a heartbeat to report.
    pub fn register(&self, heartbeat: Arc<Heartbeat>) {
        self.heartbeats
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(heartbeat);
    }

    /// Registers the tick phase of the world `name` to report.
    pub fn register_world(&self, name: impl Into<String>, phase: Arc<WorldPhase>) {
        let mut worlds = self.worlds.lock().unwrap_or_else(PoisonError::into_inner);
        // Worlds that are gone (only held here) leave.
        worlds.retain(|(_, phase)| Arc::strong_count(phase) > 1);
        worlds.push((name.into(), phase));
    }

    /// The busy threads with their tick phase and stack, the worlds' tick phases, the threads
    /// inside plugins; the threads it sampled.
    fn report_busy(&self, now: u64, mut log: impl FnMut(&str)) -> Vec<StackThread> {
        let mut sampled = Vec::new();
        let heartbeats = self
            .heartbeats
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for heartbeat in heartbeats.iter() {
            let since = heartbeat.busy_since.load(Ordering::Relaxed);
            if since == 0 {
                continue;
            }
            let secs = now.saturating_sub(since) as f64 / 1e9;
            match heartbeat.phase_label() {
                Some(phase) => log(&format!(
                    "  {} has been busy for {secs:.2} s, in {phase}",
                    heartbeat.name
                )),
                None => log(&format!(
                    "  {} has been busy for {secs:.2} s",
                    heartbeat.name
                )),
            }
            let thread = StackThread(heartbeat.thread.load(Ordering::Relaxed));
            if thread.0 != 0 && stack::SAMPLES && !crate::embedded() {
                sampled.push(thread);
                log_stack(&heartbeat.name, thread, &mut log);
            }
        }
        drop(heartbeats);
        for (name, phase) in self
            .worlds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            if let Some(phase) = phase.describe() {
                log(&format!("  World {name} is {phase}"));
            }
        }
        for (thread, plugin) in hybrid_plugin_host::crash::active_plugins() {
            log(&format!("  thread {thread} is inside plugin {plugin}"));
        }
        sampled
    }
}

/// The stack of `thread` (`name`), one line per frame.
fn log_stack(name: &str, thread: StackThread, log: &mut impl FnMut(&str)) {
    match stack::dump(thread, STACK_TIMEOUT) {
        Some(frames) => {
            log(&format!("  Stack of {name}:"));
            for frame in frames {
                log(&format!("    {frame}"));
            }
        }
        None => log(&format!("  The stack of {name} could not be taken")),
    }
}

/// The running watchdog thread.
#[derive(Debug)]
pub struct Watchdog {
    stop: Sender<()>,
    handle: Option<JoinHandle<()>>,
}

impl Watchdog {
    /// Starts the watchdog. `max_tick_millis <= 0` disables the hard limit (Vanilla). At the
    /// hard limit `emergency` gets the hang report and `emergency_time` to save what it can.
    pub fn start(
        state: Arc<WatchState>,
        clock: Clock,
        max_tick_millis: i64,
        emergency: Box<dyn FnOnce(&str) + Send>,
        emergency_time: Duration,
    ) -> std::io::Result<Watchdog> {
        let (stop, stopped) = mpsc::channel::<()>();
        let hard_limit = u64::try_from(max_tick_millis)
            .ok()
            .filter(|&ms| ms > 0)
            .map(|ms| ms.saturating_mul(1_000_000));
        let handle =
            hybrid_platform::thread::named("Server Watchdog".to_owned()).spawn(move || {
                let mut last_warning = 0u64;
                loop {
                    match stopped.recv_timeout(Duration::from_secs(1)) {
                        Err(RecvTimeoutError::Timeout) => {}
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
                    }
                    if let Some(details) = check(&state, &clock, hard_limit, &mut last_warning) {
                        #[cfg(feature = "embedding")]
                        if crate::embedding::hung(&details) {
                            return;
                        }
                        run_emergency(emergency, details, emergency_time);
                        log::logger().flush();
                        hybrid_platform::process::exit(1);
                    }
                }
            })?;
        Ok(Watchdog {
            stop,
            handle: Some(handle),
        })
    }

    /// Stops the watchdog thread.
    pub fn stop(mut self) {
        let _ = self.stop.send(());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Runs the emergency save on its own thread (it may block on what the hang holds) and waits
/// for it at most `time`.
fn run_emergency(emergency: Box<dyn FnOnce(&str) + Send>, details: String, time: Duration) {
    let (done, finished) = mpsc::channel::<()>();
    let spawned = hybrid_platform::thread::named("Emergency save".to_owned()).spawn(move || {
        emergency(&details);
        let _ = done.send(());
    });
    if spawned.is_ok() && finished.recv_timeout(time).is_err() {
        log::error!("The emergency save did not finish in time");
    }
}

/// Checks the tick progress; at the hard limit returns the hang report for the crash report.
fn check(
    state: &WatchState,
    clock: &Clock,
    hard_limit: Option<u64>,
    last_warning: &mut u64,
) -> Option<String> {
    let progress = state.progress.load(Ordering::Relaxed);
    let now = clock.now();
    if progress == 0 || now <= progress {
        return None;
    }
    let behind = now - progress;
    if let Some(limit) = hard_limit
        && behind > limit
    {
        let headline = format!(
            "A single server tick took {:.2} seconds (should be max {:.2})",
            behind as f64 / 1e9,
            0.05
        );
        log::error!("{headline}");
        let mut details = headline;
        let sampled = state.report_busy(now, |line| {
            log::error!("{line}");
            details.push('\n');
            details.push_str(line);
        });
        // Every other thread's stack goes into the crash report only.
        if stack::SAMPLES && !crate::embedded() {
            details.push_str("\n\nThread stacks:");
            let until = hybrid_platform::time::now() + ALL_STACKS_TIME;
            for (thread, name) in stack::threads() {
                if hybrid_platform::time::now() > until {
                    details.push_str("\n  (out of time for the other threads)");
                    break;
                }
                if !sampled.contains(&thread) {
                    log_stack(
                        &format!("{name} ({})", thread.0),
                        thread,
                        &mut |line: &str| {
                            details.push('\n');
                            details.push_str(line);
                        },
                    );
                }
            }
        }
        for line in
            hybrid_plugin_host::hang_report::collect(hybrid_plugin_host::hang_report::TIMEOUT)
        {
            log::error!("{line}");
            details.push('\n');
            details.push_str(&line);
        }
        let plugins = hybrid_plugin_host::crash::record_crash();
        if !plugins.is_empty() {
            log::error!(
                "The hang is attributed to plugin(s) {} on the ticking thread(s); if they crash the server again \
                 right after the next start, the start after that goes without them once",
                plugins.join(", ")
            );
        }
        log::error!("Considering it to be crashed, server will forcibly shutdown.");
        return Some(details);
    }
    let early = state.early_warning.load(Ordering::Relaxed);
    let interval = state.warning_interval.load(Ordering::Relaxed);
    if early != 0 && behind > early && now.saturating_sub(*last_warning) >= interval {
        *last_warning = now;
        log::warn!(
            "The server has not responded for {:.1} seconds",
            behind as f64 / 1e9
        );
        let _ = state.report_busy(now, |line| log::warn!("{line}"));
        for line in
            hybrid_plugin_host::hang_report::collect(hybrid_plugin_host::hang_report::TIMEOUT)
        {
            log::warn!("{line}");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    #[inline(never)]
    fn hang_in_a_long_command(stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            std::hint::spin_loop();
        }
    }

    /// The report of a hang names the busy thread's tick phase, the worlds' phases and, where
    /// the platform samples stacks, the function the thread hangs in (#1190: no stack without
    /// a debugger before).
    #[test]
    fn a_hang_report_names_the_phase_and_the_stack() {
        let clock = Clock::new();
        let state = Arc::new(WatchState::new(Some(10), 5));
        let heartbeat = Arc::new(Heartbeat::new("Server thread"));
        state.register(Arc::clone(&heartbeat));
        let world = Arc::new(WorldPhase::default());
        state.register_world("minecraft:overworld", Arc::clone(&world));
        world.start();
        world.finished(Phase::Entities);
        let stop = Arc::new(AtomicBool::new(false));
        let (entered, wait) = mpsc::channel();
        let hanging = {
            let (heartbeat, stop) = (Arc::clone(&heartbeat), Arc::clone(&stop));
            hybrid_platform::thread::named("hanging".to_owned())
                .spawn(move || {
                    heartbeat.enter(&clock);
                    heartbeat.phase(ServerPhase::Commands);
                    let _ = entered.send(());
                    hang_in_a_long_command(&stop);
                    heartbeat.leave();
                })
                .expect("thread")
        };
        wait.recv().expect("entered");
        let mut lines = Vec::new();
        for _ in 0..100 {
            lines.clear();
            let _ = state.report_busy(clock.now(), |line| lines.push(line.to_owned()));
            if !stack::SAMPLES || lines.iter().any(|l| l.contains("hang_in_a_long_command")) {
                break;
            }
            hybrid_platform::thread::sleep(Duration::from_millis(10));
        }
        stop.store(true, Ordering::Relaxed);
        hanging.join().expect("join");
        let text = lines.join("\n");
        assert!(
            text.contains("Server thread has been busy for")
                && text.contains("in console commands, global and plugin tasks"),
            "{text}"
        );
        assert!(
            text.contains("World minecraft:overworld is in its tick, after entities"),
            "{text}"
        );
        if stack::SAMPLES {
            assert!(text.contains("Stack of Server thread:"), "{text}");
            assert!(text.contains("hang_in_a_long_command"), "{text}");
        }
    }
}
