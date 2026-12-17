//! Move control: walking, flying and swimming movement towards the wanted position.

use super::super::path::{self, PathType};
use super::super::{Tick, atan2_deg};
use super::{MoveKind, rotate_towards};
use hybrid_base::math::wrap_degrees_f;
use hybrid_base::{BlockPos, Vec3};

pub use crate::state::mob::nav::move_control::{MoveControl, Operation, RabbitMove};

impl MoveControl {
    /// `setWantedPosition` (`RabbitMoveControl`: 1.5 in water, a positive speed is the next
    /// hop's).
    pub fn set_wanted_position(&mut self, pos: Vec3, mut speed: f64) {
        if let Some(r) = &mut self.rabbit {
            if r.in_water {
                speed = 1.5;
            }
            if speed > 0.0 {
                r.next_jump_speed = speed;
            }
        }
        self.wanted = pos;
        self.speed_modifier = speed;
        if self.operation != Operation::Jumping {
            self.operation = Operation::MoveTo;
        }
    }

    /// `strafe`.
    pub fn strafe(&mut self, forwards: f32, right: f32) {
        self.operation = Operation::Strafe;
        self.strafe_forwards = forwards;
        self.strafe_right = right;
        self.speed_modifier = 0.25;
    }

    /// `hasWanted`.
    pub fn has_wanted(&self) -> bool {
        self.operation == Operation::MoveTo
    }
}

/// `MoveControl.rotlerp`: turns at most `max` degrees, wrapped into `[0, 360]`.
pub fn rotlerp(a: f32, b: f32, max: f32) -> f32 {
    let diff = wrap_degrees_f(b - a).clamp(-max, max);
    let mut r = a + diff;
    if r < 0.0 {
        r += 360.0;
    } else if r > 360.0 {
        r -= 360.0;
    }
    r
}

/// `Entity.setXRot`: the pitch modulo 360 clamped to `[-90, 90]` (a pitch `rotlerp` wrapped
/// to 350 becomes 90).
pub fn clamp_x_rot(x_rot: f32) -> f32 {
    (x_rot % 360.0).clamp(-90.0, 90.0)
}

/// `getAttributeValue(MOVEMENT_SPEED)`: sprinting mobs (cats and ocelots after their prey or
/// fleeing) move 30% faster (`SPEED_MODIFIER_SPRINTING`).
pub fn movement_speed(t: &Tick<'_, '_>) -> f64 {
    let base = t.mob_ref().attrs.movement_speed;
    if t.core()
        .flags()
        .contains(hybrid_world::entity::EntityFlags::SPRINTING)
    {
        base * (1.0 + f64::from(0.3_f32))
    } else {
        base
    }
}

/// `MoveControl.tick`.
/// `Mob.setSpeed`: the speed is also the forward input.
fn set_speed(t: &mut Tick<'_, '_>, speed: f32) {
    // `Mob.setSpeed` makes the forward input the speed; a player NPC ([`crate::npc`]) walks
    // as a player does, with the full forward input at its speed.
    let player = t.ents.npc_player(t.id).is_some();
    let m = t.mob();
    m.speed = speed;
    m.zza = if player { 1.0 } else { speed };
}

