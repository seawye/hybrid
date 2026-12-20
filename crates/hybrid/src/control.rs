//! The control socket for panels and automation (`admin.control-socket`): newline-delimited JSON
//! over a Unix stream socket the server creates (mode 0660), for several clients at once.
//!
//! Requests carry an `op` and an optional `id`, which the answer repeats:
//! - `state`: `starting`, `awake`, `asleep` or `stopping`, the players, the version and the
//!   95th percentile of the tick time;
//! - `run` (`line`, `source`: `ui`, `console` or `admin`, `colors`): a command, answered with
//!   its `feedback` lines (with `colors` with `§` codes); `commands.blocked` refuses it unless
//!   the source is `admin`. A request with the source `admin` is refused unless the client
//!   process runs as root or as the server's own user (its peer credentials);
//! - `suggest` (`line`, `source`): the console's tab completion of `line`, the `start`
//!   (characters) of the range the `suggestions` replace; never waits for or wakes the server;
//! - `query` (`what`: `ops`, `whitelist`, `bans`, `difficulty`, `gamerules`);
//! - `save` (answered once everything is written), `backup` (`name`; answered with the
//!   archive's `path`), `export` (`path`: the world as one zip archive);
//! - `move_out`: sends every player to the address they joined with, then stops;
//! - `stop`; `log_tail` (`lines`, default 500).
//!
//! Events go to every client: `log` (each console line, without colours, and with them as `§`
//! codes in `colored` when it has any; with `log-ips=false` without IP addresses), `players` (`count`), `sleep`, `wake`, `stopping`.
//!
//! When the server falls asleep (`performance.sleep`), the clients get `sleep` and are
//! disconnected; the sleeping listener keeps the socket and answers `state`, `suggest` (none),
//! `stop`, `move_out` and `log_tail` itself. Any other request wakes the server, which answers it on
//! the same connection.

use std::collections::VecDeque;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::os::fd::{AsFd as _, AsRawFd as _, BorrowedFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt as _, PermissionsExt as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

use serde_json::{Value, json};
use hybrid_server::ServerHandle;

/// The listening socket's descriptor, handed over across `exec` (sleep and wake).
pub const LISTENER_FD: &str = "HYBRID_CONTROL_FD";
/// The connection whose request woke the server, and that request.
pub const WAKE_CLIENT: &str = "HYBRID_CONTROL_CLIENT";
const WAKE_REQUEST: &str = "HYBRID_CONTROL_REQUEST";

/// Console lines kept for `log_tail`.
const TAIL: usize = 1000;
/// The longest request line.
const MAX_REQUEST: usize = 64 * 1024;
/// Clients at once; a new one past it is refused.
const MAX_CLIENTS: usize = 16;
/// A client that takes no line for this long is disconnected.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a request waits for a starting server.
const START_WAIT: Duration = Duration::from_secs(600);
/// How often the player count is looked at for `players` events.
const PLAYER_POLL: Duration = Duration::from_secs(2);
/// How long accepting waits after an error other than an interruption.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn error(why: &str) -> Value {
    json!({"ok": false, "error": why})
}

/// What a process inherited of the control socket: the listener and the connection whose
/// request woke the server.
#[derive(Default)]
pub struct Inherited {
    listener: Option<OwnedFd>,
    client: Option<(OwnedFd, String)>,
}

/// Takes the inherited descriptors (and their variables) out of the environment.
pub fn inherited(inheritance: &hybrid_platform::process::inherit::Inheritance) -> Inherited {
    let fd = |name: &str| {
        inheritance
            .take_var(name)
            .and_then(|v| v.parse().ok())
            .and_then(|fd| inheritance.take_fd(fd))
    };
    let listener = fd(LISTENER_FD);
    let client = fd(WAKE_CLIENT);
    let request = inheritance.take_var(WAKE_REQUEST).unwrap_or_default();
    Inherited {
        listener,
        client: client.map(|fd| (fd, request)),
    }
}

enum Phase {
    Starting,
    Awake(ServerHandle),
    Stopping,
}

/// A line for the clients, or a request to wait until the lines before it went out.
enum Out {
    Event(Value),
    Flush(mpsc::Sender<()>),
}

