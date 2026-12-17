//! The events of the players' packets go out when they happen: Vanilla handles a packet on
//! the main thread and `PlayerList.broadcast` / `ServerLevel.sendParticles` queue the sound,
//! level event or particles for the players in range at once, between the packets the handler
//! sends to its player directly (block updates of a use, an opened menu). While the server
//! handles packets it lends the level the players' sinks; events made then go out right away
//! instead of waiting in [`super::LevelOutput`] for the end of the packets.

use std::sync::Arc;

use hybrid_base::jcast;
use hybrid_base::{BlockPos, Vec3};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::ids::play::clientbound as ids;
use hybrid_world::entity::EntityId;

use super::Sound;
use super::particles::LevelParticles;
use crate::sink::PacketSink;
use crate::state::Entities;

/// Range of level events and block events in blocks (`PlayerList.broadcast(..., 64.0, ...)`).
pub const EVENT_RANGE: f64 = 64.0;

pub use crate::state::level::live::LiveReceivers;

impl std::fmt::Debug for LiveReceivers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(id, _)| id))
            .finish()
    }
}

impl LiveReceivers {
    /// From now on events go out at once to these players.
    pub fn begin(&mut self, players: impl Iterator<Item = (EntityId, Arc<dyn PacketSink>)>) {
        self.0.clear();
        self.0.extend(players);
    }

    /// Events wait in the output again.
    pub fn end(&mut self) {
        self.0.clear();
    }

    /// Whether no player gets events at once.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `PlayerList.broadcast(except, x, y, z, range, dimension, packet)`.
    pub fn send_within(
        &self,
        entities: &Entities,
        (x, y, z): (f64, f64, f64),
        range: f64,
        except: Option<EntityId>,
        packet: &Arc<SharedPacket>,
    ) {
        for (id, sink) in &self.0 {
            if Some(*id) != except
                && let Some(entity) = entities.store.get(*id)
                && within(entity.pos(), (x, y, z), range)
            {
                sink.send_shared(packet);
            }
        }
    }

    /// `ServerLevel.sendParticles` to each player of the world.
    pub fn send_particles(&self, entities: &Entities, particles: &LevelParticles) {
        let packet = SharedPacket::of(particles);
        for (id, sink) in &self.0 {
            if let Some(entity) = entities.store.get(*id)
                && particles_reach(entity.pos(), particles)
            {
                sink.send_shared(&packet);
            }
        }
    }
}

/// Whether `p` is closer than `range` to `(x, y, z)` (`PlayerList.broadcast`).
pub fn within(p: Vec3, (x, y, z): (f64, f64, f64), range: f64) -> bool {
    let (dx, dy, dz) = (x - p.x, y - p.y, z - p.z);
    dx * dx + dy * dy + dz * dz < range * range
}

/// `ServerLevel.sendParticles(player, ...)`: the player's block centre is closer than 32
/// blocks (512 with `override_limiter`, `BlockPos.closerToCenterThan`).
pub fn particles_reach(p: Vec3, particles: &LevelParticles) -> bool {
    let range = if particles.override_limiter {
        512.0
    } else {
        32.0
    };
    let (dx, dy, dz) = (
        p.x.floor() + 0.5 - particles.x,
        p.y.floor() + 0.5 - particles.y,
        p.z.floor() + 0.5 - particles.z,
    );
    dx * dx + dy * dy + dz * dz < range * range
}

/// `SoundEvent.getRange(volume)`.
pub fn sound_range(volume: f32) -> f64 {
    if volume > 1.0 {
        16.0 * f64::from(volume)
    } else {
        16.0
    }
}

/// `sound`: a registry sound event at a position.
pub fn sound_packet(sound: &Sound) -> Arc<SharedPacket> {
    let mut body = Vec::with_capacity(40);
    write_varint(&mut body, ids::SOUND);
    write_varint(&mut body, i32::from(sound.sound) + 1);
    write_varint(&mut body, i32::from(sound.source));
    for v in [sound.x, sound.y, sound.z] {
        body.extend_from_slice(&jcast::d2i(v * 8.0).to_be_bytes());
    }
    body.extend_from_slice(&sound.volume.to_be_bytes());
    body.extend_from_slice(&sound.pitch.to_be_bytes());
    body.extend_from_slice(&sound.seed.to_be_bytes());
    Arc::new(SharedPacket::new(body))
}

/// `ClientboundLevelEventPacket`; `global` events are heard everywhere.
pub fn level_event_packet(event: i32, pos: BlockPos, data: i32, global: bool) -> SharedPacket {
    let mut body = Vec::with_capacity(20);
    write_varint(&mut body, ids::LEVEL_EVENT);
    body.extend_from_slice(&event.to_be_bytes());
    body.extend_from_slice(&pos.as_long().to_be_bytes());
    body.extend_from_slice(&data.to_be_bytes());
    body.push(u8::from(global));
    SharedPacket::new(body)
}
