//! Upgrading the proxy without disconnecting anyone (`proxy upgrade`, Unix only).
//!
//! The running process starts its program file again and hands the new process, as inherited
//! file descriptors, the listening socket, the console input of the servers it started on
//! demand, and one end of a socket pair. The new process starts like any other but accepts on
//! the inherited socket, then writes `ready`. From then on the old process accepts nothing,
//! leaves its standard input to the new one and drains: after `transfer-after` it moves the
//! players whose client can (1.20.5 and newer) with a transfer packet to the same address,
//! where the new process accepts them; the others stay until they leave. Over the socket pair
//! the old process announces every transfer (`expect`: the player, address and server, so the
//! new process admits the reconnect past the login throttle and puts the player back on that
//! server) and reports its players per server every second (`counts`), so the new process
//! neither stops a server they play on nor shows a wrong player count. Once its last player
//! left (and its own predecessors ended), the old process ends without stopping any server.
//!
//! Under systemd the new process reports itself as the main process (`MAINPID`, needs
//! `NotifyAccess=all`).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use hybrid_protocol::types::Uuid;

#[cfg(unix)]
use crate::{Control, Shared};

/// Environment variable naming the inherited file descriptors.
pub(crate) const ENV: &str = "HYBRID_PROXY_HANDOVER";
/// Time an announced transfer is expected.
const EXPECT_FOR: Duration = Duration::from_secs(60);
/// Announced transfers kept at most.
const MAX_EXPECTED: usize = 100_000;
/// Time the new process has to start and take over.
#[cfg(unix)]
const START_TIMEOUT: Duration = Duration::from_secs(120);
/// A player not moved after this long is sent the transfer again.
#[cfg(unix)]
const RETRY: Duration = Duration::from_secs(10);
/// Transfers per address group in one second (connection limits per address).
#[cfg(unix)]
const PER_ADDRESS: usize = 4;

/// The process serves.
const SERVING: u8 = 0;
/// A new process is starting.
const UPGRADING: u8 = 1;
/// A new process took over; this one drains.
const DRAINING: u8 = 2;

/// A player the previous process moves here.
#[derive(Debug)]
struct Expected {
    ip: IpAddr,
    server: Arc<str>,
    until: Instant,
}

/// Players of the previous processes, reported by the predecessor.
#[derive(Debug, Default)]
struct Remote {
    total: usize,
    servers: HashMap<Arc<str>, usize>,
}

/// Handover state of this process.
pub(crate) struct Handover {
    phase: AtomicU8,
    /// A copy of the listening socket for a successor.
    listener: Mutex<Option<std::net::TcpListener>>,
    /// The accept loop, stopped once a successor accepts.
    accept: Mutex<Option<tokio::task::AbortHandle>>,
    /// The proxy's runtime, for the drain.
    runtime: Mutex<Option<tokio::runtime::Handle>>,
    /// The program and arguments to start a successor with.
    program: Option<(std::path::PathBuf, Vec<std::ffi::OsString>)>,
    remote: Mutex<Remote>,
    expected: Mutex<HashMap<Uuid, Expected>>,
    /// Called once the drain ended.
    drained: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// Standard input belongs to the successor.
    console_released: Arc<AtomicBool>,
}

