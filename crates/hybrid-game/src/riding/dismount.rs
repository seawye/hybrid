//! Where a passenger gets off (`LivingEntity.dismountVehicle`,
//! `getDismountLocationForPassenger`, `DismountHelper`) and how it is placed there
//! (`dismountTo`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, PlayerActions};

use hybrid_base::math::floor;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_world::entity::{EntityFlags, EntityId};

use super::is_animal;
use crate::mob::{Kind, physics};
use crate::state::Entities;

/// `dismountTo`: players are teleported (a plugin may cancel or move it: Bukkit's
/// `PlayerTeleportEvent` with `DISMOUNT`, which Bukkit's `connection.teleport` leaves out for a
/// player that stays where it is: a dead or removed vehicle's), others placed.
pub(super) fn dismount_to(
    ents: &mut Entities,
    hooks: &dyn crate::hooks::GameHooks,
    level: Option<&crate::state::Level>,
    passenger: EntityId,
    target: Vec3,
) {
    use hybrid_protocol::packets::play::clientbound::relative;
    let Some(e) = ents.store.get(passenger) else {
        return;
    };
    let from = e.pos();
    let mut rot = e.rot();
    let mut target = target;
    // `ServerPlayer.teleportTo(x, y, z)`: `Relative.union(DELTA, ROTATION)`, the client keeps
    // its motion and rotation.
    let mut relatives = relative::DELTA_X
        | relative::DELTA_Y
        | relative::DELTA_Z
        | relative::ROTATE_DELTA
        | relative::Y_ROT
        | relative::X_ROT;
    let (mut y_rot, mut x_rot) = (0.0, 0.0);
    if ents.player(passenger).is_some()
        && target != from
        && hooks.wants(crate::hooks::EventKind::PlayerTeleport)
    {
        let to = crate::hooks::Place::looking(target, rot.y_rot, rot.x_rot);
        let world = crate::hooks::HookWorld {
            level,
            entities: Some(ents),
            player: None,
            attributes: None,
            held: None,
        };
        let cause = crate::hooks::codes::teleport_cause::DISMOUNT;
        let place = Game::teleport_event(Some(hooks), world, passenger, cause, to);
        if place != Some(to) {
            // Cancelled, it goes to where it was; there or elsewhere the player stands still.
            let place = place.unwrap_or(crate::hooks::Place::looking(from, rot.y_rot, rot.x_rot));
            target = place.vec();
            (y_rot, x_rot) = (place.yaw, place.pitch);
            relatives = 0;
        }
    }
    let Some(e) = ents.store.get(passenger) else {
        return;
    };
    let velocity = e.velocity();
    let on_ground = e.flags().contains(EntityFlags::ON_GROUND);
    let mut body = crate::state::player::movement::Body {
        pos: e.pos(),
        velocity,
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
        on_ground,
        horizontal_collision: false,
        fall_flying: false,
    };
    if let Some(p) = ents.player_mut(passenger) {
        let sink = std::sync::Arc::clone(&p.connection.sink);
        p.connection.movement.teleport_relative(
            &mut body,
            target,
            y_rot,
            x_rot,
            relatives,
            sink.as_ref(),
        );
        rot.y_rot = body.y_rot;
        rot.x_rot = body.x_rot;
        rot.y_head_rot = body.y_rot;
    }
    if let Some(mut e) = ents.store.get_mut(passenger) {
        e.set_pos(target);
        e.set_velocity(body.velocity);
        // `snapTo` / the player's teleport: `setOldPosAndRot`.
        e.set_old_pos();
        let old = e.as_ref().rot();
        if old.y_rot.to_bits() != rot.y_rot.to_bits() || old.x_rot.to_bits() != rot.x_rot.to_bits()
        {
            e.set_rot(rot);
        }
    }
}

/// The blocks of the survival environment as collision blocks (unloaded = air).
pub(super) struct EnvBlocks<'a>(
    pub(super) &'a dyn crate::state::survival::blocks::BlockAccess,
    pub(super) Option<&'a crate::state::level::border::WorldBorder>,
);

impl physics::Blocks for EnvBlocks<'_> {
    fn state(&self, pos: BlockPos) -> hybrid_data::block::BlockState {
        self.0
            .block_state(pos)
            .unwrap_or(hybrid_data::block::BlockState::AIR)
    }

    fn border(&self) -> Option<&crate::state::level::border::WorldBorder> {
        self.1
    }
}

