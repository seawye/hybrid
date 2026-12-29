//! Facility zones, procedural room-grid, doors, checkpoints, Gates A/B, Tesla gates,
//! elevators, Alpha Warhead, LCZ decontamination, and Intercom state.

use std::collections::BTreeMap;

use hybrid_plugin::{BlockPos, BlockState, Location, Result, Uuid, Vec3, WorldHandle, WorldMut};
use scp_items::{keycard_permissions, perms};
use scp_protocol::{FacilityMsg, RoleId, WarheadAction, WarheadStatus, ZoneId};
use scp_roles::KeycardTier;

/// Default Y-levels for vertical zone stratification inside a single facility world.
pub mod elevation {
    pub const POCKET_Y: i32 = -40;
    pub const LCZ_Y: i32 = 16;
    pub const HCZ_Y: i32 = 32;
    pub const EZ_Y: i32 = 48;
    pub const SURFACE_Y: i32 = 80;
}

/// Room archetype within the procedural facility grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomKind {
    Corridor,
    ClassDCells,
    ScientistOffices,
    LczArmory,
    LczCheckpoint,
    Scp173Chamber,
    Scp096Chamber,
    Scp049Chamber,
    Scp106Chamber,
    Scp939Chamber,
    WarheadSilo,
    HczCheckpoint,
    TeslaCorridor,
    IntercomRoom,
    GateA,
    GateB,
    SurfaceEscape,
}

/// A room cell in the procedural facility grid.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomNode {
    pub id: u16,
    pub zone: ZoneId,
    pub kind: RoomKind,
    pub grid_x: i32,
    pub grid_z: i32,
    pub origin: BlockPos,
}

impl RoomNode {
    pub fn center_vec3(&self) -> Vec3 {
        Vec3 {
            x: f64::from(self.origin.x) + 6.5,
            y: f64::from(self.origin.y) + 1.0,
            z: f64::from(self.origin.z) + 6.5,
        }
    }
}

/// Interactive door classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorKind {
    Standard,
    Containment,
    Armory,
    Checkpoint,
    Gate,
}

/// Interactive facility door tracked server-side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FacilityDoor {
    pub id: u32,
    pub pos: BlockPos,
    pub zone: ZoneId,
    pub kind: DoorKind,
    pub open: bool,
    pub locked: bool,
    pub destroyed: bool,
    pub breakable: bool,
    pub required_perms: u16,
    pub required_clearance: u8,
}

impl FacilityDoor {
    pub fn can_open_with(&self, tier: KeycardTier, is_scp106: bool) -> bool {
        if self.destroyed {
            return false;
        }
        if is_scp106 && self.kind != DoorKind::Gate {
            return true;
        }
        if self.locked {
            return false;
        }
        if self.required_perms == 0 {
            return true;
        }
        (keycard_permissions(tier) & self.required_perms) == self.required_perms
    }

    pub fn to_wire(&self) -> FacilityMsg {
        FacilityMsg::DoorState {
            x: self.pos.x,
            y: self.pos.y,
            z: self.pos.z,
            open: self.open || self.destroyed,
            locked: self.locked,
            required_clearance: self.required_clearance,
        }
    }
}

/// Tesla gate hazard in Heavy Containment.
#[derive(Clone, Debug, PartialEq)]
pub struct TeslaGate {
    pub id: u32,
    pub zone: ZoneId,
    pub center: Vec3,
    pub trigger_radius: f64,
    pub active: bool,
    pub shocking: bool,
    pub cooldown_ticks: u16,
    pub shock_ticks: u16,
}

impl TeslaGate {
    pub fn to_wire(&self) -> FacilityMsg {
        FacilityMsg::TeslaState {
            id: self.id,
            active: self.active,
            shocking: self.shocking,
        }
    }
}

/// Two-floor facility elevator shaft.
#[derive(Clone, Debug, PartialEq)]
pub struct Elevator {
    pub id: u16,
    pub name: &'static str,
    pub floor_a: Vec3,
    pub floor_b: Vec3,
    pub current_floor: u8,
    pub moving: bool,
    pub move_ticks_left: u16,
}

impl Elevator {
    pub fn call(&mut self) -> bool {
        if self.moving {
            return false;
        }
        self.moving = true;
        self.move_ticks_left = 40; // 2.0s travel time
        true
    }

    /// Advances elevator by one tick; returns `Some(new_floor)` when arrival completes.
    pub fn tick(&mut self) -> Option<u8> {
        if !self.moving {
            return None;
        }
        self.move_ticks_left = self.move_ticks_left.saturating_sub(1);
        if self.move_ticks_left == 0 {
            self.moving = false;
            self.current_floor = if self.current_floor == 0 { 1 } else { 0 };
            return Some(self.current_floor);
        }
        None
    }

