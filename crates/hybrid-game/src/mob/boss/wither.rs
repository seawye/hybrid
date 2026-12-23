//! The wither (`WitherBoss`): summoning, the charge-up, its heads and skulls, block breaking
//! and the boss bar.
//!
//! It flies with the shared `FlyingPathNavigation` and `FlyingMoveControl(this, 10, false)`;
//! it also steers itself towards its target in `aiStep`.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ArmorStand, Game};
use hybrid_data::names;

use std::sync::OnceLock;

use crate::hooks::codes::spawn_reason;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::{BlockState, ids as block_ids};
use hybrid_data::entity::ids as entity_ids;
use hybrid_nbt::{Compound, Tag};
use hybrid_world::entity::{EntityId, NewEntity, Rotation};

use super::data;
use super::special::SpecialData;
use crate::level::explosion::BlockResistance;
use crate::level::{Level, update};
use crate::mob::goals::{Goal, flag};
use crate::mob::nav;
use crate::mob::path::{malus_of, path_type_static};
use crate::state::Entities;

mod skull;
pub use skull::*;

use crate::mob::{ExplosionRequest, Kind, MobContext, MobData, Tick, WorldAction, kinds, living};
use crate::rules::{Difficulty, Rule};
use crate::state::context::Env;
use crate::state::damage::{DamageSource, tag};

/// `INVULNERABLE_TICKS`: the charge-up after summoning.
pub const INVULNERABLE_TICKS: i32 = 220;

/// `LevelEvent` ids the wither uses.
mod event {
    pub const WITHER_BREAK_BLOCK: i32 = 1022;
    pub const WITHER_SPAWNED: i32 = 1023;
    pub const WITHER_SHOOT: i32 = 1024;
    pub const BLOCK_DESTROY: i32 = 2001;
}

pub use crate::state::mob::boss::wither::{State, WitherGoal};

impl State {
    /// `isPowered` needs the health; see [`is_powered`].
    fn target(&self, head: usize) -> Option<EntityId> {
        self.targets.get(head).copied().flatten().map(|(id, _)| id)
    }
}

/// `isPowered`: at or below half health.
pub fn is_powered(m: &MobData) -> bool {
    m.health <= m.max_health() / 2.0
}

fn state(m: &MobData) -> Option<&State> {
    m.boss.wither()
}

fn state_mut(m: &mut MobData) -> Option<&mut State> {
    m.boss.wither_mut()
}

/// Whether an entity type is in `#wither_friends` (`#undead`: `#skeletons`, `#zombies`, the
/// wither and the phantom).
pub fn is_wither_friend(
    game_data: Option<&hybrid_gamedata::GameData>,
    kind: hybrid_data::entity::EntityTypeId,
) -> bool {
    static IDS: OnceLock<Vec<u16>> = OnceLock::new();
    // Without data packs: Vanilla's tag.
    const FRIENDS: [&str; 17] = [
        names::entity_type::SKELETON,
        names::entity_type::STRAY,
        names::entity_type::WITHER_SKELETON,
        names::entity_type::SKELETON_HORSE,
        names::entity_type::BOGGED,
        names::entity_type::PARCHED,
        names::entity_type::ZOMBIE_HORSE,
        names::entity_type::CAMEL_HUSK,
        names::entity_type::ZOMBIE,
        names::entity_type::ZOMBIE_VILLAGER,
        names::entity_type::ZOMBIFIED_PIGLIN,
        names::entity_type::ZOGLIN,
        names::entity_type::DROWNED,
        names::entity_type::HUSK,
        names::entity_type::ZOMBIE_NAUTILUS,
        names::entity_type::WITHER,
        names::entity_type::PHANTOM,
    ];
    if let Some(b) = crate::tags::entity_known(
        game_data,
        kind,
        hybrid_data::tags::entity_type::WITHER_FRIENDS,
    ) {
        return b;
    }
    IDS.get_or_init(|| {
        FRIENDS
            .iter()
            .filter_map(|n| hybrid_data::registry::ENTITY_TYPE.id(n))
            .collect()
    })
    .contains(&kind.0)
}

/// `WitherBoss.canDestroy(state)`: not air and not `#wither_immune`.
pub fn can_destroy(state: BlockState) -> bool {
    !state.is_air() && !crate::block::block_tags().wither_immune.contains(state)
}

// --- Spawning -------------------------------------------------------------------------------

/// Whether `state` is a wither skeleton skull (floor or wall).
pub fn is_wither_skull(state: BlockState) -> bool {
    state.is(block_ids::WITHER_SKELETON_SKULL) || state.is(block_ids::WITHER_SKELETON_WALL_SKULL)
}

/// A cell of the wither pattern (`BlockPatternBuilder.aisle("^^^", "###", "~#~")`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Skull,
    Base,
    Air,
    /// ` `: any block.
    Any,
}

const PATTERN: [[Cell; 3]; 3] = [
    [Cell::Skull, Cell::Skull, Cell::Skull],
    [Cell::Base, Cell::Base, Cell::Base],
    [Cell::Air, Cell::Base, Cell::Air],
];

/// A found pattern (`BlockPatternMatch`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternMatch {
    pub front_top_left: BlockPos,
    pub forwards: Direction,
    pub up: Direction,
}

fn step(d: Direction) -> (i32, i32, i32) {
    let [x, y, z] = d.normal();
    (x, y, z)
}