pub fn tick_move_control(t: &mut Tick<'_, '_>) {
    // `MoveControl.tick`: not `#doors` or `#fences`.
    use crate::block::place::tags;
    // `PandaMoveControl.tick`: only when the panda can perform an action.
    if t.mob_ref().kind == super::super::Kind::Panda
        && !super::super::fam::companion::panda::can_perform(t)
    {
        return;
    }
    match t.mob_ref().move_ctl.kind {
        MoveKind::Custom => {
            if super::super::fam::move_control(t) {
                return;
            }
        }
        MoveKind::Flying { max_turn, hovers } => {
            tick_flying_move_control(t, max_turn, hovers);
            return;
        }
        MoveKind::SmoothSwimming {
            max_turn_x,
            max_turn_y,
            in_water_speed,
            outside_water_speed,
            apply_gravity,
        } => {
            tick_smooth_swimming_move_control(
                t,
                max_turn_x,
                max_turn_y,
                in_water_speed,
                outside_water_speed,
                apply_gravity,
            );
            return;
        }
        MoveKind::Default => {}
    }
    let speed_attr = movement_speed(t);
    let ctl = t.mob_ref().move_ctl;
    match ctl.operation {
        Operation::Strafe => {
            let speed = speed_attr as f32;
            let modified = ctl.speed_modifier as f32 * speed;
            let mut xa = ctl.strafe_forwards;
            let mut za = ctl.strafe_right;
            let mut dist = (xa * xa + za * za).sqrt();
            if dist < 1.0 {
                dist = 1.0;
            }
            dist = modified / dist;
            xa *= dist;
            za *= dist;
            let rad = f64::from(t.core().rot().y_rot * super::super::DEG_TO_RAD);
            let sin = hybrid_base::math::sin(rad);
            let cos = hybrid_base::math::cos(rad);
            let dx = xa * cos - za * sin;
            let dz = za * cos + xa * sin;
            let p = t.pos();
            let at = BlockPos::containing(p.x + f64::from(dx), p.y.floor(), p.z + f64::from(dz));
            let walkable = path::path_type_static(t.level, t.level.min_y(), at.x, at.y, at.z)
                == PathType::Walkable;
            let m = t.mob();
            if !walkable {
                m.move_ctl.strafe_forwards = 1.0;
                m.move_ctl.strafe_right = 0.0;
            }
            m.speed = modified;
            m.zza = m.move_ctl.strafe_forwards;
            m.xxa = m.move_ctl.strafe_right;
            m.move_ctl.operation = Operation::Wait;
        }
        Operation::MoveTo => {
            t.mob().move_ctl.operation = Operation::Wait;
            let p = t.pos();
            let xd = ctl.wanted.x - p.x;
            let zd = ctl.wanted.z - p.z;
            let yd = ctl.wanted.y - p.y;
            let dd = xd * xd + yd * yd + zd * zd;
            if dd < f64::from(2.500_000_3e-7_f32) {
                t.mob().zza = 0.0;
                return;
            }
            let y_rot_d = atan2_deg(zd, xd) as f32 - 90.0;
            let mut rot = t.core().rot();
            rot.y_rot = rotlerp(rot.y_rot, y_rot_d, 90.0);
            t.core_mut().set_rot(rot);
            let width = t.core().dims().width;
            let step = f64::from(t.mob_ref().attrs.step_height as f32);
            set_speed(t, (ctl.speed_modifier * speed_attr) as f32);
            let pos = t.block_pos();
            let state = t.level.block(pos);
            let shape = state.collision_shape();
            let top = shape.iter().map(|b| b[4]).fold(f64::NEG_INFINITY, f64::max);
            let blocked = !shape.is_empty()
                && p.y < top + f64::from(pos.y)
                && !tags::DOORS.has(t.level.game_data(), state)
                && !tags::FENCES.has(t.level.game_data(), state);
            if yd > step && xd * xd + zd * zd < f64::from(width.max(1.0)) || blocked {
                t.mob().jump = true;
                t.mob().move_ctl.operation = Operation::Jumping;
            }
        }
        Operation::Jumping => {
            set_speed(t, (ctl.speed_modifier * speed_attr) as f32);
            let fluid = {
                let m = t.mob_ref();
                m.fluids.in_water() || m.fluids.in_lava()
            };
            if t.on_ground() || fluid {
                t.mob().move_ctl.operation = Operation::Wait;
            }
        }
        Operation::Wait => {
            t.mob().zza = 0.0;
        }
    }
}

/// `Mth.atan2(y, x) * Mth.RAD_TO_DEG` as a float (the controls' angle maths; decompilers
/// print the constant as `180.0F / (float) Math.PI`).
pub(super) fn atan2_deg_f(y: f64, x: f64) -> f32 {
    atan2_deg(y, x) as f32
}

