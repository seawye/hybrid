//! The `hybrid-proxy` binary.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(all(target_env = "musl", target_arch = "x86_64"))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// jemalloc returns freed pages after about 1 s from a background thread (as in the server).
#[cfg(all(target_env = "musl", target_arch = "x86_64"))]
#[unsafe(export_name = "_rjem_malloc_conf")]
static JEMALLOC_CONF: &u8 = &b"background_thread:true,dirty_decay_ms:1000,muzzy_decay_ms:0\0"[0];

#[cfg(all(target_env = "musl", not(target_arch = "x86_64")))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const USAGE: &str = "\
Usage: hybrid-proxy [--dir <path>]
       hybrid-proxy --version

Reads proxy.toml (written with defaults if missing) and the forwarding secret from <path>
(default: current folder). Commands on standard input: help, glist, send, alert, kick,
proxy reload, proxy upgrade (a new process takes over, nobody is disconnected), end.

Environment:
  HYBRID_LOG=<level>         error, warn, info (default), debug or trace
  HYBRID_PROXY_SECRET=<s>    forwarding secret instead of the secret file";

fn main() -> ExitCode {
    // What a previous proxy process handed this one (`proxy upgrade`).
    #[cfg(unix)]
    // SAFETY: the first thing `main` does: no other thread runs, and nothing owns an inherited
    // descriptor yet. It is dropped before the proxy starts its threads.
    let Some(inheritance) = (unsafe { hybrid_platform::process::inherit::Inheritance::new() })
    else {
        return ExitCode::FAILURE;
    };
    let mut dir = PathBuf::from(".");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if matches!(arg.as_str(), "--version" | "-V" | "version") {
            println!(
                "Hybrid proxy {}\nby {}, {}, licensed under {}",
                env!("CARGO_PKG_VERSION"),
                env!("CARGO_PKG_AUTHORS"),
                env!("CARGO_PKG_HOMEPAGE"),
                env!("CARGO_PKG_LICENSE")
            );
            return ExitCode::SUCCESS;
        }
        if let ("--dir", Some(path)) = (arg.as_str(), args.next()) {
            dir = PathBuf::from(path);
        } else {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    env_logger::Builder::from_env(env_logger::Env::new().filter_or("HYBRID_LOG", "info")).init();
    // Every client and its backend link take a file each: 1024 would end at ~500 players.
    hybrid_platform::limits::raise_open_files();
    let config = match hybrid_proxy::ProxyConfig::load(&dir) {
        Ok(c) => c,
        Err(e) => {
            log::error!("{e}");
            return ExitCode::FAILURE;
        }
    };
    #[cfg(unix)]
    let inherited = {
        let inherited = hybrid_proxy::Inherited::take(&inheritance);
        drop(inheritance);
        inherited
    };
    #[cfg(not(unix))]
    let inherited = hybrid_proxy::Inherited::default();
    let proxy = match hybrid_proxy::Proxy::start_inherited(config, inherited) {
        Ok(p) => p,
        Err(e) => {
            log::error!("cannot start: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();
    let ctrl_c = stop_tx.clone();
    if let Err(e) = ctrlc::set_handler(move || {
        let _ = ctrl_c.send(None);
    }) {
        log::warn!("cannot install the stop handler: {e}");
    }
    // After `proxy upgrade` the new process ends this one once its last player left.
    let handed_over = stop_tx.clone();
    proxy.on_handed_over(move || {
        let _ = handed_over.send(None);
    });
    // Console lines go to the main thread, which owns the proxy; after `proxy upgrade` they
    // belong to the new process.
    let released = proxy.console_released();
    let _ = hybrid_platform::thread::named("Console".to_owned()).spawn(move || {
        let stdin = std::io::stdin();
        let mut line = String::new();
        while stdin_ready(&released) {
            line.clear();
            match stdin.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if stop_tx.send(Some(line.trim_end().to_owned())).is_err() {
                break;
            }
        }
    });
    while let Ok(Some(line)) = stop_rx.recv() {
        let command = line.trim().trim_start_matches('/');
        if matches!(command, "end" | "stop" | "shutdown") {
            break;
        }
        let out = proxy.console(command);
        if !out.is_empty() {
            log::info!("{out}");
        }
    }
    log::info!("Stopping");
    proxy.shutdown();
    ExitCode::SUCCESS
}

/// Waits until standard input has data; `false` once it belongs to a new process.
#[cfg(unix)]
fn stdin_ready(released: &AtomicBool) -> bool {
    use std::os::fd::AsFd as _;
    loop {
        if released.load(Ordering::Acquire) {
            return false;
        }
        let stdin = std::io::stdin();
        let mut fds = [nix::poll::PollFd::new(
            stdin.as_fd(),
            nix::poll::PollFlags::POLLIN,
        )];
        if nix::poll::poll(&mut fds, 500_u16) != Ok(0) {
            // Data, end of input or an error: the read tells which.
            return !released.load(Ordering::Acquire);
        }
    }
}

#[cfg(not(unix))]
fn stdin_ready(released: &AtomicBool) -> bool {
    !released.load(Ordering::Acquire)
}
