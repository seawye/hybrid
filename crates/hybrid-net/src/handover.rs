//! Restarting without disconnecting anyone (`restart.keep-players`, Linux only).
//!
//! The stopping server detaches every Java player's TCP connection between two packets: the
//! reader stops, the writer writes what is queued and gives its socket back, and both cipher
//! states, the compression threshold, the bytes read but not handled yet and the player's
//! identity go into a [`Package`]. The process then saves and replaces itself with the server
//! program ([`Package::exec`]): the same process (PID, console, container), so a process
//! manager sees no exit. The listening socket and the connections stay open across the exec;
//! the package travels in a memory-only file (`memfd`) that only this process can open, so the
//! keys never touch the disk or another process. The new program takes it at its start
//! ([`Package::inherited`]), accepts on the same socket and sends each player through the
//! configuration phase again (`start_configuration`), as a proxy does on a server switch: the
//! client reloads the world and the player joins from the saved player data.
//!
//! A package that is dropped with connections in it (the new program cannot be started, the
//! new server fails to start before it takes them, or it cannot read them) tells each player
//! why in a `disconnect` packet instead of just closing the connection.

use crate::velocity::Standing;
#[cfg(target_os = "linux")]
use hybrid_protocol::codec::{Decode, DecodeLimited, Encode, Reader, write_len, write_str};
use hybrid_protocol::packets::common::ClientInfo;
#[cfg(target_os = "linux")]
use hybrid_protocol::packets::configuration::serverbound::ClientInformation;
#[cfg(target_os = "linux")]
use hybrid_protocol::sets::ServerboundConfiguration;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::GameProfile;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Environment variable with the descriptor of the package's memory file.
pub const ENV: &str = "HYBRID_HANDOVER";
/// The package format this program writes and reads; a program of another format cannot take
/// the players over (`hybrid handover-format` prints it).
pub const FORMAT: u8 = 2;
/// Start of a package; the last byte is the format version.
#[cfg(target_os = "linux")]
const MAGIC: &[u8; 5] = &[b'S', b'S', b'H', b'O', FORMAT];
/// The longest a farewell `disconnect` waits for a connection's send buffer.
const FAREWELL_TIMEOUT: Duration = Duration::from_millis(250);
/// Connections read from one package at most.
#[cfg(target_os = "linux")]
const MAX_CONNECTIONS: usize = 1 << 20;
/// Bytes of a connection's unhandled input at most (the frame limit).
#[cfg(target_os = "linux")]
const MAX_PENDING: usize = 8 << 20;
/// End of a package that has an [index](write_index) of its connections.
#[cfg(target_os = "linux")]
const INDEX: &[u8; 4] = b"SSHI";
/// Longest name of a player in the index.
#[cfg(target_os = "linux")]
const MAX_NAME: usize = 64;

/// Whether this platform can hand connections over.
pub const SUPPORTED: bool = hybrid_platform::process::HANDOVER;

/// One player's connection between two server processes.
#[derive(Debug)]
pub(crate) struct Handed {
    pub(crate) stream: hybrid_platform::net::blocking::TcpStream,
    pub(crate) profile: GameProfile,
    /// The client's address (forwarded by a proxy, if any).
    pub(crate) address: SocketAddr,
    pub(crate) protocol: i32,
    pub(crate) info: ClientInfo,
    pub(crate) brand: Option<String>,
    pub(crate) standing: Option<Standing>,
    /// The client's own protocol number, as a Hybrid proxy told it.
    pub(crate) client_version: Option<i32>,
    /// Compression threshold (negative: off).
    pub(crate) threshold: i32,
    /// Cipher states ([`hybrid_protocol::cipher::Cfb8::state`]) of reading and writing.
    pub(crate) read_cipher: Option<[u8; 32]>,
    pub(crate) write_cipher: Option<[u8; 32]>,
    /// Bytes read (decrypted) that were no complete packet yet.
    pub(crate) pending: Vec<u8>,
    /// The `host:port` the client connected to, as its handshake sent it.
    pub(crate) virtual_host: Option<String>,
}

impl Handed {
    /// The `disconnect` packet with `reason` as this connection's next bytes (compressed and
    /// encrypted like the stream); `None` for a client of another protocol version, whose
    /// packet numbers this program does not know without its adapter.
    pub(crate) fn farewell(&self, reason: &Component) -> Option<Vec<u8>> {
        if self.protocol != hybrid_protocol::PROTOCOL_VERSION {
            return None;
        }
        let mut encoder = hybrid_protocol::frame::FrameEncoder::new();
        encoder.set_compression(self.threshold);
        if let Some(state) = &self.write_cipher {
            encoder.resume_encryption(state);
        }
        let packet = hybrid_protocol::packets::play::clientbound::Disconnect {
            reason: reason.clone(),
        };
        let mut out = Vec::new();
        encoder.packet(&packet, &mut out).ok()?;
        Some(out)
    }
}

