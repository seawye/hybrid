//! Message structs, codecs, and channel framing for all `scp:*` channels.

use crate::codec::{WireError, WireReader, WireWriter};
use crate::types::{
    CLIENTBOUND_MAX_BYTES, Faction, HEADER_LEN, MAGIC, RadioChannel, RoleId, RoundPhase,
    SCHEMA_VERSION, SERVERBOUND_MAX_BYTES, ScpItemKind, ScpKind, ScreenEffectKind, WarheadAction,
    WarheadStatus, ZoneId, channels,
};

pub const MAX_VERSION_STR: usize = 64;
pub const MAX_REASON_STR: usize = 256;
pub const MAX_TITLE_STR: usize = 128;
pub const MAX_SUBTITLE_STR: usize = 256;
pub const MAX_SPEAKER_STR: usize = 32;
pub const MAX_SPEAKERS_LIST: usize = 32;
pub const MAX_PACK_ID_STR: usize = 64;
pub const MAX_OVERRIDE_KEY_STR: usize = 64;
pub const MAX_OVERRIDE_VAL_STR: usize = 128;
pub const MAX_OVERRIDES_LIST: usize = 256;

/// Decoded wire envelope header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub msg_type: u8,
    pub seq: u32,
}

/// Direction limit for payload length validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Clientbound,
    Serverbound,
}

impl Direction {
    pub const fn max_bytes(self) -> usize {
        match self {
            Self::Clientbound => CLIENTBOUND_MAX_BYTES,
            Self::Serverbound => SERVERBOUND_MAX_BYTES,
        }
    }
}

/// Messages on `scp:handshake/v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandshakeMsg {
    ServerHello {
        protocol_major: u16,
        protocol_minor: u16,
        min_client_minor: u16,
        server_version: String,
        required_features: u64,
        optional_features: u64,
        asset_manifest_sha256: [u8; 32],
        enforce_scp_client: bool,
        allow_play_handshake_fallback: bool,
    },
    ClientHello {
        protocol_major: u16,
        protocol_minor: u16,
        client_version: String,
        supported_features: u64,
        asset_manifest_sha256: [u8; 32],
    },
    ServerAccept {
        negotiated_features: u64,
        session_id: u64,
        server_tick_rate: u16,
    },
    ProtocolReject {
        code: u16,
        reason: String,
    },
}

/// Messages on `scp:role/v1`.
#[derive(Clone, Debug, PartialEq)]
pub enum RoleMsg {
    RoleAssign {
        player_uuid: [u8; 16],
        role_id: RoleId,
        faction: Faction,
        max_hp: f32,
        stamina_max: f32,
        clearance_level: u8,
        respawn_wave_secs: u16,
    },
    RoundState {
        phase: RoundPhase,
        elapsed_secs: u32,
        remaining_secs: u32,
        warhead_state: WarheadStatus,
        /// Counts for `[ClassD, Scientist, Mtf, Chaos, Scp]`.
        survivors_by_faction: [u16; 5],
    },
}

/// Messages on `scp:entity/v1`.
#[derive(Clone, Debug, PartialEq)]
pub enum EntityMsg {
    ScpEntitySpawn {
        entity_uuid: [u8; 16],
        scp_kind: ScpKind,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    },
    ScpEntityState {
        entity_uuid: [u8; 16],
        state: u8,
        anim_id: u8,
        rage_pct: f32,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
    },
    ScpEntityDespawn {
        entity_uuid: [u8; 16],
    },
    AcousticBlip {
        x: f64,
        y: f64,
        z: f64,
        intensity: f32,
        kind: u8,
    },
    BlinkReport {
        blinking: bool,
        blink_remaining_ms: u16,
    },
    LookAtReport {
        target_entity: [u8; 16],
        angle_cos: f32,
    },
}

/// Messages on `scp:hud/v1`.
#[derive(Clone, Debug, PartialEq)]
pub enum HudMsg {
    HudState {
        hp: f32,
        max_hp: f32,
        stamina: f32,
        stamina_max: f32,
        blink_ms: u16,
        blink_max_ms: u16,
        clearance_level: u8,
        zone_id: ZoneId,
        prompt_code: u8,
        prompt_arg: u8,
    },
    AlertBanner {
        severity: u8,
        duration_ms: u16,
        title: String,
        subtitle: String,
    },
    ScreenEffect {
        kind: ScreenEffectKind,
        intensity: f32,
        duration_ms: u16,
    },
}

