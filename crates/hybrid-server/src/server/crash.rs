//! Crash handling: crash reports like Vanilla's `CrashReport` (`crash-reports/`) and the
//! watchdog's bounded emergency save of the worlds that still respond.

use hybrid_platform::time::Duration;
use std::any::Any;
use std::backtrace::Backtrace;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Once, PoisonError};

use super::{Route, Routes, WorldMsg};
use crate::global::Global;
use crate::world::WorldId;

/// How long the watchdog waits for the emergency save before it ends the process.
pub(crate) const EMERGENCY_SAVE_TIME: Duration = Duration::from_secs(10);

/// How long of [`EMERGENCY_SAVE_TIME`] the emergency save waits for the worlds: the rest is
/// for the server's own data (`level.dat`, the journal), which it saves after them.
const EMERGENCY_WORLDS_TIME: Duration = Duration::from_secs(7);

thread_local! {
    /// The message and backtrace of the last panic on this thread, for its crash report.
    static LAST_PANIC: RefCell<Option<(String, Backtrace)>> = const { RefCell::new(None) };
}

/// Keeps the backtrace of each panic for the crash report; the previous hook still prints it.
/// The hook is process-wide by nature, so it is installed once for every server of the process.
pub(super) fn install_hook() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            previous(info);
            // Captured unresolved: symbols are only resolved when a report is written.
            let capture = (info.to_string(), Backtrace::force_capture());
            let _ = LAST_PANIC.try_with(|last| *last.borrow_mut() = Some(capture));
        }));
    });
}

/// The text of a panic payload.
fn payload_text(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("Box<dyn Any>")
}

/// Logs a crash caught on this thread and writes its crash report.
pub(super) fn report(dir: &Path, version: &str, description: &str, payload: &(dyn Any + Send)) {
    let (message, backtrace) = LAST_PANIC
        .try_with(|last| last.borrow_mut().take())
        .ok()
        .flatten()
        .map_or_else(
            || (payload_text(payload).to_owned(), String::new()),
            |(message, backtrace)| (message, backtrace.to_string()),
        );
    log::error!("Encountered an unexpected exception: {description}: {message}");
    write_report(
        dir,
        version,
        description,
        &format!("{message}\n{backtrace}"),
    );
}

/// Writes `crash-reports/crash-<time>-server.txt` and logs where.
pub(crate) fn write_report(dir: &Path, version: &str, description: &str, details: &str) {
    let secs = hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // Local time, as Vanilla's reports.
    let (y, mo, d, h, mi, s) = hybrid_base::date::local(secs);
    let folder = dir.join("crash-reports");
    let path: PathBuf = folder.join(format!(
        "crash-{y:04}-{mo:02}-{d:02}_{h:02}.{mi:02}.{s:02}-server.txt"
    ));
    let thread = std::thread::current();
    let mut text = String::from("---- Minecraft Crash Report ----\n\n");
    let _ = writeln!(text, "Time: {y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}");
    let _ = writeln!(text, "Description: {description}\n");
    let _ = writeln!(text, "{details}\n");
    let _ = writeln!(text, "-- System Details --\nDetails:");
    let _ = writeln!(
        text,
        "\tMinecraft Version: {}",
        hybrid_data::version::VERSION_ID
    );
    let _ = writeln!(text, "\tServer: {version}");
    let _ = writeln!(text, "\tThread: {}", thread.name().unwrap_or("unnamed"));
    let _ = writeln!(
        text,
        "\tOperating System: {} ({})",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    match hybrid_platform::fs::create_dir_all(&folder)
        .and_then(|()| hybrid_platform::fs::write(&path, text))
    {
        Ok(()) => log::error!("This crash report has been saved to: {}", path.display()),
        Err(e) => log::error!("We were unable to save this crash report to disk: {e}"),
    }
}

/// The watchdog's last act at the hard limit (run on its own thread, the watchdog waits at most
/// [`EMERGENCY_SAVE_TIME`]): the crash report with the hang `details`, then every world whose
/// thread still responds saves (players, saved data, chunks; a world busy with the hanging
/// tick is never touched), then `level.dat`. Worlds of the server thread (sequential mode) hang
/// with it and are not saved.
pub(super) fn emergency_save(
    routes: Routes,
    global: Arc<Global>,
    frame: Arc<crate::frame::Frame>,
) -> Box<dyn FnOnce(&str) + Send> {
    Box::new(move |details| {
        let deadline = hybrid_platform::time::now() + EMERGENCY_WORLDS_TIME;
        write_report(
            frame.operator.dir(),
            &global.edge.version,
            "Watching Server",
            details,
        );
        let skip_chunks = !global.world.level.auto_save.load(Ordering::Relaxed);
        let (done, saved) = mpsc::channel::<WorldId>();
        let mut pending = Vec::new();
        let senders: Vec<_> = routes
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .enumerate()
            .filter_map(|(index, route)| match route.as_deref() {
                Some(Route::World(sender)) => Some((index, sender.clone())),
                Some(Route::Server) | None => None,
            })
            .collect();
        let owners = global.world.dimensions.worlds().count();
        for (index, sender) in senders {
            let Ok(id) = u16::try_from(index).map(WorldId) else {
                continue;
            };
            let done = done.clone();
            let state = Arc::clone(&global);
            let task = Box::new(move |world: &mut crate::world::ServerWorld| {
                world.save(true, skip_chunks, true);
                if state.world.level.writer().journal().is_none()
                    || (!world.in_transit() && !world.level().chunks.saves_under_way())
                {
                    let _ = done.send(id);
                }
            });
            if sender.send(WorldMsg::Task(task)).is_ok() {
                pending.push(id);
            }
        }
        drop(done);
        let asked = pending.len();
        while !pending.is_empty() {
            let left = deadline.saturating_duration_since(hybrid_platform::time::now());
            match saved.recv_timeout(left) {
                Ok(id) => pending.retain(|&p| p != id),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        let name = |id: WorldId| global.world.dimensions.name(id).unwrap_or("?").to_owned();
        let unsaved: Vec<String> = pending.into_iter().map(name).collect();
        global.systems.game.save(&global.world.level);
        global.world.level.save();
        global.world.level.writer().flush();
        let writer = global.world.level.writer();
        if let Some(j) = writer.journal()
            && (skip_chunks
                || asked == 0
                || asked != owners
                || !unsaved.is_empty()
                || j.in_transit()
                || !writer.publish_now())
        {
            log::error!("Incomplete emergency save, keeping the previous common recovery point");
        } else if asked == 0 {
            log::error!("The worlds tick on the hanging server thread and were not saved");
        } else if unsaved.is_empty() {
            log::error!("Saved all worlds");
        } else {
            log::error!(
                "Saved the worlds that still respond; not saved (busy): {}",
                unsaved.join(", ")
            );
        }
    })
}