/// `BlockPattern.translateAndRotate`.
fn translate(
    origin: BlockPos,
    forwards: Direction,
    up: Direction,
    right: i32,
    down: i32,
) -> BlockPos {
    let f = step(forwards);
    let u = step(up);
    // `forwards.cross(up)`.
    let r = (
        f.1 * u.2 - f.2 * u.1,
        f.2 * u.0 - f.0 * u.2,
        f.0 * u.1 - f.1 * u.0,
    );
    BlockPos::new(
        origin.x + u.0 * -down + r.0 * right,
        origin.y + u.1 * -down + r.1 * right,
        origin.z + u.2 * -down + r.2 * right,
    )
}

impl PatternMatch {
    /// `getBlock(right, down, 0)`.
    pub fn block(&self, right: i32, down: i32) -> BlockPos {
        translate(self.front_top_left, self.forwards, self.up, right, down)
    }
}

fn cell_matches(level: &Level, cell: Cell, pos: BlockPos) -> bool {
    if !level.is_loaded(pos) {
        return false;
    }
    let state = level.block(pos);
    match cell {
        Cell::Skull => is_wither_skull(state),
        Cell::Base => crate::block::block_tags()
            .wither_summon_base_blocks
            .contains(state),
        Cell::Air => state.is_air(),
        Cell::Any => true,
    }
}

/// `getOrCreateWitherBase`: the pattern without its skulls.
const BASE_PATTERN: [[Cell; 3]; 3] = [
    [Cell::Any, Cell::Any, Cell::Any],
    [Cell::Base, Cell::Base, Cell::Base],
    [Cell::Air, Cell::Base, Cell::Air],
];

/// `WitherSkullBlock.canSpawnMob` of a dispensed wither skeleton skull: high enough, not
/// Peaceful, and the base pattern around `pos`.
pub fn can_spawn_mob(level: &Level, pos: BlockPos, difficulty: Difficulty) -> bool {
    pos.y >= level.min_y() + 2
        && difficulty != Difficulty::Peaceful
        && find_with(level, pos, &BASE_PATTERN).is_some()
}

/// `BlockPattern.find(level, origin)` of the full wither pattern.
pub fn find_pattern(level: &Level, origin: BlockPos) -> Option<PatternMatch> {
    find_with(level, origin, &PATTERN)
}

fn find_with(level: &Level, origin: BlockPos, pattern: &[[Cell; 3]; 3]) -> Option<PatternMatch> {
    // `BlockPos.betweenClosed(origin, origin + 2)`: x fastest, then y, then z.
    for dz in 0..3 {
        for dy in 0..3 {
            for dx in 0..3 {
                let test = BlockPos::new(origin.x + dx, origin.y + dy, origin.z + dz);
                for forwards in Direction::ALL {
                    for up in Direction::ALL {
                        if up == forwards || up == forwards.opposite() {
                            continue;
                        }
                        let all = (0..3).all(|x| {
                            (0..3).all(|y| {
                                cell_matches(
                                    level,
                                    pattern[y as usize][x as usize],
                                    translate(test, forwards, up, x, y),
                                )
                            })
                        });
                        if all {
                            return Some(PatternMatch {
                                front_top_left: test,
                                forwards,
                                up,
                            });
                        }
                    }
                }
            }
        }
    }
    None
}

/// `WitherSkullBlock.checkSpawn`: a wither skeleton skull placed at `pos` that completes the
/// pattern clears it and summons a charging wither. Returns the new wither.
pub fn check_spawn(
    level: &mut Level,
    pos: BlockPos,
    difficulty: Difficulty,
    seed: i64,
) -> Option<EntityId> {
    let level_data = level.game_data_arc().cloned();
    if !is_wither_skull(level.block(pos))
        || pos.y < level.min_y()
        || difficulty == Difficulty::Peaceful
    {
        return None;
    }
    let found = find_pattern(level, pos)?;
    let mut m = MobData::new(Kind::Wither, seed);
    // `CarvedPumpkinBlock.clearPatternBlocks`.
    for x in 0..3 {
        for y in 0..3 {
            let p = found.block(x, y);
            let state = level.block(p);
            level.set_block(p, BlockState::AIR, update::CLIENTS);
            level.level_event(None, event::BLOCK_DESTROY, p, i32::from(state.0));
        }
    }
    let spawn = found.block(1, 2);
    let yaw = if matches!(found.forwards, Direction::East | Direction::West) {
        0.0
    } else {
        90.0
    };
    make_invulnerable(&mut m);
    m.y_body_rot = yaw;
    let uuid = crate::seeds::new_uuid(&level.seeds);
    let network_ids = std::sync::Arc::clone(level.network_ids_arc());
    let id = crate::mob::spawn(
        &mut level.entities,
        &network_ids,
        uuid,
        Vec3::new(
            f64::from(spawn.x) + 0.5,
            f64::from(spawn.y) + 0.55,
            f64::from(spawn.z) + 0.5,
        ),
        // `snapTo` turns the wither only: the head keeps the constructor's yaw.
        Rotation {
            y_rot: yaw,
            x_rot: 0.0,
            y_head_rot: crate::mob::constructor_y_rot(seed),
        },
        m,
    );
    level.spawned(id, crate::hooks::codes::spawn_reason::TRIGGERED, 0);
    // `SUMMONED_ENTITY` for the players within 50 blocks of the wither's box.
    if let Some(b) = level.entities.store.get(id).map(|e| e.aabb()) {
        let near = crate::mob::animal::players_in(&level.entities, &b.inflate(50.0, 50.0, 50.0));
        crate::mob::animal::award_summoned(level_data.as_deref(), &mut level.entities, &near, id);
    }
    // `CarvedPumpkinBlock.updatePatternBlocks`.
    for x in 0..3 {
        for y in 0..3 {
            level.update_neighbors_at(found.block(x, y), block_ids::AIR);
        }
    }
    Some(id)
}

