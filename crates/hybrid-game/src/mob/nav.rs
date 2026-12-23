//! `GroundPathNavigation` and the mob controls (`MoveControl`, `LookControl`, `JumpControl`,
//! `BodyRotationControl`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::math::wrap_degrees_f;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::names;

use super::path::{self, Evaluator, Path, PathMob, PathType, Search};
use super::{Tick, can_see_sky, is_water};

mod look;
mod move_control;
mod recompute;

pub use look::*;
pub use move_control::*;
pub use recompute::block_shape_changed;
use recompute::recompute_path;

/// `Mth.degreesDifference`.
pub fn degrees_difference(from: f32, to: f32) -> f32 {
    wrap_degrees_f(to - from)
}

/// `Mth.rotateIfNecessary`.
pub fn rotate_if_necessary(current: f32, target: f32, max: f32) -> f32 {
    let diff = degrees_difference(current, target);
    target - diff.clamp(-max, max)
}

/// `LookControl.rotateTowards`.
fn rotate_towards(from: f32, to: f32, max: f32) -> f32 {
    from + degrees_difference(from, to).clamp(-max, max)
}

pub use crate::state::mob::nav::{
    LookKind, MoveKind, NavKind, NavVariant, Navigation, PathLane, PathQueue, PathRequest,
};
use crate::state::mob::nav::{PendingAnswer, PendingMove};

impl Navigation {
    /// The navigation of a mob with the base follow range `follow_range`.
    pub fn new(follow_range: f64) -> Navigation {
        Navigation {
            kind: NavKind::Ground,
            variant: NavVariant::Default,
            path: None,
            speed_modifier: 0.0,
            tick: 0,
            last_stuck_check: 0,
            last_stuck_check_pos: Vec3::ZERO,
            timeout_cached_node: BlockPos::ZERO,
            timeout_timer: 0,
            last_timeout_check: 0,
            timeout_limit: 0.0,
            max_distance_to_waypoint: 0.5,
            has_delayed_recomputation: false,
            time_last_recompute: 0,
            target_pos: None,
            reach_range: 0,
            max_visited_nodes: hybrid_base::math::floor(follow_range * 16.0),
            required_path_length: 16.0,
            max_visited_nodes_multiplier: 1.0,
            path_to_position: None,
            is_stuck: false,
            avoid_sun: false,
            can_float: false,
            can_open_doors: false,
            can_pass_doors: true,
            can_walk_over_fences: false,
            stands_on_lava: false,
            can_path_below_surface: false,
            paused: false,
            move_queued: false,
        }
    }

    /// `setRequiredPathLength`: also recomputes the node limit from the larger of the follow
    /// range and the length (`updatePathfinderMaxVisitedNodes`).
    pub fn set_required_path_length(&mut self, length: f32, follow_range: f64) {
        self.required_path_length = length;
        let max = (follow_range as f32).max(length);
        self.max_visited_nodes = hybrid_base::math::floor(f64::from(max * 16.0));
    }

    /// `updatePathfinderMaxVisitedNodes`: Vanilla's `onAttributeUpdated` runs it after every
    /// change of the follow range (the random spawn bonus included), so the node limit follows
    /// the modified range, never smaller than the required path length.
    pub fn update_max_visited_nodes(&mut self, follow_range: f64) {
        self.set_required_path_length(self.required_path_length, follow_range);
    }

    /// `isDone`.
    pub fn is_done(&self) -> bool {
        self.path.as_ref().is_none_or(Path::is_done)
    }

    /// `isInProgress`.
    pub fn is_in_progress(&self) -> bool {
        !self.is_done()
    }

    /// `stop`.
    pub fn stop(&mut self) {
        self.path = None;
        self.move_queued = false;
    }

    /// The path of a found search becomes the navigation's (`createPath` keeps its target).
    fn took_path(&mut self, path: &Path, reach_range: i32) {
        self.target_pos = Some(path.target);
        self.reach_range = reach_range;
        self.reset_stuck_timeout();
    }

    /// `getTargetPos`.
    pub fn target_pos(&self) -> Option<BlockPos> {
        self.target_pos
    }

    /// `canNavigateGround` (ground, wall climber and amphibious navigation).
    pub fn can_navigate_ground(&self) -> bool {
        matches!(
            self.kind,
            NavKind::Ground | NavKind::WallClimber | NavKind::Amphibious
        )
    }

    /// `GoalUtils.hasGroundPathNavigation`: a `GroundPathNavigation` (doors).
    pub fn is_ground(&self) -> bool {
        matches!(self.kind, NavKind::Ground | NavKind::WallClimber)
    }

    /// `canFloat` of the node evaluator: water and amphibious navigation ignore `setCanFloat`.
    pub fn floats(&self) -> bool {
        self.can_float && !matches!(self.kind, NavKind::Water { .. } | NavKind::Amphibious)
    }