/// Messages on `scp:facility/v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FacilityMsg {
    ZoneSync {
        zone_id: ZoneId,
        blackout: bool,
        lockdown: bool,
        decontamination_secs: u16,
    },
    DoorState {
        x: i32,
        y: i32,
        z: i32,
        open: bool,
        locked: bool,
        required_clearance: u8,
    },
    TeslaState {
        id: u32,
        active: bool,
        shocking: bool,
    },
    ElevatorState {
        id: u16,
        floor: u8,
        moving: bool,
    },
    WarheadState {
        armed: bool,
        detonating: bool,
        remaining_secs: u16,
        detonated: bool,
    },
    DoorInteract {
        x: i32,
        y: i32,
        z: i32,
        keycard_slot: u8,
    },
    IntercomAction {
        active: bool,
    },
    WarheadSwitch {
        action: WarheadAction,
    },
}

/// Messages on `scp:comms/v1` (control/state only; audio frames travel over UDP).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommsMsg {
    RadioState {
        enabled: bool,
        channel: RadioChannel,
        battery_pct: u8,
        active_speakers: Vec<String>,
    },
    IntercomBroadcast {
        speaker_name: String,
        remaining_ms: u16,
    },
    RadioControl {
        power: bool,
        channel: RadioChannel,
        ptt_mode: u8,
    },
}

/// Messages on `scp:items/v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemsMsg {
    ItemActionResult {
        item_kind: ScpItemKind,
        cooldown_ms: u16,
        charges: u16,
        active_effect: u8,
    },
    UseScpItem {
        slot: u8,
        item_kind: ScpItemKind,
        target_pos: Option<[i32; 3]>,
        target_entity: Option<[u8; 16]>,
    },
}

/// Messages on `scp:assets/v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetsMsg {
    AssetSync {
        pack_id: String,
        sha256: [u8; 32],
        optional: bool,
        overrides: Vec<(String, String)>,
    },
}

/// Unified typed packet across all `scp:*` channels.
#[derive(Clone, Debug, PartialEq)]
pub enum ScpPacket {
    Handshake(HandshakeMsg),
    Role(RoleMsg),
    Entity(EntityMsg),
    Hud(HudMsg),
    Facility(FacilityMsg),
    Comms(CommsMsg),
    Items(ItemsMsg),
    Assets(AssetsMsg),
}

