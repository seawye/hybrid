//! The CPU interpreter of a [`Program`] (the reference backend) and its [`SamplerContext`].
//!
//! [`Program::sample_volume`] runs one instruction over a whole [`DensityVolume`] per call
//! (Vanilla 26.3's `sampleVolume` of each sampler), [`Program::sample_value`] runs it for one
//! block (`sampleValue`). Both follow the Vanilla samplers line by line, including the places
//! where the two paths compute differently (interpolation, short-circuits, cache cells).

use hybrid_base::jcast;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_base::hash::FxHashMap;
use hybrid_base::math::{floor_div, floor_mod};
use hybrid_base::pos::BlockPos;

use super::function::{Axis, DistanceMetric, leaky_relu, squeeze};
use super::program::{ContextField, GradientTiling, Op, OpIndex, Program};
use super::spline::SplineProgram;

use crate::mth::{
    clamp_f, cube_f, floor_f, length3_f, lerp_f, max_f, min_f, signum_f, sqrt_f, square_f,
    upscale_alpha, upscale_linear,
};
use crate::noise::Noise;
use crate::volume::DensityVolume;
use wide::f32x4;

mod cells;
mod upscale;
mod volume;
use cells::InterpolationCell;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use volume::*;

/// One cache cell (`SamplerContext.CacheCell`).
#[derive(Debug)]
struct CacheCell {
    /// The volume `buffer` holds, if any.
    volume: Option<DensityVolume>,
    buffer: Vec<f32>,
    /// With `partial`: the points of `volume` that `buffer` holds (only for
    /// `Program::partial_cells`); else it holds all of them.
    computed: Vec<bool>,
    partial: bool,
    value_key: i64,
    value: f32,
}

impl Default for CacheCell {
    fn default() -> Self {
        Self {
            volume: None,
            buffer: Vec::new(),
            computed: Vec::new(),
            partial: false,
            value_key: 0,
            value: f32::NAN,
        }
    }
}

impl CacheCell {
    fn reset(&mut self) {
        self.volume = None;
        self.partial = false;
        self.value_key = 0;
        self.value = f32::NAN;
    }
}

/// A pooled scratch buffer: the first `len` values of `buf`. Pooled buffers keep their full
/// length, so handing one out again never clears it.
#[derive(Debug, Default)]
struct Scratch {
    buf: Vec<f32>,
    len: usize,
}

impl std::ops::Deref for Scratch {
    type Target = [f32];

    #[inline]
    fn deref(&self) -> &[f32] {
        &self.buf[..self.len]
    }
}

impl std::ops::DerefMut for Scratch {
    #[inline]
    fn deref_mut(&mut self) -> &mut [f32] {
        &mut self.buf[..self.len]
    }
}

/// `SamplerContext`: per-task cache cells and scratch buffers.
///
/// A context with caches enabled is created per chunk (Vanilla's `NoiseChunk`); cached values
/// depend on what was sampled before, exactly as in Vanilla, so the same calls must happen in
/// the same order. Buffers are pooled, so sampling does not allocate once the pool is warm.
#[derive(Debug, Default)]
pub struct SamplerContext {
    caching: bool,
    cells: Vec<CacheCell>,
    /// Free scratch buffers (`DensityBufferPool`).
    pool: Vec<Vec<f32>>,
    /// Buffers in use by spline and interval-select instructions, as a stack.
    slots: Vec<Scratch>,
    /// Free point masks of the branches ([`Self::acquire_mask`]).
    masks: Vec<Vec<bool>>,
    /// The branch masks being sampled, innermost last ([`Self::enter_mask`]).
    mask_scopes: Vec<cells::MaskScope>,
    /// Per-point spline coordinate values, as a stack.
    scratch: Vec<f32>,
    /// The bound `beardifier` field, if any.
    beardifier: Option<Arc<dyn ContextSampler>>,
    /// The bound blender (`Blender.CONTEXT_KEY` with its alpha and offset samplers), if any.
    blender: Option<Arc<dyn BlendSampler>>,
    /// The interpolation corners kept between chunks, if any ([`Self::share_corners`]).
    corners: Option<Arc<CornerCache>>,
}

/// Corner values of interpolations kept between the chunks a generator builds (#291).
///
/// A chunk's interpolation cells end on its borders, so the corners on a border are the same
/// for the chunks on both sides. The cache keeps those corner columns of the expensive
/// position-only interpolation inputs (as many noise reads as [`SHARED_CORNER_NOISES`] or more),
/// and a chunk samples only the corners none of its neighbours sampled. The values are the
/// ones the chunk would sample itself (they depend on the position alone), and not sampling
/// the input cannot change a value any other function reads: the cache cells it would have
/// filled hold position-only values too, keyed by their volume or position, so a later reader
/// that finds them empty samples the same values. Which chunk samples a corner first does not
/// matter, so threads and order change nothing.
#[derive(Debug)]
pub struct CornerCache {
    columns: Mutex<CornerColumns>,
    /// The most columns kept; the oldest go first.
    capacity: usize,
}

/// The most corner columns a [`CornerCache`] keeps by default (about 1 MiB for the overworld):
/// the borders of a few hundred chunks at the edge of what is being generated.
pub const CORNER_CACHE_COLUMNS: usize = 4096;

