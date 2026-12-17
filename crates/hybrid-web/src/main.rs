//! The web shell: Hybrid in a browser tab. Built for `wasm32-wasip1-threads`, it runs in the
//! Web Workers of its JavaScript host (`web/`), which serves WASI preview 1 over the tab's
//! private file system (OPFS), and the streams and HTTP requests of `hybrid-platform`'s
//! `browser` backend. Players join through the tunnel: the host has no listening socket of its
//! own on the internet.
//!
//! The host passes the server folder in `HYBRID_DIR` (default `/server`), the console lines
//! on standard input, and reads the log from standard output. A line `\u{1}complete <id> <text>`
//! on standard input asks for the Tab completion of `text` instead ([`complete`]). `HYBRID_LOG` sets the log level
//! like the native server's (default `info`). The server's status events go to the host's
//! `hybrid_web.event` ([`events`]); `settings get|set` reads or writes the settings of the
//! stopped server instead of starting it ([`settings`]). The browser's defaults apply to every
//! configuration the server loads ([`defaults`]).

mod defaults;
mod events;
mod settings;

use std::io::{BufRead as _, Write as _};
use std::process::ExitCode;

use log::{LevelFilter, Log, Metadata, Record};
use hybrid_server::{ServerBuilder, StartError};

/// The log as the console shows it: `[hh:mm:ss] [thread/LEVEL]: message` on standard output.
struct Console;

impl Log for Console {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let secs = hybrid_platform::time::wall()
            .duration_since(hybrid_platform::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let thread = std::thread::current();
        let line = format!(
            "[{:02}:{:02}:{:02}] [{}/{}]: {}\n",
            secs / 3600 % 24,
            secs / 60 % 60,
            secs % 60,
            thread.name().unwrap_or("unnamed"),
            record.level(),
            record.args()
        );
        let _ = std::io::stdout().lock().write_all(line.as_bytes());
    }

    fn flush(&self) {
        let _ = std::io::stdout().flush();
    }
}

static LOGGER: Console = Console;

/// Per-thread caches in front of the C library's `malloc`, whose one lock the server's threads
/// would otherwise wait on ([`hybrid_platform::alloc`]).
#[cfg(target_os = "wasi")]
#[global_allocator]
static ALLOCATOR: hybrid_platform::alloc::ThreadCache = hybrid_platform::alloc::ThreadCache;

/// Lets the server hand back what the allocator's caches keep after bursts of work.
#[cfg(target_os = "wasi")]
fn allocator(builder: &mut ServerBuilder) {
    builder
        .memory_release(hybrid_platform::alloc::release_memory)
        .thread_memory_release(hybrid_platform::alloc::release_thread_memory);
}

/// Other targets (a check of the shell) keep the system allocator.
#[cfg(not(target_os = "wasi"))]
fn allocator(_builder: &mut ServerBuilder) {}

/// The start of a completion request on standard input: no console command starts with a
/// control character.
const COMPLETE: &str = "\u{1}complete ";

/// Answers the completion request `<id> <text>` with the event `completion{id, start, matches}`:
/// the suggestions players get for the console's command (behind an optional `/`), `start` the
/// offset in `text` (in UTF-16 units, as JavaScript counts) of the range they replace. Asked in
/// the server's next pre-phase.
fn complete(handle: &hybrid_server::ServerHandle, request: &str) {
    let (id, text) = request.split_once(' ').unwrap_or((request, ""));
    let Ok(id) = id.parse::<u64>() else { return };
    let text = text.to_owned();
    handle.run_global(move |server| {
        let command = text.strip_prefix('/').unwrap_or(&text);
        let slash = text.len() - command.len();
        let (start, matches) = hybrid_server::console_suggestions(
            &server.global().parts(),
            &**server.frame(),
            command,
        );
        let start = text
            .get(..slash + start.min(command.len()))
            .map_or(text.encode_utf16().count(), |s| s.encode_utf16().count());
        events::completion(id, start, &matches);
    });
}

fn main() -> ExitCode {
    if log::set_logger(&LOGGER).is_ok() {
        let level = hybrid_platform::env::var("HYBRID_LOG")
            .ok()
            .and_then(|l| l.parse().ok())
            .unwrap_or(LevelFilter::Info);
        log::set_max_level(level);
    }
    let dir = hybrid_platform::env::var("HYBRID_DIR").unwrap_or_else(|_| "/server".into());
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some((mode, rest)) = args.split_first() {
        let done = if mode == "settings" {
            settings::run(std::path::Path::new(&dir), rest)
        } else {
            Err(format!(
                "unknown mode {mode:?}: settings get | settings set <json>"
            ))
        };
        return match done {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    let mut builder = ServerBuilder::new(dir);
    allocator(&mut builder);
    builder.events(events::sink()).configure(defaults::browser);
    let server = match builder.start() {
        Ok(server) => server,
        Err(e @ StartError::Eula(_)) => {
            log::error!("{e}");
            events::stopped(2);
            return ExitCode::from(2);
        }
        Err(e) => {
            log::error!("Failed to start the server: {e}");
            events::stopped(1);
            return ExitCode::FAILURE;
        }
    };
    let handle = server.handle();
    let console =
        hybrid_platform::thread::named("Server console handler".to_owned()).spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if let Some(request) = line.strip_prefix(COMPLETE) {
                    complete(&handle, request);
                    continue;
                }
                let line = line.trim();
                if !line.is_empty() {
                    handle.console(line.to_owned());
                }
            }
        });
    if let Err(e) = console {
        log::warn!("Cannot start the console reader: {e}");
    }
    let code = server.run();
    events::stopped(code);
    ExitCode::from(code)
}
