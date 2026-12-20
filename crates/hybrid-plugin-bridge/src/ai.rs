//! `hybrid.ai` for plugins: mobs' targets, navigation, attacks and plugin goals,
//! and NPCs. The logic lives in [`super::entity_api`] and [`super::npc_api`].

use hybrid_abi::ai::{ContextGoalSpec, GoalInfo, GoalSpec, NpcSpec, PathPoint, goal_clear};
use hybrid_abi::{BlockPos, Key, Uuid, Vec3, WorldHandle};
use hybrid_data::names;
use hybrid_plugin_host::PluginGoal;
use hybrid_plugin_host::api::{AiRead, AiWrite, Error, Result, keys};

use super::npcs::NpcSpawn;

use super::entities::{str_of, valid_pos, vec3};
use super::{LevelView, PluginWorld, goals, npcs};

/// The highest speed modifier of `navigate` and `move_to`.
const MAX_SPEED: f64 = 100.0;

/// The longest properties JSON of a player NPC (a skin's texture is about 1 KiB).
const MAX_PROPERTIES: usize = 1 << 16;

fn err(code: i32) -> Error {
    Error::code(code)
}

/// A player NPC's profile name: 1 to 16 characters without control characters.
fn check_profile_name(name: &str) -> Result<()> {
    if (1..=16).contains(&name.chars().count()) && !name.chars().any(char::is_control) {
        Ok(())
    } else {
        Err(Error::invalid("a profile name has 1 to 16 characters"))
    }
}

fn check_properties(properties: &str) -> Result<()> {
    if properties.len() > MAX_PROPERTIES {
        return Err(Error::invalid("the profile properties are too long"));
    }
    Ok(())
}

fn check_move(to: Vec3, speed: f64) -> Result<[f64; 3]> {
    let to = vec3(to);
    if !valid_pos(to) || !speed.is_finite() || speed > MAX_SPEED {
        return Err(Error::invalid("the position or speed is out of range"));
    }
    Ok(to)
}

macro_rules! ai_read {
    ($($t:ty),*) => {$(
        impl AiRead for $t {
            fn target(&self, mob: Uuid) -> Result<Uuid> {
                target(self, mob)
            }

            fn goals(&self, mob: Uuid, out: &mut dyn FnMut(&GoalInfo)) -> Result<()> {
                goals(self, mob, out)
            }

            fn path(&self, mob: Uuid, out: &mut dyn FnMut(&PathPoint)) -> Result<()> {
                push_points(goals::current_path(self, mob.to_u128()).map_err(err)?, out);
                Ok(())
            }

            fn nav_flags(&self, mob: Uuid) -> Result<u32> {
                goals::nav_flags(self, mob.to_u128()).map_err(err)
            }
        }
    )*};
}

ai_read!(PluginWorld<'_>, LevelView<'_>);

fn goals(w: &impl super::ReadWorld, mob: Uuid, out: &mut dyn FnMut(&GoalInfo)) -> Result<()> {
    for g in goals::goals(w, mob.to_u128()).map_err(err)? {
        out(&GoalInfo {
            size: hybrid_abi::size_of::<GoalInfo>(),
            key: keys::intern(&g.key)?,
            id: g.id,
            priority: g.priority,
            flags: u32::from(g.flags),
            running: u32::from(g.running),
            target: u32::from(g.target),
        });
    }
    Ok(())
}

fn push_points(points: Vec<(hybrid_base::BlockPos, u32)>, out: &mut dyn FnMut(&PathPoint)) {
    for (p, flags) in points {
        out(&PathPoint {
            size: hybrid_abi::size_of::<PathPoint>(),
            flags,
            pos: BlockPos {
                x: p.x,
                y: p.y,
                z: p.z,
            },
        });
    }
}

fn check_look(at: Vec3, yaw_speed: f32, pitch_max: f32) -> Result<[f64; 3]> {
    let at = vec3(at);
    if !valid_pos(at) || !yaw_speed.is_finite() || !pitch_max.is_finite() {
        return Err(Error::invalid("the position or rotation is out of range"));
    }
    Ok(at)
}

