//! Mob goals (`GoalSelector`, `WrappedGoal` and the goals of the common mobs).
//!
//! A goal is a small `Copy` value; the selector copies it out of its slot to run it with full
//! access to the world and writes it back, so goals can hurt other entities without aliasing
//! the mob's own data.

#![allow(
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ArmorStand, Game};

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_world::entity::EntityId;

use super::kinds::Kind;
use super::living::has_line_of_sight;
use super::{MobData, Tick, kinds};
use crate::rules::Difficulty;

pub mod plugin;
mod removal;
pub use removal::vanilla_key;
mod alert;
pub(crate) use alert::alert_other;

mod conditions;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use conditions::*;
mod running;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use running::*;

/// `Goal.Flag` bits.
pub mod flag {
    pub const MOVE: u8 = 1;
    pub const LOOK: u8 = 2;
    pub const JUMP: u8 = 4;
    pub const TARGET: u8 = 8;
}

/// `reducedTickDelay`.
pub fn reduced(ticks: i32) -> i32 {
    (ticks + 1) / 2
}

pub use crate::state::mob::goals::{Goal, GoalSelector, MeleeKind, Slot, TargetState, TemptItems};

impl TargetState {
    /// The state of a new target goal.
    pub fn new(must_see: bool) -> TargetState {
        TargetState {
            must_see,
            unseen_ticks: 0,
            unseen_memory: 60,
            target_mob: None,
        }
    }
}

impl Goal {
    /// The control flags the goal locks.
    pub fn flags(&self) -> u8 {
        use flag::{JUMP, LOOK, MOVE, TARGET};
        match self {
            Goal::Float => JUMP,
            Goal::Panic { .. } | Goal::Stroll { .. } | Goal::FleeSun { .. } | Goal::Swell => MOVE,
            Goal::LookAtPlayer { .. } => LOOK,
            Goal::RandomLook { .. } | Goal::Melee { .. } | Goal::Bow { .. } => MOVE | LOOK,
            Goal::Leap { .. } => JUMP | MOVE,
            Goal::EatBlock { .. } => MOVE | LOOK | JUMP,
            Goal::RestrictSun | Goal::FollowParent { .. } => 0,
            Goal::NearestTarget { .. } | Goal::HurtBy { .. } | Goal::EndermanStare { .. } => TARGET,
            Goal::EndermanFreeze { .. } => JUMP | MOVE,
            Goal::Breed { .. } | Goal::Tempt { .. } | Goal::FollowOwner { .. } => MOVE | LOOK,
            Goal::SitWhenOrdered => JUMP | MOVE,
            Goal::EndermanLeaveBlock | Goal::EndermanTakeBlock => 0,
            Goal::OwnerHurtBy { .. } | Goal::OwnerHurt { .. } => TARGET,
            Goal::Fam(g) => super::fam::goal_flags(g),
            Goal::Common(g) => g.flags(),
            Goal::Guardian(g) => g.flags(),
            Goal::Wither(g) => g.flags(),
        }
    }

    /// `requiresUpdateEveryTick`.
    pub fn every_tick(&self) -> bool {
        match self {
            Goal::Fam(g) => super::fam::goal_every_tick(g),
            Goal::Common(g) => g.every_tick(),
            Goal::Guardian(g) => g.every_tick(),
            Goal::Wither(g) => g.every_tick(),
            _ => matches!(
                self,
                Goal::Float
                    | Goal::RandomLook { .. }
                    | Goal::Melee { .. }
                    | Goal::Swell
                    | Goal::Bow { .. }
            ),
        }
    }

    /// `isInterruptable`.
    pub fn interruptable(&self) -> bool {
        match self {
            Goal::Common(g) => g.interruptable(),
            Goal::Fam(crate::mob::fam::FamGoal::Wildlife(g)) => {
                crate::mob::fam::wildlife::goal_interruptable(g)
            }
            // `FoxPounceGoal.isInterruptable`.
            Goal::Fam(crate::mob::fam::FamGoal::Companion(
                crate::mob::fam::companion::Goal::Fox(
                    crate::mob::fam::companion::fox::Goal::Pounce,
                ),
            )) => false,
            _ => true,
        }
    }