impl std::fmt::Debug for Handover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handover")
            .field("phase", &self.phase)
            .finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Default for Handover {
    fn default() -> Self {
        // The path at start: once the file is replaced, /proc/self/exe names the deleted one.
        let program = std::env::current_exe()
            .ok()
            .map(|p| (p, std::env::args_os().skip(1).collect()));
        Self {
            phase: AtomicU8::new(SERVING),
            listener: Mutex::new(None),
            accept: Mutex::new(None),
            runtime: Mutex::new(None),
            program,
            remote: Mutex::new(Remote::default()),
            expected: Mutex::new(HashMap::new()),
            drained: Mutex::new(None),
            console_released: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Handover {
    /// Keeps a copy of the listening socket and the accept loop for a later upgrade.
    pub(crate) fn listening(
        &self,
        copy: Option<std::net::TcpListener>,
        accept: tokio::task::AbortHandle,
        runtime: tokio::runtime::Handle,
    ) {
        *lock(&self.listener) = copy;
        *lock(&self.accept) = Some(accept);
        *lock(&self.runtime) = Some(runtime);
    }

    /// An upgrade runs or a successor took over: worlds are not changed here.
    pub(crate) fn busy(&self) -> bool {
        self.phase.load(Ordering::Relaxed) != SERVING
    }

    /// A successor took over: this process only serves its remaining players.
    pub(crate) fn draining(&self) -> bool {
        self.phase.load(Ordering::Relaxed) == DRAINING
    }

    /// Set once standard input belongs to the successor.
    pub(crate) fn console_released(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.console_released)
    }

    /// `notify` runs once when this process drained after a handover.
    pub(crate) fn on_drained(&self, notify: Box<dyn FnOnce() + Send>) {
        *lock(&self.drained) = Some(notify);
    }

    /// Whether the predecessor announced a transfer from `ip`.
    pub(crate) fn expects(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        lock(&self.expected)
            .values()
            .any(|e| e.ip == ip && e.until > now)
    }

    /// The server a player the predecessor moved here was on.
    pub(crate) fn resume(&self, id: Uuid, ip: IpAddr) -> Option<Arc<str>> {
        let mut expected = lock(&self.expected);
        let e = expected.remove(&id)?;
        (e.ip == ip && e.until > Instant::now()).then_some(e.server)
    }

    /// Players on the previous processes.
    pub(crate) fn remote_total(&self) -> usize {
        lock(&self.remote).total
    }

    /// Adds the players of the previous processes per server to `counts`.
    pub(crate) fn add_remote(&self, counts: &mut HashMap<Arc<str>, usize>) {
        for (server, n) in &lock(&self.remote).servers {
            let c = counts.entry(Arc::clone(server)).or_insert(0);
            *c = c.saturating_add(*n);
        }
    }

    /// One line from the predecessor.
    fn line(&self, line: &str) {
        let mut parts = line.split('\t');
        match parts.next() {
            Some("expect") => {
                let (Some(id), Some(ip), Some(server)) = (
                    parts.next().and_then(Uuid::parse),
                    parts.next().and_then(|ip| ip.parse().ok()),
                    parts.next(),
                ) else {
                    return;
                };
                let now = Instant::now();
                let mut expected = lock(&self.expected);
                if expected.len() >= MAX_EXPECTED {
                    expected.retain(|_, e| e.until > now);
                }
                if expected.len() < MAX_EXPECTED {
                    let until = now.checked_add(EXPECT_FOR).unwrap_or(now);
                    let server = Arc::from(server);
                    expected.insert(id, Expected { ip, server, until });
                }
            }
            Some("counts") => {
                let total = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let mut servers = HashMap::new();
                while let (Some(name), Some(n)) = (parts.next(), parts.next()) {
                    if let Ok(n) = n.parse::<usize>() {
                        servers.insert(Arc::from(name), n);
                    }
                }
                *lock(&self.remote) = Remote { total, servers };
            }
            _ => {}
        }
    }
}

/// What a predecessor handed this process.
#[derive(Debug, Default)]
pub struct Inherited {
    /// The listening socket.
    pub(crate) listener: Option<std::net::TcpListener>,
    /// The socket pair end to the predecessor.
    #[cfg(unix)]
    pub(crate) channel: Option<std::os::unix::net::UnixStream>,
    /// Console input of servers the predecessor started, by server name.
    pub(crate) inputs: Vec<(String, std::process::ChildStdin)>,
}

impl Inherited {
    /// Takes over the file descriptors named in [`ENV`], if a predecessor started this process.
    #[cfg(unix)]
    pub fn take(inheritance: &hybrid_platform::process::inherit::Inheritance) -> Self {
        use std::os::fd::RawFd;
        let mut inherited = Self::default();
        let Some(spec) = inheritance.take_var(ENV) else {
            return inherited;
        };
        for item in spec.split(';') {
            let Some((kind, value)) = item.split_once('=') else {
                continue;
            };
            let (fd, name) = value.split_once(':').unwrap_or((value, ""));
            // Close-on-exec again (`take_fd`): the servers this process starts inherit neither
            // the listening socket nor the console inputs of other servers.
            let Some(owned) = fd
                .parse::<RawFd>()
                .ok()
                .and_then(|fd| inheritance.take_fd(fd))
            else {
                continue;
            };
            match kind {
                "listen" => inherited.listener = Some(owned.into()),
                "channel" => inherited.channel = Some(owned.into()),
                "input" => {
                    if let Some(name) = unhex(name) {
                        inherited.inputs.push((name, owned.into()));
                    }
                }
                _ => {}
            }
        }
        log::info!(
            "Taking over from the previous proxy process ({} servers it started)",
            inherited.inputs.len()
        );
        inherited
    }

    /// Whether a predecessor started this process.
    #[cfg(unix)]
    pub(crate) fn has_predecessor(&self) -> bool {
        self.channel.is_some()
    }

    #[cfg(not(unix))]
    pub(crate) fn has_predecessor(&self) -> bool {
        false
    }
}

fn hex(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(text.len().saturating_mul(2));
    for b in text.bytes() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn unhex(text: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> = text
        .as_bytes()
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

/// Tells systemd (`NOTIFY_SOCKET`) about the service's state; nothing without it.
#[cfg(unix)]
pub(crate) fn notify(state: &str) {
    let Some(path) = std::env::var_os("NOTIFY_SOCKET") else {
        return;
    };
    let Ok(socket) = std::os::unix::net::UnixDatagram::unbound() else {
        return;
    };
    let sent = match path.as_encoded_bytes().strip_prefix(b"@") {
        Some(name) => send_abstract(&socket, name, state),
        None => socket.send_to(state.as_bytes(), &path).map(|_| ()),
    };
    if let Err(e) = sent {
        log::debug!("systemd notification failed: {e}");
    }
}

#[cfg(not(unix))]
pub(crate) fn notify(_state: &str) {}

/// Sends to a socket in the abstract namespace (`@name`).
#[cfg(target_os = "linux")]
fn send_abstract(
    socket: &std::os::unix::net::UnixDatagram,
    name: &[u8],
    state: &str,
) -> std::io::Result<()> {
    use std::os::linux::net::SocketAddrExt;
    let address = std::os::unix::net::SocketAddr::from_abstract_name(name)?;
    socket.send_to_addr(state.as_bytes(), &address).map(|_| ())
}

#[cfg(all(unix, not(target_os = "linux")))]
fn send_abstract(
    _socket: &std::os::unix::net::UnixDatagram,
    _name: &[u8],
    _state: &str,
) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// This process accepts now: tells the predecessor (which then drains) and systemd, and
/// listens to the predecessor's reports.
pub(crate) fn ready(shared: &Arc<crate::Shared>, inherited: &mut Inherited) {
    #[cfg(unix)]
    if let Some(channel) = inherited.channel.take() {
        use std::io::{BufRead, Write};
        let mut writer = &channel;
        if let Err(e) = writer.write_all(b"ready\n") {
            log::warn!("Cannot reach the previous proxy process: {e}");
        }
        notify(&format!("MAINPID={}\nREADY=1", std::process::id()));
        let weak = Arc::downgrade(shared);
        let spawned = hybrid_platform::thread::named("handover".to_owned()).spawn(move || {
            let reader = std::io::BufReader::new(channel);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let Some(shared) = weak.upgrade() else { return };
                shared.handover.line(&line);
                if line.starts_with("counts")
                    && let Ok(players) = shared.players.lock()
                {
                    shared.update_status(&players);
                }
            }
            if let Some(shared) = weak.upgrade() {
                *lock(&shared.handover.remote) = Remote::default();
                if let Ok(players) = shared.players.lock() {
                    shared.update_status(&players);
                }
            }
            log::info!("The previous proxy process ended");
        });
        if let Err(e) = spawned {
            log::warn!("Cannot follow the previous proxy process: {e}");
        }
        return;
    }
    let _ = (shared, inherited);
    notify("READY=1");
}

/// `proxy upgrade`: starts the program file again and hands over to it.
#[cfg(unix)]
pub(crate) fn upgrade(shared: &Arc<Shared>) -> String {
    let h = &shared.handover;
    let Some((program, args)) = h.program.clone() else {
        return "The proxy's program file is not known.".to_owned();
    };
    if h.phase
        .compare_exchange(SERVING, UPGRADING, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return "An upgrade already runs, or this process already handed over.".to_owned();
    }
    match start_successor(shared, &program, &args) {
        Ok(()) => format!(
            "Starting {} to take over; players stay connected.",
            program.display()
        ),
        Err(e) => {
            h.phase.store(SERVING, Ordering::Release);
            format!("The upgrade did not start: {e}")
        }
    }
}

#[cfg(not(unix))]
pub(crate) fn upgrade(_shared: &Arc<crate::Shared>) -> String {
    "proxy upgrade needs a Unix system.".to_owned()
}

/// Starts the successor with the inherited descriptors and waits for it on a thread.
#[cfg(unix)]
/// Lets the child `command` starts inherit `fds` (open in this process until the spawn
/// returns): they lose close-on-exec in the child only, so no other program this process
/// starts meanwhile inherits them.
fn inherit_in_child(command: &mut std::process::Command, fds: Vec<std::os::fd::RawFd>) {
    use std::os::unix::process::CommandExt as _;
    // SAFETY: the closure runs in the child between fork and exec and only calls fcntl, which
    // is async-signal-safe, on descriptors that are open in the parent (kept alive until spawn
    // returns) and so in the child.
    unsafe {
        command.pre_exec(move || {
            for fd in &fds {
                if libc::fcntl(*fd, libc::F_SETFD, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
}

fn start_successor(
    shared: &Arc<Shared>,
    program: &std::path::Path,
    args: &[std::ffi::OsString],
) -> Result<(), String> {
    use std::fmt::Write;
    use std::os::fd::AsRawFd;
    if let Some(worlds) = &shared.worlds {
        // The successor reads them at its start.
        worlds.flush();
    }
    let listener = lock(&shared.handover.listener)
        .as_ref()
        .map(std::net::TcpListener::try_clone)
        .transpose()
        .map_err(|e| format!("cannot copy the listening socket: {e}"))?
        .ok_or("the proxy has no listening socket")?;
    let (ours, theirs) = std::os::unix::net::UnixStream::pair()
        .map_err(|e| format!("cannot create the socket pair: {e}"))?;
    let inputs = shared.on_demand.inputs();
    let mut spec = format!(
        "listen={};channel={}",
        listener.as_raw_fd(),
        theirs.as_raw_fd()
    );
    let mut fds = vec![listener.as_raw_fd(), theirs.as_raw_fd()];
    for (name, fd) in &inputs {
        let _ = write!(spec, ";input={}:{}", fd.as_raw_fd(), hex(name));
        fds.push(fd.as_raw_fd());
    }
    let mut command = std::process::Command::new(program);
    command.args(args).env(ENV, spec);
    inherit_in_child(&mut command, fds);
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
    drop((listener, theirs, inputs));
    log::info!("Upgrade: started process {}", child.id());
    let weak = Arc::downgrade(shared);
    hybrid_platform::thread::named("handover".to_owned())
        .spawn(move || {
            let ready = wait_ready(&ours);
            let Some(shared) = weak.upgrade() else { return };
            match ready {
                Ok(()) => take_over(&shared, ours),
                Err(e) => {
                    log::error!("Upgrade failed, this process keeps serving: {e}");
                    let _ = child.kill();
                    let _ = child.wait();
                    shared.handover.phase.store(SERVING, Ordering::Release);
                }
            }
        })
        .map_err(|e| format!("cannot wait for the new process: {e}"))?;
    Ok(())
}

/// Waits until the successor wrote `ready`.
#[cfg(unix)]
fn wait_ready(channel: &std::os::unix::net::UnixStream) -> Result<(), String> {
    use std::io::{BufRead, Read};
    channel
        .set_read_timeout(Some(START_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let mut line = String::new();
    std::io::BufReader::new(channel)
        .take(64)
        .read_line(&mut line)
        .map_err(|e| format!("the new process did not answer: {e}"))?;
    if line.trim() == "ready" {
        Ok(())
    } else {
        Err("the new process ended before it took over (see its log)".to_owned())
    }
}

/// The successor accepts: stop accepting and reading the console, then drain.
#[cfg(unix)]
fn take_over(shared: &Arc<Shared>, channel: std::os::unix::net::UnixStream) {
    let h = &shared.handover;
    h.phase.store(DRAINING, Ordering::Release);
    if let Some(accept) = lock(&h.accept).take() {
        accept.abort();
    }
    lock(&h.listener).take();
    h.console_released.store(true, Ordering::Release);
    let bedrock = shared.bedrock.lock().ok().and_then(|mut b| b.take());
    if let Some(frontend) = bedrock {
        // Its UDP socket cannot be shared: Bedrock players reconnect to the new process.
        frontend.shutdown();
    }
    log::info!("The new proxy process took over: this one ends once its players left");
    let Some(runtime) = lock(&h.runtime).clone() else {
        return;
    };
    let shared = Arc::clone(shared);
    runtime.spawn(async move {
        let channel = channel
            .set_nonblocking(true)
            .and_then(|()| tokio::net::UnixStream::from_std(channel));
        match channel {
            Ok(channel) => drain(&shared, channel).await,
            Err(e) => log::warn!("Cannot report to the new process: {e}"),
        }
        log::info!("All players left: the old proxy process ends");
        if let Some(notify) = lock(&shared.handover.drained).take() {
            notify();
        }
    });
}

/// A player as the drain sees it.
#[cfg(unix)]
struct Leaving {
    id: Uuid,
    ip: IpAddr,
    server: Option<Arc<str>>,
    to: Option<(Arc<str>, u16)>,
    control: tokio::sync::mpsc::Sender<Control>,
}

/// Reports the players to the successor and moves them there, until none is left.
#[cfg(unix)]
async fn drain(shared: &Arc<Shared>, mut channel: tokio::net::UnixStream) {
    use std::fmt::Write;
    use tokio::io::AsyncWriteExt;
    let started = Instant::now();
    let mut sent: HashMap<Uuid, Instant> = HashMap::new();
    let mut connected = true;
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        let leaving: Vec<Leaving> = match shared.players.lock() {
            Ok(players) => players
                .iter()
                .map(|(id, p)| Leaving {
                    id: *id,
                    ip: p.address.ip(),
                    server: p.server.clone(),
                    to: p.transfer_to.clone(),
                    control: p.control.clone(),
                })
                .collect(),
            Err(_) => return,
        };
        if leaving.is_empty() && shared.handover.remote_total() == 0 {
            return;
        }
        if !connected {
            continue;
        }
        let mut out = counts_line(shared, &leaving);
        let mut moves = Vec::new();
        let settings = shared.config().handover.clone();
        if settings.transfer && started.elapsed() >= settings.transfer_after {
            let mut per_ip: HashMap<IpAddr, usize> = HashMap::new();
            let now = Instant::now();
            for p in &leaving {
                if moves.len() >= settings.transfers_per_second {
                    break;
                }
                let (Some(server), Some((host, port))) = (&p.server, &p.to) else {
                    continue;
                };
                if sent
                    .get(&p.id)
                    .is_some_and(|t| now.saturating_duration_since(*t) < RETRY)
                {
                    continue;
                }
                let n = per_ip.entry(hybrid_net::ip_key(p.ip)).or_insert(0);
                if *n >= PER_ADDRESS {
                    continue;
                }
                *n = n.saturating_add(1);
                let _ = writeln!(out, "expect\t{}\t{}\t{server}", p.id.simple(), p.ip);
                moves.push((p, Arc::clone(host), *port));
                sent.insert(p.id, now);
            }
        }
        let write = tokio::time::timeout(Duration::from_secs(5), channel.write_all(out.as_bytes()));
        if !matches!(write.await, Ok(Ok(()))) {
            log::warn!("The new proxy process is gone: the remaining players stay here");
            connected = false;
            continue;
        }
        // Announced first, so the new process expects them when they arrive.
        for (p, host, port) in moves {
            let _ = p.control.try_send(Control::Transfer(host, port));
        }
        sent.retain(|id, _| leaving.iter().any(|p| p.id == *id));
    }
}

/// `counts`: this process's players and its predecessors', per server.
#[cfg(unix)]
fn counts_line(shared: &Shared, leaving: &[Leaving]) -> String {
    use std::fmt::Write;
    let mut counts: HashMap<Arc<str>, usize> = HashMap::new();
    for server in leaving.iter().filter_map(|p| p.server.as_ref()) {
        let n = counts.entry(Arc::clone(server)).or_insert(0);
        *n = n.saturating_add(1);
    }
    shared.handover.add_remote(&mut counts);
    let total = leaving.len().saturating_add(shared.handover.remote_total());
    let mut out = format!("counts\t{total}");
    for (server, n) in counts {
        let _ = write!(out, "\t{server}\t{n}");
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports() {
        let h = Handover::default();
        let id = Uuid(7);
        let ip: IpAddr = [10, 0, 0, 1].into();
        h.line(&format!("expect\t{}\t{ip}\tworld-1", id.simple()));
        h.line("counts\t3\tlobby\t2\tworld-1\t1");
        assert!(h.expects(ip));
        assert!(!h.expects([10, 0, 0, 2].into()));
        assert_eq!(h.remote_total(), 3);
        let mut counts = HashMap::new();
        h.add_remote(&mut counts);
        assert_eq!(counts.get("lobby"), Some(&2));
        assert_eq!(h.resume(id, [10, 0, 0, 2].into()), None);
        h.line(&format!("expect\t{}\t{ip}\tworld-1", id.simple()));
        assert_eq!(h.resume(id, ip).as_deref(), Some("world-1"));
        assert_eq!(unhex(&hex("world-ä")).as_deref(), Some("world-ä"));
    }
}
