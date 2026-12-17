//! A guard: `/guard` spawns a villager-like NPC that walks back to its post when it strays
//! and looks at players near it, through an AI goal.

#![forbid(unsafe_code)]

use hybrid_plugin::abi::ai::NpcSpec;
use hybrid_plugin::abi::ai::{GoalAction, GoalMob, goal_action, goal_flag};
use hybrid_plugin::prelude::*;
use hybrid_plugin::{Goal, raw};

struct Guards;

fn distance(a: Vec3, b: Vec3) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

impl Plugin for Guards {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let kind = load.key("minecraft:player")?;
        load.command(
            Command::literal("guard")
                .requires_level(2)
                .executes(move |_, ctx, inv| {
                    let player = inv.player()?;
                    let here = ctx.entity(player.uuid()).location()?;
                    let spec = NpcSpec {
                        size: hybrid_plugin::record_size::<NpcSpec>(),
                        kind: kind.raw(),
                        pos: here.pos,
                        yaw: here.yaw,
                        pitch: 0.0,
                        uuid: Uuid::NIL,
                        name: hybrid_plugin::abi::Str::new("Guard"),
                        properties: hybrid_plugin::abi::Str::EMPTY,
                        flags: hybrid_plugin::abi::ai::npc_flag::AI,
                    };
                    let guard = raw::ai::spawn_npc(ctx, here.world, &spec)?;
                    let post = here.pos;
                    ctx.entity(guard).add_goal(Goal::new(
                        1,
                        goal_flag::MOVE | goal_flag::LOOK,
                        move |mob: &GoalMob| {
                            distance(mob.pos, post) > 3.0 || mob.target_pos.x.is_finite()
                        },
                        move |mob: &GoalMob, action: &mut GoalAction| {
                            if distance(mob.pos, post) > 3.0 {
                                action.actions |= goal_action::MOVE;
                                action.move_to = post;
                                action.speed = 1.0;
                            } else {
                                action.actions |= goal_action::LOOK;
                                action.look_at = mob.target_pos;
                            }
                        },
                    ))?;
                    inv.reply(&text!("<green>A guard stands here now"))?;
                    Ok(1)
                }),
        )?;
        Ok(Guards)
    }
}

hybrid_plugin::export_plugin!(Guards);
