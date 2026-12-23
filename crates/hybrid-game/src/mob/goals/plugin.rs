//! Plugin goals ([`PluginGoal`]): goals a plugin adds to one mob. The mob's goal or
//! target selector runs them after its Vanilla goals, as Paper appends custom goals to
//! `GoalSelector.availableGoals`: with the same priorities, `Goal.Flag` locks and
//! `canUse`/`canContinueToUse`/`start`/`stop`/`tick` calls. A plugin goal's tick says what
//! the mob does ([`GoalAction`]); this module turns it into the mob's navigation, look
//! control, jump and target.
//!
//! The goals live out of line in [`PluginGoals`] of the world's entities: a mob without plugin
//! goals keeps Vanilla's goal list, order and random draws, and a world without any costs one
//! emptiness check per selector tick. They are dropped (freeing the plugin's data) when the
//! mob is removed or unloaded ([`crate::state::Entities::despawn`]).

use crate::actions::{ArmorStand, Game};

use crate::hooks::EventKind;
use crate::hooks::codes::{goal_action, goal_clear, goal_flag, target_reason};
use hybrid_base::Vec3;
use std::sync::Arc;

use hybrid_world::entity::{EntityFlags, EntityId};

use super::{NO_SLOT, Unit, Which};
use crate::hooks::{GameHooks, GoalAction, GoalMob, PluginGoal};
use crate::mob::brain::MemoryType;
use crate::mob::{MobData, Tick, nav};
use crate::state::Entities;

/// The most plugin goals one selector of a mob takes.
pub const MAX_GOALS: usize = 64;

/// The largest speed modifier a goal's walk uses (as `mob_navigate` takes).
const MAX_SPEED: f64 = 100.0;

/// How far from the origin a goal may send its mob or look (the world border's limit).
const MAX_COORD: f64 = 3.0e7;

pub use crate::state::mob::goals::plugin::PluginGoals;
use crate::state::mob::goals::plugin::{MobGoals, Slot};

impl MobGoals {
    fn list(&self, which: Which) -> &Vec<Slot> {
        match which {
            Which::Goals => &self.goals,
            Which::Targets => &self.targets,
        }
    }

    fn list_mut(&mut self, which: Which) -> &mut Vec<Slot> {
        match which {
            Which::Goals => &mut self.goals,
            Which::Targets => &mut self.targets,
        }
    }

    fn removals_mut(&mut self, which: Which) -> &mut Vec<String> {
        match which {
            Which::Goals => &mut self.remove_goals,
            Which::Targets => &mut self.remove_targets,
        }
    }

    fn is_empty(&self) -> bool {
        self.goals.is_empty()
            && self.targets.is_empty()
            && self.clear == 0
            && self.remove_goals.is_empty()
            && self.remove_targets.is_empty()
    }
}

impl PluginGoals {
    /// Whether no mob has plugin goals (or cleared goals waiting).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.mobs.is_empty()
    }

    /// The mobs with plugin goals.
    pub fn mobs(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.mobs.keys().copied()
    }

    /// Drops the plugin goals of a removed mob.
    pub fn remove_mob(&mut self, id: EntityId) {
        self.mobs.remove(&id);
    }

    /// How many plugin goals a mob has.
    pub fn count(&self, id: EntityId) -> usize {
        self.mobs
            .get(&id)
            .map_or(0, |g| g.goals.len() + g.targets.len())
    }
}

fn which_of(goal: &dyn PluginGoal) -> Which {
    if goal.is_target() {
        Which::Targets
    } else {
        Which::Goals
    }
}

/// The `Goal.Flag` bits of a plugin goal.
fn flags_of(goal: &dyn PluginGoal) -> u8 {
    u8::try_from(goal.flags() & 0xF).unwrap_or(0)
}

