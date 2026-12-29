//! Factions, roles, stats, loadouts, escape conversions, and respawn wave selection.

use hybrid_plugin::Uuid;
use scp_protocol::{Faction, RoleId, RoleMsg, ScpItemKind, ZoneId};

/// Converts a [`Uuid`] to big-endian wire bytes (`[u8; 16]`).
pub const fn uuid_bytes(uuid: Uuid) -> [u8; 16] {
    uuid.to_u128().to_be_bytes()
}

/// Converts big-endian wire bytes (`[u8; 16]`) to a [`Uuid`].
pub const fn uuid_from_bytes(bytes: [u8; 16]) -> Uuid {
    Uuid::from_u128(u128::from_be_bytes(bytes))
}

/// Compares two [`Uuid`] values by their 128-bit representations.
pub const fn uuid_eq(a: Uuid, b: Uuid) -> bool {
    a.to_u128() == b.to_u128()
}

/// Keycard clearance tier granted to a role or item.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeycardTier {
    None = 0,
    Janitor = 1,
    Scientist = 2,
    ZoneManager = 3,
    Guard = 4,
    MtfOperative = 5,
    FacilityManager = 6,
    O5 = 7,
}

/// Starter equipment entry for a role's loadout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadoutEntry {
    pub item: ScpItemKind,
    pub count: u8,
    pub keycard_tier: KeycardTier,
}

impl LoadoutEntry {
    pub const fn item(item: ScpItemKind, count: u8) -> Self {
        Self {
            item,
            count,
            keycard_tier: KeycardTier::None,
        }
    }

    pub const fn keycard(tier: KeycardTier) -> Self {
        Self {
            item: ScpItemKind::Keycard,
            count: 1,
            keycard_tier: tier,
        }
    }
}

/// Base attributes for a role.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoleProfile {
    pub role: RoleId,
    pub faction: Faction,
    pub max_hp: f32,
    pub stamina_max: f32,
    pub walk_speed: f64,
    pub sprint_speed: f64,
    pub clearance_level: u8,
    pub spawn_zone: ZoneId,
    pub display_name: &'static str,
    pub loadout: &'static [LoadoutEntry],
}

const LOADOUT_EMPTY: &[LoadoutEntry] = &[];
const LOADOUT_CLASS_D: &[LoadoutEntry] = &[LoadoutEntry::item(ScpItemKind::Flashlight, 1)];
const LOADOUT_SCIENTIST: &[LoadoutEntry] = &[
    LoadoutEntry::keycard(KeycardTier::Scientist),
    LoadoutEntry::item(ScpItemKind::Medkit, 1),
    LoadoutEntry::item(ScpItemKind::Flashlight, 1),
];
const LOADOUT_GUARD: &[LoadoutEntry] = &[
    LoadoutEntry::keycard(KeycardTier::Guard),
    LoadoutEntry::item(ScpItemKind::Fsp9, 1),
    LoadoutEntry::item(ScpItemKind::Medkit, 1),
    LoadoutEntry::item(ScpItemKind::Radio, 1),
    LoadoutEntry::item(ScpItemKind::Flashlight, 1),
];
const LOADOUT_MTF_PRIVATE: &[LoadoutEntry] = &[
    LoadoutEntry::keycard(KeycardTier::MtfOperative),
    LoadoutEntry::item(ScpItemKind::Crossvec, 1),
    LoadoutEntry::item(ScpItemKind::Medkit, 1),
    LoadoutEntry::item(ScpItemKind::Radio, 1),
];
const LOADOUT_MTF_SERGEANT: &[LoadoutEntry] = &[
    LoadoutEntry::keycard(KeycardTier::MtfOperative),
    LoadoutEntry::item(ScpItemKind::E11Sr, 1),
    LoadoutEntry::item(ScpItemKind::Medkit, 1),
    LoadoutEntry::item(ScpItemKind::Adrenaline, 1),
    LoadoutEntry::item(ScpItemKind::Radio, 1),
];
const LOADOUT_MTF_CAPTAIN: &[LoadoutEntry] = &[
    LoadoutEntry::keycard(KeycardTier::FacilityManager),
    LoadoutEntry::item(ScpItemKind::E11Sr, 1),
    LoadoutEntry::item(ScpItemKind::Medkit, 1),
    LoadoutEntry::item(ScpItemKind::Adrenaline, 1),
    LoadoutEntry::item(ScpItemKind::Radio, 1),
];
const LOADOUT_CHAOS_CONSCRIPT: &[LoadoutEntry] = &[
    LoadoutEntry::keycard(KeycardTier::MtfOperative),
    LoadoutEntry::item(ScpItemKind::Crossvec, 1),
    LoadoutEntry::item(ScpItemKind::Painkillers, 1),
    LoadoutEntry::item(ScpItemKind::Medkit, 1),
];
const LOADOUT_CHAOS_MARAUDER: &[LoadoutEntry] = &[
    LoadoutEntry::keycard(KeycardTier::FacilityManager),
    LoadoutEntry::item(ScpItemKind::Logicer, 1),
    LoadoutEntry::item(ScpItemKind::Medkit, 1),
    LoadoutEntry::item(ScpItemKind::Adrenaline, 1),
];

