//! The proximity voice chat for clients with the Simple Voice Chat mod.
//!
//! The protocol is reimplemented from the mod's observable behaviour: the client asks for a
//! secret over a plugin channel, then sends its microphone's Opus frames over UDP, encrypted
//! with that secret. The server never decodes audio: it relays each frame to the players in
//! range, its group or nobody, writing the sound packet once and only encrypting it per
//! receiver.
//!
//! One thread owns the socket and every voice player; the plugin's event handlers hand it joins,
//! leaves and plugin messages through a channel, and the thread reads the players' positions
//! from what their worlds publish each tick ([`VoiceLink::body`]). No lock is shared with the
//! game.

mod codec;
mod crypt;
mod groups;
mod server;
pub mod wire;

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "tests build and take apart packets by hand"
)]
mod tests;

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

/// The voice chat's settings, resolved from the plugin's `config.toml`.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches of the configuration"
)]
#[derive(Clone, Debug)]
pub struct VoiceSettings {
    /// Where the socket binds.
    pub bind: SocketAddr,
    /// The port clients are told: -1 = the game port they joined, 0 = the bound port.
    pub announced_port: i32,
    /// `host`: where clients send voice; empty = the server's address.
    pub host: String,
    pub max_distance: f64,
    pub whisper_distance: f64,
    pub groups: bool,
    /// Opus application: 0 voice (`VoIP`), 1 audio, 2 restricted low delay.
    pub codec: u8,
    pub mtu: i32,
    pub keep_alive_ms: u32,
    pub allow_recording: bool,
    pub spectator_interaction: bool,
}

/// The mod's number of an Opus mode name (`voip`, `audio`, `restricted-lowdelay`).
pub fn codec_id(name: &str) -> Option<u8> {
    match name.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "voip" => Some(0),
        "audio" => Some(1),
        "restricted-lowdelay" => Some(2),
        _ => None,
    }
}

/// Where a voice player is, as its world published it in its last tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceBody {
    /// The world (players of other worlds never hear each other).
    pub world: u64,
    /// The eye position.
    pub pos: [f64; 3],
    pub spectator: bool,
}

impl VoiceBody {
    fn distance_sq(&self, other: &VoiceBody) -> f64 {
        let [x, y, z] = self.pos;
        let [ox, oy, oz] = other.pos;
        let (dx, dy, dz) = (x - ox, y - oy, z - oz);
        dx * dx + dy * dy + dz * dz
    }
}

/// The game side of a voice player.
pub trait VoiceLink: Send + Sync {
    /// Where the player is; `None` while it is in no world.
    fn body(&self) -> Option<VoiceBody>;
    /// Sends a plugin message over the player's game connection.
    fn send(&self, channel: &'static str, data: Vec<u8>);
    /// Shows the player a system message.
    fn message(&self, text: &str);
}

/// What plugins see of the voice chat. Called on the voice thread; keep it short.
pub trait VoiceHooks: Send + Sync {
    /// A player's voice connection is up.
    fn connected(&self, _player: u128) {}
    /// A player's voice connection is gone (timeout, leave, quit).
    fn disconnected(&self, _player: u128) {}
    /// A player speaks; `false` drops the frame.
    fn speak(&self, _player: u128, _whispering: bool) -> bool {
        true
    }
}

/// No plugin listens.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct NoHooks;

#[cfg(test)]
impl VoiceHooks for NoHooks {}

enum Command {
    Join {
        uuid: u128,
        name: String,
        link: Arc<dyn VoiceLink>,
    },
    Leave(u128),
    Message {
        uuid: u128,
        channel: String,
        data: Vec<u8>,
    },
    Stop,
}

/// One voice player for `/voice status`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerStatus {
    pub name: String,
    /// The client has the mod.
    pub has_mod: bool,
    /// The voice connection is up.
    pub connected: bool,
    /// The player turned the voice chat off.
    pub disabled: bool,
    /// The name of its group.
    pub group: Option<String>,
}

