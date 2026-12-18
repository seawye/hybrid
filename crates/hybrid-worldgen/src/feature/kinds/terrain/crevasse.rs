//! `CrevasseFeature` (26.4): a twisting cut into the surface, partly filled, sealed at its
//! sides.

use hybrid_base::math::{ceil_f, f2i, f64_to_f32};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::BlockState;
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::Value;

use crate::Error;
use crate::carver::providers::IntProvider;
use crate::feature::region::{WorldGenRegion, flags};
use crate::feature::{
    BlockPredicate, BlockStateProvider, FeatureContext, FeatureParser, FeatureType, field,
    float_field, int_field,
};
use hybrid_base::jmath::{cos as math_cos, sin as math_sin};

/// `Direction.Plane.HORIZONTAL`.
const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

/// `crevasse`.
#[derive(Debug)]
pub struct CrevasseFeature {
    max_width: i32,
    max_length: i32,
    min_footprint: i32,
    cursor_surface_search_range: i32,
    column_surface_search_range: i32,
    twistiness: f32,
    tapering: f32,
    turn_factor: f32,
    carve_depth: IntProvider,
    fill_depth: IntProvider,
    surface_block: BlockStateProvider,
    fill_block: BlockStateProvider,
    carvable_blocks: BlockPredicate,
    acceptable_barrier: BlockPredicate,
}

/// `CrevasseFeature.CarveColumn`.
#[derive(Clone, Copy, Debug)]
struct CarveColumn {
    surface: BlockPos,
    original_surface_block: BlockState,
    depth: i32,
}

impl CarveColumn {
    fn bottom_y(&self) -> i32 {
        self.surface.y - self.depth
    }

    fn contains_y(&self, y: i32) -> bool {
        y >= self.bottom_y() && y <= self.surface.y
    }
}

type Columns = FxHashMap<(i32, i32), CarveColumn>;

fn int_in(json: &Value, name: &str, min: i32, max: i32) -> Result<i32, Error> {
    let value = int_field(json, name)?;
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(Error::new(format!(
            "crevasse: {name} {value} outside of [{min}, {max}]"
        )))
    }
}

fn float_in(json: &Value, name: &str, min: f32, max: f32) -> Result<f32, Error> {
    let value = float_field(json, name)?;
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(Error::new(format!(
            "crevasse: {name} {value} outside of [{min}, {max}]"
        )))
    }
}

impl FeatureType for CrevasseFeature {
    fn parse(json: &Value, parser: &mut FeatureParser<'_>) -> Result<Self, Error> {
        Ok(Self {
            max_width: int_in(json, "max_width", 2, 8)?,
            max_length: int_in(json, "max_length", 4, 16)?,
            min_footprint: int_in(json, "min_footprint", 1, 32)?,
            cursor_surface_search_range: int_in(json, "cursor_surface_search_range", 1, i32::MAX)?,
            column_surface_search_range: int_in(json, "column_surface_search_range", 1, i32::MAX)?,
            twistiness: float_in(json, "twistiness", 0.0, 16.0)?,
            tapering: float_in(json, "tapering", 0.0, 1.0)?,
            turn_factor: float_in(json, "turn_factor", 0.0, 1.0)?,
            carve_depth: IntProvider::from_json_in_range(field(json, "carve_depth")?, 1, i32::MAX)?,
            fill_depth: IntProvider::from_json_in_range(field(json, "fill_depth")?, 1, i32::MAX)?,
            surface_block: parser.state_provider(field(json, "surface_block")?)?,
            fill_block: parser.state_provider(field(json, "fill_block")?)?,
            carvable_blocks: parser.block_predicate(field(json, "carvable_blocks")?)?,
            acceptable_barrier: parser.block_predicate(field(json, "acceptable_barrier")?)?,
        })
    }

