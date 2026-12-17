//! Walking node evaluation of the path finder: neighbours, jumps, floors and node types.

use super::super::is_water;
use super::super::physics::no_collision;
use super::{
    Eval, Evaluator, NONE, PathFinder, PathType, StateCache, StaticSlot, WorldView,
    amphibious_path_type, floor_level, fly_path_type, is_frog_jump_target, is_pathfindable_land,
    key, path_type_static, path_type_static_hinted, shape_tops,
};
use hybrid_base::math::floor;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;

impl PathFinder {
    /// `getNeighbors` of the search's evaluator.
    pub(super) fn neighbors(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        out: &mut [u32; 32],
        pos: u32,
    ) -> usize {
        match eval.mob.evaluator {
            Evaluator::Walk => self.walk_neighbors(game_data, eval, out, pos),
            Evaluator::Swim { breaching } => {
                self.swim_neighbors(game_data, eval, out, pos, breaching)
            }
            Evaluator::Fly => self.fly_neighbors(game_data, eval, out, pos),
            Evaluator::Amphibious {
                prefers_shallow, ..
            } => self.amphibious_neighbors(game_data, eval, out, pos, prefers_shallow),
        }
    }

    // --- `WalkNodeEvaluator` ----------------------------------------------------------------

    #[allow(
        clippy::unnecessary_wraps,
        reason = "same signature as its siblings; Vanilla's counterpart may return null"
    )]
    pub(super) fn start(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
    ) -> Option<u32> {
        let mob = eval.mob;
        let blocks = eval.blocks;
        let mut start_y = floor(mob.pos.y);
        let at = |y: i32| BlockPos::containing(mob.pos.x, f64::from(y), mob.pos.z);
        let stands = |state: BlockState| mob.stands_on_lava && super::super::is_lava(state);
        if stands(blocks.state(at(start_y))) {
            // `canStandOnFluid`: the start is on top of the fluid.
            while stands(blocks.state(at(start_y))) {
                start_y += 1;
            }
            start_y -= 1;
        } else if eval.mob.can_float && mob.in_water {
            while is_water(blocks.state(at(start_y))) {
                start_y += 1;
            }
            start_y -= 1;
        } else if mob.on_ground {
            start_y = floor(mob.pos.y + 0.5);
        } else {
            let mut y = floor(mob.pos.y + 1.0);
            while y > eval.search.min_y {
                start_y = y;
                y -= 1;
                let below = blocks.state(at(y));
                if !below.is_air() && !is_pathfindable_land(below) {
                    break;
                }
            }
        }
        let start = mob.block_pos();
        if !self.can_start_at(game_data, eval, start.x, start_y, start.z) {
            let b = mob.aabb;
            for (x, z) in [
                (b.min_x, b.min_z),
                (b.min_x, b.max_z),
                (b.max_x, b.min_z),
                (b.max_x, b.max_z),
            ] {
                let p = BlockPos::containing(x, f64::from(start_y), z);
                if self.can_start_at(game_data, eval, p.x, p.y, p.z) {
                    return Some(self.start_node(game_data, eval, p.x, p.y, p.z));
                }
            }
        }
        Some(self.start_node(game_data, eval, start.x, start_y, start.z))
    }

    pub(super) fn start_node(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> u32 {
        let t = self.cached_type(game_data, eval, x, y, z);
        let i = self.node(x, y, z);
        let n = self.nm(i);
        n.kind = t;
        n.cost_malus = Self::malus(eval, t);
        i
    }

    pub(super) fn can_start_at(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> bool {
        let t = self.cached_type(game_data, eval, x, y, z);
        if eval.mob.evaluator == Evaluator::Fly {
            return Self::malus(eval, t) >= 0.0;
        }
        t != PathType::Open && Self::malus(eval, t) >= 0.0
    }

    /// The jump size of `getNeighbors`: the step height when the block above is passable.
    pub(super) fn jump_size(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        px: i32,
        py: i32,
        pz: i32,
    ) -> i32 {
        let above = self.cached_type(game_data, eval, px, py + 1, pz);
        let current = self.cached_type(game_data, eval, px, py, pz);
        if Self::malus(eval, above) >= 0.0 && current != PathType::Sticky {
            floor(f64::from(eval.mob.max_up_step.max(1.0)))
        } else {
            0
        }
    }

    pub(super) fn walk_neighbors(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        out: &mut [u32; 32],
        pos: u32,
    ) -> usize {
        // `Direction.Plane.HORIZONTAL`: north, east, south, west; 2D data values are
        // south 0, west 1, north 2, east 3.
        const DIRS: [(i32, i32, usize); 4] = [(0, -1, 2), (1, 0, 3), (0, 1, 0), (-1, 0, 1)];
        let (px, py, pz) = {
            let n = self.n(pos);
            (n.x, n.y, n.z)
        };
        let mut p = 0;
        let jump_size = self.jump_size(game_data, eval, px, py, pz);
        let current = self.cached_type(game_data, eval, px, py, pz);
        let height = self.floor_level(eval, BlockPos::new(px, py, pz));
        let mut reusable = [NONE; 4];
        for &(dx, dz, d2) in &DIRS {
            let node = self.find_accepted_node(
                game_data,
                eval,
                px + dx,
                py,
                pz + dz,
                jump_size,
                height,
                (dx, dz),
                current,
            );
            reusable[d2] = node.unwrap_or(NONE);
            if let Some(node) = node
                && self.neighbor_valid(node, pos)
            {
                out[p] = node;
                p += 1;
            }
        }
        for &(dx, dz, d2) in &DIRS {
            // `getClockWise`: north → east → south → west.
            let (cx, cz, c2) = match d2 {
                2 => (1, 0, 3),
                3 => (0, 1, 0),
                0 => (-1, 0, 1),
                _ => (0, -1, 2),
            };
            if self.diagonal_valid(eval, pos, reusable[d2], reusable[c2]) {
                let diag = self.find_accepted_node(
                    game_data,
                    eval,
                    px + dx + cx,
                    py,
                    pz + dz + cz,
                    jump_size,
                    height,
                    (dx, dz),
                    current,
                );
                if let Some(d) = diag
                    && self.diagonal_node_valid(d)
                {
                    out[p] = d;
                    p += 1;
                }
            }
        }
        p
    }

    pub(super) fn neighbor_valid(&self, neighbor: u32, current: u32) -> bool {
        let n = self.n(neighbor);
        !n.closed && (n.cost_malus >= 0.0 || self.n(current).cost_malus < 0.0)
    }

    fn diagonal_valid(&self, eval: &Eval<'_>, pos: u32, ew: u32, ns: u32) -> bool {
        if ns == NONE || ew == NONE {
            return false;
        }
        let (p, e, n) = (self.n(pos), self.n(ew), self.n(ns));
        if n.y > p.y || e.y > p.y {
            return false;
        }
        if e.kind == PathType::WalkableDoor || n.kind == PathType::WalkableDoor {
            return false;
        }
        let width = eval.mob.width;
        if width > 1.0 && (e.cost_malus > 0.0 || n.cost_malus > 0.0) {
            return false;
        }
        let between_posts = n.kind == PathType::Fence && e.kind == PathType::Fence && width < 0.5;
        (n.y < p.y || n.cost_malus >= 0.0 || between_posts)
            && (e.y < p.y || e.cost_malus >= 0.0 || between_posts)
    }

    fn diagonal_node_valid(&self, d: u32) -> bool {
        let n = self.n(d);
        !n.closed && n.kind != PathType::WalkableDoor && n.cost_malus >= 0.0
    }

    /// `getFloorLevel`: the middle of floatable water for floating or amphibious mobs.
    #[allow(
        clippy::unused_self,
        reason = "Vanilla instance method, kept as a method of its type like in Java"
    )]
    pub(super) fn floor_level(&self, eval: &Eval<'_>, pos: BlockPos) -> f64 {
        if let Some(world) = eval.world
            && let Some(level) = Self::cached_floor_level(eval, world, pos)
        {
            return level;
        }
        if (eval.mob.can_float || eval.mob.amphibious()) && is_water(eval.blocks.state(pos)) {
            f64::from(pos.y) + 0.5
        } else {
            floor_level(eval.blocks, pos)
        }
    }

    /// [`Self::floor_level`] from the facts kept across searches; `None` if not kept.
    #[inline]
    fn cached_floor_level(eval: &Eval<'_>, world: &WorldView<'_>, pos: BlockPos) -> Option<f64> {
        if (eval.mob.can_float || eval.mob.amphibious())
            && Self::floor_facts(eval, world, pos.x, pos.y, pos.z)? & 0x80 != 0
        {
            return Some(f64::from(pos.y) + 0.5);
        }
        let below = Self::floor_facts(eval, world, pos.x, pos.y - 1, pos.z)?;
        let index = (below & 0x7F) - 1;
        if index == 126 {
            return None;
        }
        Some(f64::from(pos.y - 1) + shape_tops().1[usize::from(index)])
    }

    /// The facts of the block at a position that `getFloorLevel` reads, kept across searches:
    /// 1 + the index of its collision shape's top in [`shape_tops`] (126 = not in the table)
    /// in the low 7 bits, whether it is water in the high bit.
    #[inline]
    fn floor_facts(eval: &Eval<'_>, world: &WorldView<'_>, x: i32, y: i32, z: i32) -> Option<u8> {
        let cell = world.cell(x, y, z)?;
        let v = cell.get();
        let high = (v >> 8) as u8;
        if high != 0 {
            return Some(high);
        }
        let state = eval.blocks.state(BlockPos::new(x, y, z));
        let index = shape_tops()
            .0
            .get(usize::from(state.0))
            .copied()
            .unwrap_or(u8::MAX)
            .min(126);
        let high = 1 + index + if is_water(state) { 0x80 } else { 0 };
        cell.set((v & 0xFF) | (u16::from(high) << 8));
        Some(high)
    }

    /// `getPathTypeStatic`, kept across searches where possible.
    #[inline]
    fn static_type(eval: &Eval<'_>, x: i32, y: i32, z: i32) -> PathType {
        let min_y = eval.search.min_y;
        if let Some(world) = eval.world
            && let Some(cell) = world.cell(x, y, z)
        {
            let v = cell.get();
            let kind = (v & 0xFF) as u8;
            if kind != 0 {
                return PathType::from_u8(kind - 1);
            }
            let kind = path_type_static_hinted(eval.blocks, min_y, x, y, z, || {
                world.calm_around(eval.blocks, x, y, z)
            });
            cell.set((v & 0xFF00) | (kind as u16 + 1));
            return kind;
        }
        match eval.statics {
            Some(cache) => cache.path_type_static(eval.blocks, min_y, x, y, z),
            None => path_type_static(eval.blocks, min_y, x, y, z),
        }
    }

    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    pub(super) fn find_accepted_node(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
        jump_size: i32,
        node_height: f64,
        dir: (i32, i32),
        current: PathType,
    ) -> Option<u32> {
        let max_y_target = self.floor_level(eval, BlockPos::new(x, y, z));
        let jump_height = f64::from(eval.mob.max_up_step).max(1.125);
        if max_y_target - node_height > jump_height {
            return None;
        }
        let t = self.cached_type(game_data, eval, x, y, z);
        let cost = Self::malus(eval, t);
        let mut best = None;
        if cost >= 0.0 {
            best = Some(self.node_cost_to_max(x, y, z, t, cost));
        }
        let partial = |t: PathType| {
            matches!(
                t,
                PathType::Fence | PathType::DoorWoodClosed | PathType::DoorIronClosed
            )
        };
        if partial(current)
            && let Some(b) = best
            && self.n(b).cost_malus >= 0.0
            && !self.can_reach_without_collision(eval, b)
        {
            best = None;
        }
        let amphibious = eval.mob.amphibious();
        if t == PathType::Walkable || (amphibious && t == PathType::Water) {
            return best;
        }
        let best_blocked = best.is_none_or(|b| self.n(b).cost_malus < 0.0);
        if best_blocked
            && jump_size > 0
            && (t != PathType::Fence || eval.mob.can_walk_over_fences)
            && t != PathType::UnpassableRail
            && t != PathType::DropDown
            && t != PathType::PowderSnow
        {
            best = self.try_jump_on(
                game_data,
                eval,
                x,
                y,
                z,
                jump_size,
                node_height,
                dir,
                current,
            );
        } else if !amphibious && t == PathType::Water && !eval.mob.can_float {
            best = self.try_first_non_water_below(game_data, eval, x, y, z, best);
        } else if t == PathType::Open {
            best = Some(self.try_first_ground_below(game_data, eval, x, y, z));
        } else if partial(t) && best.is_none() {
            best = Some(self.closed_node(x, y, z, t));
        }
        best
    }

    pub(super) fn node_cost_to_max(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        t: PathType,
        cost: f32,
    ) -> u32 {
        let i = self.node(x, y, z);
        let n = self.nm(i);
        n.kind = t;
        n.cost_malus = n.cost_malus.max(cost);
        i
    }

    fn blocked_node(&mut self, x: i32, y: i32, z: i32) -> u32 {
        let i = self.node(x, y, z);
        let n = self.nm(i);
        n.kind = PathType::Blocked;
        n.cost_malus = -1.0;
        i
    }

    fn closed_node(&mut self, x: i32, y: i32, z: i32, t: PathType) -> u32 {
        let i = self.node(x, y, z);
        let n = self.nm(i);
        n.closed = true;
        n.kind = t;
        n.cost_malus = t.malus();
        i
    }

    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    fn try_jump_on(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
        jump_size: i32,
        node_height: f64,
        dir: (i32, i32),
        current: PathType,
    ) -> Option<u32> {
        let above = self.find_accepted_node(
            game_data,
            eval,
            x,
            y + 1,
            z,
            jump_size - 1,
            node_height,
            dir,
            current,
        )?;
        let mob = eval.mob;
        if mob.width >= 1.0 {
            return Some(above);
        }
        let kind = self.n(above).kind;
        if kind != PathType::Open && kind != PathType::Walkable {
            return Some(above);
        }
        let center_x = f64::from(x - dir.0) + 0.5;
        let center_z = f64::from(z - dir.1) + 0.5;
        let half = f64::from(mob.width) / 2.0;
        let (ax, ay, az) = {
            let n = self.n(above);
            (n.x, n.y, n.z)
        };
        let grow = Aabb::new(
            center_x - half,
            self.floor_level(
                eval,
                BlockPos::containing(center_x, f64::from(y + 1), center_z),
            ) + 0.001,
            center_z - half,
            center_x + half,
            f64::from(mob.height) + self.floor_level(eval, BlockPos::new(ax, ay, az)) - 0.002,
            center_z + half,
        );
        if self.has_collisions(eval, grow) {
            None
        } else {
            Some(above)
        }
    }

    fn try_first_non_water_below(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        mut y: i32,
        z: i32,
        mut best: Option<u32>,
    ) -> Option<u32> {
        y -= 1;
        while y > eval.search.min_y {
            let t = self.cached_type(game_data, eval, x, y, z);
            if t != PathType::Water {
                return best;
            }
            best = Some(self.node_cost_to_max(x, y, z, t, Self::malus(eval, t)));
            y -= 1;
        }
        best
    }

    fn try_first_ground_below(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> u32 {
        let mut cy = y - 1;
        while cy >= eval.search.min_y {
            if y - cy > eval.mob.max_fall_distance {
                return self.blocked_node(x, cy, z);
            }
            let t = self.cached_type(game_data, eval, x, cy, z);
            let cost = Self::malus(eval, t);
            if t != PathType::Open {
                if cost >= 0.0 {
                    return self.node_cost_to_max(x, cy, z, t, cost);
                }
                return self.blocked_node(x, cy, z);
            }
            cy -= 1;
        }
        self.blocked_node(x, y, z)
    }

    fn can_reach_without_collision(&mut self, eval: &Eval<'_>, to: u32) -> bool {
        let mob = eval.mob;
        let mut bb = mob.aabb;
        let (tx, ty, tz) = {
            let n = self.n(to);
            (f64::from(n.x), f64::from(n.y), f64::from(n.z))
        };
        let xs = bb.max_x - bb.min_x;
        let ys = bb.max_y - bb.min_y;
        let zs = bb.max_z - bb.min_z;
        let mut delta = Vec3::new(
            tx - mob.pos.x + xs / 2.0,
            ty - mob.pos.y + ys / 2.0,
            tz - mob.pos.z + zs / 2.0,
        );
        let size = (xs + ys + zs) / 3.0;
        let steps = hybrid_base::math::ceil(delta.length() / size).max(1);
        // `delta.scale(1.0F / steps)`: a float factor.
        let factor = f64::from(1.0_f32 / steps as f32);
        delta = delta * factor;
        for _ in 1..=steps {
            bb = bb.offset(delta.x, delta.y, delta.z);
            if self.has_collisions(eval, bb) {
                return false;
            }
        }
        true
    }

    fn has_collisions(&mut self, eval: &Eval<'_>, aabb: Aabb) -> bool {
        let k = [
            aabb.min_x.to_bits(),
            aabb.min_y.to_bits(),
            aabb.min_z.to_bits(),
            aabb.max_x.to_bits(),
            aabb.max_y.to_bits(),
            aabb.max_z.to_bits(),
        ];
        if let Some(&c) = self.collisions.get(&k) {
            return c;
        }
        let c = !no_collision(eval.blocks, &aabb, &mut self.boxes);
        self.collisions.insert(k, c);
        c
    }

    pub(super) fn cached_type(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> PathType {
        if let Some(cache) = eval.statics {
            let pos = BlockPos::new(x, y, z);
            let slot = &cache.mob_types[StateCache::slot(pos)];
            let cached = slot.get();
            if cached.stamp == cache.stamp && cached.pos == pos {
                return PathType::from_u8(cached.kind);
            }
            let t = match eval.mob.evaluator {
                Evaluator::Swim { .. } => Self::swim_type_of_mob(eval, x, y, z),
                _ => Self::type_of_mob(game_data, eval, x, y, z),
            };
            slot.set(StaticSlot {
                pos,
                stamp: cache.stamp,
                kind: t as u8,
            });
            return t;
        }
        let k = key(x, y, z);
        if let Some(&t) = self.types.get(&k) {
            return t;
        }
        let t = match eval.mob.evaluator {
            Evaluator::Swim { .. } => Self::swim_type_of_mob(eval, x, y, z),
            _ => Self::type_of_mob(game_data, eval, x, y, z),
        };
        self.types.insert(k, t);
        t
    }

    /// `getPathType(context, x, y, z)` of one block for the search's evaluator.
    fn block_type(
        data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> PathType {
        let blocks = eval.blocks;
        let min_y = eval.search.min_y;
        match eval.mob.evaluator {
            Evaluator::Fly => fly_path_type(blocks, min_y, eval.mob.block_pos(), x, y, z),
            Evaluator::Amphibious { frog, .. } => {
                if frog && is_frog_jump_target(data, blocks.state(BlockPos::new(x, y - 1, z))) {
                    PathType::Open
                } else {
                    amphibious_path_type(blocks, min_y, x, y, z)
                }
            }
            _ => {
                if let Some(home) = eval.mob.home {
                    let at = BlockPos::new(x, y, z);
                    let distance = home.dist_sqr(at);
                    if distance > 1024.0 && distance >= home.dist_sqr(eval.mob.block_pos()) {
                        return PathType::Blocked;
                    }
                }
                Self::static_type(eval, x, y, z)
            }
        }
    }

    /// `getPathTypeOfMob`.
    fn type_of_mob(
        data: Option<&hybrid_gamedata::GameData>,
        eval: &Eval<'_>,
        x: i32,
        y: i32,
        z: i32,
    ) -> PathType {
        // An `EnumSet`: a bit per type, iterated in declaration order.
        let mut set: u32 = 0;
        let mob_pos = eval.mob.block_pos();
        for dx in 0..eval.entity_width {
            for dy in 0..eval.entity_height {
                for dz in 0..eval.entity_depth {
                    let mut t = Self::block_type(data, eval, x + dx, y + dy, z + dz);
                    if t == PathType::DoorWoodClosed
                        && eval.mob.can_open_doors
                        && eval.mob.can_pass_doors
                    {
                        t = PathType::WalkableDoor;
                    }
                    if t == PathType::DoorOpen && !eval.mob.can_pass_doors {
                        t = PathType::Blocked;
                    }
                    if t == PathType::Rail
                        && Self::block_type(data, eval, mob_pos.x, mob_pos.y, mob_pos.z)
                            != PathType::Rail
                        && Self::block_type(data, eval, mob_pos.x, mob_pos.y - 1, mob_pos.z)
                            != PathType::Rail
                    {
                        t = PathType::UnpassableRail;
                    }
                    set |= 1 << (t as u32);
                }
            }
        }
        if set.is_power_of_two() {
            return PathType::from_u8(u8::try_from(set.trailing_zeros()).unwrap_or(0));
        }
        let has = |t: PathType| set & (1 << (t as u32)) != 0;
        if has(PathType::Fence) {
            return PathType::Fence;
        }
        if has(PathType::UnpassableRail) {
            return PathType::UnpassableRail;
        }
        let mut highest_type = PathType::Blocked;
        let mut highest = Self::malus(eval, highest_type);
        let mut rest = set;
        while rest != 0 {
            let bit = rest.trailing_zeros();
            rest &= rest - 1;
            let t = PathType::from_u8(u8::try_from(bit).unwrap_or(0));
            let m = Self::malus(eval, t);
            if m < 0.0 {
                return t;
            }
            if m >= highest {
                highest = m;
                highest_type = t;
            }
        }
        let current = Self::block_type(data, eval, x, y, z);
        if eval.entity_width > 1 {
            let cheaper = Self::malus(eval, current) < highest;
            let cap = cheaper && Self::malus(eval, PathType::BigMobsCloseToDanger) < highest;
            if cap {
                PathType::BigMobsCloseToDanger
            } else {
                highest_type
            }
        } else if current == PathType::Open && highest_type != PathType::Open && highest == 0.0 {
            PathType::Open
        } else {
            highest_type
        }
    }

    // --- `AmphibiousNodeEvaluator` ----------------------------------------------------------
}