/// Returns the static gameplay profile for a role.
pub const fn profile_for(role: RoleId) -> RoleProfile {
    match role {
        RoleId::Spectator => RoleProfile {
            role,
            faction: Faction::Spectator,
            max_hp: 20.0,
            stamina_max: 0.0,
            walk_speed: 0.1,
            sprint_speed: 0.15,
            clearance_level: 0,
            spawn_zone: ZoneId::SurfaceZone,
            display_name: "Spectator",
            loadout: LOADOUT_EMPTY,
        },
        RoleId::ClassD => RoleProfile {
            role,
            faction: Faction::ClassD,
            max_hp: 100.0,
            stamina_max: 100.0,
            walk_speed: 0.10,
            sprint_speed: 0.145,
            clearance_level: 0,
            spawn_zone: ZoneId::LightContainment,
            display_name: "Class-D Personnel",
            loadout: LOADOUT_CLASS_D,
        },
        RoleId::Scientist => RoleProfile {
            role,
            faction: Faction::Scientist,
            max_hp: 100.0,
            stamina_max: 100.0,
            walk_speed: 0.10,
            sprint_speed: 0.145,
            clearance_level: 2,
            spawn_zone: ZoneId::LightContainment,
            display_name: "Scientist",
            loadout: LOADOUT_SCIENTIST,
        },
        RoleId::FacilityGuard => RoleProfile {
            role,
            faction: Faction::Mtf,
            max_hp: 100.0,
            stamina_max: 105.0,
            walk_speed: 0.105,
            sprint_speed: 0.15,
            clearance_level: 2,
            spawn_zone: ZoneId::EntranceZone,
            display_name: "Facility Guard",
            loadout: LOADOUT_GUARD,
        },
        RoleId::MtfPrivate => RoleProfile {
            role,
            faction: Faction::Mtf,
            max_hp: 110.0,
            stamina_max: 110.0,
            walk_speed: 0.105,
            sprint_speed: 0.155,
            clearance_level: 3,
            spawn_zone: ZoneId::SurfaceZone,
            display_name: "MTF Private",
            loadout: LOADOUT_MTF_PRIVATE,
        },
        RoleId::MtfSergeant => RoleProfile {
            role,
            faction: Faction::Mtf,
            max_hp: 120.0,
            stamina_max: 115.0,
            walk_speed: 0.108,
            sprint_speed: 0.158,
            clearance_level: 3,
            spawn_zone: ZoneId::SurfaceZone,
            display_name: "MTF Sergeant",
            loadout: LOADOUT_MTF_SERGEANT,
        },
        RoleId::MtfCaptain => RoleProfile {
            role,
            faction: Faction::Mtf,
            max_hp: 130.0,
            stamina_max: 120.0,
            walk_speed: 0.11,
            sprint_speed: 0.16,
            clearance_level: 4,
            spawn_zone: ZoneId::SurfaceZone,
            display_name: "MTF Captain",
            loadout: LOADOUT_MTF_CAPTAIN,
        },
        RoleId::ChaosConscript => RoleProfile {
            role,
            faction: Faction::Chaos,
            max_hp: 115.0,
            stamina_max: 110.0,
            walk_speed: 0.105,
            sprint_speed: 0.155,
            clearance_level: 3,
            spawn_zone: ZoneId::SurfaceZone,
            display_name: "Chaos Conscript",
            loadout: LOADOUT_CHAOS_CONSCRIPT,
        },
        RoleId::ChaosMarauder => RoleProfile {
            role,
            faction: Faction::Chaos,
            max_hp: 130.0,
            stamina_max: 115.0,
            walk_speed: 0.108,
            sprint_speed: 0.158,
            clearance_level: 4,
            spawn_zone: ZoneId::SurfaceZone,
            display_name: "Chaos Marauder",
            loadout: LOADOUT_CHAOS_MARAUDER,
        },
        _ => scp_profile(role),
    }
}