    fn place(&self, ctx: &mut FeatureContext<'_, '_>, origin: BlockPos) -> bool {
        let carve_depth = self.carve_depth.sample(ctx.random);
        if origin.y <= ctx.level.min_y() + carve_depth {
            return false;
        }
        let branch_length = self.max_length / 2;
        let yaw = ctx.random.next_float() * (std::f32::consts::PI * 2.0);
        let fill_depth = self.fill_depth.sample(ctx.random);
        let mut columns = Columns::default();
        for direction in [0.0_f32, 1.0] {
            self.append_branch_columns(
                &mut columns,
                ctx,
                origin,
                branch_length,
                carve_depth,
                yaw + direction * std::f32::consts::PI,
            );
        }
        Self::remove_disconnected_columns(&mut columns, origin);
        if i32::try_from(columns.len()).is_ok_and(|len| len < self.min_footprint) {
            return false;
        }
        // `getFillLevel`.
        let lowest = columns
            .values()
            .map(|c| c.surface.y)
            .min()
            .unwrap_or(i32::MAX);
        let fill_level = (origin.y - fill_depth).min(lowest - 1);
        let mut sorted: Vec<CarveColumn> = columns.values().copied().collect();
        sorted.sort_by_key(|c| (c.surface.x, c.surface.z));
        for column in &sorted {
            self.carve_column(ctx, &columns, column, fill_level);
        }
        true
    }
}

impl CrevasseFeature {
    /// `findCarvableSurface`: the highest carvable block with air above it, searching down
    /// from `searchRange / 2` above `center`.
    fn find_carvable_surface(
        &self,
        level: &WorldGenRegion<'_>,
        center: BlockPos,
        search_range: i32,
    ) -> Option<(BlockPos, BlockState)> {
        let start = center.offset(0, search_range / 2, 0);
        let mut above_empty = level.block(start.offset(0, 1, 0)).is_air();
        let min_y = level.min_y().max(start.y - search_range);
        let mut pos = start;
        while pos.y >= min_y {
            let block = level.block(pos);
            if self.carvable_blocks.test(level, pos) && above_empty {
                return Some((pos, block));
            }
            above_empty = block.is_air();
            pos = pos.offset(0, -1, 0);
        }
        None
    }

    /// `hasSteepNeighbor`.
    fn has_steep_neighbor(columns: &Columns, column: &CarveColumn) -> bool {
        HORIZONTAL.iter().any(|&facing| {
            let n = column.surface.relative(facing);
            columns
                .get(&(n.x, n.z))
                .is_some_and(|neighbor| (column.surface.y - neighbor.surface.y).abs() > 1)
        })
    }

    /// `removeDisconnectedColumns`: keeps the columns connected to the origin's without a
    /// steep step.
    fn remove_disconnected_columns(columns: &mut Columns, origin: BlockPos) {
        let Some(origin_column) = columns.get(&(origin.x, origin.z)).copied() else {
            columns.clear();
            return;
        };
        if Self::has_steep_neighbor(columns, &origin_column) {
            columns.clear();
            return;
        }
        let mut connected = vec![origin_column];
        let mut processed = FxHashSet::default();
        processed.insert((origin.x, origin.z));
        let mut index = 0;
        while index < connected.len() {
            let column = connected[index];
            for facing in HORIZONTAL {
                let n = column.surface.relative(facing);
                if let Some(neighbor) = columns.get(&(n.x, n.z))
                    && !processed.contains(&(n.x, n.z))
                    && !Self::has_steep_neighbor(columns, neighbor)
                {
                    connected.push(*neighbor);
                    processed.insert((n.x, n.z));
                }
            }
            index += 1;
        }
        columns.clear();
        for column in connected {
            columns.insert((column.surface.x, column.surface.z), column);
        }
    }

