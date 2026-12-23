//! The Hybrid server binary: a thin CLI over `hybrid-server`.

mod alloc;
#[cfg(unix)]
mod control;
mod cpu;
mod handover;
mod health;
mod license;
mod logfile;
mod logger;
mod runtime;
#[cfg(unix)]
mod sleep;
mod terminal;
mod unclean;
mod update;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_server::{Ended, ServerBuilder, ServerHandle, StartError};

const USAGE: &str = "\
Usage: hybrid [command] [options]

Commands:
  run              Start the server (default)
  health           Send a status ping to the local server; exit code 0 if it answers
  convert          Convert the world into another format while the server is stopped
  export <target>  Write a copy of the world in another format into <target>
                   (default: a Vanilla (Anvil) copy of an own-format world)
  backup list      List the backups (backup.directory of hybrid.toml)
  backup restore <backup> [--to <folder>]
                   Restore a backup (latest, its time stamp or its name): into
                   <folder>, or in place of the worlds while the server is stopped
                   (the worlds are kept as the backup before-restore first)
  backup export <backup> [--to <file>]
                   Write an incremental backup as one zip archive (default:
                   <backup folder>/exports/<backup>.zip)
  upgrade-world    Rewrite every chunk of an own-format world written by an older
                   Minecraft version in this version (otherwise chunks are upgraded
                   when they are saved)
  version          Print the version
  license          Print the licence (LICENSE) and notices (NOTICE); with --third-party
                   the licences of the third-party software in the program

Options of run, health, convert, export, backup and upgrade-world:
  --dir <path>   Server folder with config files and worlds (default: current folder)

Options of run:
  --safeMode     Load the world with the Vanilla data pack only (when a data pack with
                 errors stops the start)

Options of convert:
  --to <format>  hybrid or anvil (default: storage.world-format of hybrid.toml).
                 The new files are verified before the old ones are moved into
                 world-format-backup/ (storage.keep-converted-files) or deleted.
                 An interrupted conversion is resumed by running it again

Options of export:
  --to <format>  anvil (default) or hybrid

Options of health:
  --port <port>  Port to ping (default: HYBRID_SERVER_PORT, else server-port of
                 server.properties, else 25565)

Environment:
  HYBRID_LOG=<level>   error, warn, info (default), debug or trace
  HYBRID_COLOR=<mode>  auto (default), always or never: console colours
                          (NO_COLOR also turns them off)
  HYBRID_<KEY>=<value> Overrides a key of hybrid.toml or server.properties
                          (e.g. HYBRID_SERVER_PORT, HYBRID_MOTD)";