    fn reset_stuck_timeout(&mut self) {
        self.timeout_cached_node = BlockPos::ZERO;
        self.timeout_timer = 0;
        self.timeout_limit = 0.0;
        self.is_stuck = false;
    }
}

/// `PathNavigation.isStableDestination(pos)` of the mob's navigation.
pub fn is_stable_destination(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    let nav = &t.mob_ref().nav;
    let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
    let solid_below = || {
        t.level
            .block(below)
            .has(hybrid_data::block::flags::SOLID_RENDER)
    };
    match (nav.kind, nav.variant) {
        (NavKind::Water { .. }, _) => !t
            .level
            .block(pos)
            .has(hybrid_data::block::flags::SOLID_RENDER),
        (NavKind::Amphibious, NavVariant::Turtle)
            if super::fam::wildlife::turtle::travelling(t.mob_ref()) =>
        {
            t.level.block(pos).block() == hybrid_data::block::ids::WATER
        }
        (NavKind::Amphibious, _) | (NavKind::Flying, NavVariant::Bee) => {
            !t.level.block(below).is_air()
        }
        // `entityCanStandOn`: a full top face.
        (NavKind::Flying, _) => t.level.block(pos).misc().sturdy_full & 2 != 0,
        (_, NavVariant::Strider) => {
            t.level.block(pos).block() == hybrid_data::block::ids::LAVA || solid_below()
        }
        _ => solid_below(),
    }
}

/// `canUpdatePath` of the navigation kind.
fn can_update_path(t: &Tick<'_, '_>) -> bool {
    let m = t.mob_ref();
    let in_liquid = m.fluids.in_water() || m.fluids.in_lava();
    let passenger = t.ents.vehicle_of(t.id).is_some();
    match m.nav.kind {
        NavKind::Ground | NavKind::WallClimber => t.on_ground() || in_liquid || passenger,
        NavKind::Water { breaching } => breaching || in_liquid,
        NavKind::Amphibious => true,
        NavKind::Flying => m.nav.floats() && in_liquid || !passenger,
        NavKind::None => false,
    }
}

/// `getTempMobPos` of the navigation kind.
fn temp_mob_pos(t: &Tick<'_, '_>) -> Vec3 {
    let p = t.pos();
    let m = t.mob_ref();
    match m.nav.kind {
        NavKind::Water { .. } | NavKind::Amphibious => {
            let height = f64::from(t.core().dims().height);
            return Vec3::new(p.x, p.y + height * 0.5, p.z);
        }
        NavKind::Flying | NavKind::None => return p,
        NavKind::Ground | NavKind::WallClimber => {}
    }
    let y = if m.fluids.in_water() && m.nav.floats() {
        let mut surface = hybrid_base::math::floor(p.y);
        let mut steps = 0;
        loop {
            let state = t
                .level
                .block(BlockPos::containing(p.x, f64::from(surface), p.z));
            if !is_water(state) {
                break;
            }
            surface += 1;
            steps += 1;
            if steps > 16 {
                surface = hybrid_base::math::floor(p.y);
                break;
            }
        }
        surface
    } else {
        hybrid_base::math::floor(p.y + 0.5)
    };
    Vec3::new(p.x, f64::from(y), p.z)
}

/// The mob as the path finder sees it.
fn path_mob(t: &Tick<'_, '_>) -> PathMob {
    let core = t.core();
    let dims = core.dims();
    let m = t.mob_ref();
    let nav = &m.nav;
    let frog = nav.variant == NavVariant::Frog;
    let evaluator = match nav.kind {
        NavKind::Water { breaching } => Evaluator::Swim { breaching },
        NavKind::Amphibious => Evaluator::Amphibious {
            prefers_shallow: frog,
            frog,
        },
        NavKind::Flying => Evaluator::Fly,
        NavKind::Ground | NavKind::WallClimber | NavKind::None => Evaluator::Walk,
    };
    PathMob {
        evaluator,
        can_walk_over_fences: nav.can_walk_over_fences,
        stands_on_lava: nav.stands_on_lava,
        sea_level: t.cx.env.sea_level,
        pos: core.pos(),
        aabb: core.aabb(),
        width: dims.width,
        height: dims.height,
        on_ground: t.on_ground(),
        max_up_step: m.attrs.step_height as f32,
        max_fall_distance: super::living::max_fall_distance(t),
        in_water: m.fluids.in_water(),
        can_float: nav.floats(),
        can_open_doors: nav.can_open_doors,
        // `WaterBoundPathNavigation` cannot pass doors.
        can_pass_doors: nav.can_pass_doors && !matches!(nav.kind, NavKind::Water { .. }),
        home: super::fam::mount::creaking::creaking_home(m),
        xz_distance: m.kind == super::Kind::Warden,
    }
}

