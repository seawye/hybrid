//! `cargo xtask web --e2e <relay binary> [--chrome <chrome>]`: the browser end-to-end test of
//! the web runtime. A local relay (`hybrid-relay`, its browser gateway on, a self-signed
//! certificate) runs in a temporary folder; a headless Chrome/Chromium opens
//! `test/e2e.html`, which starts a server through the runtime API with its tunnel on that
//! relay and reports the tunnel address; a bot (`tools/loadbot`) then joins that address
//! through the relay's player port. The page goes on with the export/import round trip and
//! reports its steps; the test fails when a step failed, the bot never joined or the page
//! did not finish in time.

use std::fmt::Write as _;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use sha2::Digest as _;

use crate::Result;
use crate::web::{copy, find_chrome, no_content, read_post};

/// The longest the whole test may take.
const TIMEOUT: Duration = Duration::from_mins(20);
/// The longest the bot may take to join once the address is known.
const JOIN_TIMEOUT: Duration = Duration::from_mins(2);
/// The relay's domain: players join `<name>.tunnel.localhost`, never resolved (the bot connects
/// to the player port and names the address in its handshake).
const DOMAIN: &str = "tunnel.localhost";

/// What the page and the bot report.
enum Report {
    Address(String),
    Result(String),
}

pub fn run(root: &Path, out: &Path, relay: &Path, chrome: Option<&str>) -> Result<()> {
    let test = out.join("test");
    std::fs::create_dir_all(&test).map_err(|e| format!("{}: {e}", test.display()))?;
    for name in ["e2e.html", "e2e-browser.js"] {
        copy(
            &root.join("crates/hybrid-web/web/test").join(name),
            &test.join(name),
        )?;
    }
    let loadbot = build_loadbot(root)?;
    let dir = out.join("e2e");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let ports = [free_port()?, free_port()?, free_port()?];
    let mut relay = Guard(start_relay(relay, &dir, ports)?);
    let fingerprint = wait_for_relay(&dir, ports[2])?;
    let result = drive(out, &loadbot, ports, &fingerprint, chrome);
    let _ = relay.0.kill();
    let _ = relay.0.wait();
    if result.is_err() {
        let log = std::fs::read_to_string(dir.join("relay.log")).unwrap_or_default();
        eprintln!("e2e: the relay's log:\n{log}");
    }
    result
}

/// Kills its process when dropped (an early return must not leave it running).
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn build_loadbot(root: &Path) -> Result<PathBuf> {
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .current_dir(root)
        .args(["build", "--locked", "-p", "loadbot"])
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err(format!("e2e: building loadbot failed ({status})"));
    }
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    Ok(target.join("debug/loadbot"))
}

fn free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("e2e: {e}"))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("e2e: {e}"))
}

/// Starts the relay in `dir` with its player, tunnel and gateway ports.
fn start_relay(binary: &Path, dir: &Path, [players, tunnels, gateway]: [u16; 3]) -> Result<Child> {
    let config = format!(
        "domain = \"{DOMAIN}\"\npublic-port = {players}\nstate-dir = \"state\"\nlog-level = \"info\"\n\
         [listen]\nplayers = \"127.0.0.1:{players}\"\ntunnels = \"127.0.0.1:{tunnels}\"\n\
         metrics = \"\"\nadmin-socket = \"\"\ngateway = \"127.0.0.1:{gateway}\"\n"
    );
    let path = dir.join("relay.toml");
    std::fs::write(&path, config).map_err(|e| format!("{}: {e}", path.display()))?;
    let log = std::fs::File::create(dir.join("relay.log")).map_err(|e| format!("e2e: {e}"))?;
    let err = log.try_clone().map_err(|e| format!("e2e: {e}"))?;
    Command::new(binary)
        .current_dir(dir)
        .args(["run", "-c", "relay.toml"])
        .stdout(log)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("{}: {e}", binary.display()))
}

/// Waits until the relay's gateway accepts connections; returns its certificate's SHA-256.
fn wait_for_relay(dir: &Path, gateway: u16) -> Result<String> {
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", gateway)).is_err() {
        if started.elapsed() > Duration::from_secs(30) {
            let log = std::fs::read_to_string(dir.join("relay.log")).unwrap_or_default();
            return Err(format!("e2e: the relay did not start:\n{log}"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let der = Command::new("openssl")
        .args(["x509", "-outform", "DER", "-in"])
        .arg(dir.join("state/self-signed.crt"))
        .output()
        .map_err(|e| format!("openssl: {e}"))?;
    if !der.status.success() || der.stdout.is_empty() {
        return Err("e2e: cannot read the relay's certificate".into());
    }
    Ok(sha2::Sha256::digest(&der.stdout)
        .iter()
        .fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        }))
}

/// Serves the page, opens it in the browser, lets the bot join when the address comes and
/// returns the verdict of the page's result.
fn drive(
    out: &Path,
    loadbot: &Path,
    [players, tunnels, gateway]: [u16; 3],
    fingerprint: &str,
    chrome: Option<&str>,
) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("e2e: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("e2e: {e}"))?
        .port();
    let (reports, report) = mpsc::channel();
    let page_dir = out.to_owned();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (dir, reports) = (page_dir.clone(), reports.clone());
            std::thread::spawn(move || {
                let _ = answer(&dir, &stream, &reports);
            });
        }
    });
    let profile = out.join("e2e-profile");
    let _ = std::fs::remove_dir_all(&profile);
    let chrome = find_chrome(chrome)?;
    let url = format!(
        "http://127.0.0.1:{port}/test/e2e.html?gateway=wss://127.0.0.1:{gateway}/&relay={DOMAIN}:{tunnels}&fp={fingerprint}"
    );
    let browser = Command::new(&chrome)
        .args([
            "--headless",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
        ])
        .args(["--no-default-browser-check", "--disable-extensions"])
        // The test relay's certificate is self-signed.
        .arg("--ignore-certificate-errors")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{chrome}: {e}"))?;
    let _browser = Guard(browser);
    let bot: Arc<Mutex<Option<Guard>>> = Arc::default();
    let (joined_tx, joined) = mpsc::channel();
    let deadline = Instant::now() + TIMEOUT;
    let answer = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match report.recv_timeout(left) {
            Ok(Report::Address(address)) => {
                println!("e2e: tunnel address {address}: a bot joins");
                let (loadbot, bot, joined_tx) =
                    (loadbot.to_owned(), Arc::clone(&bot), joined_tx.clone());
                std::thread::spawn(move || join(&loadbot, players, &address, &bot, &joined_tx));
            }
            Ok(Report::Result(result)) => break result,
            Err(_) => {
                return Err(format!(
                    "e2e: the page did not finish within {} s",
                    TIMEOUT.as_secs()
                ));
            }
        }
    };
    if let Ok(mut bot) = bot.lock() {
        bot.take();
    }
    let _ = std::fs::remove_dir_all(&profile);
    let joined = joined
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| Err("the page never reported an address".into()));
    verdict(&answer, joined)
}