/// The fewest noise reads (counting shared ones per reader) of an interpolation input whose
/// corners a [`CornerCache`] keeps: below that, keeping them costs about what it saves.
pub const SHARED_CORNER_NOISES: u16 = 8;

#[derive(Debug, Default)]
struct CornerColumns {
    /// The program `slot_of` was made for.
    program: u64,
    /// Per instruction: the number (from 1) of its kept corners if it is a shared input.
    slot_of: Vec<u32>,
    /// By `(slot, block x, block z, cell height)`.
    columns: FxHashMap<ColumnKey, CornerColumn>,
    /// The keys in the order they came.
    order: VecDeque<ColumnKey>,
}

/// `(slot, block x, block z, cell height)` of a [`CornerColumn`].
type ColumnKey = (u32, i32, i32, i32);

/// The corners of one column: rows from `min_y` up, by the cell height.
#[derive(Debug)]
struct CornerColumn {
    min_y: i32,
    values: Vec<f32>,
    known: Vec<bool>,
}

impl Default for CornerCache {
    fn default() -> Self {
        Self::new(CORNER_CACHE_COLUMNS)
    }
}

impl CornerCache {
    /// A cache of at most `capacity` columns.
    pub fn new(capacity: usize) -> Self {
        Self {
            columns: Mutex::default(),
            capacity,
        }
    }

    /// Forgets every column (they are sampled again when needed) and frees the memory.
    pub fn clear(&self) {
        let mut columns = self.lock();
        columns.columns = FxHashMap::default();
        columns.order = VecDeque::new();
    }

    /// The columns kept.
    pub fn len(&self) -> usize {
        self.lock().columns.len()
    }

    /// Whether no column is kept.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CornerColumns> {
        self.columns.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The slot of the corners of `cells` of the interpolation `cell` of `program`, if they
    /// are kept: a shared input and a lattice stepped by the cell size.
    fn slot(
        &self,
        program: &Program,
        cell: &InterpolationCell,
        cells: &DensityVolume,
    ) -> Option<u32> {
        if (cells.step_x, cells.step_y, cells.step_z) != (cell.size_xz, cell.size_y, cell.size_xz) {
            return None;
        }
        let mut columns = self.lock();
        if columns.program != program.id || columns.slot_of.len() != program.ops.len() {
            columns.program = program.id;
            columns.slot_of = program.shared_corner_inputs(SHARED_CORNER_NOISES);
            columns.columns.clear();
            columns.order.clear();
        }
        let slot = columns
            .slot_of
            .get(cell.input as usize)
            .copied()
            .unwrap_or(0);
        (slot != 0).then_some(slot)
    }
}

/// Whether a column of corners at block `x`, `z` lies on a chunk border (shared by the chunks
/// on both sides).
#[inline]
fn on_border(x: i32, z: i32) -> bool {
    x.trailing_zeros() >= 4 || z.trailing_zeros() >= 4
}

impl SamplerContext {
    /// A context with caches (`enableCaches()`) or without (`EMPTY_UNCACHED`).
    pub fn new(caching: bool) -> Self {
        Self {
            caching,
            ..Self::default()
        }
    }

    /// Takes the corners of expensive interpolations from `cache` where another chunk sampled
    /// them and adds those it samples, or stops it (`None`). Changes no value;
    /// [`Self::reset`] keeps it.
    pub fn share_corners(&mut self, cache: Option<Arc<CornerCache>>) {
        self.corners = cache;
    }

    /// Empties every cache cell, as if the context were new, but keeps the allocations.
    pub fn reset(&mut self) {
        for cell in &mut self.cells {
            cell.reset();
        }
        self.mask_scopes.clear();
    }

