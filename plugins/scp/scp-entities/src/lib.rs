//! Server-authoritative SCP anomaly state machines (`SCP-173`, `SCP-096`, `SCP-049`,
//! `SCP-106`, `SCP-939`, `SCP-049-2`) and line-of-sight verification.

use std::collections::{BTreeMap, BTreeSet};

use hybrid_plugin::abi::worlds::{ray_hit, raytrace_flag};
use hybrid_plugin::{Uuid, Vec3, WorldMut};
use scp_facility::{FacilityState, elevation};
use scp_protocol::{EntityMsg, FacilityMsg, RoleId, ScpKind, ScreenEffectKind};
use scp_roles::{SplitMix64, uuid_bytes, uuid_eq};

/// Abstract line-of-sight query so gameplay ticks work identically over `WorldMut::raytrace`
/// and deterministic headless tests.
pub trait LosChecker {
    fn has_line_of_sight(&self, from: Vec3, to: Vec3, ignore: Uuid) -> bool;
}

/// Live `hybrid-plugin` implementation backed by [`WorldMut::raytrace`].
#[derive(Debug)]
pub struct HybridWorldLos<'a, 'c> {
    world: &'a WorldMut<'c>,
}

impl<'a, 'c> HybridWorldLos<'a, 'c> {
    pub fn new(world: &'a WorldMut<'c>) -> Self {
        Self { world }
    }
}

impl LosChecker for HybridWorldLos<'_, '_> {
    fn has_line_of_sight(&self, from: Vec3, to: Vec3, ignore: Uuid) -> bool {
        match self.world.raytrace(from, to, raytrace_flag::BLOCKS, ignore) {
            Ok(hit) => hit.kind == ray_hit::MISS,
            Err(_) => false,
        }
    }
}

/// Converts Minecraft `(yaw_deg, pitch_deg)` into a normalized forward unit vector.
/// Minecraft yaw 0 faces +Z, +90 faces -X, -90 faces +X; pitch +90 looks down (-Y).
pub fn forward_vec(yaw_deg: f32, pitch_deg: f32) -> Vec3 {
    let yaw = f64::from(yaw_deg).to_radians();
    let pitch = f64::from(pitch_deg).to_radians();
    let cos_p = pitch.cos();
    Vec3 {
        x: -yaw.sin() * cos_p,
        y: -pitch.sin(),
        z: yaw.cos() * cos_p,
    }
}

/// Cosine of angle between viewer's forward direction and vector `viewer_eye -> target`.
pub fn view_angle_cos(viewer_eye: Vec3, yaw_deg: f32, pitch_deg: f32, target: Vec3) -> f64 {
    let dx = target.x - viewer_eye.x;
    let dy = target.y - viewer_eye.y;
    let dz = target.z - viewer_eye.z;
    let len = (dx * dx + dy * dy + dz * dz).sqrt();
    if len <= 1e-6 {
        return 1.0;
    }
    let fwd = forward_vec(yaw_deg, pitch_deg);
    (fwd.x * dx + fwd.y * dy + fwd.z * dz) / len
}

pub fn dist_sq(a: Vec3, b: Vec3) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    let dz = a.z - b.z;
    dx * dx + dy * dy + dz * dz
}

/// Snapshot of a living actor in the world for tick-level SCP evaluation.
#[derive(Clone, Debug)]
pub struct ActorSnapshot {
    pub uuid: Uuid,
    pub role: RoleId,
    pub pos: Vec3,
    pub eye_pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub alive: bool,
    pub invisible: bool,
}

/// Per-viewer server-authoritative blink state (anti-cheat against missing/falsified `BlinkReport`).
#[derive(Clone, Debug)]
pub struct ViewerBlinkState {
    pub cycle_ms: u16,
    pub blink_window_ms: u16,
    pub elapsed_ms: u16,
    pub active_blink_ms: u16,
    pub last_client_report_tick: u64,
}

impl Default for ViewerBlinkState {
    fn default() -> Self {
        Self {
            cycle_ms: 3800,
            blink_window_ms: 250,
            elapsed_ms: 0,
            active_blink_ms: 0,
            last_client_report_tick: 0,
        }
    }
}

impl ViewerBlinkState {
    pub fn is_blinking(&self) -> bool {
        self.active_blink_ms > 0
    }

    pub fn remaining_until_blink_ms(&self) -> u16 {
        self.cycle_ms.saturating_sub(self.elapsed_ms)
    }

    /// Advances server blink timer by `dt_ms`; enforces mandatory blink even if client suppresses reports.
    pub fn tick(&mut self, dt_ms: u16) {
        if self.active_blink_ms > 0 {
            self.active_blink_ms = self.active_blink_ms.saturating_sub(dt_ms);
            return;
        }
        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        if self.elapsed_ms >= self.cycle_ms {
            self.elapsed_ms = 0;
            self.active_blink_ms = self.blink_window_ms;
        }
    }

