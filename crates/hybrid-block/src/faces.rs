//! Faces of block shapes (`VoxelShape.getFaceShape`, `Block.isFaceFull`, `Block.isShapeFullBlock`).

use hybrid_base::Direction;
use hybrid_data::block::Shape;

use crate::{Axis, DirExt};

const EPS: f64 = 1.0e-7;

/// Whether `shape` has no boxes.
#[inline]
pub fn shape_is_empty(shape: Shape) -> bool {
    shape.is_empty()
}

/// The boxes of `shape` touching the face towards `direction`, projected to the face as
/// `[min_u, min_v, max_u, max_v]` (`VoxelShape.getFaceShape`).
fn face_boxes(shape: Shape, direction: Direction) -> impl Iterator<Item = [f64; 4]> {
    shape.iter().filter_map(move |b| {
        let (axis_min, axis_max, u0, v0, u1, v1) = match direction.axis() {
            Axis::X => (b[0], b[3], b[1], b[2], b[4], b[5]),
            Axis::Y => (b[1], b[4], b[0], b[2], b[3], b[5]),
            Axis::Z => (b[2], b[5], b[0], b[1], b[3], b[4]),
        };
        let touches = if direction.is_positive() {
            axis_max >= 1.0 - EPS
        } else {
            axis_min <= EPS
        };
        touches.then_some([u0, v0, u1, v1])
    })
}

/// Whether 2D rectangles cover `[x0, x1] × [y0, y1]`.
fn rects_cover(rects: &[[f64; 4]], x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    let mut xs: Vec<f64> = vec![x0, x1];
    let mut ys: Vec<f64> = vec![y0, y1];
    for r in rects {
        if r[0] > x0 && r[0] < x1 {
            xs.push(r[0]);
        }
        if r[2] > x0 && r[2] < x1 {
            xs.push(r[2]);
        }
        if r[1] > y0 && r[1] < y1 {
            ys.push(r[1]);
        }
        if r[3] > y0 && r[3] < y1 {
            ys.push(r[3]);
        }
    }
    xs.sort_by(f64::total_cmp);
    ys.sort_by(f64::total_cmp);
    for xw in xs.windows(2) {
        if xw[1] - xw[0] < EPS {
            continue;
        }
        let cx = (xw[0] + xw[1]) * 0.5;
        for yw in ys.windows(2) {
            if yw[1] - yw[0] < EPS {
                continue;
            }
            let cy = (yw[0] + yw[1]) * 0.5;
            if !rects
                .iter()
                .any(|r| r[0] <= cx && cx <= r[2] && r[1] <= cy && cy <= r[3])
            {
                return false;
            }
        }
    }
    true
}

/// `Block.isFaceFull(shape, direction)`: the face of `shape` towards `direction` covers the whole
/// block face.
#[inline]
pub fn face_full(shape: Shape, direction: Direction) -> bool {
    let rects: Vec<[f64; 4]> = face_boxes(shape, direction).collect();
    !rects.is_empty() && rects_cover(&rects, 0.0, 0.0, 1.0, 1.0)
}

/// Whether the face of `shape` towards `direction` covers the rectangle
/// `[u0, v0, u1, v1]` of that face (`!Shapes.joinIsNotEmpty(rect, face, ONLY_FIRST)`; u/v are the
/// two other axes in x, y, z order).
#[inline]
pub fn face_covers(shape: Shape, direction: Direction, rect: [f64; 4]) -> bool {
    let rects: Vec<[f64; 4]> = face_boxes(shape, direction).collect();
    rects_cover(&rects, rect[0], rect[1], rect[2], rect[3])
}

/// `Block.isShapeFullBlock(shape)`.
pub fn is_shape_full_block(shape: Shape) -> bool {
    // A shape is a full block when all six faces are full and the boxes fill the volume; the
    // generated shapes are merged boxes, so a single unit box is the only full block shape.
    shape.iter().any(|b| {
        b[0] <= EPS
            && b[1] <= EPS
            && b[2] <= EPS
            && b[3] >= 1.0 - EPS
            && b[4] >= 1.0 - EPS
            && b[5] >= 1.0 - EPS
    })
}