/// The control socket of the running process.
pub struct Control {
    listener: UnixListener,
    phase: Mutex<Phase>,
    changed: Condvar,
    stop_requested: AtomicBool,
    clients: Mutex<Vec<Arc<Client>>>,
    tail: Mutex<VecDeque<String>>,
    out: Mutex<mpsc::Sender<Out>>,
}

struct Client {
    stream: Mutex<UnixStream>,
}

impl Client {
    fn send(&self, value: &Value) -> bool {
        let mut line = value.to_string();
        line.push('\n');
        lock(&self.stream).write_all(line.as_bytes()).is_ok()
    }
}

/// Opens the control socket at `socket` (or takes over the inherited one) and starts serving
/// it; `None` without one.
pub fn start(inherited: Inherited, socket: Option<&Path>) -> Option<Arc<Control>> {
    let listener = match inherited.listener {
        Some(fd) => UnixListener::from(fd),
        None => match bind(socket?) {
            Ok(listener) => listener,
            Err(e) => {
                log::error!("Cannot open the control socket {}: {e}", socket?.display());
                return None;
            }
        },
    };
    // The sleeping listener polls the socket nonblocking and hands it over that way; the
    // accepting thread blocks on it.
    if let Err(e) = listener.set_nonblocking(false) {
        log::error!("Cannot use the control socket: {e}");
        return None;
    }
    let (tx, rx) = mpsc::channel();
    let control = Arc::new(Control {
        listener,
        phase: Mutex::new(Phase::Starting),
        changed: Condvar::new(),
        stop_requested: AtomicBool::new(false),
        clients: Mutex::new(Vec::new()),
        tail: Mutex::new(VecDeque::new()),
        out: Mutex::new(tx),
    });
    let writer = Arc::clone(&control);
    spawn("Control writer", move || writer.write_events(&rx));
    let tap = Arc::clone(&control);
    crate::logger::set_tap(Box::new(move |line, coded| tap.log_line(line, coded)));
    if let Some((fd, request)) = inherited.client {
        let stream = UnixStream::from(fd);
        let served = Arc::clone(&control);
        spawn("Control client", move || {
            served.serve(stream, Some(request));
        });
    }
    let accepting = Arc::clone(&control);
    spawn("Control socket", move || accepting.accept());
    Some(control)
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = hybrid_platform::thread::named(name.to_owned()).spawn(f) {
        log::error!("Cannot start the thread {name}: {e}");
    }
}

/// Whether the process at the other end of `stream` may use the source `admin`: it runs as
/// root or as the user the server runs as. Unknown where the system cannot tell.
fn peer_is_admin(stream: &UnixStream) -> bool {
    peer_uid(stream).is_some_and(|uid| uid.is_root() || uid == nix::unistd::geteuid())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn peer_uid(stream: &UnixStream) -> Option<nix::unistd::Uid> {
    nix::sys::socket::getsockopt(stream, nix::sys::socket::sockopt::PeerCredentials)
        .ok()
        .map(|c| nix::unistd::Uid::from_raw(c.uid()))
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
))]
fn peer_uid(stream: &UnixStream) -> Option<nix::unistd::Uid> {
    nix::unistd::getpeereid(stream).ok().map(|(uid, _)| uid)
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
)))]
fn peer_uid(_stream: &UnixStream) -> Option<nix::unistd::Uid> {
    None
}

/// Binds the socket at `path`, replacing a stale socket file; only owner and group may use it.
fn bind(path: &Path) -> io::Result<UnixListener> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket()) {
        std::fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))?;
    Ok(listener)
}

