//! `OreFeature` and `ScatteredOreFeature` with their shared `AbstractOreFeature` configuration.

use serde_json::Value;
use hybrid_base::math::{ceil, ceil_f, floor, length, lerp, sin, square};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction};
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::{BLOCK_COUNT, BlockId, BlockState};

use super::rule_test::BlockReplacement;
use crate::Error;
use crate::feature::region::flags;
use crate::feature::{FeatureContext, FeatureParser, FeatureType, float_field, int_field};
use crate::mth::round_f;
use crate::proto::ProtoChunk;

/// The configuration of `AbstractOreFeature`: replacement targets, vein size and the chance to
/// discard a block that touches air.
#[derive(Debug)]
struct OreConfig {
    targets: Vec<BlockReplacement>,
    size: i32,
    discard_chance_on_air_exposure: f32,
    /// The block Ys where a target test's height condition changes, ascending: they split the
    /// world into the Y intervals of `by_block`.
    height_breaks: Vec<i32>,
    /// Per Y interval (before the first break, between two, from the last on) and block id,
    /// when the block and its Y decide the test of every target (at most eight): bit `i` is set
    /// where the test of `targets[i]` passes. `None` for an interval where they don't.
    by_block: Vec<Option<Box<[u8]>>>,
    /// Whether the block alone decides the target at every height and no block is discarded
    /// on air exposure: then a block's replacement draws no random value
    /// ([`Self::replace_plain`]).
    plain: bool,
}

impl OreConfig {
    /// `AbstractOreFeature.makeCodec`.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "block ids are below BLOCK_COUNT, which fits u16"
    )]
    fn parse(json: &Value, parser: &FeatureParser<'_>) -> Result<Self, Error> {
        let size = int_field(json, "size")?;
        if !(0..=64).contains(&size) {
            return Err(Error::new(format!("ore size {size} outside of [0, 64]")));
        }
        let discard = float_field(json, "discard_chance_on_air_exposure")?;
        if !(0.0..=1.0).contains(&discard) {
            return Err(Error::new(format!(
                "discard_chance_on_air_exposure {discard} outside of [0, 1]"
            )));
        }
        let targets = BlockReplacement::parse_list(json, parser)?;
        let mut height_breaks = Vec::new();
        for target in &targets {
            target.target.height_breaks(&mut height_breaks);
        }
        height_breaks.sort_unstable();
        height_breaks.dedup();
        let interval_ys = std::iter::once(i32::MIN).chain(height_breaks.iter().copied());
        let by_block = interval_ys
            .map(|y| {
                (targets.len() <= 8)
                    .then(|| {
                        (0..BLOCK_COUNT)
                            .map(|block| {
                                let block = BlockId(block as u16);
                                targets.iter().enumerate().try_fold(0, |mask, (i, target)| {
                                    let passes = target.target.test_block_at(block, y)?;
                                    Some(mask | (u8::from(passes) << i))
                                })
                            })
                            .collect()
                    })
                    .flatten()
            })
            .collect::<Vec<Option<Box<[u8]>>>>();
        let plain = height_breaks.is_empty()
            && by_block.first().is_some_and(Option::is_some)
            && discard <= 0.0;
        Ok(Self {
            targets,
            size,
            discard_chance_on_air_exposure: discard,
            height_breaks,
            by_block,
            plain,
        })
    }

    /// The table of a [`Self::plain`] configuration: per block id, bit `i` where the test of
    /// `targets[i]` passes.
    fn plain_table(&self) -> Option<&[u8]> {
        self.plain
            .then(|| self.by_block.first().and_then(Option::as_deref))
            .flatten()
    }

    /// [`Self::target_for`] and the write for the blocks of column `(x, z)` from `y_min` to
    /// `y_max` of a [`Self::plain`] configuration, bottom up as `doPlace` visits them: the
    /// first passing target replaces the block (no air check: it is never discarded, and the
    /// check draws nothing then). Returns the blocks replaced.
    fn replace_plain(
        &self,
        chunk: &mut ProtoChunk,
        table: &[u8],
        column: (i32, i32),
        rows: (i32, i32),
    ) -> i32 {
        chunk.replace_in_column(column, rows, |state| {
            let passing = table
                .get(usize::from(state.block().0))
                .copied()
                .unwrap_or(0);
            (passing != 0).then(|| self.targets[passing.trailing_zeros() as usize].state)
        })
    }

    /// The replacement for `state` at `pos`: the first target whose test passes, kept when
    /// `checkAirExposure` agrees (later targets are not tried).
    fn target_for<R: RandomSource>(
        &self,
        state: BlockState,
        block_getter: impl Fn(BlockPos) -> BlockState + Copy,
        random: &mut R,
        pos: BlockPos,
    ) -> Option<&BlockReplacement> {
        let interval = self.height_breaks.partition_point(|&y| y <= pos.y);
        let first = match &self.by_block[interval] {
            Some(by_block) => {
                let passing = by_block
                    .get(usize::from(state.block().0))
                    .copied()
                    .unwrap_or(0);
                (passing != 0).then(|| passing.trailing_zeros() as usize)
            }
            None => self
                .targets
                .iter()
                .position(|target| target.target.test(state, pos, random)),
        };
        let target = &self.targets[first?];
        // `checkAirExposure`.
        (should_skip_air_check(random, self.discard_chance_on_air_exposure)
            || !is_adjacent_to_air(block_getter, pos))
        .then_some(target)
    }
}