const fn scp_profile(role: RoleId) -> RoleProfile {
    match role {
        RoleId::Scp173 => RoleProfile {
            role,
            faction: Faction::Scp,
            max_hp: 4000.0,
            stamina_max: 0.0,
            walk_speed: 0.22,
            sprint_speed: 0.28,
            clearance_level: 0,
            spawn_zone: ZoneId::LightContainment,
            display_name: "SCP-173",
            loadout: LOADOUT_EMPTY,
        },
        RoleId::Scp096 => RoleProfile {
            role,
            faction: Faction::Scp,
            max_hp: 2500.0,
            stamina_max: 100.0,
            walk_speed: 0.09,
            sprint_speed: 0.27,
            clearance_level: 0,
            spawn_zone: ZoneId::HeavyContainment,
            display_name: "SCP-096",
            loadout: LOADOUT_EMPTY,
        },
        RoleId::Scp049 => RoleProfile {
            role,
            faction: Faction::Scp,
            max_hp: 2000.0,
            stamina_max: 100.0,
            walk_speed: 0.105,
            sprint_speed: 0.145,
            clearance_level: 0,
            spawn_zone: ZoneId::HeavyContainment,
            display_name: "SCP-049",
            loadout: LOADOUT_EMPTY,
        },
        RoleId::Scp106 => RoleProfile {
            role,
            faction: Faction::Scp,
            max_hp: 2200.0,
            stamina_max: 100.0,
            walk_speed: 0.098,
            sprint_speed: 0.14,
            clearance_level: 5,
            spawn_zone: ZoneId::HeavyContainment,
            display_name: "SCP-106",
            loadout: LOADOUT_EMPTY,
        },
        RoleId::Scp939 => RoleProfile {
            role,
            faction: Faction::Scp,
            max_hp: 2400.0,
            stamina_max: 140.0,
            walk_speed: 0.11,
            sprint_speed: 0.175,
            clearance_level: 0,
            spawn_zone: ZoneId::HeavyContainment,
            display_name: "SCP-939",
            loadout: LOADOUT_EMPTY,
        },
        _ => RoleProfile {
            role: RoleId::Scp0492,
            faction: Faction::Scp,
            max_hp: 400.0,
            stamina_max: 100.0,
            walk_speed: 0.102,
            sprint_speed: 0.14,
            clearance_level: 0,
            spawn_zone: ZoneId::HeavyContainment,
            display_name: "SCP-049-2",
            loadout: LOADOUT_EMPTY,
        },
    }
}

/// Checks whether two factions are hostile to each other (friendly fire off by default).
pub const fn are_hostile(attacker: Faction, victim: Faction) -> bool {
    !matches!(
        (attacker, victim),
        (Faction::Spectator, _)
            | (_, Faction::Spectator)
            | (
                Faction::ClassD | Faction::Chaos,
                Faction::ClassD | Faction::Chaos
            )
            | (
                Faction::Scientist | Faction::Mtf,
                Faction::Scientist | Faction::Mtf
            )
            | (Faction::Scp, Faction::Scp)
    )
}