impl Control {
    fn accept(self: Arc<Self>) {
        for stream in self.listener.incoming() {
            let stream = match stream {
                Ok(stream) => stream,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    // Out of descriptors or the like: wait instead of spinning on it.
                    std::thread::sleep(ACCEPT_RETRY);
                    continue;
                }
            };
            if lock(&self.clients).len() >= MAX_CLIENTS {
                let _ = (&stream).write_all(b"{\"ok\":false,\"error\":\"too many clients\"}\n");
                continue;
            }
            let control = Arc::clone(&self);
            spawn("Control client", move || control.serve(stream, None));
        }
    }

    /// Answers the requests of one client in order; `pending` came with a wake.
    fn serve(&self, stream: UnixStream, pending: Option<String>) {
        // Accepted from a nonblocking listener, a stream may be nonblocking (BSD, macOS).
        if stream.set_nonblocking(false).is_err() {
            return;
        }
        let admin = peer_is_admin(&stream);
        let Ok(writer) = stream.try_clone() else {
            return;
        };
        let _ = writer.set_write_timeout(Some(WRITE_TIMEOUT));
        let client = Arc::new(Client {
            stream: Mutex::new(writer),
        });
        lock(&self.clients).push(Arc::clone(&client));
        let mut reader = BufReader::new(stream);
        let mut next = pending;
        loop {
            let line = if let Some(line) = next.take() {
                line
            } else {
                let mut buffer = Vec::new();
                let limit = u64::try_from(MAX_REQUEST).unwrap_or(u64::MAX);
                match reader.by_ref().take(limit).read_until(b'\n', &mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if buffer.last() != Some(&b'\n') && buffer.len() >= MAX_REQUEST => {
                        client.send(&error("request too long"));
                        break;
                    }
                    Ok(_) => String::from_utf8_lossy(&buffer).into_owned(),
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            if !client.send(&self.answer(&line, admin)) {
                break;
            }
        }
        lock(&self.clients).retain(|c| !Arc::ptr_eq(c, &client));
    }

    /// The answer to one request line, with its `id`; `admin`: the client may use the source
    /// `admin`.
    fn answer(&self, line: &str, admin: bool) -> Value {
        let Ok(request @ Value::Object(_)) = serde_json::from_str::<Value>(line.trim()) else {
            return error("invalid request: expected a JSON object");
        };
        let mut answer = if !admin && request.get("source").and_then(Value::as_str) == Some("admin")
        {
            error("the source admin needs a client running as root or as the server's user")
        } else {
            self.handle(&request)
        };
        if let (Some(id), Value::Object(map)) = (request.get("id"), &mut answer) {
            map.insert("id".to_owned(), id.clone());
        }
        answer
    }

    fn handle(&self, request: &Value) -> Value {
        let op = request
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match op {
            "log_tail" => {
                let tail = lock(&self.tail);
                let n = tail_lines(request).min(tail.len());
                let lines: Vec<&String> = tail.iter().skip(tail.len() - n).collect();
                json!({"ok": true, "lines": lines})
            }
            "stop" => {
                self.stop();
                json!({"ok": true})
            }
            "state" => {
                let handle = match &*lock(&self.phase) {
                    Phase::Starting => {
                        return json!({"ok": true, "state": "starting", "players": 0});
                    }
                    Phase::Stopping => {
                        return json!({"ok": true, "state": "stopping", "players": 0});
                    }
                    Phase::Awake(handle) => handle.clone(),
                };
                ask(&handle, request, Duration::from_secs(30))
            }
            // Suggestions never wait for a start or wake the server.
            "suggest" => match &*lock(&self.phase) {
                Phase::Awake(handle) => {
                    let handle = handle.clone();
                    ask(&handle, request, Duration::from_secs(5))
                }
                Phase::Starting | Phase::Stopping => no_suggestions(request),
            },
            _ => {
                let Some(handle) = self.wait_awake() else {
                    return error("the server is stopping");
                };
                let timeout = match op {
                    "backup" | "export" | "save" => Duration::from_secs(3600),
                    _ => Duration::from_secs(120),
                };
                let answer = ask(&handle, request, timeout);
                if op == "move_out" && answer.get("ok") == Some(&Value::Bool(true)) {
                    self.event(json!({"event": "stopping"}));
                }
                answer
            }
        }
    }

    /// The running server, once it runs; `None` when it stops first or takes too long.
    fn wait_awake(&self) -> Option<ServerHandle> {
        let phase = lock(&self.phase);
        let (phase, _) = self
            .changed
            .wait_timeout_while(phase, START_WAIT, |p| matches!(p, Phase::Starting))
            .unwrap_or_else(PoisonError::into_inner);
        match &*phase {
            Phase::Awake(handle) => Some(handle.clone()),
            Phase::Starting | Phase::Stopping => None,
        }
    }

    fn stop(&self) {
        self.stop_requested.store(true, Ordering::SeqCst);
        if let Phase::Awake(handle) = &*lock(&self.phase) {
            handle.stop();
        }
        self.event(json!({"event": "stopping"}));
    }

    /// The server runs: requests go to it from now on. `woken`: it woke from sleep.
    pub fn running(self: &Arc<Self>, handle: &ServerHandle, woken: bool) {
        *lock(&self.phase) = Phase::Awake(handle.clone());
        self.changed.notify_all();
        if self.stop_requested.load(Ordering::SeqCst) {
            handle.stop();
        }
        if woken {
            self.event(json!({"event": "wake"}));
        }
        let control = Arc::clone(self);
        spawn("Control players", move || control.watch_players());
    }

    /// Sends `players` events while the server runs.
    fn watch_players(&self) {
        let mut last = None;
        loop {
            std::thread::sleep(PLAYER_POLL);
            let handle = match &*lock(&self.phase) {
                Phase::Awake(handle) => handle.clone(),
                Phase::Starting | Phase::Stopping => return,
            };
            let state = ask(&handle, &json!({"op": "state"}), Duration::from_secs(10));
            let Some(count) = state.get("players").and_then(Value::as_u64) else {
                continue;
            };
            if last != Some(count) {
                last = Some(count);
                self.event(json!({"event": "players", "count": count}));
            }
        }
    }

    /// The server stopped.
    pub fn stopped(&self) {
        *lock(&self.phase) = Phase::Stopping;
        self.changed.notify_all();
        self.event(json!({"event": "stopping"}));
        self.flush();
    }

    /// The server falls asleep: the clients get `sleep` and are disconnected. Returns the
    /// listener's descriptor for the sleeping listener.
    pub fn sleep(&self) -> BorrowedFd<'_> {
        *lock(&self.phase) = Phase::Stopping;
        self.changed.notify_all();
        self.event(json!({"event": "sleep"}));
        self.flush();
        for client in lock(&self.clients).drain(..) {
            let _ = lock(&client.stream).shutdown(std::net::Shutdown::Both);
        }
        self.listener.as_fd()
    }

    fn event(&self, event: Value) {
        let _ = lock(&self.out).send(Out::Event(event));
    }

    /// Waits until the events sent so far went out.
    fn flush(&self) {
        let (tx, rx) = mpsc::channel();
        if lock(&self.out).send(Out::Flush(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(10));
        }
    }

    /// A console line (from the logger: plain and, when it has colours, with them as `§` codes;
    /// with `log-ips=false` without IP addresses). Must not log.
    fn log_line(&self, line: &str, coded: Option<&str>) {
        {
            let mut tail = lock(&self.tail);
            if tail.len() >= TAIL {
                tail.pop_front();
            }
            tail.push_back(line.to_owned());
        }
        self.event(match coded {
            Some(coded) => json!({"event": "log", "line": line, "colored": coded}),
            None => json!({"event": "log", "line": line}),
        });
    }

    /// The writer thread: events to every client; a client that cannot take one is dropped.
    fn write_events(&self, rx: &mpsc::Receiver<Out>) {
        for out in rx {
            match out {
                Out::Event(event) => {
                    let clients = lock(&self.clients).clone();
                    for client in clients {
                        if !client.send(&event) {
                            let _ = lock(&client.stream).shutdown(std::net::Shutdown::Both);
                            lock(&self.clients).retain(|c| !Arc::ptr_eq(c, &client));
                        }
                    }
                }
                Out::Flush(done) => {
                    let _ = done.send(());
                }
            }
        }
    }
}