/// `AbstractOreFeature.isAdjacentToAir`.
fn is_adjacent_to_air(block_getter: impl Fn(BlockPos) -> BlockState, pos: BlockPos) -> bool {
    Direction::ALL
        .iter()
        .any(|&d| block_getter(pos.relative(d)).is_air())
}

/// `AbstractOreFeature.shouldSkipAirCheck`.
fn should_skip_air_check<R: RandomSource>(random: &mut R, discard_chance: f32) -> bool {
    if discard_chance <= 0.0 {
        true
    } else if discard_chance >= 1.0 {
        false
    } else {
        random.next_float() >= discard_chance
    }
}

/// `ore`: a blob of ore along a random line through the origin, written straight into the
/// chunk sections (`BulkSectionAccess`: no heightmap updates, no block entities, no
/// post-processing marks).
#[derive(Debug)]
pub struct OreFeature {
    config: OreConfig,
}

impl FeatureType for OreFeature {
    fn parse(json: &Value, parser: &mut FeatureParser<'_>) -> Result<Self, Error> {
        Ok(Self {
            config: OreConfig::parse(json, parser)?,
        })
    }

    #[allow(
        clippy::cast_precision_loss,
        reason = "ore sizes are in 0..=64 and point indices below them: exact as f32 and f64"
    )]
    fn place(&self, ctx: &mut FeatureContext<'_, '_>, origin: BlockPos) -> bool {
        let size = self.config.size;
        let dir = ctx.random.next_float() * std::f32::consts::PI;
        let spread_xy = size as f32 / 8.0;
        let max_radius = ceil_f((size as f32 / 16.0 * 2.0 + 1.0) / 2.0);
        let (sin_dir, cos_dir) = hybrid_base::jmath::sin_cos(f64::from(dir));
        let spread = f64::from(spread_xy);
        let x0 = f64::from(origin.x) + sin_dir * spread;
        let x1 = f64::from(origin.x) - sin_dir * spread;
        let z0 = f64::from(origin.z) + cos_dir * spread;
        let z1 = f64::from(origin.z) - cos_dir * spread;
        let y0 = f64::from(
            origin
                .y
                .wrapping_add(ctx.random.next_int_bounded(3))
                .wrapping_sub(2),
        );
        let y1 = f64::from(
            origin
                .y
                .wrapping_add(ctx.random.next_int_bounded(3))
                .wrapping_sub(2),
        );
        let spread_ceil = ceil_f(spread_xy);
        let start = BlockPos::new(
            origin.x - spread_ceil - max_radius,
            origin.y - 2 - max_radius,
            origin.z - spread_ceil - max_radius,
        );
        let size_xz = 2 * (spread_ceil + max_radius);
        // `anyHeightMatches(OCEAN_FLOOR_WG, ..., yStart, MAX)` over the box's columns.
        let max = (start.x + size_xz - 1, start.z + size_xz - 1);
        if ctx.level.any_height_at_least(
            HeightmapKind::OceanFloorWg,
            (start.x, start.z),
            max,
            start.y,
        ) {
            let line = [x0, x1, y0, y1, z0, z1];
            return self.do_place(ctx, line, (start.x, start.z), size_xz);
        }
        false
    }
}

