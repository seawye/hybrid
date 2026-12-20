//! The client side before play: handshake, status, and login with session-server
//! authentication, encryption and compression. Everything goes through the shared decoders and
//! the per-state frame limits (SEC-01, SEC-05).

use std::net::SocketAddr;
use std::sync::Arc;

use hybrid_net::{AuthResult, ConnectionGuard, is_valid_player_name};
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::{login, status};
use hybrid_protocol::sets::{ServerboundHandshake, ServerboundLogin, ServerboundStatus};
use hybrid_protocol::text::{Component, JsonComponent};
use hybrid_protocol::types::{GameProfile, RawBytes, Uuid};
use hybrid_protocol::{Error, State};
use tokio::net::TcpStream;
use tokio::time::Instant;

use crate::link::{self, Rx, Tx};
use crate::{CONTROL_QUEUE, Control, Online, Shared};

/// Why a connection ends.
#[derive(Debug)]
pub(crate) enum End {
    /// Malformed or unexpected input.
    Protocol(Error),
    /// The peer closed or a write failed.
    Closed,
    /// A deadline passed.
    Timeout,
    /// Disconnect with a message.
    Kick(Box<Component>),
    /// The client was sent a transfer packet and reconnects elsewhere.
    Transferred,
}

impl From<Error> for End {
    fn from(e: Error) -> Self {
        Self::Protocol(e)
    }
}

pub(crate) fn kick(text: impl Into<String>) -> End {
    End::Kick(Box::new(Component::text(text.into())))
}

fn kick_key(key: &str) -> End {
    End::Kick(Box::new(Component::translatable(key, vec![])))
}

/// The reason shown to the client for an end.
pub(crate) fn reason(end: End) -> Option<Component> {
    match end {
        End::Closed | End::Transferred => None,
        End::Kick(c) => Some(*c),
        End::Timeout => Some(Component::translatable("disconnect.timeout", vec![])),
        End::Protocol(_) => Some(Component::translatable(
            "disconnect.genericReason",
            vec![Component::text("Invalid packet")],
        )),
    }
}

/// Receives one packet before `deadline`.
async fn recv<T>(
    rx: &mut Rx,
    deadline: Instant,
    decode: fn(&[u8]) -> hybrid_protocol::Result<T>,
) -> Result<T, End> {
    loop {
        if let Some(frame) = rx.next_frame()? {
            return Ok(decode(frame)?);
        }
        match tokio::time::timeout_at(deadline, rx.fill()).await {
            Ok(true) => {}
            Ok(false) => return Err(End::Closed),
            Err(_) => return Err(End::Timeout),
        }
    }
}

/// The first protocol with the transfer packet (1.20.5).
const TRANSFER_SINCE: i32 = 766;

/// Removes the player from the table when the connection ends.
pub(crate) struct Registered {
    shared: Arc<Shared>,
    id: Uuid,
}

impl Drop for Registered {
    fn drop(&mut self) {
        if let Ok(mut players) = self.shared.players.lock() {
            players.remove(&self.id);
            self.shared.update_status(&players);
        }
    }
}

/// Runs one client connection to its end.
pub(crate) async fn handle(
    shared: Arc<Shared>,
    socket: TcpStream,
    addr: SocketAddr,
    guard: ConnectionGuard,
    read_ahead: Vec<u8>,
) {
    let (mut rx, tx) = link::split(socket, shared.config().compression_level);
    // Bytes that came with a PROXY protocol header.
    rx.decoder.push(&read_ahead);
    Box::pin(run(shared, rx, tx, addr, guard, None)).await;
}

/// Runs one virtual connection (a Bedrock player) to its end. `profile` is the identity the
/// frontend verified: the login skips encryption, the session server and compression, but
/// passes the proxy's limits.
pub(crate) async fn handle_virtual(
    shared: Arc<Shared>,
    from_client: tokio::sync::mpsc::Receiver<Vec<u8>>,
    to_client: tokio::sync::mpsc::Sender<Vec<u8>>,
    addr: SocketAddr,
    guard: ConnectionGuard,
    profile: GameProfile,
) {
    let (rx, tx) = link::virtual_link(from_client, to_client);
    Box::pin(run(shared, rx, tx, addr, guard, Some(profile))).await;
}