    /// `appendBranchColumns`.
    #[allow(
        clippy::cast_precision_loss,
        reason = "Java's int-to-float conversions of step counts, widths and block offsets: small, exact"
    )]
    fn append_branch_columns(
        &self,
        columns: &mut Columns,
        ctx: &mut FeatureContext<'_, '_>,
        origin: BlockPos,
        branch_length: i32,
        carve_depth: i32,
        mut yaw: f32,
    ) {
        let mut cursor_x = f64::from(origin.x);
        let mut cursor_z = f64::from(origin.z);
        let mut previous_surface_y = origin.y;
        let mut yaw_acceleration = 0.0_f32;
        for step in 0..branch_length {
            cursor_x += math_cos(f64::from(yaw));
            cursor_z += math_sin(f64::from(yaw));
            let turn_direction = f64_to_f32(ctx.random.next_gaussian());
            let turn_magnitude = ctx.random.next_float();
            yaw_acceleration =
                yaw_acceleration * 0.5 + turn_direction * turn_magnitude * self.twistiness;
            yaw += yaw_acceleration * self.turn_factor;
            let block_x = hybrid_base::math::floor(cursor_x);
            let block_z = hybrid_base::math::floor(cursor_z);
            let Some((surface, _)) = self.find_carvable_surface(
                ctx.level,
                BlockPos::new(block_x, previous_surface_y, block_z),
                self.cursor_surface_search_range,
            ) else {
                continue;
            };
            let progress = step as f32 / branch_length as f32;
            let taper = 1.0 - progress * self.tapering;
            let radius = (self.max_width as f32 * 0.5 * taper).max(0.5);
            let radius_squared = radius * radius;
            let max_depth = f2i(carve_depth as f32 * taper).max(1);
            let expanded = ceil_f(radius);
            for x in block_x - expanded..=block_x + expanded {
                for z in block_z - expanded..=block_z + expanded {
                    let (dx, dz) = ((x - block_x) as f32, (z - block_z) as f32);
                    if dx * dx + dz * dz > radius_squared || columns.contains_key(&(x, z)) {
                        continue;
                    }
                    let Some((column_surface, block)) = self.find_carvable_surface(
                        ctx.level,
                        BlockPos::new(x, surface.y, z),
                        self.column_surface_search_range,
                    ) else {
                        continue;
                    };
                    let mut depth = 1;
                    let mut test = column_surface.offset(0, -1, 0);
                    while depth < max_depth && self.carvable_blocks.test(ctx.level, test) {
                        test = test.offset(0, -1, 0);
                        depth += 1;
                    }
                    columns.insert(
                        (x, z),
                        CarveColumn {
                            surface: column_surface,
                            original_surface_block: block,
                            depth: depth - 1,
                        },
                    );
                }
            }
            previous_surface_y = surface.y;
        }
    }

    /// `sealExternalSides`.
    fn seal_external_sides(
        &self,
        level: &mut WorldGenRegion<'_>,
        columns: &Columns,
        column: &CarveColumn,
        pos: BlockPos,
        placement: BlockState,
    ) {
        for facing in HORIZONTAL {
            let n = pos.relative(facing);
            if self.acceptable_barrier.test(level, n) {
                continue;
            }
            let inside = columns
                .get(&(n.x, n.z))
                .is_some_and(|neighbor| neighbor.contains_y(pos.y));
            if !inside && level.block(n).block() != placement.block() {
                level.set_block(n, column.original_surface_block, flags::CLIENTS);
            }
        }
    }

    /// `carveColumn`.
    fn carve_column(
        &self,
        ctx: &mut FeatureContext<'_, '_>,
        columns: &Columns,
        column: &CarveColumn,
        fill_level: i32,
    ) {
        let min_y = column.bottom_y();
        let mut carved_any = false;
        let mut pos = column.surface;
        while pos.y >= min_y {
            let fill = self
                .fill_block
                .get_optional_state(ctx.level, ctx.random, pos);
            let should_fill = fill.is_some() && pos.y <= fill_level;
            if !should_fill
                && HORIZONTAL
                    .iter()
                    .any(|&dir| !ctx.level.fluid(pos.relative(dir)).is_empty())
            {
                break;
            }
            let placed = match fill {
                Some(fill) if should_fill => fill,
                _ => BlockState::AIR,
            };
            self.seal_external_sides(ctx.level, columns, column, pos, placed);
            ctx.level.set_block(pos, placed, flags::CLIENTS);
            if should_fill && pos.y == min_y {
                // `sealFilledBottom`.
                let below = pos.offset(0, -1, 0);
                if !self.acceptable_barrier.test(ctx.level, below)
                    && ctx.level.block(below).block() != placed.block()
                {
                    ctx.level
                        .set_block(below, column.original_surface_block, flags::CLIENTS);
                }
            }
            carved_any = true;
            pos = pos.offset(0, -1, 0);
        }
        if carved_any
            && let Some(state) =
                self.surface_block
                    .get_optional_state(ctx.level, ctx.random, column.surface)
        {
            ctx.level.set_block(column.surface, state, flags::CLIENTS);
        }
    }
}
