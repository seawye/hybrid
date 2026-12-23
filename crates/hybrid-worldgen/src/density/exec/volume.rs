//! Sampling whole volumes, cached and interpolated, with shared corners.

use super::super::function::Axis;
use super::super::kernel::{Fused, MAX_LEAVES, ops};
use super::super::program::{Op, OpIndex, Program};
use super::super::spline::SplineProgram;
use super::super::upscale::{UpscaleAxis, UpscaleMode};
use super::cells::{InterpolationCell, fill_cell, fill_full_cell, full_cells};
use super::{
    Choice, CornerColumn, Mask, SamplerContext, Scratch, complement, distance, end_islands,
    gradient, in_range, java_pow, lerp_select, map_in_place, needed, on_border, refine,
    select_in_range, select_index, worth_masking,
};
use crate::mth::signum_f;
use crate::volume::DensityVolume;
use hybrid_base::jcast;
use hybrid_base::math::{floor_div, floor_mod};

impl Program {
    /// `sampleVolume` of instruction `op`.
    pub(super) fn volume(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
    ) {
        self.volume_masked(ctx, op, out, v, None);
    }

    /// [`Self::volume`] where only the points of `mask` (if any) must be right: the others may
    /// hold anything. Every instruction is pointwise except those that read other points
    /// (interpolation, slices, surface search), which sample their inputs fully; so the masked
    /// points get exactly the values of the full sampling, and branches (range choices, interval
    /// selects, lerps) only sample their inputs where they are chosen.
    pub(super) fn volume_masked(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        // A fused kernel takes `blend_density` for the identity: not with a blender bound.
        if let Some(fused) = self.fused.get(op as usize).and_then(Option::as_ref)
            && !ctx.has_blender()
        {
            return self.fused_volume(ctx, fused, out, v, mask);
        }
        match self.ops[op as usize] {
            Op::Constant { value } => out.fill(value),
            Op::ContextBound { field, fallback } => ctx.context_volume(field, fallback, out, v),
            Op::Noise {
                noise,
                xz_scale,
                y_scale,
            } => {
                out.fill(0.0);
                let noise = self.noise(noise);
                match mask {
                    Some(mask) => noise.add_to_volume_masked(out, v, xz_scale, y_scale, 1.0, mask),
                    None => noise.add_to_volume(out, v, xz_scale, y_scale, 1.0),
                }
            }
            Op::ShiftedNoiseXz {
                shift_x,
                shift_z,
                noise,
                xz_scale,
                y_scale,
            } => {
                self.volume_masked(ctx, shift_x, out, v, mask);
                let mut shift_z_buffer = ctx.acquire(out.len());
                self.volume_masked(ctx, shift_z, &mut shift_z_buffer, v, mask);
                let noise = self.noise(noise);
                let mut index = 0;
                for z in 0..v.size_z {
                    let base_z = f64::from(v.block_z(z)) * xz_scale;
                    for x in 0..v.size_x {
                        let base_x = f64::from(v.block_x(x)) * xz_scale;
                        for y in 0..v.size_y {
                            if !needed(mask, index) {
                                index += 1;
                                continue;
                            }
                            let nx = base_x + f64::from(out[index]);
                            let ny = f64::from(v.block_y(y)) * y_scale;
                            let nz = base_z + f64::from(shift_z_buffer[index]);
                            out[index] = noise.get(nx, ny, nz);
                            index += 1;
                        }
                    }
                }
                ctx.release(shift_z_buffer);
            }
            Op::ShiftedNoiseXyz {
                shift_x,
                shift_y,
                shift_z,
                noise,
                xz_scale,
                y_scale,
            } => {
                self.volume_masked(ctx, shift_x, out, v, mask);
                let mut shift_y_buffer = ctx.acquire(out.len());
                self.volume_masked(ctx, shift_y, &mut shift_y_buffer, v, mask);
                let mut shift_z_buffer = ctx.acquire(out.len());
                self.volume_masked(ctx, shift_z, &mut shift_z_buffer, v, mask);
                let noise = self.noise(noise);
                let mut index = 0;
                for z in 0..v.size_z {
                    let base_z = f64::from(v.block_z(z)) * xz_scale;
                    for x in 0..v.size_x {
                        let base_x = f64::from(v.block_x(x)) * xz_scale;
                        for y in 0..v.size_y {
                            if !needed(mask, index) {
                                index += 1;
                                continue;
                            }
                            let nx = base_x + f64::from(out[index]);
                            let ny = f64::from(v.block_y(y)) * y_scale
                                + f64::from(shift_y_buffer[index]);
                            let nz = base_z + f64::from(shift_z_buffer[index]);
                            out[index] = noise.get(nx, ny, nz);
                            index += 1;
                        }
                    }
                }
                ctx.release(shift_z_buffer);
                ctx.release(shift_y_buffer);
            }
            _ => self.volume_positional(ctx, op, out, v, mask),
        }
    }