    pub fn destination(&self) -> Vec3 {
        if self.current_floor == 0 {
            self.floor_a
        } else {
            self.floor_b
        }
    }

    pub fn to_wire(&self) -> FacilityMsg {
        FacilityMsg::ElevatorState {
            id: self.id,
            floor: self.current_floor,
            moving: self.moving,
        }
    }
}

/// Alpha Warhead state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlphaWarhead {
    pub armed: bool,
    pub status: WarheadStatus,
    pub remaining_ticks: u32,
    pub default_countdown_ticks: u32,
}

impl Default for AlphaWarhead {
    fn default() -> Self {
        Self {
            armed: false,
            status: WarheadStatus::Idle,
            remaining_ticks: 90 * 20,
            default_countdown_ticks: 90 * 20,
        }
    }
}

impl AlphaWarhead {
    pub fn handle_action(&mut self, action: WarheadAction) -> Result<(), &'static str> {
        if self.status == WarheadStatus::Detonated {
            return Err("warhead already detonated");
        }
        match action {
            WarheadAction::Arm => {
                self.armed = true;
                if self.status == WarheadStatus::Idle {
                    self.status = WarheadStatus::Armed;
                }
                Ok(())
            }
            WarheadAction::Disarm => {
                if self.status == WarheadStatus::Detonating {
                    return Err("cannot disarm while detonating; cancel detonation first");
                }
                self.armed = false;
                self.status = WarheadStatus::Idle;
                Ok(())
            }
            WarheadAction::StartDetonation => {
                if !self.armed {
                    return Err("warhead must be armed in silo first");
                }
                if self.status == WarheadStatus::Detonating {
                    return Err("detonation already in progress");
                }
                self.status = WarheadStatus::Detonating;
                self.remaining_ticks = self.default_countdown_ticks;
                Ok(())
            }
            WarheadAction::CancelDetonation => {
                if self.status != WarheadStatus::Detonating {
                    return Err("warhead is not detonating");
                }
                if self.remaining_ticks <= 10 * 20 {
                    return Err("too late to cancel warhead (T-10s lock)");
                }
                self.status = WarheadStatus::Armed;
                self.remaining_ticks = self.default_countdown_ticks;
                Ok(())
            }
        }
    }

    /// Ticks warhead by 1 server tick; returns `true` on the exact tick it detonates.
    pub fn tick(&mut self) -> bool {
        if self.status != WarheadStatus::Detonating {
            return false;
        }
        self.remaining_ticks = self.remaining_ticks.saturating_sub(1);
        if self.remaining_ticks == 0 {
            self.status = WarheadStatus::Detonated;
            return true;
        }
        false
    }

    pub fn remaining_secs(&self) -> u16 {
        u16::try_from(self.remaining_ticks.div_ceil(20)).unwrap_or(u16::MAX)
    }

    pub fn to_wire(&self) -> FacilityMsg {
        FacilityMsg::WarheadState {
            armed: self.armed,
            detonating: self.status == WarheadStatus::Detonating,
            remaining_secs: self.remaining_secs(),
            detonated: self.status == WarheadStatus::Detonated,
        }
    }
}

/// Light Containment Zone decontamination sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecontaminationState {
    pub remaining_ticks: u32,
    pub active: bool,
    pub tick_damage_interval: u16,
}

impl Default for DecontaminationState {
    fn default() -> Self {
        Self {
            remaining_ticks: 660 * 20, // 11 minutes
            active: false,
            tick_damage_interval: 0,
        }
    }
}

impl DecontaminationState {
    /// Ticks decontamination; returns `true` when LCZ gas damage should pulse this tick.
    pub fn tick(&mut self) -> bool {
        if !self.active {
            self.remaining_ticks = self.remaining_ticks.saturating_sub(1);
            if self.remaining_ticks == 0 {
                self.active = true;
            }
            return false;
        }
        self.tick_damage_interval = self.tick_damage_interval.saturating_add(1);
        if self.tick_damage_interval >= 20 {
            self.tick_damage_interval = 0;
            return true;
        }
        false
    }

    pub fn remaining_secs(&self) -> u16 {
        u16::try_from(self.remaining_ticks.div_ceil(20)).unwrap_or(u16::MAX)
    }
}

/// Facility Intercom broadcast state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IntercomState {
    pub active_speaker: Option<(Uuid, String)>,
    pub remaining_ticks: u16,
    pub cooldown_ticks: u16,
}