    /// Accepts a client `BlinkReport` only within anti-cheat bounds (never extends open-eye period beyond `cycle_ms`).
    pub fn apply_client_report(&mut self, tick: u64, blinking: bool) {
        // Rate-limit: ignore reports closer than 4 ticks (200ms)
        if tick.saturating_sub(self.last_client_report_tick) < 4 {
            return;
        }
        self.last_client_report_tick = tick;
        if blinking && self.active_blink_ms == 0 {
            // Allow player-initiated voluntary blink; resets cycle only after blink completes.
            self.active_blink_ms = self.blink_window_ms;
            self.elapsed_ms = 0;
        }
    }
}

/// Tantrum hazard puddle created by `SCP-173`.
#[derive(Clone, Debug)]
pub struct TantrumHazard {
    pub pos: Vec3,
    pub remaining_ticks: u16,
}

/// `SCP-173` ("The Sculpture") server-authoritative controller.
#[derive(Clone, Debug)]
pub struct Scp173State {
    pub entity_uuid: Uuid,
    pub pos: Vec3,
    pub yaw: f32,
    pub observed: bool,
    pub snap_cooldown_ticks: u16,
    pub tantrum_cooldown_ticks: u16,
    pub tantrums: Vec<TantrumHazard>,
}

impl Scp173State {
    pub fn new(entity_uuid: Uuid, pos: Vec3) -> Self {
        Self {
            entity_uuid,
            pos,
            yaw: 0.0,
            observed: false,
            snap_cooldown_ticks: 0,
            tantrum_cooldown_ticks: 0,
            tantrums: Vec::new(),
        }
    }

    pub fn try_tantrum(&mut self) -> Result<(), &'static str> {
        if self.tantrum_cooldown_ticks > 0 {
            return Err("tantrum on cooldown");
        }
        self.tantrum_cooldown_ticks = 20 * 20; // 20s cooldown
        self.tantrums.push(TantrumHazard {
            pos: self.pos,
            remaining_ticks: 6 * 20, // 6s duration
        });
        Ok(())
    }

    /// Evaluates observation across all living non-SCP viewers and performs snap/kill when unobserved.
    /// Returns `(killed_victim, observed_now)`.
    pub fn tick(
        &mut self,
        actors: &[ActorSnapshot],
        blinks: &BTreeMap<u128, ViewerBlinkState>,
        los: &dyn LosChecker,
    ) -> (Option<Uuid>, bool) {
        self.snap_cooldown_ticks = self.snap_cooldown_ticks.saturating_sub(1);
        self.tantrum_cooldown_ticks = self.tantrum_cooldown_ticks.saturating_sub(1);
        for t in &mut self.tantrums {
            t.remaining_ticks = t.remaining_ticks.saturating_sub(1);
        }
        self.tantrums.retain(|t| t.remaining_ticks > 0);

        let scp_eye = Vec3 {
            x: self.pos.x,
            y: self.pos.y + 1.5,
            z: self.pos.z,
        };
        let mut is_observed = false;
        let mut nearest_victim: Option<(f64, Uuid, Vec3)> = None;

        for actor in actors {
            if !actor.alive || actor.role.is_scp() || uuid_eq(actor.uuid, self.entity_uuid) {
                continue;
            }
            let d2 = dist_sq(actor.eye_pos, scp_eye);
            if d2 <= 48.0 * 48.0 {
                let is_blinking = blinks
                    .get(&actor.uuid.to_u128())
                    .is_some_and(ViewerBlinkState::is_blinking);
                if !is_blinking {
                    let cos_ang = view_angle_cos(actor.eye_pos, actor.yaw, actor.pitch, scp_eye);
                    // ~57 degree half-FOV cone
                    if cos_ang >= 0.54 && los.has_line_of_sight(actor.eye_pos, scp_eye, actor.uuid)
                    {
                        is_observed = true;
                    }
                }
            }
            if !actor.invisible {
                match nearest_victim {
                    None => nearest_victim = Some((d2, actor.uuid, actor.pos)),
                    Some((best_d2, _, _)) if d2 < best_d2 => {
                        nearest_victim = Some((d2, actor.uuid, actor.pos));
                    }
                    Some(_) => {}
                }
            }
        }

        self.observed = is_observed;
        if is_observed {
            return (None, true);
        }

        if let Some((d2, victim, victim_pos)) = nearest_victim {
            // Unobserved lethal snap within 3.2 blocks
            if d2 <= 3.2 * 3.2 && self.snap_cooldown_ticks == 0 {
                self.pos = victim_pos;
                self.snap_cooldown_ticks = 20; // 1.0s between snaps
                return (Some(victim), false);
            }
        }
        (None, false)
    }

    pub fn to_wire(&self) -> EntityMsg {
        EntityMsg::ScpEntityState {
            entity_uuid: uuid_bytes(self.entity_uuid),
            state: u8::from(!self.observed),
            anim_id: u8::from(!self.observed),
            rage_pct: if self.observed { 0.0 } else { 1.0 },
            x: self.pos.x,
            y: self.pos.y,
            z: self.pos.z,
            yaw: self.yaw,
        }
    }
}

/// `SCP-096` behavioral phase.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scp096Phase {
    Docile = 0,
    Windup = 1,
    Enraged = 2,
    CalmDown = 3,
}

/// Output produced by one `SCP-096` tick.
#[derive(Clone, Debug, Default)]
pub struct Scp096TickOutput {
    pub killed_targets: Vec<Uuid>,
    pub newly_triggered_targets: Vec<Uuid>,
    pub broken_doors: Vec<FacilityMsg>,
}