    /// `adjustedTickDelay`.
    fn adjusted(&self, ticks: i32) -> i32 {
        if self.every_tick() {
            ticks
        } else {
            reduced(ticks)
        }
    }

    // Constructors with Vanilla's defaults.

    pub fn panic(speed: f64) -> Goal {
        Goal::Panic {
            speed,
            pos: Vec3::ZERO,
        }
    }

    /// `WaterAvoidingRandomStrollGoal(mob, speed)`.
    pub fn stroll(speed: f64) -> Goal {
        Goal::Stroll {
            speed,
            interval: 120,
            probability: 0.001,
            wanted: Vec3::ZERO,
        }
    }

    /// `WaterAvoidingRandomStrollGoal(mob, speed, probability)`.
    pub fn stroll_with(speed: f64, probability: f32) -> Goal {
        Goal::Stroll {
            speed,
            interval: 120,
            probability,
            wanted: Vec3::ZERO,
        }
    }

    pub fn look_at_player(distance: f32) -> Goal {
        Goal::LookAtPlayer {
            distance,
            probability: 0.02,
            look_at: None,
            time: 0,
        }
    }

    pub fn random_look() -> Goal {
        Goal::RandomLook {
            rel_x: 0.0,
            rel_z: 0.0,
            time: 0,
        }
    }

    pub fn melee(kind: MeleeKind, speed: f64, follow_unseen: bool) -> Goal {
        Goal::melee_with_interval(kind, speed, follow_unseen, 20)
    }

    /// `MeleeAttackGoal(mob, speed, followingTargetEvenIfNotSeen, attackInterval)`.
    pub fn melee_with_interval(
        kind: MeleeKind,
        speed: f64,
        follow_unseen: bool,
        interval: i32,
    ) -> Goal {
        Goal::Melee {
            kind,
            speed,
            follow_unseen,
            interval,
            pathed: Vec3::ZERO,
            recalc: 0,
            attack_in: 0,
            // `lastCanUseCheck` starts at 0: no attack in a world's first 20 ticks.
            last_can_use: 0,
            raise_arm: 0,
        }
    }

    pub fn bow(speed: f64, interval_min: i32, radius: f32) -> Goal {
        Goal::Bow {
            speed,
            interval_min,
            radius_sqr: radius * radius,
            attack_time: -1,
            see_time: 0,
            clockwise: false,
            backwards: false,
            strafing_time: -1,
        }
    }

    pub fn nearest_player(must_see: bool) -> Goal {
        Goal::NearestTarget {
            state: TargetState::new(must_see),
            interval: reduced(10),
            found: None,
            spider: false,
        }
    }

    pub fn spider_target() -> Goal {
        Goal::NearestTarget {
            state: TargetState::new(true),
            interval: reduced(10),
            found: None,
            spider: true,
        }
    }

    pub fn breed(speed: f64) -> Goal {
        Goal::Breed {
            speed,
            partner: None,
            love_time: 0,
        }
    }

    pub fn tempt(speed: f64, items: TemptItems) -> Goal {
        Goal::Tempt {
            speed,
            items,
            player: None,
            calm_down: 0,
        }
    }

    /// `FollowOwnerGoal(mob, speed, startDistance, stopDistance)`.
    pub fn follow_owner(speed: f64, start_distance: f32, stop_distance: f32) -> Goal {
        Goal::FollowOwner {
            speed,
            start_distance,
            stop_distance,
            recalc: 0,
        }
    }

    pub fn owner_hurt_by() -> Goal {
        Goal::OwnerHurtBy {
            state: TargetState::new(false),
            timestamp: 0,
            found: None,
        }
    }

    pub fn owner_hurt() -> Goal {
        Goal::OwnerHurt {
            state: TargetState::new(false),
            timestamp: 0,
            found: None,
        }
    }

    pub fn hurt_by(alert: bool) -> Goal {
        Goal::HurtBy {
            state: TargetState::new(true),
            timestamp: 0,
            alert,
        }
    }
}

const NO_SLOT: u8 = u8::MAX;

impl Default for GoalSelector {
    fn default() -> Self {
        GoalSelector {
            slots: Vec::new(),
            locked: [NO_SLOT; 4],
            disabled: 0,
        }
    }
}

