//! Entity movement against blocks: the collision boxes around a box (`BlockCollisions`),
//! `Shapes.collide`, `Entity.collide` with stepping up, and block ray casts (`Level.clip` with
//! `ClipContext.Block.COLLIDER`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::math::{floor, frac};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::property::{BOTTOM, DISTANCE, LEVEL};
use hybrid_data::block::{BlockState, CollisionGrid, Shape, flags, ids};
use hybrid_data::fluid::FluidState;
use hybrid_data::names;

use crate::state::level::fluid_shapes::FluidShapes;

use crate::state::level::border::WorldBorder;

mod far;

/// `Shapes.EPSILON`.
const EPSILON: f64 = 1.0e-7;

/// Read access to the blocks of a world (the level, or a test grid).
pub trait Blocks {
    /// `getBlockState(pos)`.
    fn state(&self, pos: BlockPos) -> BlockState;
    /// [`Blocks::state`] of every position in the box from `min` to `max` (inclusive) into
    /// `out`, which holds exactly that many, in X, then Z, then Y order (Y varies fastest).
    fn states_in(&self, min: BlockPos, max: BlockPos, out: &mut [BlockState]) {
        let mut slots = out.iter_mut();
        for x in min.x..=max.x {
            for z in min.z..=max.z {
                for y in min.y..=max.y {
                    if let Some(slot) = slots.next() {
                        *slot = self.state(BlockPos::new(x, y, z));
                    }
                }
            }
        }
    }
    /// `getWorldBorder`, which entities collide with; `None` without one (tests).
    fn border(&self) -> Option<&WorldBorder> {
        None
    }
    /// The collision boxes of the `moving_piston` or shulker box at `pos` relative to it
    /// (`getCollisionShape` from its block entity, see [`dynamic_boxes`]); none without access
    /// to block entities. Returns the cell grid they collide with when it has more lines than
    /// the boxes (see [`crate::block::piston::collision_grid`]).
    fn moving_piston_boxes(
        &self,
        _pos: BlockPos,
        _out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static CollisionGrid> {
        None
    }
    /// Whether no block of the section at section coordinates (`x`, `y`, `z`) has a special
    /// collision shape (large, dynamic like a moving piston, or neither empty nor a full cube),
    /// so the ring and edge cells of [`block_boxes`] there add nothing. `false` = unknown.
    fn plain_collision(&self, _x: i32, _y: i32, _z: i32) -> bool {
        false
    }
    /// Whether a block of the section at section coordinates (`x`, `y`, `z`) may match `test`:
    /// `false` only if none does, `true` also when unknown.
    fn section_may_contain(
        &self,
        _x: i32,
        _y: i32,
        _z: i32,
        _test: &dyn Fn(BlockState) -> bool,
    ) -> bool {
        true
    }
    /// A key of the blocks' state: [`Blocks::state`] returns the same for every position as
    /// long as the key stays the same, so facts derived from blocks can be kept across reads.
    /// `None` = no such guarantee.
    fn read_epoch(&self) -> Option<(u64, u64)> {
        None
    }
    /// Everything the collision answers depend on besides their inputs: equal stamps give
    /// equal answers, so work done ahead with one stamp holds while it stays the same. `None`
    /// when that cannot be told (work done ahead never holds).
    fn stamp(&self) -> Option<Stamp> {
        None
    }
    /// The server's fluid shapes for clips (`FlowingFluid.shapes`, [`fluid_shape_height`]);
    /// `None` (tests): every clip takes the height at its position.
    fn fluid_shapes(&self) -> Option<&FluidShapes> {
        None
    }
}

/// The height of the shape of `fluid` (not empty) at `pos` as `ClipContext.getFluidShape` asks
/// `FluidState.getShape`: the one the server keeps for the state ([`FluidShapes`]), else the
/// height there (a full block below the same fluid, else its own height).
pub fn fluid_shape_height(blocks: &dyn Blocks, fluid: FluidState, pos: BlockPos) -> f64 {
    let full_here = || {
        let above = blocks
            .state(BlockPos::new(pos.x, pos.y + 1, pos.z))
            .fluid_state();
        !above.is_empty() && above.info().fluid == fluid.info().fluid
    };
    match blocks.fluid_shapes() {
        Some(shapes) => shapes.height(fluid, full_here),
        None if full_here() => 1.0,
        None => f64::from(fluid.info().own_height),
    }
}

/// Whether the collision shape of `state` comes from its block entity: a `moving_piston` or a
/// shulker box (`hasDynamicShape` blocks whose shape [`dynamic_boxes`] gives).
#[inline]
pub fn has_dynamic_boxes(state: BlockState) -> bool {
    // Both have a large collision shape (`hasDynamicShape`): that flag sorts out the rest fast.
    state.has(flags::LARGE_COLLISION_SHAPE)
        && (state.block() == ids::MOVING_PISTON
            || state.block().info().kind == hybrid_data::block::BlockKind::ShulkerBoxBlock)
}

/// The collision boxes relative to `pos` of the block `state` there with a
/// [`has_dynamic_boxes`] shape: a moving piston's from its block entity; a shulker box's lid
/// box (`ShulkerBoxBlock.getShape`), the whole block without its block entity.
pub fn dynamic_boxes(
    blocks: &dyn Blocks,
    state: BlockState,
    pos: BlockPos,
    out: &mut Vec<[f64; 6]>,
) -> Option<&'static CollisionGrid> {
    let start = out.len();
    let grid = blocks.moving_piston_boxes(pos, out);
    if out.len() == start && state.block() != ids::MOVING_PISTON {
        out.push([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    }
    grid
}

/// What the blocks looked like for a collision ([`Blocks::stamp`]): the chunks' change epoch
/// and the world border's edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    epoch: u64,
    border: [u64; 4],
}

impl Stamp {
    /// The stamp of the chunks at `epoch` ([`hybrid_world::chunks::Chunks::change_epoch`])
    /// with `border`.
    pub fn new(epoch: u64, border: Option<&WorldBorder>) -> Stamp {
        let border = border.map_or([0; 4], |b| {
            [b.min_x(), b.min_z(), b.max_x(), b.max_z()].map(f64::to_bits)
        });
        Stamp { epoch, border }
    }
}

/// The world border's part of `Entity.collectColliders`: when the entity of `entity` box is
/// inside and close to the border for a move through `area` (`isInsideCloseToBorder`), the
/// border's collision shape (everything outside the block-aligned border box) as four boxes.
pub fn border_boxes(border: &WorldBorder, entity: &Aabb, area: &Aabb, out: &mut Vec<Collider>) {
    let x = (entity.min_x + entity.max_x) / 2.0;
    let z = (entity.min_z + entity.max_z) / 2.0;
    if !border.is_inside_close_to_border(x, z, area.max_x - area.min_x, area.max_z - area.min_z) {
        return;
    }
    let (min_x, min_z, max_x, max_z) = border.collision_box();
    let inf = f64::INFINITY;
    for b in [
        Aabb::new(-inf, -inf, -inf, min_x, inf, inf),
        Aabb::new(max_x, -inf, -inf, inf, inf, inf),
        Aabb::new(min_x, -inf, -inf, max_x, inf, min_z),
        Aabb::new(min_x, -inf, max_z, max_x, inf, inf),
    ] {
        out.push(Collider::Box(b));
    }
}

/// Appends the collision boxes (world coordinates) of the blocks around `area`, like
/// `BlockCollisions`: the cells the box touches plus a ring around it, where ring cells only
/// count with a large collision shape (fences, walls) and edge cells only for moving pistons.
pub fn block_boxes(blocks: &dyn Blocks, area: &Aabb, out: &mut Vec<Aabb>) {
    block_boxes_for(blocks, area, out, None, SnowCollision::None, None);
}

/// The collision shape of `state` at height `oy` for an entity with its feet at `bottom`
/// that does not descend (`EntityCollisionContext`; `None`: the empty context): scaffolding
/// holds such an entity only on its top (`SHAPE_STABLE`) or, for an unstable bottom piece, on
/// its bottom plate (`ScaffoldingBlock.getCollisionShape`).
pub fn context_shape(state: BlockState, oy: f64, bottom: Option<f64>) -> Shape {
    let Some(bottom) = bottom else {
        return state.collision_shape();
    };
    if state.block() != ids::SCAFFOLDING {
        return state.collision_shape();
    }
    let eps = f64::from(1.0e-5_f32);
    if bottom > oy + 1.0 - eps {
        state.collision_shape()
    } else if state.get(DISTANCE) != Some(0) && state.flag(BOTTOM) && bottom > oy - eps {
        &[[0.0, 0.0, 0.0, 1.0, 0.125, 1.0]]
    } else {
        &[]
    }
}

/// `state.getOffset(pos)` in X and Z of the blocks whose collision shape moves with their
/// random offset (`OffsetType.XZ` with a collision shape: bamboo, pointed dripstone, sulfur
/// spikes; other blocks have no offset or no collision): `(0, 0)` for every other block.
pub fn collision_offset(state: BlockState, x: i32, z: i32) -> (f64, f64) {
    let max = f64::from(state.block().info().max_horizontal_offset);
    if max == 0.0 {
        return (0.0, 0.0);
    }
    let seed = hybrid_base::math::get_seed(x, 0, z);
    let at = |bits: i64| ((f64::from((bits & 15) as f32 / 15.0) - 0.5) * 0.5).clamp(-max, max);
    (at(seed), at(seed >> 8))
}

/// `state.getOffset(pos)` in X and Z when the shape kind `flag` of `state` moves with the
/// random offset (`flags::OUTLINE_OFFSET`, `VISUAL_OFFSET`, …: flowers and bamboo saplings move
/// their outline, tall grass keeps it), `(0, 0)` otherwise.
pub fn shape_offset(state: BlockState, flag: u32, x: i32, z: i32) -> (f64, f64) {
    if state.has(flag) {
        collision_offset(state, x, z)
    } else {
        (0.0, 0.0)
    }
}

/// `shape.move(dx, 0, dz)` of a block-local shape: `shape` itself without an offset, else its
/// boxes moved into `buf`.
pub fn moved_shape<'a>(
    shape: &'a [[f64; 6]],
    (dx, dz): (f64, f64),
    buf: &'a mut Vec<[f64; 6]>,
) -> &'a [[f64; 6]] {
    if dx == 0.0 && dz == 0.0 {
        return shape;
    }
    buf.clear();
    buf.extend(
        shape
            .iter()
            .map(|b| [b[0] + dx, b[1], b[2] + dz, b[3] + dx, b[4], b[5] + dz]),
    );
    buf
}