/// `SCP-096` ("The Shy Guy") server-authoritative controller.
#[derive(Clone, Debug)]
pub struct Scp096State {
    pub entity_uuid: Uuid,
    pub pos: Vec3,
    pub yaw: f32,
    pub phase: Scp096Phase,
    pub phase_ticks_left: u16,
    pub targets: BTreeSet<u128>,
}

impl Scp096State {
    pub fn new(entity_uuid: Uuid, pos: Vec3) -> Self {
        Self {
            entity_uuid,
            pos,
            yaw: 0.0,
            phase: Scp096Phase::Docile,
            phase_ticks_left: 0,
            targets: BTreeSet::new(),
        }
    }

    pub fn is_movement_locked(&self) -> bool {
        matches!(self.phase, Scp096Phase::Windup | Scp096Phase::CalmDown)
    }

    pub fn tick(
        &mut self,
        actors: &[ActorSnapshot],
        los: &dyn LosChecker,
        facility: &mut FacilityState,
    ) -> Scp096TickOutput {
        let mut out = Scp096TickOutput::default();
        let face_pos = Vec3 {
            x: self.pos.x,
            y: self.pos.y + 1.65,
            z: self.pos.z,
        };

        // Check face-LOS triggers during Docile, Windup, or Enraged.
        let mut just_triggered_windup = false;
        if self.phase != Scp096Phase::CalmDown {
            for actor in actors {
                if !actor.alive || actor.role.is_scp() || uuid_eq(actor.uuid, self.entity_uuid) {
                    continue;
                }
                let actor_key = actor.uuid.to_u128();
                if self.targets.contains(&actor_key) {
                    continue;
                }
                if dist_sq(actor.eye_pos, face_pos) > 40.0 * 40.0 {
                    continue;
                }
                let cos_ang = view_angle_cos(actor.eye_pos, actor.yaw, actor.pitch, face_pos);
                if cos_ang >= 0.82 && los.has_line_of_sight(actor.eye_pos, face_pos, actor.uuid) {
                    self.targets.insert(actor_key);
                    out.newly_triggered_targets.push(actor.uuid);
                    if self.phase == Scp096Phase::Docile {
                        self.phase = Scp096Phase::Windup;
                        self.phase_ticks_left = 90; // 4.5s windup
                        just_triggered_windup = true;
                    } else if self.phase == Scp096Phase::Enraged {
                        self.phase_ticks_left = self.phase_ticks_left.max(120);
                    }
                }
            }
        }

        match self.phase {
            Scp096Phase::Docile => {}
            Scp096Phase::Windup => {
                if !just_triggered_windup {
                    self.phase_ticks_left = self.phase_ticks_left.saturating_sub(1);
                    if self.phase_ticks_left == 0 {
                        self.phase = Scp096Phase::Enraged;
                        self.phase_ticks_left = 280; // 14s rage
                    }
                }
            }
            Scp096Phase::Enraged => {
                // Break breakable doors near enraged SCP-096
                out.broken_doors = facility.break_doors_near(self.pos, 2.5);
                // Kill any tracked target within melee reach
                for actor in actors {
                    if actor.alive
                        && self.targets.contains(&actor.uuid.to_u128())
                        && dist_sq(actor.pos, self.pos) <= 2.6 * 2.6
                    {
                        out.killed_targets.push(actor.uuid);
                    }
                }
                for dead in &out.killed_targets {
                    self.targets.remove(&dead.to_u128());
                }

                self.phase_ticks_left = self.phase_ticks_left.saturating_sub(1);
                if self.phase_ticks_left == 0 || self.targets.is_empty() {
                    self.targets.clear();
                    self.phase = Scp096Phase::CalmDown;
                    self.phase_ticks_left = 60; // 3.0s calm down
                }
            }
            Scp096Phase::CalmDown => {
                self.phase_ticks_left = self.phase_ticks_left.saturating_sub(1);
                if self.phase_ticks_left == 0 {
                    self.phase = Scp096Phase::Docile;
                }
            }
        }

        out
    }

    pub fn to_wire(&self) -> EntityMsg {
        let rage_pct = match self.phase {
            Scp096Phase::Docile => 0.0,
            Scp096Phase::Windup => 1.0 - f32::from(self.phase_ticks_left) / 90.0,
            Scp096Phase::Enraged => 1.0,
            Scp096Phase::CalmDown => f32::from(self.phase_ticks_left) / 60.0,
        };
        EntityMsg::ScpEntityState {
            entity_uuid: uuid_bytes(self.entity_uuid),
            state: self.phase as u8,
            anim_id: self.phase as u8,
            rage_pct: rage_pct.clamp(0.0, 1.0),
            x: self.pos.x,
            y: self.pos.y,
            z: self.pos.z,
            yaw: self.yaw,
        }
    }
}

/// Human corpse available for `SCP-049` resurrection.
#[derive(Clone, Debug)]
pub struct CorpseRecord {
    pub corpse_id: u64,
    pub victim_uuid: Uuid,
    pub pos: Vec3,
    pub decay_ticks: u16,
    pub resurrected: bool,
}

