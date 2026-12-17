//! Physics queries for plugins (anti-cheat): block collision boxes, box checks and movement
//! collision with the physics the server's own movement check uses
//! (`hybrid_game::mob::physics`), and a player's movement state. Reads only: they work on
//! a world's owner and inside hooks that lend the level.

use super::ReadWorld;
use hybrid_abi::{worlds::box_hit, worlds::move_flag};
use hybrid_base::{Aabb, Vec3};
use hybrid_game::mob::{self, Blocks, Collider};

type Result<T> = std::result::Result<T, i32>;

fn to_aabb(b: [f64; 6]) -> Aabb {
    Aabb::new(b[0], b[1], b[2], b[3], b[4], b[5])
}

/// The border's collision boxes for an entity box `area`, cut to `area`.
fn border_boxes(blocks: &dyn Blocks, area: &Aabb, out: &mut Vec<[f64; 6]>) {
    let Some(border) = blocks.border() else {
        return;
    };
    let mut colliders = Vec::new();
    mob::border_boxes(border, area, area, &mut colliders);
    for c in colliders {
        if let Collider::Box(b) = c
            && b.intersects(area)
        {
            out.push([
                b.min_x.max(area.min_x),
                b.min_y.max(area.min_y),
                b.min_z.max(area.min_z),
                b.max_x.min(area.max_x),
                b.max_y.min(area.max_y),
                b.max_z.min(area.max_z),
            ]);
        }
    }
}

/// `collision_boxes`.
pub(super) fn collision_boxes(
    w: &impl ReadWorld,
    area: [f64; 6],
    border: bool,
    out: &mut Vec<[f64; 6]>,
) -> Result<()> {
    let level = w.level()?;
    let area = to_aabb(area);
    let mut boxes = Vec::new();
    mob::block_boxes(level, &area, &mut boxes);
    out.extend(
        boxes
            .iter()
            .map(|b| [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z]),
    );
    if border {
        border_boxes(level, &area, out);
    }
    Ok(())
}

/// `box_check`.
pub(super) fn box_check(w: &impl ReadWorld, area: [f64; 6], border: bool) -> Result<u32> {
    let level = w.level()?;
    let area = to_aabb(area);
    let mut hit = 0;
    let mut borders = Vec::new();
    if border {
        border_boxes(level, &area, &mut borders);
    }
    // The border's boxes count like blocks: touching faces do not collide.
    let border_overlaps = borders.iter().any(|b| {
        b[3] - 1.0e-7 > area.min_x
            && b[0] + 1.0e-7 < area.max_x
            && b[5] - 1.0e-7 > area.min_z
            && b[2] + 1.0e-7 < area.max_z
    });
    if border_overlaps || !mob::no_collision(level, &area, &mut Vec::new()) {
        hit |= box_hit::COLLISION;
    }
    if mob::contains_any_liquid(level, &area) {
        hit |= box_hit::LIQUID;
    }
    Ok(hit)
}

/// `collide_move`: `Entity.collide` as the server's movement check runs it for players.
pub(super) fn collide_move(
    w: &impl ReadWorld,
    bounds: [f64; 6],
    [x, y, z]: [f64; 3],
    step_height: f32,
    on_ground: bool,
) -> Result<([f64; 3], u32)> {
    let level = w.level()?;
    let wanted = Vec3::new(x, y, z);
    let moved = mob::collide(
        level,
        to_aabb(bounds),
        wanted,
        step_height,
        on_ground,
        &mut Vec::new(),
    );
    let mut flags = 0;
    if moved.x != wanted.x {
        flags |= move_flag::COLLIDED_X | move_flag::HORIZONTAL_COLLISION;
    }
    if moved.z != wanted.z {
        flags |= move_flag::COLLIDED_Z | move_flag::HORIZONTAL_COLLISION;
    }
    if moved.y != wanted.y {
        flags |= move_flag::COLLIDED_Y;
        if wanted.y < 0.0 {
            flags |= move_flag::ON_GROUND;
        }
    }
    Ok(([moved.x, moved.y, moved.z], flags))
}