async fn run(
    shared: Arc<Shared>,
    mut rx: Rx,
    mut tx: Tx,
    addr: SocketAddr,
    mut guard: ConnectionGuard,
    vouched: Option<GameProfile>,
) {
    let timeout = shared.config().limits.read_timeout;
    let mut state = State::Handshake;
    // A full pending pool may give this connection's place to a newcomer.
    let r = tokio::select! {
        r = pre_play(&shared, &mut rx, &mut tx, addr, &mut state, vouched) => r,
        () = guard.evicted() => return,
    };
    let (profile, host, registered, control) = match r {
        Ok(Some(v)) => v,
        Ok(None) => return,
        Err(end) => {
            if let End::Protocol(e) = &end {
                log::debug!("{addr}: protocol error in {state:?}: {e}");
            }
            if state == State::Login
                && let Some(reason) = reason(end)
                && tx
                    .send(&login::LoginDisconnect {
                        reason: JsonComponent(reason),
                    })
                    .is_ok()
            {
                let _ = tx.flush(timeout).await;
            }
            return;
        }
    };
    guard.joined();
    log::info!("{} ({}) connected from {addr}", profile.name, profile.id);
    crate::session::run(
        shared,
        rx,
        tx,
        profile,
        addr.ip(),
        host,
        registered,
        control,
    )
    .await;
    drop(guard);
}

type Joined = (
    GameProfile,
    String,
    Registered,
    tokio::sync::mpsc::Receiver<Control>,
);

async fn pre_play(
    shared: &Arc<Shared>,
    rx: &mut Rx,
    tx: &mut Tx,
    addr: SocketAddr,
    state: &mut State,
    vouched: Option<GameProfile>,
) -> Result<Option<Joined>, End> {
    let config = shared.config();
    let limits = &config.limits;
    let deadline = Instant::now()
        .checked_add(limits.login_timeout)
        .unwrap_or_else(Instant::now);
    let flush = limits.read_timeout;
    let ServerboundHandshake::Intention(hs) =
        recv(rx, deadline, ServerboundHandshake::decode).await?;
    // Forge and similar clients append data after a NUL; a trailing dot is a FQDN.
    let address = hs
        .host
        .split('\0')
        .next()
        .unwrap_or_default()
        .trim_end_matches('.');
    let host = address.to_ascii_lowercase();
    // Where the client reconnects to after a transfer: the address it used.
    let transfer_to = (hs.protocol_version >= TRANSFER_SINCE && vouched.is_none())
        .then(|| (Arc::from(address), hs.port));
    if hs.intent == Intent::Status {
        *state = State::Status;
        answer_status(shared, rx, tx, deadline, &host, hs.protocol_version).await?;
        return Ok(None);
    }
    *state = State::Login;
    rx.set_state(State::Login);
    if hs.protocol_version != hybrid_protocol::PROTOCOL_VERSION
        && let Some(adapter) = config
            .multiversion
            .adapter(hs.protocol_version, State::Login)
    {
        // An older client: its packets are translated on this side, backends see the current
        // version only.
        let (serverbound, clientbound) = adapter.split();
        rx.adapter = Some(serverbound);
        tx.adapter = Some(clientbound);
    } else if hs.protocol_version != hybrid_protocol::PROTOCOL_VERSION {
        let key = if hs.protocol_version < hybrid_protocol::PROTOCOL_VERSION {
            "multiplayer.disconnect.outdated_client"
        } else {
            "multiplayer.disconnect.incompatible"
        };
        return Err(End::Kick(Box::new(Component::translatable(
            key,
            vec![Component::text(hybrid_protocol::VERSION_ID)],
        ))));
    }
    // A player the previous proxy process moves here (`proxy upgrade`) just logged in there.
    let handed_over = hs.intent == Intent::Transfer && shared.handover.expects(addr.ip());
    if hs.intent == Intent::Transfer && !config.accepts_transfers && !handed_over {
        return Err(kick_key("multiplayer.disconnect.transfers_disabled"));
    }
    if !handed_over && !shared.login_allowed(addr.ip()) {
        return Err(kick(
            "Connection throttled! Please wait before reconnecting.",
        ));
    }

    let ServerboundLogin::Hello(hello) = recv(rx, deadline, ServerboundLogin::decode).await? else {
        return Err(Error::Invalid("expected login hello").into());
    };
    let is_virtual = vouched.is_some();
    let profile = if let Some(profile) = vouched {
        // The frontend logs in with the name it vouches for.
        if hello.name != profile.name {
            return Err(kick_key("multiplayer.disconnect.invalid_player_data"));
        }
        profile
    } else if !is_valid_player_name(&hello.name) {
        return Err(kick_key("multiplayer.disconnect.invalid_player_data"));
    } else if shared.keys.is_some()
        && config.online_mode
        && rx
            .adapter
            .as_ref()
            .is_some_and(|a| !a.version().has_key_exchange())
    {
        let ip = config.prevent_client_proxy_connections.then(|| addr.ip());
        legacy_login(shared, rx, tx, (flush, deadline), hello.name, ip).await?
    } else if shared.keys.is_some() && config.online_mode {
        let ip = config.prevent_client_proxy_connections.then(|| addr.ip());
        key_exchange_login(shared, rx, tx, (flush, deadline), hello.name, ip).await?
    } else {
        GameProfile {
            id: Uuid::offline(&hello.name),
            name: hello.name,
            properties: Vec::new(),
        }
    };

    let (control, orders) = tokio::sync::mpsc::channel(CONTROL_QUEUE);
    if config.kick_existing_players {
        replace_existing(shared, &profile, deadline).await;
    }
    let registered = {
        let Ok(mut players) = shared.players.lock() else {
            return Err(End::Closed);
        };
        if players.contains_key(&profile.id) {
            return Err(kick("You are already connected to this proxy."));
        }
        players.insert(
            profile.id,
            Online {
                name: profile.name.clone(),
                server: None,
                address: addr,
                control,
                transfer_to,
            },
        );
        shared.update_status(&players);
        Registered {
            shared: Arc::clone(shared),
            id: profile.id,
        }
    };

    let threshold = config.compression_threshold;
    // 26.4: both ends turn compression on after `login_acknowledged`.
    let compress = threshold >= 0 && !is_virtual;
    // Clients of versions before 26.4 turn compression on as soon as the threshold arrives.
    let early = compress
        && rx
            .adapter
            .as_ref()
            .is_some_and(|a| !a.version().has_key_exchange());
    if compress {
        tx.send(&login::SetupCompression { threshold })?;
    }
    if early {
        tx.encoder.set_compression(threshold);
        rx.decoder.set_compression(threshold);
    }
    tx.send(&login::LoginFinished {
        profile: profile.clone(),
        session_id: shared.session_id,
        options: if compress {
            login::options::COMPRESSION
        } else {
            0
        },
    })?;
    tx.flush(flush).await.map_err(|_| End::Closed)?;
    let ServerboundLogin::LoginAcknowledged(_) =
        recv(rx, deadline, ServerboundLogin::decode).await?
    else {
        return Err(Error::Invalid("unexpected login packet").into());
    };
    if compress && !early {
        tx.encoder.set_compression(threshold);
        rx.decoder.set_compression(threshold);
    }
    *state = State::Configuration;
    rx.set_state(State::Configuration);
    Ok(Some((profile, host, registered, orders)))
}