    /// [`Self::volume_masked`] of the instructions filled by column or plane (`shift_b`, end
    /// islands, distances, gradients).
    #[inline(always)]
    fn volume_positional(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        match self.ops[op as usize] {
            Op::ShiftB { noise } => {
                // Sampled as a (z, x) plane so the noise's Y axis runs along block X.
                let transposed = DensityVolume::with_step(
                    v.size_z, v.size_x, 1, v.min_z, v.min_x, 0, v.step_z, v.step_x, 1,
                );
                let mut buffer = ctx.acquire(transposed.len());
                buffer.fill(0.0);
                self.noise(noise)
                    .add_to_volume(&mut buffer, &transposed, 0.25, 0.25, 4.0);
                let size_y = jcast::index(v.size_y);
                for z in 0..v.size_z {
                    for x in 0..v.size_x {
                        let value = buffer[transposed.index(z, x, 0)];
                        let start = v.index(x, 0, z);
                        out[start..start + size_y].fill(value);
                    }
                }
                ctx.release(buffer);
            }
            Op::External { external, input } => {
                if let Some(input) = input {
                    self.volume_masked(ctx, input, out, v, mask);
                }
                self.externals[external as usize].sample_volume(out, v);
            }
            Op::EndIslands { noise } => {
                let noise = self.noise(noise);
                let size_y = jcast::index(v.size_y);
                for z in 0..v.size_z {
                    let block_z = v.block_z(z);
                    for x in 0..v.size_x {
                        let value = end_islands(noise, v.block_x(x), block_z);
                        let start = v.index(x, 0, z);
                        out[start..start + size_y].fill(value);
                    }
                }
            }
            Op::DistanceToPoint {
                x: px,
                y: py,
                z: pz,
                metric,
            } => {
                let mut index = 0;
                for z in 0..v.size_z {
                    let dz = jcast::i2f(pz.wrapping_sub(v.block_z(z)));
                    for x in 0..v.size_x {
                        let dx = jcast::i2f(px.wrapping_sub(v.block_x(x)));
                        for y in 0..v.size_y {
                            let dy = jcast::i2f(py.wrapping_sub(v.block_y(y)));
                            out[index] = distance(metric, dx, dy, dz);
                            index += 1;
                        }
                    }
                }
            }
            Op::Gradient {
                axis,
                tiling,
                from_coordinate,
                from_value,
                factor,
            } => {
                let compute = |c| gradient(tiling, from_coordinate, from_value, factor, c);
                let size_y = jcast::index(v.size_y);
                match axis {
                    Axis::X => {
                        for x in 0..v.size_x {
                            let value = compute(v.block_x(x));
                            for z in 0..v.size_z {
                                let start = v.index(x, 0, z);
                                out[start..start + size_y].fill(value);
                            }
                        }
                    }
                    Axis::Y => {
                        for y in 0..v.size_y {
                            let value = compute(v.block_y(y));
                            for z in 0..v.size_z {
                                for x in 0..v.size_x {
                                    out[v.index(x, y, z)] = value;
                                }
                            }
                        }
                    }
                    Axis::Z => {
                        let plane = jcast::index(v.size_x * v.size_y);
                        for z in 0..v.size_z {
                            let value = compute(v.block_z(z));
                            let start = v.index(0, 0, z);
                            out[start..start + plane].fill(value);
                        }
                    }
                }
            }
            _ => self.volume_binary(ctx, op, out, v, mask),
        }
    }