impl GoalSelector {
    /// `setControlFlag(flag, enabled)` for every flag in `flags`.
    pub fn set_control_flags(&mut self, flags: u8, enabled: bool) {
        if enabled {
            self.disabled &= !flags;
        } else {
            self.disabled |= flags;
        }
    }

    /// `addGoal`.
    pub fn add(&mut self, priority: u8, goal: Goal) {
        self.slots.push(Slot {
            priority,
            running: false,
            goal,
        });
    }
}

/// `GoalSelector.removeAllGoals(g -> true)`: stops the running goals and removes them all.
pub fn remove_all_goals(t: &mut Tick<'_, '_>) {
    for i in 0..t.mob_ref().goals.slots.len() {
        stop_slot(t, Which::Goals, i);
    }
    let g = &mut t.mob().goals;
    g.slots.clear();
    g.locked = [NO_SLOT; 4];
}

/// Which selector of a mob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Goals,
    Targets,
}

fn selector<'a>(t: &'a mut Tick<'_, '_>, which: Which) -> &'a mut GoalSelector {
    let m = t.mob();
    match which {
        Which::Goals => &mut m.goals,
        Which::Targets => &mut m.targets,
    }
}

fn selector_ref<'a>(t: &'a Tick<'_, '_>, which: Which) -> &'a GoalSelector {
    selector_of(t.mob_ref(), which)
}

fn selector_of(m: &MobData, which: Which) -> &GoalSelector {
    match which {
        Which::Goals => &m.goals,
        Which::Targets => &m.targets,
    }
}

/// Runs `f` on the goal of slot `i` (copied out and written back).
fn with_goal<R>(
    t: &mut Tick<'_, '_>,
    which: Which,
    i: usize,
    f: impl FnOnce(&mut Tick<'_, '_>, &mut Goal) -> R,
) -> Option<R> {
    let mut goal = selector_ref(t, which).slots.get(i)?.goal;
    let r = f(t, &mut goal);
    if t.exists()
        && let Some(slot) = selector(t, which).slots.get_mut(i)
    {
        slot.goal = goal;
    }
    Some(r)
}

fn stop_slot(t: &mut Tick<'_, '_>, which: Which, i: usize) {
    let running = selector_ref(t, which)
        .slots
        .get(i)
        .is_some_and(|s| s.running);
    if !running {
        return;
    }
    if let Some(s) = selector(t, which).slots.get_mut(i) {
        s.running = false;
    }
    with_goal(t, which, i, stop);
}

fn start_slot(t: &mut Tick<'_, '_>, which: Which, i: usize) {
    let running = selector_ref(t, which)
        .slots
        .get(i)
        .is_some_and(|s| s.running);
    if running {
        return;
    }
    if let Some(s) = selector(t, which).slots.get_mut(i) {
        s.running = true;
    }
    with_goal(t, which, i, start);
}

/// One goal of a selector as the selector sees it: the Vanilla slots first, then the mob's
/// plugin goals ([`plugin`]), as Paper appends custom goals to `availableGoals`.
#[derive(Clone, Copy, Debug)]
struct Unit {
    running: bool,
    flags: u8,
    priority: i32,
    interruptable: bool,
    every_tick: bool,
}

/// Goal `i` of a selector whose first `n` goals are its Vanilla slots.
fn unit(t: &Tick<'_, '_>, which: Which, n: usize, i: usize) -> Option<Unit> {
    if i >= n {
        return plugin::unit(t, which, i - n);
    }
    unit_in(t, selector_ref(t, which), which, n, i)
}

/// [`unit`] with the mob's selector `s` at hand.
fn unit_in(t: &Tick<'_, '_>, s: &GoalSelector, which: Which, n: usize, i: usize) -> Option<Unit> {
    if i >= n {
        return plugin::unit(t, which, i - n);
    }
    let slot = s.slots.get(i)?;
    Some(Unit {
        running: slot.running,
        flags: slot.goal.flags(),
        priority: i32::from(slot.priority),
        interruptable: slot.goal.interruptable(),
        every_tick: slot.goal.every_tick(),
    })
}

/// What a step of [`tick_selector`] reads, in one lookup of the mob: `None` once the mob is
/// gone, else the selector's disabled flags and goal `i` (#422).
fn step(t: &Tick<'_, '_>, which: Which, n: usize, i: usize) -> Option<(u8, Option<Unit>)> {
    let s = selector_of(t.ents.mob(t.id)?, which);
    Some((s.disabled, unit_in(t, s, which, n, i)))
}