/// Asks the server and waits for its answer.
fn ask(handle: &ServerHandle, request: &Value, timeout: Duration) -> Value {
    let (tx, rx) = mpsc::channel();
    handle.control(
        request,
        Box::new(move |answer| {
            let _ = tx.send(answer);
        }),
    );
    match rx.recv_timeout(timeout) {
        Ok(answer) => answer,
        Err(mpsc::RecvTimeoutError::Timeout) => error("no answer in time"),
        Err(mpsc::RecvTimeoutError::Disconnected) => error("the server stopped before it answered"),
    }
}

/// `lines` of a `log_tail` request: 500 by default, at most [`TAIL`].
fn tail_lines(request: &Value) -> usize {
    request
        .get("lines")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(500)
        .min(TAIL)
}

/// The server folder of this process (`--dir`, else the current folder).
fn server_dir() -> PathBuf {
    let mut args = std::env::args().skip_while(|a| a != "--dir");
    args.nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// The control socket in the sleeping listener ([`crate::sleep`]).
pub struct Asleep {
    listener: UnixListener,
    clients: Vec<AsleepClient>,
}

struct AsleepClient {
    stream: UnixStream,
    input: Vec<u8>,
}

/// What a request to the sleeping listener asks for.
pub enum AsleepWake {
    /// Stop the process (`stop`, `move_out`).
    Stop,
    /// Wake the server, which answers `request` on `client`.
    Server { client: UnixStream, request: String },
}

impl Asleep {
    /// The inherited control socket of a sleeping process.
    pub fn adopt(
        inheritance: &hybrid_platform::process::inherit::Inheritance,
    ) -> Option<Asleep> {
        let fd = inheritance.take_var(LISTENER_FD)?.parse().ok()?;
        let listener = UnixListener::from(inheritance.take_fd(fd)?);
        listener.set_nonblocking(true).ok()?;
        Some(Asleep {
            listener,
            clients: Vec::new(),
        })
    }

    /// The descriptors to poll: the listener first, then the clients.
    pub fn poll_fds(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        std::iter::once(self.listener.as_fd()).chain(self.clients.iter().map(|c| c.stream.as_fd()))
    }

    /// Handles the descriptors of [`Self::poll_fds`] that are ready (`ready[i]` for the i-th).
    pub fn on_ready(&mut self, ready: &[bool]) -> Option<AsleepWake> {
        for index in (0..self.clients.len()).rev() {
            if !ready.get(index + 1).copied().unwrap_or(false) {
                continue;
            }
            let mut buffer = [0u8; 4096];
            let read = self.clients[index].stream.read(&mut buffer);
            let client = &mut self.clients[index];
            match read {
                Ok(0) | Err(_) => {
                    self.clients.swap_remove(index);
                    continue;
                }
                Ok(n) => client.input.extend_from_slice(&buffer[..n]),
            }
            while let Some(end) = client.input.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = client.input.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line).trim().to_owned();
                if line.is_empty() {
                    continue;
                }
                if let Some(wake) = asleep_answer(client, &line) {
                    return match wake {
                        AsleepWake::Stop => Some(AsleepWake::Stop),
                        AsleepWake::Server { request, .. } => {
                            let client = self.clients.swap_remove(index);
                            Some(AsleepWake::Server {
                                client: client.stream,
                                request,
                            })
                        }
                    };
                }
            }
            if self.clients[index].input.len() > MAX_REQUEST {
                self.clients.swap_remove(index);
            }
        }
        if ready.first().copied().unwrap_or(false) {
            while let Ok((stream, _)) = self.listener.accept() {
                if self.clients.len() >= MAX_CLIENTS || stream.set_nonblocking(false).is_err() {
                    continue;
                }
                let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
                self.clients.push(AsleepClient {
                    stream,
                    input: Vec::new(),
                });
            }
        }
        None
    }

    /// Hands the listener (and the client whose request wakes the server) to the woken server
    /// across `exec`: the descriptors (to make inheritable) and the variables to set.
    pub fn hand_over(
        self,
        client: Option<(UnixStream, String)>,
    ) -> (Vec<OwnedFd>, Vec<(&'static str, String)>) {
        let listener = OwnedFd::from(self.listener);
        let mut vars = vec![(LISTENER_FD, listener.as_raw_fd().to_string())];
        let mut fds = vec![listener];
        if let Some((client, request)) = client {
            let fd = OwnedFd::from(client);
            vars.push((WAKE_CLIENT, fd.as_raw_fd().to_string()));
            vars.push((WAKE_REQUEST, request));
            fds.push(fd);
        }
        (fds, vars)
    }
}

