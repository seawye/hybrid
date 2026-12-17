//! The voice thread: the socket, the voice players, the routing of their voices.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::net::UdpSocket;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use super::crypt::{Key, Nonces};
use super::groups::{Group, Groups};
use super::wire::{self, GroupKind, Serverbound, Sound, UdpIn, channel, udp};
use super::{Command, PlayerStatus, Shared, VoiceBody, VoiceHooks, VoiceLink, VoiceSettings};

/// The longest wait for a datagram before the thread looks at its commands and timers.
pub(super) const IDLE_WAIT: Duration = Duration::from_millis(20);
/// How often the players' positions are read (once per game tick).
const REFRESH: Duration = Duration::from_millis(50);
/// Keep-alives a client may miss before its voice connection counts as lost.
const MISSED_KEEP_ALIVES: u32 = 10;
/// Microphone packets a client may send per second (a frame is 20 ms: 50 per second).
const MAX_MIC_PER_SECOND: u32 = 120;

/// A player on the server, with or without the mod.
struct Client {
    name: String,
    link: Arc<dyn VoiceLink>,
    /// The client has the mod and got its secret.
    key: Option<(Key, [u8; 16])>,
    /// The address its datagrams come from, once authenticated.
    addr: Option<SocketAddr>,
    /// The voice connection is up (the connection check passed).
    connected: bool,
    disabled: bool,
    group: Option<u128>,
    last_seen: Instant,
    body: Option<VoiceBody>,
    /// The other players got its state.
    announced: bool,
    /// Microphone packets in the current second.
    mic_window: (Instant, u32),
}

impl Client {
    fn state(&self, uuid: u128) -> wire::State<'_> {
        wire::State {
            disabled: self.disabled,
            disconnected: !self.connected,
            uuid,
            name: &self.name,
            group: self.group,
        }
    }

    fn has_mod(&self) -> bool {
        self.key.is_some()
    }

    /// Whether it may send another microphone packet now.
    fn mic_allowed(&mut self, now: Instant) -> bool {
        let (start, count) = &mut self.mic_window;
        if now.duration_since(*start) >= Duration::from_secs(1) {
            *start = now;
            *count = 0;
        }
        *count = count.saturating_add(1);
        *count <= MAX_MIC_PER_SECOND
    }
}

/// The voice thread's state.
pub(super) struct Server {
    socket: UdpSocket,
    settings: VoiceSettings,
    hooks: Arc<dyn VoiceHooks>,
    rx: Receiver<Command>,
    shared: Arc<Shared>,
    clients: HashMap<u128, Client>,
    groups: Groups,
    nonces: Nonces,
    /// Buffers kept for their capacity.
    recv: Vec<u8>,
    plain: Vec<u8>,
    out: Vec<u8>,
    last_refresh: Instant,
    last_keep_alive: Instant,
}

impl Server {
    pub(super) fn new(
        socket: UdpSocket,
        settings: VoiceSettings,
        hooks: Arc<dyn VoiceHooks>,
        rx: Receiver<Command>,
        shared: Arc<Shared>,
    ) -> Server {
        let now = Instant::now();
        Server {
            socket,
            settings,
            hooks,
            rx,
            shared,
            clients: HashMap::new(),
            groups: Groups::default(),
            nonces: Nonces::new(),
            recv: vec![0; 4096],
            plain: Vec::with_capacity(1536),
            out: Vec::with_capacity(1600),
            last_refresh: now,
            last_keep_alive: now,
        }
    }