    /// `acquireBuffer(volume)`: a scratch buffer of `len` values (contents unspecified).
    fn acquire(&mut self, len: usize) -> Scratch {
        let best = self
            .pool
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() >= len)
            .min_by_key(|(_, b)| b.len())
            .map(|(i, _)| i);
        let mut buf = match best {
            Some(i) => self.pool.swap_remove(i),
            None => self.pool.pop().unwrap_or_default(),
        };
        if buf.len() < len {
            buf.resize(len, 0.0);
        }
        Scratch { buf, len }
    }

    /// Returns a buffer to the pool (`ScopedDensityBuffer.close()`).
    fn release(&mut self, buffer: Scratch) {
        if !buffer.buf.is_empty() {
            self.pool.push(buffer.buf);
        }
    }

    /// An empty point mask from the pool, to fill and give back with [`Self::release_mask`].
    fn acquire_mask(&mut self) -> Vec<bool> {
        self.masks.pop().unwrap_or_default()
    }

    /// Returns a mask of [`Self::acquire_mask`] to the pool.
    fn release_mask(&mut self, mut mask: Vec<bool>) {
        mask.clear();
        self.masks.push(mask);
    }

    fn cell(&mut self, id: u32) -> &mut CacheCell {
        let id = id as usize;
        if id >= self.cells.len() {
            self.cells.resize_with(id + 1, CacheCell::default);
        }
        &mut self.cells[id]
    }

    /// Whether the `beardifier` field is bound.
    pub fn has_beardifier(&self) -> bool {
        self.beardifier.is_some()
    }

    /// Binds the `beardifier` field (`Beardifier.CONTEXT_KEY`) for the chunk being generated;
    /// `None` leaves the fallback (Vanilla's empty context, or `Beardifier.EMPTY`, which is
    /// zero everywhere as well).
    pub fn set_beardifier(&mut self, beardifier: Option<Arc<dyn ContextSampler>>) {
        self.beardifier = beardifier;
    }

    /// Whether a blender is bound.
    pub fn has_blender(&self) -> bool {
        self.blender.is_some()
    }

    /// Binds the blender of the chunk being generated (`Blender.CONTEXT_KEY`, `ALPHA_KEY` and
    /// `OFFSET_KEY`); `None` is Vanilla's empty blender: `blend_alpha` and `blend_offset` yield
    /// their fallbacks and `blend_density` is the identity.
    pub fn set_blender(&mut self, blender: Option<Arc<dyn BlendSampler>>) {
        self.blender = blender;
    }

    /// The bound blender.
    pub(super) fn blender(&self) -> Option<&dyn BlendSampler> {
        self.blender.as_deref()
    }

    /// `sampleValue` of a context-bound field (`ContextBoundSampler`).
    #[inline]
    fn context_value(&self, field: ContextField, fallback: f32, x: i32, y: i32, z: i32) -> f32 {
        match (field, &self.beardifier, &self.blender) {
            (ContextField::Beardifier, Some(beardifier), _) => beardifier.sample_value(x, y, z),
            (ContextField::BlendAlpha, _, Some(blender)) => blender.alpha(x, z),
            (ContextField::BlendOffset, _, Some(blender)) => blender.offset(x, z),
            _ => fallback,
        }
    }

    /// `sampleVolume` of a context-bound field.
    fn context_volume(
        &self,
        field: ContextField,
        fallback: f32,
        out: &mut [f32],
        v: &DensityVolume,
    ) {
        match (field, &self.beardifier, &self.blender) {
            (ContextField::Beardifier, Some(beardifier), _) => beardifier.sample_volume(out, v),
            // `sampleVolumeNaive`: the value at each point.
            (ContextField::BlendAlpha | ContextField::BlendOffset, _, Some(blender)) => {
                for z in 0..v.size_z {
                    for x in 0..v.size_x {
                        let (bx, bz) = (v.block_x(x), v.block_z(z));
                        let value = match field {
                            ContextField::BlendAlpha => blender.alpha(bx, bz),
                            _ => blender.offset(bx, bz),
                        };
                        for y in 0..v.size_y {
                            out[v.index(x, y, z)] = value;
                        }
                    }
                }
            }
            _ => out.fill(fallback),
        }
    }
}

/// The blender a context binds (Vanilla's `Blender` with its `OutputBuffer` samplers).
pub trait BlendSampler: Send + Sync + std::fmt::Debug {
    /// `blend_alpha` at a block (`OutputBuffer.getAlpha`).
    fn alpha(&self, x: i32, z: i32) -> f32;
    /// `blend_offset` at a block (`OutputBuffer.getOffset`).
    fn offset(&self, x: i32, z: i32) -> f32;
    /// `blendDensity(blockX, blockY, blockZ, noiseValue)`.
    fn blend_density(&self, x: i32, y: i32, z: i32, noise: f32) -> f32;
}

/// A sampler a context binds for a context-bound field (Vanilla's `DensitySampler` stored in
/// the `SamplerContext` user fields), such as the structures' `Beardifier`.
pub trait ContextSampler: Send + Sync + std::fmt::Debug {
    /// `sampleValue(context, blockX, blockY, blockZ)`.
    fn sample_value(&self, x: i32, y: i32, z: i32) -> f32;
    /// `sampleVolume(context, outputBuffer, volume)`: fills `out` in the volume's index order.
    fn sample_volume(&self, out: &mut [f32], volume: &DensityVolume);
}

use hybrid_base::jmath::pow as java_pow;

/// `DistanceMetric.compute(dx, dy, dz)`.
#[inline]
fn distance(metric: DistanceMetric, dx: f32, dy: f32, dz: f32) -> f32 {
    match metric {
        DistanceMetric::Euclidean => length3_f(dx, dy, dz),
        DistanceMetric::EuclideanSquared => dx * dx + dy * dy + dz * dz,
        DistanceMetric::Manhattan => dx.abs() + dy.abs() + dz.abs(),
        DistanceMetric::Chebyshev => max_f(max_f(dx.abs(), dy.abs()), dz.abs()),
    }
}

/// `GradientSampler.compute(coordinate)`.
#[inline]
pub(super) fn gradient(
    tiling: GradientTiling,
    from: i32,
    from_value: f32,
    factor: f32,
    coordinate: i32,
) -> f32 {
    match tiling {
        GradientTiling::Clamped { min, max } => {
            let clamped = if coordinate < min {
                min
            } else {
                coordinate.min(max)
            };
            from_value + jcast::i2f(clamped.wrapping_sub(from)) * factor
        }
        GradientTiling::Repeat { range } => {
            from_value + jcast::i2f(floor_mod(coordinate.wrapping_sub(from), range)) * factor
        }
        GradientTiling::MirroredRepeat { range } => {
            let relative = coordinate.wrapping_sub(from);
            let tile = floor_div(relative, range);
            let local = relative.wrapping_sub(tile.wrapping_mul(range));
            if tile & 1 == 0 {
                from_value + jcast::i2f(local) * factor
            } else {
                from_value + jcast::i2f(range.wrapping_sub(local)) * factor
            }
        }
    }
}

