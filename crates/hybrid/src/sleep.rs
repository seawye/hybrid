//! Sleep mode (`performance.sleep`): a paused empty server stops like `/stop`, and this process
//! replaces itself (`exec`, same process ID) with a small listener on the server's listening
//! socket. It answers the server list from the status of the moment the server fell asleep
//! (0 players) and, when a client logs in or a console line is typed, replaces itself with the
//! server again: the server takes over the socket and the connection, whose handshake is still
//! unread, so the client's login only waits for the start.

use std::ffi::OsString;
use std::io::{self, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsFd as _, AsRawFd as _, BorrowedFd, RawFd};
use std::os::unix::process::CommandExt as _;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nix::poll::{PollFd, PollFlags};
use hybrid_platform::process::inherit::{Inheritance, pass_on};
use hybrid_server::{Inherited, SleepHandover};

/// The listening socket's descriptor: set for the sleeping listener.
const SLEEP: &str = "HYBRID_SLEEP";
/// The status JSON the sleeping listener answers; unset with `enable-status=false`.
const SLEEP_STATUS: &str = "HYBRID_SLEEP_STATUS";
/// The server's protocol number, then those of the accepted older versions, comma-separated.
const SLEEP_PROTOCOLS: &str = "HYBRID_SLEEP_PROTOCOLS";
/// `<listener>[,<connection>|,schedule]`: set for the server that a login, the console or a
/// scheduled task woke.
pub const WAKE: &str = "HYBRID_WAKE";
/// The Unix second the sleeping listener wakes the server at (a scheduled task with `wake`).
const SLEEP_WAKE_AT: &str = "HYBRID_SLEEP_WAKE_AT";
/// The marker of a wake for a scheduled task in [`WAKE`].
const BY_SCHEDULE: &str = "schedule";

/// Connections the listener serves at once; a new one past it closes the oldest.
const MAX_CONNECTIONS: usize = 64;
/// Time a connection may take for its status exchange.
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(10);
/// Delay before a connection whose handshake is not complete yet is looked at again (the
/// handshake is only peeked at, so the socket stays readable meanwhile).
const PARTIAL_RETRY: Duration = Duration::from_millis(20);
/// The largest handshake packet looked at (proxy forwarding makes it long).
const MAX_HANDSHAKE: usize = 32 * 1024;

/// Replaces this process with the sleeping listener, which also keeps the control socket
/// `control` ([`crate::control`]). Returns only if that failed.
pub fn enter(handover: SleepHandover, control: Option<BorrowedFd<'_>>) -> ExitCode {
    let listener = handover.listener;
    let mut command = this_program();
    if let Some(fd) = control {
        command.env(crate::control::LISTENER_FD, fd.as_raw_fd().to_string());
    }
    command.env(SLEEP, listener.as_raw_fd().to_string()).env(
        SLEEP_PROTOCOLS,
        std::iter::once(handover.protocol)
            .chain(handover.protocols)
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(","),
    );
    match handover.status {
        Some(status) => command.env(SLEEP_STATUS, status),
        None => command.env_remove(SLEEP_STATUS),
    };
    match handover.wake_at {
        Some(at) => command.env(SLEEP_WAKE_AT, at.to_string()),
        None => command.env_remove(SLEEP_WAKE_AT),
    };
    let err = match pass_on(&listener).and_then(|()| control.map_or(Ok(()), pass_on)) {
        Ok(()) => command.exec(),
        Err(e) => e,
    };
    log::error!("Cannot go to sleep, stopping instead: {err}");
    log::logger().flush();
    ExitCode::FAILURE
}