/// `makeInvulnerable`: the charge-up with a third of the health.
pub fn make_invulnerable(m: &mut MobData) {
    let max = m.max_health();
    m.health = max / 3.0;
    if let Some(s) = state_mut(m) {
        s.invulnerable_ticks = INVULNERABLE_TICKS;
    }
}

const ATTACK_INTERVAL: i32 = 40;
const ATTACK_RADIUS: f32 = 20.0;

impl WitherGoal {
    /// The control flags.
    pub fn flags(&self) -> u8 {
        match self {
            WitherGoal::DoNothing => flag::MOVE | flag::JUMP | flag::LOOK,
            WitherGoal::RangedAttack { .. } => flag::MOVE | flag::LOOK,
            WitherGoal::RandomFly { .. } => flag::MOVE,
            WitherGoal::NearestLiving { .. } => flag::TARGET,
        }
    }

    /// `requiresUpdateEveryTick`.
    pub fn every_tick(&self) -> bool {
        matches!(self, WitherGoal::RangedAttack { .. })
    }
}

/// `registerGoals`.
pub fn register_goals(m: &mut MobData) {
    let bar = crate::seeds::random_uuid(&mut m.random);
    if let Some(s) = state_mut(m) {
        s.bar_id = bar;
    }
    m.goals.add(0, Goal::Wither(WitherGoal::DoNothing));
    m.goals.add(
        2,
        Goal::Wither(WitherGoal::RangedAttack {
            target: None,
            attack_time: -1,
            see_time: 0,
        }),
    );
    m.goals.add(
        5,
        Goal::Wither(WitherGoal::RandomFly { wanted: Vec3::ZERO }),
    );
    m.goals.add(6, Goal::look_at_player(8.0));
    m.goals.add(7, Goal::random_look());
    m.targets.add(1, Goal::hurt_by(false));
    m.targets.add(
        2,
        Goal::Wither(WitherGoal::NearestLiving {
            found: None,
            target_mob: None,
        }),
    );
    // `FlyingMoveControl(this, 10, false)`; `FlyingPathNavigation` with `setCanOpenDoors(false)`
    // and `setCanFloat(true)`.
    m.move_ctl.kind = nav::MoveKind::Flying {
        max_turn: 10,
        hovers: false,
    };
    m.nav.kind = nav::NavKind::Flying;
    m.nav.can_open_doors = false;
    m.nav.can_float = true;
}

fn invulnerable_ticks(t: &Tick<'_, '_>) -> i32 {
    state(t.mob_ref()).map_or(0, |s| s.invulnerable_ticks)
}

/// `LivingEntity.canAttack(target)` (players: not in peaceful, not creative or spectator).
fn can_attack(ents: &Entities, env: &Env<'_>, me: EntityId, target: EntityId) -> bool {
    if target == me || crate::mob::entity_nbt::is_invulnerable(ents, target) {
        return false;
    }
    if let Some(p) = ents.player(target) {
        if env.difficulty == Difficulty::Peaceful {
            return false;
        }
        return !p.survival.is_dead_or_dying() && !p.unseen_or_creative();
    }
    ents.mob(target)
        .is_some_and(|m| m.is_alive() && Game::stand_attackable(m))
}

/// `TargetingConditions.forCombat().range(range).selector(LIVING_ENTITY_SELECTOR)` with
/// `wither` as the targeter.
fn test_target(t: &mut Tick<'_, '_>, target: EntityId, range: f64) -> bool {
    let me = t.id;
    let Some(e) = t.ents.store.get(target) else {
        return false;
    };
    if is_wither_friend(t.level.game_data(), e.kind()) {
        return false;
    }
    if let Some(p) = t.ents.player(target)
        && p.unseen()
    {
        return false;
    }
    if !can_attack(t.ents, t.env, me, target) {
        return false;
    }
    let target_pos = e.pos();
    if range > 0.0 {
        // `getVisibilityPercent`: sneaking, invisibility with the armour cover, mob heads.
        let modifier = crate::mob::brain::sensing::visibility_percent(t, target);
        let visible = (range * modifier).max(2.0);
        if t.pos().distance_to_sqr(target_pos) > visible * visible {
            return false;
        }
    }
    living::has_line_of_sight(t, target)
}

/// The living entities (players and mobs) in `area`, in section order.
fn living_in(t: &mut Tick<'_, '_>, area: &Aabb) -> Vec<EntityId> {
    let mut out = std::mem::take(&mut t.cx.ids);
    out.clear();
    let ents = &*t.ents;
    ents.store.for_each_in(area, false, |id| {
        if ents.mob(id).is_some() || ents.player(id).is_some() {
            out.push(id);
        }
    });
    let found = out.clone();
    t.cx.ids = out;
    found
}

/// `canUse`.
pub fn goal_can_use(t: &mut Tick<'_, '_>, g: &mut WitherGoal) -> bool {
    match g {
        WitherGoal::DoNothing => invulnerable_ticks(t) > 0,
        WitherGoal::RangedAttack { target, .. } => {
            let best = t.target().filter(|&id| t.other(id).is_some());
            *target = best;
            best.is_some()
        }
        WitherGoal::RandomFly { wanted } => {
            if t.mob_ref().no_action_time >= 100 {
                return false;
            }
            if t.mob()
                .random
                .next_int_bounded(crate::mob::goals::reduced(120))
                != 0
            {
                return false;
            }
            match random_fly_position(t) {
                Some(p) => {
                    *wanted = p;
                    true
                }
                None => false,
            }
        }
        WitherGoal::NearestLiving { found, .. } => {
            let range = t.mob_ref().attrs.follow_range;
            let area = t.aabb().inflate(range, range, range);
            let candidates = living_in(t, &area);
            let p = t.pos();
            let at = Vec3::new(p.x, t.eye_y(), p.z);
            let mut best: Option<(EntityId, f64)> = None;
            for id in candidates {
                if !test_target(t, id, range) {
                    continue;
                }
                let Some(e) = t.ents.store.get(id) else {
                    continue;
                };
                let d = e.pos().distance_to_sqr(at);
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((id, d));
                }
            }
            *found = best.map(|(id, _)| id);
            found.is_some()
        }
    }
}

