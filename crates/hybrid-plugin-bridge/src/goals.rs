//! Mob targets, navigation and plugin goals of the world a plugin call runs on.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use std::sync::Arc;

use super::ReadWorld;
use hybrid_abi::{self as abi, status};
use hybrid_base::{BlockPos, Vec3};
use hybrid_game::entities::Entities;
use hybrid_game::hooks::{GoalAction, GoalMob, HookWorld, PluginGoal as GamePluginGoal};
use hybrid_game::mob::{Family, Kind, Tick, plugin_goals as plugin};
use hybrid_plugin_host::PluginGoal;
use hybrid_world::entity::EntityId;

use super::player_props::{any_entity, position};
use super::{LevelView, PluginWorld, Stacks};

type Result<T> = std::result::Result<T, i32>;

fn mob_id(entities: &Entities, uuid: u128) -> Result<EntityId> {
    let id = any_entity(entities, uuid)?;
    if entities.mob(id).is_some() {
        Ok(id)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// `Mob.getTarget` (the attack target memory of brain mobs).
pub(super) fn mob_target(w: &impl ReadWorld, mob: u128) -> Result<Option<u128>> {
    let entities = w.entities()?;
    let id = mob_id(entities, mob)?;
    Ok(plugin::target_of(entities.mob(id))
        .and_then(|t| entities.store.get(t))
        .map(|e| e.uuid()))
}

/// `Mob.setTarget` with the target event (reason `PLUGIN`): `INVALID_ARGUMENT` for a target
/// it cannot attack (`asValidTarget`), `ERROR` when a plugin cancelled it.
pub(super) fn set_mob_target(
    w: &mut PluginWorld<'_>,
    mob: u128,
    target: Option<u128>,
) -> Result<()> {
    let level = w.0.level_mut();
    let id = mob_id(&level.entities, mob)?;
    let target = match target {
        None => None,
        Some(uuid) => {
            let t = any_entity(&level.entities, uuid)?;
            if !plugin::valid_target(&level.entities, id, t) {
                return Err(status::INVALID_ARGUMENT);
            }
            Some(t)
        }
    };
    if plugin::target_of(level.entities.mob(id)) == target {
        return Ok(());
    }
    let hooks = level.hooks_for(hybrid_game::hooks::EventKind::EntityTarget);
    if plugin::change_target(
        hooks.as_deref(),
        &mut level.entities,
        id,
        target,
        abi::events::target_reason::PLUGIN,
    ) {
        Ok(())
    } else {
        Err(status::ERROR)
    }
}

/// `PathNavigation.moveTo(x, y, z, speed)` of the mob's own navigation; a speed of 0 or less
/// stops it (`navigation.stop()`). `NOT_FOUND` when it finds no path.
pub(super) fn navigate(w: &mut PluginWorld<'_>, mob: u128, to: [f64; 3], speed: f64) -> Result<()> {
    let pos = position(to)?;
    let id = mob_id(w.0.entities(), mob)?;
    if speed <= 0.0 {
        if let Some(m) = w.0.entities_mut().mob_mut(id) {
            m.nav.stop();
        }
        return Ok(());
    }
    let dimension = w.0.dimension().to_owned();
    let (w_level, w_frame) = w.0.level_and_frame();
    let found = w_frame.with_entities(w_level, &dimension, |level, ents, env, cx| {
        // A plugin's `moveTo` finds its path at once: no per-tick node budget applies.
        cx.path_budget = u64::MAX;
        let mut t = Tick {
            level,
            ents,
            env,
            cx,
            id,
        };
        t.exists() && hybrid_game::mob::move_to_pos(&mut t, pos, speed)
    });
    if found {
        Ok(())
    } else {
        Err(status::NOT_FOUND)
    }
}

/// The tick of a mob whose plugin goal runs, as a goal's context lends it
/// ([`LevelView::with_tick`]).
pub trait MobTick {
    /// The mob's world to read.
    fn world(&self) -> HookWorld<'_>;
    /// The mob.
    fn mob(&self) -> EntityId;
    /// Runs `f` with the tick.
    fn run(&mut self, f: &mut dyn FnMut(&mut Tick<'_, '_>));
}

impl MobTick for Tick<'_, '_> {
    fn world(&self) -> HookWorld<'_> {
        HookWorld::split(self.level, self.ents)
    }

    fn mob(&self) -> EntityId {
        self.id
    }

    fn run(&mut self, f: &mut dyn FnMut(&mut Tick<'_, '_>)) {
        f(self);
    }
}

/// A world in which plugin AI calls get the tick of a mob ([`with_mob`]).
pub(super) trait MobAccess {
    /// Runs `f` on the tick of `mob`.
    fn mob_tick(&mut self, mob: u128, f: &mut dyn FnMut(&mut Tick<'_, '_>)) -> Result<()>;
}

impl MobAccess for PluginWorld<'_> {
    fn mob_tick(&mut self, mob: u128, f: &mut dyn FnMut(&mut Tick<'_, '_>)) -> Result<()> {
        let id = mob_id(self.0.entities(), mob)?;
        let dimension = self.0.dimension().to_owned();
        let (level, frame) = self.0.level_and_frame();
        frame.with_entities(level, &dimension, |level, ents, env, cx| {
            // A plugin's path query finds its path at once: no per-tick node budget applies.
            cx.path_budget = u64::MAX;
            let mut t = Tick {
                level,
                ents,
                env,
                cx,
                id,
            };
            if t.exists() {
                f(&mut t);
            }
        });
        Ok(())
    }
}