/// How powder snow collides with an entity (`PowderSnowBlock.getCollisionShape` with the
/// entity's context); its plain collision shape is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SnowCollision {
    /// Entities sink in.
    #[default]
    None,
    /// `fallDistance > 2.5`: the falling shape, 0.9 blocks high.
    Falling,
    /// Falling blocks: the full block.
    Solid,
    /// `canEntityWalkOnPowderSnow` (powder snow walkable mobs, leather boots) with the feet
    /// at this height: a full block below the feet, none above.
    Walker(f64),
}

/// `PowderSnowBlock.FALLING_COLLISION_SHAPE` top: `0.9F`.
const SNOW_FALLING_TOP: f64 = 0.899_999_976_158_142_1;

/// `PowderSnowBlock.FALLING_COLLISION_SHAPE`.
const SNOW_FALLING_SHAPE: Shape = &[[0.0, 0.0, 0.0, 1.0, SNOW_FALLING_TOP, 1.0]];

/// `getLiquidCollisionShape` of the mobs that stand on lava (`Strider`): the lower half of a
/// lava source.
const LAVA_STABLE_TOP: f64 = 0.5;

/// [`block_boxes`] for an entity that stands on lava (`canStandOnFluid`) with its feet at
/// `lava_bottom` (`EntityCollisionContext.entityBottom`): lava sources without lava above
/// collide with their lower half when the feet are above it (`LiquidBlock.getCollisionShape`).
/// Blocks of a collision box read into a buffer on the stack; larger boxes spill to the heap.
const BOX_READ_INLINE: usize = 512;
/// The most block states [`block_boxes_each`] reads at once: larger boxes are read in slabs.
const BOX_READ_SLAB: usize = 1 << 16;
/// The most sections per axis [`block_boxes_each`] asks whether only inner cells need reading.
const PLAIN_CHECK_SECTIONS: i32 = 16;

pub fn block_boxes_for(
    blocks: &dyn Blocks,
    area: &Aabb,
    out: &mut Vec<Aabb>,
    lava_bottom: Option<f64>,
    snow: SnowCollision,
    entity_bottom: Option<f64>,
) {
    block_boxes_each(blocks, area, lava_bottom, snow, entity_bottom, |_, b, _| {
        out.push(b);
    });
}

