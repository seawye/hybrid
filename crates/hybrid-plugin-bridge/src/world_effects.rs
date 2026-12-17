//! The world border (`/worldborder`), explosions and ray traces for plugins.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use super::ReadWorld;
use hybrid_abi::worlds::raytrace_flag;
use hybrid_abi::worlds::{BorderInfo, RayHit, explode_flag, ray_hit};
use hybrid_abi::{self as abi, status};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_config::GameMode;
use hybrid_game::level::{
    BlockInteraction, ExplosionStyle, Level, MAX_CENTER_COORDINATE, MAX_SIZE,
};
use hybrid_protocol::packets::play::clientbound::{
    SetBorderCenter, SetBorderLerpSize, SetBorderSize, SetBorderWarningDelay,
    SetBorderWarningDistance,
};
use hybrid_world::entity::EntityId;

use super::PluginWorld;
use crate::PluginFrame;

type Result<T> = std::result::Result<T, i32>;

pub(super) fn border(w: &impl ReadWorld) -> Result<BorderInfo> {
    let border = &w.level()?.border;
    Ok(BorderInfo {
        size: abi::size_of::<BorderInfo>(),
        center_x: border.center_x(),
        center_z: border.center_z(),
        diameter: border.size(),
        target: border.lerp_target(),
        lerp_ticks: border.lerp_time(),
        damage_per_block: border.damage_per_block(),
        safe_zone: border.safe_zone(),
        warning_blocks: border.warning_blocks(),
        warning_time: border.warning_time() / 20,
    })
}

/// `/worldborder center`, `set`, `damage`, `warning` at once: what changed is applied and the
/// world's players are told as the border's listeners tell them. Values outside the command's
/// ranges are [`status::INVALID_ARGUMENT`].
pub(super) fn set_border(w: &mut PluginWorld<'_>, b: &BorderInfo) -> Result<()> {
    let size_ok = |v: f64| (1.0..=MAX_SIZE).contains(&v);
    let center_ok = |v: f64| v.abs() <= MAX_CENTER_COORDINATE;
    let non_negative = |v: f64| v.is_finite() && v >= 0.0;
    if !center_ok(b.center_x)
        || !center_ok(b.center_z)
        || !size_ok(b.diameter)
        || !size_ok(b.target)
        || !non_negative(b.damage_per_block)
        || !non_negative(b.safe_zone)
        || b.warning_blocks < 0
        || b.warning_time < 0
        || b.lerp_ticks < 0
    {
        return Err(status::INVALID_ARGUMENT);
    }
    let global = w.1;
    let level = w.0.level_mut();
    let game_time = level.game_time();
    let players = &level.entities;
    let border = &mut level.border;
    if border.center_x() != b.center_x || border.center_z() != b.center_z {
        border.set_center(b.center_x, b.center_z);
        broadcast(
            global,
            players,
            &SetBorderCenter {
                center_x: b.center_x,
                center_z: b.center_z,
            },
        );
    }
    let moving = b.lerp_ticks > 0 && b.target != b.diameter;
    let same_size = if moving {
        border.size() == b.diameter
            && border.lerp_target() == b.target
            && border.lerp_time() == b.lerp_ticks
    } else {
        border.lerp_time() == 0 && border.size() == b.target
    };
    if !same_size {
        if moving {
            border.lerp_size_between(b.diameter, b.target, b.lerp_ticks, game_time);
            broadcast(
                global,
                players,
                &SetBorderLerpSize {
                    old_size: border.size(),
                    new_size: border.lerp_target(),
                    lerp_time: border.lerp_time(),
                },
            );
        } else {
            border.set_size(b.target);
            broadcast(
                global,
                players,
                &SetBorderSize {
                    size: border.lerp_target(),
                },
            );
        }
    }
    if border.damage_per_block() != b.damage_per_block {
        border.set_damage_per_block(b.damage_per_block);
    }
    if border.safe_zone() != b.safe_zone {
        border.set_safe_zone(b.safe_zone);
    }
    if border.warning_blocks() != b.warning_blocks {
        border.set_warning_blocks(b.warning_blocks);
        broadcast(
            global,
            players,
            &SetBorderWarningDistance {
                warning_blocks: b.warning_blocks,
            },
        );
    }
    // The border keeps the warning time in ticks (`TimeArgument`); a value read back
    // unchanged (whole seconds) leaves it alone.
    let warning_ticks = b.warning_time.saturating_mul(20);
    if border.warning_time() / 20 != b.warning_time {
        border.set_warning_time(warning_ticks);
        broadcast(
            global,
            players,
            &SetBorderWarningDelay {
                warning_delay: warning_ticks,
            },
        );
    }
    Ok(())
}