/// Role conversion when a living human reaches the Surface Escape Zone.
pub const fn escape_conversion(role: RoleId, detained: bool) -> Option<RoleId> {
    match (role, detained) {
        (RoleId::ClassD, false) => Some(RoleId::ChaosConscript),
        (RoleId::ClassD, true) => Some(RoleId::MtfPrivate),
        (RoleId::Scientist, false) => Some(RoleId::MtfPrivate),
        (RoleId::Scientist, true) => Some(RoleId::ChaosConscript),
        _ => None,
    }
}

/// Per-player mutable role, HP, and stamina state tracked during a round.
#[derive(Clone, Debug)]
pub struct PlayerRoleState {
    pub uuid: Uuid,
    pub role: RoleId,
    pub hp: f32,
    pub max_hp: f32,
    pub stamina: f32,
    pub stamina_max: f32,
    pub sprinting: bool,
    pub detained: bool,
    pub escaped: bool,
}

impl PlayerRoleState {
    pub fn from_role(uuid: Uuid, role: RoleId) -> Self {
        let prof = profile_for(role);
        Self {
            uuid,
            role,
            hp: prof.max_hp,
            max_hp: prof.max_hp,
            stamina: prof.stamina_max,
            stamina_max: prof.stamina_max,
            sprinting: false,
            detained: false,
            escaped: false,
        }
    }

    /// Updates stamina for one server tick (`dt_secs = 0.05` at 20 TPS).
    pub fn tick_stamina(&mut self, dt_secs: f32) {
        if self.stamina_max <= 0.0 {
            return;
        }
        if self.sprinting {
            self.stamina = (self.stamina - 18.0 * dt_secs).max(0.0);
            if self.stamina <= 0.0 {
                self.sprinting = false;
            }
        } else {
            self.stamina = (self.stamina + 12.0 * dt_secs).min(self.stamina_max);
        }
    }

    pub fn to_role_assign(&self, respawn_wave_secs: u16) -> RoleMsg {
        let prof = profile_for(self.role);
        RoleMsg::RoleAssign {
            player_uuid: uuid_bytes(self.uuid),
            role_id: self.role,
            faction: prof.faction,
            max_hp: self.max_hp,
            stamina_max: self.stamina_max,
            clearance_level: prof.clearance_level,
            respawn_wave_secs,
        }
    }
}

/// Deterministic `SplitMix64` PRNG so role assignment and Pocket Dimension exits need no extra crates.
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        if slice.len() <= 1 {
            return;
        }
        for i in (1..slice.len()).rev() {
            let j = usize::try_from(self.next_u64() % ((i as u64) + 1)).unwrap_or(0);
            slice.swap(i, j);
        }
    }
}

/// Assigns initial round roles to a slice of online player UUIDs.
pub fn assign_initial_roles(players: &[Uuid], seed: u64) -> Vec<(Uuid, RoleId)> {
    let mut result = Vec::with_capacity(players.len());
    if players.is_empty() {
        return result;
    }

    let mut shuffled = players.to_vec();
    let mut rng = SplitMix64::new(seed);
    rng.shuffle(&mut shuffled);

    let scp_pool = [
        RoleId::Scp173,
        RoleId::Scp096,
        RoleId::Scp049,
        RoleId::Scp106,
        RoleId::Scp939,
    ];
    let mut scp_pool_shuffled = scp_pool;
    rng.shuffle(&mut scp_pool_shuffled);

    let total = shuffled.len();
    let scp_count = match total {
        0 | 1 => 0,
        2..=5 => 1,
        6..=11 => 2,
        12..=18 => 3,
        _ => 4,
    };

    for (idx, uuid) in shuffled.into_iter().enumerate() {
        let role = if idx < scp_count {
            scp_pool_shuffled[idx % scp_pool_shuffled.len()]
        } else {
            let human_idx = idx - scp_count;
            match human_idx % 5 {
                0 | 2 => RoleId::ClassD,
                1 => RoleId::Scientist,
                3 => RoleId::FacilityGuard,
                _ => {
                    if total >= 6 {
                        RoleId::ClassD
                    } else {
                        RoleId::Scientist
                    }
                }
            }
        };
        result.push((uuid, role));
    }

    result
}