/// `BlockGetter.getBlockFloorHeight(pos)`.
fn block_floor_height(level: &dyn physics::Blocks, pos: BlockPos) -> f64 {
    let top = |p: BlockPos| {
        level
            .state(p)
            .collision_shape()
            .iter()
            .map(|b| b[4])
            .reduce(f64::max)
    };
    match top(pos) {
        Some(h) => h,
        None => match top(BlockPos::new(pos.x, pos.y - 1, pos.z)) {
            Some(h) if h >= 1.0 => h - 1.0,
            _ => f64::NEG_INFINITY,
        },
    }
}

fn floor_valid(h: f64) -> bool {
    h.is_finite() && h < 1.0
}

/// `DismountHelper.canDismountTo`: the passenger's box at `target` is free of blocks.
fn can_dismount_to(
    level: &dyn physics::Blocks,
    width: f64,
    height: f64,
    target: Vec3,
    scratch: &mut Vec<Aabb>,
) -> bool {
    let half = width / 2.0;
    let b = Aabb::new(
        target.x - half,
        target.y,
        target.z - half,
        target.x + half,
        target.y + height,
        target.z + half,
    );
    physics::no_collision(level, &b, scratch)
}

/// `LivingEntity.dismountVehicle` off a `vehicle` that stays: its dismount location, or in a
/// portal the same as off a removed one ([`removed_vehicle_spot`]).
pub(super) fn dismount_vehicle(
    ents: &Entities,
    blocks: &dyn physics::Blocks,
    data: Option<&hybrid_gamedata::GameData>,
    vehicle: EntityId,
    passenger: EntityId,
) -> Option<Vec3> {
    let v = ents.store.get(vehicle)?;
    let vpos = v.pos();
    let in_portal = {
        let at = BlockPos::containing(vpos.x, vpos.y, vpos.z);
        data.is_some_and(|d| {
            d.tags.block(
                blocks.state(at).block().0,
                hybrid_data::tags::block::PORTALS,
            )
        })
    };
    if !in_portal {
        return dismount_location(ents, blocks, vehicle, passenger);
    }
    removed_vehicle_spot(ents, Some(blocks), vehicle, passenger)
}

/// `LivingEntity.dismountVehicle` off a removed vehicle: the passenger's own spot at the higher
/// of both heights moved to the nearest free spot (`findFreePosition` within its own box);
/// without `blocks` the free spot is not searched.
pub(super) fn removed_vehicle_spot(
    ents: &Entities,
    blocks: Option<&dyn physics::Blocks>,
    vehicle: EntityId,
    passenger: EntityId,
) -> Option<Vec3> {
    let vpos = ents.store.get(vehicle)?.pos();
    let p = ents.store.get(passenger)?;
    let ppos = p.pos();
    let target = Vec3::new(ppos.x, ppos.y.max(vpos.y), ppos.z);
    let Some(blocks) = blocks else {
        return Some(target);
    };
    let (w, h) = (f64::from(p.dims().width), f64::from(p.dims().height));
    if w > 4.0 || h > 4.0 {
        return Some(target);
    }
    let half = h / 2.0;
    let center = Vec3::new(target.x, target.y + half, target.z);
    // `AABB.ofSize(center, width, height, width)`.
    let allowed = Aabb::new(
        center.x - w / 2.0,
        center.y - half,
        center.z - w / 2.0,
        center.x + w / 2.0,
        center.y + half,
        center.z + w / 2.0,
    );
    Some(
        crate::experience_orb::find_free_position(blocks, &allowed, center, [w, h, w])
            .map_or(target, |c| Vec3::new(c.x, c.y - half, c.z)),
    )
}