/// `EndIslandFunction.getHeightValue(islandNoise, sectionX, sectionZ)`.
fn end_island_height(noise: &Noise, section_x: i32, section_z: i32) -> f32 {
    let chunk_x = section_x / 2;
    let chunk_z = section_z / 2;
    let sub_x = section_x % 2;
    let sub_z = section_z % 2;
    let mut doffs = -100.0f32;
    for xo in -12..=12i32 {
        for zo in -12..=12i32 {
            let total_x = i64::from(chunk_x.wrapping_add(xo));
            let total_z = i64::from(chunk_z.wrapping_add(zo));
            if total_x * total_x + total_z * total_z > 4096
                && noise.get2(jcast::l2d(total_x), jcast::l2d(total_z)) < -0.9
            {
                let island_size =
                    (jcast::l2f(total_x).abs() * 3439.0 + jcast::l2f(total_z).abs() * 147.0) % 13.0
                        + 9.0;
                let xd = jcast::i2f(sub_x.wrapping_sub(xo * 2));
                let zd = jcast::i2f(sub_z.wrapping_sub(zo * 2));
                let new_doffs = 100.0 - sqrt_f(xd * xd + zd * zd) * island_size;
                doffs = max_f(doffs, clamp_f(new_doffs, -100.0, 80.0));
            }
        }
    }
    doffs
}

/// `EndIslandFunction.Sampler.sampleValue`.
fn end_islands(noise: &Noise, x: i32, z: i32) -> f32 {
    (end_island_height(noise, x / 8, z / 8) - 8.0) / 128.0
}

/// `RangeChoiceFunction`'s range test.
#[inline]
fn in_range(input: f32, min_inclusive: f32, max_exclusive: f32) -> bool {
    (input >= min_inclusive) && (input < max_exclusive)
}

/// Keeps `out[i]` where `input[i]` is in range ([`in_range`]), else takes `other[i]`.
#[inline]
fn select_in_range(
    out: &mut [f32],
    input: &[f32],
    other: &[f32],
    min_inclusive: f32,
    max_exclusive: f32,
) {
    let len = out.len();
    let (input, other) = (&input[..len], &other[..len]);
    let (out4, out_rest) = out.as_chunks_mut::<4>();
    let (input4, input_rest) = input.as_chunks::<4>();
    let (other4, other_rest) = other.as_chunks::<4>();
    let (min, max) = (f32x4::splat(min_inclusive), f32x4::splat(max_exclusive));
    for ((out, &input), &other) in out4.iter_mut().zip(input4).zip(other4) {
        let x = f32x4::new(input);
        // All ones where `x >= min && x < max` (false for NaN, as the scalar test).
        let keep = x.simd_ge(min) & x.simd_lt(max);
        *out = keep
            .bitselect(f32x4::new(*out), f32x4::new(other))
            .to_array();
    }
    for ((out, &input), &other) in out_rest.iter_mut().zip(input_rest).zip(other_rest) {
        if !in_range(input, min_inclusive, max_exclusive) {
            *out = other;
        }
    }
}

/// `IntervalSelectFunction.Sampler.selectSamplerIndex(input)`.
#[inline]
fn select_index(thresholds: &[f32], input: f32) -> usize {
    thresholds
        .iter()
        .position(|&t| input < t)
        .unwrap_or(thresholds.len())
}

/// The points of a volume whose values are needed (`None`: all).
type Mask<'a> = Option<&'a [bool]>;

/// Whether point `index` is needed.
#[inline(always)]
fn needed(mask: Mask<'_>, index: usize) -> bool {
    mask.is_none_or(|mask| mask[index])
}

/// Which needed points a branch is read at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    /// There are no needed points.
    Empty,
    /// None of the needed points.
    None,
    /// All needed points (at least one).
    All,
    /// Some needed points, not all.
    Some,
}

/// The needed points of `mask` where `values` satisfies `test` (into `chosen`), and how many
/// of the needed points that is. Written without branches, so the loops vectorise.
fn refine(
    chosen: &mut Vec<bool>,
    mask: Mask<'_>,
    values: &[f32],
    test: impl Fn(f32) -> bool,
) -> Choice {
    chosen.clear();
    let needed = if let Some(mask) = mask {
        chosen.extend(mask.iter().zip(values).map(|(&m, &x)| m & test(x)));
        mask.iter().map(|&m| usize::from(m)).sum()
    } else {
        chosen.extend(values.iter().map(|&x| test(x)));
        values.len()
    };
    let count: usize = chosen.iter().map(|&c| usize::from(c)).sum();
    match (count > 0, count < needed) {
        (false, false) => Choice::Empty,
        (false, true) => Choice::None,
        (true, false) => Choice::All,
        (true, true) => Choice::Some,
    }
}

/// Turns `chosen` (of [`refine`]) into the needed points of `mask` it does not hold.
#[allow(
    clippy::needless_bitwise_bool,
    reason = "without branches, so it vectorises"
)]
fn complement(chosen: &mut [bool], mask: Mask<'_>) {
    match mask {
        Some(mask) => {
            for (c, &m) in chosen.iter_mut().zip(mask) {
                *c = m & !*c;
            }
        }
        None => {
            for c in chosen {
                *c = !*c;
            }
        }
    }
}