impl ScpPacket {
    pub const fn channel(&self) -> &'static str {
        match self {
            Self::Handshake(_) => channels::HANDSHAKE,
            Self::Role(_) => channels::ROLE,
            Self::Entity(_) => channels::ENTITY,
            Self::Hud(_) => channels::HUD,
            Self::Facility(_) => channels::FACILITY,
            Self::Comms(_) => channels::COMMS,
            Self::Items(_) => channels::ITEMS,
            Self::Assets(_) => channels::ASSETS,
        }
    }

    pub const fn direction(&self) -> Direction {
        match self {
            Self::Handshake(HandshakeMsg::ClientHello { .. })
            | Self::Entity(EntityMsg::BlinkReport { .. } | EntityMsg::LookAtReport { .. })
            | Self::Facility(
                FacilityMsg::DoorInteract { .. }
                | FacilityMsg::IntercomAction { .. }
                | FacilityMsg::WarheadSwitch { .. },
            )
            | Self::Comms(CommsMsg::RadioControl { .. })
            | Self::Items(ItemsMsg::UseScpItem { .. }) => Direction::Serverbound,
            _ => Direction::Clientbound,
        }
    }

    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::Handshake(m) => m.msg_type(),
            Self::Role(m) => m.msg_type(),
            Self::Entity(m) => m.msg_type(),
            Self::Hud(m) => m.msg_type(),
            Self::Facility(m) => m.msg_type(),
            Self::Comms(m) => m.msg_type(),
            Self::Items(m) => m.msg_type(),
            Self::Assets(m) => m.msg_type(),
        }
    }

    pub fn encode(&self, seq: u32) -> Result<Vec<u8>, WireError> {
        let mut w = WireWriter::with_capacity(64);
        w.write_u16(MAGIC);
        w.write_u16(SCHEMA_VERSION);
        w.write_u8(self.msg_type());
        w.write_u32(seq);
        match self {
            Self::Handshake(m) => m.encode_body(&mut w)?,
            Self::Role(m) => m.encode_body(&mut w),
            Self::Entity(m) => m.encode_body(&mut w),
            Self::Hud(m) => m.encode_body(&mut w)?,
            Self::Facility(m) => m.encode_body(&mut w),
            Self::Comms(m) => m.encode_body(&mut w)?,
            Self::Items(m) => m.encode_body(&mut w),
            Self::Assets(m) => m.encode_body(&mut w)?,
        }
        let bytes = w.into_bytes();
        let max = self.direction().max_bytes();
        if bytes.len() > max {
            return Err(WireError::PayloadTooLarge {
                len: bytes.len(),
                max,
            });
        }
        Ok(bytes)
    }

    pub fn decode(channel: &str, bytes: &[u8]) -> Result<(u32, Self), WireError> {
        if bytes.len() < HEADER_LEN {
            return Err(WireError::UnexpectedEof);
        }
        if bytes.len() > CLIENTBOUND_MAX_BYTES {
            return Err(WireError::PayloadTooLarge {
                len: bytes.len(),
                max: CLIENTBOUND_MAX_BYTES,
            });
        }
        let mut r = WireReader::new(bytes);
        let magic = r.read_u16()?;
        if magic != MAGIC {
            return Err(WireError::BadMagic(magic));
        }
        let schema_version = r.read_u16()?;
        if schema_version != SCHEMA_VERSION {
            return Err(WireError::UnsupportedSchema(schema_version));
        }
        let msg_type = r.read_u8()?;
        let seq = r.read_u32()?;

        let packet = match channel {
            channels::HANDSHAKE => Self::Handshake(HandshakeMsg::decode_body(msg_type, &mut r)?),
            channels::ROLE => Self::Role(RoleMsg::decode_body(msg_type, &mut r)?),
            channels::ENTITY => Self::Entity(EntityMsg::decode_body(msg_type, &mut r)?),
            channels::HUD => Self::Hud(HudMsg::decode_body(msg_type, &mut r)?),
            channels::FACILITY => Self::Facility(FacilityMsg::decode_body(msg_type, &mut r)?),
            channels::COMMS => Self::Comms(CommsMsg::decode_body(msg_type, &mut r)?),
            channels::ITEMS => Self::Items(ItemsMsg::decode_body(msg_type, &mut r)?),
            channels::ASSETS => Self::Assets(AssetsMsg::decode_body(msg_type, &mut r)?),
            other => return Err(WireError::UnknownChannel(other.to_owned())),
        };
        r.ensure_finished()?;
        Ok((seq, packet))
    }

    /// Decodes a packet enforcing serverbound size limits (32,767 bytes).
    pub fn decode_serverbound(channel: &str, bytes: &[u8]) -> Result<(u32, Self), WireError> {
        if bytes.len() > SERVERBOUND_MAX_BYTES {
            return Err(WireError::PayloadTooLarge {
                len: bytes.len(),
                max: SERVERBOUND_MAX_BYTES,
            });
        }
        Self::decode(channel, bytes)
    }
}