/// What the voice thread shows of itself.
#[derive(Debug, Default)]
pub(crate) struct Shared {
    players: Mutex<Vec<PlayerStatus>>,
    groups: AtomicU64,
    packets_in: AtomicU64,
    packets_out: AtomicU64,
    bytes_out: AtomicU64,
}

/// A snapshot of the voice chat.
#[derive(Clone, Debug)]
pub struct VoiceStatus {
    pub port: u16,
    pub players: Vec<PlayerStatus>,
    pub groups: u64,
    pub packets_in: u64,
    pub packets_out: u64,
    pub bytes_out: u64,
}

/// The running voice chat. Dropping it stops the thread.
pub struct Voice {
    tx: Sender<Command>,
    shared: Arc<Shared>,
    port: u16,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Voice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Voice")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl Voice {
    /// Binds the socket and starts the voice thread.
    pub fn start(
        mut settings: VoiceSettings,
        hooks: Arc<dyn VoiceHooks>,
    ) -> std::io::Result<Voice> {
        let socket = std::net::UdpSocket::bind(settings.bind)?;
        socket.set_read_timeout(Some(server::IDLE_WAIT))?;
        let port = socket.local_addr()?.port();
        if settings.announced_port == 0 {
            settings.announced_port = i32::from(port);
        }
        let (tx, rx) = channel();
        let shared = Arc::new(Shared::default());
        let server = server::Server::new(socket, settings, hooks, rx, Arc::clone(&shared));
        #[allow(
            clippy::disallowed_methods,
            reason = "the plugin's own thread: it runs no plugin or JVM code of others, and its \
                      frames are small"
        )]
        let thread = std::thread::Builder::new()
            .name("hybrid-voice".into())
            .spawn(move || server.run())?;
        Ok(Voice {
            tx,
            shared,
            port,
            thread: Some(thread),
        })
    }

    /// The bound UDP port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Whether `channel` belongs to the voice chat.
    pub fn is_channel(channel: &str) -> bool {
        channel.starts_with("voicechat:")
    }

    /// A player joined the server.
    pub fn join(&self, uuid: u128, name: String, link: Arc<dyn VoiceLink>) {
        let _ = self.tx.send(Command::Join { uuid, name, link });
    }

    /// A player left the server.
    pub fn leave(&self, uuid: u128) {
        let _ = self.tx.send(Command::Leave(uuid));
    }

    /// A plugin message of a player on a voice channel ([`Voice::is_channel`]).
    pub fn message(&self, uuid: u128, channel: &str, data: &[u8]) {
        if data.len() > 4096 {
            return;
        }
        let _ = self.tx.send(Command::Message {
            uuid,
            channel: channel.to_owned(),
            data: data.to_vec(),
        });
    }

    /// The players and counters.
    pub fn status(&self) -> VoiceStatus {
        let s = &self.shared;
        VoiceStatus {
            port: self.port,
            players: s
                .players
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            groups: s.groups.load(Ordering::Relaxed),
            packets_in: s.packets_in.load(Ordering::Relaxed),
            packets_out: s.packets_out.load(Ordering::Relaxed),
            bytes_out: s.bytes_out.load(Ordering::Relaxed),
        }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The address to bind: `bind-address` (`*` = all), else `server-ip`, else all.
pub fn bind_address(bind: &str, server_ip: &str, port: u16) -> Option<SocketAddr> {
    let any = IpAddr::from([0u8; 4]);
    let ip = match bind.trim() {
        "*" => any,
        "" => server_ip.trim().parse().unwrap_or(any),
        other => other.parse().ok()?,
    };
    Some(SocketAddr::new(ip, port))
}

/// Random bytes from the system's generator; `None` when it fails.
fn rand_bytes<const N: usize>() -> Option<[u8; N]> {
    use ring::rand::SecureRandom as _;
    let mut b = [0u8; N];
    ring::rand::SystemRandom::new().fill(&mut b).ok()?;
    Some(b)
}