/// The sockets of the Bedrock frontend, handed over so that the Bedrock players it sent back
/// to the same address find them while the new server starts (their connection attempts
/// wait in the sockets' buffers).
#[derive(Debug)]
pub struct BedrockSockets {
    pub udp: hybrid_platform::net::blocking::UdpSocket,
    /// `NetherNet` signaling (TCP on the same port).
    pub signaling: Option<hybrid_platform::net::blocking::TcpListener>,
}

/// The listening socket and the players' connections a server hands to its successor.
#[derive(Debug, Default)]
pub struct Package {
    pub(crate) listener: Option<hybrid_platform::net::blocking::TcpListener>,
    pub(crate) connections: Vec<Handed>,
    pub(crate) bedrock: Option<BedrockSockets>,
    /// Unix milliseconds at which the old server stopped serving the players.
    pub(crate) started: u64,
    /// The players whose connection could not be read, and why.
    pub(crate) lost: Vec<String>,
}

/// What a package left unused tells its players.
pub(crate) fn failed_message() -> Component {
    Component::translatable_args("hybrid.restart.failed", vec![])
        .fallback("The server could not restart. Join again in a moment.")
}

/// What the players hear when the new program cannot take them over.
pub fn update_message() -> Component {
    Component::translatable_args("hybrid.restart.update", vec![])
        .fallback("The server is updating to a new version. Join again in a moment.")
}

impl Drop for Package {
    fn drop(&mut self) {
        if !self.connections.is_empty() {
            self.kick_all(&failed_message());
        }
    }
}

impl Package {
    /// Disconnects every player in the package with `reason` and closes the listening socket:
    /// the players cannot be handed over (they join again).
    pub fn kick(mut self, reason: &Component) {
        self.kick_all(reason);
    }

    fn kick_all(&mut self, reason: &Component) {
        use std::io::Write;
        let connections = std::mem::take(&mut self.connections);
        log::info!(
            "Disconnecting {} players of the restart: {}",
            connections.len(),
            reason.plain()
        );
        for c in connections {
            let Some(bytes) = c.farewell(reason) else {
                continue;
            };
            let mut stream = &c.stream;
            let _ = stream
                .set_nonblocking(false)
                .and_then(|()| stream.set_write_timeout(Some(FAREWELL_TIMEOUT)))
                .and_then(|()| stream.write_all(&bytes))
                .and_then(|()| stream.flush());
            let _ = c.stream.shutdown(std::net::Shutdown::Write);
        }
    }

    /// Takes the listening socket out (for [`crate::Network::start_inherited`]).
    pub fn take_listener(&mut self) -> Option<hybrid_platform::net::blocking::TcpListener> {
        self.listener.take()
    }

    /// Hands the Bedrock frontend's sockets over too.
    pub fn set_bedrock(&mut self, sockets: BedrockSockets) {
        self.bedrock = Some(sockets);
    }

    /// Takes the Bedrock frontend's sockets out (for its start).
    pub fn take_bedrock(&mut self) -> Option<BedrockSockets> {
        self.bedrock.take()
    }

    /// The players in the package.
    pub fn players(&self) -> usize {
        self.connections.len()
    }

    /// Replaces this process with `program` (with `args`), which takes the package over. Every
    /// other descriptor is closed by the exec (a plugin's server socket, files), so the new
    /// process starts clean. Returns only if the exec failed; the package is lost then.
    #[cfg(target_os = "linux")]
    pub fn exec(self, program: &std::path::Path, args: &[std::ffi::OsString]) -> std::io::Error {
        use hybrid_platform::process::AsRawFd;
        let mut keep: Vec<i32> = Vec::with_capacity(self.connections.len().saturating_add(2));
        keep.extend(self.listener.as_ref().map(AsRawFd::as_raw_fd));
        keep.extend(self.connections.iter().map(|c| c.stream.as_raw_fd()));
        if let Some(b) = &self.bedrock {
            keep.push(b.udp.as_raw_fd());
            keep.extend(b.signaling.as_ref().map(AsRawFd::as_raw_fd));
        }
        let memfd = match hybrid_platform::process::memory_file(&self.encode()) {
            Ok(fd) => fd,
            Err(e) => return e,
        };
        keep.push(memfd.as_raw_fd());
        let mut command = hybrid_platform::process::Command::new(program);
        command.args(args).env(ENV, memfd.as_raw_fd().to_string());
        let err = hybrid_platform::process::exec_keeping(&mut command, &keep);
        // Still here: the descriptors stay with this process, which ends.
        drop(memfd);
        err
    }