    /// [`Self::volume_masked`] of the binary and constant-operand instructions.
    #[inline(always)]
    fn volume_binary(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        match self.ops[op as usize] {
            Op::Add { left, right } => {
                self.binary_volume(ctx, left, right, out, v, mask, ops::add);
            }
            Op::Sub { left, right } => {
                self.binary_volume(ctx, left, right, out, v, mask, ops::sub);
            }
            Op::Mul { left, right } => {
                self.binary_volume(ctx, left, right, out, v, mask, ops::mul);
            }
            Op::Div { left, right } => {
                self.binary_volume(ctx, left, right, out, v, mask, ops::div);
            }
            Op::Min {
                left,
                right,
                right_min,
            } => {
                if self.maskable[right as usize] && self.skippable[right as usize] {
                    // `right` is never below `right_min`: where `left` is not above that,
                    // the minimum is `left` and `right` is not sampled (as per point).
                    self.volume_masked(ctx, left, out, v, mask);
                    let mut right_buffer = ctx.acquire(out.len());
                    #[allow(
                        clippy::neg_cmp_op_on_partial_ord,
                        reason = "Java's negated comparison, which lets NaN through like Vanilla"
                    )]
                    let above = |l: f32| !(l <= right_min);
                    if worth_masking(out, |l| !above(l)) {
                        self.volume_branch(ctx, right, &mut right_buffer, v, mask, out, above);
                    } else {
                        self.volume_masked(ctx, right, &mut right_buffer, v, mask);
                    }
                    for (l, &r) in out.iter_mut().zip(right_buffer.iter()) {
                        *l = if above(*l) && (r < *l) { r } else { *l };
                    }
                    ctx.release(right_buffer);
                } else {
                    self.binary_volume(ctx, left, right, out, v, mask, ops::min);
                }
            }
            Op::Max {
                left,
                right,
                right_max,
            } => {
                if self.maskable[right as usize] && self.skippable[right as usize] {
                    // As for the minimum: `right` is never above `right_max`.
                    self.volume_masked(ctx, left, out, v, mask);
                    let mut right_buffer = ctx.acquire(out.len());
                    #[allow(
                        clippy::neg_cmp_op_on_partial_ord,
                        reason = "Java's negated comparison, which lets NaN through like Vanilla"
                    )]
                    let below = |l: f32| !(l >= right_max);
                    if worth_masking(out, |l| !below(l)) {
                        self.volume_branch(ctx, right, &mut right_buffer, v, mask, out, below);
                    } else {
                        self.volume_masked(ctx, right, &mut right_buffer, v, mask);
                    }
                    for (l, &r) in out.iter_mut().zip(right_buffer.iter()) {
                        *l = if below(*l) && (r > *l) { r } else { *l };
                    }
                    ctx.release(right_buffer);
                } else {
                    self.binary_volume(ctx, left, right, out, v, mask, ops::max);
                }
            }
            Op::ConstAdd { input, value } => {
                self.volume_masked(ctx, input, out, v, mask);
                map_in_place(out, |x| ops::cadd(x, value));
            }
            Op::ConstSub { value, input } => {
                self.volume_masked(ctx, input, out, v, mask);
                map_in_place(out, |x| ops::csub(value, x));
            }
            Op::ConstMul { input, value } => {
                self.volume_masked(ctx, input, out, v, mask);
                map_in_place(out, |x| ops::cmul(x, value));
            }
            Op::ConstDiv { value, input } => {
                self.volume_masked(ctx, input, out, v, mask);
                map_in_place(out, |x| ops::cdiv(value, x));
            }
            Op::ConstMin { input, value } => {
                self.volume_masked(ctx, input, out, v, mask);
                map_in_place(out, |x| ops::cmin(x, value));
            }
            Op::ConstMax { input, value } => {
                self.volume_masked(ctx, input, out, v, mask);
                map_in_place(out, |x| ops::cmax(x, value));
            }
            _ => self.volume_unary(ctx, op, out, v, mask),
        }
    }

    /// [`Self::volume_masked`] of the unary, rounding, power, lerp and clamp instructions.
    #[inline(always)]
    fn volume_unary(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        match self.ops[op as usize] {
            Op::Abs { input } => self.unary_volume(ctx, input, out, v, mask, ops::abs),
            Op::Square { input } => self.unary_volume(ctx, input, out, v, mask, ops::square),
            Op::Cube { input } => self.unary_volume(ctx, input, out, v, mask, ops::cube),
            Op::Sqrt { input } => self.unary_volume(ctx, input, out, v, mask, ops::sqrt),
            Op::LeakyRelu {
                input,
                negative_factor,
            } => self.unary_volume(ctx, input, out, v, mask, |x| {
                ops::leaky_relu(x, negative_factor)
            }),
            Op::Reciprocal { input } => {
                self.unary_volume(ctx, input, out, v, mask, ops::reciprocal);
            }
            Op::Negate { input } => self.unary_volume(ctx, input, out, v, mask, ops::negate),
            Op::Squeeze { input } => self.unary_volume(ctx, input, out, v, mask, ops::squeeze),
            Op::Log { input } => {
                self.unary_volume(ctx, input, out, v, mask, |x| {
                    jcast::d2f(hybrid_base::jmath::log(f64::from(x)))
                });
            }
            Op::Sign { input } => self.unary_volume(ctx, input, out, v, mask, signum_f),
            Op::RoundToInteger { mode, input } => {
                self.unary_volume(ctx, input, out, v, mask, |x| mode.round_to_integer(x));
            }
            Op::Round {
                mode,
                input,
                multiple,
            } => {
                self.binary_volume(ctx, input, multiple, out, v, mask, |i, m| {
                    round_multiple(mode, i, m)
                });
            }
            Op::Pow { base, exponent } => {
                self.binary_volume(ctx, base, exponent, out, v, mask, |b, e| {
                    jcast::d2f(java_pow(f64::from(b), f64::from(e)))
                });
            }
            Op::PowConstBase { base, exponent } => {
                self.unary_volume(ctx, exponent, out, v, mask, |e| {
                    jcast::d2f(java_pow(base, f64::from(e)))
                });
            }
            Op::PowConstExponent { base, exponent } => {
                self.unary_volume(ctx, base, out, v, mask, |b| {
                    jcast::d2f(java_pow(f64::from(b), exponent))
                });
            }
            Op::Lerp {
                alpha,
                first,
                second,
            } => {
                self.volume_masked(ctx, alpha, out, v, mask);
                // `first` is read where alpha != 1, `second` where alpha != 0.
                let mut first_buffer = ctx.acquire(out.len());
                self.volume_branch(ctx, first, &mut first_buffer, v, mask, out, |a| a != 1.0);
                let mut second_buffer = ctx.acquire(out.len());
                self.volume_branch(ctx, second, &mut second_buffer, v, mask, out, |a| a != 0.0);
                for ((a, &f), &s) in out
                    .iter_mut()
                    .zip(first_buffer.iter())
                    .zip(second_buffer.iter())
                {
                    *a = lerp_select(*a, f, s);
                }
                ctx.release(second_buffer);
                ctx.release(first_buffer);
            }
            Op::LerpConstFirst {
                alpha,
                first,
                second,
            } => {
                // `second` is read where alpha != 0.
                self.volume_masked(ctx, alpha, out, v, mask);
                let mut second_buffer = ctx.acquire(out.len());
                self.volume_branch(ctx, second, &mut second_buffer, v, mask, out, |a| a != 0.0);
                for (a, &s) in out.iter_mut().zip(second_buffer.iter()) {
                    *a = lerp_select(*a, first, s);
                }
                ctx.release(second_buffer);
            }
            Op::LerpConstSecond {
                alpha,
                first,
                second,
            } => {
                // `first` is read where alpha != 1.
                self.volume_masked(ctx, alpha, out, v, mask);
                let mut first_buffer = ctx.acquire(out.len());
                self.volume_branch(ctx, first, &mut first_buffer, v, mask, out, |a| a != 1.0);
                for (a, &f) in out.iter_mut().zip(first_buffer.iter()) {
                    *a = lerp_select(*a, f, second);
                }
                ctx.release(first_buffer);
            }
            Op::Clamp { input, min, max } => {
                self.unary_volume(ctx, input, out, v, mask, |x| ops::clamp(x, min, max));
            }
            _ => self.volume_select(ctx, op, out, v, mask),
        }
    }

    /// [`Self::volume_masked`] of the choices, interval selects, caches and interpolation.
    #[inline(always)]
    fn volume_select(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        match self.ops[op as usize] {
            Op::RangeChoice {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => {
                let chosen = |x| in_range(x, min_inclusive, max_exclusive);
                let mut input_buffer = ctx.acquire(out.len());
                if self.maskable[when_in_range as usize]
                    && !self.other_volumes[when_in_range as usize]
                    && !self.other_volumes[input as usize]
                {
                    // The input first, so `when_in_range` is only sampled where it is chosen.
                    // Both sample one volume only, so their caches end up the same.
                    self.volume_masked(ctx, input, &mut input_buffer, v, mask);
                    self.range_branches(ctx, op, out, v, mask, &input_buffer);
                    ctx.release(input_buffer);
                    return;
                }
                self.volume_masked(ctx, when_in_range, out, v, mask);
                self.volume_masked(ctx, input, &mut input_buffer, v, mask);
                let mut out_of_range = ctx.acquire(out.len());
                self.volume_branch(
                    ctx,
                    when_out_of_range,
                    &mut out_of_range,
                    v,
                    mask,
                    &input_buffer,
                    |x| !chosen(x),
                );
                select_in_range(
                    out,
                    &input_buffer,
                    &out_of_range,
                    min_inclusive,
                    max_exclusive,
                );
                ctx.release(out_of_range);
                ctx.release(input_buffer);
            }
            Op::RangeChoiceConst {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => {
                self.unary_volume(ctx, input, out, v, mask, |x| {
                    ops::range_choice(
                        x,
                        min_inclusive,
                        max_exclusive,
                        when_in_range,
                        when_out_of_range,
                    )
                });
            }
            Op::IntervalSelectSingle {
                input,
                threshold,
                if_below,
                if_above,
            } => {
                self.volume_masked(ctx, input, out, v, mask);
                let mut below = ctx.acquire(out.len());
                self.volume_branch(ctx, if_below, &mut below, v, mask, out, |x| x < threshold);
                let mut above = ctx.acquire(out.len());
                // The `else` of `x < threshold`, NaN included.
                self.volume_branch(ctx, if_above, &mut above, v, mask, out, |x| {
                    x >= threshold || x.is_nan()
                });
                for i in 0..out.len() {
                    out[i] = if out[i] < threshold {
                        below[i]
                    } else {
                        above[i]
                    };
                }
                ctx.release(above);
                ctx.release(below);
            }
            Op::IntervalSelect { input, table } => {
                self.volume_masked(ctx, input, out, v, mask);
                let table = &self.interval_selects[table as usize];
                let base = ctx.slots.len();
                for (index, &function) in table.functions.iter().enumerate() {
                    let mut buffer = ctx.acquire(out.len());
                    self.volume_branch(ctx, function, &mut buffer, v, mask, out, |x| {
                        select_index(&table.thresholds, x) == index
                    });
                    ctx.slots.push(buffer);
                }
                for (i, value) in out.iter_mut().enumerate() {
                    *value = ctx.slots[base + select_index(&table.thresholds, *value)][i];
                }
                while ctx.slots.len() > base {
                    #[allow(clippy::expect_used, reason = "one slot was pushed per function above")]
                    let buffer = ctx.slots.pop().expect("slot");
                    ctx.release(buffer);
                }
            }
            Op::Cached { cell, input } => match mask {
                Some(mask)
                    if ctx.caching
                        && self
                            .partial_cells
                            .get(cell as usize)
                            .copied()
                            .unwrap_or(false) =>
                {
                    self.volume_cached_masked(ctx, cell, input, out, v, mask);
                }
                _ => self.volume_cached(ctx, cell, input, out, v),
            },
            Op::BlendDensity { input } => self.volume_blend_density(ctx, input, out, v, mask),
            Op::Interpolated {
                input,
                cell_size_xz,
                cell_size_y,
                cell_size_y_inv,
                ..
            } => {
                let cell = InterpolationCell {
                    input,
                    size_xz: cell_size_xz,
                    size_y: cell_size_y,
                    size_y_inv: cell_size_y_inv,
                };
                self.interpolated_volume(ctx, &cell, out, v, mask);
            }
            Op::Upscale { table, .. } => {
                self.upscale_volume(ctx, &self.upscales[table as usize], out, v);
            }
            Op::DomainWarp { table, .. } => {
                self.domain_warp_volume(ctx, &self.domain_warps[table as usize], out, v);
            }
            _ => self.volume_resampled(ctx, op, out, v, mask),
        }
    }

    /// [`Self::volume_masked`] of the slices, the surface search and the splines.
    #[inline(always)]
    fn volume_resampled(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        match self.ops[op as usize] {
            Op::SliceX { input, x: sx } => {
                if v.size_x == 1 && v.min_x == sx {
                    return self.volume_masked(ctx, input, out, v, mask);
                }
                let input_volume = DensityVolume::with_step(
                    1, v.size_y, v.size_z, sx, v.min_y, v.min_z, v.step_x, v.step_y, v.step_z,
                );
                let mut buffer = ctx.acquire(input_volume.len());
                self.volume(ctx, input, &mut buffer, &input_volume);
                let mut index = 0;
                for z in 0..v.size_z {
                    for _ in 0..v.size_x {
                        for y in 0..v.size_y {
                            out[index] = buffer[input_volume.index(0, y, z)];
                            index += 1;
                        }
                    }
                }
                ctx.release(buffer);
            }
            Op::SliceY { input, y: sy } => {
                if v.size_y == 1 && v.min_y == sy {
                    return self.volume_masked(ctx, input, out, v, mask);
                }
                let input_volume = DensityVolume::with_step(
                    v.size_x, 1, v.size_z, v.min_x, sy, v.min_z, v.step_x, v.step_y, v.step_z,
                );
                let mut buffer = ctx.acquire(input_volume.len());
                self.volume(ctx, input, &mut buffer, &input_volume);
                let size_y = jcast::index(v.size_y);
                for z in 0..v.size_z {
                    for x in 0..v.size_x {
                        let value = buffer[input_volume.index(x, 0, z)];
                        let start = v.index(x, 0, z);
                        out[start..start + size_y].fill(value);
                    }
                }
                ctx.release(buffer);
            }
            Op::SliceZ { input, z: sz } => {
                if v.size_z == 1 && v.min_z == sz {
                    return self.volume_masked(ctx, input, out, v, mask);
                }
                let input_volume = DensityVolume::with_step(
                    v.size_x, v.size_y, 1, v.min_x, v.min_y, sz, v.step_x, v.step_y, v.step_z,
                );
                let mut buffer = ctx.acquire(input_volume.len());
                self.volume(ctx, input, &mut buffer, &input_volume);
                let mut index = 0;
                for _ in 0..v.size_z {
                    for x in 0..v.size_x {
                        for y in 0..v.size_y {
                            out[index] = buffer[input_volume.index(x, y, 0)];
                            index += 1;
                        }
                    }
                }
                ctx.release(buffer);
            }
            Op::SliceXz {
                input,
                x: sx,
                z: sz,
            } => {
                if v.size_x == 1 && v.size_z == 1 && v.min_x == sx && v.min_z == sz {
                    return self.volume_masked(ctx, input, out, v, mask);
                }
                let input_volume = DensityVolume::with_step(
                    1, v.size_y, 1, sx, v.min_y, sz, v.step_x, v.step_y, v.step_z,
                );
                let mut buffer = ctx.acquire(input_volume.len());
                self.volume(ctx, input, &mut buffer, &input_volume);
                let size_y = jcast::index(v.size_y);
                for y in 0..v.size_y {
                    let value = buffer[input_volume.index(0, y, 0)];
                    let mut index = v.index(0, y, 0);
                    for _ in 0..v.size_z * v.size_x {
                        out[index] = value;
                        index += size_y;
                    }
                }
                ctx.release(buffer);
            }
            Op::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                assert_eq!(
                    v.size_y, 1,
                    "find_top_surface cannot sample with size_y != 1"
                );
                self.volume(ctx, upper_bound, out, v);
                let mut index = 0;
                for z in 0..v.size_z {
                    let block_z = v.block_z(z);
                    for x in 0..v.size_x {
                        let upper = out[index];
                        out[index] = self.find_surface(
                            ctx,
                            density,
                            lower_bound,
                            cell_height,
                            v.block_x(x),
                            block_z,
                            upper,
                        );
                        index += 1;
                    }
                }
            }
            Op::Spline { spline } => {
                self.spline_volume(ctx, &self.splines[spline as usize], out, v, mask);
            }
            // Every other instruction is handled by the dispatchers before this one.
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
            Op::Clamp { .. } | Op::RangeChoice { .. } => unreachable!(),
            Op::RangeChoiceConst { .. } | Op::IntervalSelectSingle { .. } => unreachable!(),
            Op::IntervalSelect { .. } | Op::Cached { .. } => unreachable!(),
            Op::BlendDensity { .. } | Op::Interpolated { .. } => unreachable!(),
            Op::Upscale { .. } | Op::DomainWarp { .. } => unreachable!(),
        }
    }

    /// `BlendDensityFunction.Sampler.sampleVolume`: the input, then `blendDensity` of the
    /// bound blender at each point.
    fn volume_blend_density(
        &self,
        ctx: &mut SamplerContext,
        input: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        self.volume_masked(ctx, input, out, v, mask);
        let Some(blender) = ctx.blender() else {
            return;
        };
        for z in 0..v.size_z {
            for x in 0..v.size_x {
                let (bx, bz) = (v.block_x(x), v.block_z(z));
                for y in 0..v.size_y {
                    let i = v.index(x, y, z);
                    out[i] = blender.blend_density(bx, v.block_y(y), bz, out[i]);
                }
            }
        }
    }

    /// A region with its kernel: the leaves in the interpreter's order with the same mask, the
    /// first into `out`, then the fused pass.
    fn fused_volume(
        &self,
        ctx: &mut SamplerContext,
        fused: &Fused,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        let base = ctx.slots.len();
        if let Some((&first, rest)) = fused.leaves.split_first() {
            self.volume_masked(ctx, first, out, v, mask);
            for &leaf in rest {
                let mut buffer = ctx.acquire(out.len());
                self.volume_masked(ctx, leaf, &mut buffer, v, mask);
                ctx.slots.push(buffer);
            }
        }
        let mut leaves: [&[f32]; MAX_LEAVES] = [&[]; MAX_LEAVES];
        let count = ctx.slots.len() - base;
        for (leaf, buffer) in leaves.iter_mut().zip(&ctx.slots[base..]) {
            *leaf = buffer;
        }
        (fused.kernel)(out, &leaves[..count], &fused.consts);
        while ctx.slots.len() > base {
            #[allow(clippy::expect_used, reason = "one slot was pushed per function above")]
            let buffer = ctx.slots.pop().expect("slot");
            ctx.release(buffer);
        }
    }

    /// Samples a branch that is read where `test(values[i])` holds (within `mask`): not at all
    /// if nowhere, else masked to those points when that saves work (see `Program::maskable`).
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn volume_branch(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
        values: &[f32],
        test: impl Fn(f32) -> bool,
    ) {
        if !self.maskable[op as usize] {
            let any = match mask {
                Some(mask) => mask.iter().zip(values).any(|(&m, &x)| m && test(x)),
                None => values.iter().any(|&x| test(x)),
            };
            if any {
                self.volume_masked(ctx, op, out, v, mask);
            }
            return;
        }
        let mut chosen = ctx.acquire_mask();
        let choice = refine(&mut chosen, mask, values, test);
        self.volume_chosen(ctx, op, out, v, mask, &chosen, choice);
        ctx.release_mask(chosen);
    }

    /// Samples a maskable branch read at the points `choice` says of `mask`: at those of
    /// `chosen` if only some.
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn volume_chosen(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
        chosen: &[bool],
        choice: Choice,
    ) {
        match choice {
            Choice::Empty | Choice::None => {}
            Choice::All => self.volume_masked(ctx, op, out, v, mask),
            Choice::Some => {
                ctx.enter_mask(chosen);
                self.volume_masked(ctx, op, out, v, Some(chosen));
                ctx.leave_mask();
            }
        }
    }

    /// The branches of the range choice `op` on its sampled `input`, from one selection: the
    /// points of `mask` in range for `when_in_range` (into `out`), the others for
    /// `when_out_of_range`. A branch read nowhere is not sampled, one read at every point is
    /// sampled straight into `out`.
    fn range_branches(
        &self,
        ctx: &mut SamplerContext,
        op: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
        input: &[f32],
    ) {
        let Op::RangeChoice {
            min_inclusive,
            max_exclusive,
            when_in_range,
            when_out_of_range,
            ..
        } = self.ops[op as usize]
        else {
            unreachable!("range_branches of a range choice");
        };
        let mut chosen = ctx.acquire_mask();
        let choice = refine(&mut chosen, mask, input, |x| {
            in_range(x, min_inclusive, max_exclusive)
        });
        self.volume_chosen(ctx, when_in_range, out, v, mask, &chosen, choice);
        match choice {
            Choice::Empty | Choice::All => {}
            Choice::None => self.volume_masked(ctx, when_out_of_range, out, v, mask),
            Choice::Some => {
                let mut out_of_range = ctx.acquire(out.len());
                if self.maskable[when_out_of_range as usize] {
                    complement(&mut chosen, mask);
                    self.volume_chosen(
                        ctx,
                        when_out_of_range,
                        &mut out_of_range,
                        v,
                        mask,
                        &chosen,
                        Choice::Some,
                    );
                } else {
                    self.volume_masked(ctx, when_out_of_range, &mut out_of_range, v, mask);
                }
                select_in_range(out, input, &out_of_range, min_inclusive, max_exclusive);
                ctx.release(out_of_range);
            }
        }
        ctx.release_mask(chosen);
    }

    /// Samples `left` into `out` and `right` into a scratch buffer, then combines them.
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn binary_volume(
        &self,
        ctx: &mut SamplerContext,
        left: OpIndex,
        right: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
        f: impl Fn(f32, f32) -> f32,
    ) {
        self.volume_masked(ctx, left, out, v, mask);
        let mut right_buffer = ctx.acquire(out.len());
        self.volume_masked(ctx, right, &mut right_buffer, v, mask);
        for (l, &r) in out.iter_mut().zip(right_buffer.iter()) {
            *l = f(*l, r);
        }
        ctx.release(right_buffer);
    }

    /// Samples `input` into `out`, then maps every value.
    fn unary_volume(
        &self,
        ctx: &mut SamplerContext,
        input: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
        f: impl Fn(f32) -> f32,
    ) {
        self.volume_masked(ctx, input, out, v, mask);
        map_in_place(out, f);
    }

    /// `volume_cached` of a cell only the masked-cache root reads, at the points of `mask`:
    /// the cell keeps which points it holds and samples only those it lacks.
    fn volume_cached_masked(
        &self,
        ctx: &mut SamplerContext,
        cell_id: u32,
        input: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
        mask: &[bool],
    ) {
        let cell = ctx.cell(cell_id);
        if cell.volume == Some(*v) {
            if !cell.partial || mask.iter().zip(&cell.computed).all(|(&m, &c)| !m || c) {
                out.copy_from_slice(&cell.buffer);
                return;
            }
            // Sample the missing points and add them to the cell.
            let missing: Vec<bool> = mask
                .iter()
                .zip(&cell.computed)
                .map(|(&m, &c)| m && !c)
                .collect();
            self.volume_masked(ctx, input, out, v, Some(&missing));
            let cell = ctx.cell(cell_id);
            for (i, &m) in missing.iter().enumerate() {
                if m {
                    cell.buffer[i] = out[i];
                    cell.computed[i] = true;
                }
            }
            out.copy_from_slice(&cell.buffer);
            return;
        }
        self.volume_masked(ctx, input, out, v, Some(mask));
        let cell = ctx.cell(cell_id);
        cell.buffer.clear();
        cell.buffer.extend_from_slice(out);
        cell.computed.clear();
        cell.computed.extend_from_slice(mask);
        cell.volume = Some(*v);
        cell.partial = true;
    }

    /// `SamplerContext.sampleVolumeCached`.
    fn volume_cached(
        &self,
        ctx: &mut SamplerContext,
        cell_id: u32,
        input: OpIndex,
        out: &mut [f32],
        v: &DensityVolume,
    ) {
        if !ctx.caching {
            return self.volume(ctx, input, out, v);
        }
        let cell = ctx.cell(cell_id);
        if cell.volume != Some(*v) || cell.partial {
            cell.volume = None;
            cell.partial = false;
            let mut buffer = std::mem::take(&mut cell.buffer);
            if buffer.len() >= out.len() {
                buffer.truncate(out.len());
            } else {
                buffer.resize(out.len(), 0.0);
            }
            self.volume(ctx, input, &mut buffer, v);
            let cell = ctx.cell(cell_id);
            cell.buffer = buffer;
            cell.volume = Some(*v);
        }
        out.copy_from_slice(&ctx.cells[cell_id as usize].buffer);
    }

    /// `SplineFunction.Sampler.sampleVolume` with a `BufferSplineInput`: each coordinate is
    /// sampled over the whole volume when a point first needs it.
    fn spline_volume(
        &self,
        ctx: &mut SamplerContext,
        spline: &SplineProgram,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        let base = ctx.slots.len();
        ctx.slots
            .resize_with(base + spline.coordinates.len(), Scratch::default);
        let len = out.len();
        for (i, value) in out.iter_mut().enumerate() {
            if !needed(mask, i) {
                continue;
            }
            *value = spline.sample(spline.root, &mut |slot| {
                let slot_index = base + slot as usize;
                if ctx.slots[slot_index].is_empty() {
                    let mut buffer = ctx.acquire(len);
                    let coordinate = spline.coordinates[slot as usize];
                    self.volume_masked(ctx, coordinate, &mut buffer, v, mask);
                    ctx.slots[slot_index] = buffer;
                }
                ctx.slots[slot_index][i]
            });
        }
        while ctx.slots.len() > base {
            #[allow(clippy::expect_used, reason = "one slot was pushed per function above")]
            let buffer = ctx.slots.pop().expect("slot");
            ctx.release(buffer);
        }
    }

    /// `UpscaleFunction.Sampler.sampleVolume` (`interpolate_linear` on every axis); only the points of `mask` (if any) must be
    /// right.
    fn interpolated_volume(
        &self,
        ctx: &mut SamplerContext,
        cell: &InterpolationCell,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        let (xz, y) = (cell.size_xz, cell.size_y);
        let linear = |cell_size| UpscaleAxis {
            mode: UpscaleMode::InterpolateLinear,
            cell_size,
        };
        let plans = (
            linear(xz).plan(v.min_x, v.size_x, v.step_x),
            linear(y).plan(v.min_y, v.size_y, v.step_y),
            linear(xz).plan(v.min_z, v.size_z, v.step_z),
        );
        let (Some(px), Some(py), Some(pz)) = plans else {
            // `sampleAndUpscaleFallback`: every block, then the volume's points.
            let blocks = DensityVolume::new(
                (v.size_x - 1) * v.step_x + 1,
                (v.size_y - 1) * v.step_y + 1,
                (v.size_z - 1) * v.step_z + 1,
                v.min_x,
                v.min_y,
                v.min_z,
            );
            let mut buffer = ctx.acquire(blocks.len());
            self.interpolated_volume(ctx, cell, &mut buffer, &blocks, None);
            for z in 0..v.size_z {
                for x in 0..v.size_x {
                    for y in 0..v.size_y {
                        out[v.index(x, y, z)] =
                            buffer[blocks.index(x * v.step_x, y * v.step_y, z * v.step_z)];
                    }
                }
            }
            ctx.release(buffer);
            return;
        };
        let aligned = [px.exactly_aligned, py.exactly_aligned, pz.exactly_aligned];
        if aligned == [true; 3] {
            self.volume_masked(ctx, cell.input, out, v, mask);
        } else if aligned == [false; 3] && v.step_x == 1 && v.step_y == 1 && v.step_z == 1 {
            // Linear on every axis with the function's own cell sizes.
            self.interpolate_block_step(ctx, cell, out, v, mask);
        } else {
            // An aligned axis turns `nearest_neighbor` (cell size 1), which changes the
            // arithmetic of the others (`fillCellZy`); or the cells are counted in volume steps.
            self.sample_and_upscale(ctx, cell.input, [px, py, pz], out, v);
        }
    }

    /// `InterpolatedFunction.Sampler.sampleWithBlockStep`: samples the cell corners covering
    /// the volume, then fills each cell. With a mask, only the cells holding a needed point are
    /// filled and only their corners are asked of the input.
    fn interpolate_block_step(
        &self,
        ctx: &mut SamplerContext,
        cell: &InterpolationCell,
        out: &mut [f32],
        v: &DensityVolume,
        mask: Mask<'_>,
    ) {
        let (xz, cy) = (cell.size_xz, cell.size_y);
        let min_cell_x = floor_div(v.min_x, xz);
        let min_cell_y = floor_div(v.min_y, cy);
        let min_cell_z = floor_div(v.min_z, xz);
        let max_cell_x = floor_div(v.max_x(), xz);
        let max_cell_y = floor_div(v.max_y(), cy);
        let max_cell_z = floor_div(v.max_z(), xz);
        let count_x = max_cell_x - min_cell_x + 1;
        let count_y = max_cell_y - min_cell_y + 1;
        let count_z = max_cell_z - min_cell_z + 1;
        let extra = |max: i32, size: i32, count: i32| {
            if floor_mod(max, size) == 0 {
                count
            } else {
                count + 1
            }
        };
        let cells = DensityVolume::with_step(
            extra(v.max_x(), xz, count_x),
            extra(v.max_y(), cy, count_y),
            extra(v.max_z(), xz, count_z),
            min_cell_x * xz,
            min_cell_y * cy,
            min_cell_z * xz,
            xz,
            cy,
            xz,
        );
        let cell_index = |x: i32, y: i32, z: i32| jcast::index((z * count_x + x) * count_y + y);
        // Per cell: whether it holds a needed point (`None`: every cell does).
        let needed =
            mask.and_then(|mask| ctx.cell_mask(mask, v, &cells, [count_x, count_y, count_z]));
        let mut corners = ctx.acquire(cells.len());
        // A chunk with a blender bound samples values other chunks would not: it shares none.
        let shared = ctx
            .corners
            .as_ref()
            .filter(|_| ctx.blender.is_none())
            .and_then(|cache| cache.slot(self, cell, &cells));
        match &needed {
            None if shared.is_some() => {
                self.shared_corners(ctx, cell.input, shared, &mut corners, &cells, None);
            }
            None => self.volume(ctx, cell.input, &mut corners, &cells),
            Some(needed) if !needed.contains(&true) => {
                // Nothing to fill; the input is still sampled if someone else may read what
                // it leaves in its cache cells.
                if !self.skippable[cell.input as usize] {
                    self.volume(ctx, cell.input, &mut corners, &cells);
                }
                ctx.release(corners);
                return;
            }
            Some(needed) => {
                let mut corner_mask = vec![false; cells.len()];
                for cell_z in 0..count_z {
                    let next_z = (cell_z + 1).min(cells.size_z - 1);
                    for cell_x in 0..count_x {
                        let next_x = (cell_x + 1).min(cells.size_x - 1);
                        for cell_y in 0..count_y {
                            if !needed[cell_index(cell_x, cell_y, cell_z)] {
                                continue;
                            }
                            let next_y = (cell_y + 1).min(cells.size_y - 1);
                            for (x, z) in [
                                (cell_x, cell_z),
                                (next_x, cell_z),
                                (cell_x, next_z),
                                (next_x, next_z),
                            ] {
                                corner_mask[cells.index(x, cell_y, z)] = true;
                                corner_mask[cells.index(x, next_y, z)] = true;
                            }
                        }
                    }
                }
                if shared.is_some() {
                    self.shared_corners(
                        ctx,
                        cell.input,
                        shared,
                        &mut corners,
                        &cells,
                        Some(&corner_mask),
                    );
                } else {
                    self.volume_masked(ctx, cell.input, &mut corners, &cells, Some(&corner_mask));
                }
            }
        }
        // Every cell whole and of 4 × 8 × 4 blocks: their own fill, chosen once.
        let full = full_cells(cell, v, &cells);
        for cell_z in 0..count_z {
            let next_z = (cell_z + 1).min(cells.size_z - 1);
            for cell_x in 0..count_x {
                let next_x = (cell_x + 1).min(cells.size_x - 1);
                let mut v000 = corners[cells.index(cell_x, 0, cell_z)];
                let mut v100 = corners[cells.index(next_x, 0, cell_z)];
                let mut v001 = corners[cells.index(cell_x, 0, next_z)];
                let mut v101 = corners[cells.index(next_x, 0, next_z)];
                for cell_y in 0..count_y {
                    let next_y = (cell_y + 1).min(cells.size_y - 1);
                    let v010 = corners[cells.index(cell_x, next_y, cell_z)];
                    let v110 = corners[cells.index(next_x, next_y, cell_z)];
                    let v011 = corners[cells.index(cell_x, next_y, next_z)];
                    let v111 = corners[cells.index(next_x, next_y, next_z)];
                    if needed
                        .as_ref()
                        .is_none_or(|needed| needed[cell_index(cell_x, cell_y, cell_z)])
                    {
                        let at = [cell_x, cell_y, cell_z];
                        let corners = [v000, v100, v010, v110, v001, v101, v011, v111];
                        match &full {
                            Some(alphas) => {
                                fill_full_cell(cell, alphas, out, v, &cells, at, corners);
                            }
                            None => fill_cell(cell, out, v, &cells, at, corners),
                        }
                    }
                    v000 = v010;
                    v100 = v110;
                    v001 = v011;
                    v101 = v111;
                }
            }
        }
        ctx.release(corners);
    }
}

