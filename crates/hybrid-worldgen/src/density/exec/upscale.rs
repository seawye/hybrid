//! The general `UpscaleFunction` samplers (every mode combination other than the specialised
//! [`Op::Interpolated`](super::super::Op::Interpolated)) and `DomainWarpFunction`'s samplers.

use super::super::program::{DomainWarp, OpIndex, Program, UpscaleSpec};
use super::super::upscale::Upscaler;
use super::SamplerContext;
use crate::volume::DensityVolume;
use hybrid_base::math::{f2i, floor_div, floor_mod};

impl Program {
    /// `UpscaleFunction.NearestNeighborSampler.sampleValue` / `Sampler.sampleValue`.
    pub(super) fn upscale_value(
        &self,
        ctx: &mut SamplerContext,
        spec: &UpscaleSpec,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        let [ax, ay, az] = spec.axes;
        if spec.nearest {
            return self.value(
                ctx,
                spec.input,
                floor_div(x, ax.cell_size) * ax.cell_size,
                floor_div(y, ay.cell_size) * ay.cell_size,
                floor_div(z, az.cell_size) * az.cell_size,
            );
        }
        let in_cell = [
            floor_mod(x, ax.cell_size),
            floor_mod(y, ay.cell_size),
            floor_mod(z, az.cell_size),
        ];
        if spec
            .axes
            .iter()
            .zip(in_cell)
            .all(|(a, i)| i == 0 && a.mode.exact_on_vertex())
        {
            return self.value(ctx, spec.input, x, y, z);
        }
        let volume = DensityVolume::with_step(
            ax.mode.sample_count(),
            ay.mode.sample_count(),
            az.mode.sample_count(),
            x - in_cell[0] - ax.mode.samples_before() * ax.cell_size,
            y - in_cell[1] - ay.mode.samples_before() * ay.cell_size,
            z - in_cell[2] - az.mode.samples_before() * az.cell_size,
            ax.cell_size,
            ay.cell_size,
            az.cell_size,
        );
        let mut buffer = vec![0.0; volume.len()];
        self.volume(ctx, spec.input, &mut buffer, &volume);
        spec.upscaler
            .value(in_cell, &volume.to_vanilla_order(&buffer))
    }

    /// `UpscaleFunction.NearestNeighborSampler.sampleVolume` / `Sampler.sampleVolume`.
    pub(super) fn upscale_volume(
        &self,
        ctx: &mut SamplerContext,
        spec: &UpscaleSpec,
        out: &mut [f32],
        v: &DensityVolume,
    ) {
        if spec.nearest {
            self.nearest_volume(ctx, spec, out, v);
            return;
        }
        let [ax, ay, az] = spec.axes;
        let plans = (
            ax.plan(v.min_x, v.size_x, v.step_x),
            ay.plan(v.min_y, v.size_y, v.step_y),
            az.plan(v.min_z, v.size_z, v.step_z),
        );
        if let (Some(px), Some(py), Some(pz)) = plans {
            self.sample_and_upscale(ctx, spec.input, [px, py, pz], out, v);
            return;
        }
        // `sampleAndUpscaleFallback`: every block, then the volume's points.
        let blocks = DensityVolume::new(
            (v.size_x - 1) * v.step_x + 1,
            (v.size_y - 1) * v.step_y + 1,
            (v.size_z - 1) * v.step_z + 1,
            v.min_x,
            v.min_y,
            v.min_z,
        );
        let plan = |a: super::super::upscale::UpscaleAxis, min, size| a.plan(min, size, 1);
        let (Some(px), Some(py), Some(pz)) = (
            plan(ax, blocks.min_x, blocks.size_x),
            plan(ay, blocks.min_y, blocks.size_y),
            plan(az, blocks.min_z, blocks.size_z),
        ) else {
            unreachable!("a block step divides every cell size");
        };
        let mut buffer = vec![0.0; blocks.len()];
        self.sample_and_upscale(ctx, spec.input, [px, py, pz], &mut buffer, &blocks);
        for z in 0..v.size_z {
            for x in 0..v.size_x {
                for y in 0..v.size_y {
                    out[v.index(x, y, z)] =
                        buffer[blocks.index(x * v.step_x, y * v.step_y, z * v.step_z)];
                }
            }
        }
    }