/// What the caller of a path search does with the path.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Want {
    /// It needs the path now: the search runs inline.
    Inline,
    /// It asks again for the path (`createPath` in `canUse`): with parallel path finding the
    /// search is queued and its result answers the next request with about the same targets.
    Answer,
    /// It moves along the path (`moveTo`): with parallel path finding the search is queued and
    /// the path is taken at the mob's next tick ([`take_moved_path`]); a wall climber without
    /// a path climbs straight to `climb`.
    Move { speed: f64, climb: Option<BlockPos> },
}

/// The outcome of a path request.
enum Found {
    Path(Option<Path>),
    /// The search waits for the parallel path phase.
    Queued,
}

impl Found {
    fn path(self) -> Option<Path> {
        match self {
            Found::Path(p) => p,
            Found::Queued => None,
        }
    }
}

/// `PathNavigation.createPath(targets, radiusOffset, above, reachRange, maxPathLength)`.
fn create_path(t: &mut Tick<'_, '_>, target: BlockPos, reach_range: i32, want: Want) -> Found {
    create_path_limited(t, &[target], reach_range, None, want)
}

/// `createPath(targets, reachRange)`: a path to the closest reachable of `targets` (no
/// surface adjustment, like Vanilla's set variant).
pub fn create_path_to_any(
    t: &mut Tick<'_, '_>,
    targets: &[BlockPos],
    reach_range: i32,
) -> Option<Path> {
    t.as_nav_owner(|t| create_path_limited(t, targets, reach_range, None, Want::Inline).path())
}

/// `createPath(pos, reachRange, maxPathLength)`: a path to `target` of at most
/// `max_path_length` (no surface adjustment).
pub fn create_path_within(
    t: &mut Tick<'_, '_>,
    target: BlockPos,
    reach_range: i32,
    max_path_length: f32,
) -> Option<Path> {
    t.as_nav_owner(|t| {
        create_path_limited(
            t,
            &[target],
            reach_range,
            Some(max_path_length),
            Want::Inline,
        )
        .path()
    })
}

fn create_path_limited(
    t: &mut Tick<'_, '_>,
    targets: &[BlockPos],
    reach_range: i32,
    max_path_length: Option<f32>,
    want: Want,
) -> Found {
    if targets.is_empty() || t.mob_ref().nav.kind == NavKind::None {
        return Found::Path(None);
    }
    if t.pos().y < f64::from(t.level.min_y()) || !can_update_path(t) {
        return Found::Path(None);
    }
    {
        let nav = &t.mob_ref().nav;
        if let Some(p) = &nav.path
            && !p.is_done()
            && nav.target_pos.is_some_and(|tp| targets.contains(&tp))
        {
            return Found::Path(Some(p.clone()));
        }
    }
    let defer = want != Want::Inline && t.cx.paths.enabled;
    if defer
        && want == Want::Answer
        && let Some(found) = take_answer(t, targets, reach_range, max_path_length)
    {
        return found;
    }
    // Paper's `EntityPathfindEvent` of a new search; cancelled, no path.
    if let Some(&target) = targets.first()
        && !crate::gameplay_actions::entity_pathfind(t.level, t.ents, t.id, target, t.target())
    {
        return Found::Path(None);
    }
    if t.cx.path_budget == 0 {
        return Found::Path(None);
    }
    let mob = path_mob(t);
    crate::mob::fam::brainy::frog::path_search_started(t.mob(), &mob.evaluator);
    let m = t.mob_ref();
    let max_len = max_path_length
        .unwrap_or_else(|| (m.attrs.follow_range as f32).max(m.nav.required_path_length));
    let budget = i32::try_from(t.cx.path_budget).unwrap_or(i32::MAX);
    let max_nodes = (m.nav.max_visited_nodes as f32 * m.nav.max_visited_nodes_multiplier) as i32;
    let search = Search {
        max_path_length: max_len,
        reach_range,
        max_visited_nodes: max_nodes.min(budget),
        malus: super::kinds::pathfinding_malus(m),
        min_y: t.level.min_y(),
    };
    if defer {
        queue(t, mob, targets, search, max_path_length, want);
        return Found::Queued;
    }
    let mut random = m.random.clone();
    let path = t.cx.finder.find_path(
        t.level.game_data(),
        &t.level.view(),
        &mob,
        targets,
        search,
        &mut random,
    );
    t.mob().random = random;
    let visited = t.cx.finder.take_visited();
    if t.cx.path_budget != u64::MAX {
        t.cx.path_budget = t.cx.path_budget.saturating_sub(visited);
    }
    if let Some(p) = &path {
        t.mob().nav.took_path(p, reach_range);
    }
    Found::Path(path)
}