/// Adds a plugin goal to a mob (`GoalSelector.addGoal`, after its Vanilla goals); returns its
/// id. When `mob` is no mob or the selector is full ([`MAX_GOALS`]) the goal comes back
/// unchanged: the caller decides who frees its data (a refused plugin registration must not).
pub fn add<G: PluginGoal + 'static>(ents: &mut Entities, mob: EntityId, goal: G) -> Result<u64, G> {
    let which = which_of(&goal);
    let Some(m) = ents.mob(mob) else {
        return Err(goal);
    };
    let vanilla = match which {
        Which::Goals => m.goals.slots.len(),
        Which::Targets => m.targets.slots.len(),
    };
    let all = &mut ents.plugin_goals;
    let entry = all.mobs.entry(mob).or_default();
    let list = entry.list_mut(which);
    // The selector's locks name goals by an index below `NO_SLOT`.
    if list.len() >= MAX_GOALS || vanilla + list.len() + 1 >= usize::from(NO_SLOT) {
        if entry.is_empty() {
            all.mobs.remove(&mob);
        }
        return Err(goal);
    }
    all.next_id += 1;
    let id = all.next_id;
    list.push(Slot {
        id,
        goal: Arc::new(goal),
        running: false,
    });
    Ok(id)
}

/// Removes a plugin goal of the mob `t` ticks (`GoalSelector.removeGoal`: a running goal
/// stops first); dropping it frees the plugin's data. Returns whether the mob had it.
pub fn remove(t: &mut Tick<'_, '_>, id: u64) -> bool {
    let mob = t.id;
    let ents = &mut *t.ents;
    let Some(entry) = ents.plugin_goals.mobs.get_mut(&mob) else {
        return false;
    };
    let Some((which, j)) = [Which::Goals, Which::Targets].into_iter().find_map(|w| {
        entry
            .list(w)
            .iter()
            .position(|s| s.id == id)
            .map(|j| (w, j))
    }) else {
        return false;
    };
    let slot = entry.list_mut(which).remove(j);
    if entry.is_empty() {
        ents.plugin_goals.mobs.remove(&mob);
    }
    // The goals after it move down one place; a lock on it goes.
    if let Some(m) = ents.mob_mut(mob) {
        let selector = match which {
            Which::Goals => &mut m.goals,
            Which::Targets => &mut m.targets,
        };
        let index = selector.slots.len() + j;
        for l in &mut selector.locked {
            let i = usize::from(*l);
            if *l == NO_SLOT || i < index {
                continue;
            }
            *l = if i == index {
                NO_SLOT
            } else {
                u8::try_from(i - 1).unwrap_or(NO_SLOT)
            };
        }
    }
    if slot.running {
        if let Some(view) = view(t) {
            slot.goal.stop(t, &view);
        }
        let hooks = t.level.hooks_for(EventKind::EntityTarget);
        stopped(
            hooks.as_deref(),
            t.ents,
            mob,
            which,
            flags_of(slot.goal.as_ref()),
        );
    }
    true
}

/// Asks the mob's next selector tick to remove its Vanilla goals (`goal_clear` bits) as
/// `GoalSelector.removeAllGoals` does. Returns `false` when `mob` is no mob.
pub fn request_clear(ents: &mut Entities, mob: EntityId, which: u32) -> bool {
    if ents.mob(mob).is_none() {
        return false;
    }
    let which = which & (goal_clear::GOALS | goal_clear::TARGETS);
    if which != 0 {
        ents.plugin_goals.mobs.entry(mob).or_default().clear |= which;
    }
    true
}

/// Asks the mob's next selector ticks to remove its Vanilla goals with `key` (Paper's
/// `removeGoal(mob, key)`). Returns `false` when the mob has none with that key.
pub fn request_remove(ents: &mut Entities, mob: EntityId, key: &str) -> bool {
    let Some(m) = ents.mob(mob) else {
        return false;
    };
    let has = |s: &super::GoalSelector| s.slots.iter().any(|g| super::vanilla_key(&g.goal) == key);
    let (goals, targets) = (has(&m.goals), has(&m.targets));
    if !goals && !targets {
        return false;
    }
    let entry = ents.plugin_goals.mobs.entry(mob).or_default();
    for (which, yes) in [(Which::Goals, goals), (Which::Targets, targets)] {
        let list = entry.removals_mut(which);
        if yes && !list.iter().any(|k| k == key) {
            list.push(key.to_owned());
        }
    }
    true
}

/// A goal of a mob as `MobGoals.getAllGoals` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalEntry {
    /// Its key (`namespace:path`).
    pub key: String,
    /// A plugin goal's id; 0 for a Vanilla goal.
    pub id: u64,
    /// Its priority.
    pub priority: i32,
    /// Its `Goal.Flag` bits.
    pub flags: u8,
    /// It runs.
    pub running: bool,
    /// It belongs to the target selector.
    pub target: bool,
}