impl HandshakeMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::ServerHello { .. } => 0x01,
            Self::ClientHello { .. } => 0x02,
            Self::ServerAccept { .. } => 0x03,
            Self::ProtocolReject { .. } => 0x04,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) -> Result<(), WireError> {
        match self {
            Self::ServerHello {
                protocol_major,
                protocol_minor,
                min_client_minor,
                server_version,
                required_features,
                optional_features,
                asset_manifest_sha256,
                enforce_scp_client,
                allow_play_handshake_fallback,
            } => {
                w.write_u16(*protocol_major);
                w.write_u16(*protocol_minor);
                w.write_u16(*min_client_minor);
                w.write_str("server_version", server_version, MAX_VERSION_STR)?;
                w.write_u64(*required_features);
                w.write_u64(*optional_features);
                w.write_bytes_fixed(asset_manifest_sha256);
                w.write_bool(*enforce_scp_client);
                w.write_bool(*allow_play_handshake_fallback);
            }
            Self::ClientHello {
                protocol_major,
                protocol_minor,
                client_version,
                supported_features,
                asset_manifest_sha256,
            } => {
                w.write_u16(*protocol_major);
                w.write_u16(*protocol_minor);
                w.write_str("client_version", client_version, MAX_VERSION_STR)?;
                w.write_u64(*supported_features);
                w.write_bytes_fixed(asset_manifest_sha256);
            }
            Self::ServerAccept {
                negotiated_features,
                session_id,
                server_tick_rate,
            } => {
                w.write_u64(*negotiated_features);
                w.write_u64(*session_id);
                w.write_u16(*server_tick_rate);
            }
            Self::ProtocolReject { code, reason } => {
                w.write_u16(*code);
                w.write_str("reason", reason, MAX_REASON_STR)?;
            }
        }
        Ok(())
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => Ok(Self::ServerHello {
                protocol_major: r.read_u16()?,
                protocol_minor: r.read_u16()?,
                min_client_minor: r.read_u16()?,
                server_version: r.read_str("server_version", MAX_VERSION_STR)?,
                required_features: r.read_u64()?,
                optional_features: r.read_u64()?,
                asset_manifest_sha256: r.read_bytes_fixed::<32>()?,
                enforce_scp_client: r.read_bool()?,
                allow_play_handshake_fallback: r.read_bool()?,
            }),
            0x02 => Ok(Self::ClientHello {
                protocol_major: r.read_u16()?,
                protocol_minor: r.read_u16()?,
                client_version: r.read_str("client_version", MAX_VERSION_STR)?,
                supported_features: r.read_u64()?,
                asset_manifest_sha256: r.read_bytes_fixed::<32>()?,
            }),
            0x03 => Ok(Self::ServerAccept {
                negotiated_features: r.read_u64()?,
                session_id: r.read_u64()?,
                server_tick_rate: r.read_u16()?,
            }),
            0x04 => Ok(Self::ProtocolReject {
                code: r.read_u16()?,
                reason: r.read_str("reason", MAX_REASON_STR)?,
            }),
            other => Err(WireError::UnknownMessageType {
                channel: channels::HANDSHAKE,
                msg_type: other,
            }),
        }
    }
}

impl RoleMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::RoleAssign { .. } => 0x01,
            Self::RoundState { .. } => 0x02,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) {
        match self {
            Self::RoleAssign {
                player_uuid,
                role_id,
                faction,
                max_hp,
                stamina_max,
                clearance_level,
                respawn_wave_secs,
            } => {
                w.write_bytes_fixed(player_uuid);
                w.write_u8(role_id.as_u8());
                w.write_u8(faction.as_u8());
                w.write_f32(*max_hp);
                w.write_f32(*stamina_max);
                w.write_u8(*clearance_level);
                w.write_u16(*respawn_wave_secs);
            }
            Self::RoundState {
                phase,
                elapsed_secs,
                remaining_secs,
                warhead_state,
                survivors_by_faction,
            } => {
                w.write_u8(*phase as u8);
                w.write_u32(*elapsed_secs);
                w.write_u32(*remaining_secs);
                w.write_u8(*warhead_state as u8);
                for count in survivors_by_faction {
                    w.write_u16(*count);
                }
            }
        }
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => Ok(Self::RoleAssign {
                player_uuid: r.read_bytes_fixed::<16>()?,
                role_id: RoleId::from_u8(r.read_u8()?)?,
                faction: Faction::from_u8(r.read_u8()?)?,
                max_hp: r.read_f32()?,
                stamina_max: r.read_f32()?,
                clearance_level: r.read_u8()?,
                respawn_wave_secs: r.read_u16()?,
            }),
            0x02 => {
                let phase = RoundPhase::from_u8(r.read_u8()?)?;
                let elapsed_secs = r.read_u32()?;
                let remaining_secs = r.read_u32()?;
                let warhead_state = WarheadStatus::from_u8(r.read_u8()?)?;
                let survivors_by_faction = [
                    r.read_u16()?,
                    r.read_u16()?,
                    r.read_u16()?,
                    r.read_u16()?,
                    r.read_u16()?,
                ];
                Ok(Self::RoundState {
                    phase,
                    elapsed_secs,
                    remaining_secs,
                    warhead_state,
                    survivors_by_faction,
                })
            }
            other => Err(WireError::UnknownMessageType {
                channel: channels::ROLE,
                msg_type: other,
            }),
        }
    }
}