/// Answers a request the sleeping listener can answer itself; else what it wakes for.
fn asleep_answer(client: &mut AsleepClient, line: &str) -> Option<AsleepWake> {
    let Ok(request @ Value::Object(_)) = serde_json::from_str::<Value>(line) else {
        let answer = error("invalid request: expected a JSON object");
        send(&mut client.stream, &request_answer(&Value::Null, answer));
        return None;
    };
    let op = request
        .get("op")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let answer = match op {
        "state" => json!({"ok": true, "state": "asleep", "players": 0}),
        "suggest" => no_suggestions(&request),
        "log_tail" => json!({"ok": true, "lines": file_tail(&server_dir(), tail_lines(&request))}),
        "stop" | "move_out" => {
            send(
                &mut client.stream,
                &request_answer(&request, json!({"ok": true})),
            );
            return Some(AsleepWake::Stop);
        }
        _ => {
            return Some(AsleepWake::Server {
                client: client.stream.try_clone().ok()?,
                request: line.to_owned(),
            });
        }
    };
    send(&mut client.stream, &request_answer(&request, answer));
    None
}

/// The answer to `suggest` while the server cannot give one (starting, asleep, stopping).
fn no_suggestions(request: &Value) -> Value {
    let line = request
        .get("line")
        .and_then(Value::as_str)
        .unwrap_or_default();
    json!({"ok": true, "start": line.chars().count(), "suggestions": []})
}