/// Whether enough of `values` satisfy `skipped` (an eighth) that sampling the other operand
/// only at the remaining points is worth building their mask. Values outside the mask count
/// like the others: this only chooses between two ways to the same result.
fn worth_masking(values: &[f32], skipped: impl Fn(f32) -> bool) -> bool {
    let count: usize = values.iter().map(|&x| usize::from(skipped(x))).sum();
    count * 8 >= values.len()
}

/// The lerp of `LerpFunction`'s samplers with their `alpha == 0` / `alpha == 1` shortcuts.
#[inline]
fn lerp_select(alpha: f32, first: f32, second: f32) -> f32 {
    if alpha == 0.0 {
        first
    } else if alpha == 1.0 {
        second
    } else {
        lerp_f(alpha, first, second)
    }
}

/// Applies `f` to every value of `out` in place.
#[inline]
fn map_in_place(out: &mut [f32], f: impl Fn(f32) -> f32) {
    for v in out {
        *v = f(*v);
    }
}

impl Program {
    /// If `f` is a range choice on a Y gradient with a constant outside the range (as ore vein
    /// densities are), the contiguous block Y range `[min, max)` it chooses `when_in_range`
    /// for and the constant it has everywhere else.
    pub fn y_range_choice(&self, f: super::FnId) -> Option<(i32, i32, f32)> {
        let (input, min_inclusive, max_exclusive, outside) = match self.ops[f.0 as usize] {
            Op::RangeChoice {
                input,
                min_inclusive,
                max_exclusive,
                when_out_of_range,
                ..
            } => match self.ops[when_out_of_range as usize] {
                Op::Constant { value } => (input, min_inclusive, max_exclusive, value),
                _ => return None,
            },
            Op::RangeChoiceConst {
                input,
                min_inclusive,
                max_exclusive,
                when_out_of_range,
                ..
            } => (input, min_inclusive, max_exclusive, when_out_of_range),
            _ => return None,
        };
        let Op::Gradient {
            axis: Axis::Y,
            tiling,
            from_coordinate,
            from_value,
            factor,
        } = self.ops[input as usize]
        else {
            return None;
        };
        let in_range = |y| {
            let v = gradient(tiling, from_coordinate, from_value, factor, y);
            v >= min_inclusive && v < max_exclusive
        };
        // Every Y a dimension can have (`DimensionType.MIN_Y..=MAX_Y`).
        let ys = -2032..=2031;
        let min = ys.clone().find(|&y| in_range(y))?;
        let max = ys.clone().rev().find(|&y| in_range(y))? + 1;
        (min..max).all(in_range).then_some((min, max, outside))
    }

    /// The least common multiple of the Y cell sizes of all interpolated functions (1 without
    /// any): a volume starting at a multiple of it interpolates exactly like any larger volume
    /// containing it.
    pub fn interpolation_y_period(&self) -> i32 {
        fn gcd(a: i32, b: i32) -> i32 {
            if b == 0 { a } else { gcd(b, a % b) }
        }
        self.ops.iter().fold(1, |period, op| match *op {
            Op::Interpolated { cell_size_y, .. } if cell_size_y > 0 => {
                period / gcd(period, cell_size_y) * cell_size_y
            }
            Op::Upscale { table, .. } => {
                let cell_size_y = self.upscales[table as usize].axes[1].cell_size;
                period / gcd(period, cell_size_y) * cell_size_y
            }
            _ => period,
        })
    }

    /// `DensitySampler.sampleValue(context, x, y, z)` of function `f`.
    pub fn sample_value(
        &self,
        ctx: &mut SamplerContext,
        f: super::FnId,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        self.value(ctx, f.0, x, y, z)
    }

    /// `DensitySampler.sampleVolume(context, buffer, volume)` of function `f`;
    /// `out.len()` must be `volume.len()`.
    pub fn sample_volume(
        &self,
        ctx: &mut SamplerContext,
        f: super::FnId,
        out: &mut [f32],
        volume: &DensityVolume,
    ) {
        assert_eq!(out.len(), volume.len(), "buffer size must match the volume");
        self.volume(ctx, f.0, out, volume);
    }

    /// [`Self::sample_volume`] where only the points of `mask` must be right.
    pub fn sample_volume_masked(
        &self,
        ctx: &mut SamplerContext,
        f: super::FnId,
        out: &mut [f32],
        volume: &DensityVolume,
        mask: &[bool],
    ) {
        assert_eq!(out.len(), volume.len(), "buffer size must match the volume");
        assert_eq!(mask.len(), volume.len(), "mask size must match the volume");
        self.volume_masked(ctx, f.0, out, volume, Some(mask));
    }

    fn noise(&self, index: u32) -> &Noise {
        &self.noises[index as usize]
    }

