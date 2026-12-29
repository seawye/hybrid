//! Canonical protocol constants, feature flags, and wire-safe enums.

use crate::codec::WireError;

/// Wire magic bytes `"SC"` (`0x5343`).
pub const MAGIC: u16 = 0x5343;
/// Wire schema version `1`.
pub const SCHEMA_VERSION: u16 = 1;
/// Fixed 9-byte envelope header length (`magic` + `schema_version` + `msg_type` + `seq`).
pub const HEADER_LEN: usize = 9;
/// Serverbound Minecraft `custom_payload` limit (32 KiB - 1).
pub const SERVERBOUND_MAX_BYTES: usize = 32_767;
/// Clientbound Minecraft `custom_payload` limit (1 MiB).
pub const CLIENTBOUND_MAX_BYTES: usize = 1_048_576;

/// Canonical `scp:*` custom payload channel identifiers.
pub mod channels {
    pub const HANDSHAKE: &str = "scp:handshake/v1";
    pub const ROLE: &str = "scp:role/v1";
    pub const ENTITY: &str = "scp:entity/v1";
    pub const HUD: &str = "scp:hud/v1";
    pub const FACILITY: &str = "scp:facility/v1";
    pub const COMMS: &str = "scp:comms/v1";
    pub const ITEMS: &str = "scp:items/v1";
    pub const ASSETS: &str = "scp:assets/v1";

    /// All Play + Configuration channels registered by the SCP suite.
    pub const ALL: &[&str] = &[HANDSHAKE, ROLE, ENTITY, HUD, FACILITY, COMMS, ITEMS, ASSETS];
}

/// Capability feature bitflags exchanged in `scp:handshake/v1`.
pub mod features {
    pub const ROLES: u64 = 1 << 0;
    pub const ENTITIES: u64 = 1 << 1;
    pub const FACILITY: u64 = 1 << 2;
    pub const HUD: u64 = 1 << 3;
    pub const COMMS: u64 = 1 << 4;
    pub const ASSETS: u64 = 1 << 5;
    pub const ITEMS: u64 = 1 << 6;

    /// Full baseline feature mask supported by M3/M4.
    pub const ALL_BASELINE: u64 = ROLES | ENTITIES | FACILITY | HUD | COMMS | ASSETS | ITEMS;
}

/// Canonical playable & spectator roles.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoleId {
    Spectator = 0,
    ClassD = 1,
    Scientist = 2,
    FacilityGuard = 3,
    MtfPrivate = 4,
    MtfSergeant = 5,
    MtfCaptain = 6,
    ChaosConscript = 7,
    ChaosMarauder = 8,
    Scp173 = 9,
    Scp096 = 10,
    Scp049 = 11,
    Scp106 = 12,
    Scp939 = 13,
    Scp0492 = 14,
}

impl RoleId {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Spectator),
            1 => Ok(Self::ClassD),
            2 => Ok(Self::Scientist),
            3 => Ok(Self::FacilityGuard),
            4 => Ok(Self::MtfPrivate),
            5 => Ok(Self::MtfSergeant),
            6 => Ok(Self::MtfCaptain),
            7 => Ok(Self::ChaosConscript),
            8 => Ok(Self::ChaosMarauder),
            9 => Ok(Self::Scp173),
            10 => Ok(Self::Scp096),
            11 => Ok(Self::Scp049),
            12 => Ok(Self::Scp106),
            13 => Ok(Self::Scp939),
            14 => Ok(Self::Scp0492),
            other => Err(WireError::InvalidEnum {
                kind: "RoleId",
                value: other,
            }),
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn faction(self) -> Faction {
        match self {
            Self::Spectator => Faction::Spectator,
            Self::ClassD => Faction::ClassD,
            Self::Scientist => Faction::Scientist,
            Self::FacilityGuard | Self::MtfPrivate | Self::MtfSergeant | Self::MtfCaptain => {
                Faction::Mtf
            }
            Self::ChaosConscript | Self::ChaosMarauder => Faction::Chaos,
            Self::Scp173
            | Self::Scp096
            | Self::Scp049
            | Self::Scp106
            | Self::Scp939
            | Self::Scp0492 => Faction::Scp,
        }
    }

    pub const fn is_scp(self) -> bool {
        matches!(self.faction(), Faction::Scp)
    }

    pub const fn is_alive(self) -> bool {
        !matches!(self, Self::Spectator)
    }
}

/// Canonical factions for win conditions and UI grouping.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Faction {
    Spectator = 0,
    ClassD = 1,
    Scientist = 2,
    Mtf = 3,
    Chaos = 4,
    Scp = 5,
}

impl Faction {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Spectator),
            1 => Ok(Self::ClassD),
            2 => Ok(Self::Scientist),
            3 => Ok(Self::Mtf),
            4 => Ok(Self::Chaos),
            5 => Ok(Self::Scp),
            other => Err(WireError::InvalidEnum {
                kind: "Faction",
                value: other,
            }),
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Round lifecycle phases.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoundPhase {
    Lobby = 0,
    ActiveRound = 1,
    RoundEnding = 2,
}

