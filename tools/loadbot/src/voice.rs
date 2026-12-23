//! Voice listeners of scripted bots (`--log-chat`): `!voice svc` connects the bot as a Simple
//! Voice Chat 2.6 client, `!voice plasmo` as a Plasmo Voice 2.x client, to the server's voice
//! chat; `!voice report` prints what each listener heard. Both only listen (and answer the keep
//! alives and pings a client must answer), so a scenario can check that a plugin's audio (a disc
//! in a jukebox) reaches the players of both mods. Results are `voice` lines of the chat log.

use std::net::{ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use aes::Aes128;
use aes::cipher::{BlockDecrypt, KeyInit};
use hybrid_protocol::packets::play::serverbound::CustomPayload;
use hybrid_protocol::types::{Identifier, RawBytes, Uuid};
use ring::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use rsa::PrivateKey;
use rsa::pkcs8::EncodePublicKey;

use crate::bot::{BotResult, Conn};

/// Simple Voice Chat's network protocol version the listener asks its secret with.
const SVC_PROTOCOL: i32 = 20;
const SVC_LOCATION_SOUND: u8 = 4;
const SVC_KEEP_ALIVE: u8 = 8;
/// The Plasmo Voice packet magic of its UDP packets.
const PLASMO_MAGIC: [u8; 4] = 1_318_061_289i32.to_be_bytes();
const PLASMO_CHANNEL: &str = "plasmo:voice/v2";
const PLASMO_PING: u8 = 1;
const PLASMO_SOURCE_AUDIO: u8 = 3;
/// The Minecraft and mod versions the Plasmo listener names in its handshake.
const PLASMO_VERSIONS: [&str; 2] = ["26.4.1", "2.2.1"];
/// How long a listener keeps its UDP socket at most (a scenario runs minutes).
const LISTEN_LIMIT: Duration = Duration::from_secs(600);

/// The voice listeners of one bot.
#[derive(Default)]
pub(crate) struct Voice {
    svc: Option<Listener>,
    plasmo: Option<Listener>,
    /// Plasmo's handshake key, from the bot's info answer until its config packet.
    plasmo_key: Option<PrivateKey>,
    /// The voice categories the server announced to the SVC client (`voicechat:add_category`).
    categories: Vec<String>,
    /// The listeners `!voice` asked for: only these answer the server's voice packets (a
    /// scenario's own voice client may use the bot's secret instead).
    svc_wanted: bool,
    plasmo_wanted: bool,
}

impl std::fmt::Debug for Voice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Voice(..)")
    }
}

/// One running listener: what its UDP thread counted.
#[derive(Default)]
struct Heard {
    connected: AtomicBool,
    frames: AtomicU64,
    /// Plasmo: the frames that decrypted with the key of the config packet.
    decrypted: AtomicU64,
    error: Mutex<Option<String>>,
    /// Plasmo: the AES key of the config packet.
    key: OnceLock<[u8; 16]>,
    stop: AtomicBool,
}

struct Listener(Arc<Heard>);

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }
}

impl Voice {
    /// A `!voice <svc|plasmo|report>` line of the bot `name`.
    pub(crate) fn command(&mut self, what: &str, name: &str, conn: &mut Conn) -> BotResult<()> {
        match what {
            "svc" => {
                self.svc_wanted = true;
                send(
                    conn,
                    "minecraft:register",
                    b"voicechat:secret\0voicechat:state\0voicechat:add_category".to_vec(),
                )?;
                send(
                    conn,
                    "voicechat:request_secret",
                    SVC_PROTOCOL.to_be_bytes().to_vec(),
                )?;
            }
            "plasmo" => {
                self.plasmo_wanted = true;
                send(
                    conn,
                    "minecraft:register",
                    PLASMO_CHANNEL.as_bytes().to_vec(),
                )?;
            }
            "report" => self.report(name),
            _ => {}
        }
        Ok(())
    }