impl EntityMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::ScpEntitySpawn { .. } => 0x01,
            Self::ScpEntityState { .. } => 0x02,
            Self::ScpEntityDespawn { .. } => 0x03,
            Self::AcousticBlip { .. } => 0x04,
            Self::BlinkReport { .. } => 0x10,
            Self::LookAtReport { .. } => 0x11,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) {
        match self {
            Self::ScpEntitySpawn {
                entity_uuid,
                scp_kind,
                x,
                y,
                z,
                yaw,
                pitch,
            } => {
                w.write_bytes_fixed(entity_uuid);
                w.write_u8(*scp_kind as u8);
                w.write_f64(*x);
                w.write_f64(*y);
                w.write_f64(*z);
                w.write_f32(*yaw);
                w.write_f32(*pitch);
            }
            Self::ScpEntityState {
                entity_uuid,
                state,
                anim_id,
                rage_pct,
                x,
                y,
                z,
                yaw,
            } => {
                w.write_bytes_fixed(entity_uuid);
                w.write_u8(*state);
                w.write_u8(*anim_id);
                w.write_f32(*rage_pct);
                w.write_f64(*x);
                w.write_f64(*y);
                w.write_f64(*z);
                w.write_f32(*yaw);
            }
            Self::ScpEntityDespawn { entity_uuid } => {
                w.write_bytes_fixed(entity_uuid);
            }
            Self::AcousticBlip {
                x,
                y,
                z,
                intensity,
                kind,
            } => {
                w.write_f64(*x);
                w.write_f64(*y);
                w.write_f64(*z);
                w.write_f32(*intensity);
                w.write_u8(*kind);
            }
            Self::BlinkReport {
                blinking,
                blink_remaining_ms,
            } => {
                w.write_bool(*blinking);
                w.write_u16(*blink_remaining_ms);
            }
            Self::LookAtReport {
                target_entity,
                angle_cos,
            } => {
                w.write_bytes_fixed(target_entity);
                w.write_f32(*angle_cos);
            }
        }
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => Ok(Self::ScpEntitySpawn {
                entity_uuid: r.read_bytes_fixed::<16>()?,
                scp_kind: ScpKind::from_u8(r.read_u8()?)?,
                x: r.read_f64()?,
                y: r.read_f64()?,
                z: r.read_f64()?,
                yaw: r.read_f32()?,
                pitch: r.read_f32()?,
            }),
            0x02 => Ok(Self::ScpEntityState {
                entity_uuid: r.read_bytes_fixed::<16>()?,
                state: r.read_u8()?,
                anim_id: r.read_u8()?,
                rage_pct: r.read_f32()?,
                x: r.read_f64()?,
                y: r.read_f64()?,
                z: r.read_f64()?,
                yaw: r.read_f32()?,
            }),
            0x03 => Ok(Self::ScpEntityDespawn {
                entity_uuid: r.read_bytes_fixed::<16>()?,
            }),
            0x04 => Ok(Self::AcousticBlip {
                x: r.read_f64()?,
                y: r.read_f64()?,
                z: r.read_f64()?,
                intensity: r.read_f32()?,
                kind: r.read_u8()?,
            }),
            0x10 => Ok(Self::BlinkReport {
                blinking: r.read_bool()?,
                blink_remaining_ms: r.read_u16()?,
            }),
            0x11 => Ok(Self::LookAtReport {
                target_entity: r.read_bytes_fixed::<16>()?,
                angle_cos: r.read_f32()?,
            }),
            other => Err(WireError::UnknownMessageType {
                channel: channels::ENTITY,
                msg_type: other,
            }),
        }
    }
}