/// `SCP-049` ("The Plague Doctor") state.
#[derive(Clone, Debug)]
pub struct Scp049State {
    pub entity_uuid: Uuid,
    pub pos: Vec3,
    pub yaw: f32,
    pub touch_cooldown_ticks: u16,
    pub good_sense_cooldown_ticks: u16,
    pub good_sense_target: Option<Uuid>,
    pub revive_channel: Option<(u64, u16)>, // (corpse_id, remaining_ticks)
}

impl Scp049State {
    pub fn new(entity_uuid: Uuid, pos: Vec3) -> Self {
        Self {
            entity_uuid,
            pos,
            yaw: 0.0,
            touch_cooldown_ticks: 0,
            good_sense_cooldown_ticks: 0,
            good_sense_target: None,
            revive_channel: None,
        }
    }

    pub fn try_touch_attack(&mut self, target_pos: Vec3) -> bool {
        if self.touch_cooldown_ticks > 0 {
            return false;
        }
        if dist_sq(self.pos, target_pos) > 2.8 * 2.8 {
            return false;
        }
        self.touch_cooldown_ticks = 30; // 1.5s
        true
    }

    pub fn start_resurrection(&mut self, corpse: &CorpseRecord) -> Result<(), &'static str> {
        if corpse.resurrected {
            return Err("corpse already resurrected");
        }
        if dist_sq(self.pos, corpse.pos) > 3.5 * 3.5 {
            return Err("too far from corpse");
        }
        self.revive_channel = Some((corpse.corpse_id, 80)); // 4.0s channel
        Ok(())
    }

    pub fn trigger_good_sense(&mut self, actors: &[ActorSnapshot]) -> Option<Uuid> {
        if self.good_sense_cooldown_ticks > 0 {
            return None;
        }
        let best = actors
            .iter()
            .filter(|a| a.alive && !a.role.is_scp() && !a.invisible)
            .map(|a| (dist_sq(self.pos, a.pos), a.uuid))
            .filter(|(d2, _)| *d2 <= 32.0 * 32.0)
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, id)| id);
        if best.is_some() {
            self.good_sense_target = best;
            self.good_sense_cooldown_ticks = 25 * 20; // 25s
        }
        best
    }

    /// Ticks cooldowns and 4s resurrection channel; returns `Some(victim_uuid)` to spawn `SCP-049-2`.
    pub fn tick(&mut self, corpses: &mut [CorpseRecord]) -> Option<Uuid> {
        self.touch_cooldown_ticks = self.touch_cooldown_ticks.saturating_sub(1);
        self.good_sense_cooldown_ticks = self.good_sense_cooldown_ticks.saturating_sub(1);

        let (cid, rem) = self.revive_channel?;
        let Some(corpse) = corpses.iter_mut().find(|c| c.corpse_id == cid) else {
            self.revive_channel = None;
            return None;
        };
        if corpse.resurrected || dist_sq(self.pos, corpse.pos) > 3.5 * 3.5 {
            self.revive_channel = None;
            return None;
        }
        if rem <= 1 {
            corpse.resurrected = true;
            self.revive_channel = None;
            return Some(corpse.victim_uuid);
        }
        self.revive_channel = Some((cid, rem - 1));
        None
    }

    pub fn to_wire(&self) -> EntityMsg {
        EntityMsg::ScpEntityState {
            entity_uuid: uuid_bytes(self.entity_uuid),
            state: u8::from(self.revive_channel.is_some()),
            anim_id: if self.revive_channel.is_some() { 2 } else { 0 },
            rage_pct: if self.good_sense_target.is_some() {
                1.0
            } else {
                0.0
            },
            x: self.pos.x,
            y: self.pos.y,
            z: self.pos.z,
            yaw: self.yaw,
        }
    }
}

/// Outcome of stepping into a Pocket Dimension exit door.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PocketExitOutcome {
    Escaped,
    Lethal,
}

/// `SCP-106` Pocket Dimension with 8 randomized exit doors (1 escape, 7 lethal).
#[derive(Clone, Debug)]
pub struct PocketDimensionState {
    pub center: Vec3,
    pub exit_doors: [(Vec3, PocketExitOutcome); 8],
    pub captives: BTreeSet<u128>,
    pub corrosion_tick_counter: u16,
}

impl PocketDimensionState {
    pub fn new(seed: u64) -> Self {
        let center = Vec3 {
            x: 0.0,
            y: f64::from(elevation::POCKET_Y) + 1.0,
            z: 0.0,
        };
        let mut rng = SplitMix64::new(seed);
        let escape_idx = usize::try_from(rng.next_u64() % 8).unwrap_or(0);
        let mut doors = [(center, PocketExitOutcome::Lethal); 8];
        for (i, slot) in doors.iter_mut().enumerate() {
            let angle = f64::from(u8::try_from(i).unwrap_or(0)) * std::f64::consts::TAU / 8.0;
            let door_pos = Vec3 {
                x: center.x + angle.cos() * 10.0,
                y: center.y,
                z: center.z + angle.sin() * 10.0,
            };
            let outcome = if i == escape_idx {
                PocketExitOutcome::Escaped
            } else {
                PocketExitOutcome::Lethal
            };
            *slot = (door_pos, outcome);
        }
        Self {
            center,
            exit_doors: doors,
            captives: BTreeSet::new(),
            corrosion_tick_counter: 0,
        }
    }