    #[cfg(not(target_os = "linux"))]
    pub fn exec(self, _program: &std::path::Path, _args: &[std::ffi::OsString]) -> std::io::Error {
        std::io::ErrorKind::Unsupported.into()
    }

    /// The package the previous process left in [`ENV`], if it replaced itself with this one.
    /// `Err` when there was one that cannot be read (its connections are closed).
    #[cfg(target_os = "linux")]
    pub fn inherited(
        inheritance: &hybrid_platform::process::inherit::Inheritance,
    ) -> Option<Result<Self, String>> {
        use std::io::Read;
        let value = inheritance.take_var(ENV)?;
        let Some(memfd) = value.parse().ok().and_then(|fd| inheritance.take_fd(fd)) else {
            return Some(Err(format!("invalid {ENV}")));
        };
        let mut file = hybrid_platform::fs::File::from(memfd);
        let mut data = Vec::new();
        if let Err(e) = file.read_to_end(&mut data) {
            return Some(Err(format!("cannot read the handover: {e}")));
        }
        drop(file);
        Some(Self::decode(&data, |fd| inheritance.take_fd(fd)))
    }

    #[cfg(all(unix, not(target_os = "linux")))]
    pub fn inherited(
        _inheritance: &hybrid_platform::process::inherit::Inheritance,
    ) -> Option<Result<Self, String>> {
        None
    }

    #[cfg(target_os = "linux")]
    fn encode(&self) -> Vec<u8> {
        use hybrid_platform::process::AsRawFd;
        let mut out = MAGIC.to_vec();
        let listener = self.listener.as_ref().map_or(-1, AsRawFd::as_raw_fd);
        out.extend_from_slice(&listener.to_be_bytes());
        out.extend_from_slice(&self.started.to_be_bytes());
        let udp = self.bedrock.as_ref().map_or(-1, |b| b.udp.as_raw_fd());
        let signaling = self
            .bedrock
            .as_ref()
            .and_then(|b| b.signaling.as_ref())
            .map_or(-1, AsRawFd::as_raw_fd);
        out.extend_from_slice(&udp.to_be_bytes());
        out.extend_from_slice(&signaling.to_be_bytes());
        write_len(&mut out, self.connections.len());
        let mut lengths = Vec::with_capacity(self.connections.len());
        for c in &self.connections {
            let start = out.len();
            out.extend_from_slice(&c.stream.as_raw_fd().to_be_bytes());
            c.profile.encode(&mut out);
            write_str(&mut out, &c.address.to_string());
            out.extend_from_slice(&c.protocol.to_be_bytes());
            let info = hybrid_protocol::frame::encode_body(&ClientInformation(c.info.clone()));
            write_len(&mut out, info.len());
            out.extend_from_slice(&info);
            write_str(&mut out, c.brand.as_deref().unwrap_or_default());
            out.push(c.standing.map_or(0xFF, Standing::bits));
            out.extend_from_slice(&c.threshold.to_be_bytes());
            for cipher in [&c.read_cipher, &c.write_cipher] {
                out.push(u8::from(cipher.is_some()));
                out.extend_from_slice(cipher.as_ref().unwrap_or(&[0; 32]));
            }
            write_len(&mut out, c.pending.len());
            out.extend_from_slice(&c.pending);
            write_str(&mut out, c.virtual_host.as_deref().unwrap_or_default());
            lengths.push(out.len().saturating_sub(start));
        }
        // After everything else: programs that do not know it leave it unread.
        for c in &self.connections {
            out.extend_from_slice(&c.client_version.unwrap_or(-1).to_be_bytes());
        }
        let names = self.connections.iter().map(|c| c.profile.name.as_str());
        write_index(&mut out, lengths.into_iter().zip(names));
        out
    }

