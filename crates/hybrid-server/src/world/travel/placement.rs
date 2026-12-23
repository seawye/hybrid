//! Where a traveller can be placed: free spots in a column and valid plugin destinations.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::{Aabb, BlockPos, Vec3};

/// Width and height of a box.
pub(super) fn size(aabb: &Aabb) -> (f32, f32) {
    (
        (aabb.max_x - aabb.min_x) as f32,
        (aabb.max_y - aabb.min_y) as f32,
    )
}

/// `PortalShape.findCollisionFreePosition`: the bottom centre nearest to `pos` where a box of
/// `width` × `height` does not collide with blocks, its centre at most half the width off
/// sideways and up to one block higher (`findFreePosition`); `pos` if there is none.
pub(super) fn free_position(
    level: &hybrid_game::level::Level,
    pos: Vec3,
    width: f32,
    height: f32,
) -> Vec3 {
    if width > 4.0 || height > 4.0 {
        return pos;
    }
    let (w, h) = (f64::from(width), f64::from(height));
    let half_height = h / 2.0;
    let center = Vec3::new(pos.x, pos.y + half_height, pos.z);
    // `AABB.ofSize(center, width, 0, width).expandTowards(0, 1, 0).inflate(1.0E-6)`.
    let allowed = Aabb::new(
        center.x - w / 2.0,
        center.y,
        center.z - w / 2.0,
        center.x + w / 2.0,
        center.y + 1.0,
        center.z + w / 2.0,
    )
    .inflate(1.0e-6, 1.0e-6, 1.0e-6);
    hybrid_game::experience_orb::find_free_position(level, &allowed, center, [w, h, w])
        .map_or(pos, |c| Vec3::new(c.x, c.y - half_height, c.z))
}

/// `BlockPos.containing(pos)`.
pub(super) fn containing(pos: Vec3) -> BlockPos {
    BlockPos::containing(pos.x, pos.y, pos.z)
}

/// Whether a plugin's destination is a place an entity can be (finite, inside the world's
/// coordinate limits).
pub(crate) fn valid_destination(pos: Vec3) -> bool {
    [pos.x, pos.y, pos.z].iter().all(|v| v.is_finite())
        && pos.x.abs() < 30_000_000.0
        && pos.z.abs() < 30_000_000.0
        && pos.y.abs() < 20_000_000.0
}