/// Queues a search for the parallel path phase. A limited node budget is charged with the
/// search's node limit now; [`PathQueue::deliver`] carries what it did not use over.
fn queue(
    t: &mut Tick<'_, '_>,
    mob: PathMob,
    targets: &[BlockPos],
    search: Search<'static>,
    max_path_length: Option<f32>,
    want: Want,
) {
    let reserved = if t.cx.path_budget == u64::MAX {
        None
    } else {
        let limit = u64::try_from(search.max_visited_nodes).unwrap_or(0);
        t.cx.path_budget = t.cx.path_budget.saturating_sub(limit);
        Some(limit)
    };
    let at = t.game_time();
    let random = t.mob_ref().random.clone();
    let paths = &mut t.cx.paths;
    paths.ticket = paths.ticket.wrapping_add(1);
    let ticket = paths.ticket;
    paths.requests.push(PathRequest {
        owner: t.id,
        ticket,
        moving: matches!(want, Want::Move { .. }),
        mob,
        targets: targets.to_vec(),
        search,
        random,
        reserved,
    });
    paths.now = at;
    let reach_range = search.reach_range;
    let d = paths.pending.entry(t.id).or_default();
    match want {
        Want::Move { speed, climb } => {
            d.moving = Some(PendingMove {
                ticket,
                at,
                speed,
                reach_range,
                climb,
                result: None,
            });
        }
        Want::Answer | Want::Inline => {
            d.answer = Some(PendingAnswer {
                ticket,
                at,
                targets: targets.to_vec(),
                reach_range,
                max_path_length,
                result: None,
            });
        }
    }
    if matches!(want, Want::Move { .. }) {
        t.mob().nav.move_queued = true;
    }
}

/// Ticks a computed answer stays usable, long enough for a goal that is only evaluated on
/// the active ticks of the dynamic activation.
const ANSWER_TICKS: i64 = 40;

/// The queued answer to a request like this one: its path if computed (targets within two
/// blocks of the asked ones), or [`Found::Queued`] while a search for the same request of this
/// tick waits. `None`: a new search is needed.
fn take_answer(
    t: &mut Tick<'_, '_>,
    targets: &[BlockPos],
    reach_range: i32,
    max_path_length: Option<f32>,
) -> Option<Found> {
    let now = t.game_time();
    let d = t.cx.paths.pending.get_mut(&t.id)?;
    let a = d.answer.as_ref()?;
    let close = a.reach_range == reach_range
        && a.max_path_length == max_path_length
        && a.targets.len() == targets.len()
        && a.targets.iter().zip(targets).all(|(a, b)| {
            (a.x - b.x).abs() <= 2 && (a.y - b.y).abs() <= 2 && (a.z - b.z).abs() <= 2
        });
    if !close || now - a.at > ANSWER_TICKS {
        d.answer = None;
        return None;
    }
    if a.result.is_none() {
        return (a.at == now && a.targets == targets).then_some(Found::Queued);
    }
    let path = d.answer.take().and_then(|a| a.result).flatten();
    if let Some(p) = &path {
        t.mob().nav.took_path(p, reach_range);
    }
    Some(Found::Path(path))
}

/// The start of a mob's tick: the path of a `moveTo` whose search ran in the last parallel
/// path phase becomes the navigation's path, as `moveTo` would have set it.
pub fn take_moved_path(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().nav.move_queued {
        return;
    }
    let now = t.game_time();
    let Some(d) = t.cx.paths.pending.get_mut(&t.id) else {
        t.mob().nav.move_queued = false;
        return;
    };
    if d.moving
        .as_ref()
        .is_some_and(|m| m.result.is_none() && now - m.at <= ANSWER_TICKS)
    {
        return;
    }
    let moving = d.moving.take();
    let nav = &mut t.mob().nav;
    nav.move_queued = false;
    let Some(m) = moving.filter(|m| now - m.at <= ANSWER_TICKS) else {
        return;
    };
    let path = m.result.flatten();
    match &path {
        Some(p) => nav.took_path(p, m.reach_range),
        None => {
            if let Some(block) = m.climb {
                nav.path_to_position = Some(block);
                nav.speed_modifier = m.speed;
                return;
            }
        }
    }
    set_moved_path(t, path, m.speed);
}

impl PathLane {
    /// Runs the lane's searches against `blocks` (a pure read view).
    pub fn run(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        requests: &[PathRequest],
        blocks: &dyn super::physics::Blocks,
    ) {
        self.results.clear();
        for r in requests.iter().skip(self.first).step_by(self.stride.max(1)) {
            let mut random = r.random.clone();
            let path =
                self.finder
                    .find_path(data, blocks, &r.mob, &r.targets, r.search, &mut random);
            self.results.push((path, self.finder.take_visited()));
        }
    }
}

impl PathQueue {
    /// Whether searches wait for the phase.
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// The queued searches and up to `threads` lanes to run them in.
    pub fn lanes(&mut self, threads: usize) -> (&[PathRequest], &mut [PathLane]) {
        let n = threads.clamp(1, self.requests.len().max(1));
        if self.lanes.len() < n {
            self.lanes.resize_with(n, PathLane::default);
        }
        for (i, lane) in self.lanes[..n].iter_mut().enumerate() {
            lane.first = i;
            lane.stride = n;
        }
        self.used = n;
        (&self.requests, &mut self.lanes[..n])
    }

