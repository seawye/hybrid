//! A connection's part of a handover ([`crate::handover`]): detaching a player between two
//! packets in the stopping process, and putting it back through the configuration phase in
//! the new one.

use super::{Conn, End, Result, Source, kick, login_answer};
use crate::Shared;
use crate::handover::Handed;
use crate::outbound::Out;
use hybrid_protocol::State;
use hybrid_protocol::frame::FrameDecoder;
use hybrid_protocol::packets::common::ClientInfo;
use hybrid_protocol::packets::play;
use hybrid_protocol::sets::ServerboundPlay;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::GameProfile;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

/// The longest a handed-over player waits for the new server to admit it (its start). The
/// client gets keepalives meanwhile, so it does not time out.
const ADOPT_TIMEOUT: Duration = Duration::from_secs(300);
/// The longest the stopping process waits for a connection's writer to give its socket back.
const DETACH_TIMEOUT: Duration = Duration::from_secs(4);

/// What the previous process knew about a handed-over player.
#[derive(Debug)]
pub(crate) struct Adopted {
    profile: GameProfile,
    info: ClientInfo,
    protocol: i32,
    brand: Option<String>,
    virtual_host: Option<String>,
    /// Unix milliseconds at which the old server stopped serving the player.
    started: u64,
    /// Counts the player in [`Shared::adopting`] until it joined or left.
    adopting: Adopting,
}

/// One player in [`Shared::adopting`].
struct Adopting(Arc<Shared>);

impl std::fmt::Debug for Adopting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Adopting")
    }
}

impl Adopting {
    fn new(shared: &Arc<Shared>) -> Self {
        shared.adopting.fetch_add(1, Ordering::AcqRel);
        Adopting(Arc::clone(shared))
    }
}

