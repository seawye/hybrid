//! Crash attribution.
//!
//! Around every call into a plugin the host records the plugin in a per-thread slot. The
//! watchdog lists the slots of hanging threads; a fatal signal (segfault, abort) appends the
//! plugins active at that moment to `plugins/.crashed`, a watchdog kill the plugins active on
//! the threads that run a tick (the hanging ones; [`tick_enter`]). The server
//! always starts again: a plugin listed there with the same build (same SHA-256) loads again,
//! unless it crashed the server at the last two runs in a row within a short time (a crash
//! loop); then one start goes without it (see [`review`]).

use crate::lockcheck::CheckedMutex;
use hybrid_abi as abi;
use hybrid_platform::fault::{self, FaultFile};
use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::sync::{OnceLock, PoisonError};

/// The crash file in the plugin folder.
pub(crate) const CRASH_FILE: &str = ".crashed";

/// What a crash records about a plugin: its id and a ready line for the crash file.
#[derive(Debug)]
pub(crate) struct Tag {
    pub(crate) id: String,
    /// `<id>\t<sha256>\n`, written as is from a signal handler.
    line: Box<[u8]>,
}

impl Tag {
    /// A tag for a plugin; leaked, plugins are never unloaded.
    pub(crate) fn new(id: &str, sha256: &str) -> &'static Tag {
        Box::leak(Box::new(Tag {
            id: id.to_owned(),
            line: format!("{id}\t{sha256}\n").into_bytes().into_boxed_slice(),
        }))
    }
}

/// The plugin a thread is in right now.
#[derive(Debug)]
struct Slot {
    thread: String,
    /// The thread's doorbell: a thread waiting for a lock this thread holds hands its call to
    /// it there ([`waker_of`]).
    waker: hybrid_handover::Waker,
    plugin: AtomicPtr<Tag>,
    /// Ticks (or world tasks) the thread runs right now; written by the thread only.
    ticking: AtomicU32,
}

static SLOTS: CheckedMutex<Vec<&'static Slot>> = CheckedMutex::new("crash.slots", Vec::new());

thread_local! {
    static SLOT: Cell<Option<&'static Slot>> = const { Cell::new(None) };
}

fn slot() -> &'static Slot {
    SLOT.with(|cell| {
        if let Some(slot) = cell.get() {
            return slot;
        }
        let thread = std::thread::current();
        let slot: &'static Slot = Box::leak(Box::new(Slot {
            thread: thread.name().unwrap_or("unnamed").to_owned(),
            waker: hybrid_handover::waker(),
            plugin: AtomicPtr::new(ptr::null_mut()),
            ticking: AtomicU32::new(0),
        }));
        SLOTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(slot);
        cell.set(Some(slot));
        slot
    })
}

/// The doorbell of the thread with this token (`hybrid_handover::thread_token`), when it
/// called a plugin already: the holder of a plugin's lock did.
pub(crate) fn waker_of(token: u64) -> Option<hybrid_handover::Waker> {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|slot| slot.waker.token().get() == token)
        .map(|slot| slot.waker.clone())
}

/// Marks this thread as inside `tag` until dropped.
#[derive(Debug)]
pub(crate) struct Entered {
    slot: &'static Slot,
    previous: *mut Tag,
    /// The length of [`ENTERED`] before this call.
    depth: usize,
}

impl Drop for Entered {
    fn drop(&mut self) {
        self.slot.plugin.store(self.previous, Ordering::Release);
        ENTERED.with_borrow_mut(|tags| tags.truncate(self.depth));
    }
}

thread_local! {
    /// The plugins whose calls are running on this thread, outermost first.
    static ENTERED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Whether this thread runs a call into a plugin right now (a callback of any plugin).
pub(crate) fn in_plugin_call() -> bool {
    ENTERED.with_borrow(|tags| !tags.is_empty())
}

/// Why a call into a plugin was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Refused {
    /// The thread is inside the plugin already (directly or through other plugins) and the
    /// call may not nest.
    Reentered,
    /// [`abi::limits::MAX_CALL_DEPTH`] calls are nested already.
    TooDeep,
    /// The serialized plugin runs on a thread that waits, directly or through other threads,
    /// for a plugin this thread is in: waiting would deadlock (never returned by [`enter`]).
    Deadlock,
}

