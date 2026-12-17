//! `Entity.move` of a mob by itself and by a piston. Paper's `ArmorStand.canMove` false skips
//! both (`ArmorStand.move`); a plugin's `noPhysics` moves without collisions.

use hybrid_base::Vec3;

use crate::mob::Tick;

/// `Entity.move(MoverType.SELF, delta)`. With `noPhysics` (a plugin's, or a vex's, which
/// `Vex.tick` sets around its tick) the mob only moves: no collisions, the collision flags
/// cleared.
pub fn move_self(t: &mut Tick<'_, '_>, delta: Vec3) {
    if !t.ents.moves(t.id) {
        return;
    }
    if t.mob_ref().kind == crate::mob::Kind::Vex || t.ents.no_physics(t.id) {
        let p = t.pos();
        t.core_mut().set_pos(p + delta);
        let m = t.mob();
        m.horizontal_collision = false;
        m.vertical_collision = false;
        return;
    }
    let mut delta = delta;
    let stuck = t.mob_ref().stuck_speed;
    if stuck.length_sqr() > 1.0e-7 {
        delta = delta.multiply(stuck.x, stuck.y, stuck.z);
        let m = t.mob();
        m.stuck_speed = Vec3::ZERO;
        t.set_velocity(Vec3::ZERO);
    }
    super::move_and_collide(t, delta);
}

/// `PistonMovingBlockEntity.moveEntityByPiston` of a mob: `move(MoverType.PISTON, delta)` (the
/// stuck speed is dropped, not applied), then `applyEffectsFromBlocks(previousPos, position)`
/// without keeping the move for the mob's own tick (`removeLatestMovementRecording`).
pub fn move_by_piston(t: &mut Tick<'_, '_>, delta: Vec3) {
    if !t.ents.moves(t.id) {
        return;
    }
    if t.mob_ref().stuck_speed.length_sqr() > 1.0e-7 {
        t.mob().stuck_speed = Vec3::ZERO;
        t.set_velocity(Vec3::ZERO);
    }
    let from = t.pos();
    let kept = std::mem::take(&mut t.cx.movements);
    super::move_and_collide(t, delta);
    if !t.exists() || t.mob_ref().removed {
        t.cx.movements = kept;
        return;
    }
    let to = t.pos();
    t.cx.movements.clear();
    t.cx.movements
        .push(crate::survival::inside::Movement::plain(from, to));
    super::apply_effects_from_blocks(t);
    t.cx.movements = kept;
}