/// `broadcastAll(packet, dimension)`: a border packet to the players of one world.
fn broadcast(
    global: &dyn PluginFrame,
    players: &hybrid_game::entities::Entities,
    packet: &impl hybrid_protocol::Packet,
) {
    global.broadcast_border(players, &hybrid_protocol::SharedPacket::of(packet));
}

// --- Explosions ---------------------------------------------------------------------------

/// `ServerExplosion.getIndirectSourceEntity`: a primed TNT's owner, a living source itself.
fn indirect_source(
    entities: &hybrid_game::entities::Entities,
    id: EntityId,
) -> Option<EntityId> {
    if let Some(tnt) = entities.primed_tnt(id) {
        return tnt.owner;
    }
    (entities.player(id).is_some() || entities.mob(id).is_some()).then_some(id)
}

/// `ServerLevel.explode` as `PrimedTnt.explode` makes it (`ExplosionInteraction.TNT`: drops
/// decay with `tnt_explosion_drop_decay`), without breaking blocks unless asked, with fire
/// when asked; the damage applies at once.
pub(super) fn explode(
    w: &mut PluginWorld<'_>,
    [x, y, z]: [f64; 3],
    power: f32,
    flags: u32,
    source: Option<u128>,
) -> Result<()> {
    let (source, indirect) = match source {
        Some(uuid) => {
            let entities = w.0.entities();
            let id = super::any_entity(entities, uuid).ok_or(status::NOT_FOUND)?;
            (Some(id), indirect_source(entities, id))
        }
        None => (None, None),
    };
    let level = w.0.level_mut();
    let interaction = if flags & explode_flag::BREAK_BLOCKS == 0 {
        BlockInteraction::Keep
    } else if level.settings.tnt_explosion_drop_decay {
        BlockInteraction::DestroyWithDecay
    } else {
        BlockInteraction::Destroy
    };
    let style = ExplosionStyle {
        fire: flags & explode_flag::FIRE != 0,
        ..ExplosionStyle::default()
    };
    level.explode_with(
        source,
        indirect,
        Vec3::new(x, y, z),
        power,
        interaction,
        style,
    );
    w.0.after_explosion();
    Ok(())
}

// --- Ray traces ---------------------------------------------------------------------------

/// `Direction.getApproximateNearest`: the first of down, up, north, south, west and east
/// (their 3D data values) whose normal is closest to `d`.
fn nearest_face(d: Vec3) -> u32 {
    let dots = [-d.y, d.y, -d.z, d.z, -d.x, d.x];
    let mut best = 2;
    // `Float.MIN_VALUE`.
    let mut max = f64::from(f32::from_bits(1));
    for (face, dot) in (0u32..).zip(dots) {
        let dot = f64::from(dot as f32);
        if dot > max {
            max = dot;
            best = face;
        }
    }
    best
}

/// `VoxelShape.clip` of block-local boxes at `pos`: the fraction of the segment where it
/// enters them and the face it enters through (a start inside hits at once, the face facing
/// the ray).
fn shape_clip(boxes: &[[f64; 6]], pos: BlockPos, from: Vec3, to: Vec3) -> Option<(f64, u32)> {
    // `AABB.clip` → `getDirection`: x (west, east), then y (down, up), then z (north, south).
    const FACES: [[u32; 2]; 3] = [[4, 5], [0, 1], [2, 3]];
    if boxes.is_empty() {
        return None;
    }
    let d = [to.x - from.x, to.y - from.y, to.z - from.z];
    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 1.0e-7 {
        return None;
    }
    let o = [f64::from(pos.x), f64::from(pos.y), f64::from(pos.z)];
    let f = [from.x, from.y, from.z];
    let test = [
        f[0] + d[0] * 0.001 - o[0],
        f[1] + d[1] * 0.001 - o[1],
        f[2] + d[2] * 0.001 - o[2],
    ];
    if boxes
        .iter()
        .any(|b| (0..3).all(|a| b[a] <= test[a] && test[a] < b[a + 3]))
    {
        let face = nearest_face(Vec3::new(d[0], d[1], d[2])) ^ 1;
        return Some((0.001, face));
    }
    let mut scale = 1.0;
    let mut hit = None;
    for b in boxes {
        for a in 0..3 {
            let (plane, face) = if d[a] > 1.0e-7 {
                (b[a] + o[a], FACES[a][0])
            } else if d[a] < -1.0e-7 {
                (b[a + 3] + o[a], FACES[a][1])
            } else {
                continue;
            };
            let s = (plane - f[a]) / d[a];
            let (ib, ic) = ((a + 1) % 3, (a + 2) % 3);
            let pb = f[ib] + s * d[ib];
            let pc = f[ic] + s * d[ic];
            if 0.0 < s
                && s < scale
                && b[ib] + o[ib] - 1.0e-7 < pb
                && pb < b[ib + 3] + o[ib] + 1.0e-7
                && b[ic] + o[ic] - 1.0e-7 < pc
                && pc < b[ic + 3] + o[ic] + 1.0e-7
            {
                scale = s;
                hit = Some(face);
            }
        }
    }
    hit.map(|face| (scale, face))
}