/// Answers a status request and its ping.
async fn answer_status(
    shared: &Arc<Shared>,
    rx: &mut Rx,
    tx: &mut Tx,
    deadline: Instant,
    host: &str,
    protocol_version: i32,
) -> Result<(), End> {
    let config = shared.config();
    let flush = config.limits.read_timeout;
    rx.set_state(State::Status);
    let ServerboundStatus::StatusRequest(_) = recv(rx, deadline, ServerboundStatus::decode).await?
    else {
        return Err(Error::Invalid("expected status request").into());
    };
    let json = shared.status_json(host).await;
    // Clients of an accepted older version see the proxy as compatible.
    let json = if protocol_version != hybrid_protocol::PROTOCOL_VERSION
        && config.multiversion.version(protocol_version).is_some()
    {
        hybrid_multiversion::status_json(&json, protocol_version)
    } else {
        json.to_string()
    };
    tx.send(&status::StatusResponse { json })?;
    tx.flush(flush).await.map_err(|_| End::Closed)?;
    if let ServerboundStatus::PingRequest(p) = recv(rx, deadline, ServerboundStatus::decode).await?
    {
        tx.send(&status::PongResponse { time: p.time })?;
        tx.flush(flush).await.map_err(|_| End::Closed)?;
    }
    Ok(())
}