    pub fn reroll_exits(&mut self, seed: u64) {
        let captives = std::mem::take(&mut self.captives);
        *self = Self::new(seed);
        self.captives = captives;
    }

    pub fn check_exit(&mut self, uuid: Uuid, pos: Vec3) -> Option<PocketExitOutcome> {
        let key = uuid.to_u128();
        if !self.captives.contains(&key) {
            return None;
        }
        for &(door_pos, outcome) in &self.exit_doors {
            if dist_sq(pos, door_pos) <= 2.2 * 2.2 {
                self.captives.remove(&key);
                return Some(outcome);
            }
        }
        None
    }

    pub fn reset(&mut self, seed: u64) {
        self.captives.clear();
        self.corrosion_tick_counter = 0;
        self.reroll_exits(seed);
    }
}

/// `SCP-106` ("The Old Man") state.
#[derive(Clone, Debug)]
pub struct Scp106State {
    pub entity_uuid: Uuid,
    pub pos: Vec3,
    pub yaw: f32,
    pub submerged: bool,
    pub stalk_ticks_left: u16,
    pub stalk_cooldown_ticks: u16,
    pub attack_cooldown_ticks: u16,
}

impl Scp106State {
    pub fn new(entity_uuid: Uuid, pos: Vec3) -> Self {
        Self {
            entity_uuid,
            pos,
            yaw: 0.0,
            submerged: false,
            stalk_ticks_left: 0,
            stalk_cooldown_ticks: 0,
            attack_cooldown_ticks: 0,
        }
    }

    pub fn start_stalk(&mut self) -> Result<(), &'static str> {
        if self.submerged {
            return Err("already submerged");
        }
        if self.stalk_cooldown_ticks > 0 {
            return Err("stalk on cooldown");
        }
        self.submerged = true;
        self.stalk_ticks_left = 200; // 10s
        Ok(())
    }

    pub fn emerge(&mut self, at: Vec3) {
        self.submerged = false;
        self.stalk_ticks_left = 0;
        self.stalk_cooldown_ticks = 300; // 15s
        self.pos = at;
    }

    pub fn try_corrode_capture(
        &mut self,
        victim: Uuid,
        victim_pos: Vec3,
        pocket: &mut PocketDimensionState,
    ) -> Result<f32, &'static str> {
        if self.submerged {
            return Err("cannot attack while submerged");
        }
        if self.attack_cooldown_ticks > 0 {
            return Err("attack on cooldown");
        }
        if dist_sq(self.pos, victim_pos) > 2.8 * 2.8 {
            return Err("target out of reach");
        }
        self.attack_cooldown_ticks = 30; // 1.5s
        pocket.captives.insert(victim.to_u128());
        Ok(35.0) // initial corrosion damage + Pocket Dimension teleport
    }

    pub fn tick(&mut self) {
        self.attack_cooldown_ticks = self.attack_cooldown_ticks.saturating_sub(1);
        self.stalk_cooldown_ticks = self.stalk_cooldown_ticks.saturating_sub(1);
        if self.submerged {
            self.stalk_ticks_left = self.stalk_ticks_left.saturating_sub(1);
            if self.stalk_ticks_left == 0 {
                self.emerge(self.pos);
            }
        }
    }

    pub fn to_wire(&self) -> EntityMsg {
        EntityMsg::ScpEntityState {
            entity_uuid: uuid_bytes(self.entity_uuid),
            state: u8::from(self.submerged),
            anim_id: u8::from(self.submerged),
            rage_pct: if self.submerged { 1.0 } else { 0.0 },
            x: self.pos.x,
            y: self.pos.y,
            z: self.pos.z,
            yaw: self.yaw,
        }
    }
}

/// `SCP-939` ("With Many Voices") state with reduced sight and acoustic blips.
#[derive(Clone, Debug)]
pub struct Scp939State {
    pub entity_uuid: Uuid,
    pub pos: Vec3,
    pub yaw: f32,
    pub visual_radius: f64,
    pub bite_cooldown_ticks: u16,
    pub mimic_cooldown_ticks: u16,
    pub pending_blips: Vec<EntityMsg>,
}

impl Scp939State {
    pub fn new(entity_uuid: Uuid, pos: Vec3) -> Self {
        Self {
            entity_uuid,
            pos,
            yaw: 0.0,
            visual_radius: 12.0,
            bite_cooldown_ticks: 0,
            mimic_cooldown_ticks: 0,
            pending_blips: Vec::new(),
        }
    }

    pub fn can_see_directly(&self, target_pos: Vec3) -> bool {
        dist_sq(self.pos, target_pos) <= self.visual_radius * self.visual_radius
    }

    /// Emits an acoustic blip if the sound source is within `intensity * 28.0` blocks.
    pub fn record_sound(&mut self, source_pos: Vec3, intensity: f32, kind: u8) {
        let range = f64::from(intensity.clamp(0.1, 2.0)) * 28.0;
        if dist_sq(self.pos, source_pos) <= range * range {
            self.pending_blips.push(EntityMsg::AcousticBlip {
                x: source_pos.x,
                y: source_pos.y,
                z: source_pos.z,
                intensity,
                kind,
            });
        }
    }