/// The hit in one block: its collision shape and its fluid's shape, the nearer of the two
/// (the block's on a tie), as `Level.clip` with `ClipContext.Block.COLLIDER`.
fn block_hit(level: &Level, pos: BlockPos, from: Vec3, to: Vec3, flags: u32) -> Option<(f64, u32)> {
    let state = level.block(pos);
    let block = if flags & raytrace_flag::BLOCKS == 0 {
        None
    } else {
        // Bamboo, flowers and the speleothems: the shape moved by the random offset.
        use hybrid_game::mob::{collision_offset, moved_shape, shape_offset};
        let mut moved = Vec::new();
        let (shape, offset) = if flags & raytrace_flag::OUTLINE != 0 {
            (
                state.outline_shape(),
                shape_offset(
                    state,
                    hybrid_data::block::flags::OUTLINE_OFFSET,
                    pos.x,
                    pos.z,
                ),
            )
        } else {
            (
                state.collision_shape(),
                collision_offset(state, pos.x, pos.z),
            )
        };
        shape_clip(moved_shape(shape, offset, &mut moved), pos, from, to)
    };
    let fluid = state.fluid_state();
    let liquid = if flags & raytrace_flag::FLUIDS != 0
        && !fluid.is_empty()
        && (flags & raytrace_flag::SOURCE_FLUIDS == 0 || fluid.info().source)
    {
        let height = hybrid_game::mob::fluid_shape_height(level, fluid, pos);
        shape_clip(&[[0.0, 0.0, 0.0, 1.0, height, 1.0]], pos, from, to)
    } else {
        None
    };
    match (block, liquid) {
        (Some(b), Some(l)) => Some(if b.0 <= l.0 { b } else { l }),
        (b, l) => b.or(l),
    }
}

/// `BlockGetter.traverseBlocks` from `from` to `to`: the first block hit with its fraction of
/// the segment and face.
fn trace_blocks(level: &Level, from: Vec3, to: Vec3, flags: u32) -> Option<(BlockPos, f64, u32)> {
    use hybrid_base::math::{floor, frac};
    if from == to {
        return None;
    }
    let lerp = |t: f64, a: f64, b: f64| a + t * (b - a);
    let (to_x, to_y, to_z) = (
        lerp(-1.0e-7, to.x, from.x),
        lerp(-1.0e-7, to.y, from.y),
        lerp(-1.0e-7, to.z, from.z),
    );
    let (from_x, from_y, from_z) = (
        lerp(-1.0e-7, from.x, to.x),
        lerp(-1.0e-7, from.y, to.y),
        lerp(-1.0e-7, from.z, to.z),
    );
    let (mut bx, mut by, mut bz) = (floor(from_x), floor(from_y), floor(from_z));
    let hit = |pos: BlockPos| block_hit(level, pos, from, to, flags).map(|(s, f)| (pos, s, f));
    if let Some(h) = hit(BlockPos::new(bx, by, bz)) {
        return Some(h);
    }
    let (dx, dy, dz) = (to_x - from_x, to_y - from_y, to_z - from_z);
    let sign = |d: f64| -> i32 {
        if d > 0.0 {
            1
        } else if d < 0.0 {
            -1
        } else {
            0
        }
    };
    let (sx, sy, sz) = (sign(dx), sign(dy), sign(dz));
    let delta = |s: i32, d: f64| {
        if s == 0 { f64::MAX } else { f64::from(s) / d }
    };
    let (tdx, tdy, tdz) = (delta(sx, dx), delta(sy, dy), delta(sz, dz));
    let start = |s: i32, td: f64, f: f64| td * if s > 0 { 1.0 - frac(f) } else { frac(f) };
    let (mut tx, mut ty, mut tz) = (
        start(sx, tdx, from_x),
        start(sy, tdy, from_y),
        start(sz, tdz, from_z),
    );
    while tx <= 1.0 || ty <= 1.0 || tz <= 1.0 {
        if tx < ty {
            if tx < tz {
                bx = bx.wrapping_add(sx);
                tx += tdx;
            } else {
                bz = bz.wrapping_add(sz);
                tz += tdz;
            }
        } else if ty < tz {
            by = by.wrapping_add(sy);
            ty += tdy;
        } else {
            bz = bz.wrapping_add(sz);
            tz += tdz;
        }
        if let Some(h) = hit(BlockPos::new(bx, by, bz)) {
            return Some(h);
        }
    }
    None
}