impl MobAccess for LevelView<'_> {
    /// Only the mob whose goal runs: other writes wait for a task.
    fn mob_tick(&mut self, mob: u128, f: &mut dyn FnMut(&mut Tick<'_, '_>)) -> Result<()> {
        let tick = self.tick.as_deref_mut().ok_or(status::WRONG_OWNER)?;
        let own = tick
            .world()
            .entities
            .and_then(|e| e.store.get(tick.mob()))
            .map(|e| e.uuid());
        if own != Some(mob) {
            return Err(status::WRONG_OWNER);
        }
        tick.run(f);
        Ok(())
    }
}

/// Runs `f` on the tick of `mob` in `w`; `NOT_FOUND` when it is gone before.
pub(super) fn with_mob<R>(
    w: &mut impl MobAccess,
    mob: u128,
    f: impl FnOnce(&mut Tick<'_, '_>) -> Result<R>,
) -> Result<R> {
    let mut f = Some(f);
    let mut out = Err(status::NOT_FOUND);
    w.mob_tick(mob, &mut |t| {
        if let Some(f) = f.take()
            && t.exists()
        {
            out = f(t);
        }
    })?;
    out
}

/// A plugin's goal as the game's goal selector runs it, with the world it belongs to.
#[derive(Debug)]
struct GoalAdapter {
    goal: PluginGoal,
    world: hybrid_abi::WorldHandle,
    /// The key it is listed with.
    key: &'static str,
    /// The item stacks plugins hold (for the view of a goal with a context).
    stacks: Arc<Stacks>,
}

impl GoalAdapter {
    fn view(&self, m: &GoalMob) -> hybrid_abi::ai::GoalMob {
        let vec = |p: [f64; 3]| abi::Vec3 {
            x: p[0],
            y: p[1],
            z: p[2],
        };
        hybrid_abi::ai::GoalMob {
            size: abi::size_of::<hybrid_abi::ai::GoalMob>(),
            mob: abi::Uuid::from_u128(m.mob),
            world: self.world,
            pos: vec(m.pos),
            yaw: m.yaw,
            pitch: m.pitch,
            health: m.health,
            on_ground: u32::from(m.on_ground),
            navigating: u32::from(m.navigating),
            target: abi::Uuid::from_u128(m.target),
            target_pos: vec(m.target_pos),
            game_time: m.game_time,
        }
    }