fn unit_can_use(t: &mut Tick<'_, '_>, which: Which, n: usize, i: usize) -> bool {
    if i >= n {
        return plugin::can_use(t, which, i - n);
    }
    with_goal(t, which, i, can_use).unwrap_or(false)
}

fn unit_can_continue(t: &mut Tick<'_, '_>, which: Which, n: usize, i: usize) -> bool {
    if i >= n {
        return plugin::can_continue(t, which, i - n);
    }
    with_goal(t, which, i, can_continue).unwrap_or(false)
}

fn start_unit(t: &mut Tick<'_, '_>, which: Which, n: usize, i: usize) {
    if i >= n {
        plugin::start(t, which, i - n);
    } else {
        start_slot(t, which, i);
    }
}

fn stop_unit(t: &mut Tick<'_, '_>, which: Which, n: usize, i: usize) {
    if i >= n {
        plugin::stop(t, which, i - n);
    } else {
        stop_slot(t, which, i);
    }
}

fn tick_unit(t: &mut Tick<'_, '_>, which: Which, n: usize, i: usize) {
    if i >= n {
        plugin::tick(t, which, i - n);
    } else {
        with_goal(t, which, i, tick);
    }
}

/// `GoalSelector.tick`.
pub fn tick_selector(t: &mut Tick<'_, '_>, which: Which) {
    removal::clear_vanilla(t, which);
    let n = selector_ref(t, which).slots.len();
    let total = n + plugin::count(t, which);
    for i in 0..total {
        let Some((disabled, u)) = step(t, which, n, i) else {
            return;
        };
        let Some(u) = u else {
            continue;
        };
        if u.running {
            let stop_it = u.flags & disabled != 0 || !unit_can_continue(t, which, n, i);
            if stop_it {
                stop_unit(t, which, n, i);
            }
        }
    }
    if !t.exists() {
        return;
    }
    for b in 0..4 {
        let l = selector_ref(t, which).locked[b];
        if l != NO_SLOT && !unit(t, which, n, usize::from(l)).is_some_and(|x| x.running) {
            selector(t, which).locked[b] = NO_SLOT;
        }
    }
    for i in 0..total {
        let Some((disabled, u)) = step(t, which, n, i) else {
            return;
        };
        let Some(u) = u else {
            continue;
        };
        if u.running || u.flags & disabled != 0 {
            continue;
        }
        let replaceable = {
            let view: &Tick<'_, '_> = t;
            let s = selector_ref(view, which);
            (0..4).all(|b| {
                if u.flags & (1 << b) == 0 {
                    return true;
                }
                let l = s.locked[b];
                // `canBeReplacedBy`: interruptable and a lower priority.
                l == NO_SLOT
                    || unit_in(view, s, which, n, usize::from(l))
                        .is_none_or(|o| o.interruptable && u.priority < o.priority)
            })
        };
        if !replaceable {
            continue;
        }
        if !unit_can_use(t, which, n, i) {
            continue;
        }
        for b in 0..4 {
            if u.flags & (1 << b) == 0 {
                continue;
            }
            let current = selector_ref(t, which).locked[b];
            if current != NO_SLOT {
                stop_unit(t, which, n, usize::from(current));
            }
            selector(t, which).locked[b] = u8::try_from(i).unwrap_or(NO_SLOT);
        }
        start_unit(t, which, n, i);
    }
    tick_running(t, which, true);
}

/// `GoalSelector.tickRunningGoals`.
pub fn tick_running(t: &mut Tick<'_, '_>, which: Which, force: bool) {
    let n = selector_ref(t, which).slots.len();
    let total = n + plugin::count(t, which);
    for i in 0..total {
        let Some(m) = t.ents.mob(t.id) else {
            return;
        };
        if m.removed {
            return;
        }
        let Some(u) = unit_in(t, selector_of(m, which), which, n, i) else {
            return;
        };
        if u.running && (force || u.every_tick) {
            tick_unit(t, which, n, i);
        }
    }
}

// --- Helpers ----------------------------------------------------------------------------