/// The nearest entity whose box the segment enters (`ProjectileUtil.getEntityHitResult`: a
/// box the segment starts in is hit at its start), not a spectator nor `ignore`.
fn trace_entities(
    level: &Level,
    from: Vec3,
    to: Vec3,
    ignore: Option<u128>,
) -> Option<(u128, f64, Vec3)> {
    let entities = &level.entities;
    let area = Aabb::new(
        from.x.min(to.x),
        from.y.min(to.y),
        from.z.min(to.z),
        from.x.max(to.x),
        from.y.max(to.y),
        from.z.max(to.z),
    );
    let mut best: Option<(u128, f64, Vec3)> = None;
    entities.store.for_each_in(&area, false, |id| {
        let Some(e) = entities.store.get(id) else {
            return;
        };
        if Some(e.uuid()) == ignore
            || entities
                .player(id)
                .is_some_and(|p| p.game_mode == GameMode::Spectator)
        {
            return;
        }
        let b = e.aabb();
        let hit = if b.contains(from.x, from.y, from.z) {
            Some((0.0, from))
        } else {
            hybrid_game::mob::aabb_clip(&b, from, to).map(|p| (p.distance_to_sqr(from), p))
        };
        if let Some((distance, pos)) = hit
            && best.as_ref().is_none_or(|(_, d, _)| distance < *d)
        {
            best = Some((e.uuid(), distance, pos));
        }
    });
    best
}

/// The nearest hit of a ray: blocks first, then the entities before the block hit.
pub(super) fn raytrace(
    w: &impl ReadWorld,
    [fx, fy, fz]: [f64; 3],
    [tx, ty, tz]: [f64; 3],
    flags: u32,
    ignore: Option<u128>,
) -> Result<RayHit> {
    let level = w.level()?;
    let (from, to) = (Vec3::new(fx, fy, fz), Vec3::new(tx, ty, tz));
    let blocks = flags & raytrace_flag::BLOCKS != 0;
    let fluids = flags & raytrace_flag::FLUIDS != 0;
    let vec = |v: Vec3| abi::Vec3 {
        x: v.x,
        y: v.y,
        z: v.z,
    };
    let mut hit = RayHit {
        size: abi::size_of::<RayHit>(),
        kind: ray_hit::MISS,
        pos: vec(to),
        block: abi::BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        entity: abi::Uuid::NIL,
    };
    let mut end = to;
    if (blocks || fluids)
        && let Some((pos, scale, face)) = trace_blocks(level, from, to, flags)
    {
        end = Vec3::new(
            from.x + (to.x - from.x) * scale,
            from.y + (to.y - from.y) * scale,
            from.z + (to.z - from.z) * scale,
        );
        hit.kind = ray_hit::BLOCK;
        hit.pos = vec(end);
        hit.block = abi::BlockPos {
            x: pos.x,
            y: pos.y,
            z: pos.z,
        };
        hit.face = face;
    }
    if flags & raytrace_flag::ENTITIES != 0
        && let Some((entity, _, pos)) = trace_entities(level, from, end, ignore)
    {
        hit.kind = ray_hit::ENTITY;
        hit.pos = vec(pos);
        hit.block = abi::BlockPos { x: 0, y: 0, z: 0 };
        hit.face = 0;
        hit.entity = abi::Uuid::from_u128(entity);
    }
    Ok(hit)
}

// --- Menus --------------------------------------------------------------------------------

// --- Item components ----------------------------------------------------------------------