impl OreFeature {
    /// `doPlace`: `line` is `[x0, x1, y0, y1, z0, z1]`, `start` the grid's minimum X and Z.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "ore sizes are in 0..=64 and point indices below them: exact as f32 and f64; \
                  grid indices and sections inside the build height are not negative"
    )]
    fn do_place(
        &self,
        ctx: &mut FeatureContext<'_, '_>,
        line: [f64; 6],
        start: (i32, i32),
        size_xz: i32,
    ) -> bool {
        let [x0, x1, y0, y1, z0, z1] = line;
        let size = self.config.size as usize;
        // `data`: x, y, z, radius per point.
        let mut data = [[0.0f64; 4]; 64];
        let mut max_radius = 0.0f64;
        for (i, point) in data.iter_mut().enumerate().take(size) {
            let step = i as f32 / size as f32;
            let xx = lerp(f64::from(step), x0, x1);
            let yy = lerp(f64::from(step), y0, y1);
            let zz = lerp(f64::from(step), z0, z1);
            let ss = ctx.random.next_double() * size as f64 / 16.0;
            let r = (f64::from(sin(f64::from(std::f32::consts::PI * step)) + 1.0) * ss + 1.0) / 2.0;
            *point = [xx, yy, zz, r];
            max_radius = max_radius.max(r);
        }
        prune_contained(
            &mut data[..size],
            length(x1 - x0, y1 - y0, z1 - z0) / size as f64,
            max_radius,
        );

        let FeatureContext { level, random, .. } = ctx;
        let columns = OreColumns::new(
            &data[..size],
            start,
            size_xz,
            (level.min_y(), level.max_y()),
        );
        let min_section = level.min_y() >> 4;
        let plain = self.config.plain_table();
        let mut placed = 0;
        // The chunk of the last column as `(x, z, slot if writable)`: a blob touches few chunks.
        let mut chunk = (i32::MIN, i32::MIN, None);
        for grid_x in columns.touched_x.clone() {
            let x = start.0 + grid_x;
            for grid_z in columns.touched_z.clone() {
                let index = (grid_x * size_xz + grid_z) as usize;
                let (y_min, y_max) = (columns.min_y[index], columns.max_y[index]);
                if y_min == i32::MAX {
                    continue;
                }
                let z = start.1 + grid_z;
                if (chunk.0, chunk.1) != (x >> 4, z >> 4) {
                    // `ensureCanWrite(pos)`: per chunk.
                    chunk = (x >> 4, z >> 4, level.writable_chunk(x >> 4, z >> 4));
                }
                let Some(slot) = chunk.2 else {
                    continue;
                };
                if let Some(table) = plain
                    && !level.is_read_only_slot(slot)
                {
                    placed += self.config.replace_plain(
                        level.chunk_at_mut(slot),
                        table,
                        (x, z),
                        (y_min, y_max),
                    );
                    continue;
                }
                for y in y_min..=y_max {
                    let section = ((y >> 4) - min_section) as usize;
                    // The targets against the section's block; the first matching
                    // replacement goes straight into the section.
                    let pos = BlockPos::new(x, y, z);
                    let state = level.chunk_at(slot).section_block(section, x, y, z);
                    let shared = &**level;
                    // `BulkSectionAccess.getBlockState`: air outside the build height.
                    let block_getter = |p: BlockPos| shared.chunk(p).block(p.x, p.y, p.z);
                    let target = self.config.target_for(state, block_getter, *random, pos);
                    if let Some(replacement) = target.map(|target| target.state) {
                        level
                            .chunk_at_mut(slot)
                            .set_section_block(section, x, y, z, replacement);
                        // `getSection` of a read-only chunk is its own: the ore lands in it.
                        if level.is_read_only_slot(slot) {
                            level.note_read_only_write(pos, replacement);
                        }
                        placed += 1;
                    }
                }
            }
        }
        placed > 0
    }
}

/// `doPlace`'s pruning: drops each point whose sphere another one along the line contains.
/// `data` rows are x, y, z, radius; `step_dist` is the distance between neighbouring points.
#[allow(
    clippy::cast_precision_loss,
    reason = "ore sizes are in 0..=64 and point indices below them: exact as f32 and f64"
)]
fn prune_contained(data: &mut [[f64; 4]], step_dist: f64, max_radius: f64) {
    for i in 0..data.len().saturating_sub(1) {
        let radius = data[i][3];
        if radius <= 0.0 {
            continue;
        }
        for j in i + 1..data.len() {
            let other = data[j][3];
            if other <= 0.0 {
                continue;
            }
            let dist = (j - i) as f64 * step_dist;
            let dr = radius - other;
            if dr * dr > dist * dist {
                if dr <= 0.0 {
                    data[i][3] = -1.0;
                    break;
                }
                data[j][3] = -1.0;
            }
            if dist > max_radius {
                break;
            }
        }
    }
}

/// The Y range of ore per grid column (`columnMinY`/`columnMaxY`, `i32::MAX`/`MIN` where no
/// sphere reaches) and the grid ranges the spheres touch.
struct OreColumns {
    min_y: Vec<i32>,
    max_y: Vec<i32>,
    touched_x: std::ops::RangeInclusive<i32>,
    touched_z: std::ops::RangeInclusive<i32>,
}