    /// `sampleValue` of instruction `op`.
    fn value(&self, ctx: &mut SamplerContext, op: OpIndex, x: i32, y: i32, z: i32) -> f32 {
        match self.ops[op as usize] {
            Op::Constant { value } => value,
            Op::ContextBound { field, fallback } => ctx.context_value(field, fallback, x, y, z),
            Op::Noise {
                noise,
                xz_scale,
                y_scale,
            } => self.noise(noise).get(
                f64::from(x) * xz_scale,
                f64::from(y) * y_scale,
                f64::from(z) * xz_scale,
            ),
            Op::ShiftedNoiseXz {
                shift_x,
                shift_z,
                noise,
                xz_scale,
                y_scale,
            } => {
                let nx = f64::from(x) * xz_scale + f64::from(self.value(ctx, shift_x, x, y, z));
                let ny = f64::from(y) * y_scale;
                let nz = f64::from(z) * xz_scale + f64::from(self.value(ctx, shift_z, x, y, z));
                self.noise(noise).get(nx, ny, nz)
            }
            Op::ShiftedNoiseXyz {
                shift_x,
                shift_y,
                shift_z,
                noise,
                xz_scale,
                y_scale,
            } => {
                let nx = f64::from(x) * xz_scale + f64::from(self.value(ctx, shift_x, x, y, z));
                let ny = f64::from(y) * y_scale + f64::from(self.value(ctx, shift_y, x, y, z));
                let nz = f64::from(z) * xz_scale + f64::from(self.value(ctx, shift_z, x, y, z));
                self.noise(noise).get(nx, ny, nz)
            }
            Op::ShiftB { noise } => {
                self.noise(noise)
                    .get(f64::from(z) * 0.25, f64::from(x) * 0.25, 0.0)
                    * 4.0
            }
            Op::EndIslands { noise } => end_islands(self.noise(noise), x, z),
            Op::External { external, input } => {
                let mut value = [input.map_or(0.0, |input| self.value(ctx, input, x, y, z))];
                self.externals[external as usize]
                    .sample_volume(&mut value, &DensityVolume::new(1, 1, 1, x, y, z));
                value[0]
            }
            Op::DistanceToPoint {
                x: px,
                y: py,
                z: pz,
                metric,
            } => distance(
                metric,
                jcast::i2f(px.wrapping_sub(x)),
                jcast::i2f(py.wrapping_sub(y)),
                jcast::i2f(pz.wrapping_sub(z)),
            ),
            Op::Gradient {
                axis,
                tiling,
                from_coordinate,
                from_value,
                factor,
            } => gradient(
                tiling,
                from_coordinate,
                from_value,
                factor,
                axis.choose(x, y, z),
            ),
            Op::Add { left, right } => {
                self.value(ctx, left, x, y, z) + self.value(ctx, right, x, y, z)
            }
            Op::Sub { left, right } => {
                self.value(ctx, left, x, y, z) - self.value(ctx, right, x, y, z)
            }
            Op::Mul { left, right } => {
                let left = self.value(ctx, left, x, y, z);
                if left == 0.0 {
                    0.0
                } else {
                    left * self.value(ctx, right, x, y, z)
                }
            }
            Op::Div { left, right } => {
                let left = self.value(ctx, left, x, y, z);
                if left == 0.0 {
                    0.0
                } else {
                    left / self.value(ctx, right, x, y, z)
                }
            }
            Op::Min {
                left,
                right,
                right_min,
            } => {
                let left = self.value(ctx, left, x, y, z);
                if left <= right_min {
                    left
                } else {
                    min_f(left, self.value(ctx, right, x, y, z))
                }
            }
            Op::Max {
                left,
                right,
                right_max,
            } => {
                let left = self.value(ctx, left, x, y, z);
                if left >= right_max {
                    left
                } else {
                    max_f(left, self.value(ctx, right, x, y, z))
                }
            }
            _ => self.value_arith(ctx, op, x, y, z),
        }
    }

    /// [`Self::value`] of the unary, rounding, power, lerp and clamp instructions.
    #[inline(always)]
    fn value_arith(&self, ctx: &mut SamplerContext, op: OpIndex, x: i32, y: i32, z: i32) -> f32 {
        match self.ops[op as usize] {
            Op::ConstAdd { input, value } => self.value(ctx, input, x, y, z) + value,
            Op::ConstSub { value, input } => value - self.value(ctx, input, x, y, z),
            Op::ConstMul { input, value } => self.value(ctx, input, x, y, z) * value,
            Op::ConstDiv { value, input } => value / self.value(ctx, input, x, y, z),
            Op::ConstMin { input, value } => min_f(self.value(ctx, input, x, y, z), value),
            Op::ConstMax { input, value } => max_f(self.value(ctx, input, x, y, z), value),
            Op::Abs { input } => self.value(ctx, input, x, y, z).abs(),
            Op::Square { input } => square_f(self.value(ctx, input, x, y, z)),
            Op::Cube { input } => cube_f(self.value(ctx, input, x, y, z)),
            Op::Sqrt { input } => sqrt_f(self.value(ctx, input, x, y, z)),
            Op::LeakyRelu {
                input,
                negative_factor,
            } => leaky_relu(negative_factor, self.value(ctx, input, x, y, z)),
            Op::Reciprocal { input } => 1.0 / self.value(ctx, input, x, y, z),
            Op::Negate { input } => -self.value(ctx, input, x, y, z),
            Op::Squeeze { input } => squeeze(self.value(ctx, input, x, y, z)),
            Op::Log { input } => jcast::d2f(hybrid_base::jmath::log(f64::from(
                self.value(ctx, input, x, y, z),
            ))),
            Op::Sign { input } => signum_f(self.value(ctx, input, x, y, z)),
            Op::RoundToInteger { mode, input } => {
                mode.round_to_integer(self.value(ctx, input, x, y, z))
            }
            Op::Round {
                mode,
                input,
                multiple,
            } => {
                let input = self.value(ctx, input, x, y, z);
                let multiple = self.value(ctx, multiple, x, y, z);
                round_multiple(mode, input, multiple)
            }
            Op::Pow { base, exponent } => {
                let base = self.value(ctx, base, x, y, z);
                let exponent = self.value(ctx, exponent, x, y, z);
                jcast::d2f(java_pow(f64::from(base), f64::from(exponent)))
            }
            Op::PowConstBase { base, exponent } => jcast::d2f(java_pow(
                base,
                f64::from(self.value(ctx, exponent, x, y, z)),
            )),
            Op::PowConstExponent { base, exponent } => jcast::d2f(java_pow(
                f64::from(self.value(ctx, base, x, y, z)),
                exponent,
            )),
            Op::Lerp {
                alpha,
                first,
                second,
            } => {
                let alpha = self.value(ctx, alpha, x, y, z);
                if alpha == 0.0 {
                    self.value(ctx, first, x, y, z)
                } else if alpha == 1.0 {
                    self.value(ctx, second, x, y, z)
                } else {
                    let first = self.value(ctx, first, x, y, z);
                    let second = self.value(ctx, second, x, y, z);
                    lerp_f(alpha, first, second)
                }
            }
            Op::LerpConstFirst {
                alpha,
                first,
                second,
            } => {
                let alpha = self.value(ctx, alpha, x, y, z);
                if alpha == 0.0 {
                    first
                } else if alpha == 1.0 {
                    self.value(ctx, second, x, y, z)
                } else {
                    lerp_f(alpha, first, self.value(ctx, second, x, y, z))
                }
            }
            Op::LerpConstSecond {
                alpha,
                first,
                second,
            } => {
                let alpha = self.value(ctx, alpha, x, y, z);
                if alpha == 0.0 {
                    self.value(ctx, first, x, y, z)
                } else if alpha == 1.0 {
                    second
                } else {
                    lerp_f(alpha, self.value(ctx, first, x, y, z), second)
                }
            }
            Op::Clamp { input, min, max } => clamp_f(self.value(ctx, input, x, y, z), min, max),
            _ => self.value_select(ctx, op, x, y, z),
        }
    }