/// `getDismountLocationForPassenger`.
fn dismount_location(
    ents: &Entities,
    level: &dyn physics::Blocks,
    vehicle: EntityId,
    passenger: EntityId,
) -> Option<Vec3> {
    let v = ents.store.get(vehicle)?;
    let p = ents.store.get(passenger)?;
    let vpos = v.pos();
    let fallback = Vec3::new(vpos.x, v.aabb().max_y, vpos.z);
    let (pw, ph) = (f64::from(p.dims().width), f64::from(p.dims().height));
    let mut scratch = Vec::new();
    // `HappyGhast.getDismountLocationForPassenger`: always the top centre.
    if ents
        .mob(vehicle)
        .is_some_and(|m| m.kind == Kind::HappyGhast)
    {
        return Some(fallback);
    }
    if let Some(m) = ents.minecart(vehicle) {
        let flipped = m.flipped;
        if let Some(t) = minecart_dismount(ents, level, vehicle, passenger, flipped) {
            return Some(t);
        }
        return Some(fallback);
    }
    if ents.boat(vehicle).is_some() {
        // `getCollisionHorizontalEscapeVector(getBbWidth() * Mth.SQRT_OF_TWO, passengerWidth,
        // passengerYRot)`: the width product and the direction are floats (`Mth.sin`).
        let width = f64::from(v.dims().width * (std::f64::consts::SQRT_2 as f32));
        let distance = (width + pw + f64::from(1.0e-5f32)) / 2.0;
        let angle = f64::from(p.rot().y_rot * (std::f64::consts::PI / 180.0) as f32);
        let (xd, zd) = (
            f64::from(-hybrid_base::math::sin(angle)),
            f64::from(hybrid_base::math::cos(angle)),
        );
        let d2 = xd.abs().max(zd.abs());
        let (tx, tz) = (vpos.x + xd * distance / d2, vpos.z + zd * distance / d2);
        let target = BlockPos::containing(tx, v.aabb().max_y, tz);
        let below = BlockPos::new(target.x, target.y - 1, target.z);
        if !crate::mob::is_water(physics::Blocks::state(level, below)) {
            let targets: Vec<Vec3> = [target, below]
                .into_iter()
                .filter_map(|pos| {
                    let h = block_floor_height(level, pos);
                    floor_valid(h).then(|| Vec3::new(tx, f64::from(pos.y) + h, tz))
                })
                .collect();
            for (width, height) in dismount_poses(ents, passenger, pw, ph) {
                for &t in &targets {
                    if can_dismount_to(level, width, height, t, &mut scratch) {
                        return Some(t);
                    }
                }
            }
        }
        return Some(fallback);
    }
    if ents.mob(vehicle).is_some_and(|m| {
        matches!(
            m.kind,
            Kind::Horse
                | Kind::Donkey
                | Kind::Mule
                | Kind::ZombieHorse
                | Kind::SkeletonHorse
                | Kind::Llama
                | Kind::TraderLlama
                | Kind::Camel
                | Kind::CamelHusk
        )
    }) {
        return Some(horse_dismount(ents, level, vehicle, passenger).unwrap_or(vpos));
    }
    if ents.mob(vehicle).is_some_and(|m| m.kind == Kind::Strider) {
        return Some(strider_dismount(ents, level, vehicle, passenger).unwrap_or(fallback));
    }
    // `Entity.getDismountLocationForPassenger`: the top centre of other vehicles.
    if !is_animal(v.kind()) {
        return Some(fallback);
    }
    // `Animal.getDismountLocationForPassenger`: the blocks around the vehicle in
    // `DismountHelper.offsetsForDirection(getMotionDirection())` order, for each pose.
    let yaw = f64::from(v.rot().y_rot);
    let dir = floor(yaw / 90.0 + 0.5) & 3;
    // `Direction.from2DDataValue`: south, west, north, east.
    let (dx, dz) = [(0, 1), (-1, 0), (0, -1), (1, 0)][usize::try_from(dir).unwrap_or(0)];
    // Clockwise of the direction.
    let (cx, cz) = (-dz, dx);
    let offsets = [
        (cx, cz),
        (-cx, -cz),
        (-dx + cx, -dz + cz),
        (-dx - cx, -dz - cz),
        (dx + cx, dz + cz),
        (dx - cx, dz - cz),
        (-dx, -dz),
        (dx, dz),
    ];
    let base = BlockPos::containing(vpos.x, vpos.y, vpos.z);
    for (width, height) in dismount_poses(ents, passenger, pw, ph) {
        for (ox, oz) in offsets {
            let pos = BlockPos::new(base.x + ox, base.y, base.z + oz);
            let h = block_floor_height(level, pos);
            if floor_valid(h) {
                let t = Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + h,
                    f64::from(pos.z) + 0.5,
                );
                if can_dismount_to(level, width, height, t, &mut scratch) {
                    return Some(t);
                }
            }
        }
    }
    Some(fallback)
}