    /// Hands the computed paths to the mobs that asked, in request order; results of
    /// requests a newer one replaced are dropped.
    pub fn deliver(&mut self) {
        let n = self.used.max(1);
        let lanes = n.min(self.lanes.len());
        let mut results: Vec<_> = self.lanes[..lanes]
            .iter_mut()
            .map(|l| std::mem::take(&mut l.results).into_iter())
            .collect();
        for (i, r) in self.requests.drain(..).enumerate() {
            let Some((path, visited)) = results.get_mut(i % n).and_then(Iterator::next) else {
                continue;
            };
            if let Some(reserved) = r.reserved {
                self.carry = self.carry.saturating_add(reserved.saturating_sub(visited));
            }
            let Some(d) = self.pending.get_mut(&r.owner) else {
                continue;
            };
            if r.moving {
                if let Some(m) = &mut d.moving
                    && m.ticket == r.ticket
                {
                    m.result = Some(path);
                }
            } else if let Some(a) = &mut d.answer
                && a.ticket == r.ticket
            {
                a.result = Some(path);
            }
        }
        self.used = 0;
        self.phases = self.phases.wrapping_add(1);
        if self.phases.is_multiple_of(64) {
            // Entries of mobs that are gone or never asked again.
            let now = self.now;
            let fresh = |at: i64| now - at <= ANSWER_TICKS;
            self.pending.retain(|_, d| {
                d.moving.as_ref().is_some_and(|m| fresh(m.at))
                    || d.answer.as_ref().is_some_and(|a| fresh(a.at))
            });
        }
    }

    /// The unused reserved nodes of the last phase (taken once).
    pub fn take_carry(&mut self) -> u64 {
        std::mem::take(&mut self.carry)
    }
}

/// `GroundPathNavigation.findSurfacePosition`.
fn surface_position(t: &Tick<'_, '_>, mut pos: BlockPos) -> BlockPos {
    let level = t.level;
    if level.block(pos).is_air() {
        let mut y = pos.y - 1;
        while y >= level.min_y() && level.block(BlockPos::new(pos.x, y, pos.z)).is_air() {
            y -= 1;
        }
        if y >= level.min_y() {
            return BlockPos::new(pos.x, y + 1, pos.z);
        }
        y = pos.y + 1;
        while y <= level.max_y() && level.block(BlockPos::new(pos.x, y, pos.z)).is_air() {
            y += 1;
        }
        pos = BlockPos::new(pos.x, y, pos.z);
    }
    if !is_solid(level.block(pos)) {
        return pos;
    }
    let mut y = pos.y + 1;
    while y <= level.max_y() && is_solid(level.block(BlockPos::new(pos.x, y, pos.z))) {
        y += 1;
    }
    BlockPos::new(pos.x, y, pos.z)
}

/// `BlockState.isSolid` (legacy solidity).
pub fn is_solid(state: BlockState) -> bool {
    state.has(hybrid_data::block::flags::SOLID)
}

/// `getNavigation().createPath(pos, reachRange)`: ground navigation paths to the surface of
/// the column.
pub fn create_path_to(t: &mut Tick<'_, '_>, pos: BlockPos, reach_range: i32) -> Option<Path> {
    t.as_nav_owner(|t| create_path_to_here(t, pos, reach_range, Want::Inline).path())
}

/// `createPath(pos, reachRange)` of `MeleeAttackGoal.canUse`: with parallel path finding
/// `None` while the search waits (the goal asks again).
pub fn request_path_to(
    t: &mut Tick<'_, '_>,
    pos: BlockPos,
    reach_range: i32,
) -> Option<Option<Path>> {
    t.as_nav_owner(
        |t| match create_path_to_here(t, pos, reach_range, Want::Answer) {
            Found::Path(p) => Some(p),
            Found::Queued => None,
        },
    )
}

/// `createPath(pos, reachRange)` of the mob's own navigation.
fn create_path_to_here(t: &mut Tick<'_, '_>, pos: BlockPos, reach_range: i32, want: Want) -> Found {
    let nav = &t.mob_ref().nav;
    if nav.kind == NavKind::None {
        return Found::Path(None);
    }
    let target = if nav.is_ground() {
        if !t.level.is_loaded(pos) {
            return Found::Path(None);
        }
        if nav.kind == NavKind::WallClimber {
            t.mob().nav.path_to_position = Some(pos);
        }
        if t.mob_ref().nav.can_path_below_surface {
            pos
        } else {
            surface_position(t, pos)
        }
    } else {
        pos
    };
    create_path(t, target, reach_range, want)
}

/// `getNavigation().moveTo(path, speedModifier)`.
pub fn move_to_path(t: &mut Tick<'_, '_>, path: Option<Path>, speed: f64) -> bool {
    t.as_nav_owner(|t| move_to_path_here(t, path, speed))
}

/// `moveTo(path, speedModifier)` of the mob's own navigation: replaces a queued `moveTo`.
fn move_to_path_here(t: &mut Tick<'_, '_>, path: Option<Path>, speed: f64) -> bool {
    t.mob().nav.move_queued = false;
    set_moved_path(t, path, speed)
}