impl HudMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::HudState { .. } => 0x01,
            Self::AlertBanner { .. } => 0x02,
            Self::ScreenEffect { .. } => 0x03,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) -> Result<(), WireError> {
        match self {
            Self::HudState {
                hp,
                max_hp,
                stamina,
                stamina_max,
                blink_ms,
                blink_max_ms,
                clearance_level,
                zone_id,
                prompt_code,
                prompt_arg,
            } => {
                w.write_f32(*hp);
                w.write_f32(*max_hp);
                w.write_f32(*stamina);
                w.write_f32(*stamina_max);
                w.write_u16(*blink_ms);
                w.write_u16(*blink_max_ms);
                w.write_u8(*clearance_level);
                w.write_u8(*zone_id as u8);
                w.write_u8(*prompt_code);
                w.write_u8(*prompt_arg);
            }
            Self::AlertBanner {
                severity,
                duration_ms,
                title,
                subtitle,
            } => {
                w.write_u8(*severity);
                w.write_u16(*duration_ms);
                w.write_str("title", title, MAX_TITLE_STR)?;
                w.write_str("subtitle", subtitle, MAX_SUBTITLE_STR)?;
            }
            Self::ScreenEffect {
                kind,
                intensity,
                duration_ms,
            } => {
                w.write_u8(*kind as u8);
                w.write_f32(*intensity);
                w.write_u16(*duration_ms);
            }
        }
        Ok(())
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => Ok(Self::HudState {
                hp: r.read_f32()?,
                max_hp: r.read_f32()?,
                stamina: r.read_f32()?,
                stamina_max: r.read_f32()?,
                blink_ms: r.read_u16()?,
                blink_max_ms: r.read_u16()?,
                clearance_level: r.read_u8()?,
                zone_id: ZoneId::from_u8(r.read_u8()?)?,
                prompt_code: r.read_u8()?,
                prompt_arg: r.read_u8()?,
            }),
            0x02 => Ok(Self::AlertBanner {
                severity: r.read_u8()?,
                duration_ms: r.read_u16()?,
                title: r.read_str("title", MAX_TITLE_STR)?,
                subtitle: r.read_str("subtitle", MAX_SUBTITLE_STR)?,
            }),
            0x03 => Ok(Self::ScreenEffect {
                kind: ScreenEffectKind::from_u8(r.read_u8()?)?,
                intensity: r.read_f32()?,
                duration_ms: r.read_u16()?,
            }),
            other => Err(WireError::UnknownMessageType {
                channel: channels::HUD,
                msg_type: other,
            }),
        }
    }
}

impl FacilityMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::ZoneSync { .. } => 0x01,
            Self::DoorState { .. } => 0x02,
            Self::TeslaState { .. } => 0x03,
            Self::ElevatorState { .. } => 0x04,
            Self::WarheadState { .. } => 0x05,
            Self::DoorInteract { .. } => 0x10,
            Self::IntercomAction { .. } => 0x11,
            Self::WarheadSwitch { .. } => 0x12,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) {
        match self {
            Self::ZoneSync {
                zone_id,
                blackout,
                lockdown,
                decontamination_secs,
            } => {
                w.write_u8(*zone_id as u8);
                w.write_bool(*blackout);
                w.write_bool(*lockdown);
                w.write_u16(*decontamination_secs);
            }
            Self::DoorState {
                x,
                y,
                z,
                open,
                locked,
                required_clearance,
            } => {
                w.write_i32(*x);
                w.write_i32(*y);
                w.write_i32(*z);
                w.write_bool(*open);
                w.write_bool(*locked);
                w.write_u8(*required_clearance);
            }
            Self::TeslaState {
                id,
                active,
                shocking,
            } => {
                w.write_u32(*id);
                w.write_bool(*active);
                w.write_bool(*shocking);
            }
            Self::ElevatorState { id, floor, moving } => {
                w.write_u16(*id);
                w.write_u8(*floor);
                w.write_bool(*moving);
            }
            Self::WarheadState {
                armed,
                detonating,
                remaining_secs,
                detonated,
            } => {
                w.write_bool(*armed);
                w.write_bool(*detonating);
                w.write_u16(*remaining_secs);
                w.write_bool(*detonated);
            }
            Self::DoorInteract {
                x,
                y,
                z,
                keycard_slot,
            } => {
                w.write_i32(*x);
                w.write_i32(*y);
                w.write_i32(*z);
                w.write_u8(*keycard_slot);
            }
            Self::IntercomAction { active } => {
                w.write_bool(*active);
            }
            Self::WarheadSwitch { action } => {
                w.write_u8(*action as u8);
            }
        }
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => Ok(Self::ZoneSync {
                zone_id: ZoneId::from_u8(r.read_u8()?)?,
                blackout: r.read_bool()?,
                lockdown: r.read_bool()?,
                decontamination_secs: r.read_u16()?,
            }),
            0x02 => Ok(Self::DoorState {
                x: r.read_i32()?,
                y: r.read_i32()?,
                z: r.read_i32()?,
                open: r.read_bool()?,
                locked: r.read_bool()?,
                required_clearance: r.read_u8()?,
            }),
            0x03 => Ok(Self::TeslaState {
                id: r.read_u32()?,
                active: r.read_bool()?,
                shocking: r.read_bool()?,
            }),
            0x04 => Ok(Self::ElevatorState {
                id: r.read_u16()?,
                floor: r.read_u8()?,
                moving: r.read_bool()?,
            }),
            0x05 => Ok(Self::WarheadState {
                armed: r.read_bool()?,
                detonating: r.read_bool()?,
                remaining_secs: r.read_u16()?,
                detonated: r.read_bool()?,
            }),
            0x10 => Ok(Self::DoorInteract {
                x: r.read_i32()?,
                y: r.read_i32()?,
                z: r.read_i32()?,
                keycard_slot: r.read_u8()?,
            }),
            0x11 => Ok(Self::IntercomAction {
                active: r.read_bool()?,
            }),
            0x12 => Ok(Self::WarheadSwitch {
                action: WarheadAction::from_u8(r.read_u8()?)?,
            }),
            other => Err(WireError::UnknownMessageType {
                channel: channels::FACILITY,
                msg_type: other,
            }),
        }
    }
}