/// `getDismountPoses` with their box sizes (`getLocalBoundsForPose`): players try standing,
/// crouching and swimming (`Player` dimensions times their scale), other entities their own
/// box of `width` × `height`.
fn dismount_poses(
    ents: &Entities,
    passenger: EntityId,
    width: f64,
    height: f64,
) -> Vec<(f64, f64)> {
    if ents.player(passenger).is_none() {
        return vec![(width, height)];
    }
    // Every player pose is 0.6 wide: the width gives the scale.
    let w = width as f32;
    let scale = w / 0.6;
    [1.8_f32, 1.5, 0.6]
        .into_iter()
        .map(|h| (f64::from(w), f64::from(h * scale)))
        .collect()
}

/// `AbstractHorse.getDismountLocationForPassenger`: beside the rider's main hand, then its
/// other hand (`getDismountLocationInDirection`); `None` falls back to the horse's position.
fn horse_dismount(
    ents: &Entities,
    level: &dyn physics::Blocks,
    vehicle: EntityId,
    passenger: EntityId,
) -> Option<Vec3> {
    let v = ents.store.get(vehicle)?;
    let p = ents.store.get(passenger)?;
    let right = match ents.player(passenger) {
        Some(pd) => pd.client.main_hand == crate::state::player::MainHand::Right,
        None => !ents.mob(passenger).is_some_and(|m| m.left_handed),
    };
    let (vw, pw) = (f64::from(v.dims().width), f64::from(p.dims().width));
    let (vpos, aabb, y_rot) = (v.pos(), v.aabb(), v.rot().y_rot);
    // `getDismountPoses` with their box sizes.
    let poses: Vec<(f64, f64)> = if ents.player(passenger).is_some() {
        vec![(0.6, 1.8), (0.6, 1.5), (0.6, 0.6)]
    } else {
        vec![(pw, f64::from(p.dims().height))]
    };
    let mut scratch = Vec::new();
    for main in [true, false] {
        let side = if right == main { 90.0 } else { -90.0 };
        // `getCollisionHorizontalEscapeVector(width, passengerWidth, yRot +- 90)`.
        let distance = (vw + pw + f64::from(1.0e-5_f32)) / 2.0;
        let angle = f64::from((y_rot + side) * (std::f32::consts::PI / 180.0));
        let (xd, zd) = (
            -hybrid_base::math::sin(angle),
            hybrid_base::math::cos(angle),
        );
        let scale = xd.abs().max(zd.abs());
        let (tx, tz) = (
            vpos.x + f64::from(xd) * distance / f64::from(scale),
            vpos.z + f64::from(zd) * distance / f64::from(scale),
        );
        let limit = aabb.max_y + 0.75;
        for &(width, height) in &poses {
            let mut pos = BlockPos::containing(tx, aabb.min_y, tz);
            loop {
                let h = block_floor_height(level, pos);
                if f64::from(pos.y) + h > limit {
                    break;
                }
                if floor_valid(h) {
                    let t = Vec3::new(tx, f64::from(pos.y) + h, tz);
                    if can_dismount_to(level, width, height, t, &mut scratch) {
                        return Some(t);
                    }
                }
                pos = BlockPos::new(pos.x, pos.y + 1, pos.z);
                // `do { ... } while (y < limit)` (the bytecode's `dcmpg; iflt`): the blocks up
                // to the jump limit, so a side up to 2.35 blocks higher still takes the rider.
                if f64::from(pos.y) >= limit {
                    break;
                }
            }
        }
    }
    None
}