    /// Reads a package; takes every descriptor it names through `take` (which refuses
    /// standard input, output and error and those taken before) even if a later part is
    /// invalid, so none stays open unowned. A connection that cannot be read is closed and
    /// named in [`Self::lost`]; the others stay.
    #[cfg(target_os = "linux")]
    fn decode(
        data: &[u8],
        mut take: impl FnMut(i32) -> Option<hybrid_platform::process::OwnedFd>,
    ) -> Result<Self, String> {
        let mut r = Reader::new(data);
        let bad = |e: hybrid_protocol::Error| format!("invalid handover: {e}");
        let magic = r.take(MAGIC.len()).map_err(bad)?;
        // Format 1 (0.1.0-beta.14) lacks the start time, the Bedrock sockets and the virtual
        // hosts.
        let v1 = match magic.split_last() {
            Some((&FORMAT, head)) if head == &MAGIC[..4] => false,
            Some((&1, head)) if head == &MAGIC[..4] => true,
            _ => return Err("the handover is of another format version".to_owned()),
        };
        let mut package = Self {
            listener: take(r.i32().map_err(bad)?).map(Into::into),
            connections: Vec::new(),
            started: crate::conn::unix_millis(),
            bedrock: None,
            lost: Vec::new(),
        };
        if !v1 {
            package.started = u64::from_be_bytes(r.array::<8>().map_err(bad)?);
            let udp = take(r.i32().map_err(bad)?);
            let signaling = take(r.i32().map_err(bad)?);
            package.bedrock = udp.map(|udp| BedrockSockets {
                udp: udp.into(),
                signaling: signaling.map(Into::into),
            });
        }
        let count = r.varint().map_err(bad)?;
        let count = usize::try_from(count).unwrap_or(0).min(MAX_CONNECTIONS);
        // Missing in packages of versions before 0.1.0-beta.38.
        let mut index = read_index(r.rest(), count).map(Vec::into_iter);
        let mut connections = Vec::new();
        for i in 0..count {
            let entry = index.as_mut().and_then(Iterator::next);
            let mut own = match &entry {
                Some((len, _)) => Reader::new(r.take(*len).map_err(bad)?),
                None => r.clone(),
            };
            let stream = own.i32().map(&mut take);
            let name = entry.map(|(_, name)| name).or_else(|| {
                let profile = GameProfile::decode(&mut own.clone());
                profile.ok().map(|p| p.name)
            });
            let read = read_connection(&mut own, v1);
            let end = read.is_err();
            let why = match (stream, read) {
                (Ok(Some(stream)), Ok(connection)) => {
                    connections.push(Some(connection(stream.into())));
                    None
                }
                (Ok(None), Ok(_)) => Some("its socket was not handed over".to_owned()),
                (Err(e), _) | (_, Err(e)) => Some(e.to_string()),
            };
            if let Some(why) = why {
                connections.push(None);
                let name = name.as_deref().unwrap_or("a player");
                package.lost.push(format!("{}: {why}", name.escape_debug()));
            }
            if index.is_none() {
                if end {
                    // Where the next one starts is unknown.
                    let rest = count.saturating_sub(i).saturating_sub(1);
                    if rest > 0 {
                        package.lost.push(format!("{rest} more players after it"));
                    }
                    r = Reader::new(&[]);
                    break;
                }
                r = own;
            }
        }
        // Missing in packages of versions before 0.1.0-beta.38.
        for c in &mut connections {
            let version = r.i32().ok().filter(|v| *v >= 0);
            if let Some(c) = c {
                c.client_version = version;
            }
        }
        package.connections = connections.into_iter().flatten().collect();
        Ok(package)
    }
}

/// Writes the index at the end of a package, after everything older programs read: the length
/// of each connection's part and the player's name, then the length of the index and
/// [`INDEX`]. With it, a connection that cannot be read is skipped.
#[cfg(target_os = "linux")]
fn write_index<'a>(out: &mut Vec<u8>, connections: impl Iterator<Item = (usize, &'a str)>) {
    let start = out.len();
    for (len, name) in connections {
        write_len(out, len);
        let name: String = name.chars().take(MAX_NAME).collect();
        write_str(out, &name);
    }
    let len = out.len().saturating_sub(start);
    out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(INDEX);
}

/// The index of `count` connections at the end of `data`, which starts with the connections;
/// `None` when it has none that fits.
#[cfg(target_os = "linux")]
fn read_index(data: &[u8], count: usize) -> Option<Vec<(usize, String)>> {
    let (head, len) = data.strip_suffix(INDEX)?.split_last_chunk::<4>()?;
    let len = usize::try_from(u32::from_be_bytes(*len)).ok()?;
    let (body, index) = head.split_at_checked(head.len().checked_sub(len)?)?;
    let mut r = Reader::new(index);
    let mut entries = Vec::new();
    let mut total = 0usize;
    for _ in 0..count {
        let len = usize::try_from(r.varint().ok()?).ok()?;
        total = total.checked_add(len)?;
        entries.push((len, r.string(MAX_NAME).ok()?.to_owned()));
    }
    (total <= body.len() && r.remaining() == 0).then_some(entries)
}