    pub fn try_lunge_bite(&mut self, target_pos: Vec3) -> Option<f32> {
        if self.bite_cooldown_ticks > 0 || dist_sq(self.pos, target_pos) > 3.4 * 3.4 {
            return None;
        }
        self.bite_cooldown_ticks = 30; // 1.5s
        Some(55.0)
    }

    pub fn try_mimicry(&mut self) -> bool {
        if self.mimic_cooldown_ticks > 0 {
            return false;
        }
        self.mimic_cooldown_ticks = 240; // 12s
        true
    }

    pub fn tick(&mut self) -> Vec<EntityMsg> {
        self.bite_cooldown_ticks = self.bite_cooldown_ticks.saturating_sub(1);
        self.mimic_cooldown_ticks = self.mimic_cooldown_ticks.saturating_sub(1);
        std::mem::take(&mut self.pending_blips)
    }

    pub fn to_wire(&self) -> EntityMsg {
        EntityMsg::ScpEntityState {
            entity_uuid: uuid_bytes(self.entity_uuid),
            state: 0,
            anim_id: 0,
            rage_pct: 0.0,
            x: self.pos.x,
            y: self.pos.y,
            z: self.pos.z,
            yaw: self.yaw,
        }
    }
}

/// Container holding all active SCP anomaly states in the current round.
#[derive(Clone, Debug)]
pub struct ScpEntitiesWorld {
    pub scp173: Option<Scp173State>,
    pub scp096: Option<Scp096State>,
    pub scp049: Option<Scp049State>,
    pub scp106: Option<Scp106State>,
    pub scp939: Option<Scp939State>,
    pub zombies_049_2: BTreeSet<u128>,
    pub corpses: Vec<CorpseRecord>,
    pub next_corpse_id: u64,
    pub viewer_blinks: BTreeMap<u128, ViewerBlinkState>,
    pub pocket_dimension: PocketDimensionState,
}

impl Default for ScpEntitiesWorld {
    fn default() -> Self {
        Self {
            scp173: None,
            scp096: None,
            scp049: None,
            scp106: None,
            scp939: None,
            zombies_049_2: BTreeSet::new(),
            corpses: Vec::new(),
            next_corpse_id: 1,
            viewer_blinks: BTreeMap::new(),
            pocket_dimension: PocketDimensionState::new(0x5343_5031_3036),
        }
    }
}

impl ScpEntitiesWorld {
    pub fn spawn_scp(&mut self, uuid: Uuid, role: RoleId, pos: Vec3) -> Option<EntityMsg> {
        let kind = match role {
            RoleId::Scp173 => {
                self.scp173 = Some(Scp173State::new(uuid, pos));
                ScpKind::Scp173
            }
            RoleId::Scp096 => {
                self.scp096 = Some(Scp096State::new(uuid, pos));
                ScpKind::Scp096
            }
            RoleId::Scp049 => {
                self.scp049 = Some(Scp049State::new(uuid, pos));
                ScpKind::Scp049
            }
            RoleId::Scp106 => {
                self.scp106 = Some(Scp106State::new(uuid, pos));
                ScpKind::Scp106
            }
            RoleId::Scp939 => {
                self.scp939 = Some(Scp939State::new(uuid, pos));
                ScpKind::Scp939
            }
            RoleId::Scp0492 => {
                self.zombies_049_2.insert(uuid.to_u128());
                ScpKind::Scp0492
            }
            _ => return None,
        };
        Some(EntityMsg::ScpEntitySpawn {
            entity_uuid: uuid_bytes(uuid),
            scp_kind: kind,
            x: pos.x,
            y: pos.y,
            z: pos.z,
            yaw: 0.0,
            pitch: 0.0,
        })
    }

    pub fn add_corpse(&mut self, victim_uuid: Uuid, pos: Vec3) -> u64 {
        let id = self.next_corpse_id;
        self.next_corpse_id = self.next_corpse_id.saturating_add(1);
        self.corpses.push(CorpseRecord {
            corpse_id: id,
            victim_uuid,
            pos,
            decay_ticks: 180 * 20,
            resurrected: false,
        });
        id
    }

    /// Removes any SCP anomaly state owned by `uuid` (e.g., on death, leave, or role change).
    pub fn despawn_scp(&mut self, uuid: Uuid) {
        if self
            .scp173
            .as_ref()
            .is_some_and(|s| uuid_eq(s.entity_uuid, uuid))
        {
            self.scp173 = None;
        }
        if self
            .scp096
            .as_ref()
            .is_some_and(|s| uuid_eq(s.entity_uuid, uuid))
        {
            self.scp096 = None;
        }
        if self
            .scp049
            .as_ref()
            .is_some_and(|s| uuid_eq(s.entity_uuid, uuid))
        {
            self.scp049 = None;
        }
        if self
            .scp106
            .as_ref()
            .is_some_and(|s| uuid_eq(s.entity_uuid, uuid))
        {
            self.scp106 = None;
        }
        if self
            .scp939
            .as_ref()
            .is_some_and(|s| uuid_eq(s.entity_uuid, uuid))
        {
            self.scp939 = None;
        }
        self.zombies_049_2.remove(&uuid.to_u128());
    }