/// The goals of a mob: the goal selector's, then the target selector's, each with its
/// Vanilla goals before its plugin goals. `None` when `mob` is no mob.
pub fn list(ents: &Entities, mob: EntityId) -> Option<Vec<GoalEntry>> {
    let m = ents.mob(mob)?;
    let plugin = ents.plugin_goals.mobs.get(&mob);
    let mut out = Vec::new();
    for which in [Which::Goals, Which::Targets] {
        let target = which == Which::Targets;
        for s in &super::selector_of(m, which).slots {
            out.push(GoalEntry {
                key: super::vanilla_key(&s.goal),
                id: 0,
                priority: i32::from(s.priority),
                flags: s.goal.flags(),
                running: s.running,
                target,
            });
        }
        for s in plugin.map(|p| p.list(which).as_slice()).unwrap_or_default() {
            out.push(GoalEntry {
                key: s.goal.key().to_owned(),
                id: s.id,
                priority: s.goal.priority(),
                flags: flags_of(s.goal.as_ref()),
                running: s.running,
                target,
            });
        }
    }
    Some(out)
}

/// The keys of the Vanilla goals of the ticking mob's selector to remove now (the request is
/// taken).
pub(super) fn take_removals(t: &mut Tick<'_, '_>, which: Which) -> Vec<String> {
    if t.ents.plugin_goals.is_empty() {
        return Vec::new();
    }
    let mobs = &mut t.ents.plugin_goals.mobs;
    let Some(entry) = mobs.get_mut(&t.id) else {
        return Vec::new();
    };
    let keys = std::mem::take(entry.removals_mut(which));
    if entry.is_empty() {
        mobs.remove(&t.id);
    }
    keys
}

/// Whether the Vanilla goals of the ticking mob's selector are to be cleared now (the request
/// is taken).
pub(super) fn take_clear(t: &mut Tick<'_, '_>, which: Which) -> bool {
    if t.ents.plugin_goals.is_empty() {
        return false;
    }
    let bit = match which {
        Which::Goals => goal_clear::GOALS,
        Which::Targets => goal_clear::TARGETS,
    };
    let mobs = &mut t.ents.plugin_goals.mobs;
    let Some(entry) = mobs.get_mut(&t.id) else {
        return false;
    };
    if entry.clear & bit == 0 {
        return false;
    }
    entry.clear &= !bit;
    if entry.is_empty() {
        mobs.remove(&t.id);
    }
    true
}

/// How many plugin goals the ticking mob's selector has.
#[inline]
pub(super) fn count(t: &Tick<'_, '_>, which: Which) -> usize {
    if t.ents.plugin_goals.is_empty() {
        return 0;
    }
    t.ents
        .plugin_goals
        .mobs
        .get(&t.id)
        .map_or(0, |g| g.list(which).len())
}

fn slot<'a>(t: &'a Tick<'_, '_>, which: Which, j: usize) -> Option<&'a Slot> {
    t.ents.plugin_goals.mobs.get(&t.id)?.list(which).get(j)
}

fn slot_mut<'a>(t: &'a mut Tick<'_, '_>, which: Which, j: usize) -> Option<&'a mut Slot> {
    t.ents
        .plugin_goals
        .mobs
        .get_mut(&t.id)?
        .list_mut(which)
        .get_mut(j)
}

/// Plugin goal `j` of a selector of the ticking mob.
pub(super) fn unit(t: &Tick<'_, '_>, which: Which, j: usize) -> Option<Unit> {
    let s = slot(t, which, j)?;
    Some(Unit {
        running: s.running,
        flags: flags_of(s.goal.as_ref()),
        priority: s.goal.priority(),
        interruptable: true,
        // Its tick runs every tick (`requiresUpdateEveryTick`), as `GoalSpec.tick` says.
        every_tick: true,
    })
}

fn view(t: &Tick<'_, '_>) -> Option<GoalMob> {
    goal_mob(t.ents, t.id, t.game_time())
}