    /// [`Self::value`] of the choices, caches, interpolation, slices, surface search and splines.
    #[inline(always)]
    fn value_select(&self, ctx: &mut SamplerContext, op: OpIndex, x: i32, y: i32, z: i32) -> f32 {
        match self.ops[op as usize] {
            Op::RangeChoice {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => {
                let input = self.value(ctx, input, x, y, z);
                if in_range(input, min_inclusive, max_exclusive) {
                    self.value(ctx, when_in_range, x, y, z)
                } else {
                    self.value(ctx, when_out_of_range, x, y, z)
                }
            }
            Op::RangeChoiceConst {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => {
                if in_range(
                    self.value(ctx, input, x, y, z),
                    min_inclusive,
                    max_exclusive,
                ) {
                    when_in_range
                } else {
                    when_out_of_range
                }
            }
            Op::IntervalSelectSingle {
                input,
                threshold,
                if_below,
                if_above,
            } => {
                if self.value(ctx, input, x, y, z) < threshold {
                    self.value(ctx, if_below, x, y, z)
                } else {
                    self.value(ctx, if_above, x, y, z)
                }
            }
            Op::IntervalSelect { input, table } => {
                let input = self.value(ctx, input, x, y, z);
                let table = &self.interval_selects[table as usize];
                let selected = table.functions[select_index(&table.thresholds, input)];
                self.value(ctx, selected, x, y, z)
            }
            Op::Cached { cell, input } => self.value_cached(ctx, cell, input, x, y, z),
            Op::BlendDensity { input } => {
                let value = self.value(ctx, input, x, y, z);
                ctx.blender()
                    .map_or(value, |b| b.blend_density(x, y, z, value))
            }
            Op::Interpolated {
                input,
                cell_size_xz,
                cell_size_y,
                ..
            } => self.interpolated_value(ctx, input, cell_size_xz, cell_size_y, x, y, z),
            Op::Upscale { table, .. } => {
                self.upscale_value(ctx, &self.upscales[table as usize], x, y, z)
            }
            Op::DomainWarp { table, .. } => {
                self.domain_warp_value(ctx, &self.domain_warps[table as usize], x, y, z)
            }
            Op::SliceX { input, x: sx } => self.value(ctx, input, sx, y, z),
            Op::SliceY { input, y: sy } => self.value(ctx, input, x, sy, z),
            Op::SliceZ { input, z: sz } => self.value(ctx, input, x, y, sz),
            Op::SliceXz {
                input,
                x: sx,
                z: sz,
            } => self.value(ctx, input, sx, y, sz),
            Op::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                let upper = self.value(ctx, upper_bound, x, y, z);
                self.find_surface(ctx, density, lower_bound, cell_height, x, z, upper)
            }
            Op::Spline { spline } => {
                self.spline_value(ctx, &self.splines[spline as usize], x, y, z)
            }
            // Every other instruction is handled by `Self::value` and `Self::value_arith`.
            Op::Constant { .. } | Op::ContextBound { .. } | Op::Noise { .. } => unreachable!(),
            Op::ShiftedNoiseXz { .. } | Op::ShiftedNoiseXyz { .. } => unreachable!(),
            Op::ShiftB { .. } | Op::EndIslands { .. } | Op::External { .. } => unreachable!(),
            Op::DistanceToPoint { .. } | Op::Gradient { .. } | Op::Add { .. } => unreachable!(),
            Op::Sub { .. } | Op::Mul { .. } | Op::Div { .. } | Op::Min { .. } => unreachable!(),
            Op::Max { .. } | Op::ConstAdd { .. } | Op::ConstSub { .. } => unreachable!(),
            Op::ConstMul { .. } | Op::ConstDiv { .. } | Op::ConstMin { .. } => unreachable!(),
            Op::ConstMax { .. } | Op::Abs { .. } | Op::Square { .. } => unreachable!(),
            Op::Cube { .. } | Op::Sqrt { .. } | Op::LeakyRelu { .. } => unreachable!(),
            Op::Reciprocal { .. } | Op::Negate { .. } | Op::Squeeze { .. } => unreachable!(),
            Op::Log { .. } | Op::Sign { .. } | Op::RoundToInteger { .. } => unreachable!(),
            Op::Round { .. } | Op::Pow { .. } | Op::PowConstBase { .. } => unreachable!(),
            Op::PowConstExponent { .. } | Op::Lerp { .. } => unreachable!(),
            Op::LerpConstFirst { .. } | Op::LerpConstSecond { .. } => unreachable!(),
            Op::Clamp { .. } => unreachable!(),
        }
    }

    /// `SamplerContext.sampleValueCached`.
    fn value_cached(
        &self,
        ctx: &mut SamplerContext,
        cell_id: u32,
        input: OpIndex,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        if !ctx.caching {
            return self.value(ctx, input, x, y, z);
        }
        let key = BlockPos::new(x, y, z).as_long();
        let cell = ctx.cell(cell_id);
        if cell.value_key == key && !cell.value.is_nan() {
            return cell.value;
        }
        if !cell.partial
            && let Some(index) = cell.volume.and_then(|v| v.index_of_block(x, y, z))
        {
            return cell.buffer[index];
        }
        let value = self.value(ctx, input, x, y, z);
        let cell = ctx.cell(cell_id);
        cell.value_key = key;
        cell.value = value;
        value
    }

    /// `UpscaleFunction.Sampler.sampleValue` for `interpolate_linear` on every axis: the cell
    /// corners sampled as a 2×2×2 volume and combined.
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn interpolated_value(
        &self,
        ctx: &mut SamplerContext,
        input: OpIndex,
        cell_xz: i32,
        cell_y: i32,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        let x_in_cell = floor_mod(x, cell_xz);
        let y_in_cell = floor_mod(y, cell_y);
        let z_in_cell = floor_mod(z, cell_xz);
        if x_in_cell == 0 && y_in_cell == 0 && z_in_cell == 0 {
            return self.value(ctx, input, x, y, z);
        }
        let volume = DensityVolume::with_step(
            2,
            2,
            2,
            x - x_in_cell,
            y - y_in_cell,
            z - z_in_cell,
            cell_xz,
            cell_y,
            cell_xz,
        );
        let mut buffer = ctx.acquire(volume.len());
        self.volume(ctx, input, &mut buffer, &volume);
        let at = |x, y, z| buffer[volume.index(x, y, z)];
        // `PolymorphicUpscaler.upscaleValue`: X, then Z, then Y, each `c1 * a + c2 * b`.
        let alpha_x = upscale_alpha(x_in_cell, cell_xz);
        let alpha_z = upscale_alpha(z_in_cell, cell_xz);
        let x_of = |y, z| upscale_linear(alpha_x, at(0, y, z), at(1, y, z));
        let z_of = |y| upscale_linear(alpha_z, x_of(y, 0), x_of(y, 1));
        let value = upscale_linear(upscale_alpha(y_in_cell, cell_y), z_of(0), z_of(1));
        ctx.release(buffer);
        value
    }

    /// `FindTopSurfaceFunction.Sampler.findSurfaceFrom`.
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn find_surface(
        &self,
        ctx: &mut SamplerContext,
        density: OpIndex,
        lower_bound: i32,
        cell_height: i32,
        x: i32,
        z: i32,
        upper_bound: f32,
    ) -> f32 {
        let top_y = floor_f(upper_bound / jcast::i2f(cell_height)).wrapping_mul(cell_height);
        if top_y <= lower_bound {
            return jcast::i2f(lower_bound);
        }
        let mut probe_y = top_y;
        while probe_y >= lower_bound {
            if self.value(ctx, density, x, probe_y, z) > 0.0 {
                return jcast::i2f(probe_y);
            }
            probe_y = probe_y.wrapping_sub(cell_height);
        }
        jcast::i2f(lower_bound)
    }

    /// `SplineFunction.Sampler.sampleValue` with a `PointSplineInput`: each coordinate is
    /// sampled at most once (NaN marks "not sampled yet", as in Vanilla).
    fn spline_value(
        &self,
        ctx: &mut SamplerContext,
        spline: &SplineProgram,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        let base = ctx.scratch.len();
        ctx.scratch
            .resize(base + spline.coordinates.len(), f32::NAN);
        let value = spline.sample(spline.root, &mut |slot| {
            let cached = ctx.scratch[base + slot as usize];
            if !cached.is_nan() {
                return cached;
            }
            let value = self.value(ctx, spline.coordinates[slot as usize], x, y, z);
            ctx.scratch[base + slot as usize] = value;
            value
        });
        ctx.scratch.truncate(base);
        value
    }
}
