//! `UpscaleFunction` (26.4): an axis-wise upscale of a function sampled on a coarser grid, with
//! its modes, coefficient tables (`Upscaler.Coefficients`) and axis plans
//! (`UpscaleFunction.Axis.planUpsample`).
//!
//! `interpolate_linear` on every axis with the same X and Z cell size (all of Vanilla's data)
//! compiles to the specialised [`super::Op::Interpolated`]; every other combination runs the
//! general port in `exec::upscale`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "cell sizes are in 1..=64 and positions within a cell in 0..cell size: exact as f32, never negative"
)]

use crate::interval::Interval;
use hybrid_base::math::floor_div;

/// `UpscaleFunction.Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpscaleMode {
    NearestNeighbor,
    InterpolateLinear,
    InterpolateCosine,
    InterpolateCubic,
    BSplineCubic,
}

impl UpscaleMode {
    /// `Mode.CODEC` by serialized name.
    pub(crate) fn by_name(name: &str) -> Option<Self> {
        Some(match name {
            "nearest_neighbor" => Self::NearestNeighbor,
            "interpolate_linear" => Self::InterpolateLinear,
            "interpolate_cosine" => Self::InterpolateCosine,
            "interpolate_cubic" => Self::InterpolateCubic,
            "b_spline_cubic" => Self::BSplineCubic,
            _ => return None,
        })
    }

    /// `samplesBefore`.
    pub(crate) const fn samples_before(self) -> i32 {
        match self {
            Self::NearestNeighbor | Self::InterpolateLinear | Self::InterpolateCosine => 0,
            Self::InterpolateCubic | Self::BSplineCubic => 1,
        }
    }

    /// `samplesAfter`.
    pub(crate) const fn samples_after(self) -> i32 {
        match self {
            Self::NearestNeighbor => 0,
            Self::InterpolateLinear | Self::InterpolateCosine => 1,
            Self::InterpolateCubic | Self::BSplineCubic => 2,
        }
    }

    /// `exactValueOnVertex`.
    pub(crate) const fn exact_on_vertex(self) -> bool {
        !matches!(self, Self::BSplineCubic)
    }

    /// `sampleCount()`.
    pub(crate) const fn sample_count(self) -> i32 {
        self.samples_before() + 1 + self.samples_after()
    }
}

/// `UpscaleFunction.Axis`: a mode and a cell size (1..=64).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UpscaleAxis {
    pub mode: UpscaleMode,
    pub cell_size: i32,
}

/// `Upscaler.Coefficients`: up to four weights of consecutive samples.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Coefficients {
    Nearest,
    Linear(f32, f32),
    Cubic(f32, f32, f32, f32),
}

impl Coefficients {
    /// `Coefficients.compute(mode, alpha)`.
    pub(crate) fn compute(mode: UpscaleMode, alpha: f32) -> Self {
        let cube = |x: f32| x * x * x;
        let square = |x: f32| x * x;
        match mode {
            UpscaleMode::NearestNeighbor => Self::Nearest,
            UpscaleMode::InterpolateLinear => Self::Linear(1.0 - alpha, alpha),
            UpscaleMode::InterpolateCosine => {
                // `Ease.inOutSine`: `-(Mth.cos((float) Math.PI * x) - 1) / 2`.
                let eased = -(hybrid_base::math::cos(f64::from(std::f32::consts::PI * alpha))
                    - 1.0)
                    / 2.0;
                Self::Linear(1.0 - eased, eased)
            }
            UpscaleMode::InterpolateCubic => Self::Cubic(
                -0.5 * cube(alpha) + square(alpha) - 0.5 * alpha,
                1.5 * cube(alpha) - 2.5 * square(alpha) + 1.0,
                -1.5 * cube(alpha) + 2.0 * square(alpha) + 0.5 * alpha,
                0.5 * cube(alpha) - 0.5 * square(alpha),
            ),
            UpscaleMode::BSplineCubic => Self::Cubic(
                cube(1.0 - alpha) / 6.0,
                (3.0 * cube(alpha) - 6.0 * square(alpha) + 4.0) / 6.0,
                (-3.0 * cube(alpha) + 3.0 * square(alpha) + 3.0 * alpha + 1.0) / 6.0,
                cube(alpha) / 6.0,
            ),
        }
    }

    /// `Coefficients.computeTable(cellSize, mode)`: one entry per position in a cell.
    pub(crate) fn table(cell_size: i32, mode: UpscaleMode) -> Vec<Self> {
        (0..cell_size)
            .map(|i| Self::compute(mode, i as f32 / cell_size as f32))
            .collect()
    }