/// Longest `host:port` of a connection: a client may send a host of 1024 characters, one with
/// legacy forwarding more.
#[cfg(target_os = "linux")]
const MAX_HOST_PORT: usize = crate::bungee::MAX_HOST + ":65535".len();

/// One connection of a package after its descriptor, still without its socket.
#[cfg(target_os = "linux")]
fn read_connection(
    r: &mut Reader<'_>,
    v1: bool,
) -> hybrid_protocol::Result<impl FnOnce(hybrid_platform::net::blocking::TcpStream) -> Handed + use<>>
{
    use hybrid_protocol::Error;
    let profile = GameProfile::decode(r)?;
    let address = r
        .string(64)?
        .parse()
        .map_err(|_| Error::Invalid("address"))?;
    let protocol = r.i32()?;
    let info_len = usize::try_from(r.varint()?).map_err(|_| Error::Invalid("length"))?;
    let info = match ServerboundConfiguration::decode(r.take(info_len)?)? {
        ServerboundConfiguration::ClientInformation(info) => info.0,
        _ => return Err(Error::Invalid("client information")),
    };
    let brand = String::decode_limited(r, 128)?;
    let standing = r.u8()?;
    let threshold = r.i32()?;
    let mut ciphers = [None, None];
    for cipher in &mut ciphers {
        let on = r.u8()? != 0;
        let state = r.array::<32>()?;
        *cipher = on.then_some(state);
    }
    let pending_len = usize::try_from(r.varint()?).map_err(|_| Error::Invalid("length"))?;
    if pending_len > MAX_PENDING {
        return Err(Error::Invalid("pending bytes"));
    }
    let [read_cipher, write_cipher] = ciphers;
    let pending = r.take(pending_len)?.to_vec();
    let virtual_host = if v1 {
        String::new()
    } else {
        String::decode_limited(r, MAX_HOST_PORT)?
    };
    Ok(move |stream| Handed {
        stream,
        profile,
        address,
        protocol,
        info,
        brand: (!brand.is_empty()).then_some(brand),
        standing: (standing != 0xFF).then(|| Standing::from_bits(standing)),
        client_version: None,
        threshold,
        read_cipher,
        write_cipher,
        pending,
        virtual_host: (!virtual_host.is_empty()).then_some(virtual_host),
    })
}

/// `<program>.new`: where an update waits for the next restart.
pub fn new_program(program: &Path) -> PathBuf {
    let mut new = program.as_os_str().to_owned();
    new.push(".new");
    PathBuf::from(new)
}

/// `<program>.old`: the program an update replaced, kept to go back to.
pub fn old_program(program: &Path) -> PathBuf {
    let mut old = program.as_os_str().to_owned();
    old.push(".old");
    PathBuf::from(old)
}

/// Gives `file` the permissions (and on Unix, where allowed, the owner) of `like`, so an
/// update keeps the program's executable bit and owner.
pub fn keep_access(like: &Path, file: &Path) {
    let Ok(meta) = hybrid_platform::fs::metadata(like) else {
        return;
    };
    let _ = hybrid_platform::fs::set_permissions(file, meta.permissions());
    hybrid_platform::fs::copy_owner(&meta, file);
}

/// A new program checked for an update.
#[derive(Debug, Clone)]
pub struct Checked {
    /// Its first line of `version`.
    pub version: String,
    /// It reads this program's packages ([`FORMAT`]): the players stay connected.
    pub takes_players: bool,
}

/// Runs `new` (`version`, `handover-format`) to see that it starts on this machine and
/// whether it can take the players over. Blocks for as long as the program runs.
pub fn check(new: &Path) -> Result<Checked, String> {
    if !new.is_file() {
        return Err(format!("{} does not exist", new.display()));
    }
    let output = hybrid_platform::process::Command::new(new)
        .arg("version")
        .stdin(hybrid_platform::process::Stdio::null())
        .output()
        .map_err(|e| format!("{} cannot be started: {e}", new.display()))?;
    if !output.status.success() {
        return Err(format!(
            "{} does not run ({})",
            new.display(),
            output.status
        ));
    }
    let version = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect();
    let takes_players = hybrid_platform::process::Command::new(new)
        .arg("handover-format")
        .stdin(hybrid_platform::process::Stdio::null())
        .stderr(hybrid_platform::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == FORMAT.to_string());
    Ok(Checked {
        version,
        takes_players,
    })
}

#[cfg(test)]
mod tests;
