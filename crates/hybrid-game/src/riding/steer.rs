//! Steering a vehicle from the client (`handleMoveVehicle`, `handlePaddleBoat`).

use crate::actions::{Game, MinecartActions, PlayerActions};

use hybrid_base::Vec3;
use hybrid_protocol::packets::play::clientbound::MoveVehicleBack;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::controls;
use crate::mob::{MobContext, physics};

use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;

/// `ClientboundMoveVehiclePacket.fromEntity` of a refused move: the vehicle's old position with
/// the rotation it has now.
fn send_back(ents: &Entities, player: EntityId, vehicle: EntityId, old: Vec3) {
    let (Some(v), Some(p)) = (ents.store.get(vehicle), ents.player(player)) else {
        return;
    };
    let rot = v.rot();
    p.connection.sink.send(&MoveVehicleBack {
        position: hybrid_protocol::types::Vec3 {
            x: old.x,
            y: old.y,
            z: old.z,
        },
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
    });
}

/// The vehicle the player steers stays where it is; its client gets that position back
/// (`movement.unsent-chunk-check`).
pub fn hold_vehicle(ents: &Entities, player: EntityId) {
    if let Some(vehicle) = ents.vehicle_of(player)
        && ents.vehicle_of(vehicle).is_none()
        && controls(ents, player, vehicle)
        && let Some(at) = ents.store.get(vehicle).map(|v| v.pos())
    {
        send_back(ents, player, vehicle, at);
    }
}

