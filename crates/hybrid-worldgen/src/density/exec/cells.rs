//! Filling the cells of `interpolated` volumes and finding the cells a mask needs.

use wide::f32x4;

use super::super::program::OpIndex;
use super::SamplerContext;
use crate::mth::{upscale_alpha, upscale_linear};
use crate::volume::DensityVolume;
use hybrid_base::jcast;
use hybrid_base::math::floor_div;

/// The parameters of an [`super::super::program::Op::Interpolated`].
pub(super) struct InterpolationCell {
    pub(super) input: OpIndex,
    pub(super) size_xz: i32,
    pub(super) size_y: i32,
    pub(super) size_y_inv: f32,
}

/// A branch mask being sampled ([`SamplerContext::enter_mask`]) and the cell masks built from
/// it so far.
#[derive(Debug)]
pub(super) struct MaskScope {
    /// Address and length of the mask: it is borrowed, so unchanged, while the scope lasts.
    key: (usize, usize),
    cells: Vec<CellMask>,
}

/// The cells of `cells` holding a point of a mask over `volume` ([`needed_cells`]).
#[derive(Debug)]
struct CellMask {
    volume: DensityVolume,
    cells: DensityVolume,
    needed: Option<Vec<bool>>,
}

fn mask_key(mask: &[bool]) -> (usize, usize) {
    (mask.as_ptr().addr(), mask.len())
}

impl SamplerContext {
    /// Marks `mask` as sampled from here until [`Self::leave_mask`]: interpolations on the same
    /// grid under it reduce it to cells once.
    pub(super) fn enter_mask(&mut self, mask: &[bool]) {
        self.mask_scopes.push(MaskScope {
            key: mask_key(mask),
            cells: Vec::new(),
        });
    }

    /// Ends the innermost [`Self::enter_mask`], with the cell masks built from it.
    pub(super) fn leave_mask(&mut self) {
        self.mask_scopes.pop();
    }

    /// [`needed_cells`], built once per grid while `mask` is an entered mask.
    pub(super) fn cell_mask(
        &mut self,
        mask: &[bool],
        v: &DensityVolume,
        cells: &DensityVolume,
        count: [i32; 3],
    ) -> Option<Vec<bool>> {
        let key = mask_key(mask);
        let Some(scope) = self.mask_scopes.iter_mut().rev().find(|s| s.key == key) else {
            return needed_cells(mask, v, cells, count);
        };
        if let Some(built) = scope
            .cells
            .iter()
            .find(|c| c.volume == *v && c.cells == *cells)
        {
            return built.needed.clone();
        }
        let needed = needed_cells(mask, v, cells, count);
        scope.cells.push(CellMask {
            volume: *v,
            cells: *cells,
            needed: needed.clone(),
        });
        needed
    }
}

/// Per cell of `cells` (`count` cells per axis, Y fastest): whether it holds a point of `mask`
/// over `v`, or `None` if every cell does.
fn needed_cells(
    mask: &[bool],
    v: &DensityVolume,
    cells: &DensityVolume,
    [count_x, count_y, count_z]: [i32; 3],
) -> Option<Vec<bool>> {
    let (xz, cy) = (cells.step_x, cells.step_y);
    let (min_cell_x, min_cell_z) = (floor_div(cells.min_x, xz), floor_div(cells.min_z, xz));
    let cell_index = |x: i32, y: i32, z: i32| jcast::index((z * count_x + x) * count_y + y);
    let mut needed = vec![false; jcast::index(count_x * count_y * count_z)];
    // The part of the volume's Y axis inside each cell row.
    let rows: Vec<(usize, usize)> = (0..count_y)
        .map(|cell_y| {
            let out_y = cells.block_y(cell_y) - v.min_y;
            let from = out_y.max(0);
            let to = (out_y + cy).min(v.size_y);
            (jcast::index(from), jcast::index(to.max(from)))
        })
        .collect();
    for z in 0..v.size_z {
        let cell_z = floor_div(v.block_z(z), xz) - min_cell_z;
        for x in 0..v.size_x {
            let cell_x = floor_div(v.block_x(x), xz) - min_cell_x;
            let start = v.index(x, 0, z);
            let column = &mask[start..start + jcast::index(v.size_y)];
            let cells = &mut needed[cell_index(cell_x, 0, cell_z)..][..jcast::index(count_y)];
            for (cell, &(from, to)) in cells.iter_mut().zip(&rows) {
                *cell |= match column[from..to].as_chunks::<8>() {
                    // A whole cell row at once (bytes of 0 or 1).
                    ([row], []) => u64::from_ne_bytes(row.map(u8::from)) != 0,
                    _ => column[from..to].contains(&true),
                };
            }
        }
    }
    (!needed.iter().all(|&n| n)).then_some(needed)
}

/// The X and Z coefficients of cells of 4 × 8 × 4 blocks, if every cell of `cells` lies whole
/// inside `v` with that size ([`fill_full_cell`]).
pub(super) fn full_cells(
    cell: &InterpolationCell,
    v: &DensityVolume,
    cells: &DensityVolume,
) -> Option<[f32; 4]> {
    let whole = |min: i32, size: i32, cell_min: i32, cell_size: i32| {
        min == cell_min && size % cell_size == 0
    };
    (cell.size_xz == 4
        && cell.size_y == 8
        && whole(v.min_x, v.size_x, cells.min_x, 4)
        && whole(v.min_y, v.size_y, cells.min_y, 8)
        && whole(v.min_z, v.size_z, cells.min_z, 4))
    .then(|| [0, 1, 2, 3].map(|i| upscale_alpha(i, 4)))
}