impl Program {
    /// The corners `cells` of an interpolation of `input` at the points of `needed` (all
    /// without): from the context's corner cache where a neighbour sampled them, else sampled
    /// (over the smallest box of `cells` holding them), adding those on chunk borders to it.
    fn shared_corners(
        &self,
        ctx: &mut SamplerContext,
        input: OpIndex,
        slot: Option<u32>,
        corners: &mut [f32],
        cells: &DensityVolume,
        needed: Option<&[bool]>,
    ) {
        let (Some(slot), Some(cache)) = (slot, ctx.corners.clone()) else {
            return;
        };
        let rows = jcast::index(cells.size_y);
        let mut missing = vec![false; cells.len()];
        // The box of the missing corners: lowest and highest X, Y and Z.
        let (mut low, mut high) = ([i32::MAX; 3], [i32::MIN; 3]);
        let mut count = 0;
        {
            let kept = cache.lock();
            for z in 0..cells.size_z {
                for x in 0..cells.size_x {
                    let (block_x, block_z) = (cells.block_x(x), cells.block_z(z));
                    let column = on_border(block_x, block_z)
                        .then(|| kept.columns.get(&(slot, block_x, block_z, cells.step_y)))
                        .flatten();
                    let start = cells.index(x, 0, z);
                    for (y, block_y) in (0..rows).zip(0_i32..) {
                        let i = start + y;
                        if needed.is_some_and(|needed| !needed[i]) {
                            continue;
                        }
                        let row = column.and_then(|c| {
                            let row = (cells.block_y(block_y) - c.min_y) / cells.step_y;
                            usize::try_from(row)
                                .ok()
                                .filter(|&r| c.known.get(r) == Some(&true))
                        });
                        if let (Some(row), Some(column)) = (row, column) {
                            corners[i] = column.values[row];
                        } else {
                            missing[i] = true;
                            count += 1;
                            low = [low[0].min(x), low[1].min(block_y), low[2].min(z)];
                            high = [high[0].max(x), high[1].max(block_y), high[2].max(z)];
                        }
                    }
                }
            }
        }
        if count == 0 {
            return;
        }
        let sub = DensityVolume::with_step(
            high[0] - low[0] + 1,
            high[1] - low[1] + 1,
            high[2] - low[2] + 1,
            cells.block_x(low[0]),
            cells.block_y(low[1]),
            cells.block_z(low[2]),
            cells.step_x,
            cells.step_y,
            cells.step_z,
        );
        let at = |x: i32, y: i32, z: i32| cells.index(x + low[0], y + low[1], z + low[2]);
        let mut fresh = ctx.acquire(sub.len());
        if count == sub.len() {
            self.volume(ctx, input, &mut fresh, &sub);
        } else {
            let mut mask = vec![false; sub.len()];
            for z in 0..sub.size_z {
                for x in 0..sub.size_x {
                    for y in 0..sub.size_y {
                        mask[sub.index(x, y, z)] = missing[at(x, y, z)];
                    }
                }
            }
            self.volume_masked(ctx, input, &mut fresh, &sub, Some(&mask));
        }
        let mut kept = cache.lock();
        let kept = &mut *kept;
        for z in 0..sub.size_z {
            for x in 0..sub.size_x {
                let (block_x, block_z) = (sub.block_x(x), sub.block_z(z));
                for y in 0..sub.size_y {
                    let i = at(x, y, z);
                    if missing[i] {
                        corners[i] = fresh[sub.index(x, y, z)];
                    }
                }
                if !on_border(block_x, block_z) || !(0..sub.size_y).any(|y| missing[at(x, y, z)]) {
                    continue;
                }
                let key = (slot, block_x, block_z, sub.step_y);
                let column = kept.columns.entry(key).or_insert_with(|| {
                    kept.order.push_back(key);
                    CornerColumn {
                        min_y: sub.min_y,
                        values: Vec::new(),
                        known: Vec::new(),
                    }
                });
                if sub.min_y < column.min_y {
                    // Rows below the kept ones: move those up.
                    let shift = jcast::index((column.min_y - sub.min_y) / sub.step_y);
                    column.values.splice(0..0, std::iter::repeat_n(0.0, shift));
                    column.known.splice(0..0, std::iter::repeat_n(false, shift));
                    column.min_y = sub.min_y;
                }
                let first = jcast::index((sub.min_y - column.min_y) / sub.step_y);
                let end = first + jcast::index(sub.size_y);
                if end > column.values.len() {
                    column.values.resize(end, 0.0);
                    column.known.resize(end, false);
                }
                for y in 0..sub.size_y {
                    if missing[at(x, y, z)] {
                        column.values[first + jcast::index(y)] = fresh[sub.index(x, y, z)];
                        column.known[first + jcast::index(y)] = true;
                    }
                }
            }
        }
        while kept.columns.len() > cache.capacity {
            let Some(oldest) = kept.order.pop_front() else {
                break;
            };
            kept.columns.remove(&oldest);
        }
        ctx.release(fresh);
    }
}

/// `RoundFunction.Sampler.apply(input, multiple)`.
#[inline]
pub(super) fn round_multiple(
    mode: super::super::function::RoundMode,
    input: f32,
    multiple: f32,
) -> f32 {
    if multiple == 0.0 {
        input
    } else {
        mode.round_to_integer(input / multiple) * multiple
    }
}