/// `findSupportingBlock(entity, box)`: of the blocks whose collision boxes (for an entity with
/// its feet at `bottom`, with the lava and powder snow collisions of its context) meet `area`,
/// the one whose centre is nearest to `at`, the greater position on a tie.
pub fn supporting_block_in_context(
    blocks: &dyn Blocks,
    area: &Aabb,
    at: Vec3,
    bottom: f64,
    lava_bottom: Option<f64>,
    snow: SnowCollision,
) -> Option<BlockPos> {
    let mut best: Option<(BlockPos, f64)> = None;
    block_boxes_each(
        blocks,
        area,
        lava_bottom,
        snow,
        Some(bottom),
        |pos, _, _| {
            let (dx, dy, dz) = (
                f64::from(pos.x) + 0.5 - at.x,
                f64::from(pos.y) + 0.5 - at.y,
                f64::from(pos.z) + 0.5 - at.z,
            );
            let d = dx * dx + dy * dy + dz * dz;
            let greater = |b: BlockPos| (pos.y, pos.z, pos.x) > (b.y, b.z, b.x);
            if best.is_none_or(|(b, bd)| d < bd || d == bd && greater(b)) {
                best = Some((pos, d));
            }
        },
    );
    best.map(|(p, _)| p)
}

/// The collision boxes of [`block_boxes_for`], each with the position of its block.
fn block_boxes_each(
    blocks: &dyn Blocks,
    area: &Aabb,
    lava_bottom: Option<f64>,
    snow: SnowCollision,
    entity_bottom: Option<f64>,
    mut each: impl FnMut(BlockPos, Aabb, Option<GridAt>),
) {
    let min_x = floor(area.min_x - EPSILON) - 1;
    let max_x = floor(area.max_x + EPSILON) + 1;
    let min_y = floor(area.min_y - EPSILON) - 1;
    let max_y = floor(area.max_y + EPSILON) + 1;
    let min_z = floor(area.min_z - EPSILON) - 1;
    let max_z = floor(area.max_z + EPSILON) + 1;
    // Ring and edge cells only count with a large collision shape or a moving piston: without
    // such blocks in the sections around, only the inner cells are read (same boxes, same
    // order).
    // Boxes over many sections read the ring as well instead of asking every section.
    let few_sections = (max_x >> 4) - (min_x >> 4) < PLAIN_CHECK_SECTIONS
        && (max_y >> 4) - (min_y >> 4) < PLAIN_CHECK_SECTIONS
        && (max_z >> 4) - (min_z >> 4) < PLAIN_CHECK_SECTIONS;
    let inner = few_sections
        && (min_x >> 4..=max_x >> 4).all(|sx| {
            (min_z >> 4..=max_z >> 4)
                .all(|sz| (min_y >> 4..=max_y >> 4).all(|sy| blocks.plain_collision(sx, sy, sz)))
        });
    let shrink = i32::from(inner);
    let (read_min, read_max) = (
        BlockPos::new(min_x + shrink, min_y + shrink, min_z + shrink),
        BlockPos::new(max_x - shrink, max_y - shrink, max_z - shrink),
    );
    let scan = Scan {
        area,
        lava_bottom,
        snow,
        entity_bottom,
        min: [min_x, min_y, min_z],
        max: [max_x, max_y, max_z],
    };
    // With few sections the volume is small enough for plain arithmetic.
    let volume = few_sections.then(|| {
        [
            read_max.x - read_min.x,
            read_max.y - read_min.y,
            read_max.z - read_min.z,
        ]
        .iter()
        .map(|&d| usize::try_from(d + 1).unwrap_or(0))
        .product::<usize>()
    });
    match volume {
        Some(volume) if volume <= BOX_READ_SLAB => {
            scan_box(blocks, &scan, read_min, read_max, volume, &mut each);
        }
        _ => scan_slabs(blocks, &scan, read_min, read_max, &mut each),
    }
}

/// What [`block_boxes_each`] looks for: the area, the entity's collision context and the
/// bounds of the cells around the area (ring and edge cells count only for some blocks).
struct Scan<'a> {
    area: &'a Aabb,
    lava_bottom: Option<f64>,
    snow: SnowCollision,
    entity_bottom: Option<f64>,
    min: [i32; 3],
    max: [i32; 3],
}

/// [`block_boxes_each`] of a huge box: the cells from `read_min` to `read_max` in slabs of at
/// most [`BOX_READ_SLAB`] blocks, in the same order.
#[cold]
#[inline(never)]
fn scan_slabs(
    blocks: &dyn Blocks,
    scan: &Scan<'_>,
    read_min: BlockPos,
    read_max: BlockPos,
    each: &mut impl FnMut(BlockPos, Aabb, Option<GridAt>),
) {
    let cells = |lo: i32, hi: i32| i64::from(hi) - i64::from(lo) + 1;
    let (lx, ly) = (cells(read_min.x, read_max.x), cells(read_min.y, read_max.y));
    if lx <= 0 || ly <= 0 || cells(read_min.z, read_max.z) <= 0 {
        return;
    }
    let cap = i64::try_from(BOX_READ_SLAB).unwrap_or(i64::MAX);
    // Slabs of whole Y rows of X, whole Z planes or several of them: in `Cursor3D`'s order
    // one after the other (Z, then Y, then X).
    let (step_z, step_y, step_x) = if lx.saturating_mul(ly) <= cap {
        ((cap / (lx * ly)).max(1), ly, lx)
    } else if lx <= cap {
        (1, (cap / lx).max(1), lx)
    } else {
        (1, 1, cap)
    };
    let mut z0 = i64::from(read_min.z);
    while z0 <= i64::from(read_max.z) {
        let z1 = (z0 + step_z - 1).min(i64::from(read_max.z));
        let mut y0 = i64::from(read_min.y);
        while y0 <= i64::from(read_max.y) {
            let y1 = (y0 + step_y - 1).min(i64::from(read_max.y));
            let mut x0 = i64::from(read_min.x);
            while x0 <= i64::from(read_max.x) {
                let x1 = (x0 + step_x - 1).min(i64::from(read_max.x));
                let (Ok(ax), Ok(bx), Ok(ay), Ok(by), Ok(az), Ok(bz)) = (
                    i32::try_from(x0),
                    i32::try_from(x1),
                    i32::try_from(y0),
                    i32::try_from(y1),
                    i32::try_from(z0),
                    i32::try_from(z1),
                ) else {
                    return;
                };
                let volume =
                    usize::try_from((x1 - x0 + 1) * (y1 - y0 + 1) * (z1 - z0 + 1)).unwrap_or(0);
                let (min, max) = (BlockPos::new(ax, ay, az), BlockPos::new(bx, by, bz));
                scan_box(blocks, scan, min, max, volume, each);
                x0 = x1 + 1;
            }
            y0 = y1 + 1;
        }
        z0 = z1 + 1;
    }
}