fn random_float(t: &mut Tick<'_, '_>) -> f32 {
    t.mob().random.next_float()
}

fn random_int(t: &mut Tick<'_, '_>, bound: i32) -> i32 {
    t.mob().random.next_int_bounded(bound.max(1))
}

pub(super) fn distance_sqr(t: &Tick<'_, '_>, other: Vec3) -> f64 {
    t.pos().distance_to_sqr(other)
}

/// `LivingEntity.canAttack(target)` and the combat part of `TargetingConditions.test`.
pub(crate) fn can_attack(t: &Tick<'_, '_>, target: EntityId) -> bool {
    can_attack_with_players(t, target, None)
}

pub(super) fn player_targetable(p: &crate::state::PlayerData) -> bool {
    !p.survival.is_dead_or_dying() && !p.unseen_or_creative()
}

/// Only path recomputation can fall back to the packet phase's player state.
pub(super) fn can_attack_with_players(
    t: &Tick<'_, '_>,
    target: EntityId,
    lent_exclusions: Option<&hybrid_base::hash::FxHashSet<EntityId>>,
) -> bool {
    let me = (t.id, t.mob_ref());
    mob_can_attack(t.ents, t.env.difficulty, me, target, lent_exclusions)
}

/// `Mob.canAttack` of the mob `me`, which need not be the ticking one.
fn mob_can_attack(
    ents: &crate::state::Entities,
    difficulty: Difficulty,
    (id, me): (EntityId, &super::MobData),
    target: EntityId,
    lent_exclusions: Option<&hybrid_base::hash::FxHashSet<EntityId>>,
) -> bool {
    // `canBeSeenAsEnemy`: invulnerable entities are no targets.
    if target == id || crate::mob::entity_nbt::is_invulnerable(ents, target) {
        return false;
    }
    // `Dolphin.canAttack`: babies never attack.
    if me.kind == Kind::Dolphin && me.baby {
        return false;
    }
    // `TamableAnimal.canAttack`: never the owner.
    if me.tame
        && me.owner.is_some()
        && (crate::mob::fam::companion::is_tamable(me.kind)
            || matches!(me.kind, Kind::Nautilus | Kind::ZombieNautilus))
        && ents.store.get(target).map(|e| e.uuid()) == me.owner
    {
        return false;
    }
    // `IronGolem.canAttack`: no creepers, no players when it was built by one.
    if me.kind == Kind::IronGolem && ents.mob(target).is_some_and(|o| o.kind == Kind::Creeper) {
        return false;
    }
    // `AbstractIllager.canAttack`: never a baby villager.
    if matches!(
        me.kind,
        Kind::Pillager | Kind::Vindicator | Kind::Evoker | Kind::Illusioner
    ) && ents
        .mob(target)
        .is_some_and(|o| o.kind == Kind::Villager && o.baby)
    {
        return false;
    }
    // `Mob.canAttack`: never a ghast.
    if ents.mob(target).is_some_and(|o| o.kind == Kind::Ghast) {
        return false;
    }
    let player = ents.player(target).map(player_targetable).or_else(|| {
        let excluded = lent_exclusions?;
        ents.player_row(target)?;
        Some(!excluded.contains(&target))
    });
    if let Some(targetable) = player {
        return targetable
            && difficulty != Difficulty::Peaceful
            && !(me.kind == Kind::IronGolem && crate::mob::fam::wildlife::st(me).player_created);
    }
    ents.mob(target)
        .is_some_and(|m| m.is_alive() && Game::stand_attackable(m))
}

/// Whether `Mob.getTarget()` of the mob `id` is not null: a remembered target it may not attack
/// (dead, creative, ...) counts as none, also before the mob's own goals drop it. Player data
/// that is lent out of the level counts as a valid target.
pub(crate) fn has_target(
    ents: &crate::state::Entities,
    difficulty: Difficulty,
    id: EntityId,
) -> bool {
    let Some(m) = ents.mob(id) else {
        return false;
    };
    m.target.is_some_and(|target| {
        let lent = ents.player(target).is_none() && ents.player_row(target).is_some();
        lent || mob_can_attack(ents, difficulty, (id, m), target, None)
    })
}