impl IntercomState {
    pub fn try_start(&mut self, speaker: Uuid, name: String) -> Result<(), &'static str> {
        if self.active_speaker.is_some() {
            return Err("intercom is already in use");
        }
        if self.cooldown_ticks > 0 {
            return Err("intercom is recharging");
        }
        self.active_speaker = Some((speaker, name));
        self.remaining_ticks = 20 * 20; // 20s broadcast
        Ok(())
    }

    pub fn stop(&mut self) {
        if self.active_speaker.take().is_some() {
            self.remaining_ticks = 0;
            self.cooldown_ticks = 90 * 20; // 90s cooldown
        }
    }

    pub fn tick(&mut self) {
        if self.active_speaker.is_some() {
            self.remaining_ticks = self.remaining_ticks.saturating_sub(1);
            if self.remaining_ticks == 0 {
                self.stop();
            }
        } else if self.cooldown_ticks > 0 {
            self.cooldown_ticks -= 1;
        }
    }

    pub fn remaining_ms(&self) -> u16 {
        self.remaining_ticks.saturating_mul(50)
    }
}

/// Zone-level environmental flags (blackout, lockdown).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoneFlags {
    pub blackout: bool,
    pub lockdown: bool,
}

/// Complete procedural facility layout & interactive runtime state.
#[derive(Clone, Debug)]
pub struct FacilityState {
    pub rooms: Vec<RoomNode>,
    pub doors: BTreeMap<(i32, i32, i32), FacilityDoor>,
    pub teslas: Vec<TeslaGate>,
    pub elevators: Vec<Elevator>,
    pub warhead: AlphaWarhead,
    pub decontamination: DecontaminationState,
    pub intercom: IntercomState,
    pub zone_flags: [ZoneFlags; 5],
    pub escape_zone_center: Vec3,
    pub escape_zone_radius: f64,
}

impl Default for FacilityState {
    fn default() -> Self {
        Self::generate_default()
    }
}