/// `kick-existing-players`: disconnects the player's earlier connection and waits (until
/// `deadline`) for it to leave the player table.
async fn replace_existing(shared: &Shared, profile: &GameProfile, deadline: Instant) {
    let old = shared
        .players
        .lock()
        .ok()
        .and_then(|players| players.get(&profile.id).map(|p| p.control.clone()));
    let Some(old) = old else {
        return;
    };
    let reason = Component::translatable("multiplayer.disconnect.duplicate_login", vec![]);
    if !matches!(
        tokio::time::timeout_at(deadline, old.send(Control::Kick(reason))).await,
        Ok(Ok(()))
    ) {
        return;
    }
    while Instant::now() < deadline
        && shared
            .players
            .lock()
            .is_ok_and(|players| players.contains_key(&profile.id))
    {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// The 26.4 login of an online-mode server: the key exchange, the session join, then
/// encryption once the client applied it.
async fn key_exchange_login(
    shared: &Arc<Shared>,
    rx: &mut Rx,
    tx: &mut Tx,
    (flush, deadline): (std::time::Duration, Instant),
    name: String,
    ip: Option<std::net::IpAddr>,
) -> Result<GameProfile, End> {
    // 26.4 key exchange (see `hybrid_net`'s login): X25519, the client's integrity
    // proof, the session join, then encryption once the client applied it.
    // The exchange is bound to the client's protocol number (a translated 26.4 client's).
    let protocol = rx
        .adapter
        .as_ref()
        .map_or(hybrid_protocol::PROTOCOL_VERSION, |a| {
            a.version().protocol
        });
    let exchange = hybrid_protocol::session::Exchange::server(protocol, true)
        .map_err(|_| Error::Invalid("key exchange"))?;
    tx.send(&login::KeyRequest {
        salt: exchange.salt(),
        server_id: hybrid_protocol::session::SERVER_NAME.to_owned(),
        server_key: RawBytes(exchange.public_key().to_vec()),
        should_authenticate: true,
    })?;
    tx.flush(flush).await.map_err(|_| End::Closed)?;
    let ServerboundLogin::Key(key) = recv(rx, deadline, ServerboundLogin::decode).await? else {
        return Err(Error::Invalid("expected key").into());
    };
    let session = exchange
        .finish(&key.client_key.0, &name)
        .map_err(|_| Error::Invalid("client key"))?;
    if !session.verify_integrity(&key.signature.0) {
        return Err(Error::Invalid("key signature").into());
    }
    let hash = session.auth_digest();
    let profile = authenticate(shared, name, hash, ip, deadline).await?;
    tx.send(&login::ApplyOptions {
        options: login::options::ENCRYPTION,
    })?;
    tx.flush(flush).await.map_err(|_| End::Closed)?;
    let ServerboundLogin::OptionsApplied(_) = recv(rx, deadline, ServerboundLogin::decode).await?
    else {
        return Err(Error::Invalid("expected options_applied").into());
    };
    let (s2c, c2s) = session.ivs();
    rx.decoder
        .enable_encryption_iv(session.client_to_server(), &c2s);
    tx.encoder
        .enable_encryption_iv(session.server_to_client(), &s2c);
    Ok(profile)
}

/// The online-mode login before 26.4 for clients of older versions: RSA key exchange, the
/// session server join with the server hash, encryption at once.
async fn legacy_login(
    shared: &Arc<Shared>,
    rx: &mut Rx,
    tx: &mut Tx,
    (flush, deadline): (std::time::Duration, Instant),
    name: String,
    ip: Option<std::net::IpAddr>,
) -> Result<GameProfile, End> {
    let keys = shared.keys.as_ref().ok_or(Error::Invalid("key pair"))?;
    let challenge: [u8; 4] = hybrid_net::rand_bytes();
    tx.send(&login::LegacyEncryptionRequest {
        server_id: String::new(),
        public_key: RawBytes(keys.public_der().to_vec()),
        challenge: RawBytes(challenge.to_vec()),
        should_authenticate: true,
    })?;
    tx.flush(flush).await.map_err(|_| End::Closed)?;
    let key = recv(rx, deadline, login::LegacyKey::decode_packet).await?;
    // RSA off the I/O threads, bounded in number and by the login deadline.
    let rsa = Arc::clone(shared);
    let secret = hybrid_net::off_io(&shared.rsa_permits, Some(deadline), move || {
        let keys = rsa.keys.as_ref().ok_or("key pair")?;
        keys.decrypt_response(&key.shared_secret.0, &key.challenge.0, &challenge)
    })
    .await
    .ok_or(End::Timeout)?
    .map_err(Error::Invalid)?;
    rx.decoder.enable_encryption(&secret);
    tx.encoder.enable_encryption(&secret);
    let hash = hybrid_net::server_hash("", &secret, keys.public_der());
    authenticate(shared, name, hash, ip, deadline).await
}

async fn authenticate(
    shared: &Arc<Shared>,
    name: String,
    hash: String,
    ip: Option<std::net::IpAddr>,
    deadline: Instant,
) -> Result<GameProfile, End> {
    let _permit = tokio::time::timeout_at(deadline, shared.auth_permits.acquire())
        .await
        .map_err(|_| End::Timeout)?
        .map_err(|_| End::Closed)?;
    let auth = Arc::clone(&shared.authenticator);
    let task = tokio::task::spawn_blocking(move || {
        let r = auth.authenticate(&name, &hash, ip);
        (name, r)
    });
    let (name, result) = task.await.map_err(|_| End::Closed)?;
    match result {
        AuthResult::Verified(p) if p.name.eq_ignore_ascii_case(&name) => Ok(p),
        AuthResult::Verified(_) | AuthResult::Unverified => {
            Err(kick_key("multiplayer.disconnect.unverified_username"))
        }
        AuthResult::Unavailable => Err(kick_key("multiplayer.disconnect.authservers_down")),
    }
}
