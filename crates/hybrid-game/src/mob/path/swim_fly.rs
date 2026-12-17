//! Amphibious, swimming and flying node evaluation.

use super::super::is_water;
use super::super::physics::Blocks;
use super::{
    Computation, Eval, NONE, PathFinder, PathType, check_neighbour_blocks, is_pathfindable,
    path_type_static, state_type,
};
use hybrid_base::BlockPos;
use hybrid_base::math::floor;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_data::block::{BlockState, ids};

impl PathFinder {
    pub(super) fn amphibious_neighbors(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        out: &mut [u32; 32],
        pos: u32,
        prefers_shallow: bool,
    ) -> usize {
        let mut count = self.walk_neighbors(game_data, eval, out, pos);
        let (px, py, pz) = {
            let n = self.n(pos);
            (n.x, n.y, n.z)
        };
        let jump_size = self.jump_size(game_data, eval, px, py, pz);
        let current = self.cached_type(game_data, eval, px, py, pz);
        let height = self.floor_level(eval, BlockPos::new(px, py, pz));
        let up = self.find_accepted_node(
            game_data,
            eval,
            px,
            py + 1,
            pz,
            (jump_size - 1).max(0),
            height,
            (0, 0),
            current,
        );
        let down = self.find_accepted_node(
            game_data,
            eval,
            px,
            py - 1,
            pz,
            jump_size,
            height,
            (0, 0),
            current,
        );
        let vertical_valid = |s: &Self, n: Option<u32>| {
            n.is_some_and(|n| s.neighbor_valid(n, pos) && s.n(n).kind == PathType::Water)
        };
        if vertical_valid(self, up)
            && let Some(up) = up
        {
            out[count] = up;
            count += 1;
        }
        if vertical_valid(self, down)
            && current != PathType::DropDown
            && let Some(down) = down
        {
            out[count] = down;
            count += 1;
        }
        if prefers_shallow {
            let limit = eval.mob.sea_level - 10;
            for &n in out.iter().take(count) {
                let node = self.nm(n);
                if node.kind == PathType::Water && node.y < limit {
                    node.cost_malus += 1.0;
                }
            }
        }
        count
    }

    // --- `SwimNodeEvaluator` ----------------------------------------------------------------

    pub(super) fn swim_neighbors(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        out: &mut [u32; 32],
        pos: u32,
        breaching: bool,
    ) -> usize {
        // `Direction.Plane.HORIZONTAL` (north, east, south, west) with the clockwise next.
        const HORIZONTAL: [(usize, usize); 4] = [(2, 5), (5, 3), (3, 4), (4, 2)];
        // `Direction.values()`: down, up, north, south, west, east.
        const DIRS: [(i32, i32, i32); 6] = [
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
            (-1, 0, 0),
            (1, 0, 0),
        ];
        let (px, py, pz) = {
            let n = self.n(pos);
            (n.x, n.y, n.z)
        };
        let mut nodes = [NONE; 6];
        let mut count = 0;
        for (i, &(dx, dy, dz)) in DIRS.iter().enumerate() {
            let node = self.swim_accepted(game_data, eval, px + dx, py + dy, pz + dz, breaching);
            nodes[i] = node.unwrap_or(NONE);
            if let Some(n) = node
                && !self.n(n).closed
            {
                out[count] = n;
                count += 1;
            }
        }
        let has_malus = |s: &Self, n: u32| n != NONE && s.n(n).cost_malus >= 0.0;
        for &(a, b) in &HORIZONTAL {
            if has_malus(self, nodes[a]) && has_malus(self, nodes[b]) {
                let (ax, az) = (DIRS[a].0 + DIRS[b].0, DIRS[a].2 + DIRS[b].2);
                if let Some(d) =
                    self.swim_accepted(game_data, eval, px + ax, py, pz + az, breaching)
                    && !self.n(d).closed
                {
                    out[count] = d;
                    count += 1;
                }
            }
        }
        count
    }

    /// `SwimNodeEvaluator.findAcceptedNode`.
    fn swim_accepted(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
        breaching: bool,
    ) -> Option<u32> {
        let t = self.cached_type(game_data, eval, x, y, z);
        if !(breaching && t == PathType::Breach || t == PathType::Water) {
            return None;
        }
        let cost = Self::malus(eval, t);
        if cost < 0.0 {
            return None;
        }
        let i = self.node_cost_to_max(x, y, z, t, cost);
        if eval
            .blocks
            .state(BlockPos::new(x, y, z))
            .fluid_state()
            .is_empty()
        {
            self.nm(i).cost_malus += 8.0;
        }
        Some(i)
    }