/// `TargetingConditions.test` for a player target.
pub(crate) fn test_player(
    t: &mut Tick<'_, '_>,
    target: EntityId,
    combat: bool,
    range: f64,
    line_of_sight: bool,
) -> bool {
    let Some(p) = t.ents.player(target) else {
        return false;
    };
    if p.survival.is_dead_or_dying() || p.unseen() {
        return false;
    }
    if combat && !can_attack(t, target) {
        return false;
    }
    let Some(e) = t.ents.store.get(target) else {
        return false;
    };
    if range > 0.0 {
        // `getVisibilityPercent`: sneaking, Invisibility with the armour cover, mob heads.
        let target_pos = e.pos();
        let modifier = super::brain::sensing::visibility_percent(t, target);
        let visible = (range * modifier).max(2.0);
        if t.pos().distance_to_sqr(target_pos) > visible * visible {
            return false;
        }
    }
    !line_of_sight || has_line_of_sight(t, target)
}

/// `getNearestPlayer(conditions, mob, x, eyeY, z)` over the players within `range`.
pub(crate) fn nearest_player(
    t: &mut Tick<'_, '_>,
    combat: bool,
    range: f64,
    line_of_sight: bool,
) -> Option<EntityId> {
    nearest_player_with(t, combat, range, line_of_sight, |_, _| true)
}

