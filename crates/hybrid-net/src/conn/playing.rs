//! The play read loop, and the way back to configuration when the world sends the player there
//! (Vanilla's `switchToConfig`).

use super::{Conn, End, Result, exceeded_rate, kick};
use crate::outbound::Session;
use crate::player::{Injected, Joined};
use hybrid_protocol::State;
use hybrid_protocol::packets::common::ClientInfo;
use hybrid_protocol::packets::play;
use hybrid_protocol::sets::ServerboundPlay;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::GameProfile;
use hybrid_protocol::{Inbound, InboundSender, Offer, Packet, Reader};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::time::Instant;

/// How often an operator's burst that filled the inbound queue looks for room again: half a
/// tick, so the world never waits for it.
const QUEUE_RETRY: std::time::Duration = std::time::Duration::from_millis(25);

/// Only a valid position dropped by a play listener can leave a flying client out of sync.
/// Never pass the rejected coordinates to the world.
pub(super) fn note_drop(play: Option<&InboundSender>, body: &[u8]) {
    use play::serverbound::{MovePlayerPos, MovePlayerPosRot};
    if let Some(tx) = play
        && matches!(
            Reader::new(body).varint(),
            Ok(MovePlayerPos::ID | MovePlayerPosRot::ID)
        )
        && ServerboundPlay::decode(body).is_ok()
    {
        tx.position_dropped();
    }
}

impl Conn {
    /// Play, and back through configuration into play as often as the world sends the player
    /// back ([`crate::Outbound::start_configuration`]).
    pub(super) async fn play_on(
        &mut self,
        profile: GameProfile,
        mut info: ClientInfo,
        login_overridden: bool,
        mut transferred: bool,
    ) -> Result<()> {
        loop {
            info = self
                .play(profile.clone(), info, login_overridden, transferred)
                .await?;
            // The client does not send its information again.
            info = self.configure(&profile, Some(info), true).await?;
            transferred = false;
        }
    }