/// `FlyingMoveControl.tick`.
fn tick_flying_move_control(t: &mut Tick<'_, '_>, max_turn: i32, hovers: bool) {
    use hybrid_world::entity::EntityFlags;
    let ctl = t.mob_ref().move_ctl;
    if ctl.operation != Operation::MoveTo {
        if !hovers {
            t.core_mut().set_flags(EntityFlags::NO_GRAVITY, false);
        }
        let m = t.mob();
        m.yya = 0.0;
        m.zza = 0.0;
        return;
    }
    t.mob().move_ctl.operation = Operation::Wait;
    t.core_mut().set_flags(EntityFlags::NO_GRAVITY, true);
    let p = t.pos();
    let (xd, yd, zd) = (ctl.wanted.x - p.x, ctl.wanted.y - p.y, ctl.wanted.z - p.z);
    let dd = xd * xd + yd * yd + zd * zd;
    if dd < f64::from(2.500_000_3e-7_f32) {
        let m = t.mob();
        m.yya = 0.0;
        m.zza = 0.0;
        return;
    }
    let y_rot_d = atan2_deg_f(zd, xd) - 90.0;
    let mut rot = t.core().rot();
    rot.y_rot = rotlerp(rot.y_rot, y_rot_d, 90.0);
    let attrs = t.mob_ref().attrs;
    let base = if t.on_ground() {
        attrs.movement_speed
    } else {
        attrs.flying_speed
    };
    let speed = (ctl.speed_modifier * base) as f32;
    // `Mob.setSpeed` also sets the forward input.
    {
        let m = t.mob();
        m.speed = speed;
        m.zza = speed;
    }
    let sd = (xd * xd + zd * zd).sqrt();
    if yd.abs() > f64::from(1.0e-5_f32) || sd.abs() > f64::from(1.0e-5_f32) {
        let x_rot_d = -atan2_deg_f(yd, sd);
        let max = max_turn as f32;
        rot.x_rot = clamp_x_rot(rotlerp(rot.x_rot, x_rot_d, max));
        t.mob().yya = if yd > 0.0 { speed } else { -speed };
    }
    t.core_mut().set_rot(rot);
}

/// `SmoothSwimmingMoveControl.tick`.
fn tick_smooth_swimming_move_control(
    t: &mut Tick<'_, '_>,
    max_turn_x: i32,
    max_turn_y: i32,
    in_water_speed: f32,
    outside_water_speed: f32,
    apply_gravity: bool,
) {
    let in_water = t.mob_ref().fluids.in_water();
    if apply_gravity && in_water {
        let v = t.velocity();
        t.set_velocity(Vec3::new(v.x, v.y + 0.005, v.z));
    }
    let ctl = t.mob_ref().move_ctl;
    if ctl.operation != Operation::MoveTo || t.nav_ref().is_done() {
        let m = t.mob();
        m.speed = 0.0;
        m.xxa = 0.0;
        m.yya = 0.0;
        m.zza = 0.0;
        return;
    }
    let p = t.pos();
    let (xd, yd, zd) = (ctl.wanted.x - p.x, ctl.wanted.y - p.y, ctl.wanted.z - p.z);
    let dd = xd * xd + yd * yd + zd * zd;
    if dd < f64::from(2.500_000_3e-7_f32) {
        t.mob().zza = 0.0;
        return;
    }
    let y_rot_d = atan2_deg_f(zd, xd) - 90.0;
    let mut rot = t.core().rot();
    {
        rot.y_rot = rotlerp(rot.y_rot, y_rot_d, max_turn_y as f32);
    }
    rot.y_head_rot = rot.y_rot;
    t.mob().y_body_rot = rot.y_rot;
    let speed = (ctl.speed_modifier * movement_speed(t)) as f32;
    if in_water {
        // `setSpeed` sets the forward input; it is overwritten below.
        t.mob().speed = speed * in_water_speed;
        let horizontal = (xd * xd + zd * zd).sqrt();
        if yd.abs() > f64::from(1.0e-5_f32) || horizontal.abs() > f64::from(1.0e-5_f32) {
            let max = max_turn_x as f32;
            let x_rot_d = wrap_degrees_f(-atan2_deg_f(yd, horizontal)).clamp(-max, max);
            rot.x_rot = rotate_towards(rot.x_rot, x_rot_d, 5.0);
        }
        let rad = rot.x_rot * (std::f32::consts::PI / 180.0);
        let cos = hybrid_base::math::cos(f64::from(rad));
        let sin = hybrid_base::math::sin(f64::from(rad));
        let m = t.mob();
        m.zza = cos * speed;
        m.yya = -sin * speed;
    } else {
        let left = wrap_degrees_f(rot.y_rot - y_rot_d).abs();
        let factor = 1.0 - ((left - 10.0) / 50.0).clamp(0.0, 1.0);
        let m = t.mob();
        let s = speed * outside_water_speed * factor;
        m.speed = s;
        m.zza = s;
    }
    t.core_mut().set_rot(rot);
}