/// Enters a plugin on this thread. Refused when the thread is inside it already (a host
/// function of the plugin led back into it, also through other plugins: A, B, A) unless
/// `nested` allows that ([`abi::subscribe_flag::NESTED`]), and beyond
/// [`abi::limits::MAX_CALL_DEPTH`] nested calls.
pub(crate) fn enter(tag: &'static Tag, nested: bool) -> Result<Entered, Refused> {
    let slot = slot();
    let tag = ptr::from_ref(tag).cast_mut();
    let depth = ENTERED.with_borrow_mut(|tags| {
        if !nested && tags.contains(&tag.addr()) {
            return Err(Refused::Reentered);
        }
        let depth = tags.len();
        if u32::try_from(depth).map_or(true, |d| d >= abi::limits::MAX_CALL_DEPTH) {
            return Err(Refused::TooDeep);
        }
        tags.push(tag.expose_provenance());
        Ok(depth)
    })?;
    let previous = slot.plugin.swap(tag, Ordering::AcqRel);
    Ok(Entered {
        slot,
        previous,
        depth,
    })
}

/// The ids of the plugins whose calls are running on this thread, outermost first.
pub(crate) fn current_chain() -> Vec<String> {
    ENTERED.with_borrow(|tags| {
        tags.iter()
            .map(|&addr| {
                // SAFETY: entries are exposed addresses of leaked tags, never freed.
                let tag = unsafe { &*ptr::with_exposed_provenance::<Tag>(addr) };
                tag.id.clone()
            })
            .collect()
    })
}

/// The plugin the current thread is in, if any.
pub fn current_plugin() -> Option<String> {
    let slot = SLOT.with(Cell::get)?;
    // SAFETY: tags are leaked and never freed.
    unsafe { slot.plugin.load(Ordering::Acquire).as_ref() }.map(|t| t.id.clone())
}

/// Threads that are inside a plugin right now: `(thread name, plugin id)`. For watchdog and
/// crash reports.
pub fn active_plugins() -> Vec<(String, String)> {
    SLOTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(|slot| {
            // SAFETY: tags are leaked and never freed.
            let tag = unsafe { slot.plugin.load(Ordering::Acquire).as_ref() }?;
            Some((slot.thread.clone(), tag.id.clone()))
        })
        .collect()
}

/// The crash file of the running host, for the fatal fault report.
static CRASH_PATH: OnceLock<FaultFile> = OnceLock::new();
/// The log file a fatal crash writes its line to.
static LOG_PATH: OnceLock<FaultFile> = OnceLock::new();

/// Remembers where crashes are recorded and installs the fatal crash report (once).
pub(crate) fn install(plugins_dir: &Path) {
    if let Some(file) = FaultFile::new(&plugins_dir.join(CRASH_FILE)) {
        let _ = CRASH_PATH.set(file);
    }
    fault::on_fatal(report);
}

/// A fatal crash (segfault, abort, a Windows access violation or stack overflow) also writes
/// its line to `log_file` (`logs/latest.log`): the log writer's thread does not get to it any
/// more. Installs the fatal crash report (once), also without plugins.
pub fn log_fatal_to(log_file: &Path) {
    if let Some(file) = FaultFile::new(log_file) {
        let _ = LOG_PATH.set(file);
    }
    fault::on_fatal(report);
}

/// The report of a fatal fault ([`fault::on_fatal`]): one line on the console and in the log
/// naming the thread and the plugin it was in, and that plugin in the crash file. Runs inside
/// the fault handler: no heap, no locks.
fn report(what: &[u8], secs: u64) {
    let slot = SLOT.try_with(Cell::get).ok().flatten();
    // SAFETY: tags are leaked and never freed.
    let tag = slot.and_then(|slot| unsafe { slot.plugin.load(Ordering::Acquire).as_ref() });
    let thread = slot.map_or(&b"unknown"[..], |slot| slot.thread.as_bytes());
    let line = FatalLine::new(secs, what, thread, tag);
    fault::write_stderr(b"\n");
    fault::write_stderr(line.bytes());
    if let Some(log) = LOG_PATH.get() {
        log.append(line.bytes());
    }
    if let Some(tag) = tag
        && let Some(crash) = CRASH_PATH.get()
    {
        crash.append(&tag.line);
    }
}

/// The line of a fatal crash, built without the heap inside a signal or exception handler.
struct FatalLine {
    buf: [u8; 640],
    len: usize,
}