/// The goal of plugin slot `j`, shared so that its call may use the tick.
fn goal_at(t: &Tick<'_, '_>, which: Which, j: usize) -> Option<Arc<dyn PluginGoal>> {
    slot(t, which, j).map(|s| Arc::clone(&s.goal))
}

pub(super) fn can_use(t: &mut Tick<'_, '_>, which: Which, j: usize) -> bool {
    let (Some(mob), Some(goal)) = (view(t), goal_at(t, which, j)) else {
        return false;
    };
    goal.can_use(t, &mob)
}

pub(super) fn can_continue(t: &mut Tick<'_, '_>, which: Which, j: usize) -> bool {
    let (Some(mob), Some(goal)) = (view(t), goal_at(t, which, j)) else {
        return false;
    };
    goal.can_continue(t, &mob)
}

pub(super) fn start(t: &mut Tick<'_, '_>, which: Which, j: usize) {
    let Some(mob) = view(t) else {
        return;
    };
    match slot_mut(t, which, j) {
        Some(s) if !s.running => s.running = true,
        _ => return,
    }
    if let Some(goal) = goal_at(t, which, j) {
        goal.start(t, &mob);
    }
}

pub(super) fn stop(t: &mut Tick<'_, '_>, which: Which, j: usize) {
    match slot_mut(t, which, j) {
        Some(s) if s.running => s.running = false,
        _ => return,
    }
    let (Some(mob), Some(goal)) = (view(t), goal_at(t, which, j)) else {
        return;
    };
    goal.stop(t, &mob);
    let flags = flags_of(goal.as_ref());
    if !t.exists() {
        return;
    }
    let hooks = t.level.hooks_for(EventKind::EntityTarget);
    stopped(hooks.as_deref(), t.ents, t.id, which, flags);
}

/// What a stopping plugin goal leaves behind, as Vanilla's goals do in `stop`: a moving goal
/// stops the navigation (`navigation.stop()`), a target goal forgets the target
/// (`TargetGoal.stop`).
fn stopped(
    hooks: Option<&(dyn GameHooks + Send)>,
    ents: &mut Entities,
    mob: EntityId,
    which: Which,
    flags: u8,
) {
    let Some(m) = ents.mob_mut(mob) else {
        return;
    };
    if flags & super::flag::MOVE != 0 {
        m.nav.stop();
    }
    if which == Which::Targets
        && flags & super::flag::TARGET != 0
        && target_of(ents.mob(mob)).is_some()
    {
        change_target(hooks, ents, mob, None, target_reason::FORGET);
    }
}

pub(super) fn tick(t: &mut Tick<'_, '_>, which: Which, j: usize) {
    let (Some(mob), Some(goal)) = (view(t), goal_at(t, which, j)) else {
        return;
    };
    let action = goal.tick(t, &mob);
    if t.exists() {
        act(t, &action);
    }
}

/// A position a goal may send its mob to or look at.
fn place(p: [f64; 3]) -> Option<Vec3> {
    p.iter()
        .all(|c| c.is_finite() && c.abs() <= MAX_COORD)
        .then(|| Vec3::new(p[0], p[1], p[2]))
}

/// Carries out a plugin goal's tick: its walk through the navigation
/// (`navigation.moveTo`), its look through the look control, its jump through the jump
/// control and its target (`setTarget`, with the target event). Values a plugin got wrong are
/// left out.
fn act(t: &mut Tick<'_, '_>, action: &GoalAction) {
    let a = action.actions;
    if a & goal_action::STOP != 0 {
        t.nav().stop();
    }
    if a & goal_action::MOVE != 0
        && let Some(to) = place(action.move_to)
        && action.speed.is_finite()
        && action.speed > 0.0
    {
        nav::move_to_pos(t, to, action.speed.min(MAX_SPEED));
    }
    if a & goal_action::LOOK != 0
        && let Some(at) = place(action.look_at)
    {
        nav::look_at(t, at);
    }
    if a & goal_action::JUMP != 0 {
        t.mob().jump = true;
    }
    if a & goal_action::TARGET != 0 {
        let target = if action.target == 0 {
            None
        } else {
            match crate::mob::animal::entity_by_uuid(t.ents, action.target) {
                Some(id) if valid_target(t.ents, t.id, id) => Some(id),
                _ => return,
            }
        };
        if target != target_of(t.ents.mob(t.id)) {
            let hooks = t.level.hooks_for(EventKind::EntityTarget);
            change_target(
                hooks.as_deref(),
                t.ents,
                t.id,
                target,
                target_reason::PLUGIN,
            );
        }
    }
}