    /// Deterministically clears all SCP entities, corpses, `SCP-049-2` zombies, and Pocket Dimension state.
    pub fn reset_for_new_round(&mut self, seed: u64) {
        self.scp173 = None;
        self.scp096 = None;
        self.scp049 = None;
        self.scp106 = None;
        self.scp939 = None;
        self.zombies_049_2.clear();
        self.corpses.clear();
        self.viewer_blinks.clear();
        self.pocket_dimension.reset(seed);
    }

    /// Helper to produce a HUD panic screen effect when `SCP-096` acquires a target.
    pub const fn scp096_panic_effect() -> ScreenEffectKind {
        ScreenEffectKind::Scp096Panic
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockLos {
        clear: bool,
    }

    impl LosChecker for MockLos {
        fn has_line_of_sight(&self, _from: Vec3, _to: Vec3, _ignore: Uuid) -> bool {
            self.clear
        }
    }

    #[test]
    fn scp173_freezes_when_observed_and_snaps_when_blinking_or_occluded() {
        let scp_id = Uuid::from_u128(173);
        let viewer_id = Uuid::from_u128(1);
        let mut scp = Scp173State::new(
            scp_id,
            Vec3 {
                x: 0.0,
                y: 16.0,
                z: 2.0,
            },
        );
        let mut blinks = BTreeMap::new();
        blinks.insert(viewer_id.to_u128(), ViewerBlinkState::default());

        // Viewer at origin facing +Z (yaw 0, pitch 0) looking right at SCP-173
        let actors = vec![ActorSnapshot {
            uuid: viewer_id,
            role: RoleId::ClassD,
            pos: Vec3 {
                x: 0.0,
                y: 16.0,
                z: 0.0,
            },
            eye_pos: Vec3 {
                x: 0.0,
                y: 17.6,
                z: 0.0,
            },
            yaw: 0.0,
            pitch: 0.0,
            alive: true,
            invisible: false,
        }];

        let (killed, observed) = scp.tick(&actors, &blinks, &MockLos { clear: true });
        assert!(observed);
        assert!(killed.is_none());

        // Advance server-authoritative blink timer past 3800ms even with zero client BlinkReports!
        let blink = blinks.get_mut(&viewer_id.to_u128()).expect("viewer blink");
        for _ in 0..76 {
            blink.tick(50);
        }
        assert!(blink.is_blinking());

        let (killed2, observed2) = scp.tick(&actors, &blinks, &MockLos { clear: true });
        assert!(!observed2);
        assert!(killed2.is_some_and(|id| uuid_eq(id, viewer_id)));
    }

    #[test]
    fn scp096_face_los_triggers_windup_enrage_and_breaks_doors() {
        let mut facility = FacilityState::generate_default();
        let door_pos = facility
            .doors
            .values()
            .find(|d| d.breakable)
            .expect("breakable door")
            .pos;
        let scp_id = Uuid::from_u128(96);
        let victim_id = Uuid::from_u128(2);
        let mut scp = Scp096State::new(
            scp_id,
            Vec3 {
                x: f64::from(door_pos.x),
                y: f64::from(door_pos.y),
                z: f64::from(door_pos.z),
            },
        );
        let actors = vec![ActorSnapshot {
            uuid: victim_id,
            role: RoleId::Scientist,
            pos: scp.pos,
            eye_pos: Vec3 {
                x: scp.pos.x,
                y: scp.pos.y + 1.65,
                z: scp.pos.z - 2.0,
            },
            yaw: 0.0,
            pitch: 0.0,
            alive: true,
            invisible: false,
        }];

        let out = scp.tick(&actors, &MockLos { clear: true }, &mut facility);
        assert_eq!(out.newly_triggered_targets.len(), 1);
        assert!(uuid_eq(out.newly_triggered_targets[0], victim_id));
        assert_eq!(scp.phase, Scp096Phase::Windup);

        for _ in 0..90 {
            let _ = scp.tick(&actors, &MockLos { clear: true }, &mut facility);
        }
        assert_eq!(scp.phase, Scp096Phase::Enraged);

        let rage_out = scp.tick(&actors, &MockLos { clear: true }, &mut facility);
        assert_ne!(rage_out.broken_doors.len(), 0);
        assert_eq!(rage_out.killed_targets.len(), 1);
        assert!(uuid_eq(rage_out.killed_targets[0], victim_id));
    }

    #[test]
    fn scp049_resurrection_and_scp106_pocket_dimension() {
        let scp049_id = Uuid::from_u128(49);
        let victim_id = Uuid::from_u128(5);
        let pos = Vec3 {
            x: 10.0,
            y: 32.0,
            z: 10.0,
        };
        let mut world = ScpEntitiesWorld::default();
        let _ = world.spawn_scp(scp049_id, RoleId::Scp049, pos);
        let cid = world.add_corpse(victim_id, pos);
        let doc = world.scp049.as_mut().expect("scp049");
        doc.start_resurrection(&world.corpses[0])
            .expect("start revive");
        assert_eq!(cid, 1);

        let mut revived = None;
        for _ in 0..80 {
            if let Some(v) = doc.tick(&mut world.corpses) {
                revived = Some(v);
            }
        }
        assert!(revived.is_some_and(|id| uuid_eq(id, victim_id)));

        // SCP-106 Pocket Dimension has 1 escape and 7 lethal exits
        let pd = &mut world.pocket_dimension;
        let escape_count = pd
            .exit_doors
            .iter()
            .filter(|(_, o)| *o == PocketExitOutcome::Escaped)
            .count();
        assert_eq!(escape_count, 1);
        pd.captives.insert(victim_id.to_u128());
        let escape_pos = pd
            .exit_doors
            .iter()
            .find(|(_, o)| *o == PocketExitOutcome::Escaped)
            .expect("escape door")
            .0;
        assert_eq!(
            pd.check_exit(victim_id, escape_pos),
            Some(PocketExitOutcome::Escaped)
        );
    }

    #[test]
    fn scp939_acoustic_blip_and_reduced_sight() {
        let mut scp939 = Scp939State::new(
            Uuid::from_u128(939),
            Vec3 {
                x: 0.0,
                y: 32.0,
                z: 0.0,
            },
        );
        assert!(!scp939.can_see_directly(Vec3 {
            x: 20.0,
            y: 32.0,
            z: 0.0
        }));
        scp939.record_sound(
            Vec3 {
                x: 20.0,
                y: 32.0,
                z: 0.0,
            },
            1.0,
            2,
        );
        let blips = scp939.tick();
        assert_eq!(blips.len(), 1);
    }

    #[test]
    fn phase6_los_and_anomaly_tick_benchmark() {
        use std::hint::black_box;
        use std::time::Instant;

        const TICKS: usize = 5_000;
        let scp173_id = Uuid::from_u128(173);
        let scp096_id = Uuid::from_u128(96);
        let mut scp173 = Scp173State::new(
            scp173_id,
            Vec3 {
                x: 0.0,
                y: 16.0,
                z: 8.0,
            },
        );
        let mut scp096 = Scp096State::new(
            scp096_id,
            Vec3 {
                x: 4.0,
                y: 32.0,
                z: 8.0,
            },
        );
        let mut facility = FacilityState::generate_default();
        let mut blinks = BTreeMap::new();
        let mut actors = Vec::with_capacity(16);
        for i in 1..=16u128 {
            let id = Uuid::from_u128(i);
            blinks.insert(id.to_u128(), ViewerBlinkState::default());
            actors.push(ActorSnapshot {
                uuid: id,
                role: RoleId::MtfPrivate,
                pos: Vec3 {
                    x: f64::from(u8::try_from(i).unwrap_or(1)),
                    y: 16.0,
                    z: 0.0,
                },
                eye_pos: Vec3 {
                    x: f64::from(u8::try_from(i).unwrap_or(1)),
                    y: 17.62,
                    z: 0.0,
                },
                yaw: 180.0, // looking away (-Z) so tick exercises distance + cone without locking
                pitch: 0.0,
                alive: true,
                invisible: false,
            });
        }
        // Make actor 0 look directly at SCP-173 so LOS check executes every tick
        actors[0].yaw = 0.0;
        actors[0].pos = Vec3 {
            x: 0.0,
            y: 16.0,
            z: 0.0,
        };
        actors[0].eye_pos = Vec3 {
            x: 0.0,
            y: 17.62,
            z: 0.0,
        };

        let los = MockLos { clear: true };
        let los_start = Instant::now();
        let mut los_checks = 0usize;
        for _ in 0..TICKS {
            for actor in &actors {
                let cos_ang = view_angle_cos(actor.eye_pos, actor.yaw, actor.pitch, scp173.pos);
                let visible =
                    cos_ang >= 0.54 && los.has_line_of_sight(actor.eye_pos, scp173.pos, actor.uuid);
                black_box(visible);
                los_checks += 1;
            }
        }
        let los_elapsed = los_start.elapsed();

        let tick_start = Instant::now();
        for _ in 0..TICKS {
            let (killed, observed) = scp173.tick(black_box(&actors), black_box(&blinks), &los);
            black_box((killed, observed));
            let out = scp096.tick(black_box(&actors), &los, &mut facility);
            black_box(out.killed_targets.len());
        }
        let tick_elapsed = tick_start.elapsed();

        assert_eq!(los_checks, TICKS * actors.len());
        assert!(scp173.observed);
        #[allow(clippy::cast_precision_loss, reason = "benchmark display calculation")]
        let ns_per_los = los_elapsed.as_secs_f64() * 1e9 / (los_checks as f64);
        #[allow(clippy::cast_precision_loss, reason = "benchmark display calculation")]
        let ns_per_tick = tick_elapsed.as_secs_f64() * 1e9 / (TICKS as f64);
        println!(
            "BENCH scp-entities los_checks={los_checks} elapsed_ms={:.3} latency_ns={ns_per_los:.1}",
            los_elapsed.as_secs_f64() * 1000.0
        );
        println!(
            "BENCH scp-entities anomaly_ticks={TICKS} actors=16 elapsed_ms={:.3} tick_latency_ns={ns_per_tick:.1}",
            tick_elapsed.as_secs_f64() * 1000.0
        );
    }
}