/// The cells from `read_min` to `read_max` (`volume` of them) of [`block_boxes_each`], read
/// at once.
#[allow(
    clippy::inline_always,
    reason = "the collision hot path: inlined it compiles like one loop in its caller"
)]
#[inline(always)]
fn scan_box(
    blocks: &dyn Blocks,
    scan: &Scan<'_>,
    read_min: BlockPos,
    read_max: BlockPos,
    volume: usize,
    each: &mut impl FnMut(BlockPos, Aabb, Option<GridAt>),
) {
    let Scan {
        area,
        lava_bottom,
        snow,
        entity_bottom,
        min: [min_x, min_y, min_z],
        max: [max_x, max_y, max_z],
    } = *scan;
    // The box's states in one read.
    let mut inline = [BlockState::AIR; BOX_READ_INLINE];
    let mut spilled = Vec::new();
    let states: &mut [BlockState] = if volume <= BOX_READ_INLINE {
        &mut inline[..volume]
    } else {
        spilled.resize(volume, BlockState::AIR);
        &mut spilled
    };
    blocks.states_in(read_min, read_max, states);
    // `states_in` reads in X, Z, Y order; `BlockCollisions` (`Cursor3D`) visits Z, then Y,
    // then X (X fastest). The order matters: `Shapes.collide` stops at a distance below its
    // epsilon before the next shape.
    let len = |lo: i32, hi: i32| usize::try_from(hi - lo + 1).unwrap_or(0);
    let (ny, nz) = (len(read_min.y, read_max.y), len(read_min.z, read_max.z));
    // Index `(x * nz + z) * ny + y`: a row of X steps by `nz * ny`.
    let stride_x = nz * ny;
    for (zi, z) in (read_min.z..=read_max.z).enumerate() {
        for (yi, y) in (read_min.y..=read_max.y).enumerate() {
            let mut at = zi * ny + yi;
            for x in read_min.x..=read_max.x {
                let Some(&state) = states.get(at) else {
                    return;
                };
                at += stride_x;
                let edges = i32::from(x == min_x || x == max_x)
                    + i32::from(y == min_y || y == max_y)
                    + i32::from(z == min_z || z == max_z);
                if edges == 3 {
                    continue;
                }
                let pos = BlockPos::new(x, y, z);
                if state.is_air() {
                    continue;
                }
                if edges == 1 && !state.has(flags::LARGE_COLLISION_SHAPE) {
                    continue;
                }
                if edges == 2 && state.block() != ids::MOVING_PISTON {
                    continue;
                }
                let (ox, oy, oz) = (f64::from(x), f64::from(y), f64::from(z));
                if let Some(bottom) = lava_bottom
                    && state.block() == ids::LAVA
                    && state.get(LEVEL) == Some(0)
                    && bottom > oy + LAVA_STABLE_TOP - f64::from(1.0e-5_f32)
                    && blocks.state(BlockPos::new(x, y + 1, z)).block() != ids::LAVA
                {
                    let shape = Aabb {
                        min_x: ox,
                        min_y: oy,
                        min_z: oz,
                        max_x: ox + 1.0,
                        max_y: oy + LAVA_STABLE_TOP,
                        max_z: oz + 1.0,
                    };
                    if shape.intersects(area) {
                        each(pos, shape, None);
                    }
                    continue;
                }
                if snow != SnowCollision::None && state.block() == ids::POWDER_SNOW {
                    let top = match snow {
                        SnowCollision::Falling => Some(SNOW_FALLING_TOP),
                        SnowCollision::Solid => Some(1.0),
                        // `isAbove(Shapes.block(), pos, false)`.
                        SnowCollision::Walker(bottom)
                            if bottom > oy + 1.0 - f64::from(1.0e-5_f32) =>
                        {
                            Some(1.0)
                        }
                        _ => None,
                    };
                    if let Some(top) = top {
                        let shape = Aabb {
                            min_x: ox,
                            min_y: oy,
                            min_z: oz,
                            max_x: ox + 1.0,
                            max_y: oy + top,
                            max_z: oz + 1.0,
                        };
                        if shape.intersects(area) {
                            each(pos, shape, None);
                        }
                    }
                    continue;
                }
                if has_dynamic_boxes(state) {
                    let mut moving = Vec::new();
                    let grid = dynamic_boxes(blocks, state, pos, &mut moving).map(|grid| GridAt {
                        grid,
                        offset: [0.0; 3],
                        pos: [ox, oy, oz],
                    });
                    for b in moving {
                        let shape = Aabb {
                            min_x: ox + b[0],
                            min_y: oy + b[1],
                            min_z: oz + b[2],
                            max_x: ox + b[3],
                            max_y: oy + b[4],
                            max_z: oz + b[5],
                        };
                        if shape.intersects(area) {
                            each(pos, shape, grid);
                        }
                    }
                    continue;
                }
                let (dx, dz) = collision_offset(state, x, z);
                let shape = context_shape(state, oy, entity_bottom);
                let grid = if std::ptr::eq(shape, state.collision_shape()) {
                    state.collision_grid().map(|grid| GridAt {
                        grid,
                        offset: [dx, 0.0, dz],
                        pos: [ox, oy, oz],
                    })
                } else {
                    None
                };
                for b in shape {
                    let shape = Aabb {
                        min_x: ox + (b[0] + dx),
                        min_y: oy + b[1],
                        min_z: oz + (b[2] + dz),
                        max_x: ox + (b[3] + dx),
                        max_y: oy + b[4],
                        max_z: oz + (b[5] + dz),
                    };
                    if shape.intersects(area) {
                        each(pos, shape, grid);
                    }
                }
            }
        }
    }
}

fn axis_min(b: &Aabb, axis: usize) -> f64 {
    match axis {
        0 => b.min_x,
        1 => b.min_y,
        _ => b.min_z,
    }
}

fn axis_max(b: &Aabb, axis: usize) -> f64 {
    match axis {
        0 => b.max_x,
        1 => b.max_y,
        _ => b.max_z,
    }
}

pub use crate::state::motion::{Collider, GridAt};

impl GridAt {
    /// `get(axis, i)` of the moved shape (`OffsetDoubleList` of `OffsetDoubleList`).
    #[inline]
    fn coord(&self, axis: usize, i: usize) -> f64 {
        (self.grid.coords(axis)[i] + self.offset[axis]) + self.pos[axis]
    }

    /// `findIndex(axis, coord)`: the last cell boundary at or below `v`, -1 below all.
    #[inline]
    fn find_index(&self, axis: usize, v: f64) -> isize {
        let coords = self.grid.coords(axis);
        let (off, pos) = (self.offset[axis], self.pos[axis]);
        // `Mth.binarySearch` for the first boundary above `v`.
        let first_above = coords.partition_point(|&c| (c + off) + pos <= v) as isize;
        first_above - 1
    }

    #[inline]
    fn cells(&self, axis: usize) -> usize {
        self.grid.coords(axis).len() - 1
    }