fn answer(dir: &Path, stream: &TcpStream, reports: &mpsc::Sender<Report>) -> Result<()> {
    let Some((path, body)) = read_post(dir, stream)? else {
        return Ok(());
    };
    match path.as_str() {
        "/e2e/log" => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(body.as_bytes());
            let _ = out.flush();
        }
        "/e2e/address" => {
            let _ = reports.send(Report::Address(body));
        }
        "/e2e/result" => {
            let _ = reports.send(Report::Result(body));
        }
        _ => {}
    }
    no_content(stream)
}

/// Starts one bot against the relay's player port, naming `address` in its handshake, and
/// sends to `joined` once it joined (its metrics line counts it) or failed. The bot stays on
/// (kept in `slot`); its output is read to its end.
fn join(
    loadbot: &Path,
    players: u16,
    address: &str,
    slot: &Mutex<Option<Guard>>,
    joined: &mpsc::Sender<Result<()>>,
) {
    let stdout = match spawn_bot(loadbot, players, address, slot) {
        Ok(stdout) => stdout,
        Err(e) => {
            let _ = joined.send(Err(e));
            return;
        }
    };
    let started = Instant::now();
    let mut waiting = true;
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        if !waiting {
            continue;
        }
        let count = serde_json::from_str::<serde_json::Value>(&line)
            .ok()
            .and_then(|v| v.get("joined").and_then(serde_json::Value::as_u64));
        if count.is_some_and(|n| n >= 1) {
            println!(
                "e2e: the bot joined after {:.1} s",
                started.elapsed().as_secs_f64()
            );
            let _ = joined.send(Ok(()));
            waiting = false;
        } else if started.elapsed() > JOIN_TIMEOUT {
            let _ = joined.send(Err(format!(
                "the bot did not join within {} s",
                JOIN_TIMEOUT.as_secs()
            )));
            waiting = false;
        }
    }
    if waiting {
        let _ = joined.send(Err("the bot ended before it joined".into()));
    }
}

/// Starts the bot process (kept in `slot`) and returns its output.
fn spawn_bot(
    loadbot: &Path,
    players: u16,
    address: &str,
    slot: &Mutex<Option<Guard>>,
) -> Result<std::process::ChildStdout> {
    let host = address.rsplit_once(':').map_or(address, |(host, _)| host);
    let mut child = Command::new(loadbot)
        .args([
            "--host",
            "127.0.0.1",
            "--port",
            &players.to_string(),
            "--address",
            host,
        ])
        .args([
            "--source-ips",
            "0",
            "--prefix",
            "e2e",
            "--join-rate",
            "1",
            "--movement",
            "still",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", loadbot.display()))?;
    let stdout = child.stdout.take().ok_or("loadbot: no output")?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(b"target 1\n")
            .map_err(|e| format!("loadbot: {e}"))?;
    }
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(Guard(child));
    }
    Ok(stdout)
}

/// Prints the page's steps and fails on a failed step, a page error or a bot that never joined.
fn verdict(answer: &str, joined: Result<()>) -> Result<()> {
    let value: serde_json::Value =
        serde_json::from_str(answer).map_err(|e| format!("e2e: bad result {answer}: {e}"))?;
    let mut problems = Vec::new();
    if let Some(steps) = value.get("steps").and_then(serde_json::Value::as_object) {
        for (name, step) in steps {
            let ok = step.get("ok").and_then(serde_json::Value::as_bool) == Some(true);
            let secs = step
                .get("secs")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            let error = step.get("error").and_then(|e| e.as_str()).unwrap_or("");
            println!(
                "e2e: {name}: {}",
                if ok {
                    format!("ok ({secs:.1} s)")
                } else {
                    format!("FAILED {error}")
                }
            );
            if !ok {
                problems.push(format!("{name}: {error}"));
            }
        }
    }
    if let Some(error) = value.get("error").and_then(|e| e.as_str()) {
        problems.push(format!("the page failed: {error}"));
    }
    if let Err(e) = joined {
        problems.push(e);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("e2e: {}", problems.join("; ")))
    }
}