impl Drop for Adopting {
    fn drop(&mut self) {
        self.0.adopting.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Unix milliseconds now.
pub(crate) fn unix_millis() -> u64 {
    hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Resolves once the server hands its connections over.
pub(super) async fn detaching(detach: &mut watch::Receiver<Option<Component>>) {
    loop {
        if detach.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
        if detach.borrow().is_some() {
            return;
        }
    }
}

/// Takes over a connection the previous server process handed over: its writer continues the
/// stream, its reader the bytes and cipher where the old one stopped. Runs in the network's
/// runtime.
pub(crate) fn adopt(shared: &Arc<Shared>, handed: Handed, started: u64) {
    let Handed {
        stream,
        profile,
        address,
        protocol,
        info,
        brand,
        standing,
        client_version,
        threshold,
        read_cipher,
        write_cipher,
        pending,
        virtual_host,
    } = handed;
    let socket = stream
        .set_nonblocking(true)
        .and_then(|()| hybrid_platform::net::TcpStream::from_std(stream));
    let socket = match socket {
        Ok(socket) => socket,
        Err(e) => {
            log::warn!("Cannot take over the connection of {}: {e}", profile.name);
            return;
        }
    };
    let guard = shared.limiter.admit_joined();
    let (read, out) = crate::open_tcp(shared, socket, address, guard.slot());
    out.control(Out::Compression(threshold));
    if let Some(state) = write_cipher {
        out.control(Out::Resume(Box::new(state)));
    }
    let deadline = tokio::time::Instant::now().checked_add(shared.config.status_timeout);
    let mut conn = Conn::tcp(Arc::clone(shared), address, read, out, guard, deadline);
    if let Source::Tcp { decoder, .. } = &mut conn.source {
        **decoder = FrameDecoder::resume(read_cipher.as_ref(), threshold, &pending);
    }
    conn.standing = standing;
    conn.client_version = client_version;
    conn.adopted = Some(Box::new(Adopted {
        profile,
        info,
        protocol,
        brand,
        virtual_host,
        started,
        adopting: Adopting::new(shared),
    }));
    tokio::spawn(conn.run());
}

impl Conn {
    /// Ends a connection for a handover: a player in play is detached into
    /// [`Shared::handed`], any other connection kicked. Passes other ends on.
    pub(super) async fn hand_over(&mut self, end: Result<()>) -> Result<()> {
        let end = match end {
            Err(End::Detach) => self.detach_now().await,
            end => end,
        };
        if self.joined.is_some() {
            self.shared.in_play.fetch_sub(1, Ordering::AcqRel);
        }
        end
    }

    async fn detach_now(&mut self) -> Result<()> {
        let message = self
            .detach
            .borrow()
            .clone()
            .unwrap_or_else(|| Component::text(""));
        // A client on its way back to configuration cannot be resumed in play.
        let detachable = self.state == State::Play
            && !self.back_to_configuration()
            && matches!(self.source, Source::Tcp { .. })
            && self.joined_with.is_some();
        match self.state {
            State::Handshake | State::Status => return Err(End::Done),
            _ if !detachable => return Err(End::Kick(Box::new(message))),
            _ => {}
        }
        let Some(written) = self.out.detach() else {
            return Err(End::Closed(None));
        };
        let Ok(Ok(written)) = tokio::time::timeout(DETACH_TIMEOUT, written).await else {
            return Err(End::Closed(None));
        };
        let closed = Source::Virtual {
            rx: mpsc::channel(1).1,
            max: 0,
        };
        let (Source::Tcp { read, decoder, .. }, Some(joined)) = (
            std::mem::replace(&mut self.source, closed),
            self.joined_with.take(),
        ) else {
            return Err(End::Closed(None));
        };
        let stream = read
            .reunite(written.socket)
            .map_err(|_| End::Closed(None))?
            .into_std()
            .map_err(|e| End::Closed(Some(e.kind())))?;
        let (profile, info) = *joined;
        let threshold = self
            .out
            .threshold()
            .map_or(-1, |t| i32::try_from(t).unwrap_or(i32::MAX));
        let handed = Handed {
            stream,
            profile,
            address: self.addr,
            protocol: self.details.protocol(),
            info,
            brand: self.details.brand().map(str::to_owned),
            standing: self.standing,
            client_version: self.client_version,
            threshold,
            read_cipher: decoder.cipher_state(),
            write_cipher: written.cipher,
            pending: decoder.pending().to_vec(),
            virtual_host: self.details.handshake_host().map(str::to_owned),
        };
        self.shared
            .handed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(handed);
        Err(End::Done)
    }

    /// A handed-over player: in play while the new server starts (keepalives keep the client
    /// waiting), then admitted like a login, sent back to the configuration phase and joined
    /// again.
    pub(super) async fn resume(&mut self, adopted: Adopted) -> Result<()> {
        let Adopted {
            profile,
            info,
            protocol,
            brand,
            virtual_host,
            started,
            adopting,
        } = adopted;
        self.details.set_protocol(protocol);
        if let Some(brand) = &brand {
            self.details.set_brand(brand);
        }
        if let Some((host, port)) = virtual_host
            .as_deref()
            .and_then(|h| h.rsplit_once(':'))
            .and_then(|(host, port)| Some((host, port.parse().ok()?)))
        {
            self.details.set_virtual_host(host, port);
        }
        self.peer.player = profile.id.0;
        self.peer.address = Some(self.addr);
        self.out.control(Out::Player(profile.id.0, self.addr));
        if protocol != hybrid_protocol::PROTOCOL_VERSION {
            let Some(adapter) = self
                .shared
                .config
                .multiversion
                .adapter(protocol, State::Play)
            else {
                return Err(kick(Component::translatable(
                    "multiplayer.disconnect.incompatible",
                    vec![Component::text(hybrid_protocol::VERSION_ID)],
                )));
            };
            self.install_adapter(adapter);
        }
        self.enter(State::Play, Some(ADOPT_TIMEOUT));
        // The client is in play already and heard nothing since the old process stopped: a
        // keepalive at once, then every interval, so it does not time out while this server
        // starts.
        self.keepalive.login_mark = None;
        self.keepalive.next = tokio::time::Instant::now();
        let (id, name) = (profile.id, profile.name.clone());
        let mut verdict = self.login_check(profile)?;
        let (overridden, changed) = loop {
            tokio::select! {
                v = &mut verdict => break login_answer(v)?,
                packet = self.recv(ServerboundPlay::decode) => self.waiting(&packet?)?,
            }
        };
        // The client plays as who it is already: a plugin's profile only brings its properties.
        let profile = GameProfile {
            id,
            name,
            properties: changed.properties,
        };
        // A play keepalive after `start_configuration` would reach the client in configuration.
        self.keepalive.enabled = false;
        self.keepalive.pending = None;
        self.deadline =
            tokio::time::Instant::now().checked_add(self.shared.config.configuration_timeout);
        self.out.send(&play::clientbound::StartConfiguration);
        loop {
            match self.recv(ServerboundPlay::decode).await? {
                ServerboundPlay::ConfigurationAcknowledged(_) => break,
                packet => self.rate(packet.cost())?,
            }
        }
        // The client does not send its information again.
        let info = self.configure(&profile, Some(info), false).await?;
        self.details
            .set_resumed(Duration::from_millis(unix_millis().saturating_sub(started)));
        drop(adopting);
        self.play_on(profile, info, overridden, false).await
    }

    /// A play packet of a handed-over player before it is sent back to configuration: only
    /// counted, but the answer to the new process's keepalive (an answer to the old one's is
    /// no error).
    fn waiting(&mut self, packet: &ServerboundPlay) -> Result<()> {
        self.rate(packet.cost())?;
        if let ServerboundPlay::KeepAlive(k) = packet
            && self.keepalive.pending.is_some_and(|(id, _)| id == k.id)
        {
            self.keepalive_answer(k.id)?;
        }
        Ok(())
    }
}