    /// The player in play: its packets go to the world until the world ends the session and
    /// the client acknowledges `start_configuration`; then returns its information.
    async fn play(
        &mut self,
        profile: GameProfile,
        client_info: ClientInfo,
        login_overridden: bool,
        transferred: bool,
    ) -> Result<ClientInfo> {
        self.enter(State::Play, None);
        if self.joined.is_none() {
            self.shared.in_play.fetch_add(1, Ordering::AcqRel);
            self.ending = Some(self.shared.ending.enter());
        }
        self.joined = Some((Instant::now(), profile.name.clone()));
        self.joined_with = Some(Box::new((profile.clone(), client_info.clone())));
        self.sessions = self.sessions.wrapping_add(1).max(1);
        let (outbound, session) = self.out.session(self.sessions, Arc::clone(&self.holds));
        self.session = Some(Arc::clone(&session));
        let (tx, rx) = hybrid_protocol::inbound_queue(self.shared.config.max_inbound_packets);
        let joined = Joined {
            profile,
            client_info: client_info.clone(),
            address: self.addr,
            is_virtual: self.vouched.is_some(),
            memory: self.memory,
            inbound: rx,
            outbound,
            latency: self.keepalive.latency.clone(),
            details: Arc::clone(&self.details),
            injector: self
                .injected
                .as_ref()
                .map(Injected::injector)
                .unwrap_or_default(),
            login_overridden,
            transferred,
        };
        if self.shared.joins.try_send(joined).is_err() {
            return Err(kick(Component::translatable(
                "multiplayer.disconnect.server_full",
                vec![],
            )));
        }
        self.shared.wake_server();
        if let Some(g) = self.guard.as_mut() {
            g.joined();
        }
        let mut seq: u64 = 0;
        // A play ping is handled here, independently of the world. Avoid holding
        // its response until the next tick, but coalesce bursts on this connection.
        let mut next_ping_flush = Instant::now();
        // What the client said about the plugins' packs before: their event needs the player.
        for (id, action) in self.packs.take_answers() {
            seq = seq.wrapping_add(1);
            let packet =
                ServerboundPlay::ResourcePack(play::serverbound::ResourcePack { id, action });
            self.queue(&tx, &session, Inbound { seq, packet }).await?;
        }
        loop {
            let Some(packet) = self
                .recv_or_released(ServerboundPlay::decode, Some(&tx))
                .await?
            else {
                continue;
            };
            if self.out.is_closed() {
                return Err(End::Closed(None));
            }
            if session.has_ended() {
                // `shouldHandleMessage` after `switchToConfig`: only the acknowledgement; the
                // world took the player out already.
                match packet {
                    ServerboundPlay::ConfigurationAcknowledged(_) => {
                        self.session = None;
                        return Ok(client_info);
                    }
                    ServerboundPlay::KeepAlive(k)
                        if self.keepalive.pending.is_some_and(|(id, _)| id == k.id) =>
                    {
                        self.keepalive_answer(k.id)?;
                    }
                    _ => {}
                }
                continue;
            }
            match packet {
                ServerboundPlay::KeepAlive(k) => self.keepalive_answer(k.id)?,
                // `handlePingRequest` answers on the network thread, like Vanilla.
                ServerboundPlay::PingRequest(p) => {
                    let sent = self
                        .out
                        .send(&play::clientbound::PongResponse { time: p.time });
                    let now = Instant::now();
                    if sent && now >= next_ping_flush {
                        // Use the ordinary writer and tick gate, preserving FIFO order,
                        // packet listeners and backpressure. Only the wakeup is limited.
                        self.out.flush();
                        next_ping_flush = now + std::time::Duration::from_millis(50);
                    }
                }
                ServerboundPlay::Unhandled { .. } => {}
                packet => {
                    // Resource pack statuses are answered here; the world still gets them
                    // for the plugins' resource pack events.
                    if let ServerboundPlay::ResourcePack(p) = &packet {
                        self.resource_pack_answer(p.id, p.action)?;
                    }
                    seq = seq.wrapping_add(1);
                    self.queue(&tx, &session, Inbound { seq, packet }).await?;
                }
            }
        }
    }

    /// Queues a packet for the world. A full queue means the world is not draining this
    /// connection fast enough (SEC-17): a player is kicked, an operator's burst (a schematic
    /// pasted with commands) waits until the world took packets, so nothing is lost or
    /// reordered and the queue stays bounded. A packet arriving after the world dropped the
    /// queue is not handled.
    async fn queue(
        &mut self,
        tx: &InboundSender,
        session: &Session,
        mut inbound: Inbound,
    ) -> Result<()> {
        loop {
            match tx.offer(inbound) {
                Offer::Queued => return Ok(()),
                Offer::Full(back) if self.details.rate_exempt() => {
                    inbound = back;
                    tokio::time::sleep(QUEUE_RETRY).await;
                    if self.out.is_closed() {
                        return Err(End::Closed(None));
                    }
                    // The world took the player out: it handles no more of its packets.
                    if session.has_ended() {
                        return Ok(());
                    }
                }
                // The world took the player out (it drops the queue before it ends the
                // session or closes the connection, `waitingForSwitchToConfig`): like
                // Vanilla's `shouldHandleMessage`, the packet is not handled. Not the client
                // sending too much.
                Offer::Closed => return Ok(()),
                Offer::Full(_) => {
                    log::warn!(
                        "{} sent more packets than the server handles: {} wait",
                        self.who(),
                        self.shared.config.max_inbound_packets
                    );
                    return Err(exceeded_rate());
                }
            }
        }
    }

    /// Whether the world ended the player's play session: the client is sent back to
    /// configuration and gets no play keepalives any more.
    pub(super) fn back_to_configuration(&self) -> bool {
        self.state == State::Play && self.session.as_ref().is_some_and(|s| s.has_ended())
    }
}