/// [`fill_cell`] of a cell of 4 × 8 × 4 blocks inside the volume ([`full_cells`] gave
/// `alphas`): the same values in the same order of operations, eight rows per column.
pub(super) fn fill_full_cell(
    cell: &InterpolationCell,
    alphas: &[f32; 4],
    out: &mut [f32],
    v: &DensityVolume,
    cells: &DensityVolume,
    [cell_x, cell_y, cell_z]: [i32; 3],
    [v000, v100, v010, v110, v001, v101, v011, v111]: [f32; 8],
) {
    let out_x = cells.block_x(cell_x) - v.min_x;
    let out_y = cells.block_y(cell_y) - v.min_y;
    let out_z = cells.block_z(cell_z) - v.min_z;
    let low = f32x4::new([0.0, 1.0, 2.0, 3.0]);
    let high = f32x4::new([4.0, 5.0, 6.0, 7.0]);
    for (x, &alpha_x) in (0..).zip(alphas) {
        let s00 = upscale_linear(alpha_x, v000, v100);
        let s10 = upscale_linear(alpha_x, v010, v110);
        let s01 = upscale_linear(alpha_x, v001, v101);
        let s11 = upscale_linear(alpha_x, v011, v111);
        for (z, &alpha_z) in (0..).zip(alphas) {
            let v0 = upscale_linear(alpha_z, s00, s01);
            let v1 = upscale_linear(alpha_z, s10, s11);
            let step = (v1 - v0) * cell.size_y_inv;
            let start = v.index(out_x + x, out_y, out_z + z);
            let (v0x4, stepx4) = (f32x4::splat(v0), f32x4::splat(step));
            let column = &mut out[start..start + 8];
            column[..4].copy_from_slice(&(v0x4 + stepx4 * low).to_array());
            column[4..].copy_from_slice(&(v0x4 + stepx4 * high).to_array());
        }
    }
}

/// `PolymorphicUpscaler.fillCell` for `interpolate_linear` on every axis: the part of one cell
/// inside the output volume, combined along X, then Z (`Coefficients.Linear.multiply`), then
/// stepped along Y (`v0 + valueStep * y`).
pub(super) fn fill_cell(
    cell: &InterpolationCell,
    out: &mut [f32],
    v: &DensityVolume,
    cells: &DensityVolume,
    [cell_x, cell_y, cell_z]: [i32; 3],
    [v000, v100, v010, v110, v001, v101, v011, v111]: [f32; 8],
) {
    let out_x = cells.block_x(cell_x) - v.min_x;
    let out_y = cells.block_y(cell_y) - v.min_y;
    let out_z = cells.block_z(cell_z) - v.min_z;
    let x0 = 0.max(-out_x);
    let y0 = 0.max(-out_y);
    let z0 = 0.max(-out_z);
    let x1 = cell.size_xz.min(v.size_x - out_x) - 1;
    let y1 = cell.size_y.min(v.size_y - out_y) - 1;
    let z1 = cell.size_xz.min(v.size_z - out_z) - 1;
    if y1 < y0 {
        return;
    }
    let rows = jcast::index(y1 - y0 + 1);
    // `coefficientsZ`, once per cell instead of once per column.
    let mut alphas_z = [0.0f32; 64];
    for z in z0..=z1 {
        alphas_z[jcast::index(z)] = upscale_alpha(z, cell.size_xz);
    }
    for x in x0..=x1 {
        let alpha_x = upscale_alpha(x, cell.size_xz);
        // Per (y, z) corner pair: combined along X.
        let s00 = upscale_linear(alpha_x, v000, v100);
        let s10 = upscale_linear(alpha_x, v010, v110);
        let s01 = upscale_linear(alpha_x, v001, v101);
        let s11 = upscale_linear(alpha_x, v011, v111);
        for z in z0..=z1 {
            let alpha_z = alphas_z[jcast::index(z)];
            let v0 = upscale_linear(alpha_z, s00, s01);
            let v1 = upscale_linear(alpha_z, s10, s11);
            let step = (v1 - v0) * cell.size_y_inv;
            let start = v.index(out_x + x, out_y + y0, out_z + z);
            fill_column(&mut out[start..start + rows], v0, step, y0);
        }
    }
}

/// `fillCellY` for `interpolate_linear`: `column[row] = v0 + step * (y0 + row)`, four rows at a
/// time. Each value is its own product and sum, so the lanes give the same bits as the scalar
/// loop.
#[inline(always)]
fn fill_column(column: &mut [f32], v0: f32, step: f32, y0: i32) {
    let (quads, tail) = column.as_chunks_mut::<4>();
    let first = jcast::i2f(y0);
    let (v0x4, stepx4) = (f32x4::splat(v0), f32x4::splat(step));
    // Small whole numbers: `+ 4.0` keeps them exact, as the scalar `(float) y` is.
    let mut y = f32x4::new([first, first + 1.0, first + 2.0, first + 3.0]);
    for quad in quads {
        *quad = (v0x4 + stepx4 * y).to_array();
        y += f32x4::splat(4.0);
    }
    let y = y.to_array()[0];
    for (slot, offset) in tail.iter_mut().zip([0.0, 1.0, 2.0]) {
        *slot = v0 + step * (y + offset);
    }
}