    /// Calls the goal; one with a context gets the mob's world through its tick.
    fn call<R>(
        &self,
        t: &mut Tick<'_, '_>,
        f: impl FnOnce(Option<&mut dyn hybrid_plugin_host::api::World>) -> R,
    ) -> R {
        if !self.goal.has_context() {
            return f(None);
        }
        let mut view = LevelView::new(
            HookWorld::NONE,
            self.world.index,
            self.world.generation,
            &self.stacks,
        )
        .with_tick(t);
        f(Some(&mut view))
    }
}

impl GamePluginGoal for GoalAdapter {
    fn priority(&self) -> i32 {
        self.goal.priority()
    }

    fn flags(&self) -> u32 {
        self.goal.flags()
    }

    fn is_target(&self) -> bool {
        self.goal.is_target()
    }

    fn key(&self) -> &str {
        self.key
    }

    fn can_use(&self, t: &mut Tick<'_, '_>, mob: &GoalMob) -> bool {
        let mob = self.view(mob);
        self.call(t, |w| self.goal.can_use(w, &mob))
    }

    fn can_continue(&self, t: &mut Tick<'_, '_>, mob: &GoalMob) -> bool {
        let mob = self.view(mob);
        self.call(t, |w| self.goal.can_continue(w, &mob))
    }

    fn start(&self, t: &mut Tick<'_, '_>, mob: &GoalMob) {
        let mob = self.view(mob);
        self.call(t, |w| self.goal.start(w, &mob));
    }

    fn stop(&self, t: &mut Tick<'_, '_>, mob: &GoalMob) {
        let mob = self.view(mob);
        self.call(t, |w| self.goal.stop(w, &mob));
    }

    fn tick(&self, t: &mut Tick<'_, '_>, mob: &GoalMob) -> GoalAction {
        let mob = self.view(mob);
        let a = self.call(t, |w| self.goal.tick(w, &mob));
        GoalAction {
            actions: a.actions,
            move_to: [a.move_to.x, a.move_to.y, a.move_to.z],
            speed: a.speed,
            look_at: [a.look_at.x, a.look_at.y, a.look_at.z],
            target: a.target.to_u128(),
        }
    }
}

/// Mobs whose AI runs no goal selector: armor stands and mannequins, the ender dragon.
fn runs_goals(kind: Kind) -> bool {
    kind.family() != Family::Decor && kind != Kind::EnderDragon
}

/// `GoalSelector.addGoal` of a plugin goal (after the mob's Vanilla goals): `UNSUPPORTED` for
/// a mob without a goal selector, `ERROR` when its selector is full. A refused goal goes back
/// to the plugin unfreed (its `drop` never runs).
pub(super) fn add_goal(w: &mut PluginWorld<'_>, mob: u128, goal: PluginGoal) -> Result<u64> {
    let world = hybrid_plugin_host::api::Owned::handle(w);
    let stacks = Arc::clone(&w.1.plugin().item_stacks);
    let key = goal
        .key()
        .and_then(hybrid_plugin_host::api::keys::name)
        .unwrap_or("hybrid:plugin");
    let entities = w.0.entities_mut();
    let checked = mob_id(entities, mob).and_then(|id| {
        if entities.mob(id).is_some_and(|m| runs_goals(m.kind)) {
            Ok(id)
        } else {
            Err(status::UNSUPPORTED)
        }
    });
    let id = match checked {
        Ok(id) => id,
        Err(refused) => {
            goal.refuse();
            return Err(refused);
        }
    };
    let adapter = GoalAdapter {
        goal,
        world,
        key,
        stacks,
    };
    plugin::add(entities, id, adapter).map_err(|refused| {
        refused.goal.refuse();
        status::ERROR
    })
}

/// `GoalSelector.removeGoal` of a plugin goal: `NOT_FOUND` when the mob does not have it.
pub(super) fn remove_goal(w: &mut PluginWorld<'_>, mob: u128, goal: u64) -> Result<()> {
    with_mob(w, mob, |t| {
        if plugin::remove(t, goal) {
            Ok(())
        } else {
            Err(status::NOT_FOUND)
        }
    })
}