fn check_nav_flags(flags: u32) -> Result<()> {
    use hybrid_abi::ai::nav_flag;
    if flags & !(nav_flag::OPEN_DOORS | nav_flag::PASS_DOORS | nav_flag::FLOAT) != 0 {
        return Err(Error::invalid("unknown nav_flag bits"));
    }
    Ok(())
}

fn target(w: &impl super::ReadWorld, mob: Uuid) -> Result<Uuid> {
    goals::mob_target(w, mob.to_u128())
        .map_err(err)?
        .map(Uuid::from_u128)
        .ok_or_else(|| Error::not_found("the mob has no target"))
}

impl AiWrite for PluginWorld<'_> {
    fn set_target(&mut self, mob: Uuid, target: Uuid) -> Result<()> {
        let target = (target.to_u128() != 0).then(|| target.to_u128());
        goals::set_mob_target(self, mob.to_u128(), target).map_err(err)
    }

    fn navigate(&mut self, mob: Uuid, to: Vec3, speed: f64) -> Result<()> {
        let to = check_move(to, speed)?;
        goals::navigate(self, mob.to_u128(), to, speed).map_err(err)
    }

    fn move_to(&mut self, mob: Uuid, to: Vec3, speed: f64) -> Result<()> {
        let to = check_move(to, speed)?;
        if speed < 0.0 {
            return Err(Error::invalid("the speed is negative"));
        }
        npcs::move_to(self, mob.to_u128(), to, speed).map_err(err)
    }

    fn attack(&mut self, mob: Uuid, target: Uuid) -> Result<bool> {
        if mob.to_u128() == target.to_u128() {
            return Err(Error::invalid("a mob cannot attack itself"));
        }
        npcs::attack(self, mob.to_u128(), target.to_u128()).map_err(err)
    }

    fn add_goal(&mut self, mob: Uuid, goal: &GoalSpec) -> Result<u64> {
        let goal = PluginGoal::of_caller(goal)?;
        goals::add_goal(self, mob.to_u128(), goal).map_err(err)
    }

    fn remove_goal(&mut self, mob: Uuid, goal: u64) -> Result<()> {
        goals::remove_goal(self, mob.to_u128(), goal).map_err(err)
    }

    fn clear_goals(&mut self, mob: Uuid, which: u32) -> Result<()> {
        if which & !(goal_clear::GOALS | goal_clear::TARGETS) != 0 {
            return Err(Error::invalid("unknown goal_clear bits"));
        }
        goals::clear_goals(self, mob.to_u128(), which).map_err(err)
    }

    fn spawn_npc(&mut self, _world: WorldHandle, spec: &NpcSpec) -> Result<Uuid> {
        if (spec.size as usize) < size_of::<NpcSpec>() {
            return Err(Error::invalid("the NPC spec is too small"));
        }
        let kind = keys::require(spec.kind)?;
        // SAFETY: the plugin's strings are valid for the call.
        let (name, properties) = unsafe { (str_of(spec.name)?, str_of(spec.properties)?) };
        check_properties(properties)?;
        let pos = vec3(spec.pos);
        if !valid_pos(pos) || !spec.yaw.is_finite() || !spec.pitch.is_finite() {
            return Err(Error::invalid("the position or rotation is out of range"));
        }
        if kind == names::entity_type::PLAYER {
            check_profile_name(name)?;
        }
        let uuid = spec.uuid.to_u128();
        let npc = NpcSpawn {
            kind,
            pos,
            yaw: spec.yaw,
            pitch: spec.pitch,
            uuid: (uuid != 0).then_some(uuid),
            name,
            properties,
            flags: spec.flags,
        };
        npcs::spawn_npc(self, &npc)
            .map(Uuid::from_u128)
            .map_err(err)
    }

    fn set_npc_profile(&mut self, npc: Uuid, name: &str, properties: &str) -> Result<()> {
        check_properties(properties)?;
        check_profile_name(name)?;
        npcs::set_profile(self, npc.to_u128(), name, properties).map_err(err)
    }

    fn add_context_goal(&mut self, mob: Uuid, goal: &ContextGoalSpec) -> Result<u64> {
        let goal = PluginGoal::of_caller_with_context(goal)?;
        goals::add_goal(self, mob.to_u128(), goal).map_err(err)
    }

    fn remove_vanilla_goals(&mut self, mob: Uuid, key: Key) -> Result<()> {
        let key = keys::require(key)?;
        goals::remove_vanilla_goals(self, mob.to_u128(), key).map_err(err)
    }

    fn find_path(
        &mut self,
        mob: Uuid,
        to: Vec3,
        reach: i32,
        out: &mut dyn FnMut(&PathPoint),
    ) -> Result<()> {
        let to = check_move(to, 0.0)?;
        if !(0..=256).contains(&reach) {
            return Err(Error::invalid("the reach range is out of range"));
        }
        push_points(
            goals::find_path(self, mob.to_u128(), to, reach).map_err(err)?,
            out,
        );
        Ok(())
    }

    fn set_nav_flags(&mut self, mob: Uuid, flags: u32) -> Result<()> {
        check_nav_flags(flags)?;
        goals::set_nav_flags(self, mob.to_u128(), flags).map_err(err)
    }

    fn look_at(&mut self, mob: Uuid, at: Vec3, yaw_speed: f32, pitch_max: f32) -> Result<()> {
        let at = check_look(at, yaw_speed, pitch_max)?;
        goals::look_at(self, mob.to_u128(), at, yaw_speed, pitch_max).map_err(err)
    }
}