    /// `SwimNodeEvaluator.getPathTypeOfMob`.
    pub(super) fn swim_type_of_mob(eval: &Eval<'_>, x: i32, y: i32, z: i32) -> PathType {
        let blocks = eval.blocks;
        let mut last = BlockPos::new(x, y, z);
        for xx in x..x + eval.entity_width {
            for yy in y..y + eval.entity_height {
                for zz in z..z + eval.entity_depth {
                    let pos = BlockPos::new(xx, yy, zz);
                    last = pos;
                    let state = blocks.state(pos);
                    let fluid = state.fluid_state();
                    let below = blocks.state(BlockPos::new(xx, yy - 1, zz));
                    if fluid.is_empty()
                        && is_pathfindable(below, Computation::Water)
                        && state.is_air()
                    {
                        return PathType::Breach;
                    }
                    if !is_water(state) {
                        return PathType::Blocked;
                    }
                }
            }
        }
        if is_pathfindable(blocks.state(last), Computation::Water) {
            PathType::Water
        } else {
            PathType::Blocked
        }
    }

    // --- `FlyNodeEvaluator` -----------------------------------------------------------------

    /// `FlyNodeEvaluator.getStart`.
    pub(super) fn fly_start(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        random: &mut LegacyRandom,
    ) -> u32 {
        let mob = eval.mob;
        let start_y = if mob.can_float && mob.in_water {
            let mut y = floor(mob.pos.y);
            while eval
                .blocks
                .state(BlockPos::containing(mob.pos.x, f64::from(y), mob.pos.z))
                .block()
                == ids::WATER
            {
                y += 1;
            }
            y
        } else {
            floor(mob.pos.y + 0.5)
        };
        let start = BlockPos::containing(mob.pos.x, f64::from(start_y), mob.pos.z);
        if !self.can_start_at(game_data, eval, start.x, start.y, start.z) {
            let b = mob.aabb;
            let (xs, ys, zs) = (b.max_x - b.min_x, b.max_y - b.min_y, b.max_z - b.min_z);
            let block_y = floor(mob.pos.y);
            if (xs + ys + zs) / 3.0 >= 1.0 {
                for (x, z) in [
                    (b.min_x, b.min_z),
                    (b.min_x, b.max_z),
                    (b.max_x, b.min_z),
                    (b.max_x, b.max_z),
                ] {
                    let p = BlockPos::containing(x, f64::from(block_y), z);
                    if self.can_start_at(game_data, eval, p.x, p.y, p.z) {
                        return self.start_node(game_data, eval, p.x, p.y, p.z);
                    }
                }
            } else {
                // `BlockPos.randomBetweenClosed(random, 10, ...)` over the box grown to 1.1.
                let pad = |size: f64| (f64::from(1.1_f32) - size).max(0.0);
                let grown = b.inflate(pad(xs), pad(ys), pad(zs));
                let (x0, y0, z0) = (floor(grown.min_x), floor(grown.min_y), floor(grown.min_z));
                let (x1, y1, z1) = (floor(grown.max_x), floor(grown.max_y), floor(grown.max_z));
                for _ in 0..10 {
                    let x = x0 + random.next_int_bounded(x1 - x0 + 1);
                    let y = y0 + random.next_int_bounded(y1 - y0 + 1);
                    let z = z0 + random.next_int_bounded(z1 - z0 + 1);
                    if self.can_start_at(game_data, eval, x, y, z) {
                        return self.start_node(game_data, eval, x, y, z);
                    }
                }
            }
        }
        self.start_node(game_data, eval, start.x, start.y, start.z)
    }