/// [`nearest_player`] among the players `selector` accepts (`TargetingConditions.selector`).
pub(crate) fn nearest_player_with(
    t: &mut Tick<'_, '_>,
    combat: bool,
    range: f64,
    line_of_sight: bool,
    selector: impl Fn(&Tick<'_, '_>, EntityId) -> bool,
) -> Option<EntityId> {
    let p = t.pos();
    let at = Vec3::new(p.x, t.eye_y(), p.z);
    let r = range.max(2.0);
    let area = Aabb::new(p.x - r, p.y - r, p.z - r, p.x + r, p.y + r, p.z + r);
    let mut candidates = std::mem::take(&mut t.cx.ids);
    candidates.clear();
    t.ents
        .store
        .for_each_in(&area, true, |id| candidates.push(id));
    let mut best: Option<(EntityId, f64)> = None;
    for &id in &candidates {
        if !test_player(t, id, combat, range, line_of_sight) || !selector(t, id) {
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
    t.cx.ids = candidates;
    best.map(|(id, _)| id)
}

/// `TemptGoal.canUse`: the nearest player (not a spectator) within the tempt range holding a
/// tempting item in either hand.
pub(crate) fn tempting_player(t: &mut Tick<'_, '_>, items: TemptItems) -> Option<EntityId> {
    let range = super::mob_tempt_range(t.mob_ref());
    let p = t.pos();
    // `TargetingConditions.test`: at least 2 blocks, whatever the range and visibility.
    let reach = range.max(2.0);
    let area = Aabb::new(
        p.x - reach,
        p.y - reach,
        p.z - reach,
        p.x + reach,
        p.y + reach,
        p.z + reach,
    );
    let mut candidates = std::mem::take(&mut t.cx.ids);
    candidates.clear();
    t.ents
        .store
        .for_each_in(&area, true, |id| candidates.push(id));
    let kind = t.mob_ref().kind;
    let mut best: Option<(EntityId, f64)> = None;
    for &id in &candidates {
        let Some(pd) = t.ents.player(id) else {
            continue;
        };
        if pd.survival.is_dead_or_dying() || pd.unseen() {
            continue;
        }
        let holds = [
            crate::item::EquipmentSlot::MainHand,
            crate::item::EquipmentSlot::OffHand,
        ]
        .iter()
        .any(|&s| {
            let stack = pd.inventory.equipment(s);
            !stack.is_empty()
                && match items {
                    TemptItems::Food => {
                        super::animal::is_food(t.level.game_data(), kind, stack.item)
                    }
                    TemptItems::CarrotOnAStick => {
                        stack.item == hybrid_data::item::ids::CARROT_ON_A_STICK.0
                    }
                    TemptItems::Tag(tag) => t
                        .level
                        .game_data()
                        .is_some_and(|d| d.tags.item(stack.item, tag)),
                }
        });
        if !holds {
            continue;
        }
        let Some(e) = t.ents.store.get(id) else {
            continue;
        };
        // `getNearestPlayer(conditions, mob)`: distances from the mob's feet, the range scaled
        // by the player's visibility (`forNonCombat` tests invisibility).
        let d = e.pos().distance_to_sqr(p);
        let visible = (range * super::brain::sensing::visibility_percent(t, id)).max(2.0);
        if d > visible * visible {
            continue;
        }
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((id, d));
        }
    }
    t.cx.ids = candidates;
    best.map(|(id, _)| id)
}

fn other_pos(t: &Tick<'_, '_>, id: EntityId) -> Option<Vec3> {
    t.other(id).map(|o| o.pos)
}

/// `Mob.isWithinMeleeAttackRange`.
pub(crate) fn within_melee_range(t: &Tick<'_, '_>, target: EntityId) -> bool {
    let Some(o) = t.other(target) else {
        return false;
    };
    let reach = f64::from(2.04_f32).sqrt() - f64::from(0.6_f32);
    let mut b = attack_bounding_box(t).inflate(reach, 0.0, reach);
    // `Ravager.getAttackBoundingBox`.
    if t.mob_ref().kind == Kind::Ravager {
        b = b.inflate(-0.05, 0.0, -0.05);
    }
    b.intersects(&o.aabb)
}

/// `Mob.getAttackBoundingBox`: a rider reaches as far as its mount does sideways.
pub(super) fn attack_bounding_box(t: &Tick<'_, '_>) -> Aabb {
    let own = t.aabb();
    let Some(mount) = t
        .ents
        .vehicle_of(t.id)
        .and_then(|v| t.ents.store.get(v))
        .map(|e| e.aabb())
    else {
        return own;
    };
    Aabb::new(
        own.min_x.min(mount.min_x),
        own.min_y,
        own.min_z.min(mount.min_z),
        own.max_x.max(mount.max_x),
        own.max_y,
        own.max_z.max(mount.max_z),
    )
}

/// The first check of `Mob.asValidTarget` for a target handed to another mob (it then
/// tests its own `canAttack` on every `getTarget`): no creative or spectator player.
pub(crate) fn valid_for_others(ents: &crate::state::Entities, id: EntityId) -> bool {
    ents.player(id)
        .is_none_or(|p| !p.unseen_or_creative() && !p.survival.is_dead_or_dying())
}

fn is_creative_or_spectator(t: &Tick<'_, '_>, id: EntityId) -> bool {
    t.ents
        .player(id)
        .is_some_and(crate::state::PlayerData::unseen_or_creative)
}

/// `getWalkTargetValue(pos)`.
fn walk_target_value(t: &Tick<'_, '_>, pos: BlockPos) -> f64 {
    kinds::mob_walk_target_value(t.mob_ref(), t.level, &t.cx.env, pos)
}

/// `DefaultRandomPos.getPos(mob, h, v)`.
fn default_random_pos(t: &mut Tick<'_, '_>, h: i32, v: i32) -> Option<Vec3> {
    super::randompos::default_pos(t, h, v)
}

/// `LandRandomPos.getPos(mob, h, v)`.
pub(crate) fn land_random_pos(t: &mut Tick<'_, '_>, h: i32, v: i32) -> Option<Vec3> {
    super::randompos::land_pos(t, h, v)
}

fn bottom_center(p: BlockPos) -> Vec3 {
    Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5)
}

pub(super) fn set_aggressive(t: &mut Tick<'_, '_>, on: bool) {
    if t.mob_ref().aggressive != on {
        t.mob().aggressive = on;
        t.core_mut().mark_data_dirty();
    }
}

/// `Mob.setTarget` without a known reason (forgetting it: `FORGET`).
pub(crate) fn set_target(t: &mut Tick<'_, '_>, target: Option<EntityId>) {
    let reason = if target.is_none() {
        crate::hooks::codes::target_reason::FORGET
    } else {
        crate::hooks::codes::target_reason::UNKNOWN
    };
    set_target_why(t, target, reason);
}