/// `GoalSelector.removeAllGoals` of the mob's Vanilla goals (`goal_clear` bits), done with its
/// next AI tick. Brain mobs (villagers, piglins, ...) act through their brain, not goals:
/// `UNSUPPORTED`.
pub(super) fn clear_goals(w: &mut PluginWorld<'_>, mob: u128, which: u32) -> Result<()> {
    let entities = w.0.entities_mut();
    let id = mob_id(entities, mob)?;
    let m = entities.mob(id).ok_or(status::NOT_FOUND)?;
    if m.brain.is_some() || !runs_goals(m.kind) {
        return Err(status::UNSUPPORTED);
    }
    if plugin::request_clear(entities, id, which) {
        Ok(())
    } else {
        Err(status::NOT_FOUND)
    }
}

/// `MobGoals.removeGoal(mob, key)` of the mob's Vanilla goals, done with its next AI tick.
pub(super) fn remove_vanilla_goals(w: &mut PluginWorld<'_>, mob: u128, key: &str) -> Result<()> {
    let entities = w.0.entities_mut();
    let id = mob_id(entities, mob)?;
    if plugin::request_remove(entities, id, key) {
        Ok(())
    } else {
        Err(status::NOT_FOUND)
    }
}

/// `MobGoals.getAllGoals`: `UNSUPPORTED` for brain mobs.
pub(super) fn goals(w: &impl ReadWorld, mob: u128) -> Result<Vec<plugin::GoalEntry>> {
    let entities = w.entities()?;
    let id = mob_id(entities, mob)?;
    if entities.mob(id).is_some_and(|m| m.brain.is_some()) {
        return Err(status::UNSUPPORTED);
    }
    plugin::list(entities, id).ok_or(status::NOT_FOUND)
}

/// A path's points with their `path_point` marks.
pub(super) fn points(path: &hybrid_game::mob::Path) -> Vec<(BlockPos, u32)> {
    use hybrid_abi::ai::path_point;
    let reaches = if path.reached { path_point::REACHES } else { 0 };
    path.nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let next = if i == path.next { path_point::NEXT } else { 0 };
            (n.pos(), reaches | next)
        })
        .collect()
}

/// `Pathfinder.getCurrentPath`; `NOT_FOUND` when it follows none.
pub(super) fn current_path(w: &impl ReadWorld, mob: u128) -> Result<Vec<(BlockPos, u32)>> {
    let entities = w.entities()?;
    let id = mob_id(entities, mob)?;
    let m = entities.mob(id).ok_or(status::NOT_FOUND)?;
    match &m.nav.path {
        Some(p) if !p.is_done() => Ok(points(p)),
        _ => Err(status::NOT_FOUND),
    }
}

/// `Pathfinder.findPath(location, radius)`: `createPath(pos, reach)` of the mob's navigation.
pub(super) fn find_path(
    w: &mut impl MobAccess,
    mob: u128,
    to: [f64; 3],
    reach: i32,
) -> Result<Vec<(BlockPos, u32)>> {
    let to = position(to)?;
    with_mob(w, mob, |t| {
        let block = BlockPos::containing(to.x, to.y, to.z);
        hybrid_game::mob::create_path_to(t, block, reach)
            .map(|p| points(&p))
            .ok_or(status::NOT_FOUND)
    })
}

/// The `nav_flag` bits of a mob's navigation.
pub(super) fn nav_flags(w: &impl ReadWorld, mob: u128) -> Result<u32> {
    use hybrid_abi::ai::nav_flag;
    let entities = w.entities()?;
    let id = mob_id(entities, mob)?;
    let nav = &entities.mob(id).ok_or(status::NOT_FOUND)?.nav;
    Ok((u32::from(nav.can_open_doors) * nav_flag::OPEN_DOORS)
        | (u32::from(nav.can_pass_doors) * nav_flag::PASS_DOORS)
        | (u32::from(nav.can_float) * nav_flag::FLOAT))
}