impl OreColumns {
    #[allow(
        clippy::cast_sign_loss,
        reason = "grid cells and indices are not negative (sizes clamped at 0)"
    )]
    fn new(data: &[[f64; 4]], start: (i32, i32), size_xz: i32, build: (i32, i32)) -> Self {
        let cells = (size_xz.max(0) * size_xz.max(0)) as usize;
        let (mut min_y, mut max_y) = (vec![i32::MAX; cells], vec![i32::MIN; cells]);
        let grid_max = (start.0 + size_xz - 1, start.1 + size_xz - 1);
        let (mut touched_min_x, mut touched_max_x) = (size_xz, -1);
        let (mut touched_min_z, mut touched_max_z) = (size_xz, -1);
        for &[xx, yy, zz, r] in data {
            if r < 0.0 {
                continue;
            }
            let r_sq = square(r);
            let x_min = floor(xx - r).max(start.0);
            let z_min = floor(zz - r).max(start.1);
            let x_max = floor(xx + r).min(grid_max.0).max(x_min);
            let z_max = floor(zz + r).min(grid_max.1).max(z_min);
            touched_min_x = touched_min_x.min(x_min - start.0);
            touched_max_x = touched_max_x.max(x_max - start.0);
            touched_min_z = touched_min_z.min(z_min - start.1);
            touched_max_z = touched_max_z.max(z_max - start.1);
            // The widest Y range the sphere gives any column: `remaining` is at most `r_sq`, so
            // no span is longer. A column that already holds it gains nothing from the sphere.
            let widest = r_sq.sqrt();
            let widest_low = (floor(yy - 0.5 - widest) + 1).max(build.0);
            let widest_high = (ceil(yy - 0.5 + widest) - 1).min(build.1);
            for x in x_min..=x_max {
                let dx = f64::from(x) + 0.5 - xx;
                let remaining_after_x = r_sq - dx * dx;
                if remaining_after_x <= 0.0 {
                    continue;
                }
                let row = (x - start.0) * size_xz - start.1;
                for z in z_min..=z_max {
                    let index = (row + z) as usize;
                    if min_y[index] <= widest_low && max_y[index] >= widest_high {
                        continue;
                    }
                    let dz = f64::from(z) + 0.5 - zz;
                    let remaining = remaining_after_x - dz * dz;
                    if remaining <= 0.0 {
                        continue;
                    }
                    let half_span = remaining.sqrt();
                    let y_low = (floor(yy - 0.5 - half_span) + 1).max(build.0);
                    let y_high = (ceil(yy - 0.5 + half_span) - 1).min(build.1);
                    if y_low <= y_high {
                        min_y[index] = min_y[index].min(y_low);
                        max_y[index] = max_y[index].max(y_high);
                    }
                }
            }
        }
        Self {
            min_y,
            max_y,
            touched_x: touched_min_x..=touched_max_x,
            touched_z: touched_min_z..=touched_max_z,
        }
    }
}

/// `scattered_ore`: single ore blocks scattered around the origin, set through the level.
#[derive(Debug)]
pub struct ScatteredOreFeature {
    config: OreConfig,
}

impl FeatureType for ScatteredOreFeature {
    fn parse(json: &Value, parser: &mut FeatureParser<'_>) -> Result<Self, Error> {
        Ok(Self {
            config: OreConfig::parse(json, parser)?,
        })
    }

    fn place(&self, ctx: &mut FeatureContext<'_, '_>, origin: BlockPos) -> bool {
        let tries = ctx.random.next_int_bounded(self.config.size + 1);
        for i in 0..tries {
            let max_dist = i.min(7);
            let xd = axis_offset(ctx.random, max_dist);
            let yd = axis_offset(ctx.random, max_dist);
            let zd = axis_offset(ctx.random, max_dist);
            let pos = origin.offset(xd, yd, zd);
            let state = ctx.level.block(pos);
            let level = &*ctx.level;
            let target = self
                .config
                .target_for(state, |p| level.block(p), ctx.random, pos);
            if let Some(replacement) = target.map(|target| target.state) {
                ctx.level.set_block(pos, replacement, flags::CLIENTS);
            }
        }
        true
    }
}

/// `getRandomPlacementInOneAxisRelativeToOrigin`.
#[allow(
    clippy::cast_precision_loss,
    reason = "placement distances are small: exact as f32"
)]
fn axis_offset<R: RandomSource>(random: &mut R, max_distance: i32) -> i32 {
    round_f((random.next_float() - random.next_float()) * max_distance as f32)
}