impl FacilityState {
    /// Deterministically generates the 4-tier facility grid (`LCZ`, `HCZ`, `EZ`, `Surface`)
    /// plus doors, Checkpoints, Gates A/B, Tesla gates, and elevators.
    pub fn generate_default() -> Self {
        let mut rooms = Vec::new();
        let mut doors = BTreeMap::new();
        let mut room_id = 1u16;
        let mut door_id = 1u32;

        // Helper to push a 14x14 room at grid (gx, gz) and elevation y.
        let mut push_room = |zone: ZoneId, kind: RoomKind, gx: i32, gz: i32, y: i32| {
            let origin = BlockPos {
                x: gx * 14,
                y,
                z: gz * 14,
            };
            rooms.push(RoomNode {
                id: room_id,
                zone,
                kind,
                grid_x: gx,
                grid_z: gz,
                origin,
            });
            room_id = room_id.saturating_add(1);
            origin
        };

        // Light Containment Zone (y = 16)
        let lcz_spawn = push_room(
            ZoneId::LightContainment,
            RoomKind::ClassDCells,
            0,
            0,
            elevation::LCZ_Y,
        );
        let lcz_sci = push_room(
            ZoneId::LightContainment,
            RoomKind::ScientistOffices,
            1,
            0,
            elevation::LCZ_Y,
        );
        let lcz_armory = push_room(
            ZoneId::LightContainment,
            RoomKind::LczArmory,
            2,
            0,
            elevation::LCZ_Y,
        );
        let lcz_173 = push_room(
            ZoneId::LightContainment,
            RoomKind::Scp173Chamber,
            0,
            1,
            elevation::LCZ_Y,
        );
        let lcz_cp = push_room(
            ZoneId::LightContainment,
            RoomKind::LczCheckpoint,
            1,
            1,
            elevation::LCZ_Y,
        );

        // Heavy Containment Zone (y = 32)
        let hcz_cp = push_room(
            ZoneId::HeavyContainment,
            RoomKind::HczCheckpoint,
            1,
            1,
            elevation::HCZ_Y,
        );
        let hcz_096 = push_room(
            ZoneId::HeavyContainment,
            RoomKind::Scp096Chamber,
            0,
            1,
            elevation::HCZ_Y,
        );
        let hcz_049 = push_room(
            ZoneId::HeavyContainment,
            RoomKind::Scp049Chamber,
            2,
            1,
            elevation::HCZ_Y,
        );
        let hcz_106 = push_room(
            ZoneId::HeavyContainment,
            RoomKind::Scp106Chamber,
            0,
            2,
            elevation::HCZ_Y,
        );
        let hcz_939 = push_room(
            ZoneId::HeavyContainment,
            RoomKind::Scp939Chamber,
            2,
            2,
            elevation::HCZ_Y,
        );
        let hcz_tesla = push_room(
            ZoneId::HeavyContainment,
            RoomKind::TeslaCorridor,
            1,
            2,
            elevation::HCZ_Y,
        );
        let hcz_warhead = push_room(
            ZoneId::HeavyContainment,
            RoomKind::WarheadSilo,
            1,
            3,
            elevation::HCZ_Y,
        );

        // Entrance Zone (y = 48)
        let ez_hub = push_room(
            ZoneId::EntranceZone,
            RoomKind::Corridor,
            1,
            2,
            elevation::EZ_Y,
        );
        let ez_intercom = push_room(
            ZoneId::EntranceZone,
            RoomKind::IntercomRoom,
            0,
            2,
            elevation::EZ_Y,
        );
        let ez_gate_a = push_room(ZoneId::EntranceZone, RoomKind::GateA, 1, 3, elevation::EZ_Y);
        let ez_gate_b = push_room(ZoneId::EntranceZone, RoomKind::GateB, 2, 2, elevation::EZ_Y);

        // Surface Zone (y = 80)
        let _surf_gate_a = push_room(
            ZoneId::SurfaceZone,
            RoomKind::GateA,
            1,
            3,
            elevation::SURFACE_Y,
        );
        let _surf_gate_b = push_room(
            ZoneId::SurfaceZone,
            RoomKind::GateB,
            2,
            2,
            elevation::SURFACE_Y,
        );
        let surf_escape = push_room(
            ZoneId::SurfaceZone,
            RoomKind::SurfaceEscape,
            0,
            3,
            elevation::SURFACE_Y,
        );

        let mut add_door = |pos: BlockPos,
                            zone: ZoneId,
                            kind: DoorKind,
                            required_perms: u16,
                            clearance: u8,
                            breakable: bool| {
            doors.insert(
                (pos.x, pos.y, pos.z),
                FacilityDoor {
                    id: door_id,
                    pos,
                    zone,
                    kind,
                    open: false,
                    locked: false,
                    destroyed: false,
                    breakable,
                    required_perms,
                    required_clearance: clearance,
                },
            );
            door_id = door_id.saturating_add(1);
        };

        // Doors placed along room thresholds
        add_door(
            BlockPos {
                x: lcz_spawn.x + 13,
                y: elevation::LCZ_Y + 1,
                z: lcz_spawn.z + 6,
            },
            ZoneId::LightContainment,
            DoorKind::Standard,
            0,
            0,
            true,
        );
        add_door(
            BlockPos {
                x: lcz_sci.x + 13,
                y: elevation::LCZ_Y + 1,
                z: lcz_sci.z + 6,
            },
            ZoneId::LightContainment,
            DoorKind::Armory,
            perms::ARMORY_1,
            2,
            false,
        );
        add_door(
            BlockPos {
                x: lcz_armory.x + 6,
                y: elevation::LCZ_Y + 1,
                z: lcz_armory.z + 13,
            },
            ZoneId::LightContainment,
            DoorKind::Armory,
            perms::ARMORY_1,
            2,
            false,
        );
        add_door(
            BlockPos {
                x: lcz_173.x + 13,
                y: elevation::LCZ_Y + 1,
                z: lcz_173.z + 6,
            },
            ZoneId::LightContainment,
            DoorKind::Containment,
            perms::CONTAINMENT_1,
            1,
            true,
        );
        add_door(
            BlockPos {
                x: lcz_cp.x + 6,
                y: elevation::LCZ_Y + 1,
                z: lcz_cp.z + 13,
            },
            ZoneId::LightContainment,
            DoorKind::Checkpoint,
            perms::CHECKPOINT,
            2,
            false,
        );

        add_door(
            BlockPos {
                x: hcz_cp.x + 6,
                y: elevation::HCZ_Y + 1,
                z: hcz_cp.z,
            },
            ZoneId::HeavyContainment,
            DoorKind::Checkpoint,
            perms::CHECKPOINT,
            2,
            false,
        );
        add_door(
            BlockPos {
                x: hcz_096.x + 13,
                y: elevation::HCZ_Y + 1,
                z: hcz_096.z + 6,
            },
            ZoneId::HeavyContainment,
            DoorKind::Containment,
            perms::CONTAINMENT_2,
            2,
            true,
        );
        add_door(
            BlockPos {
                x: hcz_049.x,
                y: elevation::HCZ_Y + 1,
                z: hcz_049.z + 6,
            },
            ZoneId::HeavyContainment,
            DoorKind::Containment,
            perms::CONTAINMENT_2,
            2,
            true,
        );
        add_door(
            BlockPos {
                x: hcz_106.x + 13,
                y: elevation::HCZ_Y + 1,
                z: hcz_106.z + 6,
            },
            ZoneId::HeavyContainment,
            DoorKind::Containment,
            perms::CONTAINMENT_3,
            3,
            false,
        );
        add_door(
            BlockPos {
                x: hcz_939.x,
                y: elevation::HCZ_Y + 1,
                z: hcz_939.z + 6,
            },
            ZoneId::HeavyContainment,
            DoorKind::Containment,
            perms::CONTAINMENT_2,
            2,
            true,
        );
        add_door(
            BlockPos {
                x: hcz_warhead.x + 6,
                y: elevation::HCZ_Y + 1,
                z: hcz_warhead.z,
            },
            ZoneId::HeavyContainment,
            DoorKind::Containment,
            perms::WARHEAD,
            4,
            false,
        );

        add_door(
            BlockPos {
                x: ez_hub.x,
                y: elevation::EZ_Y + 1,
                z: ez_hub.z + 6,
            },
            ZoneId::EntranceZone,
            DoorKind::Standard,
            perms::INTERCOM,
            3,
            true,
        );
        add_door(
            BlockPos {
                x: ez_intercom.x + 13,
                y: elevation::EZ_Y + 1,
                z: ez_intercom.z + 6,
            },
            ZoneId::EntranceZone,
            DoorKind::Containment,
            perms::INTERCOM,
            3,
            false,
        );
        add_door(
            BlockPos {
                x: ez_gate_a.x + 6,
                y: elevation::EZ_Y + 1,
                z: ez_gate_a.z,
            },
            ZoneId::EntranceZone,
            DoorKind::Gate,
            perms::GATE,
            3,
            false,
        );
        add_door(
            BlockPos {
                x: ez_gate_b.x,
                y: elevation::EZ_Y + 1,
                z: ez_gate_b.z + 6,
            },
            ZoneId::EntranceZone,
            DoorKind::Gate,
            perms::GATE,
            3,
            false,
        );

        let teslas = vec![TeslaGate {
            id: 1,
            zone: ZoneId::HeavyContainment,
            center: Vec3 {
                x: f64::from(hcz_tesla.x) + 6.5,
                y: f64::from(elevation::HCZ_Y) + 1.0,
                z: f64::from(hcz_tesla.z) + 6.5,
            },
            trigger_radius: 3.2,
            active: true,
            shocking: false,
            cooldown_ticks: 0,
            shock_ticks: 0,
        }];

        let elevators = vec![
            Elevator {
                id: 1,
                name: "LCZ-HCZ Elevator",
                floor_a: Vec3 {
                    x: f64::from(lcz_cp.x) + 6.5,
                    y: f64::from(elevation::LCZ_Y) + 1.0,
                    z: f64::from(lcz_cp.z) + 6.5,
                },
                floor_b: Vec3 {
                    x: f64::from(hcz_cp.x) + 6.5,
                    y: f64::from(elevation::HCZ_Y) + 1.0,
                    z: f64::from(hcz_cp.z) + 6.5,
                },
                current_floor: 0,
                moving: false,
                move_ticks_left: 0,
            },
            Elevator {
                id: 2,
                name: "HCZ-EZ Elevator",
                floor_a: Vec3 {
                    x: f64::from(hcz_tesla.x) + 10.5,
                    y: f64::from(elevation::HCZ_Y) + 1.0,
                    z: f64::from(hcz_tesla.z) + 6.5,
                },
                floor_b: Vec3 {
                    x: f64::from(ez_hub.x) + 10.5,
                    y: f64::from(elevation::EZ_Y) + 1.0,
                    z: f64::from(ez_hub.z) + 6.5,
                },
                current_floor: 0,
                moving: false,
                move_ticks_left: 0,
            },
            Elevator {
                id: 3,
                name: "Gate A Elevator",
                floor_a: Vec3 {
                    x: f64::from(ez_gate_a.x) + 6.5,
                    y: f64::from(elevation::EZ_Y) + 1.0,
                    z: f64::from(ez_gate_a.z) + 6.5,
                },
                floor_b: Vec3 {
                    x: f64::from(ez_gate_a.x) + 6.5,
                    y: f64::from(elevation::SURFACE_Y) + 1.0,
                    z: f64::from(ez_gate_a.z) + 6.5,
                },
                current_floor: 0,
                moving: false,
                move_ticks_left: 0,
            },
            Elevator {
                id: 4,
                name: "Gate B Elevator",
                floor_a: Vec3 {
                    x: f64::from(ez_gate_b.x) + 6.5,
                    y: f64::from(elevation::EZ_Y) + 1.0,
                    z: f64::from(ez_gate_b.z) + 6.5,
                },
                floor_b: Vec3 {
                    x: f64::from(ez_gate_b.x) + 6.5,
                    y: f64::from(elevation::SURFACE_Y) + 1.0,
                    z: f64::from(ez_gate_b.z) + 6.5,
                },
                current_floor: 0,
                moving: false,
                move_ticks_left: 0,
            },
        ];

        Self {
            rooms,
            doors,
            teslas,
            elevators,
            warhead: AlphaWarhead::default(),
            decontamination: DecontaminationState::default(),
            intercom: IntercomState::default(),
            zone_flags: [ZoneFlags::default(); 5],
            escape_zone_center: Vec3 {
                x: f64::from(surf_escape.x) + 6.5,
                y: f64::from(elevation::SURFACE_Y) + 1.0,
                z: f64::from(surf_escape.z) + 6.5,
            },
            escape_zone_radius: 5.5,
        }
    }

