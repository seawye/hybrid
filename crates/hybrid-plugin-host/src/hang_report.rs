//! Hang reports (`hosting.set_hang_report`): what plugins tell about a hang, e.g. the thread
//! dump of a runtime they host. The watchdog asks for them ([`collect`]) when the server stops
//! responding. They run on a thread of their own, never under a host lock, so a report that
//! hangs as well never blocks the watchdog; host functions refuse that thread, as the threads
//! they would wait for may be the hanging ones.

use std::cell::Cell;
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError, mpsc};
use std::time::Duration;

use hybrid_abi::{self as abi, status};

use crate::Plugin;
use crate::lockcheck::CheckedMutex;
use crate::user::UserData;

/// How long the watchdog waits for all reports.
pub const TIMEOUT: Duration = Duration::from_secs(3);

/// The most text kept of one report.
const MAX_REPORT_BYTES: usize = 1 << 20;

/// A plugin's hang report.
struct Report {
    plugin: Arc<Plugin>,
    write: abi::hosting::HangReportFn,
    user: UserData,
}

/// What the reports of one round wrote so far.
#[derive(Default)]
struct Output {
    entries: CheckedMutex<Vec<Entry>>,
}

/// The text of one report.
struct Entry {
    plugin: String,
    text: Vec<u8>,
    truncated: bool,
    finished: bool,
}

/// The registered reports.
static REPORTS: CheckedMutex<Vec<Arc<Report>>> = CheckedMutex::new("host.hang_reports", Vec::new());

/// The round whose thread still runs, if any: a new round waits until it ended.
static RUNNING: CheckedMutex<Option<Arc<Output>>> =
    CheckedMutex::new("host.hang_report_round", None);

thread_local! {
    /// This thread runs hang reports.
    static REPORTING: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread runs hang reports: host functions refuse it.
pub(crate) fn reporting() -> bool {
    REPORTING.get()
}

/// Sets the hang report of `plugin`, or clears it with `None`; the replaced report is dropped
/// once its running `write` returned. Refused for a removed plugin.
pub(crate) fn set(
    plugin: &Arc<Plugin>,
    report: Option<(abi::hosting::HangReportFn, UserData)>,
) -> crate::api::Result<()> {
    let old = {
        let mut reports = REPORTS.lock().unwrap_or_else(PoisonError::into_inner);
        // Checked under the lock: `remove_plugin` after the flag is set finds what got in.
        if plugin.removed.load(Ordering::Acquire) {
            if let Some((_, user)) = report {
                user.refuse();
            }
            return Err(crate::api::Error::invalid("unknown plugin id"));
        }
        let old = reports
            .iter()
            .position(|r| r.plugin.abi_id == plugin.abi_id)
            .map(|i| reports.swap_remove(i));
        if let Some((write, user)) = report {
            reports.push(Arc::new(Report {
                plugin: Arc::clone(plugin),
                write,
                user,
            }));
        }
        old
    };
    // Outside the lock: the last owner calls the plugin's drop.
    drop(old);
    Ok(())
}

/// Drops the hang report of plugin `abi_id` (unload, restart, removal).
pub(crate) fn remove_plugin(abi_id: abi::PluginId) {
    let old: Vec<Arc<Report>> = {
        let mut reports = REPORTS.lock().unwrap_or_else(PoisonError::into_inner);
        let (old, kept) = std::mem::take(&mut *reports)
            .into_iter()
            .partition(|r| r.plugin.abi_id == abi_id);
        *reports = kept;
        old
    };
    drop(old);
}

/// Clears `RUNNING` and wakes the waiter when the hang-report thread exits.
struct RunningGuard {
    done: mpsc::Sender<()>,
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let _ = self.done.send(());
    }
}

/// Asks every plugin's hang report and returns its text as log lines, waiting at most
/// `timeout`; nothing when no plugin set one. While the reports of an earlier call still run,
/// returns what they wrote so far instead of asking again.
pub fn collect(timeout: Duration) -> Vec<String> {
    let reports = REPORTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if reports.is_empty() {
        return Vec::new();
    }
    let output = {
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(output) = running.as_ref() {
            let mut lines =
                vec!["Hang reports asked before still run; what they wrote so far:".to_owned()];
            lines.extend(render(output));
            return lines;
        }
        let output = Arc::new(Output::default());
        *running = Some(Arc::clone(&output));
        output
    };

    let (done, finished) = mpsc::channel::<()>();
    let round = Arc::clone(&output);
    let spawned =
        hybrid_platform::thread::named("Plugin hang report".to_owned()).spawn(move || {
            let _guard = RunningGuard { done };
            let reports = reports;
            REPORTING.set(true);
            run(&reports, &round);
            // The reports drop here, after their last `write`, holding no lock.
            drop(reports);
        });
    match spawned {
        Ok(_) => {
            let _ = finished.recv_timeout(timeout);
        }
        Err(e) => {
            *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = None;
            return vec![format!("The hang reports could not start: {e}")];
        }
    }
    render(&output)
}

/// Runs the reports one after another, on the report thread.
fn run(reports: &[Arc<Report>], output: &Output) {
    for (index, report) in reports.iter().enumerate() {
        output
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Entry {
                plugin: report.plugin.id().to_owned(),
                text: Vec::new(),
                truncated: false,
                finished: false,
            });
        let user = report.user.ptr();
        let write = report.write;
        crate::sink::with_byte_sink(
            |bytes| append(output, index, bytes),
            |sink| {
                // Without the plugin's lock: a hanging thread may hold it.
                report.plugin.call_unlocked("its hang report", || {
                    // SAFETY: the plugin's report function with its data; the sink lives for
                    // the call.
                    unsafe { write(user, sink) };
                    status::OK
                })
            },
        );
        if let Some(entry) = output
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(index)
        {
            entry.finished = true;
        }
    }
}

/// Appends what report `index` wrote, up to [`MAX_REPORT_BYTES`].
fn append(output: &Output, index: usize, bytes: &[u8]) {
    let mut entries = output
        .entries
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(entry) = entries.get_mut(index) else {
        return;
    };
    let room = MAX_REPORT_BYTES.saturating_sub(entry.text.len());
    if bytes.len() > room {
        entry.truncated = true;
    }
    entry
        .text
        .extend_from_slice(&bytes[..bytes.len().min(room)]);
}

/// The log lines of what the reports wrote.
fn render(output: &Output) -> Vec<String> {
    let entries = output
        .entries
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut lines = Vec::new();
    for entry in entries.iter() {
        lines.push(format!("Hang report of plugin {}:", entry.plugin));
        let text = String::from_utf8_lossy(&entry.text);
        lines.extend(text.lines().map(|line| format!("  {line}")));
        if entry.truncated {
            lines.push("  … truncated".to_owned());
        }
        if !entry.finished {
            lines.push("  … (still running)".to_owned());
        }
    }
    lines
}
