//! Single logger for the library. A write lock at teardown drains in-flight calls
//! before the host may destroy callback state. Callbacks cannot reenter the ABI.

use super::{Result, StartOptions, Str, WakeFn, status};
use hybrid_abi::embed::{EventFn, LogFn};
use hybrid_platform::fs::{self, File};
use std::cell::Cell;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError, RwLock};

thread_local! {static INSIDE:Cell<bool>=const{Cell::new(false)};}
pub(super) fn inside() -> bool {
    INSIDE.with(Cell::get)
}
fn invoke(call: impl FnOnce()) {
    INSIDE.with(|flag| {
        if !flag.replace(true) {
            call();
            flag.set(false);
        }
    });
}
#[derive(Clone, Copy)]
pub(super) struct Hooks {
    log: LogFn,
    log_user: usize,
    event: EventFn,
    event_user: usize,
}
impl From<StartOptions> for Hooks {
    fn from(o: StartOptions) -> Self {
        Self {
            log: o.log,
            log_user: o.log_user as usize,
            event: o.event,
            event_user: o.event_user as usize,
        }
    }
}
struct Sink {
    hooks: Hooks,
    file: Option<Mutex<File>>,
}
static SINK: RwLock<Option<Sink>> = RwLock::new(None);
static HIDE: AtomicBool = AtomicBool::new(true);

pub(super) fn install() -> Result {
    static LOGGER: OnceLock<bool> = OnceLock::new();
    if *LOGGER.get_or_init(|| log::set_logger(&Logger).is_ok()) {
        log::set_max_level(log::LevelFilter::Info);
        Ok(())
    } else {
        Err((status::BUSY, "logger already in use".into()))
    }
}
pub(super) fn begin(hooks: Hooks) {
    HIDE.store(true, Ordering::Relaxed);
    *SINK.write().unwrap_or_else(PoisonError::into_inner) = Some(Sink { hooks, file: None });
}
pub(super) fn start_file(dir: &Path) -> std::io::Result<()> {
    let mut sink = SINK.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(s) = sink.as_mut()
        && s.hooks.log.is_none()
    {
        let logs = dir.join("logs");
        fs::create_dir_all(&logs)?;
        s.file = Some(Mutex::new(File::create(logs.join("latest.log"))?));
    }
    Ok(())
}
pub(super) fn hide_ips(hide: bool) {
    HIDE.store(hide, Ordering::Relaxed);
}
pub(super) fn end() {
    *SINK.write().unwrap_or_else(PoisonError::into_inner) = None;
}
pub(super) fn event(state: u32, text: &str) {
    if let Some(s) = SINK.read().unwrap_or_else(PoisonError::into_inner).as_ref()
        && let Some(event) = s.hooks.event
    {
        // SAFETY: the sink holds the callback lease, text is valid throughout the call.
        invoke(|| unsafe { event(s.hooks.event_user as *mut _, state, Str::new(text)) });
    }
}
pub(super) fn wake(wake: WakeFn, user: usize) {
    if let Some(wake) = wake {
        // SAFETY: connection close synchronizes with this call before releasing user data.
        invoke(|| unsafe { wake(user as *mut _) });
    }
}
struct Logger;
impl log::Log for Logger {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        if inside() {
            return;
        }
        let sink = SINK.read().unwrap_or_else(PoisonError::into_inner);
        let Some(s) = sink.as_ref() else { return };
        let line = record.args().to_string();
        let text = if HIDE.load(Ordering::Relaxed) {
            hybrid_server::control::redact_ips(&line)
        } else {
            line.as_str().into()
        };
        if let Some(log) = s.hooks.log {
            // SAFETY: the sink holds the callback lease and both strings outlive the call.
            invoke(|| unsafe {
                log(
                    s.hooks.log_user as *mut _,
                    record.level() as u32,
                    Str::new(record.target()),
                    Str::new(&text),
                );
            });
        } else if let Some(file) = &s.file {
            let _ = writeln!(
                file.lock().unwrap_or_else(PoisonError::into_inner),
                "[{}] {text}",
                record.level()
            );
        }
    }
    fn flush(&self) {}
}