fn set_moved_path(t: &mut Tick<'_, '_>, path: Option<Path>, speed: f64) -> bool {
    let Some(new) = path else {
        t.mob().nav.path = None;
        return false;
    };
    let same = {
        let nav = &mut t.mob().nav;
        let same = nav.path.as_ref().is_some_and(|p| new.same_nodes(&p.nodes));
        if !same {
            nav.path = Some(new);
            t.ents.note_pathing(t.id);
        }
        let nav = &mut t.mob().nav;
        if nav.is_done() {
            return false;
        }
        same
    };
    trim_path(t);
    let pos = temp_mob_pos(t);
    let nav = &mut t.mob().nav;
    if nav.path.as_ref().is_none_or(|p| p.nodes.is_empty()) {
        return false;
    }
    nav.speed_modifier = speed;
    // 26.4 `resetStuckCheck` only for a changed path.
    if !same {
        nav.last_stuck_check = nav.tick;
        nav.last_stuck_check_pos = pos;
    }
    true
}

/// `getNavigation().moveTo(x, y, z, speedModifier)`.
pub fn move_to_pos(t: &mut Tick<'_, '_>, pos: Vec3, speed: f64) -> bool {
    t.as_nav_owner(|t| {
        let block = BlockPos::containing(pos.x, pos.y, pos.z);
        let want = Want::Move { speed, climb: None };
        match create_path_to_here(t, block, 1, want) {
            Found::Path(path) => move_to_path_here(t, path, speed),
            Found::Queued => true,
        }
    })
}

/// `moveTo(entity, reachRange, speedModifier)` (`moveTo(entity, speed)` uses reach range 1); a
/// wall climber without a path climbs straight towards the entity in `moveTo(entity, speed)`.
pub fn move_to_entity(t: &mut Tick<'_, '_>, target: Vec3, reach: i32, speed: f64) -> bool {
    t.as_nav_owner(|t| move_to_entity_here(t, target, reach, speed))
}

fn move_to_entity_here(t: &mut Tick<'_, '_>, target: Vec3, reach: i32, speed: f64) -> bool {
    let block = BlockPos::containing(target.x, target.y, target.z);
    // `WallClimberNavigation.moveTo(entity, speed)` searches with reach range 0 (the plain
    // `moveTo(entity, speed)` with 1) and without a path climbs straight to the entity. Only
    // `MeleeAttackGoal` passes 0 itself: its `moveTo(entity, 0, speed)` is the plain one,
    // which keeps the speed of the last path when it finds none.
    let climber = t.mob_ref().nav.kind == NavKind::WallClimber && reach == 1;
    let reach = if climber { 0 } else { reach };
    let want = Want::Move {
        speed,
        climb: climber.then_some(block),
    };
    let path = match create_path_to_here(t, block, reach, want) {
        Found::Path(path) => path,
        Found::Queued => return true,
    };
    if path.is_none() && climber {
        let nav = &mut t.mob().nav;
        nav.path_to_position = Some(block);
        nav.speed_modifier = speed;
        return true;
    }
    path.is_some() && move_to_path_here(t, path, speed)
}

/// `trimPath`: a node in a cauldron moves up (and the next with it); ground navigation with
/// `avoidSun` ends the path before the first node under the open sky.
fn trim_path(t: &mut Tick<'_, '_>) {
    {
        let level = t.level;
        let nav = &mut t.mob().nav;
        if let Some(path) = &mut nav.path {
            let n = path.nodes.len();
            for i in 0..n {
                let node = path.nodes[i];
                let state = level.block(node.pos());
                if is_cauldron(state) {
                    path.nodes[i].y = node.y + 1;
                    if i + 1 < n && node.y >= path.nodes[i + 1].y {
                        path.nodes[i + 1].y = node.y + 1;
                    }
                }
            }
        }
    }
    if !t.mob_ref().nav.avoid_sun || !t.mob_ref().nav.is_ground() {
        return;
    }
    let p = t.pos();
    if can_see_sky(t.level, BlockPos::containing(p.x, p.y + 0.5, p.z)) {
        return;
    }
    let level = t.level;
    let nav = &mut t.mob().nav;
    if let Some(path) = &mut nav.path
        && let Some(i) = path.nodes.iter().position(|n| can_see_sky(level, n.pos()))
    {
        path.nodes.truncate(i);
    }
}

/// `#minecraft:cauldrons`.
fn is_cauldron(state: BlockState) -> bool {
    matches!(
        state.block().name(),
        names::block::CAULDRON
            | names::block::WATER_CAULDRON
            | names::block::LAVA_CAULDRON
            | names::block::POWDER_SNOW_CAULDRON
    )
}