/// `canContinueToUse`.
pub fn goal_can_continue(t: &mut Tick<'_, '_>, g: &mut WitherGoal) -> bool {
    match g {
        WitherGoal::DoNothing => invulnerable_ticks(t) > 0,
        WitherGoal::RangedAttack { target, .. } => {
            let previous = *target;
            if goal_can_use(t, g) {
                return true;
            }
            let alive = previous.is_some_and(|id| t.other(id).is_some());
            if let WitherGoal::RangedAttack { target, .. } = g {
                *target = previous;
            }
            alive && !t.mob_ref().nav.is_done()
        }
        WitherGoal::RandomFly { .. } => !t.mob_ref().nav.is_done(),
        WitherGoal::NearestLiving { target_mob, .. } => {
            // `TargetGoal.canContinueToUse` without `mustSee`.
            let Some(target) = t.target().or(*target_mob) else {
                return false;
            };
            if !can_attack(t.ents, t.env, t.id, target) {
                return false;
            }
            let Some(o) = t.other(target) else {
                return false;
            };
            let range = t.mob_ref().attrs.follow_range;
            if t.pos().distance_to_sqr(o.pos) > range * range {
                return false;
            }
            t.mob().target = Some(target);
            true
        }
    }
}

/// `start`.
pub fn goal_start(t: &mut Tick<'_, '_>, g: &mut WitherGoal) {
    match g {
        WitherGoal::DoNothing | WitherGoal::RangedAttack { .. } => {}
        WitherGoal::RandomFly { wanted } => {
            let w = *wanted;
            nav::move_to_pos(t, w, 1.0);
        }
        WitherGoal::NearestLiving { found, .. } => {
            let reason = crate::mob::goals::closest_reason(t, *found);
            crate::mob::goals::set_target_why(t, *found, reason);
        }
    }
}

/// `stop`.
pub fn goal_stop(t: &mut Tick<'_, '_>, g: &mut WitherGoal) {
    match g {
        WitherGoal::DoNothing => {}
        WitherGoal::RangedAttack {
            target,
            attack_time,
            see_time,
        } => {
            *target = None;
            *see_time = 0;
            *attack_time = -1;
        }
        WitherGoal::RandomFly { .. } => t.mob().nav.stop(),
        WitherGoal::NearestLiving { target_mob, .. } => {
            t.mob().target = None;
            *target_mob = None;
        }
    }
}

/// `tick`.
pub fn goal_tick(t: &mut Tick<'_, '_>, g: &mut WitherGoal) {
    let WitherGoal::RangedAttack {
        target: Some(target),
        attack_time,
        see_time,
    } = g
    else {
        return;
    };
    let target = *target;
    let Some(o) = t.other(target) else {
        return;
    };
    let dist_sqr = t.pos().distance_to_sqr(o.pos);
    let sees = living::has_line_of_sight(t, target);
    if sees {
        *see_time += 1;
    } else {
        *see_time = 0;
    }
    let radius_sqr = f64::from(ATTACK_RADIUS * ATTACK_RADIUS);
    if dist_sqr <= radius_sqr && *see_time >= 5 {
        t.mob().nav.stop();
    } else {
        nav::move_to_entity(t, o.pos, 1, 1.0);
    }
    t.mob()
        .look
        .set_look_at(Vec3::new(o.pos.x, o.eye_y, o.pos.z), 30.0, 30.0);
    *attack_time -= 1;
    if *attack_time == 0 {
        if !sees {
            return;
        }
        // `performRangedAttack(target, power)`: the power does not matter to the wither.
        perform_ranged_attack_at(t, 0, target);
        // `Mth.floor(dist * (max - min) + min)` with min = max.
        *attack_time = ATTACK_INTERVAL;
    } else if *attack_time < 0 {
        // `Mth.floor(Mth.lerp(dist / radius, min, max))` with min = max.
        *attack_time = ATTACK_INTERVAL;
    }
}

// --- Navigation and movement ----------------------------------------------------------------

/// `RandomPos.generateRandomDirectionWithinRadians`.
fn direction_within_radians(
    random: &mut LegacyRandom,
    max_dist: f64,
    vertical: i32,
    flying_height: i32,
    xd: f64,
    zd: f64,
    max_radians: f64,
) -> Option<(i32, i32, i32)> {
    let center = hybrid_base::math::atan2(zd, xd) - f64::from(std::f32::consts::FRAC_PI_2);
    let y_radians = center + f64::from(2.0 * random.next_float() - 1.0) * max_radians;
    let dist = hybrid_base::math::lerp(random.next_double().sqrt(), 0.0, max_dist)
        * std::f64::consts::SQRT_2;
    let xt = -dist * hybrid_base::jmath::sin(y_radians);
    let zt = dist * hybrid_base::jmath::cos(y_radians);
    if xt.abs() > max_dist || zt.abs() > max_dist {
        return None;
    }
    let yt = random.next_int_bounded(2 * vertical + 1) - vertical + flying_height;
    let p = BlockPos::containing(xt, f64::from(yt), zt);
    Some((p.x, p.y, p.z))
}

fn is_solid(level: &Level, pos: BlockPos) -> bool {
    nav::is_solid(level.block(pos))
}