    /// `multiply(samples, startIndex, stride)`.
    #[inline]
    pub(crate) fn multiply(self, samples: &[f32], start: usize, stride: usize) -> f32 {
        match self {
            Self::Nearest => samples[start],
            Self::Linear(c1, c2) => c1 * samples[start] + c2 * samples[start + stride],
            Self::Cubic(c1, c2, c3, c4) => {
                c1 * samples[start]
                    + c2 * samples[start + stride]
                    + c3 * samples[start + 2 * stride]
                    + c4 * samples[start + 3 * stride]
            }
        }
    }

    /// `asArray()`.
    fn weights(self) -> Vec<f32> {
        match self {
            Self::Nearest => vec![1.0],
            Self::Linear(c1, c2) => vec![c1, c2],
            Self::Cubic(c1, c2, c3, c4) => vec![c1, c2, c3, c4],
        }
    }

    /// `modifyRange(input)`.
    fn modify_range(self, input: Interval) -> Interval {
        self.weights()
            .into_iter()
            .fold(Interval::of_exact(0.0), |sum, c| {
                sum + Interval::of_exact(c) * input
            })
    }
}

impl UpscaleAxis {
    /// `Axis.modifyRange`.
    pub(crate) fn modify_range(self, input: Interval) -> Interval {
        let ranges: Vec<Interval> = Coefficients::table(self.cell_size, self.mode)
            .into_iter()
            .map(|c| c.modify_range(input))
            .collect();
        Interval::encapsulating(&ranges)
    }

    /// `Axis.planUpsample(outputMinBlock, outputSize, outputStepBlocks)`; `None` where Vanilla
    /// falls back to upscaling every block.
    pub(crate) fn plan(self, min_block: i32, size: i32, mut step: i32) -> Option<AxisPlan> {
        let cell = self.cell_size;
        if size == 1 {
            step = cell;
        }
        let max_block = min_block + (size - 1) * step;
        let min_aligned = min_block % cell == 0;
        let max_aligned = max_block % cell == 0;
        if step % cell == 0 && min_aligned && self.mode.exact_on_vertex() {
            return Some(AxisPlan {
                mode: UpscaleMode::NearestNeighbor,
                exactly_aligned: true,
                cell_sample_count: size,
                cell_sample_min_block: min_block,
                cell_sample_step: step,
                cell_output_count: size,
                min_cell_output: 0,
                cell_size: 1,
            });
        }
        if cell % step != 0 {
            return None;
        }
        let min_cell = floor_div(min_block, cell);
        let max_cell = floor_div(max_block, cell);
        let min_sample_cell = min_cell - self.mode.samples_before();
        let max_sample_cell = max_cell
            + (self.mode.samples_after() - i32::from(self.mode.exact_on_vertex() && max_aligned))
                .max(0);
        let relative = min_cell * cell - min_block;
        let (min_cell_output, cell_size_output) = if step != 1 && size != 1 {
            if relative % step != 0 {
                return None;
            }
            (relative / step, cell / step)
        } else {
            (relative, cell)
        };
        Some(AxisPlan {
            mode: self.mode,
            exactly_aligned: false,
            cell_sample_count: max_sample_cell - min_sample_cell + 1,
            cell_sample_min_block: min_sample_cell * cell,
            cell_sample_step: cell,
            cell_output_count: max_cell - min_cell + 1,
            min_cell_output,
            cell_size: cell_size_output,
        })
    }
}

/// `Upscaler.AxisPlan`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AxisPlan {
    pub mode: UpscaleMode,
    pub exactly_aligned: bool,
    pub cell_sample_count: i32,
    pub cell_sample_min_block: i32,
    pub cell_sample_step: i32,
    pub cell_output_count: i32,
    pub min_cell_output: i32,
    pub cell_size: i32,
}

/// `PolymorphicUpscaler`: the sample layout and coefficient tables of one combination of modes
/// and cell sizes.
#[derive(Clone, Debug)]
pub(crate) struct Upscaler {
    pub modes: [UpscaleMode; 3],
    pub counts: [i32; 3],
    /// `sampleStrideX`, `sampleStrideY` (1), `sampleStrideZ` of the local sample buffer.
    pub stride_x: usize,
    pub stride_z: usize,
    pub cell_sizes: [i32; 3],
    pub cell_size_y_inv: f32,
    pub cell_size_z_inv: f32,
    pub tables: [Vec<Coefficients>; 3],
}