impl RoundPhase {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Lobby),
            1 => Ok(Self::ActiveRound),
            2 => Ok(Self::RoundEnding),
            other => Err(WireError::InvalidEnum {
                kind: "RoundPhase",
                value: other,
            }),
        }
    }
}

/// Alpha Warhead state.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WarheadStatus {
    Idle = 0,
    Armed = 1,
    Detonating = 2,
    Detonated = 3,
}

impl WarheadStatus {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Idle),
            1 => Ok(Self::Armed),
            2 => Ok(Self::Detonating),
            3 => Ok(Self::Detonated),
            other => Err(WireError::InvalidEnum {
                kind: "WarheadStatus",
                value: other,
            }),
        }
    }
}

/// SCP anomaly entity kinds.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScpKind {
    Scp173 = 0,
    Scp096 = 1,
    Scp049 = 2,
    Scp106 = 3,
    Scp939 = 4,
    Scp0492 = 5,
}

impl ScpKind {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Scp173),
            1 => Ok(Self::Scp096),
            2 => Ok(Self::Scp049),
            3 => Ok(Self::Scp106),
            4 => Ok(Self::Scp939),
            5 => Ok(Self::Scp0492),
            other => Err(WireError::InvalidEnum {
                kind: "ScpKind",
                value: other,
            }),
        }
    }
}

/// Facility zones.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoneId {
    LightContainment = 0,
    HeavyContainment = 1,
    EntranceZone = 2,
    SurfaceZone = 3,
    PocketDimension = 4,
}

impl ZoneId {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::LightContainment),
            1 => Ok(Self::HeavyContainment),
            2 => Ok(Self::EntranceZone),
            3 => Ok(Self::SurfaceZone),
            4 => Ok(Self::PocketDimension),
            other => Err(WireError::InvalidEnum {
                kind: "ZoneId",
                value: other,
            }),
        }
    }
}

/// SCP custom item kinds.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScpItemKind {
    Keycard = 0,
    Medkit = 1,
    Painkillers = 2,
    Adrenaline = 3,
    Scp500 = 4,
    Flashlight = 5,
    Radio = 6,
    Com15 = 7,
    Fsp9 = 8,
    Crossvec = 9,
    E11Sr = 10,
    Logicer = 11,
    Scp018 = 12,
    Scp268 = 13,
    Scp207 = 14,
    MicroHid = 15,
}

impl ScpItemKind {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Keycard),
            1 => Ok(Self::Medkit),
            2 => Ok(Self::Painkillers),
            3 => Ok(Self::Adrenaline),
            4 => Ok(Self::Scp500),
            5 => Ok(Self::Flashlight),
            6 => Ok(Self::Radio),
            7 => Ok(Self::Com15),
            8 => Ok(Self::Fsp9),
            9 => Ok(Self::Crossvec),
            10 => Ok(Self::E11Sr),
            11 => Ok(Self::Logicer),
            12 => Ok(Self::Scp018),
            13 => Ok(Self::Scp268),
            14 => Ok(Self::Scp207),
            15 => Ok(Self::MicroHid),
            other => Err(WireError::InvalidEnum {
                kind: "ScpItemKind",
                value: other,
            }),
        }
    }
}

/// Full-screen HUD effect discriminators.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenEffectKind {
    None = 0,
    Blink = 1,
    Scp096Panic = 2,
    Scp106Corrosion = 3,
    Scp173SnapWarning = 4,
    WarheadFlash = 5,
    AdrenalineRush = 6,
    FlashlightGlare = 7,
}

impl ScreenEffectKind {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::None),
            1 => Ok(Self::Blink),
            2 => Ok(Self::Scp096Panic),
            3 => Ok(Self::Scp106Corrosion),
            4 => Ok(Self::Scp173SnapWarning),
            5 => Ok(Self::WarheadFlash),
            6 => Ok(Self::AdrenalineRush),
            7 => Ok(Self::FlashlightGlare),
            other => Err(WireError::InvalidEnum {
                kind: "ScreenEffectKind",
                value: other,
            }),
        }
    }
}

/// Radio range/frequency tier.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RadioChannel {
    Short = 0,
    Medium = 1,
    Long = 2,
    Ultra = 3,
}

impl RadioChannel {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Short),
            1 => Ok(Self::Medium),
            2 => Ok(Self::Long),
            3 => Ok(Self::Ultra),
            other => Err(WireError::InvalidEnum {
                kind: "RadioChannel",
                value: other,
            }),
        }
    }
}

/// Alpha Warhead control actions (`C->S`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WarheadAction {
    Arm = 0,
    Disarm = 1,
    StartDetonation = 2,
    CancelDetonation = 3,
}

impl WarheadAction {
    pub fn from_u8(value: u8) -> Result<Self, WireError> {
        match value {
            0 => Ok(Self::Arm),
            1 => Ok(Self::Disarm),
            2 => Ok(Self::StartDetonation),
            3 => Ok(Self::CancelDetonation),
            other => Err(WireError::InvalidEnum {
                kind: "WarheadAction",
                value: other,
            }),
        }
    }
}