    /// `VoxelShape.collideX` of the moved shape.
    fn collide(&self, aabb: &Aabb, axis: usize, delta: f64) -> f64 {
        let (b_axis, c_axis) = ((axis + 1) % 3, (axis + 2) % 3);
        let range = |a: usize| {
            let lo = self.find_index(a, axis_min(aabb, a) + EPSILON).max(0);
            let hi =
                (self.find_index(a, axis_max(aabb, a) - EPSILON) + 1).min(self.cells(a) as isize);
            (lo as usize, hi.max(lo) as usize)
        };
        let (bs, cs) = (range(b_axis), range(c_axis));
        let slab_full = |a: usize| {
            (bs.0..bs.1).any(|b| {
                (cs.0..cs.1).any(|c| {
                    let mut i = [0; 3];
                    i[axis] = a;
                    i[b_axis] = b;
                    i[c_axis] = c;
                    self.grid.is_full(i[0], i[1], i[2])
                })
            })
        };
        let size = self.cells(axis);
        if delta > 0.0 {
            let top = axis_max(aabb, axis);
            let from = (self.find_index(axis, top - EPSILON) + 1).max(0) as usize;
            if let Some(a) = (from..size).find(|&a| slab_full(a)) {
                let d = self.coord(axis, a) - top;
                return if d >= -EPSILON { delta.min(d) } else { delta };
            }
        } else if delta < 0.0 {
            let bottom = axis_min(aabb, axis);
            let below = self
                .find_index(axis, bottom + EPSILON)
                .clamp(0, size as isize) as usize;
            if let Some(a) = (0..below).rev().find(|&a| slab_full(a)) {
                let d = self.coord(axis, a + 1) - bottom;
                return if d <= EPSILON { delta.max(d) } else { delta };
            }
        }
        delta
    }
}

impl From<Aabb> for Collider {
    #[inline]
    fn from(b: Aabb) -> Collider {
        Collider::Box(b)
    }
}

impl Collider {
    /// `VoxelShape.collide(axis, aabb, delta)`.
    #[inline]
    pub fn collide(&self, aabb: &Aabb, axis: usize, delta: f64) -> f64 {
        match self {
            Collider::Box(b) => box_collide(b, aabb, axis, delta),
            Collider::Grid(g) => g.collide(aabb, axis, delta),
        }
    }

    /// `getCoords(Y)` of the shape, each passed to `f` in ascending order until it returns
    /// `false`.
    fn y_coords(&self, mut f: impl FnMut(f64) -> bool) {
        match self {
            Collider::Box(b) => {
                let _ = f(b.min_y) && f(b.max_y);
            }
            Collider::Grid(g) => {
                for i in 0..=g.cells(1) {
                    if !f(g.coord(1, i)) {
                        return;
                    }
                }
            }
        }
    }
}

/// `VoxelShape.collideX` of a single cell box `b`.
#[inline]
fn box_collide(b: &Aabb, aabb: &Aabb, axis: usize, delta: f64) -> f64 {
    // The cell overlaps the box across the other axes (`findIndex` with the epsilon).
    let overlaps = (0..3).filter(|&a| a != axis).all(|a| {
        axis_min(aabb, a) + EPSILON < axis_max(b, a)
            && axis_max(aabb, a) - EPSILON >= axis_min(b, a)
    });
    if !overlaps {
        return delta;
    }
    if delta > 0.0 {
        let top = axis_max(aabb, axis);
        let lo = axis_min(b, axis);
        if top - EPSILON < lo {
            return delta.min(lo - top);
        }
    } else if delta < 0.0 {
        let bottom = axis_min(aabb, axis);
        let hi = axis_max(b, axis);
        if bottom + EPSILON >= hi {
            let d = hi - bottom;
            if d <= EPSILON {
                return delta.max(d);
            }
        }
    }
    delta
}

/// `Shapes.collide(axis, aabb, shapes, distance)`: how far `aabb` moves along `axis` (0 = X,
/// 1 = Y, 2 = Z) before it touches one of `shapes`.
pub fn collide_axis(shapes: &[Collider], aabb: &Aabb, axis: usize, delta: f64) -> f64 {
    let mut delta = delta;
    for shape in shapes {
        if delta.abs() < EPSILON {
            return 0.0;
        }
        delta = shape.collide(aabb, axis, delta);
    }
    delta
}

/// The colliders of the blocks around `area` ([`block_boxes_for`] with one [`Collider`] per
/// block shape, `BlockCollisions`).
pub fn colliders_for(
    blocks: &dyn Blocks,
    area: &Aabb,
    out: &mut Vec<Collider>,
    lava_bottom: Option<f64>,
    snow: SnowCollision,
    entity_bottom: Option<f64>,
) {
    let mut last: Option<BlockPos> = None;
    block_boxes_each(
        blocks,
        area,
        lava_bottom,
        snow,
        entity_bottom,
        |pos, b, grid| {
            match grid {
                // The whole shape once when one of its boxes meets the area.
                Some(g) => {
                    if last != Some(pos) {
                        last = Some(pos);
                        out.push(Collider::Grid(g));
                    }
                }
                None => out.push(Collider::Box(b)),
            }
        },
    );
}

/// [`colliders_for`] in the empty collision context.
pub fn colliders(blocks: &dyn Blocks, area: &Aabb, out: &mut Vec<Collider>) {
    colliders_for(blocks, area, out, None, SnowCollision::None, None);
}

fn offset_axis(aabb: Aabb, axis: usize, d: f64) -> Aabb {
    match axis {
        0 => aabb.offset(d, 0.0, 0.0),
        1 => aabb.offset(0.0, d, 0.0),
        _ => aabb.offset(0.0, 0.0, d),
    }
}

/// `Entity.collideWithShapes`: Y first, then the larger of X and Z (`Direction.axisStepOrder`).
pub fn collide_with_shapes(movement: Vec3, aabb: Aabb, boxes: &[Collider]) -> Vec3 {
    if boxes.is_empty() {
        return movement;
    }
    let order = if movement.x.abs() < movement.z.abs() {
        [1, 2, 0]
    } else {
        [1, 0, 2]
    };
    let wanted = [movement.x, movement.y, movement.z];
    let mut out = [0.0; 3];
    let mut moved = aabb;
    for axis in order {
        let d = wanted[axis];
        if d != 0.0 {
            let c = collide_axis(boxes, &moved, axis, d);
            out[axis] = c;
            moved = offset_axis(moved, axis, c);
        }
    }
    Vec3::new(out[0], out[1], out[2])
}