    /// A plugin message the server sent the bot `name` (connected to `server`, host and game
    /// port).
    pub(crate) fn payload(
        &mut self,
        name: &str,
        server: (&str, u16),
        conn: &mut Conn,
        channel: &str,
        data: &[u8],
    ) -> BotResult<()> {
        let wanted = match channel {
            PLASMO_CHANNEL => self.plasmo_wanted,
            _ => self.svc_wanted,
        };
        if !wanted {
            return Ok(());
        }
        match (channel, data.first()) {
            ("voicechat:secret", _) => {
                let (Some(secret), Some(port)) = (
                    data.get(..16),
                    data.get(16..20).and_then(|b| port_of(b, server.1)),
                ) else {
                    log(name, "svc failed: short secret packet");
                    return Ok(());
                };
                let heard = Arc::new(Heard::default());
                self.svc = Some(Listener(Arc::clone(&heard)));
                let (uuid, secret, host) =
                    (Uuid::offline(name).0, secret.to_vec(), server.0.to_owned());
                let name = name.to_owned();
                spawn(format!("voice svc {name}"), move || {
                    if let Err(e) = svc_listen(&heard, uuid, &secret, (&host, port), &name) {
                        set_error(&heard, e);
                    }
                })?;
            }
            ("voicechat:add_category", _) => {
                if let Some(id) = mc_string(data) {
                    self.categories.push(id);
                }
            }
            (PLASMO_CHANNEL, Some(2)) => {
                let key = PrivateKey::new(&mut hybrid_platform::random::SystemRng::default(), 1024)
                    .map_err(|e| format!("voice key: {e}"))?;
                let public = key
                    .to_public_key()
                    .to_public_key_der()
                    .map_err(|e| format!("voice key: {e}"))?;
                let mut info = vec![10u8, 0, 0];
                for s in PLASMO_VERSIONS {
                    info.extend_from_slice(&(s.len() as u16).to_be_bytes());
                    info.extend_from_slice(s.as_bytes());
                }
                info.extend_from_slice(&(public.as_bytes().len() as i32).to_be_bytes());
                info.extend_from_slice(public.as_bytes());
                self.plasmo_key = Some(key);
                send(conn, PLASMO_CHANNEL, info)?;
            }
            (PLASMO_CHANNEL, Some(1)) => {
                let secret = data.get(1..17).map(<[u8]>::to_vec);
                let ip_len = data
                    .get(17..19)
                    .and_then(|b| b.try_into().ok())
                    .map_or(0, |b| usize::from(u16::from_be_bytes(b)));
                let port = data
                    .get(19 + ip_len..23 + ip_len)
                    .and_then(|b| port_of(b, server.1));
                let (Some(secret), Some(port)) = (secret, port) else {
                    log(name, "plasmo failed: short connection packet");
                    return Ok(());
                };
                let heard = Arc::new(Heard::default());
                self.plasmo = Some(Listener(Arc::clone(&heard)));
                let host = server.0.to_owned();
                spawn(format!("voice plasmo {name}"), move || {
                    if let Err(e) = plasmo_listen(&heard, &secret, (&host, port)) {
                        set_error(&heard, e);
                    }
                })?;
            }
            (PLASMO_CHANNEL, Some(3)) => self.plasmo_config(name, data),
            _ => {}
        }
        Ok(())
    }