/// Sets the `nav_flag` bits of a mob's navigation.
pub(super) fn set_nav_flags(w: &mut impl MobAccess, mob: u128, flags: u32) -> Result<()> {
    use hybrid_abi::ai::nav_flag;
    with_mob(w, mob, |t| {
        let nav = &mut t.mob().nav;
        nav.can_open_doors = flags & nav_flag::OPEN_DOORS != 0;
        nav.can_pass_doors = flags & nav_flag::PASS_DOORS != 0;
        nav.can_float = flags & nav_flag::FLOAT != 0;
        Ok(())
    })
}

/// `Mob.lookAt(x, y, z, headRotationSpeed, maxHeadPitch)`.
pub(super) fn look_at(
    w: &mut impl MobAccess,
    mob: u128,
    at: [f64; 3],
    yaw_speed: f32,
    pitch_max: f32,
) -> Result<()> {
    let at = position(at)?;
    with_mob(w, mob, |t| {
        let yaw_speed = if yaw_speed < 0.0 {
            t.mob_ref().kind.head_rot_speed()
        } else {
            yaw_speed
        };
        let pitch_max = if pitch_max < 0.0 {
            hybrid_game::mob::max_head_x_rot(t.mob_ref())
        } else {
            pitch_max
        };
        t.mob().look.set_look_at(at, yaw_speed, pitch_max);
        Ok(())
    })
}

/// `Mob.setTarget` of the mob whose goal runs, with the target event (as [`set_mob_target`]).
pub(super) fn set_target_in_goal(
    w: &mut LevelView<'_>,
    mob: u128,
    target: Option<u128>,
) -> Result<()> {
    with_mob(w, mob, |t| {
        let target = match target {
            None => None,
            Some(uuid) => {
                let id = any_entity(t.ents, uuid)?;
                if !plugin::valid_target(t.ents, t.id, id) {
                    return Err(status::INVALID_ARGUMENT);
                }
                Some(id)
            }
        };
        if plugin::target_of(t.ents.mob(t.id)) == target {
            return Ok(());
        }
        let hooks = t
            .level
            .hooks_for(hybrid_game::hooks::EventKind::EntityTarget);
        if plugin::change_target(
            hooks.as_deref(),
            t.ents,
            t.id,
            target,
            abi::events::target_reason::PLUGIN,
        ) {
            Ok(())
        } else {
            Err(status::ERROR)
        }
    })
}

/// `navigation.moveTo` (or `stop` for a speed of 0 or less) of the mob whose goal runs.
pub(super) fn navigate_in_goal(
    w: &mut LevelView<'_>,
    mob: u128,
    to: [f64; 3],
    speed: f64,
) -> Result<()> {
    let pos = position(to)?;
    with_mob(w, mob, |t| {
        if speed <= 0.0 {
            t.mob().nav.stop();
            Ok(())
        } else if hybrid_game::mob::move_to_pos(t, pos, speed) {
            Ok(())
        } else {
            Err(status::NOT_FOUND)
        }
    })
}

/// The move control's wanted position of the mob whose goal runs.
pub(super) fn move_in_goal(
    w: &mut LevelView<'_>,
    mob: u128,
    to: [f64; 3],
    speed: f64,
) -> Result<()> {
    let pos: Vec3 = position(to)?;
    with_mob(w, mob, |t| {
        t.mob().move_ctl.set_wanted_position(pos, speed);
        Ok(())
    })
}

/// `Mob.doHurtTarget` with the swing of the main hand, of the mob whose goal runs.
pub(super) fn attack_in_goal(w: &mut LevelView<'_>, mob: u128, target: u128) -> Result<bool> {
    let w_data = crate::game_data_of(&*w);
    with_mob(w, mob, |t| {
        let target = any_entity(t.ents, target)?;
        hybrid_game::mob::behavior_swing(t, false);
        Ok(t.exists() && hybrid_game::mob::mob_attack(w_data.as_deref(), t, target))
    })
}