/// In the sleeping listener: sleeps until a login or console input, then starts the server
/// again in this process. `Ok` with the exit code when it stopped (a signal) or failed; the
/// inheritance back in a process that is not asleep.
pub fn sleeping(inheritance: Inheritance) -> Result<ExitCode, Inheritance> {
    let Some(listener) = inheritance
        .take_var(SLEEP)
        .and_then(|fd| fd.parse().ok())
        .and_then(|fd| inheritance.take_fd(fd))
    else {
        return Err(inheritance);
    };
    let listener = TcpListener::from(listener);
    let status = inheritance.take_var(SLEEP_STATUS);
    let protocols: Vec<i32> = inheritance
        .take_var(SLEEP_PROTOCOLS)
        .unwrap_or_default()
        .split(',')
        .filter_map(|p| p.parse().ok())
        .collect();
    let wake_at = inheritance
        .take_var(SLEEP_WAKE_AT)
        .and_then(|at| at.parse::<u64>().ok())
        .map(|at| std::time::UNIX_EPOCH + Duration::from_secs(at));
    let control = crate::control::Asleep::adopt(&inheritance);
    // Before the signal handler's thread starts.
    drop(inheritance);
    let mut sleeper = Sleeper {
        listener,
        status,
        protocols,
        connections: Vec::new(),
        console: watch_console(),
        scratch: vec![0; MAX_HANDSHAKE],
        wake_at,
        control,
    };
    if let Err(e) = sleeper.listener.set_nonblocking(true) {
        eprintln!("Sleep mode failed: {e}");
        return Ok(ExitCode::FAILURE);
    }
    install_signals();
    let wake = sleeper.run();
    let by_schedule = matches!(wake, Wake::Schedule);
    let mut control_client = None;
    let connection = match wake {
        Wake::Stop => return Ok(ExitCode::SUCCESS),
        Wake::Login(connection) => Some(connection),
        Wake::Control(client, request) => {
            control_client = Some((client, request));
            None
        }
        Wake::Console | Wake::Schedule => None,
    };
    let (control_fds, control_vars) = sleeper
        .control
        .take()
        .map(|c| c.hand_over(control_client))
        .unwrap_or_default();
    let listener = &sleeper.listener;
    let fd = listener.as_raw_fd();
    let value = match &connection {
        Some(connection) => format!("{fd},{}", connection.as_raw_fd()),
        None if by_schedule => format!("{fd},{BY_SCHEDULE}"),
        None => fd.to_string(),
    };
    let inherit = pass_on(listener)
        .and_then(|()| connection.as_ref().map_or(Ok(()), pass_on))
        .and_then(|()| control_fds.iter().try_for_each(pass_on));
    let err = match inherit {
        Ok(()) => this_program().env(WAKE, value).envs(control_vars).exec(),
        Err(e) => e,
    };
    eprintln!("Cannot wake the server: {err}");
    Ok(ExitCode::FAILURE)
}

/// In a server that a login or the console woke: the listening socket and the connection to
/// take over, and why it woke (for the log).
pub fn woken(inheritance: &Inheritance) -> Option<(Inherited, &'static str)> {
    let value = inheritance.take_var(WAKE)?;
    let mut fds = value.split(',').map(str::parse::<RawFd>);
    let listener = inheritance.take_fd(fds.next()?.ok()?)?;
    let connection = fds
        .next()
        .and_then(Result::ok)
        .and_then(|fd| inheritance.take_fd(fd));
    let inherited = Inherited {
        listener: TcpListener::from(listener),
        connection: connection.map(TcpStream::from),
    };
    let why = if inherited.connection.is_some() {
        "a player logs in"
    } else if value.ends_with(BY_SCHEDULE) {
        "a scheduled task"
    } else if std::env::var_os(crate::control::WAKE_CLIENT).is_some() {
        "a request of the control socket"
    } else {
        "console input"
    };
    Some((inherited, why))
}

/// This program with this process's arguments.
fn this_program() -> std::process::Command {
    let mut arguments = std::env::args_os();
    let name = arguments
        .next()
        .unwrap_or_else(|| OsString::from("hybrid"));
    let exe = std::env::current_exe().unwrap_or_else(|_| name.clone().into());
    let mut command = std::process::Command::new(exe);
    command.arg0(name).args(arguments);
    command
}

/// A stop signal arrived while asleep.
static STOP: AtomicBool = AtomicBool::new(false);

/// SIGINT and SIGTERM end the sleeping process (everything is saved): the listener's loop sees
/// them within its poll timeout (at most a second).
fn install_signals() {
    if let Err(e) = ctrlc::set_handler(|| STOP.store(true, Ordering::SeqCst)) {
        eprintln!("Sleep mode: cannot handle stop signals: {e}");
    }
}

/// Console input wakes the server when stdin is a terminal, a pipe or a socket (Docker,
/// Pterodactyl, systemd sockets); a file or /dev/null never would.
fn watch_console() -> bool {
    use std::io::IsTerminal as _;
    let stdin = io::stdin();
    stdin.is_terminal()
        || nix::sys::stat::fstat(&stdin)
            .is_ok_and(|stat| matches!(stat.st_mode & libc::S_IFMT, libc::S_IFIFO | libc::S_IFSOCK))
}

/// Why the listener ends.
enum Wake {
    /// A client logs in (or is transferred) on this connection; nothing of it was read.
    Login(TcpStream),
    /// A console line waits.
    Console,
    /// A scheduled task with `wake` is due.
    Schedule,
    /// A request on the control socket needs the server: it answers it on this connection.
    Control(std::os::unix::net::UnixStream, String),
    /// SIGINT or SIGTERM.
    Stop,
}