/// `handleMoveVehicle`: the vehicle the player steers moves to where its client put it, unless
/// that is too far or into blocks; then the client gets the server's position back. The
/// target comes clamped ([`crate::player::movement::Movement::vehicle_target`]), which also
/// notes whether floating is allowed. `target`: position, yaw, pitch, on ground and whether
/// the "vehicle moved too quickly" check applies (not for `movement.too-fast-exempt`, Vanilla's
/// `isSingleplayerOwner`).
pub fn move_vehicle(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    target: (Vec3, f32, f32, bool, bool),
) {
    let (target, y_rot, x_rot, on_ground, too_fast_check) = target;
    let Some(vehicle) = ents.vehicle_of(player) else {
        return;
    };
    if ents.vehicle_of(vehicle).is_some() || !controls(ents, player, vehicle) {
        return;
    }
    let Some(v) = ents.store.get(vehicle) else {
        return;
    };
    let old = v.pos();
    let old_box = v.aabb();
    let rot = v.rot();
    let velocity = v.velocity();
    let x_rot = x_rot.clamp(-90.0, 90.0);
    let delta = target - old;
    let was_on_ground = v.flags().contains(EntityFlags::ON_GROUND);
    let no_gravity = v.flags().contains(EntityFlags::NO_GRAVITY);
    let way = ents.player_mut(player).map_or(0.0, |p| {
        p.connection.movement.vehicle_way(vehicle, old, target)
    });
    if way - velocity.length_sqr() > 100.0 && too_fast_check {
        send_back(ents, player, vehicle, old);
        return;
    }
    let step = if ents.mob(vehicle).is_some() {
        1.0
    } else {
        0.0
    };
    let on_lava = ents.mob(vehicle).is_some_and(|m| m.nav.stands_on_lava);
    let moved = physics::collide_for(
        &level.view(),
        old_box,
        delta,
        step,
        was_on_ground,
        &mut cx.colliders,
        on_lava,
    );
    // `vehicle.move`: Bukkit's `VehicleBlockCollisionEvent` of a boat or minecart run into
    // something sideways.
    let eps = f64::from(1.0e-5_f32);
    if ((moved.x - delta.x).abs() >= eps || (moved.z - delta.z).abs() >= eps)
        && (ents.boat(vehicle).is_some() || ents.minecart(vehicle).is_some())
        && let Some(hooks) = ents.hooks_for(crate::hooks::EventKind::VehicleBlockCollision)
    {
        Game::block_collision(&*hooks, level, ents, vehicle, old + moved, delta, moved);
    }
    // `vehicle.move`: a steered mob's step and swim sounds and game events, also when the
    // move is sent back afterwards.
    if ents.mob(vehicle).is_some() {
        if let Some(mut e) = ents.store.get_mut(vehicle) {
            e.set_pos(old + moved);
        }
        let mut t = crate::mob::Tick {
            level,
            ents: &mut *ents,
            env: &mut *env,
            cx: &mut *cx,
            id: vehicle,
        };
        crate::mob::living::steered_move_emission(&mut t, moved);
        if let Some(mut e) = ents.store.get_mut(vehicle) {
            e.set_pos(old);
        }
    }
    if ents.boat(vehicle).is_some() {
        // `verticalCollisionBelow`; a move without a vertical part keeps the ground state.
        let on_ground = if delta.y == 0.0 {
            was_on_ground
        } else {
            delta.y < 0.0 && moved.y != delta.y
        };
        let at = (old + moved, moved, on_ground);
        crate::mob::steps::boat_steps(level, ents, env, vehicle, at);
    }
    let (delta_y, moved_y) = (delta.y, moved.y);
    let mut err = target - (old + moved);
    // Vanilla's `yDist > -0.5 || yDist < 0.5` always holds: the height never counts.
    err.y = 0.0;
    let wrong = err.length_sqr() > 0.0625;
    let target_box = old_box.offset(delta.x, delta.y, delta.z);
    let blocks = level.view();
    if (wrong && physics::no_collision(&blocks, &old_box, &mut cx.boxes))
        || physics::collides_with_anything_new(&blocks, &old_box, &target_box)
    {
        // `absSnapTo(old, targetYRot, targetXRot)`: the move is refused, the turn is not.
        if let Some(mut e) = ents.store.get_mut(vehicle) {
            e.set_rot(hybrid_world::entity::Rotation {
                y_rot,
                x_rot,
                ..rot
            });
        }
        send_back(ents, player, vehicle, old);
        return;
    }
    let (rests_on_something, flight_allowed) = ents.player(player).map_or((true, true), |p| {
        let f = &p.connection.movement.floating;
        (f.vehicle_below, f.flight_allowed)
    });
    // `clientVehicleIsFloating`: its `yDist` is the reported move, kept before the move
    // zeroes it, so a falling vehicle never floats (#621).
    let floating = delta_y >= -0.03125
        && !rests_on_something
        && !flight_allowed
        && !Game::is_flying_vehicle(ents, vehicle)
        && !no_gravity
        && Game::no_blocks_around(&blocks, target_box);
    if let Some(p) = ents.player_mut(player) {
        let f = &mut p.connection.movement.floating;
        f.vehicle = floating;
        // `delta.y != movement.y && delta.y < 0`: the collision only shortens a move. Only a
        // move with a vertical part sets it (`movedVertically` of `Entity.move`).
        if delta_y.abs() > 0.0 {
            f.vehicle_below = delta_y < 0.0 && moved_y > delta_y;
        }
    }
    if let Some(mut e) = ents.store.get_mut(vehicle) {
        e.set_pos(target);
        e.set_rot(hybrid_world::entity::Rotation {
            y_rot,
            x_rot,
            y_head_rot: y_rot,
        });
        e.set_flags(EntityFlags::ON_GROUND, on_ground);
    }
    if let Some(m) = ents.mob_mut(vehicle) {
        m.y_body_rot = y_rot;
    }
    if let Some(p) = ents.player_mut(player) {
        p.connection.movement.chunk_move = true;
    }
    // The riders stay where they are until the vehicle's tick positions them
    // (`handleMoveVehicle` only snaps the vehicle).
}

/// `handlePaddleBoat`.
pub fn paddle_boat(ents: &mut Entities, player: EntityId, left: bool, right: bool) {
    let Some(vehicle) = ents.vehicle_of(player) else {
        return;
    };
    let changed = ents.boat_mut(vehicle).is_some_and(|b| {
        let changed = b.paddles != (left, right);
        b.paddles = (left, right);
        changed
    });
    if changed && let Some(mut e) = ents.store.get_mut(vehicle) {
        e.mark_data_dirty();
    }
}
