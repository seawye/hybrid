//! `hybrid.worlds` 1.17 for plugins: particles and sounds for the players of a world in
//! range, in one call from any thread (Bukkit's `World.spawnParticle` and `playSound`).

use hybrid_abi::players::{ParticleSpec, SoundSpec};
use hybrid_abi::worlds::Broadcast;
use hybrid_abi::{Uuid, Vec3};
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::SharedPacket;

use crate::PluginFrame;
use crate::player_list::Uuid as PlayerUuid;
use hybrid_server_state::WorldId;

/// Vanilla's particle range (`ServerLevel.sendParticles`), with `force`.
const PARTICLE_RANGE: f64 = 32.0;
const FORCED_PARTICLE_RANGE: f64 = 512.0;
/// Vanilla's sound range at volume 1 (`SoundEvent.getRange`).
const SOUND_RANGE: f64 = 16.0;

fn checked(to: &Broadcast) -> Result<()> {
    if (to.size as usize) < size_of::<Broadcast>() {
        return Err(Error::invalid("the broadcast record is too small"));
    }
    if !to.range.is_finite() {
        return Err(Error::invalid("the range is no number"));
    }
    Ok(())
}

fn vec(v: Vec3) -> hybrid_base::Vec3 {
    hybrid_base::Vec3::new(v.x, v.y, v.z)
}

fn except(uuid: Uuid) -> Option<PlayerUuid> {
    (!uuid.is_nil()).then(|| PlayerUuid(uuid.to_u128()))
}

/// Sends a packet, encoded once, to the players of `world` in range.
fn send(
    global: &dyn PluginFrame,
    world: WorldId,
    at: Vec3,
    range: f64,
    to: &Broadcast,
    packet: &impl hybrid_protocol::Packet,
) {
    let parts = global.parts();
    let sinks = match parts.world.dimensions.players(world) {
        // the world's players in one list: no lock per player, the roster only for hits
        Some(players) => {
            let (at, range2, skip) = (vec(at), range * range, except(to.except));
            let mut hits: Vec<u128> = players
                .iter()
                .filter(|&&(uuid, l)| {
                    let (dx, dy, dz) = (l.x - at.x, l.y - at.y, l.z - at.z);
                    Some(PlayerUuid(uuid)) != skip && dx * dx + dy * dy + dz * dz < range2
                })
                .map(|&(uuid, _)| uuid)
                .collect();
            if hits.is_empty() {
                return;
            }
            hits.sort_unstable();
            parts.roster.players.sinks_of(world, &hits)
        }
        None => parts
            .roster
            .players
            .near(world, vec(at), range, except(to.except)),
    };
    if sinks.is_empty() {
        return;
    }
    let shared = SharedPacket::of(packet);
    for sink in sinks {
        sink.send_shared(&shared);
    }
}

pub(super) fn particles(
    global: &dyn PluginFrame,
    world: WorldId,
    spec: &ParticleSpec,
    to: &Broadcast,
) -> Result<()> {
    checked(to)?;
    let packet = super::players::particle_packet(spec)?;
    let range = if to.range > 0.0 {
        to.range
    } else if spec.force != 0 {
        FORCED_PARTICLE_RANGE
    } else {
        PARTICLE_RANGE
    };
    send(global, world, spec.pos, range, to, &packet);
    Ok(())
}

pub(super) fn play_sound(
    global: &dyn PluginFrame,
    world: WorldId,
    spec: &SoundSpec,
    to: &Broadcast,
) -> Result<()> {
    checked(to)?;
    let packet = super::players::sound_packet(spec)?;
    let range = if to.range > 0.0 {
        to.range
    } else if spec.volume > 1.0 {
        SOUND_RANGE * f64::from(spec.volume)
    } else {
        SOUND_RANGE
    };
    send(global, world, spec.pos, range, to, &packet);
    Ok(())
}