/// `PathNavigation.tick` of the mob's navigation kind.
pub fn tick(t: &mut Tick<'_, '_>) {
    let kind = t.mob_ref().nav.kind;
    if kind == NavKind::None || t.mob_ref().nav.paused {
        return;
    }
    // `CreakingPathNavigation.tick`: nothing while it is frozen.
    if t.mob_ref().kind == super::Kind::Creaking
        && !super::fam::mount::creaking::can_move(t.mob_ref())
    {
        return;
    }
    if kind == NavKind::WallClimber && t.mob_ref().nav.is_done() {
        wall_climber_idle(t);
        return;
    }
    t.mob().nav.tick += 1;
    if t.mob_ref().nav.has_delayed_recomputation {
        recompute_path(t);
    }
    if t.mob_ref().nav.is_done() {
        return;
    }
    let width = t.core().dims().width;
    if can_update_path(t) {
        follow_the_path(t);
    } else if kind == NavKind::Flying {
        // `FlyingPathNavigation.tick`: advance when inside the next node's block.
        let b = t.block_pos();
        let nav = &mut t.mob().nav;
        if let Some(path) = &mut nav.path
            && !path.is_done()
        {
            let pos = path.next_entity_pos(width);
            if b.x == hybrid_base::math::floor(pos.x)
                && b.y == hybrid_base::math::floor(pos.y)
                && b.z == hybrid_base::math::floor(pos.z)
            {
                path.next += 1;
            }
        }
    } else {
        let mob_pos = temp_mob_pos(t);
        let on_ground = t.on_ground();
        let nav = &mut t.mob().nav;
        if let Some(path) = &mut nav.path
            && !path.is_done()
        {
            let pos = path.next_entity_pos(width);
            if mob_pos.y > pos.y
                && !on_ground
                && hybrid_base::math::floor(mob_pos.x) == hybrid_base::math::floor(pos.x)
                && hybrid_base::math::floor(mob_pos.z) == hybrid_base::math::floor(pos.z)
            {
                // 26.4 `advancePath`: also `resetStuckCheck`.
                path.next += 1;
                nav.last_stuck_check = nav.tick;
                nav.last_stuck_check_pos = mob_pos;
            }
        }
    }
    let target = {
        let nav = &t.mob_ref().nav;
        match &nav.path {
            Some(p) if !p.is_done() => Some(p.next_entity_pos(width)),
            _ => None,
        }
    };
    if let Some(target) = target {
        let y = match kind {
            NavKind::Ground | NavKind::WallClimber => ground_y(t, target),
            _ => target.y,
        };
        let speed = t.mob_ref().nav.speed_modifier;
        t.mob()
            .move_ctl
            .set_wanted_position(Vec3::new(target.x, y, target.z), speed);
    }
}

/// `WallClimberNavigation.tick` without a path: climbs straight to `pathToPosition`.
fn wall_climber_idle(t: &mut Tick<'_, '_>) {
    let Some(to) = t.mob_ref().nav.path_to_position else {
        return;
    };
    let p = t.pos();
    let width = f64::from(t.core().dims().width);
    let near = |b: BlockPos| {
        let c = Vec3::new(
            f64::from(b.x) + 0.5,
            f64::from(b.y) + 0.5,
            f64::from(b.z) + 0.5,
        );
        c.distance_to_sqr(p) < width * width
    };
    let above_column = BlockPos::containing(f64::from(to.x), p.y, f64::from(to.z));
    if !near(to) && (p.y <= f64::from(to.y) || !near(above_column)) {
        let speed = t.mob_ref().nav.speed_modifier;
        let at = Vec3::new(f64::from(to.x), f64::from(to.y), f64::from(to.z));
        t.mob().move_ctl.set_wanted_position(at, speed);
    } else {
        t.mob().nav.path_to_position = None;
    }
}

/// `getGroundY`.
fn ground_y(t: &Tick<'_, '_>, target: Vec3) -> f64 {
    let pos = BlockPos::containing(target.x, target.y, target.z);
    if t.level
        .block(BlockPos::new(pos.x, pos.y - 1, pos.z))
        .is_air()
    {
        target.y
    } else {
        path::floor_level(t.level, pos)
    }
}

/// `canCutCorner`.
fn can_cut_corner(nav: &Navigation, kind: PathType) -> bool {
    if nav.variant == NavVariant::Frog && kind == PathType::WaterBorder {
        return false;
    }
    kind != PathType::FireInNeighbor
        && kind != PathType::DamagingInNeighbor
        && kind != PathType::WalkableDoor
}

/// `canMoveDirectly(start, stop)`: water, amphibious (in a liquid) and flying navigation move
/// straight when nothing collides (`isClearForMovementBetween`).
fn can_move_directly(t: &Tick<'_, '_>, start: Vec3, stop: Vec3) -> bool {
    let m = t.mob_ref();
    let fluids = match m.nav.kind {
        NavKind::Water { .. } => false,
        NavKind::Amphibious if m.fluids.in_water() || m.fluids.in_lava() => false,
        NavKind::Flying => m.nav.variant != NavVariant::BabyHappyGhast,
        _ => return false,
    };
    let height = f64::from(t.core().dims().height);
    let to = Vec3::new(stop.x, stop.y + height * 0.5, stop.z);
    let blocks = t.level as &dyn super::physics::Blocks;
    if fluids {
        super::physics::clip_fluids(blocks, start, to).is_none()
    } else {
        super::physics::clip(blocks, start, to).is_none()
    }
}

