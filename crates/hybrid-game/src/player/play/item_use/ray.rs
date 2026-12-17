//! Ray casts against block outlines and boxes for the player view.

use super::super::PlayContext;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};

/// The first block the player looks at within reach (`Item.getPlayerPOVHitResult`): its
/// position, the face and the hit location.
pub(crate) fn pov_hit(
    ctx: &PlayContext<'_>,
    y_rot: f32,
    x_rot: f32,
    source_fluids: bool,
) -> Option<(BlockPos, Direction, Vec3)> {
    let from = ctx.actor.eye();
    let view = view_vector(x_rot, y_rot);
    let range = ctx.actor.block_range();
    let to = Vec3::new(
        from.x + view.x * range,
        from.y + view.y * range,
        from.z + view.z * range,
    );
    clip_outline(&*ctx.level, from, to, source_fluids)
}

/// `Entity.calculateViewVector`.
fn view_vector(x_rot: f32, y_rot: f32) -> Vec3 {
    use hybrid_base::math::{cos, sin};
    #[allow(
        clippy::cast_possible_truncation,
        clippy::as_conversions,
        reason = "Java's primitive cast"
    )]
    let degrees = (std::f64::consts::PI / 180.0) as f32;
    let x = x_rot * degrees;
    let y = -y_rot * degrees;
    let ycos = cos(f64::from(y));
    let ysin = sin(f64::from(y));
    let xcos = cos(f64::from(x));
    let xsin = sin(f64::from(x));
    Vec3::new(
        f64::from(ysin * xcos),
        f64::from(-xsin),
        f64::from(ycos * xcos),
    )
}

