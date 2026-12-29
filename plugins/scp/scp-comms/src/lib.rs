//! Proximity voice attenuation metadata, `scp:comms/v1` radio channels with battery drain,
//! Intercom broadcast arbitration, and Spectator voice/chat isolation.

use std::collections::BTreeMap;

use hybrid_plugin::{Uuid, Vec3};
use scp_facility::FacilityState;
use scp_protocol::{CommsMsg, RadioChannel, RoleId, RoundPhase};
use scp_roles::uuid_eq;

/// Default UDP port shared with `hybrid-voice` for raw audio frames.
pub const VOICE_UDP_PORT: u16 = 24454;

/// Maximum proximity voice range in blocks.
pub const PROXIMITY_VOICE_RADIUS: f64 = 24.0;

/// Returns effective radio range in blocks for a channel (`f64::INFINITY` for `Ultra`).
pub const fn radio_range_blocks(channel: RadioChannel) -> f64 {
    match channel {
        RadioChannel::Short => 45.0,
        RadioChannel::Medium => 100.0,
        RadioChannel::Long => 220.0,
        RadioChannel::Ultra => f64::INFINITY,
    }
}

/// Battery drain per active transmit tick (20 TPS).
pub const fn battery_drain_per_tick(channel: RadioChannel) -> f32 {
    match channel {
        RadioChannel::Short => 0.015,
        RadioChannel::Medium => 0.025,
        RadioChannel::Long => 0.045,
        RadioChannel::Ultra => 0.085,
    }
}

/// Per-player radio state.
#[derive(Clone, Debug)]
pub struct RadioState {
    pub has_radio: bool,
    pub powered: bool,
    pub channel: RadioChannel,
    pub battery: f32,
    pub transmitting: bool,
}

impl Default for RadioState {
    fn default() -> Self {
        Self {
            has_radio: false,
            powered: false,
            channel: RadioChannel::Medium,
            battery: 100.0,
            transmitting: false,
        }
    }
}

impl RadioState {
    pub fn apply_control(&mut self, power: bool, channel: RadioChannel, ptt_mode: u8) {
        if !self.has_radio {
            self.powered = false;
            self.transmitting = false;
            return;
        }
        self.powered = power && self.battery > 0.0;
        self.channel = channel;
        self.transmitting = self.powered && ptt_mode > 0;
    }

    pub fn tick(&mut self) {
        if !self.has_radio || !self.powered || self.battery <= 0.0 {
            self.powered = false;
            self.transmitting = false;
            return;
        }
        let drain = if self.transmitting {
            battery_drain_per_tick(self.channel)
        } else {
            0.004 // standby drain
        };
        self.battery = (self.battery - drain).max(0.0);
        if self.battery <= 0.0 {
            self.powered = false;
            self.transmitting = false;
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "battery is clamped to 0..=100 before casting to u8"
    )]
    pub fn battery_pct(&self) -> u8 {
        self.battery.round().clamp(0.0, 100.0) as u8
    }

    pub fn to_wire(&self, active_speakers: Vec<String>) -> CommsMsg {
        CommsMsg::RadioState {
            enabled: self.powered && self.has_radio,
            channel: self.channel,
            battery_pct: self.battery_pct(),
            active_speakers,
        }
    }
}

/// Checks whether `receiver` may hear `sender`'s text chat or voice during `phase`.
/// Spectators are strictly isolated from living players during [`RoundPhase::ActiveRound`].
pub const fn can_hear_by_role(
    phase: RoundPhase,
    sender_role: RoleId,
    receiver_role: RoleId,
) -> bool {
    if !matches!(phase, RoundPhase::ActiveRound) {
        return true;
    }
    match (sender_role, receiver_role) {
        (RoleId::Spectator, RoleId::Spectator) => true,
        (RoleId::Spectator, _) => false,
        (_, RoleId::Spectator) => true, // Spectators can spectate living proximity comms
        (s, r) if s.is_scp() && r.is_scp() => true, // SCP hive mind proximity/telepathy
        _ => true,
    }
}