impl FatalLine {
    /// `[hh:mm:ss] [<thread>/ERROR]: Fatal <what> in thread <thread>`, then the plugin the
    /// thread was in and where that is recorded, ending with a line break. `secs` are the
    /// seconds since 1970 (UTC, as the log's times).
    fn new(secs: u64, what: &[u8], thread: &[u8], tag: Option<&Tag>) -> Self {
        let mut line = FatalLine {
            buf: [0; 640],
            len: 0,
        };
        line.push(b"[");
        line.number((secs / 3600) % 24);
        line.push(b":");
        line.number((secs / 60) % 60);
        line.push(b":");
        line.number(secs % 60);
        line.push(b"] [");
        line.push(thread);
        line.push(b"/ERROR]: Fatal ");
        line.push(what);
        line.push(b" in thread \"");
        line.push(thread);
        line.push(b"\"");
        if let Some(tag) = tag {
            line.push(b" during a call into plugin ");
            line.push(tag.id.as_bytes());
            line.push(b" (recorded in ");
            line.push(CRASH_PATH.get().map_or(&b".crashed"[..], FaultFile::shown));
            line.push(b"; the crash report of a Java plugin is hs_err_pid<pid>.log in logs/ or the server folder)");
        }
        line.push(b"\n");
        line
    }

    fn push(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(self.buf.len().saturating_sub(self.len));
        if let (Some(to), Some(from)) = (self.buf.get_mut(self.len..self.len + n), bytes.get(..n)) {
            to.copy_from_slice(from);
            self.len += n;
        }
    }

    /// Two decimal digits.
    fn number(&mut self, value: u64) {
        let digits = [b'0' + (value / 10 % 10) as u8, b'0' + (value % 10) as u8];
        self.push(&digits);
    }

    fn bytes(&self) -> &[u8] {
        self.buf.get(..self.len).unwrap_or_default()
    }
}

/// This thread starts a tick or a world task the watchdog watches (its heartbeat).
pub fn tick_enter() {
    let slot = slot();
    slot.ticking.store(
        slot.ticking.load(Ordering::Relaxed).saturating_add(1),
        Ordering::Relaxed,
    );
}

/// This thread ended a unit of work it started with [`tick_enter`].
pub fn tick_leave() {
    let slot = slot();
    slot.ticking.store(
        slot.ticking.load(Ordering::Relaxed).saturating_sub(1),
        Ordering::Relaxed,
    );
}

/// Records the plugins active right now on threads that run a tick in the crash file
/// (watchdog kill): a plugin busy on another thread (an async task) did not hang the tick.
/// Returns their ids.
pub fn record_crash() -> Vec<String> {
    let mut ids = Vec::new();
    let mut text = String::new();
    let slots = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
    for slot in slots
        .iter()
        .filter(|s| s.ticking.load(Ordering::Relaxed) > 0)
    {
        // SAFETY: tags are leaked and never freed.
        if let Some(tag) = unsafe { slot.plugin.load(Ordering::Acquire).as_ref() } {
            text.push_str(&String::from_utf8_lossy(&tag.line));
            ids.push(tag.id.clone());
        }
    }
    if let (false, Some(file)) = (text.is_empty(), CRASH_PATH.get()) {
        let path = file.path();
        let mut old = hybrid_platform::fs::read_to_string(path).unwrap_or_default();
        old.push_str(&text);
        let _ = hybrid_platform::fs::write(path, old);
    }
    ids
}

/// How soon after a start the next one must follow for crashes in a plugin at both runs to
/// count as a crash loop.
pub(crate) const LOOP_WINDOW_SECS: u64 = 10 * 60;

/// What the crash file says about a plugin at this start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Crashed {
    /// It crashed the server at the last run; it loads again (`streak` runs in a row).
    Retry { id: String, streak: u32 },
    /// It crashed the server at the last runs in a row (a crash loop) or
    /// `plugins.skip-crashed` is on: this start goes without it.
    Skip { id: String, persistent: bool },
}

/// Reads the crash file, decides for every installed plugin `(id, sha256)` that crashed the
/// server at the last run and rewrites the file for this start. Never refuses a start: a
/// plugin is skipped only in a crash loop (or with `skip_crashed`), and once.
pub(crate) fn review(
    plugins_dir: &Path,
    installed: &[(&str, &str)],
    now: u64,
    skip_crashed: bool,
) -> Vec<Crashed> {
    let path = plugins_dir.join(CRASH_FILE);
    let text = hybrid_platform::fs::read_to_string(&path).unwrap_or_default();
    let (verdicts, kept) = decide(&text, installed, now, skip_crashed);
    if kept.is_empty() {
        let _ = hybrid_platform::fs::remove_file(&path);
    } else {
        let _ = hybrid_platform::fs::write(&path, kept);
    }
    verdicts
}