struct Sleeper {
    listener: TcpListener,
    status: Option<String>,
    /// The server's protocol number first, then the accepted older ones.
    protocols: Vec<i32>,
    connections: Vec<Connection>,
    console: bool,
    scratch: Vec<u8>,
    /// When a scheduled task wakes the server.
    wake_at: Option<std::time::SystemTime>,
    /// The control socket (`admin.control-socket`).
    control: Option<crate::control::Asleep>,
}

struct Connection {
    stream: TcpStream,
    deadline: Instant,
    /// Not before this time is a handshake that was incomplete peeked at again.
    retry: Option<Instant>,
    /// The handshake was read; the client's protocol for the status answer.
    protocol: Option<i32>,
    /// Bytes read after the handshake.
    input: Vec<u8>,
    /// Bytes to send.
    output: Vec<u8>,
    /// The status was answered: a second request is invalid, only the ping may follow.
    answered: bool,
    /// Close once `output` is sent (after the pong).
    done: bool,
}

/// What a connection does next.
enum Step {
    Keep,
    Close,
    Login,
}

impl Sleeper {
    fn run(&mut self) -> Wake {
        loop {
            if STOP.load(Ordering::SeqCst) {
                return Wake::Stop;
            }
            if self
                .wake_at
                .is_some_and(|at| std::time::SystemTime::now() >= at)
            {
                return Wake::Schedule;
            }
            let now = Instant::now();
            self.connections.retain(|c| c.deadline > now);
            let stdin = io::stdin();
            let mut fds = vec![PollFd::new(self.listener.as_fd(), PollFlags::POLLIN)];
            if self.console {
                fds.push(PollFd::new(stdin.as_fd(), PollFlags::POLLIN));
            }
            let first_control = fds.len();
            if let Some(control) = &self.control {
                fds.extend(
                    control
                        .poll_fds()
                        .map(|fd| PollFd::new(fd, PollFlags::POLLIN)),
                );
            }
            let first_connection = fds.len();
            // The next time a connection must be looked at without an event.
            let mut next = now + Duration::from_secs(1);
            for c in &self.connections {
                next = next.min(c.deadline);
                let events = match c.retry {
                    Some(at) if at > now => {
                        next = next.min(at);
                        PollFlags::empty()
                    }
                    _ if !c.output.is_empty() => PollFlags::POLLOUT,
                    _ => PollFlags::POLLIN,
                };
                fds.push(PollFd::new(c.stream.as_fd(), events));
            }
            let timeout = next
                .saturating_duration_since(now)
                .as_millis()
                .clamp(1, 1000);
            let timeout = u16::try_from(timeout).unwrap_or(1000);
            if nix::poll::poll(&mut fds, timeout).is_err() {
                // EINTR (a signal): the loop checks for a stop.
                continue;
            }
            let revents: Vec<PollFlags> = fds
                .iter()
                .map(|fd| fd.revents().unwrap_or(PollFlags::empty()))
                .collect();
            drop(fds);
            if self.console {
                let events = revents[1];
                if events.contains(PollFlags::POLLIN) {
                    return Wake::Console;
                }
                if events.intersects(PollFlags::POLLHUP | PollFlags::POLLERR | PollFlags::POLLNVAL)
                {
                    // stdin ended: nothing will come from it.
                    self.console = false;
                }
            }
            if let Some(control) = &mut self.control {
                let ready: Vec<bool> = revents[first_control..first_connection]
                    .iter()
                    .map(|events| !events.is_empty())
                    .collect();
                match control.on_ready(&ready) {
                    Some(crate::control::AsleepWake::Stop) => return Wake::Stop,
                    Some(crate::control::AsleepWake::Server { client, request }) => {
                        return Wake::Control(client, request);
                    }
                    None => {}
                }
            }
            // Back to front, so removing a connection keeps the indices of those before it.
            let now = Instant::now();
            for index in (0..self.connections.len()).rev() {
                let events = revents[first_connection + index];
                let retry_due = self.connections[index].retry.is_some_and(|at| at <= now);
                if events.is_empty() && !retry_due {
                    continue;
                }
                match self.step(index) {
                    Step::Keep => {}
                    Step::Close => {
                        self.connections.swap_remove(index);
                    }
                    Step::Login => {
                        return Wake::Login(self.connections.swap_remove(index).stream);
                    }
                }
            }
            if revents[0].contains(PollFlags::POLLIN) {
                self.accept();
            }
        }
    }