/// `Mob.setTarget` for a reason of `crate::hooks::codes::target_reason`; a plugin may cancel the
/// change (the mob keeps its target). Returns whether the target is `target` now.
pub(crate) fn set_target_why(t: &mut Tick<'_, '_>, target: Option<EntityId>, reason: u32) -> bool {
    // `Creeper.setTarget`: a goat is never taken as a target (no event either).
    if t.mob_ref().kind == Kind::Creeper
        && target.is_some_and(|g| t.ents.mob(g).is_some_and(|m| m.kind == Kind::Goat))
    {
        return false;
    }
    // `asValidTarget`: a creative or spectator player, or what `canAttack` refuses, is none.
    let target = target.filter(|&id| can_attack(t, id));
    let old = t.mob_ref().target;
    if !target_event(t.ents, t.id, old, target, reason) {
        return false;
    }
    let had_target = t.mob_ref().kind == Kind::ZombifiedPiglin && t.target().is_some();
    assign_target(t.mob(), had_target, target);
    if t.mob_ref().kind == Kind::Enderman {
        enderman_set_target(t, target);
    }
    true
}

/// `EnderMan.setTarget`: a target makes it creepy and faster (+0.15) and remembers the time;
/// none takes both back and clears `DATA_STARED_AT`.
pub(crate) fn enderman_set_target(t: &mut Tick<'_, '_>, target: Option<EntityId>) {
    let tick = t.mob_ref().tick_count;
    let m = t.mob();
    let had = super::fam::classic::enderman(m).attack_speed;
    let e = super::fam::classic::enderman_mut(m);
    e.target_change_time = if target.is_some() { tick } else { 0 };
    e.attack_speed = target.is_some();
    match (target.is_some(), had) {
        (true, false) => m.attrs.movement_speed += 0.15,
        (false, true) => m.attrs.movement_speed -= 0.15,
        _ => {}
    }
    kinds::set_creepy(t, target.is_some());
    if target.is_none() {
        kinds::set_stared_at(t, false);
    }
}

/// The plugins' target event (`crate::hooks::EventKind::EntityTarget`) of the mob `id` about
/// to change its target from `old` to `new` for `reason`: whether it may. Without listeners
/// (or without a change) one branch.
pub(crate) fn target_event(
    ents: &crate::state::Entities,
    id: EntityId,
    old: Option<EntityId>,
    new: Option<EntityId>,
    reason: u32,
) -> bool {
    if old == new {
        return true;
    }
    let Some(hooks) = ents.hooks_for(crate::hooks::EventKind::EntityTarget) else {
        return true;
    };
    let Some(e) = ents.store.get(id) else {
        return true;
    };
    let target = new.and_then(|n| ents.store.get(n));
    let mut ev = crate::hooks::Event {
        entity: e.uuid(),
        entity_type: e.kind().name().to_owned(),
        other: target
            .as_ref()
            .map_or(0, hybrid_world::entity::EntityRef::uuid),
        other_type: target
            .as_ref()
            .map_or_else(String::new, |t| t.kind().name().to_owned()),
        cause: reason,
        ..crate::hooks::Event::new(crate::hooks::EventKind::EntityTarget)
    };
    hooks.event(crate::hooks::HookWorld::entities(ents), &mut ev);
    !ev.cancelled
}

/// `NearestAttackableTargetGoal`'s reason: the closest player or the closest other entity.
pub(crate) fn closest_reason(t: &Tick<'_, '_>, found: Option<EntityId>) -> u32 {
    if found.is_some_and(|f| t.ents.player(f).is_some()) {
        crate::hooks::codes::target_reason::CLOSEST_PLAYER
    } else {
        crate::hooks::codes::target_reason::CLOSEST_ENTITY
    }
}

/// `Mob.setTarget` with the kinds' overrides: a zombified piglin rolls its anger sound delay
/// and alert interval when it takes its first target (`had_target`: [`has_target`] before).
pub(crate) fn assign_target(m: &mut super::MobData, had_target: bool, target: Option<EntityId>) {
    if m.kind == super::Kind::ZombifiedPiglin && !had_target && target.is_some() {
        super::fam::undead::zombies::piglin_first_target(m);
    }
    m.target = target;
}

fn fluid_jump_threshold(t: &Tick<'_, '_>) -> f64 {
    super::living::fluid_jump_threshold(t)
}

// --- Goal behaviour -------------------------------------------------------------------------

/// `BowItem.getPowerForTime`.
pub fn bow_power(ticks: i32) -> f32 {
    let mut pow = ticks as f32 / 20.0;
    pow = (pow * pow + pow * 2.0) / 3.0;
    pow.min(1.0)
}