/// `Strider.getDismountLocationForPassenger`: the blocks from the strider's top down to half a
/// block below it, towards the rider's yaw and 22.5 and 45 degrees to each side, that hold
/// no lava, for each pose the passenger can take; `None` falls back to the strider's top.
fn strider_dismount(
    ents: &Entities,
    level: &dyn physics::Blocks,
    vehicle: EntityId,
    passenger: EntityId,
) -> Option<Vec3> {
    let v = ents.store.get(vehicle)?;
    let p = ents.store.get(passenger)?;
    let (vw, pw) = (v.dims().width, p.dims().width);
    let (vpos, aabb, y_rot) = (v.pos(), v.aabb(), p.rot().y_rot);
    let (top, bottom) = (aabb.max_y, aabb.min_y - 0.5);
    let mut targets: Vec<BlockPos> = Vec::new();
    for offset in [0.0_f32, -22.5, 22.5, -45.0, 45.0] {
        // `getCollisionHorizontalEscapeVector(width, passengerWidth, yRot)`.
        let distance = (f64::from(vw) + f64::from(pw) + f64::from(1.0e-5_f32)) / 2.0;
        let a = f64::from((y_rot + offset) * (std::f32::consts::PI / 180.0));
        let (xd, zd) = (-hybrid_base::math::sin(a), hybrid_base::math::cos(a));
        let scale = xd.abs().max(zd.abs());
        let mut pos = BlockPos::containing(
            vpos.x + f64::from(xd) * distance / f64::from(scale),
            top,
            vpos.z + f64::from(zd) * distance / f64::from(scale),
        );
        let mut y = top;
        while y > bottom {
            if !targets.contains(&pos) {
                targets.push(pos);
            }
            pos = BlockPos::new(pos.x, pos.y - 1, pos.z);
            y -= 1.0;
        }
    }
    // `getDismountPoses` with their box sizes.
    let poses: Vec<(f64, f64)> = if ents.player(passenger).is_some() {
        vec![(0.6, 1.8), (0.6, 1.5), (0.6, 0.6)]
    } else {
        vec![(f64::from(pw), f64::from(p.dims().height))]
    };
    let mut scratch = Vec::new();
    for pos in targets {
        if crate::mob::is_lava(physics::Blocks::state(level, pos)) {
            continue;
        }
        let h = block_floor_height(level, pos);
        if !floor_valid(h) {
            continue;
        }
        let t = Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + h,
            f64::from(pos.z) + 0.5,
        );
        for &(width, height) in &poses {
            if can_dismount_to(level, width, height, t, &mut scratch) {
                return Some(t);
            }
        }
    }
    None
}

/// `AbstractMinecart.getDismountLocationForPassenger`: the blocks beside the minecart's
/// direction of travel, at its height, one up and one down, for each pose the passenger can
/// take.
fn minecart_dismount(
    ents: &Entities,
    level: &dyn physics::Blocks,
    vehicle: EntityId,
    passenger: EntityId,
    flipped: bool,
) -> Option<Vec3> {
    // `Direction.from2DDataValue`: south, west, north, east; clockwise is the next one.
    const STEPS: [(i32, i32); 4] = [(0, 1), (-1, 0), (0, -1), (1, 0)];
    // `getDismountPoses` with their heights (`POSE_DISMOUNT_HEIGHTS`).
    const ALL: &[i32] = &[0, 1, -1];
    let v = ents.store.get(vehicle)?;
    let p = ents.store.get(passenger)?;
    // `getMotionDirection`: the clockwise of the facing (of its opposite when flipped).
    let yaw = f64::from(v.rot().y_rot);
    let mut dir = usize::try_from(floor(yaw / 90.0 + 0.5) & 3).unwrap_or(0);
    if flipped {
        dir = (dir + 2) & 3;
    }
    let (dx, dz) = STEPS[(dir + 1) & 3];
    // `DismountHelper.offsetsForDirection(forward)`.
    let (rx, rz) = (-dz, dx);
    let (lx, lz) = (-rx, -rz);
    let (bx, bz) = (-dx, -dz);
    let offsets = [
        (rx, rz),
        (lx, lz),
        (bx + rx, bz + rz),
        (bx + lx, bz + lz),
        (dx + rx, dz + rz),
        (dx + lx, dz + lz),
        (bx, bz),
        (dx, dz),
    ];
    let base = BlockPos::containing(v.pos().x, v.pos().y, v.pos().z);
    let poses: Vec<(f64, f64, &[i32])> = if ents.player(passenger).is_some() {
        vec![(0.6, 1.8, ALL), (0.6, 1.5, ALL), (0.6, 0.6, &[0, 1])]
    } else {
        let d = p.dims();
        vec![(f64::from(d.width), f64::from(d.height), ALL)]
    };
    let mut scratch = Vec::new();
    for (width, height, heights) in poses {
        let reach = width.min(1.0);
        for &oy in heights {
            for &(ox, oz) in &offsets {
                let pos = BlockPos::new(base.x + ox, base.y + oy, base.z + oz);
                let h = block_floor_height(level, pos);
                if !floor_valid(h) {
                    continue;
                }
                let t = Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + h,
                    f64::from(pos.z) + 0.5,
                );
                if can_dismount_to(level, reach, height, t, &mut scratch) {
                    return Some(t);
                }
            }
        }
    }
    None
}