    fn accept(&mut self) {
        while let Ok((stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            let _ = stream.set_nodelay(true);
            if self.connections.len() >= MAX_CONNECTIONS {
                // Make room: the oldest connection had the most time.
                if let Some(oldest) = self
                    .connections
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, c)| c.deadline)
                    .map(|(i, _)| i)
                {
                    self.connections.swap_remove(oldest);
                }
            }
            self.connections.push(Connection {
                stream,
                deadline: Instant::now() + CONNECTION_TIMEOUT,
                retry: None,
                protocol: None,
                input: Vec::new(),
                output: Vec::new(),
                answered: false,
                done: false,
            });
        }
    }

    fn step(&mut self, index: usize) -> Step {
        let Sleeper {
            connections,
            scratch,
            status,
            protocols,
            ..
        } = self;
        let c = &mut connections[index];
        c.retry = None;
        if !c.output.is_empty() {
            match c.stream.write(&c.output) {
                Ok(n) => {
                    c.output.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Step::Keep,
                Err(_) => return Step::Close,
            }
            return if c.output.is_empty() && c.done {
                Step::Close
            } else {
                Step::Keep
            };
        }
        let Some(protocol) = c.protocol else {
            return c.handshake(scratch, status.is_some());
        };
        match c.stream.read(scratch) {
            Ok(0) => return Step::Close,
            Ok(n) => c.input.extend_from_slice(&scratch[..n]),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Step::Keep,
            Err(_) => return Step::Close,
        }
        let Some(status) = status.as_deref() else {
            return Step::Close;
        };
        c.status_packets(status, protocol, protocols)
    }
}

impl Connection {
    /// Peeks at the handshake: a login leaves the connection unread for the server, a status
    /// request consumes it.
    fn handshake(&mut self, scratch: &mut [u8], status: bool) -> Step {
        let peeked = match self.stream.peek(scratch) {
            Ok(peeked) => peeked,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Step::Keep,
            Err(_) => return Step::Close,
        };
        if peeked == 0 {
            return Step::Close;
        }
        match parse_handshake(&scratch[..peeked]) {
            Parsed::Incomplete if peeked < scratch.len() => {
                self.retry = Some(Instant::now() + PARTIAL_RETRY);
                Step::Keep
            }
            Parsed::Incomplete | Parsed::Invalid => Step::Close,
            Parsed::Handshake {
                length,
                protocol,
                intent,
            } => match intent {
                1 if status => {
                    // Consumes exactly the handshake; what follows stays in the socket.
                    if self.stream.read_exact(&mut scratch[..length]).is_err() {
                        return Step::Close;
                    }
                    self.protocol = Some(protocol);
                    Step::Keep
                }
                2 | 3 => Step::Login,
                _ => Step::Close,
            },
        }
    }

    /// Answers the status requests and the ping in `input`.
    fn status_packets(&mut self, json: &str, protocol: i32, protocols: &[i32]) -> Step {
        loop {
            let Some((length, header)) = varint(&self.input) else {
                return if self.input.len() > 5 {
                    Step::Close
                } else {
                    Step::Keep
                };
            };
            let Ok(length) = usize::try_from(length) else {
                return Step::Close;
            };
            if length > 64 {
                return Step::Close;
            }
            if self.input.len() < header + length {
                return Step::Keep;
            }
            let packet: Vec<u8> = self.input.drain(..header + length).skip(header).collect();
            match packet.as_slice() {
                // Status request: once.
                [0x00] if !self.answered => {
                    let current = protocols.first().copied().unwrap_or(0);
                    let answer = if protocol != current && protocols[1..].contains(&protocol) {
                        // Clients of an accepted older version see the server as compatible.
                        json.replacen(
                            &format!("\"protocol\":{current}"),
                            &format!("\"protocol\":{protocol}"),
                            1,
                        )
                    } else {
                        json.to_owned()
                    };
                    let mut body = vec![0x00];
                    put_varint(&mut body, answer.len());
                    body.extend_from_slice(answer.as_bytes());
                    put_varint(&mut self.output, body.len());
                    self.output.extend_from_slice(&body);
                    self.answered = true;
                }
                // Ping: the pong ends the exchange.
                [0x01, time @ ..] if time.len() == 8 => {
                    self.output.push(9);
                    self.output.extend_from_slice(&packet);
                    self.done = true;
                    self.input.clear();
                    return Step::Keep;
                }
                _ => return Step::Close,
            }
            if self.input.is_empty() {
                return Step::Keep;
            }
        }
    }
}