fn has_malus(t: &Tick<'_, '_>, pos: BlockPos) -> bool {
    let kind = path_type_static(t.level, t.level.min_y(), pos.x, pos.y, pos.z);
    malus_of(t.mob_ref().kind.malus(), kind) != 0.0
}

/// `entityCanStandOn`: the block's top face is full.
fn can_stand_on(level: &Level, pos: BlockPos) -> bool {
    level
        .block(pos)
        .collision_shape()
        .iter()
        .any(|b| b[0] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[5] >= 1.0 && b[4] >= 1.0)
}

/// `WaterAvoidingRandomFlyingGoal.getPosition`: `HoverRandomPos`, else `AirAndWaterRandomPos`.
fn random_fly_position(t: &mut Tick<'_, '_>) -> Option<Vec3> {
    // `getViewVector(0)`: the pitch and head yaw of the tick start (`xRotO`, `yHeadRotO`).
    let rot = t.core().rot();
    let dir = crate::mob::randompos::view_vector(rot.x_rot, rot.y_head_rot);
    let half_pi = f64::from(std::f32::consts::FRAC_PI_2);
    let p = t.pos();
    let level = t.level;
    let max_y = level.max_y();
    let min_y = level.min_y();
    let best = |t: &mut Tick<'_, '_>,
                produce: &mut dyn FnMut(&mut Tick<'_, '_>) -> Option<BlockPos>| {
        let mut best: Option<(BlockPos, f64)> = None;
        for _ in 0..10 {
            if let Some(pos) = produce(t) {
                let value = kinds::walk_target_value(t.mob_ref().kind, t.level, &t.cx.env, pos);
                if best.is_none_or(|(_, b)| value > b) {
                    best = Some((pos, value));
                }
            }
        }
        best.map(|(b, _)| Vec3::new(f64::from(b.x) + 0.5, f64::from(b.y), f64::from(b.z) + 0.5))
    };
    // `HoverRandomPos.getPos(mob, 8, 7, x, z, PI / 2, 3, 1)`.
    let hover = best(t, &mut |t| {
        let (x, y, z) =
            direction_within_radians(&mut t.mob().random, 8.0, 7, 0, dir.x, dir.z, half_pi)?;
        let pos = BlockPos::containing(f64::from(x) + p.x, f64::from(y) + p.y, f64::from(z) + p.z);
        if pos.y < min_y || pos.y > max_y || !can_stand_on(t.level, pos) {
            return None;
        }
        let amount = t.mob().random.next_int_bounded(3) + 1;
        let pos = move_up_to_above_solid(t.level, pos, amount, max_y);
        let water = crate::mob::is_water(t.level.block(pos));
        (!water && !has_malus(t, pos)).then_some(pos)
    });
    if hover.is_some() {
        return hover;
    }
    // `AirAndWaterRandomPos.getPos(mob, 8, 4, -2, x, z, PI / 2)`.
    best(t, &mut |t| {
        let (x, y, z) =
            direction_within_radians(&mut t.mob().random, 8.0, 4, -2, dir.x, dir.z, half_pi)?;
        let pos = BlockPos::containing(f64::from(x) + p.x, f64::from(y) + p.y, f64::from(z) + p.z);
        if pos.y < min_y || pos.y > max_y {
            return None;
        }
        let pos = move_up_out_of_solid(t.level, pos, max_y);
        (!has_malus(t, pos)).then_some(pos)
    })
}

/// `RandomPos.moveUpOutOfSolid`.
fn move_up_out_of_solid(level: &Level, pos: BlockPos, max_y: i32) -> BlockPos {
    if !is_solid(level, pos) {
        return pos;
    }
    let mut y = pos.y + 1;
    while y <= max_y && is_solid(level, BlockPos::new(pos.x, y, pos.z)) {
        y += 1;
    }
    BlockPos::new(pos.x, y, pos.z)
}

/// `RandomPos.moveUpToAboveSolid`.
fn move_up_to_above_solid(level: &Level, pos: BlockPos, amount: i32, max_y: i32) -> BlockPos {
    if !is_solid(level, pos) {
        return pos;
    }
    let mut y = pos.y + 1;
    while y <= max_y && is_solid(level, BlockPos::new(pos.x, y, pos.z)) {
        y += 1;
    }
    let first = y;
    while y <= max_y && y - first < amount {
        y += 1;
        if is_solid(level, BlockPos::new(pos.x, y, pos.z)) {
            y -= 1;
            break;
        }
    }
    BlockPos::new(pos.x, y, pos.z)
}

// --- Tick -----------------------------------------------------------------------------------

/// Before `LivingEntity.tick`: `checkDespawn` keeps `noActionTime` at 0.
pub fn before_tick(t: &mut Tick<'_, '_>) {
    t.mob().no_action_time = 0;
}

/// After `LivingEntity.tick`: the boss bar follows the players that track the wither.
pub fn after_tick(t: &mut Tick<'_, '_>) {
    sync_bar(t);
}