    /// Classifies a world position into a facility [`ZoneId`].
    pub fn zone_at(&self, pos: Vec3) -> ZoneId {
        if pos.y < 0.0 {
            ZoneId::PocketDimension
        } else if pos.y < 26.0 {
            ZoneId::LightContainment
        } else if pos.y < 42.0 {
            ZoneId::HeavyContainment
        } else if pos.y < 68.0 {
            ZoneId::EntranceZone
        } else {
            ZoneId::SurfaceZone
        }
    }

    /// Returns a canonical spawn location in `world` for `role`.
    pub fn spawn_location_for(&self, world: WorldHandle, role: RoleId) -> Location {
        let target_kind = match role {
            RoleId::ClassD => RoomKind::ClassDCells,
            RoleId::Scientist => RoomKind::ScientistOffices,
            RoleId::FacilityGuard => RoomKind::Corridor,
            RoleId::MtfPrivate | RoleId::MtfSergeant | RoleId::MtfCaptain => RoomKind::GateB,
            RoleId::ChaosConscript | RoleId::ChaosMarauder => RoomKind::GateA,
            RoleId::Scp173 => RoomKind::Scp173Chamber,
            RoleId::Scp096 => RoomKind::Scp096Chamber,
            RoleId::Scp049 | RoleId::Scp0492 => RoomKind::Scp049Chamber,
            RoleId::Scp106 => RoomKind::Scp106Chamber,
            RoleId::Scp939 => RoomKind::Scp939Chamber,
            RoleId::Spectator => RoomKind::SurfaceEscape,
        };
        let target_zone = match role {
            RoleId::MtfPrivate
            | RoleId::MtfSergeant
            | RoleId::MtfCaptain
            | RoleId::ChaosConscript
            | RoleId::ChaosMarauder
            | RoleId::Spectator => ZoneId::SurfaceZone,
            _ => scp_roles::profile_for(role).spawn_zone,
        };

        let pos = self
            .rooms
            .iter()
            .find(|r| r.kind == target_kind && r.zone == target_zone)
            .or_else(|| self.rooms.iter().find(|r| r.zone == target_zone))
            .map_or(
                Vec3 {
                    x: 6.5,
                    y: f64::from(elevation::SURFACE_Y) + 1.0,
                    z: 6.5,
                },
                RoomNode::center_vec3,
            );

        Location {
            world,
            pos,
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    pub fn is_in_escape_zone(&self, pos: Vec3) -> bool {
        let dx = pos.x - self.escape_zone_center.x;
        let dy = pos.y - self.escape_zone_center.y;
        let dz = pos.z - self.escape_zone_center.z;
        (dx * dx + dy * dy + dz * dz) <= (self.escape_zone_radius * self.escape_zone_radius)
    }

    /// Toggles a door if `tier` / `is_scp106` meets clearance requirements.
    pub fn interact_door(
        &mut self,
        pos: BlockPos,
        tier: KeycardTier,
        is_scp106: bool,
    ) -> std::result::Result<FacilityMsg, &'static str> {
        let door = self
            .doors
            .get_mut(&(pos.x, pos.y, pos.z))
            .ok_or("no registered facility door at position")?;
        if door.destroyed {
            return Err("door is destroyed");
        }
        if !door.can_open_with(tier, is_scp106) {
            return Err("insufficient keycard clearance");
        }
        door.open = !door.open;
        Ok(door.to_wire())
    }

    /// Breaks all breakable doors within `radius` of `center` (used by enraged SCP-096).
    pub fn break_doors_near(&mut self, center: Vec3, radius: f64) -> Vec<FacilityMsg> {
        let r2 = radius * radius;
        let mut updates = Vec::new();
        for door in self.doors.values_mut() {
            if door.destroyed || !door.breakable {
                continue;
            }
            let dx = f64::from(door.pos.x) + 0.5 - center.x;
            let dy = f64::from(door.pos.y) + 0.5 - center.y;
            let dz = f64::from(door.pos.z) + 0.5 - center.z;
            if dx * dx + dy * dy + dz * dz <= r2 {
                door.destroyed = true;
                door.open = true;
                updates.push(door.to_wire());
            }
        }
        updates
    }

    /// Sets blackout/lockdown on a zone.
    pub fn set_zone_blackout(&mut self, zone: ZoneId, blackout: bool) -> FacilityMsg {
        let idx = zone as usize;
        if let Some(flags) = self.zone_flags.get_mut(idx) {
            flags.blackout = blackout;
        }
        self.zone_sync_msg(zone)
    }

    pub fn zone_sync_msg(&self, zone: ZoneId) -> FacilityMsg {
        let flags = self
            .zone_flags
            .get(zone as usize)
            .copied()
            .unwrap_or_default();
        FacilityMsg::ZoneSync {
            zone_id: zone,
            blackout: flags.blackout,
            lockdown: flags.lockdown,
            decontamination_secs: if zone == ZoneId::LightContainment {
                self.decontamination.remaining_secs()
            } else {
                0
            },
        }
    }

    /// Steps Tesla gates against nearby living positions (`(uuid, pos)`), returning shocked UUIDs
    /// and any state transitions to broadcast.
    pub fn step_teslas(&mut self, actors: &[(Uuid, Vec3)]) -> (Vec<Uuid>, Vec<FacilityMsg>) {
        let mut shocked = Vec::new();
        let mut updates = Vec::new();

        for tesla in &mut self.teslas {
            if !tesla.active {
                continue;
            }
            let was_shocking = tesla.shocking;
            if tesla.shock_ticks > 0 {
                tesla.shock_ticks -= 1;
                if tesla.shock_ticks == 0 {
                    tesla.shocking = false;
                    tesla.cooldown_ticks = 30; // 1.5s cooldown
                }
            } else if tesla.cooldown_ticks > 0 {
                tesla.cooldown_ticks -= 1;
            } else {
                let r2 = tesla.trigger_radius * tesla.trigger_radius;
                let triggered = actors.iter().any(|&(_, p)| {
                    let dx = p.x - tesla.center.x;
                    let dy = p.y - tesla.center.y;
                    let dz = p.z - tesla.center.z;
                    dx * dx + dy * dy + dz * dz <= r2
                });
                if triggered {
                    tesla.shocking = true;
                    tesla.shock_ticks = 10; // 0.5s arc
                }
            }

            if tesla.shocking {
                let r2 = tesla.trigger_radius * tesla.trigger_radius;
                for &(uuid, p) in actors {
                    let dx = p.x - tesla.center.x;
                    let dy = p.y - tesla.center.y;
                    let dz = p.z - tesla.center.z;
                    if dx * dx + dy * dy + dz * dz <= r2 {
                        shocked.push(uuid);
                    }
                }
            }

            if tesla.shocking != was_shocking {
                updates.push(tesla.to_wire());
            }
        }

        (shocked, updates)
    }

    /// Deterministic cleanup for `RoundEnding -> Lobby`: restores all doors, locks,
    /// blackouts, Tesla gates, elevators, Warhead, Decontamination, and Intercom.
    pub fn reset_for_new_round(&mut self) {
        for door in self.doors.values_mut() {
            door.open = false;
            door.locked = false;
            door.destroyed = false;
        }
        for tesla in &mut self.teslas {
            tesla.active = true;
            tesla.shocking = false;
            tesla.cooldown_ticks = 0;
            tesla.shock_ticks = 0;
        }
        for elev in &mut self.elevators {
            elev.current_floor = 0;
            elev.moving = false;
            elev.move_ticks_left = 0;
        }
        self.warhead = AlphaWarhead::default();
        self.decontamination = DecontaminationState::default();
        self.intercom = IntercomState::default();
        self.zone_flags = [ZoneFlags::default(); 5];
    }

    /// Materializes room floors, walls, and door blocks into a live `WorldMut`.
    pub fn sync_doors_to_world(&self, world: &WorldMut<'_>) -> Result<()> {
        let air = BlockState::parse("minecraft:air")?;
        let door_mat = BlockState::parse("minecraft:iron_block")?;
        let gate_mat = BlockState::parse("minecraft:obsidian")?;

        for door in self.doors.values() {
            let block = if door.open || door.destroyed {
                air
            } else if door.kind == DoorKind::Gate {
                gate_mat
            } else {
                door_mat
            };
            // Doorways are 2 blocks tall.
            world.set_block_quietly(door.pos, block)?;
            world.set_block_quietly(
                BlockPos {
                    x: door.pos.x,
                    y: door.pos.y + 1,
                    z: door.pos.z,
                },
                block,
            )?;
        }
        Ok(())
    }

    /// Builds basic containment floors/ceilings for each generated room in `world`.
    pub fn build_rooms_into_world(&self, world: &WorldMut<'_>) -> Result<()> {
        let floor_lcz = BlockState::parse("minecraft:polished_andesite")?;
        let floor_hcz = BlockState::parse("minecraft:deepslate_tiles")?;
        let floor_ez = BlockState::parse("minecraft:quartz_bricks")?;
        let floor_surf = BlockState::parse("minecraft:stone_bricks")?;
        let wall_mat = BlockState::parse("minecraft:gray_concrete")?;

        for room in &self.rooms {
            let floor = match room.zone {
                ZoneId::LightContainment => floor_lcz,
                ZoneId::HeavyContainment => floor_hcz,
                ZoneId::EntranceZone => floor_ez,
                ZoneId::SurfaceZone | ZoneId::PocketDimension => floor_surf,
            };
            for dx in 0..14 {
                for dz in 0..14 {
                    let bx = room.origin.x + dx;
                    let bz = room.origin.z + dz;
                    world.set_block_quietly(
                        BlockPos {
                            x: bx,
                            y: room.origin.y,
                            z: bz,
                        },
                        floor,
                    )?;
                    let is_edge = dx == 0 || dx == 13 || dz == 0 || dz == 13;
                    if is_edge && !(dx == 6 || dz == 6) {
                        for dy in 1..=3 {
                            world.set_block_quietly(
                                BlockPos {
                                    x: bx,
                                    y: room.origin.y + dy,
                                    z: bz,
                                },
                                wall_mat,
                            )?;
                        }
                    }
                }
            }
        }
        self.sync_doors_to_world(world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn door_clearance_and_scp106_bypass() {
        let mut facility = FacilityState::generate_default();
        let warhead_door_pos = facility
            .doors
            .values()
            .find(|d| d.required_perms == perms::WARHEAD)
            .expect("warhead door exists")
            .pos;

        assert!(
            facility
                .interact_door(warhead_door_pos, KeycardTier::Guard, false)
                .is_err()
        );
        let msg = facility
            .interact_door(warhead_door_pos, KeycardTier::O5, false)
            .expect("O5 opens warhead door");
        assert!(matches!(msg, FacilityMsg::DoorState { open: true, .. }));

        // SCP-106 can bypass non-Gate containment doors
        assert!(
            facility
                .interact_door(warhead_door_pos, KeycardTier::None, true)
                .is_ok()
        );
    }

    #[test]
    fn warhead_arm_detonate_cancel_and_reset() {
        let mut facility = FacilityState::generate_default();
        assert!(
            facility
                .warhead
                .handle_action(WarheadAction::StartDetonation)
                .is_err()
        );
        facility
            .warhead
            .handle_action(WarheadAction::Arm)
            .expect("arm");
        facility
            .warhead
            .handle_action(WarheadAction::StartDetonation)
            .expect("start");
        assert_eq!(facility.warhead.status, WarheadStatus::Detonating);

        // Break a breakable door, then reset for new round
        let door_center = facility
            .doors
            .values()
            .find(|d| d.breakable)
            .expect("breakable door")
            .pos;
        let broken = facility.break_doors_near(
            Vec3 {
                x: f64::from(door_center.x),
                y: f64::from(door_center.y),
                z: f64::from(door_center.z),
            },
            2.0,
        );
        assert!(!broken.is_empty());

        facility.reset_for_new_round();
        assert_eq!(facility.warhead.status, WarheadStatus::Idle);
        assert!(!facility.warhead.armed);
        assert!(facility.doors.values().all(|d| !d.destroyed && !d.open));
    }

    #[test]
    fn tesla_shocks_nearby_actors() {
        let mut facility = FacilityState::generate_default();
        let center = facility.teslas[0].center;
        let p = Uuid::from_u128(99);
        let (shocked, updates) = facility.step_teslas(&[(p, center)]);
        assert_eq!(shocked, vec![p]);
        assert_eq!(updates.len(), 1);
    }
}