/// A peeked handshake.
#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Incomplete,
    Invalid,
    /// `length`: the bytes of the whole packet with its length prefix.
    Handshake {
        length: usize,
        protocol: i32,
        intent: i32,
    },
}

/// Reads the handshake packet (`ClientIntentionPacket`): protocol, address, port, intent.
fn parse_handshake(data: &[u8]) -> Parsed {
    let Some((length, header)) = varint(data) else {
        // Garbage has no valid length.
        return if data.len() >= 5 {
            Parsed::Invalid
        } else {
            Parsed::Incomplete
        };
    };
    let Ok(length) = usize::try_from(length) else {
        return Parsed::Invalid;
    };
    // The packet id comes first; a legacy ping (0xFE 0x01 0xFA) fails here.
    if length == 0 || length > MAX_HANDSHAKE - header || data.get(header).is_some_and(|&id| id != 0)
    {
        return Parsed::Invalid;
    }
    let Some(body) = data.get(header..header + length) else {
        return Parsed::Incomplete;
    };
    let mut rest = body;
    let mut next = || {
        let (value, used) = varint(rest)?;
        rest = &rest[used..];
        Some(value)
    };
    let (Some(0), Some(protocol), Some(address)) = (next(), next(), next()) else {
        return Parsed::Invalid;
    };
    let Some(skip) = usize::try_from(address).ok().and_then(|a| a.checked_add(2)) else {
        return Parsed::Invalid;
    };
    let Some(after) = rest.get(skip..) else {
        return Parsed::Invalid;
    };
    match varint(after) {
        Some((intent, _)) => Parsed::Handshake {
            length: header + length,
            protocol,
            intent,
        },
        None => Parsed::Invalid,
    }
}

/// A `VarInt` and the bytes it takes; `None` if incomplete or longer than 5 bytes.
fn varint(data: &[u8]) -> Option<(i32, usize)> {
    let mut value = 0u32;
    for (i, byte) in data.iter().take(5).enumerate() {
        value |= u32::from(byte & 0x7F) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((value.cast_signed(), i + 1));
        }
    }
    None
}

fn put_varint(out: &mut Vec<u8>, value: usize) {
    let mut value = u32::try_from(value).unwrap_or(u32::MAX);
    loop {
        let byte = u8::try_from(value & 0x7F).unwrap_or(0);
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handshake(protocol: u8, intent: u8) -> Vec<u8> {
        let mut body = vec![0x00, protocol, 9];
        body.extend_from_slice(b"localhost");
        body.extend_from_slice(&[0x63, 0xDD, intent]);
        let mut packet = Vec::new();
        put_varint(&mut packet, body.len());
        packet.extend_from_slice(&body);
        packet
    }

    #[test]
    fn reads_the_handshake_and_only_it() {
        let mut data = handshake(100, 2);
        let length = data.len();
        assert_eq!(
            parse_handshake(&data),
            Parsed::Handshake {
                length,
                protocol: 100,
                intent: 2
            }
        );
        data.extend_from_slice(&[1, 0]);
        assert!(matches!(
            parse_handshake(&data),
            Parsed::Handshake { length: l, intent: 2, .. } if l == length
        ));
        assert_eq!(parse_handshake(&data[..length - 1]), Parsed::Incomplete);
        assert_eq!(parse_handshake(&[0xFE, 0x01]), Parsed::Incomplete);
        assert_eq!(parse_handshake(&[0xFE, 0x01, 0xFA]), Parsed::Invalid);
    }

    #[test]
    fn answers_status_and_ping() {
        let (client, server) = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            (client, listener.accept().unwrap().0)
        };
        drop(client);
        let mut c = Connection {
            stream: server,
            deadline: Instant::now(),
            retry: None,
            protocol: Some(5),
            input: vec![1, 0x00, 9, 0x01, 1, 2, 3, 4, 5, 6, 7, 8],
            output: Vec::new(),
            answered: false,
            done: false,
        };
        let json = r#"{"version":{"protocol":7}}"#;
        assert!(matches!(c.status_packets(json, 5, &[7, 5]), Step::Keep));
        let expected = r#"{"version":{"protocol":5}}"#;
        assert_eq!(usize::from(c.output[0]), expected.len() + 2);
        assert_eq!(&c.output[3..3 + expected.len()], expected.as_bytes());
        assert_eq!(
            &c.output[3 + expected.len()..],
            &[9, 0x01, 1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert!(c.done);
    }
}