/// `WitherBoss.aiStep` before `super.aiStep()`: hovering above the target and turning to the
/// flight direction.
pub fn ai_step_before(t: &mut Tick<'_, '_>) {
    let mut v = t.velocity().multiply(1.0, 0.6, 1.0);
    let target = state(t.mob_ref()).and_then(|s| s.target(0));
    if let Some(target) = target
        && let Some(e) = t.ents.store.get(target)
    {
        let target_pos = e.pos();
        let p = t.pos();
        let mut yd = v.y;
        if p.y < target_pos.y || !is_powered(t.mob_ref()) && p.y < target_pos.y + 5.0 {
            yd = yd.max(0.0);
            yd += 0.3 - yd * f64::from(0.6_f32);
        }
        v = Vec3::new(v.x, yd, v.z);
        let delta = Vec3::new(target_pos.x - p.x, 0.0, target_pos.z - p.z);
        if delta.x * delta.x + delta.z * delta.z > 9.0 {
            let scale = delta.normalize();
            v = v + Vec3::new(scale.x * 0.3 - v.x * 0.6, 0.0, scale.z * 0.3 - v.z * 0.6);
        }
    }
    t.set_velocity(v);
    if v.x * v.x + v.z * v.z > 0.05 {
        // `(float) Mth.atan2(z, x) * Mth.RAD_TO_DEG - 90`: a float product.
        let y_rot =
            hybrid_base::math::atan2(v.z, v.x) as f32 * (180.0 / std::f32::consts::PI) - 90.0;
        let mut rot = t.core().rot();
        rot.y_rot = y_rot;
        t.core_mut().set_rot(rot);
    }
}

/// The parts of `aiStep` after `super.aiStep()`: the head turns are for clients, and the
/// particles (`addParticle` does nothing on the server) still draw their numbers: three
/// gaussians from the wither's random per head, while powered a `nextInt(4)` from the level
/// random with three more gaussians on 0, and while invulnerable three times a gaussian, a
/// float and a gaussian.
pub fn ai_step(t: &mut Tick<'_, '_>) {
    let powered = is_powered(t.mob_ref());
    for _ in 0..3 {
        let r = &mut t.mob().random;
        r.next_gaussian();
        r.next_gaussian();
        r.next_gaussian();
        if powered && t.env.random.next_int_bounded(4) == 0 {
            let r = &mut t.mob().random;
            r.next_gaussian();
            r.next_gaussian();
            r.next_gaussian();
        }
    }
    if state(t.mob_ref()).is_some_and(|s| s.invulnerable_ticks > 0) {
        let r = &mut t.mob().random;
        for _ in 0..3 {
            r.next_gaussian();
            r.next_float();
            r.next_gaussian();
        }
    }
}

/// `getHeadX/Y/Z(index)`.
fn head_pos(t: &Tick<'_, '_>, index: usize) -> Vec3 {
    let p = t.pos();
    let y = p.y + if index == 0 { 3.0 } else { f64::from(2.2_f32) };
    if index == 0 {
        return Vec3::new(p.x, y, p.z);
    }
    let angle =
        (t.mob_ref().y_body_rot + 180.0 * (index as f32 - 1.0)) * (std::f32::consts::PI / 180.0);
    let cos = f64::from(hybrid_base::math::cos(f64::from(angle)));
    let sin = f64::from(hybrid_base::math::sin(f64::from(angle)));
    Vec3::new(p.x + cos * 1.3, y, p.z + sin * 1.3)
}

/// `performRangedAttack(head, target)`.
fn perform_ranged_attack_at(t: &mut Tick<'_, '_>, head: usize, target: EntityId) {
    let Some(o) = t.other(target) else {
        return;
    };
    let eye = o.eye_y - o.pos.y;
    let dangerous = head == 0 && t.mob().random.next_float() < 0.001;
    perform_ranged_attack(
        t,
        head,
        Vec3::new(o.pos.x, o.pos.y + eye * 0.5, o.pos.z),
        dangerous,
    );
}

/// `performRangedAttack(head, x, y, z, dangerous)`: a wither skull from the head.
fn perform_ranged_attack(t: &mut Tick<'_, '_>, head: usize, at: Vec3, dangerous: bool) {
    if !t.mob_ref().silent {
        let p = t.block_pos();
        t.cx.actions
            .push(WorldAction::LevelEvent(event::WITHER_SHOOT, p, 0));
    }
    let from = head_pos(t, head);
    let direction = (at - from).normalize();
    let rot = t.core().rot();
    let owner = t.id;
    let random_state = crate::mob::missile::new_projectile_random(&t.level.seeds).state();
    let uuid = crate::seeds::new_uuid(&t.level.seeds);
    spawn_skull(
        t.level,
        t.ents,
        owner,
        from,
        direction,
        rot,
        dangerous,
        uuid,
        random_state,
    );
}

/// `new WitherSkull(level, mob, direction)` at `pos`.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn spawn_skull(
    level: &Level,
    ents: &mut Entities,
    owner: EntityId,
    pos: Vec3,
    direction: Vec3,
    rot: Rotation,
    dangerous: bool,
    uuid: u128,
    random_state: i64,
) -> EntityId {
    let owner_uuid = ents.store.get(owner).map(|e| e.uuid());
    let mut new = NewEntity::new(
        entity_ids::WITHER_SKULL,
        level.network_ids().next(),
        uuid,
        pos,
    );
    new.velocity = direction.normalize() * 0.1;
    new.rot = Rotation {
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
        y_head_rot: rot.y_rot,
    };
    let id = ents.spawn_special(
        new,
        SpecialData::WitherSkull(Box::new(Skull {
            owner: Some(owner),
            owner_uuid,
            dangerous,
            acceleration_power: 0.1,
            left_owner: false,
            has_been_shot: false,
            tick_count: 0,
            fluids: crate::state::motion::FluidTracking::default(),
            random_state,
        })),
    );
    ents.launched(Some(level), id, Some(owner));
    id
}

/// `Mth.nextDouble(random, min, max)`.
fn next_double_between(random: &mut LegacyRandom, min: f64, max: f64) -> f64 {
    if min >= max {
        min
    } else {
        random.next_double() * (max - min) + min
    }
}