/// A read-only view changes no AI, except a goal's context: the AI of the goal's own mob
/// ([`hybrid_abi::ai::ContextGoalSpec`]).
impl AiWrite for LevelView<'_> {
    fn set_target(&mut self, mob: Uuid, target: Uuid) -> Result<()> {
        let target = (target.to_u128() != 0).then(|| target.to_u128());
        goals::set_target_in_goal(self, mob.to_u128(), target).map_err(err)
    }

    fn navigate(&mut self, mob: Uuid, to: Vec3, speed: f64) -> Result<()> {
        let to = check_move(to, speed)?;
        goals::navigate_in_goal(self, mob.to_u128(), to, speed).map_err(err)
    }

    fn move_to(&mut self, mob: Uuid, to: Vec3, speed: f64) -> Result<()> {
        let to = check_move(to, speed)?;
        if speed < 0.0 {
            return Err(Error::invalid("the speed is negative"));
        }
        goals::move_in_goal(self, mob.to_u128(), to, speed).map_err(err)
    }

    fn attack(&mut self, mob: Uuid, target: Uuid) -> Result<bool> {
        if mob.to_u128() == target.to_u128() {
            return Err(Error::invalid("a mob cannot attack itself"));
        }
        goals::attack_in_goal(self, mob.to_u128(), target.to_u128()).map_err(err)
    }

    fn find_path(
        &mut self,
        mob: Uuid,
        to: Vec3,
        reach: i32,
        out: &mut dyn FnMut(&PathPoint),
    ) -> Result<()> {
        let to = check_move(to, 0.0)?;
        if !(0..=256).contains(&reach) {
            return Err(Error::invalid("the reach range is out of range"));
        }
        push_points(
            goals::find_path(self, mob.to_u128(), to, reach).map_err(err)?,
            out,
        );
        Ok(())
    }

    fn set_nav_flags(&mut self, mob: Uuid, flags: u32) -> Result<()> {
        check_nav_flags(flags)?;
        goals::set_nav_flags(self, mob.to_u128(), flags).map_err(err)
    }

    fn look_at(&mut self, mob: Uuid, at: Vec3, yaw_speed: f32, pitch_max: f32) -> Result<()> {
        let at = check_look(at, yaw_speed, pitch_max)?;
        goals::look_at(self, mob.to_u128(), at, yaw_speed, pitch_max).map_err(err)
    }
}