fn request_answer(request: &Value, mut answer: Value) -> Value {
    if let (Some(id), Value::Object(map)) = (request.get("id"), &mut answer) {
        map.insert("id".to_owned(), id.clone());
    }
    answer
}

fn send(stream: &mut UnixStream, value: &Value) {
    let mut line = value.to_string();
    line.push('\n');
    let _ = stream.write_all(line.as_bytes());
}

/// The last `n` lines of `logs/latest.log`.
fn file_tail(dir: &Path, n: usize) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("logs").join("latest.log")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..]
        .iter()
        .map(|l| (*l).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn a_client_of_the_same_user_may_be_admin() {
        let (ours, _theirs) = UnixStream::pair().unwrap();
        assert!(peer_is_admin(&ours));
    }

    #[test]
    fn the_sleeping_listener_answers_or_wakes() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let mut client = AsleepClient {
            stream: ours,
            input: Vec::new(),
        };
        assert!(asleep_answer(&mut client, r#"{"id":7,"op":"state"}"#).is_none());
        let mut line = String::new();
        BufReader::new(&mut theirs).read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(answer["state"], "asleep");
        assert_eq!(answer["id"], 7);
        // Tab completion does not wake the server.
        assert!(asleep_answer(&mut client, r#"{"op":"suggest","line":"time s"}"#).is_none());
        line.clear();
        BufReader::new(&mut theirs).read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(answer["start"], 6);
        assert_eq!(answer["suggestions"], json!([]));
        assert!(matches!(
            asleep_answer(&mut client, r#"{"op":"run","line":"time set day"}"#),
            Some(AsleepWake::Server { request, .. }) if request.contains("time set day")
        ));
        assert!(matches!(
            asleep_answer(&mut client, r#"{"op":"stop"}"#),
            Some(AsleepWake::Stop)
        ));
    }

    #[test]
    fn an_inherited_nonblocking_listener_blocks_again() {
        let dir = std::env::temp_dir().join(format!("hybrid-control-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("control.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let inherited = Inherited {
            listener: Some(listener.into()),
            client: None,
        };
        let control = start(inherited, None).unwrap();
        let flags = nix::fcntl::fcntl(control.listener.as_fd(), nix::fcntl::FcntlArg::F_GETFL);
        let flags = nix::fcntl::OFlag::from_bits_truncate(flags.unwrap());
        assert!(!flags.contains(nix::fcntl::OFlag::O_NONBLOCK));
        let mut client = UnixStream::connect(&path).unwrap();
        client.write_all(b"{\"op\":\"state\"}\n").unwrap();
        let mut lines = BufReader::new(client).lines();
        let answer = lines.find(|l| l.as_ref().is_ok_and(|l| !l.contains("\"event\"")));
        assert!(answer.unwrap().unwrap().contains("starting"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tail_lengths() {
        assert_eq!(tail_lines(&json!({"op": "log_tail"})), 500);
        assert_eq!(tail_lines(&json!({"lines": 5})), 5);
        assert_eq!(tail_lines(&json!({"lines": 1_000_000})), TAIL);
    }
}