/// `Entity.collide`: the movement left after the blocks in the way, stepping up to
/// `max_up_step` blocks when that gets further horizontally. `scratch` is reused between
/// calls.
pub fn collide(
    blocks: &dyn Blocks,
    aabb: Aabb,
    movement: Vec3,
    max_up_step: f32,
    on_ground: bool,
    scratch: &mut Vec<Collider>,
) -> Vec3 {
    collide_for(
        blocks,
        aabb,
        movement,
        max_up_step,
        on_ground,
        scratch,
        false,
    )
}

/// [`collide`] for an entity that stands on lava when `on_lava` (`Strider.canStandOnFluid`):
/// its feet are the bottom of `aabb`.
pub fn collide_for(
    blocks: &dyn Blocks,
    aabb: Aabb,
    movement: Vec3,
    max_up_step: f32,
    on_ground: bool,
    scratch: &mut Vec<Collider>,
    on_lava: bool,
) -> Vec3 {
    collide_in_context(
        blocks,
        aabb,
        movement,
        max_up_step,
        on_ground,
        scratch,
        on_lava,
        SnowCollision::None,
        false,
    )
}

/// [`collide_for`] with the entity's powder snow collision.
#[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
pub fn collide_in_context(
    blocks: &dyn Blocks,
    aabb: Aabb,
    movement: Vec3,
    max_up_step: f32,
    on_ground: bool,
    scratch: &mut Vec<Collider>,
    on_lava: bool,
    snow: SnowCollision,
    entity: bool,
) -> Vec3 {
    collide_with_entities(
        blocks,
        aabb,
        movement,
        max_up_step,
        on_ground,
        scratch,
        on_lava,
        snow,
        entity,
        &[],
    )
}

/// [`collide_in_context`] with the boxes of the entities the mover collides with
/// (`getEntityCollisions`), in the movement and in the step up.
/// A move of more than 32 blocks at once does not step up ([`far`]).
#[allow(
    clippy::too_many_arguments,
    reason = "the Vanilla method's inputs, passed as plain values"
)]
pub fn collide_with_entities(
    blocks: &dyn Blocks,
    aabb: Aabb,
    movement: Vec3,
    max_up_step: f32,
    on_ground: bool,
    scratch: &mut Vec<Collider>,
    on_lava: bool,
    snow: SnowCollision,
    entity: bool,
    solid: &[Aabb],
) -> Vec3 {
    let lava_bottom = on_lava.then_some(aabb.min_y);
    let entity_bottom = entity.then_some(aabb.min_y);
    let length = movement.length_sqr();
    if length > far::WHOLE_BOX_SQR {
        let context = far::Context {
            lava_bottom,
            snow,
            entity_bottom,
        };
        return far::collide(blocks, aabb, movement, &context, solid, scratch);
    }
    let step = if length == 0.0 {
        movement
    } else {
        scratch.clear();
        scratch.extend(solid.iter().map(|&b| Collider::from(b)));
        let area = aabb.expand_towards(movement.x, movement.y, movement.z);
        // `collectColliders`: the entities, the world border, then the blocks.
        if let Some(border) = blocks.border() {
            border_boxes(border, &aabb, &area, scratch);
        }
        colliders_for(blocks, &area, scratch, lava_bottom, snow, entity_bottom);
        collide_with_shapes(movement, aabb, scratch)
    };
    let x_collision = movement.x != step.x;
    let y_collision = movement.y != step.y;
    let z_collision = movement.z != step.z;
    let grounded_after = y_collision && movement.y < 0.0;
    if max_up_step > 0.0 && (grounded_after || on_ground) && (x_collision || z_collision) {
        let grounded = if grounded_after {
            aabb.offset(0.0, step.y, 0.0)
        } else {
            aabb
        };
        let mut area = grounded.expand_towards(movement.x, f64::from(max_up_step), movement.z);
        if !grounded_after {
            area = area.expand_towards(0.0, -1.0e-5, 0.0);
        }
        scratch.clear();
        scratch.extend(solid.iter().map(|&b| Collider::from(b)));
        if let Some(border) = blocks.border() {
            border_boxes(border, &aabb, &area, scratch);
        }
        colliders_for(blocks, &area, scratch, lava_bottom, snow, entity_bottom);
        // `(float)movementStep.y`.
        let skip = step.y as f32;
        let mut candidates: Vec<f32> = Vec::with_capacity(4);
        for b in scratch.iter() {
            b.y_coords(|coord| {
                let relative = (coord - grounded.min_y) as f32;
                if relative < 0.0 || relative == skip {
                    return true;
                }
                if relative > max_up_step {
                    return false;
                }
                if !candidates.contains(&relative) {
                    candidates.push(relative);
                }
                true
            });
        }
        candidates.sort_by(f32::total_cmp);
        for height in candidates {
            let try_step = collide_with_shapes(
                Vec3::new(movement.x, f64::from(height), movement.z),
                grounded,
                scratch,
            );
            let horizontal = |v: Vec3| v.x * v.x + v.z * v.z;
            if horizontal(try_step) > horizontal(step) {
                let to_ground = aabb.min_y - grounded.min_y;
                return Vec3::new(try_step.x, try_step.y - to_ground, try_step.z);
            }
        }
    }
    step
}

/// `ServerGamePacketListenerImpl.isEntityCollidingWithAnythingNew` against blocks: whether
/// the box `new` (deflated by `1.0E-5F`) collides with a block whose collision shape does not
/// already collide with `old` (deflated the same way), i.e. the move enters a block. The
/// placement flag of `CollisionContext.withPosition` makes both scaffolding and powder
/// snow empty here, even when the movement itself landed on them.
pub fn collides_with_anything_new(blocks: &dyn Blocks, old: &Aabb, new: &Aabb) -> bool {
    let d = f64::from(1.0e-5_f32);
    let (old, new) = (old.inflate(-d, -d, -d), new.inflate(-d, -d, -d));
    let min_x = floor(new.min_x - EPSILON) - 1;
    let max_x = floor(new.max_x + EPSILON) + 1;
    let min_y = floor(new.min_y - EPSILON) - 1;
    let max_y = floor(new.max_y + EPSILON) + 1;
    let min_z = floor(new.min_z - EPSILON) - 1;
    let max_z = floor(new.max_z + EPSILON) + 1;
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            for y in min_y..=max_y {
                let edges = i32::from(x == min_x || x == max_x)
                    + i32::from(y == min_y || y == max_y)
                    + i32::from(z == min_z || z == max_z);
                if edges == 3 {
                    continue;
                }
                let state = blocks.state(BlockPos::new(x, y, z));
                if state.is_air()
                    || (edges == 1 && !state.has(flags::LARGE_COLLISION_SHAPE))
                    || (edges == 2 && state.block() != ids::MOVING_PISTON)
                {
                    continue;
                }
                // Bamboo and the like collide where their random offset moves them.
                let (dx, dz) = collision_offset(state, x, z);
                let (ox, oy, oz) = (f64::from(x), f64::from(y), f64::from(z));
                if matches!(state.block(), ids::SCAFFOLDING | ids::POWDER_SNOW) {
                    continue;
                }
                let shape = state.collision_shape();
                let boxes = shape.iter().map(|b| Aabb {
                    min_x: ox + (b[0] + dx),
                    min_y: oy + b[1],
                    min_z: oz + (b[2] + dz),
                    max_x: ox + (b[3] + dx),
                    max_y: oy + b[4],
                    max_z: oz + (b[5] + dz),
                });
                // The whole block shape counts: new when it touches `new` but not `old`.
                let mut hits_new = false;
                let mut hits_old = false;
                for b in boxes {
                    hits_new |= b.intersects(&new);
                    hits_old |= b.intersects(&old);
                }
                if hits_new && !hits_old {
                    return true;
                }
            }
        }
    }
    false
}

