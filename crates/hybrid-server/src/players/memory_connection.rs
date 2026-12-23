//! A player's connection without a client: the players plugins place themselves
//! (`hybrid.fakeplayers`, Paper's `placeNewPlayer` with a plugin's own connection). What
//! the server sends is dropped. Serverbound packets come from whoever holds the player
//! ([`PacketSink::inject`]) and go into the player's queue like a client's, so the world checks
//! them the same way. With `answer_teleports` the connection accepts each teleport at once at
//! the position it leads to, as a client does, and keeps that position from the moves fed in,
//! so relative teleports resolve as on a client. That is its only answer: a player without a
//! client loads its chunks all at once (a memory connection) and has no keep-alive to answer.
//! The motion of the player's own entity (its id from `login`, as a client knows it) is kept
//! for whoever holds the player ([`PacketSink::take_kept`]): on Paper the plugin's
//! connection gets these packets and moves its player by them.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_abi::fakeplayers::fake_player_limits::KEPT_PACKETS;
use hybrid_game::player::PacketSink;
use hybrid_protocol::packets::play::clientbound::relative;
use hybrid_protocol::packets::play::clientbound::{
    AddEntityMotion, Login, PlayerPosition, SetEntityMotion,
};
use hybrid_protocol::packets::play::serverbound::AcceptTeleportation;
use hybrid_protocol::sets::{ClientboundPlay, ServerboundPlay};
use hybrid_protocol::tap::packet_id;
use hybrid_protocol::{Inbound, InboundReceiver, InboundSender, Packet, Reader, SharedPacket};

/// Where the client stands, as it last told the server or was teleported.
#[derive(Clone, Copy, Debug, Default)]
struct ClientPos {
    x: f64,
    y: f64,
    z: f64,
    y_rot: f32,
    x_rot: f32,
}

/// The packets of the player's own motion, kept until they are taken.
#[derive(Debug, Default)]
struct Kept {
    /// The player's entity id (`login`); none kept before it.
    entity_id: Option<i32>,
    packets: VecDeque<Vec<u8>>,
}

/// A connection without a client.
pub(crate) struct MemoryConnection {
    inbound: InboundSender,
    seq: AtomicU64,
    closed: AtomicBool,
    answer_teleports: bool,
    pos: Mutex<ClientPos>,
    kept: Mutex<Kept>,
}

impl MemoryConnection {
    /// A connection and the receiving end of its player's packet queue (at most `max` wait).
    pub(crate) fn new(
        max: usize,
        answer_teleports: bool,
    ) -> (Arc<MemoryConnection>, InboundReceiver) {
        let (inbound, receiver) = hybrid_protocol::inbound_queue(max);
        let connection = MemoryConnection {
            inbound,
            seq: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            answer_teleports,
            pos: Mutex::new(ClientPos::default()),
            kept: Mutex::new(Kept::default()),
        };
        (Arc::new(connection), receiver)
    }

    /// Queues a packet as the client's; false when the queue is full or gone.
    pub(crate) fn queue(&self, packet: ServerboundPlay) -> bool {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        self.inbound.try_send(Inbound { seq, packet })
    }

    /// `ClientPacketListener.handleMovePlayer`: moves to where the teleport leads and accepts it.
    fn teleported(&self, teleport: &PlayerPosition) {
        let change = &teleport.change;
        let bits = teleport.relatives;
        let flag = |bit: i32| bits & bit != 0;
        let reached = {
            let mut pos = self.pos.lock().unwrap_or_else(PoisonError::into_inner);
            let axis =
                |bit: i32, base: f64, value: f64| if flag(bit) { base + value } else { value };
            let angle =
                |bit: i32, base: f32, value: f32| if flag(bit) { base + value } else { value };
            *pos = ClientPos {
                x: axis(relative::X, pos.x, change.position.x),
                y: axis(relative::Y, pos.y, change.position.y),
                z: axis(relative::Z, pos.z, change.position.z),
                y_rot: angle(relative::Y_ROT, pos.y_rot, change.y_rot),
                x_rot: angle(relative::X_ROT, pos.x_rot, change.x_rot).clamp(-90.0, 90.0),
            };
            *pos
        };
        self.queue(ServerboundPlay::AcceptTeleportation(AcceptTeleportation {
            id: teleport.teleport_id,
            x: reached.x,
            y: reached.y,
            z: reached.z,
            y_rot: reached.y_rot,
            x_rot: reached.x_rot,
        }));
    }

    /// Keeps `body` when it is the motion of the player's own entity (at most
    /// [`KEPT_PACKETS`], the oldest go first).
    fn keep(&self, id: Option<i32>, body: &[u8]) {
        if id != Some(SetEntityMotion::ID) && id != Some(AddEntityMotion::ID) {
            return;
        }
        // Both start with the packet id and the entity id.
        let mut reader = Reader::new(body);
        let Ok(entity) = reader.varint().and_then(|_| reader.varint()) else {
            return;
        };
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.entity_id != Some(entity) {
            return;
        }
        if kept.packets.len() >= KEPT_PACKETS as usize {
            kept.packets.pop_front();
        }
        kept.packets.push_back(body.to_vec());
    }

    /// Keeps the position of a move fed in.
    fn moved(&self, packet: &ServerboundPlay) {
        let mut pos = self.pos.lock().unwrap_or_else(PoisonError::into_inner);
        match packet {
            ServerboundPlay::MovePlayerPos(p) => (pos.x, pos.y, pos.z) = (p.x, p.y, p.z),
            ServerboundPlay::MovePlayerPosRot(p) => {
                *pos = ClientPos {
                    x: p.x,
                    y: p.y,
                    z: p.z,
                    y_rot: p.y_rot,
                    x_rot: p.x_rot,
                };
            }
            ServerboundPlay::MovePlayerRot(p) => (pos.y_rot, pos.x_rot) = (p.y_rot, p.x_rot),
            _ => {}
        }
    }
}

impl PacketSink for MemoryConnection {
    fn send_body(&self, body: Vec<u8>) -> bool {
        if self.is_closed() {
            return false;
        }
        if self.answer_teleports
            && packet_id(&body) == Some(PlayerPosition::ID)
            && let Ok(ClientboundPlay::PlayerPosition(teleport)) = ClientboundPlay::decode(&body)
        {
            self.teleported(&teleport);
        }
        self.keep(packet_id(&body), &body);
        true
    }

    fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
        if self.is_closed() {
            return false;
        }
        self.keep(packet.id(), packet.body());
        true
    }

    fn send_login(&self, body: Vec<u8>) -> bool {
        if let Ok(ClientboundPlay::Login(Login { entity_id, .. })) = ClientboundPlay::decode(&body)
        {
            self.kept
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entity_id = Some(entity_id);
        }
        self.send_body(body)
    }

    fn inject(&self, body: Vec<u8>, _skip_listeners: bool) -> bool {
        if self.is_closed() {
            return false;
        }
        match ServerboundPlay::decode(&body) {
            // The network answers these for a client; nobody waits for them here.
            Ok(ServerboundPlay::KeepAlive(_) | ServerboundPlay::Unhandled { .. }) => true,
            Ok(packet) => {
                self.moved(&packet);
                self.queue(packet)
            }
            Err(_) => false,
        }
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// The oldest kept packet body of the player's own motion; `None` when none is left.
    fn take_kept(&self) -> Option<Vec<u8>> {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .packets
            .pop_front()
    }

    fn latency_ms(&self) -> u32 {
        0
    }
}
