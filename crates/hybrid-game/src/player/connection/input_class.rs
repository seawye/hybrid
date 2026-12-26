//! Which waiting packets can fire plugin events ([`class_of`]): the server handles a world's
//! input in the joint input phase only while such a packet waits, else in the world's own tick.

use hybrid_protocol::packets::play::serverbound::{DigAction, PlayerAction};
use hybrid_protocol::sets::ServerboundPlay;

use super::Connection;

/// Sets of packets, as bits: what a packet belongs to, and what can fire an event.
pub type InputClass = u16;

/// Moves, turns, vehicle steps and the ends of client ticks: nearly every packet of a player.
pub const MOVE: InputClass = 1;
/// The keys of `player_input` (sneaking).
pub const KEYS: InputClass = 1 << 1;
/// Starting and stopping to sprint.
pub const SPRINT: InputClass = 1 << 2;
/// Starting and stopping to fly.
pub const FLY: InputClass = 1 << 3;
/// Another hotbar slot.
pub const SLOT: InputClass = 1 << 4;
/// What the client tells about itself: options, resource packs, custom clicks, cookies.
pub const CLIENT: InputClass = 1 << 5;
/// Chat messages and commands. They wait by themselves for the joint input phase.
pub const CHAT: InputClass = 1 << 6;
/// Plugin messages. They wait by themselves for the joint input phase.
pub const PAYLOAD: InputClass = 1 << 7;
/// Attacks on entities, interactions with them and stabs.
pub const ATTACK: InputClass = 1 << 8;
/// Everything else a player does: clicks, digging, item uses, menus, commands, respawns.
pub const ACT: InputClass = 1 << 9;
/// No packet: for events the handling can fire without one, or whose packets are not known.
pub const ALWAYS: InputClass = 1 << 10;
/// The steps of a steered vehicle; they are [`MOVE`]s too.
pub const VEHICLE: InputClass = 1 << 11;
/// Any packet, or none.
pub const ANY: InputClass = (1 << 12) - 1;

/// The classes of `packet`; 0 for one whose handling fires no event. A packet that is not
/// known to belong elsewhere is an [`ACT`].
pub fn class_of(packet: &ServerboundPlay) -> InputClass {
    match packet {
        ServerboundPlay::MovePlayerPos(_)
        | ServerboundPlay::MovePlayerPosRot(_)
        | ServerboundPlay::MovePlayerRot(_)
        | ServerboundPlay::MovePlayerStatusOnly(_)
        | ServerboundPlay::AcceptTeleportation(_)
        | ServerboundPlay::PaddleBoat(_)
        | ServerboundPlay::ClientTickEnd(_) => MOVE,
        ServerboundPlay::MoveVehicle(_) => MOVE | VEHICLE,
        ServerboundPlay::PlayerInput(_) => KEYS,
        ServerboundPlay::PlayerCommand(p) => match p.action {
            PlayerAction::StartSprinting | PlayerAction::StopSprinting => SPRINT,
            _ => ACT,
        },
        ServerboundPlay::PlayerAbilities(_) => FLY,
        ServerboundPlay::SetCarriedItem(_) => SLOT,
        ServerboundPlay::ClientInformation(_)
        | ServerboundPlay::ResourcePack(_)
        | ServerboundPlay::CustomClickAction(_)
        | ServerboundPlay::CookieResponse(_) => CLIENT,
        ServerboundPlay::Chat(_) => CHAT,
        // A command can do anything.
        ServerboundPlay::ChatCommand(_) | ServerboundPlay::ChatCommandSigned(_) => CHAT | ACT,
        ServerboundPlay::CustomPayload(_) => PAYLOAD,
        ServerboundPlay::Attack(_) | ServerboundPlay::Interact(_) => ATTACK | ACT,
        ServerboundPlay::PlayerAction(p) if p.action == DigAction::Stab => ATTACK | ACT,
        ServerboundPlay::KeepAlive(_)
        | ServerboundPlay::Pong(_)
        | ServerboundPlay::PingRequest(_)
        | ServerboundPlay::ChunkBatchReceived(_)
        | ServerboundPlay::ChatAck(_)
        | ServerboundPlay::ChatSessionUpdate(_) => 0,
        _ => ACT,
    }
}

impl Connection {
    /// Puts the first of this tick's packets of `classes` and all after it back for the next
    /// tick: such a packet came after the server decided this tick's joint input phase, and
    /// its events need that phase. The packets before it are handled now. Returns whether any
    /// waits.
    pub fn hold_input(&mut self, classes: InputClass) -> bool {
        let first = self
            .taken
            .iter()
            .position(|i| class_of(&i.packet) & classes != 0);
        let Some(first) = first else {
            return false;
        };
        self.inbound.put_back(self.taken.drain(first..));
        // A connection that ended leaves once these are handled.
        if self.taken_ahead == Some(true) {
            self.taken_ahead = Some(false);
        }
        true
    }

    /// Kicks the player with the packets of the next tick, before it handles any of them.
    pub fn kick_next_tick(&mut self, reason: Box<hybrid_protocol::text::Component>) {
        self.kick_ahead = Some(crate::player::movement::Kick(reason));
    }
}