    pub(super) fn run(mut self) {
        loop {
            match self.socket.recv_from(&mut self.recv) {
                Ok((len, from)) => self.datagram(len, from),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
                Err(e) => hybrid_plugin::debug!("Voice chat socket: {e}"),
            }
            loop {
                match self.rx.try_recv() {
                    Ok(Command::Stop) | Err(TryRecvError::Disconnected) => return,
                    Ok(command) => self.command(command),
                    Err(TryRecvError::Empty) => break,
                }
            }
            let now = Instant::now();
            if now.duration_since(self.last_refresh) >= REFRESH {
                self.last_refresh = now;
                self.refresh();
            }
            let keep_alive = Duration::from_millis(u64::from(self.settings.keep_alive_ms));
            if now.duration_since(self.last_keep_alive) >= keep_alive {
                self.last_keep_alive = now;
                self.keep_alive(now, keep_alive);
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Join { uuid, name, link } => {
                self.clients.insert(
                    uuid,
                    Client {
                        name,
                        link,
                        key: None,
                        addr: None,
                        connected: false,
                        disabled: false,
                        group: None,
                        last_seen: Instant::now(),
                        body: None,
                        announced: false,
                        mic_window: (Instant::now(), 0),
                    },
                );
            }
            Command::Leave(uuid) => {
                if let Some(c) = self.clients.remove(&uuid) {
                    if c.connected {
                        self.hooks.disconnected(uuid);
                    }
                    if c.announced {
                        self.to_modded(|_, _| true, channel::REMOVE_STATE, &wire::uuid(uuid));
                    }
                    self.clean_groups();
                    self.publish();
                }
            }
            Command::Message {
                uuid,
                channel,
                data,
            } => {
                if let Some(packet) = Serverbound::decode(&channel, &data) {
                    self.plugin_message(uuid, packet);
                }
            }
            Command::Stop => {}
        }
    }

    /// Sends `data` on `channel` to the players with the mod that `to(uuid, client)` accepts.
    fn to_modded(&self, to: impl Fn(u128, &Client) -> bool, channel: &'static str, data: &[u8]) {
        for (id, c) in &self.clients {
            if c.has_mod() && to(*id, c) {
                c.link.send(channel, data.to_vec());
            }
        }
    }

    /// Tells the players with the mod `uuid`'s state.
    fn broadcast_state(&mut self, uuid: u128) {
        let Some(c) = self.clients.get(&uuid) else {
            return;
        };
        let state = wire::state(&c.state(uuid));
        self.to_modded(|_, _| true, channel::STATE, &state);
        if let Some(c) = self.clients.get_mut(&uuid) {
            c.announced = true;
        }
        self.publish();
    }

    fn plugin_message(&mut self, uuid: u128, packet: Serverbound) {
        match packet {
            Serverbound::RequestSecret { version } => self.request_secret(uuid, version),
            Serverbound::UpdateState { disabled } => {
                if let Some(c) = self.clients.get_mut(&uuid).filter(|c| c.has_mod()) {
                    c.disabled = disabled;
                    self.broadcast_state(uuid);
                }
            }
            Serverbound::CreateGroup {
                name,
                password,
                kind,
            } => {
                if !self.settings.groups || !self.clients.get(&uuid).is_some_and(Client::has_mod) {
                    return;
                }
                if !wire::valid_group_text(&name)
                    || password
                        .as_deref()
                        .is_some_and(|p| !wire::valid_group_text(p))
                {
                    return;
                }
                let id = self.groups.create(Group {
                    name,
                    password,
                    kind,
                });
                if let Some(g) = self.groups.get(id) {
                    let packet = wire::add_group(&g.info(id));
                    self.to_modded(|_, _| true, channel::ADD_GROUP, &packet);
                }
                self.set_group(uuid, Some(id));
            }
            Serverbound::JoinGroup { group, password } => {
                if !self.settings.groups || !self.clients.get(&uuid).is_some_and(Client::has_mod) {
                    return;
                }
                let Some(g) = self.groups.get(group) else {
                    return;
                };
                if g.password.is_some() && g.password != password {
                    if let Some(c) = self.clients.get(&uuid) {
                        c.link
                            .send(channel::JOINED_GROUP, wire::joined_group(None, true));
                    }
                    return;
                }
                self.set_group(uuid, Some(group));
            }
            Serverbound::LeaveGroup => {
                if self.clients.get(&uuid).is_some_and(|c| c.group.is_some()) {
                    self.set_group(uuid, None);
                }
            }
        }
    }

    fn set_group(&mut self, uuid: u128, group: Option<u128>) {
        let Some(c) = self.clients.get_mut(&uuid) else {
            return;
        };
        c.group = group;
        c.link
            .send(channel::JOINED_GROUP, wire::joined_group(group, false));
        self.broadcast_state(uuid);
        self.clean_groups();
    }

    fn clean_groups(&mut self) {
        let removed = self
            .groups
            .remove_empty(&self.clients.values().map(|c| c.group));
        for id in removed {
            self.to_modded(|_, _| true, channel::REMOVE_GROUP, &wire::uuid(id));
        }
        self.shared.groups.store(
            u64::try_from(self.groups.len()).unwrap_or(u64::MAX),
            Ordering::Relaxed,
        );
    }

    /// `voicechat:request_secret`: the version check, then the states, groups and secret.
    fn request_secret(&mut self, uuid: u128, version: i32) {
        let Some(c) = self.clients.get_mut(&uuid) else {
            return;
        };
        if version != wire::COMPATIBILITY_VERSION {
            hybrid_plugin::info!(
                "{} has an incompatible Simple Voice Chat version (network version {version}, \
                 the server speaks {})",
                c.name,
                wire::COMPATIBILITY_VERSION
            );
            c.link.message(&format!(
                "Your Simple Voice Chat version is not compatible with this server's voice chat \
                 (it needs a 2.6 version of the mod; yours speaks network version {version})."
            ));
            return;
        }
        let secret = if let Some((_, secret)) = &c.key {
            *secret
        } else {
            let Some(secret) = super::rand_bytes::<16>() else {
                return;
            };
            let Some(key) = Key::new(&secret) else {
                return;
            };
            c.key = Some((key, secret));
            secret
        };
        let me = &self.clients;
        if let Some(c) = me.get(&uuid) {
            let visible = me.iter().filter(|(_, o)| o.announced);
            let count = visible.clone().count();
            let states = wire::states(Exact(visible.map(|(id, o)| o.state(*id)), count));
            c.link.send(channel::STATES, states);
            for (id, g) in self.groups.iter() {
                c.link
                    .send(channel::ADD_GROUP, wire::add_group(&g.info(id)));
            }
            let s = &self.settings;
            let info = wire::SecretInfo {
                secret,
                port: s.announced_port,
                player: uuid,
                codec: s.codec,
                mtu: s.mtu,
                distance: s.max_distance,
                keep_alive: i32::try_from(s.keep_alive_ms).unwrap_or(i32::MAX),
                groups: s.groups,
                host: &s.host,
                allow_recording: s.allow_recording,
            };
            c.link.send(channel::SECRET, wire::secret(&info));
            hybrid_plugin::debug!("Sent the voice chat secret to {}", c.name);
        }
        self.publish();
    }

    /// Reads the players' positions; announces new players.
    fn refresh(&mut self) {
        let mut changed = Vec::new();
        for (id, c) in &mut self.clients {
            c.body = c.link.body();
            if c.body.is_some() && !c.announced {
                // In a world now: the client's play connection is set up; tell it the channels
                // the mod sends on, as servers with the mod's plugin do.
                let channels = channel::SERVERBOUND.join("\0").into_bytes();
                c.link.send("minecraft:register", channels);
                changed.push(*id);
            }
        }
        for uuid in changed {
            self.broadcast_state(uuid);
        }
    }

    /// Sends the keep-alives and drops the voice connections that stopped answering.
    fn keep_alive(&mut self, now: Instant, interval: Duration) {
        let timeout = interval.saturating_mul(MISSED_KEEP_ALIVES);
        let mut lost = Vec::new();
        let mut plain = std::mem::take(&mut self.plain);
        plain.clear();
        plain.push(udp::KEEP_ALIVE);
        for (id, c) in &mut self.clients {
            let Some(addr) = c.addr else {
                continue;
            };
            if now.duration_since(c.last_seen) > timeout {
                c.addr = None;
                if c.connected {
                    c.connected = false;
                    lost.push(*id);
                }
                continue;
            }
            if let Some((key, _)) = &c.key {
                send(
                    &self.socket,
                    &self.shared,
                    &mut self.nonces,
                    &mut self.out,
                    key,
                    &plain,
                    addr,
                );
            }
        }
        self.plain = plain;
        for uuid in lost {
            hybrid_plugin::info!(
                "{} lost the voice chat connection",
                self.clients
                    .get(&uuid)
                    .map_or("A player", |c| c.name.as_str())
            );
            self.hooks.disconnected(uuid);
            self.broadcast_state(uuid);
        }
    }

    fn datagram(&mut self, len: usize, from: SocketAddr) {
        self.shared.packets_in.fetch_add(1, Ordering::Relaxed);
        let mut recv = std::mem::take(&mut self.recv);
        if let Some(d) = recv.get_mut(..len) {
            self.decrypt(d, from);
        }
        self.recv = recv;
    }

    fn decrypt(&mut self, d: &mut [u8], from: SocketAddr) {
        let Some((uuid, payload)) = wire::split_datagram(d) else {
            return;
        };
        let Some((key, _)) = self.clients.get(&uuid).and_then(|c| c.key.as_ref()) else {
            return;
        };
        let Some(plain) = key.open(payload) else {
            return;
        };
        let Some(packet) = UdpIn::decode(plain) else {
            return;
        };
        self.udp(uuid, packet, from);
    }

    fn udp(&mut self, uuid: u128, packet: UdpIn<'_>, from: SocketAddr) {
        let now = Instant::now();
        let Some(c) = self.clients.get_mut(&uuid) else {
            return;
        };
        if let UdpIn::Authenticate { player, secret } = packet {
            if player != uuid || c.key.as_ref().is_none_or(|(_, s)| *s != secret) {
                return;
            }
            c.addr = Some(from);
            c.last_seen = now;
            self.reply(uuid, udp::AUTHENTICATE_ACK);
            return;
        }
        if c.addr != Some(from) {
            return;
        }
        c.last_seen = now;
        match packet {
            UdpIn::ConnectionCheck => {
                let first = !c.connected;
                c.connected = true;
                self.reply(uuid, udp::CONNECTION_CHECK_ACK);
                if first {
                    let name = self.clients.get(&uuid).map(|c| c.name.clone());
                    hybrid_plugin::info!(
                        "{} connected to the voice chat",
                        name.as_deref().unwrap_or("A player")
                    );
                    self.hooks.connected(uuid);
                    self.broadcast_state(uuid);
                }
            }
            UdpIn::Mic {
                data,
                sequence,
                whispering,
            } => {
                if c.connected && c.mic_allowed(now) && self.hooks.speak(uuid, whispering) {
                    self.mic(uuid, data, sequence, whispering);
                }
            }
            UdpIn::KeepAlive | UdpIn::Ping | UdpIn::Authenticate { .. } => {}
        }
    }

    /// An empty packet of kind `id` to the player.
    fn reply(&mut self, uuid: u128, id: u8) {
        let Some(c) = self.clients.get(&uuid) else {
            return;
        };
        let (Some((key, _)), Some(addr)) = (&c.key, c.addr) else {
            return;
        };
        send(
            &self.socket,
            &self.shared,
            &mut self.nonces,
            &mut self.out,
            key,
            &[id],
            addr,
        );
    }

    /// Relays a voice frame: to the speaker's group, and unless the group keeps it inside, to
    /// the players in range.
    fn mic(&mut self, uuid: u128, data: &[u8], sequence: i64, whispering: bool) {
        let Some(speaker) = self.clients.get(&uuid) else {
            return;
        };
        let Some(body) = speaker.body else {
            return;
        };
        let group = speaker.group;
        let mut plain = std::mem::take(&mut self.plain);
        if let Some(g) = group {
            plain.clear();
            Sound::Group {
                sender: uuid,
                data,
                sequence,
            }
            .write(&mut plain);
            self.fan_out(&plain, |id, r| id != uuid && r.group == Some(g));
            if self.groups.kind(g) != GroupKind::Open {
                self.plain = plain;
                return;
            }
        }
        let s = &self.settings;
        let distance = if whispering {
            s.whisper_distance
        } else {
            s.max_distance
        };
        plain.clear();
        if body.spectator {
            if !s.spectator_interaction {
                self.plain = plain;
                return;
            }
            Sound::Location {
                sender: uuid,
                pos: body.pos,
                data,
                sequence,
                distance: to_f32(distance),
            }
            .write(&mut plain);
        } else {
            Sound::Player {
                sender: uuid,
                data,
                sequence,
                distance: to_f32(distance),
                whispering,
            }
            .write(&mut plain);
        }
        let range_sq = distance * distance;
        let groups = &self.groups;
        if !self.clients.contains_key(&uuid) {
            self.plain = plain;
            return;
        }
        let hears = |id: u128, r: &Client| {
            id != uuid
                && r.group
                    .is_none_or(|rg| Some(rg) != group && groups.kind(rg) != GroupKind::Isolated)
                && r.body
                    .is_some_and(|rb| rb.world == body.world && rb.distance_sq(&body) <= range_sq)
        };
        fan_out(
            &self.socket,
            &self.shared,
            &mut self.nonces,
            &mut self.out,
            &self.clients,
            &plain,
            hears,
        );
        self.plain = plain;
    }

    fn fan_out(&mut self, plain: &[u8], to: impl Fn(u128, &Client) -> bool) {
        fan_out(
            &self.socket,
            &self.shared,
            &mut self.nonces,
            &mut self.out,
            &self.clients,
            plain,
            to,
        );
    }

    /// Mirrors the players for `/voice status`.
    fn publish(&self) {
        let mut players: Vec<PlayerStatus> = self
            .clients
            .values()
            .map(|c| PlayerStatus {
                name: c.name.clone(),
                has_mod: c.has_mod(),
                connected: c.connected,
                disabled: c.disabled,
                group: c
                    .group
                    .and_then(|g| self.groups.get(g))
                    .map(|g| g.name.clone()),
            })
            .collect();
        players.sort_by(|a, b| a.name.cmp(&b.name));
        *self
            .shared
            .players
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = players;
    }
}

/// Encrypts `plain` for every connected, listening player `to` accepts and sends it.
fn fan_out(
    socket: &UdpSocket,
    shared: &Shared,
    nonces: &mut Nonces,
    out: &mut Vec<u8>,
    clients: &HashMap<u128, Client>,
    plain: &[u8],
    to: impl Fn(u128, &Client) -> bool,
) {
    for (id, r) in clients {
        if !r.connected || r.disabled || !to(*id, r) {
            continue;
        }
        if let (Some((key, _)), Some(addr)) = (&r.key, r.addr) {
            send(socket, shared, nonces, out, key, plain, addr);
        }
    }
}

fn send(
    socket: &UdpSocket,
    shared: &Shared,
    nonces: &mut Nonces,
    out: &mut Vec<u8>,
    key: &Key,
    plain: &[u8],
    addr: SocketAddr,
) {
    if key.seal(plain, nonces.next(), out) && socket.send_to(out, addr).is_ok() {
        shared.packets_out.fetch_add(1, Ordering::Relaxed);
        shared
            .bytes_out
            .fetch_add(u64::try_from(out.len()).unwrap_or(0), Ordering::Relaxed);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "a distance in blocks (at most 1000) fits a float"
)]
fn to_f32(v: f64) -> f32 {
    v as f32
}

/// An iterator with a known length.
struct Exact<I>(I, usize);

impl<I: Iterator> Iterator for Exact<I> {
    type Item = I::Item;
    fn next(&mut self) -> Option<I::Item> {
        let item = self.0.next()?;
        self.1 = self.1.saturating_sub(1);
        Some(item)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.1, Some(self.1))
    }
}

impl<I: Iterator> ExactSizeIterator for Exact<I> {}
