//! The collision of a move of many blocks at once. `Entity.collide` reads the whole box around
//! the move, whose volume grows with the cube of its length. The move itself goes along one
//! axis after the other, so only the blocks on these three ways can stop it: read stretch by
//! stretch up to the first one, they give the same movement.

use super::{
    Aabb, Blocks, Collider, SnowCollision, Vec3, border_boxes, collide_axis, colliders_for,
    offset_axis,
};

/// The longest move (squared, in blocks) that reads the whole box around it.
pub(super) const WHOLE_BOX_SQR: f64 = 32.0 * 32.0;
/// The blocks of a way read at once.
const STRETCH: f64 = 16.0;
/// The longest way along one axis: farther than any client sees. A longer horizontal move stops
/// there, a longer vertical one is out of the world and goes on.
const MAX_WAY: f64 = 1024.0;

/// The collision context of the moving entity ([`colliders_for`]).
pub(super) struct Context {
    pub(super) lava_bottom: Option<f64>,
    pub(super) snow: SnowCollision,
    pub(super) entity_bottom: Option<f64>,
}

/// The movement left of `movement` after the blocks, the world border and the boxes of `solid`
/// in the way, without a step up.
#[cold]
#[inline(never)]
pub(super) fn collide(
    blocks: &dyn Blocks,
    aabb: Aabb,
    movement: Vec3,
    context: &Context,
    solid: &[Aabb],
    scratch: &mut Vec<Collider>,
) -> Vec3 {
    let order = if movement.x.abs() < movement.z.abs() {
        [1, 2, 0]
    } else {
        [1, 0, 2]
    };
    let wanted = [movement.x, movement.y, movement.z];
    let mut out = [0.0; 3];
    let mut moved = aabb;
    for axis in order {
        let mut way = wanted[axis].clamp(-MAX_WAY, MAX_WAY);
        if way == 0.0 {
            continue;
        }
        scratch.clear();
        scratch.extend(solid.iter().map(|&b| Collider::from(b)));
        if let Some(border) = blocks.border() {
            let area = aabb.expand_towards(movement.x, movement.y, movement.z);
            border_boxes(border, &aabb, &area, scratch);
        }
        way = collide_axis(scratch, &moved, axis, way);
        way = along(blocks, &moved, axis, way, context, scratch);
        out[axis] = if axis == 1 && way.abs() >= MAX_WAY {
            wanted[axis]
        } else {
            way
        };
        moved = offset_axis(moved, axis, out[axis]);
    }
    Vec3::new(out[0], out[1], out[2])
}

/// How far of `way` the box `aabb` gets along `axis` before a block stops it.
fn along(
    blocks: &dyn Blocks,
    aabb: &Aabb,
    axis: usize,
    way: f64,
    context: &Context,
    scratch: &mut Vec<Collider>,
) -> f64 {
    let mut done = 0.0;
    while done != way {
        let next = if way > 0.0 {
            (done + STRETCH).min(way)
        } else {
            (done - STRETCH).max(way)
        };
        let mut ahead = [0.0; 3];
        ahead[axis] = next - done;
        let area = offset_axis(*aabb, axis, done).expand_towards(ahead[0], ahead[1], ahead[2]);
        scratch.clear();
        colliders_for(
            blocks,
            &area,
            scratch,
            context.lava_bottom,
            context.snow,
            context.entity_bottom,
        );
        let reached = collide_axis(scratch, aabb, axis, way);
        if reached != way {
            return reached;
        }
        done = next;
    }
    way
}