impl CommsMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::RadioState { .. } => 0x01,
            Self::IntercomBroadcast { .. } => 0x02,
            Self::RadioControl { .. } => 0x10,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) -> Result<(), WireError> {
        match self {
            Self::RadioState {
                enabled,
                channel,
                battery_pct,
                active_speakers,
            } => {
                if active_speakers.len() > MAX_SPEAKERS_LIST {
                    return Err(WireError::LengthLimitExceeded {
                        field: "active_speakers",
                        len: active_speakers.len(),
                        max: MAX_SPEAKERS_LIST,
                    });
                }
                w.write_bool(*enabled);
                w.write_u8(*channel as u8);
                w.write_u8(*battery_pct);
                let count_u32 = u32::try_from(active_speakers.len()).map_err(|_| {
                    WireError::LengthLimitExceeded {
                        field: "active_speakers",
                        len: active_speakers.len(),
                        max: MAX_SPEAKERS_LIST,
                    }
                })?;
                w.write_var_u32(count_u32);
                for speaker in active_speakers {
                    w.write_str("active_speakers[]", speaker, MAX_SPEAKER_STR)?;
                }
            }
            Self::IntercomBroadcast {
                speaker_name,
                remaining_ms,
            } => {
                w.write_str("speaker_name", speaker_name, MAX_SPEAKER_STR)?;
                w.write_u16(*remaining_ms);
            }
            Self::RadioControl {
                power,
                channel,
                ptt_mode,
            } => {
                w.write_bool(*power);
                w.write_u8(*channel as u8);
                w.write_u8(*ptt_mode);
            }
        }
        Ok(())
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => {
                let enabled = r.read_bool()?;
                let channel = RadioChannel::from_u8(r.read_u8()?)?;
                let battery_pct = r.read_u8()?;
                let count = r.read_list_len("active_speakers", MAX_SPEAKERS_LIST)?;
                let mut active_speakers = Vec::with_capacity(count);
                for _ in 0..count {
                    active_speakers.push(r.read_str("active_speakers[]", MAX_SPEAKER_STR)?);
                }
                Ok(Self::RadioState {
                    enabled,
                    channel,
                    battery_pct,
                    active_speakers,
                })
            }
            0x02 => Ok(Self::IntercomBroadcast {
                speaker_name: r.read_str("speaker_name", MAX_SPEAKER_STR)?,
                remaining_ms: r.read_u16()?,
            }),
            0x10 => Ok(Self::RadioControl {
                power: r.read_bool()?,
                channel: RadioChannel::from_u8(r.read_u8()?)?,
                ptt_mode: r.read_u8()?,
            }),
            other => Err(WireError::UnknownMessageType {
                channel: channels::COMMS,
                msg_type: other,
            }),
        }
    }
}