/// `followThePath`.
fn follow_the_path(t: &mut Tick<'_, '_>) {
    let mob_pos = temp_mob_pos(t);
    let width = t.core().dims().width;
    let pos = t.pos();
    let max_vertical = if matches!(t.mob_ref().nav.kind, NavKind::Water { .. }) {
        0.5
    } else {
        1.0
    };
    let (close, cut, direct_to) = {
        let nav = &mut t.mob().nav;
        nav.max_distance_to_waypoint = if width > 0.75 {
            width / 2.0
        } else {
            0.75 - width / 2.0
        };
        let Some(path) = &nav.path else {
            return;
        };
        let Some(node) = path.nodes.get(path.next) else {
            return;
        };
        let max = f64::from(nav.max_distance_to_waypoint);
        let close = (pos.x - (f64::from(node.x) + 0.5)).abs() < max
            && (pos.z - (f64::from(node.z) + 0.5)).abs() < max
            && (pos.y - f64::from(node.y)).abs() < max_vertical;
        (
            close,
            can_cut_corner(nav, node.kind),
            path.next_entity_pos(width),
        )
    };
    let advance = close || cut && should_target_next_node(t, mob_pos, direct_to);
    if advance {
        // 26.4 `advancePath`: also `resetStuckCheck`.
        let nav = &mut t.mob().nav;
        if let Some(path) = &mut nav.path {
            path.next += 1;
            nav.last_stuck_check = nav.tick;
            nav.last_stuck_check_pos = mob_pos;
        }
    }
    do_stuck_detection(t, mob_pos);
}

/// `shouldTargetNextNodeInDirection`.
#[allow(
    clippy::neg_cmp_op_on_partial_ord,
    reason = "Java's negated comparison, which lets NaN through like Vanilla"
)]
fn should_target_next_node(t: &Tick<'_, '_>, mob: Vec3, next_entity_pos: Vec3) -> bool {
    let Some(path) = &t.mob_ref().nav.path else {
        return false;
    };
    if path.next + 1 >= path.nodes.len() {
        return false;
    }
    let bottom =
        |n: &path::PathNode| Vec3::new(f64::from(n.x) + 0.5, f64::from(n.y), f64::from(n.z) + 0.5);
    let current = bottom(&path.nodes[path.next]);
    if mob.distance_to_sqr(current) >= 4.0 {
        return false;
    }
    if can_move_directly(t, mob, next_entity_pos) {
        return true;
    }
    let next = bottom(&path.nodes[path.next + 1]);
    let to_current = current - mob;
    let to_next = next - mob;
    let cur_sqr = to_current.length_sqr();
    let next_sqr = to_next.length_sqr();
    if !(next_sqr < cur_sqr) && !(cur_sqr < 0.5) {
        return false;
    }
    to_next.normalize().dot(to_current.normalize()) < 0.0
}

/// `doStuckDetection`.
fn do_stuck_detection(t: &mut Tick<'_, '_>, mob_pos: Vec3) {
    let time = t.game_time();
    let m = t.mob();
    let speed = m.speed;
    let nav = &mut m.nav;
    if nav.tick - nav.last_stuck_check > 100 {
        let effective = if speed >= 1.0 { speed } else { speed * speed };
        let threshold = f64::from(effective * 100.0 * 0.25);
        if mob_pos.distance_to_sqr(nav.last_stuck_check_pos) < threshold * threshold {
            nav.is_stuck = true;
            nav.stop();
        } else {
            nav.is_stuck = false;
        }
        nav.last_stuck_check = nav.tick;
        nav.last_stuck_check_pos = mob_pos;
    }
    let node = match &nav.path {
        Some(p) if !p.is_done() => p.nodes[p.next].pos(),
        _ => return,
    };
    if node == nav.timeout_cached_node {
        nav.timeout_timer += time - nav.last_timeout_check;
    } else {
        nav.timeout_cached_node = node;
        let center = Vec3::new(
            f64::from(node.x) + 0.5,
            f64::from(node.y),
            f64::from(node.z) + 0.5,
        );
        let dist = mob_pos.distance_to_sqr(center).sqrt();
        nav.timeout_limit = if speed > 0.0 {
            dist / f64::from(speed) * 20.0
        } else {
            0.0
        };
    }
    let timer = nav.timeout_timer as f64;
    if nav.timeout_limit > 0.0 && timer > nav.timeout_limit * 3.0 {
        nav.reset_stuck_timeout();
        nav.stop();
    }
    nav.last_timeout_check = time;
}

#[cfg(test)]
mod tests;
