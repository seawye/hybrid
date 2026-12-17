use hybrid_base::{Aabb, Vec3};
/// Where the segment enters `b`, as a fraction of the segment (`AABB.clip`: nothing when it
/// starts inside).
pub fn segment_box(from: Vec3, to: Vec3, b: &Aabb) -> Option<f64> {
    aabb_clip_scale(b, from, to)
}

/// `AABB.clip(from, to)`: where the way from `from` to `to` enters the box; nothing when it
/// starts inside.
pub fn aabb_clip(b: &Aabb, from: Vec3, to: Vec3) -> Option<Vec3> {
    let (dx, dy, dz) = (to.x - from.x, to.y - from.y, to.z - from.z);
    aabb_clip_scale(b, from, to).map(|scale| {
        Vec3::new(
            from.x + scale * dx,
            from.y + scale * dy,
            from.z + scale * dz,
        )
    })
}

/// [`aabb_clip`] as the fraction of the way.
fn aabb_clip_scale(b: &Aabb, from: Vec3, to: Vec3) -> Option<f64> {
    let (dx, dy, dz) = (to.x - from.x, to.y - from.y, to.z - from.z);
    let mut scale = 1.0;
    let mut hit = false;
    let mut clip_point = |da: f64,
                          db: f64,
                          dc: f64,
                          point: f64,
                          (min_b, max_b): (f64, f64),
                          (min_c, max_c): (f64, f64),
                          (fa, fb, fc): (f64, f64, f64)| {
        let s = (point - fa) / da;
        let pb = fb + s * db;
        let pc = fc + s * dc;
        if 0.0 < s
            && s < scale
            && min_b - 1.0e-7 < pb
            && pb < max_b + 1.0e-7
            && min_c - 1.0e-7 < pc
            && pc < max_c + 1.0e-7
        {
            scale = s;
            hit = true;
        }
    };
    let yz = (from.x, from.y, from.z);
    if dx > 1.0e-7 {
        clip_point(
            dx,
            dy,
            dz,
            b.min_x,
            (b.min_y, b.max_y),
            (b.min_z, b.max_z),
            yz,
        );
    } else if dx < -1.0e-7 {
        clip_point(
            dx,
            dy,
            dz,
            b.max_x,
            (b.min_y, b.max_y),
            (b.min_z, b.max_z),
            yz,
        );
    }
    let zx = (from.y, from.z, from.x);
    if dy > 1.0e-7 {
        clip_point(
            dy,
            dz,
            dx,
            b.min_y,
            (b.min_z, b.max_z),
            (b.min_x, b.max_x),
            zx,
        );
    } else if dy < -1.0e-7 {
        clip_point(
            dy,
            dz,
            dx,
            b.max_y,
            (b.min_z, b.max_z),
            (b.min_x, b.max_x),
            zx,
        );
    }
    let xy = (from.z, from.x, from.y);
    if dz > 1.0e-7 {
        clip_point(
            dz,
            dx,
            dy,
            b.min_z,
            (b.min_x, b.max_x),
            (b.min_y, b.max_y),
            xy,
        );
    } else if dz < -1.0e-7 {
        clip_point(
            dz,
            dx,
            dy,
            b.max_z,
            (b.min_x, b.max_x),
            (b.min_y, b.max_y),
            xy,
        );
    }
    hit.then_some(scale)
}