/// `customServerAiStep`.
pub fn custom_server_ai_step(t: &mut Tick<'_, '_>) {
    let invul = invulnerable_ticks(t);
    if invul > 0 {
        let new_count = invul - 1;
        set_bar_progress(t, 1.0 - new_count as f32 / 220.0);
        if new_count <= 0 {
            let p = t.pos();
            let eye = t.eye_y();
            // Bukkit's `ExplosionPrimeEvent` of the wither's birth blast.
            if let Some((radius, fire)) =
                crate::gameplay_actions::explosion_prime(t.ents, t.id, 7.0, false)
            {
                t.cx.actions.push(WorldAction::Explode(ExplosionRequest {
                    source: Some(t.id),
                    indirect: None,
                    pos: Vec3::new(p.x, eye, p.z),
                    radius,
                    mob: true,
                    resistance: BlockResistance::Default,
                    fire,
                }));
            }
            if !t.mob_ref().silent {
                global_spawn_event(t);
            }
        }
        if let Some(s) = state_mut(t.mob()) {
            s.invulnerable_ticks = new_count;
        }
        t.core_mut().mark_data_dirty();
        if t.mob_ref().tick_count % 10 == 0 {
            living::heal_for(t, 10.0, crate::hook_events::regain_reason::WITHER_SPAWN);
        }
        return;
    }
    for i in 1..3usize {
        let tick_count = t.mob_ref().tick_count;
        let next = state(t.mob_ref()).map_or(0, |s| s.next_head_update[i - 1]);
        if tick_count < next {
            continue;
        }
        let delay = 10 + t.mob().random.next_int_bounded(10);
        let hard_enough = matches!(t.env.difficulty, Difficulty::Normal | Difficulty::Hard);
        let idle = {
            let Some(s) = state_mut(t.mob()) else {
                return;
            };
            s.next_head_update[i - 1] = tick_count + delay;
            let idle = s.idle_head_updates[i - 1];
            if hard_enough {
                s.idle_head_updates[i - 1] += 1;
            }
            idle
        };
        if hard_enough && idle > 15 {
            let p = t.pos();
            let r = &mut t.mob().random;
            let xt = next_double_between(r, p.x - 10.0, p.x + 10.0);
            let yt = next_double_between(r, p.y - 5.0, p.y + 5.0);
            let zt = next_double_between(r, p.z - 10.0, p.z + 10.0);
            perform_ranged_attack(t, i + 1, Vec3::new(xt, yt, zt), true);
            if let Some(s) = state_mut(t.mob()) {
                s.idle_head_updates[i - 1] = 0;
            }
        }
        let head_target = state(t.mob_ref()).and_then(|s| s.target(i));
        if let Some(current) = head_target {
            let ok = t.other(current).is_some()
                && can_attack(t.ents, t.env, t.id, current)
                && t.other(current)
                    .is_some_and(|o| t.pos().distance_to_sqr(o.pos) <= 900.0)
                && living::has_line_of_sight(t, current);
            if ok {
                perform_ranged_attack_at(t, i + 1, current);
                let delay = 40 + t.mob().random.next_int_bounded(20);
                let tick_count = t.mob_ref().tick_count;
                if let Some(s) = state_mut(t.mob()) {
                    s.next_head_update[i - 1] = tick_count + delay;
                    s.idle_head_updates[i - 1] = 0;
                }
            } else {
                set_alternative_target(t, i, None);
            }
        } else {
            let area = t.aabb().inflate(20.0, 8.0, 20.0);
            let candidates = living_in(t, &area);
            let mut entities = Vec::new();
            for id in candidates {
                if test_target(t, id, 20.0) {
                    entities.push(id);
                }
            }
            if !entities.is_empty() {
                let n = i32::try_from(entities.len()).unwrap_or(i32::MAX);
                let pick = t.mob().random.next_int_bounded(n);
                let selected = entities[usize::try_from(pick).unwrap_or(0)];
                set_alternative_target(t, i, Some(selected));
            }
        }
    }
    let target = t.target();
    set_alternative_target(t, 0, target);
    let destroy = state(t.mob_ref()).map_or(0, |s| s.destroy_blocks_tick);
    if destroy > 0 {
        let destroy = destroy - 1;
        if let Some(s) = state_mut(t.mob()) {
            s.destroy_blocks_tick = destroy;
        }
        if destroy == 0 && t.env.rules.bool(Rule::MOB_GRIEFING) {
            destroy_blocks(t);
        }
    }
    if t.mob_ref().tick_count % 20 == 0 {
        living::heal_for(t, 1.0, crate::hook_events::regain_reason::REGEN);
    }
    let progress = {
        let m = t.mob_ref();
        m.health / m.max_health()
    };
    set_bar_progress(t, progress);
}

/// The block breaking after the wither was hurt (`destroyBlocksTick` reaching 0).
fn destroy_blocks(t: &mut Tick<'_, '_>) {
    let dims = t.core().dims();
    let width = (dims.width / 2.0 + 1.0).floor() as i32;
    let height = dims.height.floor() as i32;
    let b = t.block_pos();
    let mut destroyed = false;
    // `BlockPos.betweenClosed`: x fastest, then y, then z.
    for z in b.z - width..=b.z + width {
        for y in b.y..=b.y + height {
            for x in b.x - width..=b.x + width {
                let pos = BlockPos::new(x, y, z);
                let state = t.level.block(pos);
                if can_destroy(state) && t.may_change_block(pos, BlockState::AIR) {
                    // `destroyBlock` changes nothing for a fluid's own block.
                    let fluid_block = !state.fluid_state().is_empty()
                        && (state.is(block_ids::WATER) || state.is(block_ids::LAVA));
                    destroyed |= !fluid_block;
                    // `level.destroyBlock(pos, true, this)`.
                    t.cx.actions
                        .push(WorldAction::DestroyBlockBy(pos, true, t.id));
                }
            }
        }
    }
    if destroyed && !t.mob_ref().silent {
        t.cx.actions
            .push(WorldAction::LevelEvent(event::WITHER_BREAK_BLOCK, b, 0));
    }
}