/// Respawn wave team selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RespawnTeam {
    Mtf,
    Chaos,
}

/// Picks roles for a wave of spectators when a respawn wave triggers.
pub fn assign_respawn_wave(spectators: &[Uuid], team: RespawnTeam) -> Vec<(Uuid, RoleId)> {
    spectators
        .iter()
        .enumerate()
        .map(|(idx, &uuid)| {
            let role = match team {
                RespawnTeam::Mtf => match idx {
                    0 => RoleId::MtfCaptain,
                    1..=3 => RoleId::MtfSergeant,
                    _ => RoleId::MtfPrivate,
                },
                RespawnTeam::Chaos => match idx {
                    0..=1 => RoleId::ChaosMarauder,
                    _ => RoleId::ChaosConscript,
                },
            };
            (uuid, role)
        })
        .collect()
}

/// Counts living survivors per faction `[ClassD, Scientist, Mtf, Chaos, Scp]`.
pub fn count_survivors<'a>(states: impl IntoIterator<Item = &'a PlayerRoleState>) -> [u16; 5] {
    let mut counts = [0u16; 5];
    for s in states {
        match profile_for(s.role).faction {
            Faction::ClassD => counts[0] = counts[0].saturating_add(1),
            Faction::Scientist => counts[1] = counts[1].saturating_add(1),
            Faction::Mtf => counts[2] = counts[2].saturating_add(1),
            Faction::Chaos => counts[3] = counts[3].saturating_add(1),
            Faction::Scp => counts[4] = counts[4].saturating_add(1),
            Faction::Spectator => {}
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_roles_scale_with_player_count() {
        let p6: Vec<Uuid> = (1..=6).map(Uuid::from_u128).collect();
        let assigned = assign_initial_roles(&p6, 12345);
        assert_eq!(assigned.len(), 6);
        let scp_count = assigned.iter().filter(|(_, r)| r.is_scp()).count();
        assert_eq!(scp_count, 2);
        let class_d = assigned
            .iter()
            .filter(|(_, r)| *r == RoleId::ClassD)
            .count();
        assert!(class_d >= 1);
    }

    #[test]
    fn escape_conversions_and_friendly_fire() {
        assert_eq!(
            escape_conversion(RoleId::ClassD, false),
            Some(RoleId::ChaosConscript)
        );
        assert_eq!(
            escape_conversion(RoleId::ClassD, true),
            Some(RoleId::MtfPrivate)
        );
        assert_eq!(
            escape_conversion(RoleId::Scientist, false),
            Some(RoleId::MtfPrivate)
        );
        assert_eq!(
            escape_conversion(RoleId::Scientist, true),
            Some(RoleId::ChaosConscript)
        );
        assert_eq!(escape_conversion(RoleId::MtfCaptain, false), None);

        assert!(!are_hostile(Faction::Mtf, Faction::Scientist));
        assert!(!are_hostile(Faction::ClassD, Faction::Chaos));
        assert!(are_hostile(Faction::Mtf, Faction::ClassD));
        assert!(are_hostile(Faction::Scp, Faction::ClassD));
        assert!(!are_hostile(Faction::Scp, Faction::Scp));
    }

    #[test]
    fn respawn_wave_assigns_hierarchy() {
        let specs: Vec<Uuid> = (10..=15).map(Uuid::from_u128).collect();
        let mtf = assign_respawn_wave(&specs, RespawnTeam::Mtf);
        assert_eq!(mtf[0].1, RoleId::MtfCaptain);
        assert_eq!(mtf[1].1, RoleId::MtfSergeant);
        assert_eq!(mtf[4].1, RoleId::MtfPrivate);

        let chaos = assign_respawn_wave(&specs, RespawnTeam::Chaos);
        assert_eq!(chaos[0].1, RoleId::ChaosMarauder);
        assert_eq!(chaos[2].1, RoleId::ChaosConscript);
    }
}