/// What a plugin goal sees of a mob; `None` when it is gone.
pub fn goal_mob(ents: &Entities, mob: EntityId, game_time: i64) -> Option<GoalMob> {
    let e = ents.store.get(mob)?;
    let m = ents.mob(mob)?;
    let (pos, rot) = (e.pos(), e.rot());
    let target = target_of(Some(m)).and_then(|id| ents.store.get(id));
    let target_pos = target
        .as_ref()
        .map_or(Vec3::ZERO, hybrid_world::entity::EntityRef::pos);
    Some(GoalMob {
        mob: e.uuid(),
        pos: [pos.x, pos.y, pos.z],
        yaw: rot.y_rot,
        pitch: rot.x_rot,
        health: m.health,
        on_ground: e.flags().contains(EntityFlags::ON_GROUND),
        navigating: m.nav.is_in_progress(),
        target: target
            .as_ref()
            .map_or(0, hybrid_world::entity::EntityRef::uuid),
        target_pos: [target_pos.x, target_pos.y, target_pos.z],
        game_time,
    })
}

/// `Mob.getTarget`: the attack target memory of brain mobs, else the target.
pub fn target_of(m: Option<&MobData>) -> Option<EntityId> {
    let m = m?;
    match m.brain.as_deref() {
        Some(b) if b.is_registered(MemoryType::AttackTarget) => b.entity(MemoryType::AttackTarget),
        _ => m.target,
    }
}

/// Whether `mob` may target `target` (`asValidTarget` with `canAttack`): a living mob that can
/// be attacked or a living player in survival or adventure mode, not itself.
pub fn valid_target(ents: &Entities, mob: EntityId, target: EntityId) -> bool {
    if target == mob {
        return false;
    }
    if let Some(p) = ents.player(target) {
        return !p.survival.is_dead_or_dying() && !p.unseen_or_creative();
    }
    ents.mob(target)
        .is_some_and(|m| m.is_alive() && Game::stand_attackable(m))
}

/// `Mob.setTarget` with the plugins' target event ([`EventKind::EntityTarget`], `reason` from
/// `target_reason`): brain mobs take it as their attack target memory. Returns `false` when a
/// plugin cancelled it (the mob keeps its target) or `mob` is no mob. `hooks` are the level's
/// hooks for the event, if a plugin listens.
pub fn change_target(
    hooks: Option<&(dyn GameHooks + Send)>,
    ents: &mut Entities,
    mob: EntityId,
    target: Option<EntityId>,
    reason: u32,
) -> bool {
    if ents.mob(mob).is_none() {
        return false;
    }
    if let Some(hooks) = hooks {
        let named = |id: EntityId| {
            ents.store
                .get(id)
                .map(|e| (e.uuid(), e.kind().name().to_owned()))
        };
        let (entity, entity_type) = named(mob).unwrap_or_default();
        let (other, other_type) = target.and_then(named).unwrap_or_default();
        let mut ev = crate::hooks::Event {
            entity,
            entity_type,
            other,
            other_type,
            cause: reason,
            ..crate::hooks::Event::new(EventKind::EntityTarget)
        };
        hooks.event(crate::hooks::HookWorld::entities(ents), &mut ev);
        if ev.cancelled {
            return false;
        }
    }
    let had_target = ents
        .mob(mob)
        .and_then(|m| m.target)
        .is_some_and(|old| valid_target(ents, mob, old));
    let Some(m) = ents.mob_mut(mob) else {
        return false;
    };
    if let Some(b) = m.brain.as_deref_mut()
        && b.is_registered(MemoryType::AttackTarget)
    {
        b.set_opt(
            MemoryType::AttackTarget,
            target.map(crate::mob::brain::MemValue::Entity),
        );
    }
    super::assign_target(m, had_target, target);
    true
}

/// The plugin goal flags ([`goal_flag`]) are `Goal.Flag` bits.
const _: () = assert!(
    goal_flag::MOVE == 1 && goal_flag::LOOK == 2 && goal_flag::JUMP == 4 && goal_flag::TARGET == 8
);