/// `Level.clip` with `ClipContext.Block.OUTLINE` and `Fluid.NONE` or `SOURCE_ONLY`.
fn clip_outline(
    level: &dyn super::super::PlayLevel,
    from: Vec3,
    to: Vec3,
    source_fluids: bool,
) -> Option<(BlockPos, Direction, Vec3)> {
    use hybrid_base::math::floor;
    if from == to {
        return None;
    }
    let lerp = |t: f64, a: f64, b: f64| a + t * (b - a);
    let to_x = lerp(-1.0e-7, to.x, from.x);
    let to_y = lerp(-1.0e-7, to.y, from.y);
    let to_z = lerp(-1.0e-7, to.z, from.z);
    let from_x = lerp(-1.0e-7, from.x, to.x);
    let from_y = lerp(-1.0e-7, from.y, to.y);
    let from_z = lerp(-1.0e-7, from.z, to.z);
    let hit = |pos: BlockPos| -> Option<(BlockPos, Direction, Vec3)> {
        let state = level.block(pos);
        let (ox, oy, oz) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
        // Flowers, bamboo and the speleothems: the outline moved by the random offset.
        let (dx, dz) = crate::mob::physics::shape_offset(
            state,
            hybrid_data::block::flags::OUTLINE_OFFSET,
            pos.x,
            pos.z,
        );
        let boxes: Vec<Aabb> = state
            .outline_shape()
            .iter()
            .map(|b| {
                Aabb::new(
                    ox + (b[0] + dx),
                    oy + b[1],
                    oz + (b[2] + dz),
                    ox + (b[3] + dx),
                    oy + b[4],
                    oz + (b[5] + dz),
                )
            })
            .collect();
        let block_hit = clip_boxes(&boxes, from, to);
        let fluid = state.fluid_state();
        let fluid_hit = if source_fluids && !fluid.is_empty() && fluid.info().source {
            // `FluidState.getShape`: the server's shape of the state once one is kept.
            let full_here = || {
                let above = level.block(pos.relative(Direction::Up)).fluid_state();
                !above.is_empty() && above.info().fluid == fluid.info().fluid
            };
            let height = match level.level() {
                Some(l) => crate::mob::physics::fluid_shape_height(l, fluid, pos),
                None if full_here() => 1.0,
                None => f64::from(fluid.info().own_height),
            };
            clip_boxes(
                &[Aabb::new(ox, oy, oz, ox + 1.0, oy + height, oz + 1.0)],
                from,
                to,
            )
        } else {
            None
        };
        let dist = |h: &Option<(Direction, Vec3)>| {
            h.map_or(f64::MAX, |(_, p)| {
                let (dx, dy, dz) = (p.x - from.x, p.y - from.y, p.z - from.z);
                dx * dx + dy * dy + dz * dz
            })
        };
        let best = if dist(&block_hit) <= dist(&fluid_hit) {
            block_hit
        } else {
            fluid_hit
        };
        best.map(|(d, p)| (pos, d, p))
    };
    let mut bx = floor(from_x);
    let mut by = floor(from_y);
    let mut bz = floor(from_z);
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
    let frac = |v: f64| v - v.floor();
    let (sx, sy, sz) = (sign(dx), sign(dy), sign(dz));
    let delta = |s: i32, d: f64| {
        if s == 0 { f64::MAX } else { f64::from(s) / d }
    };
    let (tdx, tdy, tdz) = (delta(sx, dx), delta(sy, dy), delta(sz, dz));
    let start = |s: i32, td: f64, f: f64| td * if s > 0 { 1.0 - frac(f) } else { frac(f) };
    let mut tx = start(sx, tdx, from_x);
    let mut ty = start(sy, tdy, from_y);
    let mut tz = start(sz, tdz, from_z);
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

/// `VoxelShape.clip`: the face and point where the segment enters the boxes (an inside start
/// hits the face facing the ray).
fn clip_boxes(boxes: &[Aabb], from: Vec3, to: Vec3) -> Option<(Direction, Vec3)> {
    if boxes.is_empty() {
        return None;
    }
    let d = Vec3::new(to.x - from.x, to.y - from.y, to.z - from.z);
    if d.x * d.x + d.y * d.y + d.z * d.z < 1.0e-7 {
        return None;
    }
    let test = Vec3::new(
        from.x + d.x * 0.001,
        from.y + d.y * 0.001,
        from.z + d.z * 0.001,
    );
    let inside = boxes.iter().any(|b| {
        test.x >= b.min_x
            && test.x < b.max_x
            && test.y >= b.min_y
            && test.y < b.max_y
            && test.z >= b.min_z
            && test.z < b.max_z
    });
    if inside {
        return Some((nearest_direction(d).opposite(), test));
    }
    let mut scale = 1.0;
    let mut direction = None;
    for b in boxes {
        if let Some(found) = aabb_direction(b, from, &mut scale, d) {
            direction = Some(found);
        }
    }
    direction.map(|dir| {
        (
            dir,
            Vec3::new(
                from.x + d.x * scale,
                from.y + d.y * scale,
                from.z + d.z * scale,
            ),
        )
    })
}

/// `Direction.getApproximateNearest`.
fn nearest_direction(d: Vec3) -> Direction {
    let mut best = Direction::North;
    let mut max = f64::MIN;
    for direction in Direction::ALL {
        let [x, y, z] = direction.normal();
        let dot = d.x * f64::from(x) + d.y * f64::from(y) + d.z * f64::from(z);
        if dot > max {
            max = dot;
            best = direction;
        }
    }
    best
}

/// `AABB.getDirection`: the face of `b` the ray enters first, if earlier than `scale`.
fn aabb_direction(b: &Aabb, from: Vec3, scale: &mut f64, d: Vec3) -> Option<Direction> {
    let mut dir = None;
    let mut clip = |da: f64,
                    db: f64,
                    dc: f64,
                    point: f64,
                    (min_b, max_b): (f64, f64),
                    (min_c, max_c): (f64, f64),
                    new: Direction,
                    (a, b0, c): (f64, f64, f64)| {
        let s = (point - a) / da;
        let pb = b0 + s * db;
        let pc = c + s * dc;
        if 0.0 < s
            && s < *scale
            && min_b - 1.0e-7 < pb
            && pb < max_b + 1.0e-7
            && min_c - 1.0e-7 < pc
            && pc < max_c + 1.0e-7
        {
            *scale = s;
            dir = Some(new);
        }
    };
    let (fx, fy, fz) = (from.x, from.y, from.z);
    if d.x > 1.0e-7 {
        clip(
            d.x,
            d.y,
            d.z,
            b.min_x,
            (b.min_y, b.max_y),
            (b.min_z, b.max_z),
            Direction::West,
            (fx, fy, fz),
        );
    } else if d.x < -1.0e-7 {
        clip(
            d.x,
            d.y,
            d.z,
            b.max_x,
            (b.min_y, b.max_y),
            (b.min_z, b.max_z),
            Direction::East,
            (fx, fy, fz),
        );
    }
    if d.y > 1.0e-7 {
        clip(
            d.y,
            d.z,
            d.x,
            b.min_y,
            (b.min_z, b.max_z),
            (b.min_x, b.max_x),
            Direction::Down,
            (fy, fz, fx),
        );
    } else if d.y < -1.0e-7 {
        clip(
            d.y,
            d.z,
            d.x,
            b.max_y,
            (b.min_z, b.max_z),
            (b.min_x, b.max_x),
            Direction::Up,
            (fy, fz, fx),
        );
    }
    if d.z > 1.0e-7 {
        clip(
            d.z,
            d.x,
            d.y,
            b.min_z,
            (b.min_x, b.max_x),
            (b.min_y, b.max_y),
            Direction::North,
            (fz, fx, fy),
        );
    } else if d.z < -1.0e-7 {
        clip(
            d.z,
            d.x,
            d.y,
            b.max_z,
            (b.min_x, b.max_x),
            (b.min_y, b.max_y),
            Direction::South,
            (fz, fx, fy),
        );
    }
    dir
}