/// [`review`] on the text of the crash file: the verdicts and the new text.
///
/// Lines are `<id>\t<sha256>` for a crash (appended by the signal handler and the watchdog) and
/// `<id>\t<sha256>\t<streak>\t<unix seconds>` for a plugin that loaded again at that start
/// after `streak` crashes in a row (or was skipped with `skip_crashed`).
fn decide(
    text: &str,
    installed: &[(&str, &str)],
    now: u64,
    skip_crashed: bool,
) -> (Vec<Crashed>, String) {
    let mut crashes: Vec<(&str, &str)> = Vec::new();
    let mut records: Vec<(&str, &str, u32, u64)> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            [id, sha] if !crashes.contains(&(id, sha)) => crashes.push((id, sha)),
            [id, sha, streak, at] => {
                if let (Ok(streak), Ok(at)) = (streak.parse(), at.parse()) {
                    records.push((id, sha, streak, at));
                }
            }
            _ => {}
        }
    }
    let mut verdicts = Vec::new();
    let mut kept = String::new();
    for &(id, sha) in installed {
        let record = records.iter().find(|r| r.0 == id && r.1 == sha);
        let fresh = crashes.contains(&(id, sha));
        if skip_crashed && (fresh || record.is_some()) {
            let streak = record.map_or(1, |r| r.2);
            let _ = writeln!(kept, "{id}\t{sha}\t{streak}\t{now}");
            verdicts.push(Crashed::Skip {
                id: id.to_owned(),
                persistent: true,
            });
            continue;
        }
        if !fresh {
            // The last run did not crash in it: the streak ends.
            continue;
        }
        let streak = match record {
            Some(&(_, _, streak, at)) if now.saturating_sub(at) <= LOOP_WINDOW_SECS => {
                streak.saturating_add(1)
            }
            _ => 1,
        };
        if streak >= 2 {
            // Skipped once; without a record it is loaded again at the next start.
            verdicts.push(Crashed::Skip {
                id: id.to_owned(),
                persistent: false,
            });
        } else {
            let _ = writeln!(kept, "{id}\t{sha}\t{streak}\t{now}");
            verdicts.push(Crashed::Retry {
                id: id.to_owned(),
                streak,
            });
        }
    }
    (verdicts, kept)
}

#[cfg(test)]
mod tests {
    use super::{Crashed, LOOP_WINDOW_SECS, decide};

    const INSTALLED: [(&str, &str); 2] = [("a", "1"), ("b", "2")];

    fn retry(id: &str, streak: u32) -> Crashed {
        Crashed::Retry {
            id: id.into(),
            streak,
        }
    }

    #[test]
    fn a_crash_retries_and_a_quick_second_one_skips_once() {
        let (v, text) = decide("a\t1\na\t1\nc\t3\n", &INSTALLED, 100, false);
        assert_eq!(v, [retry("a", 1)]);
        assert_eq!(text, "a\t1\t1\t100\n");
        let (v, text) = decide(&format!("{text}a\t1\n"), &INSTALLED, 200, false);
        assert_eq!(
            v,
            [Crashed::Skip {
                id: "a".into(),
                persistent: false
            }]
        );
        assert_eq!(text, "");
        // The next start loads it again.
        assert_eq!(
            decide(&text, &INSTALLED, 300, false),
            (Vec::new(), String::new())
        );
    }

    #[test]
    fn slow_crashes_other_builds_and_clean_runs_reset_the_streak() {
        let late = 100 + LOOP_WINDOW_SECS + 1;
        let (v, _) = decide("a\t1\t1\t100\na\t1\n", &INSTALLED, late, false);
        assert_eq!(v, [retry("a", 1)]);
        let (v, _) = decide("a\t0\t1\t100\na\t1\n", &INSTALLED, 200, false);
        assert_eq!(v, [retry("a", 1)]);
        assert_eq!(
            decide("a\t1\t1\t100\n", &INSTALLED, 200, false),
            (Vec::new(), String::new())
        );
    }

    #[test]
    fn skip_crashed_skips_until_the_library_changes() {
        let skip = |id: &str| Crashed::Skip {
            id: id.into(),
            persistent: true,
        };
        let (v, text) = decide("b\t2\n", &INSTALLED, 100, true);
        assert_eq!(v, [skip("b")]);
        let (v, text) = decide(&text, &INSTALLED, 5000, true);
        assert_eq!(v, [skip("b")]);
        assert_eq!(text, "b\t2\t1\t5000\n");
        assert_eq!(
            decide(&text, &[("b", "new")], 6000, true),
            (Vec::new(), String::new())
        );
    }
}