/// `noCollision(entity, box)` against blocks only, in the empty collision context.
pub fn no_collision(blocks: &dyn Blocks, aabb: &Aabb, scratch: &mut Vec<Aabb>) -> bool {
    scratch.clear();
    block_boxes(blocks, aabb, scratch);
    no_box_overlaps(aabb, scratch)
}

/// [`no_collision`] in the collision context of an entity with its feet at `bottom`
/// (`CollisionContext.of(entity)`, [`context_shape`]): scaffolding the entity is not above
/// does not collide.
pub fn no_collision_in_context(
    blocks: &dyn Blocks,
    aabb: &Aabb,
    bottom: f64,
    snow: SnowCollision,
    scratch: &mut Vec<Aabb>,
) -> bool {
    scratch.clear();
    block_boxes_for(blocks, aabb, scratch, None, snow, Some(bottom));
    no_box_overlaps(aabb, scratch)
}

fn no_box_overlaps(aabb: &Aabb, scratch: &[Aabb]) -> bool {
    // `BlockCollisions` tests a full block (`Shapes.block()`) with the exact `AABB.intersects`
    // and any other shape with `joinIsNotEmpty`, which ignores less than its epsilon.
    let full = |min: f64, max: f64| max - min == 1.0 && min.floor() == min;
    !scratch.iter().any(|b| {
        let inside = b.max_x - EPSILON > aabb.min_x
            && b.min_x + EPSILON < aabb.max_x
            && b.max_y - EPSILON > aabb.min_y
            && b.min_y + EPSILON < aabb.max_y
            && b.max_z - EPSILON > aabb.min_z
            && b.min_z + EPSILON < aabb.max_z;
        inside
            || (b.intersects(aabb)
                && full(b.min_x, b.max_x)
                && full(b.min_y, b.max_y)
                && full(b.min_z, b.max_z))
    })
}

/// `containsAnyLiquid(box)`: `findBlocksIn(box)`, the blocks from the minimum to the maximum
/// corner, both included (a box ending exactly on a block face reaches into that block).
pub fn contains_any_liquid(blocks: &dyn Blocks, aabb: &Aabb) -> bool {
    let (x0, y0, z0) = (floor(aabb.min_x), floor(aabb.min_y), floor(aabb.min_z));
    let (x1, y1, z1) = (floor(aabb.max_x), floor(aabb.max_y), floor(aabb.max_z));
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if !blocks
                    .state(BlockPos::new(x, y, z))
                    .fluid_state()
                    .is_empty()
                {
                    return true;
                }
            }
        }
    }
    false
}

/// `VoxelShape.clip(from, to, pos)` of a shape made of `boxes` (block-local): the fraction of
/// the segment where it hits the shape. A segment that starts inside (its point at 0.001)
/// hits at once; otherwise it must enter a box through a face (`AABB.clip`), so a segment
/// leaving a surface it starts on does not hit.
fn shape_clip(from: Vec3, to: Vec3, pos: BlockPos, boxes: &[[f64; 6]]) -> Option<f64> {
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
        return Some(0.001);
    }
    // `AABB.clip` → `getDirection` → `clipPoint` for each box.
    let mut scale = 1.0;
    let mut hit = false;
    for b in boxes {
        for a in 0..3 {
            let face = if d[a] > 1.0e-7 {
                b[a] + o[a]
            } else if d[a] < -1.0e-7 {
                b[a + 3] + o[a]
            } else {
                continue;
            };
            let s = (face - f[a]) / d[a];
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
                hit = true;
            }
        }
    }
    hit.then_some(scale)
}

/// `Level.clip` with `ClipContext.Block.COLLIDER` and `Fluid.NONE`: the first block whose
/// collision shape the segment hits (`BlockGetter.traverseBlocks`), with the hit point.
pub fn clip(blocks: &dyn Blocks, from: Vec3, to: Vec3) -> Option<(BlockPos, Vec3)> {
    clip_with(blocks, from, to, Fluids::None, Shapes::Collider)
}

/// [`clip`] for an entity with its feet at `bottom` (`ClipContext` with the entity, as
/// `LivingEntity.hasLineOfSight`): collision shapes from its `EntityCollisionContext`, so the
/// bottom plate of an unstable scaffolding stops it ([`context_shape`]).
pub fn clip_as(blocks: &dyn Blocks, from: Vec3, to: Vec3, bottom: f64) -> Option<(BlockPos, Vec3)> {
    clip_with(
        blocks,
        from,
        to,
        Fluids::None,
        Shapes::Entity(bottom, false),
    )
}

/// [`clip_as`] for a projectile at `from` (`getHitResultOnMoveVector`, the clip context holds
/// the projectile): with `falling` (`fallDistance > 2.5`) powder snow stops it at the top of
/// its falling shape (`PowderSnowBlock.getCollisionShape`).
pub fn clip_projectile(
    blocks: &dyn Blocks,
    from: Vec3,
    to: Vec3,
    falling: bool,
) -> Option<(BlockPos, Vec3)> {
    clip_with(
        blocks,
        from,
        to,
        Fluids::None,
        Shapes::Entity(from.y, falling),
    )
}

/// `Level.clip` with `ClipContext.Block.VISUAL` and `Fluid.NONE`: glass, iron bars, powder
/// snow and the like do not stop it.
pub fn clip_visual(blocks: &dyn Blocks, from: Vec3, to: Vec3) -> Option<(BlockPos, Vec3)> {
    clip_with(blocks, from, to, Fluids::None, Shapes::Visual)
}