    /// `FlyNodeEvaluator.findAcceptedNode`.
    fn fly_accepted(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> u32 {
        let t = self.cached_type(data, eval, x, y, z);
        let cost = Self::malus(eval, t);
        if cost < 0.0 {
            return NONE;
        }
        let i = self.node_cost_to_max(x, y, z, t, cost);
        if t == PathType::Walkable {
            self.nm(i).cost_malus += 1.0;
        }
        i
    }

    pub(super) fn fly_neighbors(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        out: &mut [u32; 32],
        pos: u32,
    ) -> usize {
        let (px, py, pz) = {
            let n = self.n(pos);
            (n.x, n.y, n.z)
        };
        let mut count = 0;
        let open = |s: &Self, n: u32| n != NONE && !s.n(n).closed;
        let malus = |s: &Self, n: u32| n != NONE && s.n(n).cost_malus >= 0.0;
        let a = |s: &mut Self, dx: i32, dy: i32, dz: i32| {
            s.fly_accepted(data, eval, px + dx, py + dy, pz + dz)
        };
        let south = a(self, 0, 0, 1);
        let west = a(self, -1, 0, 0);
        let east = a(self, 1, 0, 0);
        let north = a(self, 0, 0, -1);
        let up = a(self, 0, 1, 0);
        let down = a(self, 0, -1, 0);
        for n in [south, west, east, north, up, down] {
            if open(self, n) {
                out[count] = n;
                count += 1;
            }
        }
        let south_up = a(self, 0, 1, 1);
        let west_up = a(self, -1, 1, 0);
        let east_up = a(self, 1, 1, 0);
        let north_up = a(self, 0, 1, -1);
        let south_down = a(self, 0, -1, 1);
        let west_down = a(self, -1, -1, 0);
        let east_down = a(self, 1, -1, 0);
        let north_down = a(self, 0, -1, -1);
        // The candidates are accepted in Vanilla's order, interleaved with the next lookup.
        let push = |s: &Self, n: u32, ok: bool, out: &mut [u32; 32], count: &mut usize| {
            if open(s, n) && ok {
                out[*count] = n;
                *count += 1;
            }
        };
        // Vanilla looks each node up right before testing it; a lookup only touches its own
        // node, so looking them up first gives the same nodes.
        let checks = [
            (south_up, malus(self, south) && malus(self, up)),
            (west_up, malus(self, west) && malus(self, up)),
            (east_up, malus(self, east) && malus(self, up)),
            (north_up, malus(self, north) && malus(self, up)),
            (south_down, malus(self, south) && malus(self, down)),
            (west_down, malus(self, west) && malus(self, down)),
            (east_down, malus(self, east) && malus(self, down)),
            (north_down, malus(self, north) && malus(self, down)),
        ];
        for (n, ok) in checks {
            push(self, n, ok, out, &mut count);
        }
        let north_east = a(self, 1, 0, -1);
        let south_east = a(self, 1, 0, 1);
        let north_west = a(self, -1, 0, -1);
        let south_west = a(self, -1, 0, 1);
        let checks = [
            (north_east, malus(self, north) && malus(self, east)),
            (south_east, malus(self, south) && malus(self, east)),
            (north_west, malus(self, north) && malus(self, west)),
            (south_west, malus(self, south) && malus(self, west)),
        ];
        for (n, ok) in checks {
            push(self, n, ok, out, &mut count);
        }
        let corners = [
            (1, 1, -1, north_east, north, east, up, north_up, east_up),
            (1, 1, 1, south_east, south, east, up, south_up, east_up),
            (-1, 1, -1, north_west, north, west, up, north_up, west_up),
            (-1, 1, 1, south_west, south, west, up, south_up, west_up),
            (
                1, -1, -1, north_east, north, east, down, north_down, east_down,
            ),
            (
                1, -1, 1, south_east, south, east, down, south_down, east_down,
            ),
            (
                -1, -1, -1, north_west, north, west, down, north_down, west_down,
            ),
            (
                -1, -1, 1, south_west, south, west, down, south_down, west_down,
            ),
        ];
        for (dx, dy, dz, diag, h1, h2, v, v1, v2) in corners {
            let n = a(self, dx, dy, dz);
            let ok = malus(self, diag)
                && malus(self, h1)
                && malus(self, h2)
                && malus(self, v)
                && malus(self, v1)
                && malus(self, v2);
            push(self, n, ok, out, &mut count);
        }
        count
    }
}

/// `FlyNodeEvaluator.getPathType` of one block.
pub fn fly_path_type(
    blocks: &dyn Blocks,
    min_y: i32,
    mob_pos: BlockPos,
    x: i32,
    y: i32,
    z: i32,
) -> PathType {
    let mut t = state_type(blocks.state(BlockPos::new(x, y, z)));
    if t == PathType::Open && y > min_y {
        let below = BlockPos::new(x, y - 1, z);
        t = match state_type(blocks.state(below)) {
            PathType::Fire | PathType::Lava => PathType::Fire,
            PathType::Damaging => PathType::Damaging,
            PathType::AvoidInAir => PathType::AvoidInAir,
            PathType::Fence => {
                if below == mob_pos {
                    PathType::Open
                } else {
                    PathType::Fence
                }
            }
            PathType::Walkable | PathType::Open | PathType::Water => PathType::Open,
            _ => PathType::Walkable,
        };
    }
    if t == PathType::Walkable || t == PathType::Open {
        t = check_neighbour_blocks(blocks, x, y, z, t);
    }
    t
}

/// `AmphibiousNodeEvaluator.getPathType` of one block: water next to a blocked block is its
/// border.
pub fn amphibious_path_type(blocks: &dyn Blocks, min_y: i32, x: i32, y: i32, z: i32) -> PathType {
    if state_type(blocks.state(BlockPos::new(x, y, z))) == PathType::Water {
        const DIRS: [(i32, i32, i32); 6] = [
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
            (-1, 0, 0),
            (1, 0, 0),
        ];
        for (dx, dy, dz) in DIRS {
            if state_type(blocks.state(BlockPos::new(x + dx, y + dy, z + dz))) == PathType::Blocked
            {
                return PathType::WaterBorder;
            }
        }
        return PathType::Water;
    }
    path_type_static(blocks, min_y, x, y, z)
}

/// `#minecraft:frog_prefer_jump_to`.
pub(super) fn is_frog_jump_target(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
) -> bool {
    crate::block::place::tags::FROG_PREFER_JUMP_TO.has(data, state)
}