    /// `Sampler.sampleAndUpscale` with `Upscaler.upscale` (`PolymorphicUpscaler.doUpscale`).
    #[allow(
        clippy::cast_sign_loss,
        reason = "offsets within a cell: in 0..cell size, never negative"
    )]
    pub(super) fn sample_and_upscale(
        &self,
        ctx: &mut SamplerContext,
        input: OpIndex,
        plans: [super::super::upscale::AxisPlan; 3],
        out: &mut [f32],
        v: &DensityVolume,
    ) {
        let [px, py, pz] = plans;
        if px.exactly_aligned && py.exactly_aligned && pz.exactly_aligned {
            self.volume(ctx, input, out, v);
            return;
        }
        let cells = DensityVolume::with_step(
            px.cell_sample_count,
            py.cell_sample_count,
            pz.cell_sample_count,
            px.cell_sample_min_block,
            py.cell_sample_min_block,
            pz.cell_sample_min_block,
            px.cell_sample_step,
            py.cell_sample_step,
            pz.cell_sample_step,
        );
        let mut cell_buffer = vec![0.0; cells.len()];
        self.volume(ctx, input, &mut cell_buffer, &cells);
        let upscaler = Upscaler::new(
            [px.mode, py.mode, pz.mode],
            [px.cell_size, py.cell_size, pz.cell_size],
        );
        let [cx, cy, cz] = upscaler.counts;
        let mut samples = vec![0.0; upscaler.sample_len()];
        let mut scratch_x = vec![0.0; upscaler.stride_x];
        let mut scratch_z = vec![0.0; upscaler.stride_z];
        let index = |x, y, z| v.index(x, y, z);
        for cell_z in 0..pz.cell_output_count {
            let out_z = pz.min_cell_output + cell_z * upscaler.cell_sizes[2];
            for cell_x in 0..px.cell_output_count {
                let out_x = px.min_cell_output + cell_x * upscaler.cell_sizes[0];
                for cell_y in 0..py.cell_output_count {
                    let out_y = py.min_cell_output + cell_y * upscaler.cell_sizes[1];
                    for ox in 0..cx {
                        let sx = (cell_x + ox).min(cells.size_x - 1);
                        for oz in 0..cz {
                            let sz = (cell_z + oz).min(cells.size_z - 1);
                            for oy in 0..cy {
                                let sy = (cell_y + oy).min(cells.size_y - 1);
                                let i = ox as usize * upscaler.stride_x
                                    + oy as usize
                                    + oz as usize * upscaler.stride_z;
                                samples[i] = cell_buffer[cells.index(sx, sy, sz)];
                            }
                        }
                    }
                    upscaler.fill_cell(
                        out,
                        &index,
                        [v.size_x, v.size_y, v.size_z],
                        [out_x, out_y, out_z],
                        &samples,
                        &mut scratch_x,
                        &mut scratch_z,
                    );
                }
            }
        }
    }

    /// `NearestNeighborSampler.sampleVolume`.
    fn nearest_volume(
        &self,
        ctx: &mut SamplerContext,
        spec: &UpscaleSpec,
        out: &mut [f32],
        v: &DensityVolume,
    ) {
        let [cx, cy, cz] = spec.axes.map(|a| a.cell_size);
        let fits = |size: i32, step: i32, min: i32, cell: i32| {
            (size == 1 || step % cell == 0) && floor_mod(min, cell) == 0
        };
        if fits(v.size_x, v.step_x, v.min_x, cx)
            && fits(v.size_y, v.step_y, v.min_y, cy)
            && fits(v.size_z, v.step_z, v.min_z, cz)
        {
            self.volume(ctx, spec.input, out, v);
            return;
        }
        let (min_x, min_y, min_z) = (
            floor_div(v.min_x, cx),
            floor_div(v.min_y, cy),
            floor_div(v.min_z, cz),
        );
        let cells = DensityVolume::with_step(
            floor_div(v.block_x(v.size_x - 1), cx) - min_x + 1,
            floor_div(v.block_y(v.size_y - 1), cy) - min_y + 1,
            floor_div(v.block_z(v.size_z - 1), cz) - min_z + 1,
            min_x * cx,
            min_y * cy,
            min_z * cz,
            cx,
            cy,
            cz,
        );
        let mut cell_buffer = vec![0.0; cells.len()];
        self.volume(ctx, spec.input, &mut cell_buffer, &cells);
        for z in 0..v.size_z {
            let cell_z = floor_div(v.block_z(z), cz) - min_z;
            for x in 0..v.size_x {
                let cell_x = floor_div(v.block_x(x), cx) - min_x;
                for y in 0..v.size_y {
                    let cell_y = floor_div(v.block_y(y), cy) - min_y;
                    out[v.index(x, y, z)] = cell_buffer[cells.index(cell_x, cell_y, cell_z)];
                }
            }
        }
    }

    /// `DomainWarpFunction`'s samplers, one value.
    pub(super) fn domain_warp_value(
        &self,
        ctx: &mut SamplerContext,
        warp: &DomainWarp,
        x: i32,
        y: i32,
        z: i32,
    ) -> f32 {
        match *warp {
            DomainWarp::Const { input, offset } => {
                self.value(ctx, input, x + offset[0], y + offset[1], z + offset[2])
            }
            DomainWarp::FlatXz {
                input,
                x: ox,
                z: oz,
            } => {
                let dx = f2i(self.value(ctx, ox, x, y, z));
                let dz = f2i(self.value(ctx, oz, x, y, z));
                self.value(ctx, input, x + dx, 0, z + dz)
            }
            DomainWarp::General {
                input,
                x: ox,
                y: oy,
                z: oz,
            } => {
                let dx = f2i(self.value(ctx, ox, x, y, z));
                let dy = f2i(self.value(ctx, oy, x, y, z));
                let dz = f2i(self.value(ctx, oz, x, y, z));
                self.value(ctx, input, x + dx, y + dy, z + dz)
            }
        }
    }

    /// `DomainWarpFunction`'s samplers over a volume.
    pub(super) fn domain_warp_volume(
        &self,
        ctx: &mut SamplerContext,
        warp: &DomainWarp,
        out: &mut [f32],
        v: &DensityVolume,
    ) {
        let (input, offsets, flat) = match *warp {
            DomainWarp::Const { input, offset } => {
                let shifted = DensityVolume::with_step(
                    v.size_x,
                    v.size_y,
                    v.size_z,
                    v.min_x + offset[0],
                    v.min_y + offset[1],
                    v.min_z + offset[2],
                    v.step_x,
                    v.step_y,
                    v.step_z,
                );
                self.volume(ctx, input, out, &shifted);
                return;
            }
            DomainWarp::FlatXz { input, x, z } => (input, [Some(x), None, Some(z)], true),
            DomainWarp::General { input, x, y, z } => (input, [Some(x), Some(y), Some(z)], false),
        };
        let len = v.len();
        let mut coordinates = vec![[0_i32; 3]; len];
        let mut low = [i32::MAX; 3];
        let mut high = [i32::MIN; 3];
        let mut buffer = vec![0.0; len];
        for (axis, offset) in offsets.iter().enumerate() {
            let Some(offset) = *offset else {
                low[axis] = 0;
                high[axis] = 0;
                continue;
            };
            self.volume(ctx, offset, &mut buffer, v);
            for z in 0..v.size_z {
                for x in 0..v.size_x {
                    for y in 0..v.size_y {
                        let i = v.index(x, y, z);
                        let block = match axis {
                            0 => v.block_x(x),
                            1 => v.block_y(y),
                            _ => v.block_z(z),
                        };
                        let value = block + f2i(buffer[i]);
                        low[axis] = low[axis].min(value);
                        high[axis] = high[axis].max(value);
                        coordinates[i][axis] = value;
                    }
                }
            }
        }
        if naive(len, low, high) {
            for (i, c) in coordinates.iter().enumerate() {
                out[i] = self.value(ctx, input, c[0], if flat { 0 } else { c[1] }, c[2]);
            }
            return;
        }
        let inputs = DensityVolume::new(
            high[0] - low[0] + 1,
            high[1] - low[1] + 1,
            high[2] - low[2] + 1,
            low[0],
            low[1],
            low[2],
        );
        let mut values = vec![0.0; inputs.len()];
        self.volume(ctx, input, &mut values, &inputs);
        for (i, c) in coordinates.iter().enumerate() {
            out[i] = values[inputs.index(c[0] - low[0], c[1] - low[1], c[2] - low[2])];
        }
    }
}

/// `DomainWarpFunction.shouldSampleNaively`.
fn naive(len: usize, low: [i32; 3], high: [i32; 3]) -> bool {
    let size = |axis: usize| i64::from(high[axis]) - i64::from(low[axis]) + 1;
    match size(0)
        .checked_mul(size(1))
        .and_then(|xy| xy.checked_mul(size(2)))
    {
        Some(count) => {
            count > i64::from(i32::MAX)
                || count > i64::try_from(len).unwrap_or(i64::MAX).saturating_mul(16)
        }
        None => false,
    }
}