/// Computes proximity + radio + intercom audibility gain (`0.0` = inaudible, `1.0` = full).
pub fn compute_voice_gain(
    phase: RoundPhase,
    sender: (Uuid, RoleId, Vec3),
    receiver: (Uuid, RoleId, Vec3),
    sender_radio: Option<&RadioState>,
    receiver_radio: Option<&RadioState>,
    facility: &FacilityState,
) -> f32 {
    if uuid_eq(sender.0, receiver.0) {
        return 0.0;
    }
    if !can_hear_by_role(phase, sender.1, receiver.1) {
        return 0.0;
    }

    // Active Intercom speaker broadcasts facility-wide to all living players & spectators.
    if let Some((speaker_id, _)) = &facility.intercom.active_speaker
        && uuid_eq(*speaker_id, sender.0)
    {
        return 1.0;
    }

    let dx = sender.2.x - receiver.2.x;
    let dy = sender.2.y - receiver.2.y;
    let dz = sender.2.z - receiver.2.z;
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();

    let mut gain = if sender.1 == RoleId::Spectator && receiver.1 == RoleId::Spectator {
        1.0
    } else if dist <= PROXIMITY_VOICE_RADIUS {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "attenuation ratio is in 0.0..=1.0"
        )]
        let prox = (1.0 - (dist / PROXIMITY_VOICE_RADIUS)) as f32;
        prox.clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Radio relay (if both have powered radios on the same channel within sender range)
    if let (Some(sr), Some(rr)) = (sender_radio, receiver_radio)
        && sr.has_radio
        && rr.has_radio
        && sr.powered
        && rr.powered
        && sr.transmitting
        && sr.channel == rr.channel
        && dist <= radio_range_blocks(sr.channel)
    {
        gain = gain.max(0.85);
    }

    gain
}

/// Manages per-player radio states and active speaker aggregation.
#[derive(Clone, Debug, Default)]
pub struct CommsManager {
    pub radios: BTreeMap<u128, RadioState>,
}

impl CommsManager {
    pub fn ensure_player(&mut self, uuid: Uuid, has_radio: bool) {
        let entry = self.radios.entry(uuid.to_u128()).or_default();
        entry.has_radio = has_radio;
        if !has_radio {
            entry.powered = false;
            entry.transmitting = false;
        }
    }

    pub fn remove_player(&mut self, uuid: Uuid) {
        self.radios.remove(&uuid.to_u128());
    }

    pub fn reset_for_new_round(&mut self) {
        for radio in self.radios.values_mut() {
            *radio = RadioState::default();
        }
    }

    pub fn tick(&mut self) {
        for radio in self.radios.values_mut() {
            radio.tick();
        }
    }

    pub fn active_speakers_on(
        &self,
        channel: RadioChannel,
        names: &BTreeMap<u128, String>,
    ) -> Vec<String> {
        self.radios
            .iter()
            .filter(|(_, r)| r.has_radio && r.powered && r.transmitting && r.channel == channel)
            .filter_map(|(id, _)| names.get(id).cloned())
            .take(scp_protocol::MAX_SPEAKERS_LIST)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectator_isolation_and_radio_range() {
        assert!(!can_hear_by_role(
            RoundPhase::ActiveRound,
            RoleId::Spectator,
            RoleId::MtfCaptain
        ));
        assert!(can_hear_by_role(
            RoundPhase::ActiveRound,
            RoleId::Spectator,
            RoleId::Spectator
        ));
        assert!(can_hear_by_role(
            RoundPhase::Lobby,
            RoleId::Spectator,
            RoleId::ClassD
        ));

        let facility = FacilityState::generate_default();
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let mut r_a = RadioState {
            has_radio: true,
            powered: true,
            channel: RadioChannel::Long,
            battery: 100.0,
            transmitting: true,
        };
        let r_b = RadioState {
            has_radio: true,
            powered: true,
            channel: RadioChannel::Long,
            battery: 100.0,
            transmitting: false,
        };

        let gain = compute_voice_gain(
            RoundPhase::ActiveRound,
            (
                a,
                RoleId::MtfCaptain,
                Vec3 {
                    x: 0.0,
                    y: 48.0,
                    z: 0.0,
                },
            ),
            (
                b,
                RoleId::MtfPrivate,
                Vec3 {
                    x: 150.0,
                    y: 48.0,
                    z: 0.0,
                },
            ),
            Some(&r_a),
            Some(&r_b),
            &facility,
        );
        assert!((gain - 0.85).abs() < 0.01);

        // Drain radio battery over ticks
        for _ in 0..3000 {
            r_a.tick();
        }
        assert_eq!(r_a.battery, 0.0);
        assert!(!r_a.powered);
    }
}
