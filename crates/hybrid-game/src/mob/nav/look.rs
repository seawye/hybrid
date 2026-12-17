//! Look control and body rotation.

use super::super::Tick;
use super::{LookKind, atan2_deg_f, rotate_if_necessary, rotate_towards};
use hybrid_base::Vec3;
use hybrid_base::math::wrap_degrees_f;

pub use crate::state::mob::nav::look::{BodyRotation, LookControl};

impl LookControl {
    /// `setLookAt(x, y, z, yMaxRotSpeed, xMaxRotAngle)`.
    pub fn set_look_at(&mut self, at: Vec3, y_max: f32, x_max: f32) {
        self.wanted = at;
        self.y_max_rot_speed = y_max;
        self.x_max_rot_angle = x_max;
        self.cooldown = 2;
    }

    /// `isLookingAtTarget`.
    pub fn is_looking(&self) -> bool {
        self.cooldown > 0
    }
}

/// `setLookAt(x, y, z)` with the mob's head speed (`getHeadRotSpeed`) and pitch limit
/// (`getMaxHeadXRot`).
pub fn look_at(t: &mut Tick<'_, '_>, at: Vec3) {
    let y_max = t.mob_ref().kind.head_rot_speed();
    let x_max = super::super::kinds::max_head_x_rot(t.mob_ref());
    t.mob().look.set_look_at(at, y_max, x_max);
}

/// `LookControl.tick`.
pub fn tick_look_control(t: &mut Tick<'_, '_>) {
    match t.mob_ref().look.kind {
        LookKind::Custom => {
            if super::super::fam::look_control(t) {
                return;
            }
        }
        LookKind::SmoothSwimming { max_y_rot } => {
            tick_smooth_swimming_look_control(t, max_y_rot);
            return;
        }
        LookKind::Default => {}
    }
    default_look_tick(t, true);
}

/// The body of `LookControl.tick`; `reset_x` is `resetXRotOnTick` (the pitch drops to 0 before
/// the mob looks at anything).
pub fn default_look_tick(t: &mut Tick<'_, '_>, reset_x: bool) {
    let p = t.pos();
    let eye = t.eye_y();
    let mut rot = t.core().rot();
    if reset_x {
        rot.x_rot = 0.0;
    }
    let body = t.mob_ref().y_body_rot;
    let look = t.mob_ref().look;
    if look.cooldown > 0 {
        t.mob().look.cooldown -= 1;
        let xd = look.wanted.x - p.x;
        let yd = look.wanted.y - eye;
        let zd = look.wanted.z - p.z;
        let tiny = f64::from(1.0e-5_f32);
        if zd.abs() > tiny || xd.abs() > tiny {
            let y_rot_d = atan2_deg_f(zd, xd) - 90.0;
            rot.y_head_rot = rotate_towards(rot.y_head_rot, y_rot_d, look.y_max_rot_speed);
        }
        let sd = (xd * xd + zd * zd).sqrt();
        if yd.abs() > tiny || sd.abs() > tiny {
            let x_rot_d = -atan2_deg_f(yd, sd);
            rot.x_rot = rotate_towards(rot.x_rot, x_rot_d, look.x_max_rot_angle);
        }
    } else {
        rot.y_head_rot = rotate_towards(rot.y_head_rot, body, 10.0);
    }
    if !t.nav_ref().is_done() {
        let max = super::super::kinds::max_head_y_rot(t.mob_ref());
        rot.y_head_rot = rotate_if_necessary(rot.y_head_rot, body, max);
    }
    t.core_mut().set_rot(rot);
}

/// `SmoothSwimmingLookControl.tick`: the head tilts 20° sideways and 10° down towards the
/// target; the body follows the head beyond `max_y_rot`.
fn tick_smooth_swimming_look_control(t: &mut Tick<'_, '_>, max_y_rot: i32) {
    let p = t.pos();
    let eye = t.eye_y();
    let mut rot = t.core().rot();
    let look = t.mob_ref().look;
    if look.cooldown > 0 {
        t.mob().look.cooldown -= 1;
        let xd = look.wanted.x - p.x;
        let yd = look.wanted.y - eye;
        let zd = look.wanted.z - p.z;
        let tiny = f64::from(1.0e-5_f32);
        if zd.abs() > tiny || xd.abs() > tiny {
            let y_rot_d = atan2_deg_f(zd, xd) - 90.0;
            rot.y_head_rot = rotate_towards(rot.y_head_rot, y_rot_d + 20.0, look.y_max_rot_speed);
        }
        let sd = (xd * xd + zd * zd).sqrt();
        if yd.abs() > tiny || sd.abs() > tiny {
            let x_rot_d = -atan2_deg_f(yd, sd);
            rot.x_rot = rotate_towards(rot.x_rot, x_rot_d + 10.0, look.x_max_rot_angle);
        }
    } else {
        if t.nav_ref().is_done() {
            rot.x_rot = rotate_towards(rot.x_rot, 0.0, 5.0);
        }
        let body = t.mob_ref().y_body_rot;
        rot.y_head_rot = rotate_towards(rot.y_head_rot, body, look.y_max_rot_speed);
    }
    let body = t.mob_ref().y_body_rot;
    let diff = wrap_degrees_f(rot.y_head_rot - body);
    let max = max_y_rot as f32;
    if diff < -max {
        t.mob().y_body_rot -= 4.0;
    } else if diff > max {
        t.mob().y_body_rot += 4.0;
    }
    t.core_mut().set_rot(rot);
}

/// `BodyRotationControl.clientTick` (run by `Mob.tickHeadTurn` on the server too).
pub fn tick_body_rotation(t: &mut Tick<'_, '_>) {
    let core = t.core();
    let moved = {
        let d = core.pos() - core.old_pos();
        d.x * d.x + d.z * d.z > f64::from(2.500_000_3e-7_f32)
    };
    let mut rot = core.rot();
    let max = super::super::kinds::max_head_y_rot(t.mob_ref());
    let m = t.mob();
    if moved {
        m.y_body_rot = rot.y_rot;
        rot.y_head_rot = rotate_if_necessary(rot.y_head_rot, m.y_body_rot, max);
        m.body.last_stable_y_head_rot = rot.y_head_rot;
        m.body.head_stable_time = 0;
    } else if (rot.y_head_rot - m.body.last_stable_y_head_rot).abs() > 15.0 {
        m.body.head_stable_time = 0;
        m.body.last_stable_y_head_rot = rot.y_head_rot;
        m.y_body_rot = rotate_if_necessary(m.y_body_rot, rot.y_head_rot, max);
    } else {
        m.body.head_stable_time += 1;
        if m.body.head_stable_time > 10 {
            let fraction = ((m.body.head_stable_time - 10) as f32 / 10.0).clamp(0.0, 1.0);
            let remaining = max * (1.0 - fraction);
            m.y_body_rot = rotate_if_necessary(m.y_body_rot, rot.y_head_rot, remaining);
        }
    }
    t.core_mut().set_rot(rot);
}