/// `Level.clip` with `ClipContext.Block.COLLIDER` and `Fluid.SOURCE_ONLY`: also stops at the
/// surfaces of source fluids.
pub fn clip_source_fluids(blocks: &dyn Blocks, from: Vec3, to: Vec3) -> Option<(BlockPos, Vec3)> {
    clip_with(blocks, from, to, Fluids::Source, Shapes::Collider)
}

/// `onInsideBlock` (26.4): the centre's way passes through a `#fall_damage_resetting` block.
pub fn passes_fall_resetting(blocks: &dyn Blocks, from: Vec3, to: Vec3) -> bool {
    clip_with(blocks, from, to, Fluids::None, Shapes::FallResetting).is_some()
}

/// `Shapes.block()`.
const FULL_BLOCK: &[[f64; 6]] = &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];

/// `ClipContext.Fluid`.
#[derive(Clone, Copy, PartialEq)]
enum Fluids {
    None,
    Source,
    Any,
    #[allow(dead_code, reason = "Vanilla's `Fluid.WATER`; no clip asks for it yet")]
    Water,
}

/// `Level.clip` with `ClipContext.Block.COLLIDER` and `Fluid.ANY`: also stops at fluid
/// surfaces (a fluid's shape is its height in the block).
pub fn clip_fluids(blocks: &dyn Blocks, from: Vec3, to: Vec3) -> Option<(BlockPos, Vec3)> {
    clip_with(blocks, from, to, Fluids::Any, Shapes::Collider)
}

/// `Level.clip` with `ClipContext.Block.OUTLINE` and `Fluid.ANY` (`BoatItem.use`).
pub fn clip_outline_fluids(blocks: &dyn Blocks, from: Vec3, to: Vec3) -> Option<(BlockPos, Vec3)> {
    clip_with(blocks, from, to, Fluids::Any, Shapes::Outline)
}

/// `ClipContext.Block`.
#[derive(Clone, Copy, PartialEq)]
enum Shapes {
    Collider,
    /// The collision shapes for an entity with its feet at this height, falling fast enough
    /// for powder snow to hold it.
    Entity(f64, bool),
    Visual,
    Outline,
    /// A full block for `#fall_damage_resetting`, else nothing.
    FallResetting,
}

fn clip_with(
    blocks: &dyn Blocks,
    from: Vec3,
    to: Vec3,
    fluids: Fluids,
    shapes: Shapes,
) -> Option<(BlockPos, Vec3)> {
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
    let mut bx = floor(from_x);
    let mut by = floor(from_y);
    let mut bz = floor(from_z);
    let mut moved = Vec::new();
    let mut hit = |pos: BlockPos| -> Option<(BlockPos, Vec3)> {
        let state = blocks.state(pos);
        // The random offset moves the visual and collision shapes of bamboo and the
        // speleothems, and the outline of flowers too (`getShape(...).move(getOffset(pos))`).
        let (shape, offset) = match shapes {
            Shapes::Visual => (
                state.visual_shape(),
                shape_offset(state, flags::VISUAL_OFFSET, pos.x, pos.z),
            ),
            Shapes::Outline => (
                state.outline_shape(),
                shape_offset(state, flags::OUTLINE_OFFSET, pos.x, pos.z),
            ),
            Shapes::Collider => (
                state.collision_shape(),
                collision_offset(state, pos.x, pos.z),
            ),
            Shapes::Entity(_, true) if state.block() == ids::POWDER_SNOW => {
                (SNOW_FALLING_SHAPE, (0.0, 0.0))
            }
            Shapes::Entity(bottom, _) => (
                context_shape(state, f64::from(pos.y), Some(bottom)),
                collision_offset(state, pos.x, pos.z),
            ),
            Shapes::FallResetting => {
                let shape: Shape = if crate::block_types::block_tags()
                    .fall_damage_resetting
                    .contains(state)
                {
                    FULL_BLOCK
                } else {
                    &[]
                };
                (shape, (0.0, 0.0))
            }
        };
        let block = shape_clip(from, to, pos, moved_shape(shape, offset, &mut moved));
        let fluid = state.fluid_state();
        let takes = match fluids {
            Fluids::None => false,
            Fluids::Any => !fluid.is_empty(),
            Fluids::Source => !fluid.is_empty() && fluid.info().source,
            Fluids::Water => is_water(state),
        };
        let liquid = if takes {
            let height = fluid_shape_height(blocks, fluid, pos);
            shape_clip(from, to, pos, &[[0.0, 0.0, 0.0, 1.0, height, 1.0]])
        } else {
            None
        };
        // The nearer of the two, the block's on a tie.
        let best = match (block, liquid) {
            (Some(b), Some(l)) => Some(b.min(l)),
            (b, l) => b.or(l),
        };
        best.map(|t| {
            (
                pos,
                Vec3::new(
                    from.x + (to.x - from.x) * t,
                    from.y + (to.y - from.y) * t,
                    from.z + (to.z - from.z) * t,
                ),
            )
        })
    };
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
    let mut tx = start(sx, tdx, from_x);
    let mut ty = start(sy, tdy, from_y);
    let mut tz = start(sz, tdz, from_z);
    while tx <= 1.0 || ty <= 1.0 || tz <= 1.0 {
        if tx < ty {
            if tx < tz {
                bx += sx;
                tx += tdx;
            } else {
                bz += sz;
                tz += tdz;
            }
        } else if ty < tz {
            by += sy;
            ty += tdy;
        } else {
            bz += sz;
            tz += tdz;
        }
        if let Some(h) = hit(BlockPos::new(bx, by, bz)) {
            return Some(h);
        }
    }
    None
}

#[cfg(test)]
mod tests;

fn fluid_id(name: &str) -> u16 {
    hybrid_data::registry::FLUID.id(name).unwrap_or(u16::MAX)
}

/// Whether a block holds water (`FluidTags.WATER`).
pub fn is_water(state: BlockState) -> bool {
    static ID: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    let f = state.fluid_state();
    !f.is_empty() && f.info().fluid == *ID.get_or_init(|| fluid_id(names::fluid::WATER))
}

/// Whether a block holds a water source (`isSourceOfType(FluidTags.WATER)`).
#[inline]
pub fn is_water_source(state: BlockState) -> bool {
    state.fluid_state().info().source && is_water(state)
}

/// Whether a block holds lava (`FluidTags.LAVA`).
pub fn is_lava(state: BlockState) -> bool {
    static ID: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    let f = state.fluid_state();
    !f.is_empty() && f.info().fluid == *ID.get_or_init(|| fluid_id(names::fluid::LAVA))
}

/// `Mth.DEG_TO_RAD` (`(float) (Math.PI / 180.0)`): Vanilla turns float degrees into radians
/// with a float multiplication before `Mth.sin`/`Mth.cos`.
pub const DEG_TO_RAD: f32 = 0.017_453_292;