/// `setAlternativeTarget(head, id)`.
fn set_alternative_target(t: &mut Tick<'_, '_>, head: usize, target: Option<EntityId>) {
    let value = target.and_then(|id| t.ents.store.get(id).map(|e| (id, e.network_id().0)));
    let changed = match state_mut(t.mob()) {
        Some(s) if s.targets[head] != value => {
            s.targets[head] = value;
            true
        }
        _ => false,
    };
    if changed {
        t.core_mut().mark_data_dirty();
    }
}

/// `level.globalLevelEvent(1023, blockPosition(), 0)`: with `globalSoundEvents` every player
/// of every dimension hears it (from at most 32 blocks away in its direction).
fn global_spawn_event(t: &mut Tick<'_, '_>) {
    let pos = t.block_pos();
    t.cx.actions
        .push(WorldAction::GlobalLevelEvent(event::WITHER_SPAWNED, pos, 0));
}

// --- Boss bar -------------------------------------------------------------------------------

mod bar;
pub use bar::{bar_seed, plugin_bar, sweep_boss_bars};
use bar::{set_bar_progress, sync_bar};

// --- Damage and death -----------------------------------------------------------------------

/// `WitherBoss.hurtServer`'s own rules before `LivingEntity.hurtServer`.
pub fn filter_hurt(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: &DamageSource,
    amount: f32,
) -> Option<f32> {
    let _ = (level, cx);
    if env
        .types
        .is(source.kind, crate::state::damage::tag::WITHER_IMMUNE_TO)
    {
        return None;
    }
    if source
        .cause
        .is_some_and(|c| ents.mob(c).is_some_and(|m| m.kind == Kind::Wither))
    {
        return None;
    }
    let m = ents.mob(target)?;
    let s = state(m)?;
    if s.invulnerable_ticks > 0 && !env.types.is(source.kind, tag::BYPASSES_INVULNERABILITY) {
        return None;
    }
    if is_powered(m)
        && source
            .direct
            .is_some_and(|d| crate::mob::projectile::is_arrow_or_wind_charge(ents, d))
    {
        return None;
    }
    if let Some(cause) = source.cause
        && ents
            .store
            .get(cause)
            .is_some_and(|e| is_wither_friend(env.data, e.kind()))
    {
        return None;
    }
    let s = state_mut(ents.mob_mut(target)?)?;
    if s.destroy_blocks_tick <= 0 {
        s.destroy_blocks_tick = 20;
    }
    for idle in &mut s.idle_head_updates {
        *idle += 3;
    }
    Some(amount)
}

pub fn after_hurt(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: &DamageSource,
    took: bool,
) {
    let _ = (level, ents, env, cx, target, source, took);
}

/// `dropCustomDeathLoot`: the nether star with an extended lifetime.
pub fn on_death(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
) {
    let _ = cx;
    if !env.rules.bool(Rule::MOB_DROPS) {
        return;
    }
    let Some(pos) = ents.store.get(target).map(|e| e.pos()) else {
        return;
    };
    let Some(item) = hybrid_data::registry::ITEM.id(names::item::NETHER_STAR) else {
        return;
    };
    // `spawnAtLocation`: `new ItemEntity(level, x, y, z, stack)` draws from its own random.
    let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(env.seeds);
    let mut data = crate::state::item_entity::ItemData::new(
        crate::item::ItemStack::new(item, 1),
        10,
        None,
        item_random,
    );
    // `setExtendedLifetime`.
    data.age = -6000;
    let id = ents.spawn_item(level.network_ids().next(), uuid, pos, velocity, y_rot, data);
    let parent = ents.store.get(target).map_or(0, |e| e.uuid());
    ents.spawned(Some(level), id, spawn_reason::DEFAULT, parent);
}

/// `tickDeath`: the bar leaves the players when the wither is removed.
pub fn tick_death(t: &mut Tick<'_, '_>) -> bool {
    if t.mob_ref().death_time + 1 >= 20 {
        let id = t.id;
        if let Some(mut bar) = t.cx.boss_bars.remove(&id) {
            bar.remove_all_players(t.env.out);
        }
    }
    false
}

/// `entities/wither` has no entries; the nether star comes from [`on_death`].
pub fn death_loot(m: &mut MobData, killed_by_player: bool) -> Vec<crate::item::ItemStack> {
    let _ = (m, killed_by_player);
    Vec::new()
}

/// The synched data: `DATA_TARGET_A/B/C` (16–18) and `DATA_ID_INV` (19).
pub fn entity_data(out: &mut Vec<u8>, s: &State, all: bool) {
    for (i, t) in s.targets.iter().enumerate() {
        let id = 16 + u8::try_from(i).unwrap_or(0);
        data::int(out, id, t.map_or(0, |(_, n)| n), 0, all);
    }
    data::int(out, 19, s.invulnerable_ticks, 0, all);
}

pub fn save(s: &State, out: &mut Compound) {
    out.insert("Invul", Tag::Int(s.invulnerable_ticks));
}

pub fn load(s: &mut State, tag: &Compound) {
    s.invulnerable_ticks = tag
        .get("Invul")
        .and_then(Tag::as_i64)
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0);
}

pub fn travel(t: &mut Tick<'_, '_>, input: Vec3) -> bool {
    let _ = (t, input);
    false
}

// --- Wither skulls --------------------------------------------------------------------------

#[cfg(test)]
mod tests;