impl Upscaler {
    /// `new PolymorphicUpscaler(parameters)` for modes and cell sizes in X, Y, Z order.
    pub(crate) fn new(modes: [UpscaleMode; 3], cell_sizes: [i32; 3]) -> Self {
        let counts = modes.map(UpscaleMode::sample_count);
        Self {
            modes,
            counts,
            stride_x: (counts[2] * counts[1]) as usize,
            stride_z: counts[1] as usize,
            cell_sizes,
            cell_size_y_inv: 1.0 / cell_sizes[1] as f32,
            cell_size_z_inv: 1.0 / cell_sizes[2] as f32,
            tables: [
                Coefficients::table(cell_sizes[0], modes[0]),
                Coefficients::table(cell_sizes[1], modes[1]),
                Coefficients::table(cell_sizes[2], modes[2]),
            ],
        }
    }

    /// Number of samples one cell reads.
    pub(crate) fn sample_len(&self) -> usize {
        (self.counts[0] * self.counts[1] * self.counts[2]) as usize
    }

    /// `upscaleValue(xInCell, yInCell, zInCell, cellBuffer)`: `cell` in Vanilla's buffer order
    /// (Y fastest, then Z, then X).
    pub(crate) fn value(&self, [x, y, z]: [i32; 3], cell: &[f32]) -> f32 {
        let mut samples_x = [0.0_f32; 16];
        let (table_x, table_z) = (&self.tables[0][x as usize], &self.tables[2][z as usize]);
        for (i, sample) in samples_x.iter_mut().enumerate().take(self.stride_x) {
            *sample = table_x.multiply(cell, i, self.stride_x);
        }
        let mut samples_z = [0.0_f32; 4];
        for (i, sample) in samples_z.iter_mut().enumerate().take(self.stride_z) {
            *sample = table_z.multiply(&samples_x, i, self.stride_z);
        }
        self.tables[1][y as usize].multiply(&samples_z, 0, 1)
    }

    /// `fillCell` + `fillCellZy` + `fillCellY`: writes the part of one cell inside the output
    /// volume (`out` indexed by `index(x, y, z)`) from `samples` (Vanilla's buffer order).
    #[allow(clippy::too_many_arguments, reason = "mirrors Vanilla's fillCell")]
    pub(crate) fn fill_cell(
        &self,
        out: &mut [f32],
        index: &dyn Fn(i32, i32, i32) -> usize,
        size: [i32; 3],
        [cell_x, cell_y, cell_z]: [i32; 3],
        samples: &[f32],
        scratch_x: &mut [f32],
        scratch_z: &mut [f32],
    ) {
        let [sx, sy, sz] = self.cell_sizes;
        let x0 = if sx == 1 { 0 } else { 0.max(-cell_x) };
        let y0 = if sy == 1 { 0 } else { 0.max(-cell_y) };
        let z0 = if sz == 1 { 0 } else { 0.max(-cell_z) };
        let x1 = if sx == 1 {
            0
        } else {
            sx.min(size[0] - cell_x) - 1
        };
        let y1 = if sy == 1 {
            0
        } else {
            sy.min(size[1] - cell_y) - 1
        };
        let z1 = if sz == 1 {
            0
        } else {
            sz.min(size[2] - cell_z) - 1
        };
        for x in x0..=x1 {
            let coefficients = self.tables[0][x as usize];
            for (i, slot) in scratch_x[..self.stride_x].iter_mut().enumerate() {
                *slot = coefficients.multiply(samples, i, self.stride_x);
            }
            for z in z0..=z1 {
                if self.modes[2] == UpscaleMode::InterpolateLinear
                    && self.modes[1] == UpscaleMode::NearestNeighbor
                {
                    let (v0, v1) = (scratch_x[0], scratch_x[1]);
                    let step = (v1 - v0) * self.cell_size_z_inv;
                    scratch_z[0] = v0 + step * z as f32;
                } else {
                    let coefficients = self.tables[2][z as usize];
                    for (i, slot) in scratch_z[..self.stride_z].iter_mut().enumerate() {
                        *slot = coefficients.multiply(scratch_x, i, self.stride_z);
                    }
                }
                for y in y0..=y1 {
                    let value = match self.modes[1] {
                        UpscaleMode::NearestNeighbor => scratch_z[0],
                        UpscaleMode::InterpolateLinear => {
                            let (v0, v1) = (scratch_z[0], scratch_z[1]);
                            v0 + (v1 - v0) * self.cell_size_y_inv * y as f32
                        }
                        _ => self.tables[1][y as usize].multiply(scratch_z, 0, 1),
                    };
                    out[index(cell_x + x, cell_y + y, cell_z + z)] = value;
                }
            }
        }
    }
}