    /// Plasmo's config packet: the AES key of the audio, encrypted with the bot's RSA key.
    fn plasmo_config(&mut self, name: &str, data: &[u8]) {
        let (Some(private), Some(listener)) = (self.plasmo_key.take(), self.plasmo.as_ref()) else {
            return;
        };
        let alg = b"AES/CBC/PKCS5Padding";
        let key = data
            .windows(alg.len())
            .position(|w| w == alg)
            .map(|at| at + alg.len())
            .and_then(|at| {
                let n = usize::try_from(i32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
                    .ok()?;
                private.pkcs1v15_decrypt(data.get(at + 4..at + 4 + n)?).ok()
            })
            .and_then(|k| <[u8; 16]>::try_from(k).ok());
        match key {
            Some(key) => {
                let _ = listener.0.key.set(key);
                listener.0.connected.store(true, Ordering::Relaxed);
                log(name, "plasmo connected");
            }
            None => log(name, "plasmo failed: no AES key in the config packet"),
        }
    }

    /// Prints what the listeners heard so far.
    fn report(&self, name: &str) {
        let state = |l: &Listener| {
            let h = &l.0;
            match h.error.lock().ok().and_then(|e| e.clone()) {
                Some(e) => format!("failed: {e}"),
                None => format!("connected {}", h.connected.load(Ordering::Relaxed)),
            }
        };
        if let Some(l) = &self.svc {
            let mut categories = self.categories.clone();
            categories.sort();
            log(
                name,
                &format!(
                    "svc {}, location sound frames {}, categories [{}]",
                    state(l),
                    l.0.frames.load(Ordering::Relaxed),
                    categories.join(", ")
                ),
            );
        }
        if let Some(l) = &self.plasmo {
            log(
                name,
                &format!(
                    "plasmo {}, source audio frames {}, decrypted {}",
                    state(l),
                    l.0.frames.load(Ordering::Relaxed),
                    l.0.decrypted.load(Ordering::Relaxed)
                ),
            );
        }
    }
}

fn send(conn: &mut Conn, channel: &str, data: Vec<u8>) -> BotResult<()> {
    let channel = Identifier::new(channel).map_err(|e| format!("{e:?}"))?;
    conn.queue(&CustomPayload {
        channel,
        data: RawBytes(data),
    })
}

/// A `voice` line of the chat log.
fn log(name: &str, text: &str) {
    crate::control::log_text(
        name,
        "voice",
        &serde_json::Value::from(text).to_string(),
        None,
    );
}

/// Starts a listener thread.
fn spawn(name: String, run: impl FnOnce() + Send + 'static) -> BotResult<()> {
    hybrid_platform::thread::named(name)
        .spawn(run)
        .map(|_| ())
        .map_err(|e| format!("voice thread: {e}"))
}

fn set_error(heard: &Heard, e: String) {
    if let Ok(mut slot) = heard.error.lock() {
        *slot = Some(e);
    }
}

/// A voice port of a packet; -1 is the game port `game`.
fn port_of(b: &[u8], game: u16) -> Option<u16> {
    match i32::from_be_bytes(b.try_into().ok()?) {
        -1 => Some(game),
        p => u16::try_from(p).ok(),
    }
}

/// A Minecraft string (VarInt length, UTF-8) at the start of `data`.
fn mc_string(data: &[u8]) -> Option<String> {
    let mut at = 0;
    let len = read_varint(data, &mut at)?;
    String::from_utf8(data.get(at..at + len)?.to_vec()).ok()
}

fn read_varint(d: &[u8], at: &mut usize) -> Option<usize> {
    let mut v = 0usize;
    for i in 0..5 {
        let b = *d.get(*at)?;
        *at += 1;
        v |= usize::from(b & 0x7F) << (7 * i);
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn write_varint(out: &mut Vec<u8>, v: usize) {
    let mut v = v;
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn socket(to: (&str, u16)) -> Result<(UdpSocket, std::net::SocketAddr), String> {
    let server = to
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("no voice address")?;
    let local = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let sock = UdpSocket::bind(local).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(Duration::from_millis(50)))
        .map_err(|e| e.to_string())?;
    Ok((sock, server))
}

/// Simple Voice Chat's datagrams: AES-128-GCM with the player's secret.
struct Svc {
    uuid: u128,
    key: LessSafeKey,
    sock: UdpSocket,
    server: std::net::SocketAddr,
    sent: u64,
}

impl Svc {
    fn send(&mut self, plain: &[u8]) -> Result<(), String> {
        self.sent += 1;
        let mut nonce = [0u8; 12];
        nonce[4..].copy_from_slice(&self.sent.to_be_bytes());
        let mut body = plain.to_vec();
        self.key
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut body)
            .map_err(|_| "seal")?;
        let mut d = vec![0xFF];
        d.extend_from_slice(&self.uuid.to_be_bytes());
        write_varint(&mut d, 12 + body.len());
        d.extend_from_slice(&nonce);
        d.extend_from_slice(&body);
        self.sock
            .send_to(&d, self.server)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// The next packet's plain text (None: none within the read timeout or not decryptable).
    fn recv(&self) -> Option<Vec<u8>> {
        let mut buf = [0u8; 4096];
        let (n, _) = self.sock.recv_from(&mut buf).ok()?;
        let d = buf.get(..n)?;
        let mut at = 1;
        let len = read_varint(d, &mut at)?;
        let (nonce, sealed) = d.get(at..at + len)?.split_at_checked(12)?;
        let mut sealed = sealed.to_vec();
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let plain = self
            .key
            .open_in_place(nonce, Aad::empty(), &mut sealed)
            .ok()?;
        Some(plain.to_vec())
    }

    /// Sends `packet` until the server answers with `ack`.
    fn handshake(&mut self, packet: &[u8], ack: u8, heard: &Heard) -> Result<(), String> {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end && !heard.stop.load(Ordering::Relaxed) {
            self.send(packet)?;
            if self.recv().is_some_and(|p| p == [ack]) {
                return Ok(());
            }
        }
        Err(format!("no answer {ack}"))
    }
}

/// The SVC client's UDP side: authenticates, checks its connection, then counts the location
/// sounds (a plugin's locational channel) it hears.
fn svc_listen(
    heard: &Heard,
    uuid: u128,
    secret: &[u8],
    to: (&str, u16),
    name: &str,
) -> Result<(), String> {
    let (sock, server) = socket(to)?;
    let key = UnboundKey::new(&AES_128_GCM, secret).map_err(|_| "bad secret")?;
    let mut svc = Svc {
        uuid,
        key: LessSafeKey::new(key),
        sock,
        server,
        sent: 0,
    };
    let mut auth = vec![5u8];
    auth.extend_from_slice(&uuid.to_be_bytes());
    auth.extend_from_slice(secret);
    svc.handshake(&auth, 6, heard)?;
    svc.handshake(&[9], 10, heard)?;
    heard.connected.store(true, Ordering::Relaxed);
    log(name, "svc connected");
    let end = Instant::now() + LISTEN_LIMIT;
    while Instant::now() < end && !heard.stop.load(Ordering::Relaxed) {
        match svc.recv().and_then(|p| p.first().copied()) {
            Some(SVC_KEEP_ALIVE) => svc.send(&[SVC_KEEP_ALIVE])?,
            Some(SVC_LOCATION_SOUND) => {
                heard.frames.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }
    Ok(())
}

/// The Plasmo client's UDP side: pings, answers the server's pings and counts the source audio
/// frames (a plugin's source) it hears, and those that decrypt with the config packet's key.
fn plasmo_listen(heard: &Heard, secret: &[u8], to: (&str, u16)) -> Result<(), String> {
    let (sock, server) = socket(to)?;
    let send = |kind: u8, body: &[u8]| -> Result<(), String> {
        let mut d = PLASMO_MAGIC.to_vec();
        d.push(kind);
        d.extend_from_slice(secret);
        d.extend_from_slice(&0i64.to_be_bytes());
        d.extend_from_slice(body);
        sock.send_to(&d, server)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    let mut ping = 0i64.to_be_bytes().to_vec();
    ping.extend_from_slice(&(to.0.len() as u16).to_be_bytes());
    ping.extend_from_slice(to.0.as_bytes());
    ping.extend_from_slice(&to.1.to_be_bytes());
    send(PLASMO_PING, &ping)?;
    let end = Instant::now() + LISTEN_LIMIT;
    let mut buf = [0u8; 4096];
    while Instant::now() < end && !heard.stop.load(Ordering::Relaxed) {
        let Ok((n, _)) = sock.recv_from(&mut buf) else {
            continue;
        };
        let Some(d) = buf.get(..n) else { continue };
        if d.get(..4) != Some(&PLASMO_MAGIC[..]) {
            continue;
        }
        match d.get(4).copied() {
            Some(PLASMO_PING) => send(PLASMO_PING, d.get(29..).unwrap_or_default())?,
            Some(PLASMO_SOURCE_AUDIO) => {
                heard.frames.fetch_add(1, Ordering::Relaxed);
                if heard
                    .key
                    .get()
                    .is_some_and(|key| source_frame_decrypts(d, key))
                {
                    heard.decrypted.fetch_add(1, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Whether the encrypted frame of a source audio packet (sequence, length, IV and AES-CBC
/// ciphertext) decrypts with `key` to a correctly padded Opus frame.
fn source_frame_decrypts(d: &[u8], key: &[u8; 16]) -> bool {
    let Some(len) = d
        .get(37..41)
        .and_then(|b| usize::try_from(i32::from_be_bytes(b.try_into().ok()?)).ok())
    else {
        return false;
    };
    let Some((iv, data)) = d.get(41..41 + len).and_then(|f| f.split_at_checked(16)) else {
        return false;
    };
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return false;
    }
    let cipher = Aes128::new(key.into());
    let mut prev: [u8; 16] = match iv.try_into() {
        Ok(iv) => iv,
        Err(_) => return false,
    };
    let mut last = [0u8; 16];
    for chunk in data.as_chunks::<16>().0 {
        let mut block = aes::Block::from(*chunk);
        cipher.decrypt_block(&mut block);
        for (i, b) in block.iter().enumerate() {
            last[i] = b ^ prev[i];
        }
        prev = *chunk;
    }
    let pad = usize::from(last[15]);
    (1..=16).contains(&pad) && last[16 - pad..].iter().all(|&b| usize::from(b) == pad)
}