impl ItemsMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::ItemActionResult { .. } => 0x01,
            Self::UseScpItem { .. } => 0x10,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) {
        match self {
            Self::ItemActionResult {
                item_kind,
                cooldown_ms,
                charges,
                active_effect,
            } => {
                w.write_u8(*item_kind as u8);
                w.write_u16(*cooldown_ms);
                w.write_u16(*charges);
                w.write_u8(*active_effect);
            }
            Self::UseScpItem {
                slot,
                item_kind,
                target_pos,
                target_entity,
            } => {
                w.write_u8(*slot);
                w.write_u8(*item_kind as u8);
                match target_pos {
                    Some([x, y, z]) => {
                        w.write_bool(true);
                        w.write_i32(*x);
                        w.write_i32(*y);
                        w.write_i32(*z);
                    }
                    None => w.write_bool(false),
                }
                match target_entity {
                    Some(uuid) => {
                        w.write_bool(true);
                        w.write_bytes_fixed(uuid);
                    }
                    None => w.write_bool(false),
                }
            }
        }
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => Ok(Self::ItemActionResult {
                item_kind: ScpItemKind::from_u8(r.read_u8()?)?,
                cooldown_ms: r.read_u16()?,
                charges: r.read_u16()?,
                active_effect: r.read_u8()?,
            }),
            0x10 => {
                let slot = r.read_u8()?;
                let item_kind = ScpItemKind::from_u8(r.read_u8()?)?;
                let has_target_pos = r.read_bool()?;
                let target_pos = if has_target_pos {
                    Some([r.read_i32()?, r.read_i32()?, r.read_i32()?])
                } else {
                    None
                };
                let has_target_entity = r.read_bool()?;
                let target_entity = if has_target_entity {
                    Some(r.read_bytes_fixed::<16>()?)
                } else {
                    None
                };
                Ok(Self::UseScpItem {
                    slot,
                    item_kind,
                    target_pos,
                    target_entity,
                })
            }
            other => Err(WireError::UnknownMessageType {
                channel: channels::ITEMS,
                msg_type: other,
            }),
        }
    }
}

impl AssetsMsg {
    pub const fn msg_type(&self) -> u8 {
        match self {
            Self::AssetSync { .. } => 0x01,
        }
    }

    fn encode_body(&self, w: &mut WireWriter) -> Result<(), WireError> {
        match self {
            Self::AssetSync {
                pack_id,
                sha256,
                optional,
                overrides,
            } => {
                if overrides.len() > MAX_OVERRIDES_LIST {
                    return Err(WireError::LengthLimitExceeded {
                        field: "overrides",
                        len: overrides.len(),
                        max: MAX_OVERRIDES_LIST,
                    });
                }
                w.write_str("pack_id", pack_id, MAX_PACK_ID_STR)?;
                w.write_bytes_fixed(sha256);
                w.write_bool(*optional);
                let count_u32 =
                    u32::try_from(overrides.len()).map_err(|_| WireError::LengthLimitExceeded {
                        field: "overrides",
                        len: overrides.len(),
                        max: MAX_OVERRIDES_LIST,
                    })?;
                w.write_var_u32(count_u32);
                for (k, v) in overrides {
                    w.write_str("overrides[].key", k, MAX_OVERRIDE_KEY_STR)?;
                    w.write_str("overrides[].value", v, MAX_OVERRIDE_VAL_STR)?;
                }
            }
        }
        Ok(())
    }

    fn decode_body(msg_type: u8, r: &mut WireReader<'_>) -> Result<Self, WireError> {
        match msg_type {
            0x01 => {
                let pack_id = r.read_str("pack_id", MAX_PACK_ID_STR)?;
                let sha256 = r.read_bytes_fixed::<32>()?;
                let optional = r.read_bool()?;
                let count = r.read_list_len("overrides", MAX_OVERRIDES_LIST)?;
                let mut overrides = Vec::with_capacity(count);
                for _ in 0..count {
                    let k = r.read_str("overrides[].key", MAX_OVERRIDE_KEY_STR)?;
                    let v = r.read_str("overrides[].value", MAX_OVERRIDE_VAL_STR)?;
                    overrides.push((k, v));
                }
                Ok(Self::AssetSync {
                    pack_id,
                    sha256,
                    optional,
                    overrides,
                })
            }
            other => Err(WireError::UnknownMessageType {
                channel: channels::ASSETS,
                msg_type: other,
            }),
        }
    }
}