fn main() -> ExitCode {
    // What a previous program of this process handed over across `exec`.
    #[cfg(unix)]
    // SAFETY: the first thing `main` does: no other thread runs, and nothing owns an inherited
    // descriptor yet. `run` drops it before the first thread starts.
    let Some(inheritance) = (unsafe { hybrid_platform::process::inherit::Inheritance::new() })
    else {
        return ExitCode::FAILURE;
    };
    // The sleeping listener of `performance.sleep` touches nothing else.
    #[cfg(unix)]
    let inheritance = match sleep::sleeping(inheritance) {
        Ok(code) => return code,
        Err(inheritance) => inheritance,
    };
    let mut args = std::env::args().skip(1);
    let command = args.next();
    match command.as_deref() {
        #[cfg(unix)]
        None | Some("run") => run(args, inheritance),
        #[cfg(not(unix))]
        None | Some("run") => run(args),
        Some("health") => health::run(args, USAGE),
        Some("convert") => convert(args),
        Some("export") => export(args),
        Some("upgrade-world") => upgrade_world(args),
        Some("backup") => backup(args),
        // For the server it updates to: whether this program can take its players over.
        Some("handover-format") => {
            println!("{}", hybrid_net::handover::FORMAT);
            ExitCode::SUCCESS
        }
        Some("version" | "--version" | "-V") => {
            println!("{}\n{}", version(), about());
            ExitCode::SUCCESS
        }
        Some("license" | "--license") => match args.next().as_deref() {
            None => {
                license::print(false);
                ExitCode::SUCCESS
            }
            Some("--third-party") => {
                license::print(true);
                ExitCode::SUCCESS
            }
            Some(other) => {
                eprintln!("Invalid option {other:?}\n\n{USAGE}");
                ExitCode::FAILURE
            }
        },
        Some("help" | "--help" | "-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("Unknown command {other:?}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

/// What the previous program of this process handed over: players, the update note (unless
/// this process has its own), the sleeping listener's sockets and the control socket. Drops
/// the inheritance: the first thread starts after this.
#[cfg(unix)]
fn take_over(
    inheritance: hybrid_platform::process::inherit::Inheritance,
    update_note: Option<String>,
) -> TakenOver {
    let taken = TakenOver {
        handed: hybrid_net::handover::Package::inherited(&inheritance),
        update_note: update_note.or_else(|| update::take_note(&inheritance)),
        woken: sleep::woken(&inheritance),
        control_inherited: control::inherited(&inheritance),
    };
    drop(inheritance);
    taken
}

/// See [`take_over`].
#[cfg(unix)]
struct TakenOver {
    handed: Option<Result<hybrid_net::handover::Package, String>>,
    update_note: Option<String>,
    woken: Option<(hybrid_server::Inherited, &'static str)>,
    control_inherited: control::Inherited,
}

/// Warns when the server runs as root.
#[cfg(unix)]
fn warn_if_root() {
    if nix::unistd::geteuid().is_root() {
        log::warn!(
            "Running as root: a flaw in the server or a plugin would get full control of the \
             machine. Start it as an unprivileged user."
        );
    }
}

/// A builder of the server in `dir` with this program's version and host.
fn new_builder(dir: &Path, host: &hybrid_server::Host, safe_mode: bool) -> ServerBuilder {
    let mut builder = ServerBuilder::new(dir);
    builder
        .version(version())
        .host(host.clone())
        .safe_mode(safe_mode);
    builder
}

/// The server folder of `run` (`--dir`) and whether `--safeMode` is given; `None` after an
/// invalid option.
fn run_dir(mut args: impl Iterator<Item = String>) -> Option<(PathBuf, bool)> {
    let mut dir = PathBuf::from(".");
    let mut safe_mode = false;
    while let Some(arg) = args.next() {
        if arg == "--safeMode" {
            safe_mode = true;
        } else if let ("--dir", Some(path)) = (arg.as_str(), args.next()) {
            dir = PathBuf::from(path);
        } else {
            eprintln!("Invalid option {arg:?}\n\n{USAGE}");
            return None;
        }
    }
    Some((dir, safe_mode))
}

fn run(
    args: impl Iterator<Item = String>,
    #[cfg(unix)] inheritance: hybrid_platform::process::inherit::Inheritance,
) -> ExitCode {
    let Some((dir, safe_mode)) = run_dir(args) else {
        return ExitCode::FAILURE;
    };
    // A waiting update (`<program>.new`) replaces the program before anything else.
    let update_note = match update::on_start() {
        update::Start::Exit(code) => return code,
        update::Start::Run(note) => note,
    };
    // The CPU build first, then the plugin runtime: with plugins, the static build gives way to
    // `hybrid-gnu`. In this order the process that logs is the one that decided.
    let baseline = cpu::dispatch(update_note.as_deref());
    let runtime = runtime::dispatch(&dir, &version(), update_note.as_deref());
    let plugins = runtime.plugins();
    let host = runtime::host();
    let program = host.program.clone();
    #[cfg(unix)]
    let TakenOver {
        handed,
        update_note,
        woken,
        control_inherited,
    } = take_over(inheritance, update_note);
    #[cfg(not(unix))]
    let (handed, update_note): (Option<Result<hybrid_net::handover::Package, String>>, _) =
        (None, update_note.or_else(update::take_note));
    logger::init();
    let config = start_logging(&dir);
    #[cfg(not(unix))]
    let _ = config;
    #[cfg(unix)]
    let control = control::start(
        control_inherited,
        control_socket(config.as_ref(), &dir).as_deref(),
    );
    #[cfg(unix)]
    let woke = woken.is_some();
    license::write_missing(&dir);
    runtime.log();
    if runtime.fails() {
        return ExitCode::FAILURE;
    }
    update::log_note(update_note);
    #[cfg(unix)]
    let mut inherited = woken.map(|(inherited, why)| {
        log::info!("Waking up from sleep: {why}");
        inherited
    });
    cpu::log(baseline);
    #[cfg(unix)]
    warn_if_root();
    let running = unclean::Running::start(&dir, handed.is_some());

    let mut handed = match handed {
        Some(Ok(package)) => Some(package),
        Some(Err(e)) => {
            log::error!("The players of the previous server process are lost: {e}");
            None
        }
        None => None,
    };
    let early_console = terminal::read_early();
    // Ctrl-C and SIGTERM are handled from the start on: during the start they stop the server
    // as soon as it can save, like Vanilla's shutdown hook.
    let signals = Signals::install();
    let server_signals = Arc::clone(&signals);
    #[cfg(unix)]
    let server_control = control.clone();
    // The tick loop runs on a thread named like Vanilla's, so log lines show "Server thread".
    let server_thread =
        hybrid_platform::thread::named("Server thread".to_owned()).spawn(move || {
            let signals = server_signals;
            let server = loop {
                let mut builder = new_builder(&dir, &host, safe_mode);
                if !plugins {
                    builder.plugins(false);
                }
                #[cfg(unix)]
                {
                    builder.sleep(true);
                    if let Some(inherited) = inherited.take() {
                        builder.inherit(inherited);
                    }
                }
                alloc::install(&mut builder);
                if let Some(package) = handed.take() {
                    builder.adopt(package);
                }
                match builder.start() {
                    Ok(mut server) => {
                        server.check_updates();
                        break server;
                    }
                    Err(e @ StartError::Eula(_)) => {
                        log::error!("{e}");
                        if signals.stop_requested() || !terminal::accept_eula(&dir) {
                            return None;
                        }
                    }
                    Err(e) => {
                        log::error!("Failed to start the server: {e}");
                        return None;
                    }
                }
            };
            let handle = server.handle();
            signals.running(&handle);
            #[cfg(unix)]
            if let Some(control) = &server_control {
                control.running(&handle, woke);
            }
            terminal::spawn_console(handle, early_console);
            Some(server.run_or_sleep())
        });
    let exit_code = match server_thread.map(std::thread::JoinHandle::join) {
        Ok(Ok(Some(Ended::KeepPlayers(code, package)))) => {
            terminal::finish();
            handover::exec(package, program.as_deref());
            Some(code)
        }
        Ok(Ok(Some(Ended::Exit(code)))) => Some(code),
        #[cfg(unix)]
        Ok(Ok(Some(Ended::Sleep(handover)))) if !signals.stop_requested() => {
            terminal::finish();
            let control = control.as_ref().map(|c| c.sleep());
            running.ended();
            log::logger().flush();
            return sleep::enter(handover, control);
        }
        Ok(Ok(Some(Ended::Sleep(_)))) => Some(0),
        Ok(Ok(None)) => None,
        Ok(Err(_)) => {
            log::error!("The server thread crashed");
            None
        }
        Err(e) => {
            log::error!("Cannot start the server thread: {e}");
            None
        }
    };
    terminal::finish();
    #[cfg(unix)]
    if let Some(control) = &control {
        control.stopped();
    }
    running.ended();
    log::logger().flush();
    if let Some(code) = exit_code {
        // 0, or `restart.exit-code` after `/hybrid restart`.
        ExitCode::from(code)
    } else {
        terminal::hold_window();
        ExitCode::FAILURE
    }
}

/// Starts what the configuration asks of the log: `log-ips=false` leaves IP addresses out,
/// `logging.file` writes `logs/latest.log`, `logging.keep-days` deletes old archives. The configuration, if it is valid.
fn start_logging(dir: &Path) -> Option<hybrid_config::Config> {
    // An invalid configuration is reported by the server start; the file stays on then.
    let config = hybrid_config::Config::peek(dir).ok();
    if config.as_ref().is_some_and(|c| !c.properties.log_ips) {
        logger::hide_ips();
    }
    if config.as_ref().is_none_or(|c| c.server.logging.file) {
        logger::start_file(
            dir,
            config.as_ref().map_or(0, |c| c.server.logging.keep_days),
        );
        // A fatal crash (also a Windows access violation or stack overflow) ends the process
        // before the writer gets its line: the crash handler appends it itself.
        hybrid_plugin_host::crash::log_fatal_to(&dir.join("logs").join("latest.log"));
    }
    config
}

/// The path of the control socket (`admin.control-socket`), if one is set.
#[cfg(unix)]
fn control_socket(config: Option<&hybrid_config::Config>, dir: &Path) -> Option<PathBuf> {
    let path = &config?.server.admin.control_socket;
    (!path.is_empty()).then(|| dir.join(path))
}

/// Ctrl-C and SIGTERM, installed before the server starts.
#[derive(Default)]
struct Signals {
    /// A stop was asked for before the server ran.
    requested: AtomicBool,
    /// The running server.
    handle: Mutex<Option<ServerHandle>>,
}

impl Signals {
    fn install() -> Arc<Signals> {
        let signals = Arc::new(Signals::default());
        let handler = Arc::clone(&signals);
        if let Err(e) = ctrlc::set_handler(move || handler.signal()) {
            log::warn!("Cannot handle Ctrl-C and SIGTERM: {e}");
        }
        signals
    }

    /// A signal: stops the running server; during the start the server stops right after it
    /// (a world half created is never left behind), and a second signal ends the process.
    fn signal(&self) {
        let handle = self.handle.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(handle) = handle.as_ref() {
            // A server going to sleep stops instead.
            self.requested.store(true, Ordering::SeqCst);
            handle.stop();
        } else if self.requested.swap(true, Ordering::SeqCst) {
            log::warn!("Stopping without saving");
            log::logger().flush();
            std::process::exit(130);
        } else {
            log::info!("Stopping once the start finished (signal again to stop at once)");
        }
    }

    fn stop_requested(&self) -> bool {
        self.requested.load(Ordering::SeqCst)
    }

    /// The server runs: signals stop it from now on, and one during the start stops it now.
    fn running(&self, server: &ServerHandle) {
        let mut handle = self.handle.lock().unwrap_or_else(PoisonError::into_inner);
        *handle = Some(server.clone());
        if self.stop_requested() {
            server.stop();
        }
    }
}

/// `Hybrid <version> (Minecraft <id>, <commit>)`, for a development build with its tag
/// after the commit (`HYBRID_DEV_BUILD`).
fn version() -> String {
    let dev = option_env!("HYBRID_DEV_BUILD")
        .map(|tag| format!(", {tag}"))
        .unwrap_or_default();
    format!(
        "Hybrid {} (Minecraft {}, {}{dev})",
        env!("CARGO_PKG_VERSION"),
        hybrid_data::version::VERSION_ID,
        env!("HYBRID_COMMIT")
    )
}

/// The author, website and licence line of `hybrid --version`.
fn about() -> String {
    format!(
        "by {}, {}, licensed under {}",
        env!("CARGO_PKG_AUTHORS"),
        env!("CARGO_PKG_HOMEPAGE"),
        env!("CARGO_PKG_LICENSE")
    )
}

/// `hybrid convert [--to <format>] [--dir <path>]`.
fn convert(mut args: impl Iterator<Item = String>) -> ExitCode {
    let mut dir = PathBuf::from(".");
    let mut to = None;
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next().as_deref()) {
            ("--dir", Some(path)) => dir = PathBuf::from(path),
            ("--to", Some("hybrid" | "vanillite")) => {
                to = Some(hybrid_storage::WorldFormat::Hybrid);
            }
            ("--to", Some("anvil")) => to = Some(hybrid_storage::WorldFormat::Anvil),
            _ => {
                eprintln!("Invalid option {arg:?}\n\n{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    logger::init();
    match hybrid_server::convert_world(&dir, to) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("Conversion failed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `hybrid upgrade-world [--dir <path>]`.
fn upgrade_world(mut args: impl Iterator<Item = String>) -> ExitCode {
    let mut dir = PathBuf::from(".");
    while let Some(arg) = args.next() {
        if let ("--dir", Some(path)) = (arg.as_str(), args.next()) {
            dir = PathBuf::from(path);
        } else {
            eprintln!("Invalid option {arg:?}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    logger::init();
    match hybrid_server::upgrade_world(&dir) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("Upgrade failed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `hybrid backup list | restore <backup> [--to <folder>] | export <backup> [--to <file>]`
/// with `[--dir <path>]`.
fn backup(mut args: impl Iterator<Item = String>) -> ExitCode {
    let action = args.next();
    let mut dir = PathBuf::from(".");
    let mut backup = None;
    let mut to = None;
    while let Some(arg) = args.next() {
        let target = match arg.as_str() {
            "--dir" => &mut dir,
            "--to" => to.insert(PathBuf::new()),
            _ if backup.is_none() && !arg.starts_with("--") => {
                backup = Some(arg);
                continue;
            }
            _ => {
                eprintln!("Invalid option {arg:?}\n\n{USAGE}");
                return ExitCode::FAILURE;
            }
        };
        let Some(value) = args.next() else {
            eprintln!("{arg} needs a path\n\n{USAGE}");
            return ExitCode::FAILURE;
        };
        *target = PathBuf::from(value);
    }
    logger::init();
    let result = match (action.as_deref(), backup.as_deref()) {
        (Some("list"), None) => hybrid_server::backup_list(&dir).map(|list| {
            if list.is_empty() {
                println!("No backups");
            }
            for b in list {
                println!(
                    "{:<40} {:>12} bytes  {}",
                    b.display(),
                    b.size,
                    b.path.display()
                );
            }
        }),
        (Some("restore"), Some(backup)) => {
            hybrid_server::backup_restore(&dir, backup, to.as_deref()).map(|stats| {
                if let Some(saved) = &stats.saved {
                    log::info!("The replaced worlds are kept as {}", saved.display());
                }
                log::info!(
                    "Restored {backup}: {} files ({} bytes)",
                    stats.files,
                    stats.bytes
                );
            })
        }
        (Some("export"), Some(backup)) => hybrid_server::backup_export(&dir, backup, to)
            .map(|(out, len)| log::info!("Exported {backup} to {} ({len} bytes)", out.display())),
        _ => {
            eprintln!("backup needs list, restore <backup> or export <backup>\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("Backup {}: {e}", action.unwrap_or_default());
            ExitCode::FAILURE
        }
    }
}

/// `hybrid export <target> [--to <format>] [--dir <path>]`.
fn export(mut args: impl Iterator<Item = String>) -> ExitCode {
    let mut dir = PathBuf::from(".");
    let mut target = None;
    let mut to = hybrid_storage::WorldFormat::Anvil;
    while let Some(arg) = args.next() {
        match (arg.as_str(), target.is_none()) {
            ("--dir", _) => {
                let Some(path) = args.next() else {
                    eprintln!("--dir needs a folder\n\n{USAGE}");
                    return ExitCode::FAILURE;
                };
                dir = PathBuf::from(path);
            }
            ("--to", _) => match args.next().as_deref() {
                Some("anvil") => to = hybrid_storage::WorldFormat::Anvil,
                Some("hybrid" | "vanillite") => to = hybrid_storage::WorldFormat::Hybrid,
                _ => {
                    eprintln!("--to needs anvil or hybrid\n\n{USAGE}");
                    return ExitCode::FAILURE;
                }
            },
            (_, true) if !arg.starts_with("--") => target = Some(PathBuf::from(arg)),
            _ => {
                eprintln!("Invalid option {arg:?}\n\n{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(target) = target else {
        eprintln!("export needs a target folder\n\n{USAGE}");
        return ExitCode::FAILURE;
    };
    logger::init();
    match hybrid_server::export_world(&dir, &target, to) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("Export failed: {e}");
            ExitCode::FAILURE
        }
    }
}
