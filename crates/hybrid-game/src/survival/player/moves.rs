//! The survival effects of a player's moves: jumps, step sounds, climbing, fall damage and movement statistics.

use crate::actions::{Game, LocationEffects, MobActions, Spawn};

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// The survival effects of one accepted client move, in Vanilla's order: the jump's exhaustion,
/// `doCheckFallDamage`, the fall reset after moving up and `checkMovementStatistics`.
pub fn on_move(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    mv: MoveRecord,
) {
    if player.survival.is_dead_or_dying() {
        return;
    }
    let flags = entity.as_ref().flags();
    let sprinting = mv.sprinting;
    let crouching = flags.contains(EntityFlags::CROUCHING);
    if mv.was_on_ground && !mv.on_ground && mv.moved_upwards {
        // `ServerPlayer.jumpFromGround`.
        let cost = if sprinting {
            exhaustion::SPRINT_JUMP
        } else {
            exhaustion::JUMP
        };
        jump_from_ground(entity, player, env, mv.from, sprinting.then_some(mv.y_rot));
        // The world lent with the jump's event ([`event_world`]).
        let me = (entity.as_ref().uuid(), entity.as_ref().rot());
        let kind = crate::gameplay_actions::kind_of(crate::gameplay_actions::action::PLAYER_JUMP);
        event_world_if(env, entity, player, kind, (), |hooks, world| {
            crate::gameplay_actions::player_jump(hooks, world, me, mv.from, mv.to);
        });
        player.stats.award(custom::JUMP, 1);
        let reason = if sprinting {
            crate::gameplay_events::exhaustion_reason::JUMP_SPRINT
        } else {
            crate::gameplay_events::exhaustion_reason::JUMP
        };
        cause_food_exhaustion(player, cost, reason);
    }
    if mv.stuck {
        entity.set_velocity(Vec3::ZERO);
    }
    // `Entity.move(MoverType.PLAYER)` of a vertical move sets the ground state where the
    // collision took the player (its step sounds stand on that), then the client's ground
    // state and move set it at the target (`setOnGroundWithMovement`, then again in
    // `updateFallDistanceAndCheckFallDamageForClientControlledEntity`, which finds the same).
    if let Some(c) = mv.collision.filter(|c| c.vertical) {
        check_supporting(entity, player, env, c.below, c.to, Some(c.movement));
    }
    // Then `restituteMovementAfterCollisions` (`canSimulateMovement` holds for players on the
    // server): a move into a block stops the server's motion of the player on that axis, so
    // a landing starts its next server-side travel from rest.
    if let Some(c) = mv.collision {
        let collided = super::travel::Collided {
            x: !super::travel::java_equal(c.delta.x, c.movement.x),
            z: !super::travel::java_equal(c.delta.z, c.movement.z),
            vertical: c.vertical && c.delta.y != c.movement.y,
            below: c.delta.y < 0.0,
        };
        super::travel::restitute_after_collisions(
            entity,
            player,
            env,
            collided,
            (c.to, c.movement),
        );
    }
    // The emission comes from inside `Entity.move(MoverType.PLAYER)`, also for a move the
    // checks after it reject: where its collision took the player, on the ground only if a
    // vertical move landed (`verticalCollisionBelow`, not the client's report).
    let mut moving = mv;
    let movement = if let Some(c) = mv.collision {
        moving.to = c.to;
        moving.on_ground = if c.vertical {
            c.below
        } else {
            mv.was_on_ground
        };
        c.movement
    } else {
        // Without a collision move (no blocks, or no movement check) only a level move
        // keeps the ground state from before the packet.
        if mv.to.y - mv.from.y == 0.0 {
            moving.on_ground = mv.was_on_ground;
        }
        mv.to - mv.from
    };
    if emits_movement(player, flags, moving.on_ground) {
        let support = player.survival.supporting;
        movement_emission(entity, player, env, moving, movement, support);
    }
    if mv.accepted {
        check_supporting(
            entity,
            player,
            env,
            mv.on_ground,
            mv.to,
            Some(mv.to - mv.from),
        );
    }
    check_fall_damage(
        entity,
        player,
        env,
        mv.to - mv.from,
        (mv.on_ground, crouching),
        mv.known_movement,
    );
    if !mv.accepted {
        // The rejected move only checks the fall damage before the player goes back.
        return;
    }
    if mv.moved_upwards {
        reset_fall_distance(player);
    }
    update_climbable(entity, player, env);
    movement_statistics(player, entity, env, mv);
}

/// `LivingEntity.jumpFromGround` of a jump the client reported, from where it jumped: the jump
/// power (`JUMP_STRENGTH` times the block's jump factor plus Jump Boost) as upward motion, a
/// push in the facing while sprinting, and the viewers get the motion (`needsSync`). A hit
/// in the air then keeps the jump's motion like in Vanilla.
fn jump_from_ground(
    entity: &mut EntityMut<'_>,
    player: &PlayerData,
    env: &Env<'_>,
    from: Vec3,
    sprint_y_rot: Option<f32>,
) {
    let factor = |pos: BlockPos| {
        env.blocks
            .block_state(pos)
            .map_or(1.0, |s| s.block().info().jump_factor)
    };
    let here = factor(block_pos(from));
    let block_factor = if here == 1.0 {
        factor(pos_below_affecting_movement(env, player, from))
    } else {
        here
    };
    let strength = Game::player_data_attribute(
        player,
        "minecraft:jump_strength",
        f64::from(0.42_f32),
        0.0,
        32.0,
    );
    let boost = player
        .survival
        .effects
        .amplifier(hybrid_item::effect::MobEffect::JUMP_BOOST)
        .map_or(0.0, |a| 0.1 * (a as f32 + 1.0));
    let power = strength as f32 * block_factor + boost;
    if power <= 1.0e-5 {
        return;
    }
    let v = entity.as_ref().velocity();
    let mut v = Vec3::new(v.x, f64::from(power).max(v.y), v.z);
    if let Some(y_rot) = sprint_y_rot {
        let angle = f64::from(y_rot * crate::physics::DEG_TO_RAD);
        v.x += f64::from(-hybrid_base::math::sin(angle)) * 0.2;
        v.z += f64::from(hybrid_base::math::cos(angle)) * 0.2;
    }
    entity.set_velocity(v);
    entity.set_flags(EntityFlags::HAS_IMPULSE, true);
}

/// [`on_move`] of the tick's accepted client moves of a player, in order. An attack of the
/// tick learns the fall distance of the moves before its packet
/// ([`crate::player::AttackPose::fall_distance`]: a falling hit stays critical when the
/// client lands in the same batch).
pub fn apply_moves(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let moves = std::mem::take(&mut player.connection.movement.moves);
    let end = entity.as_ref().pos();
    let last = moves.len().saturating_sub(1);
    for (i, mv) in moves.iter().enumerate() {
        // Vanilla handles each packet where that move put the player: an earlier move of the
        // batch checks the fluids, the block below and the climbable at its own target, not
        // where the tick's last move left the player.
        let here = i < last && mv.to != end;
        if here {
            entity.set_pos(mv.to);
        }
        let fall = player.survival.fall_distance;
        for action in &mut player.connection.entity_actions {
            if let crate::state::player::connection::EntityAction::Attack { pose, .. } = action
                && pose.moves == i
            {
                pose.fall_distance = Some(fall);
            }
        }
        on_move(entity, player, env, *mv);
        if here && entity.as_ref().pos() == mv.to {
            entity.set_pos(end);
        }
    }
    let mut moves = moves;
    moves.clear();
    player.connection.movement.moves = moves;
}

/// Whether a move of the player emits anything (`Entity.move`): `Player.getMovementEmission`
/// is `NONE` while flying or sneaking on the ground, a spectator moves without physics and a
/// passenger never emits.
pub(super) fn emits_movement(player: &PlayerData, flags: EntityFlags, on_ground: bool) -> bool {
    player.game_mode != GameMode::Spectator
        && !player.survival.flying
        && !(on_ground && flags.contains(EntityFlags::CROUCHING))
        && !flags.contains(EntityFlags::PASSENGER)
}

/// `Entity.applyMovementEmissionAndPlaySound` for a player's move (see [`emits_movement`]):
/// `delta` is the collided movement, which counts even where it is too small to move the
/// player. The step and swim sounds for the others and the `STEP` and `SWIM` game events.
pub(super) fn movement_emission(
    entity: &EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    mv: MoveRecord,
    delta: Vec3,
    support: crate::state::motion::SupportingBlock,
) {
    let (moved, horizontal) = (
        (delta.length() * f64::from(0.6_f32)) as f32,
        ((delta.x * delta.x + delta.z * delta.z).sqrt() * f64::from(0.6_f32)) as f32,
    );
    let pos = mv.to;
    // `getOnPos()` and `getOnPosLegacy()`.
    let blocks = MoveBlocks(env.blocks, env.border);
    let supporting_pos = support.on_pos(&blocks, pos, 1.0e-5);
    let effect_pos = support.on_pos(&blocks, pos, 0.2);
    let state = |p: BlockPos| env.blocks.block_state(p);
    let Some(supporting) = state(supporting_pos) else {
        return;
    };
    let climbing = env.facts.step_climbable(supporting.block());
    let swimming = entity.as_ref().flags().contains(EntityFlags::SWIMMING);
    // `isCrouching`: the pose, which follows the sneak key only at the end of the tick.
    let crouching = entity.as_ref().pose() == Pose::Crouching;
    let s = &mut player.survival;
    s.move_dist += if climbing { moved } else { horizontal };
    if s.move_dist <= s.next_step || supporting.is_air() {
        return;
    }
    let step = |p: BlockPos, vibrate: bool, out: &mut Vec<_>| -> bool {
        let Some(st) = state(p) else {
            return false;
        };
        if st.is_air() {
            return false;
        }
        let climbable = env.facts.step_climbable(st.block());
        if (mv.on_ground || climbable || crouching && delta.y == 0.0) && !swimming {
            if vibrate {
                out.push((crate::game_events::events().step, pos, Some(st)));
            }
            true
        } else {
            false
        }
    };
    let only_effect = supporting_pos == effect_pos;
    let mut produced = step(effect_pos, only_effect, &mut s.game_events);
    let effect_stepped = produced;
    if !only_effect {
        produced |= step(supporting_pos, true, &mut s.game_events);
    }
    let me = entity.as_ref();
    let (id, velocity) = (me.id(), me.velocity());
    if produced {
        s.next_step = next_step(s.move_dist);
    } else if s.fluids.in_water() {
        s.next_step = next_step(s.move_dist);
        player_swim_sound(player, env, id, pos, velocity);
        player
            .survival
            .game_events
            .push((crate::game_events::events().swim, pos, None));
    }
    if effect_stepped && let Some(on_state) = state(effect_pos) {
        player_walking_step_sound(player, env, id, pos, velocity, effect_pos, on_state);
    }
}

/// `Player.playSound`: heard by everybody but the player.
fn step_sound_event(
    env: &mut Env<'_>,
    id: EntityId,
    pos: Vec3,
    sound: hybrid_protocol::packets::play::clientbound::SoundEvent,
    volume: f32,
    pitch: f32,
) {
    if sound.0 == i32::from(hybrid_data::block::NO_SOUND) {
        return;
    }
    let seed = crate::output::sound_seed(env.seeds);
    crate::output::play_sound_event(
        env.out,
        Some(id),
        pos,
        sound,
        SoundSource::Players,
        volume,
        pitch,
        seed,
    );
}

/// `Entity.playStepSound` / `playMuffledStepSound` of a block's sound type.
fn block_step_sound(
    env: &mut Env<'_>,
    id: EntityId,
    pos: Vec3,
    state: hybrid_data::block::BlockState,
    muffled: bool,
) {
    let st = state.block().sound();
    let sound =
        hybrid_protocol::packets::play::clientbound::SoundEvent(i32::from(st.step_sound));
    if muffled {
        step_sound_event(env, id, pos, sound, st.volume * 0.05, st.pitch * 0.8);
    } else {
        step_sound_event(env, id, pos, sound, st.volume * 0.15, st.pitch);
    }
}

/// `Entity.waterSwimSound` of a player (`entity.player.swim`).
fn player_swim_sound(player: &mut PlayerData, env: &mut Env<'_>, id: EntityId, pos: Vec3, v: Vec3) {
    let point_two = f64::from(0.2_f32);
    let volume =
        ((v.x * v.x * point_two + v.y * v.y + v.z * v.z * point_two).sqrt() as f32 * 0.35).min(1.0);
    let r = &mut player.survival.random;
    let pitch = 1.0 + (r.next_float() - r.next_float()) * 0.4;
    step_sound_event(
        env,
        id,
        pos,
        crate::output::sound_event("minecraft:entity.player.swim"),
        volume,
        pitch,
    );
}

/// `Entity.walkingStepSound` of a player: `Player.playStepSound` (in water the swim sound and
/// a muffled step; else the block above for carpets and snow, combined with the muffled block
/// below for `#combination_step_sound_blocks`), then the amethyst chime.
fn player_walking_step_sound(
    player: &mut PlayerData,
    env: &mut Env<'_>,
    id: EntityId,
    pos: Vec3,
    velocity: Vec3,
    on_pos: BlockPos,
    on_state: hybrid_data::block::BlockState,
) {
    if player.survival.fluids.in_water() {
        player_swim_sound(player, env, id, pos, velocity);
        block_step_sound(env, id, pos, on_state, true);
    } else {
        let above_pos = BlockPos::new(on_pos.x, on_pos.y + 1, on_pos.z);
        let above = env.blocks.block_state(above_pos);
        let combination = above.is_some_and(|a| {
            Game::in_block_tag(
                env.data,
                a,
                hybrid_data::tags::block::COMBINATION_STEP_SOUND_BLOCKS,
            )
        });
        let inside = above.is_some_and(|a| {
            Game::in_block_tag(
                env.data,
                a,
                hybrid_data::tags::block::INSIDE_STEP_SOUND_BLOCKS,
            )
        });
        match above {
            Some(a) if combination => {
                block_step_sound(env, id, pos, a, false);
                block_step_sound(env, id, pos, on_state, true);
            }
            Some(a) if inside => block_step_sound(env, id, pos, a, false),
            _ => block_step_sound(env, id, pos, on_state, false),
        }
    }
    let s = &mut player.survival;
    if s.tick_count >= s.last_crystal_tick.saturating_add(20)
        && Game::in_block_tag(
            env.data,
            on_state,
            hybrid_data::tags::block::CRYSTAL_SOUND_BLOCKS,
        )
    {
        let decay =
            hybrid_base::jmath::pow(0.997, f64::from(s.tick_count - s.last_crystal_tick)) as f32;
        s.crystal_intensity = (s.crystal_intensity * decay + 0.07).min(1.0);
        let pitch = 0.5 + s.crystal_intensity * s.random.next_float() * 1.2;
        let volume = 0.1 + s.crystal_intensity * 1.2;
        s.last_crystal_tick = s.tick_count;
        step_sound_event(
            env,
            id,
            pos,
            crate::output::sound_event("minecraft:block.amethyst_block.chime"),
            volume,
            pitch,
        );
    }
}

/// `Entity.nextStep`: `(int) moveDist + 1`.
fn next_step(move_dist: f32) -> f32 {
    (move_dist as i32).saturating_add(1) as f32
}

/// `onClimbable`: remembers the climbable block the player is in for the fall message.
fn update_climbable(entity: &EntityMut<'_>, player: &mut PlayerData, env: &Env<'_>) {
    if player.game_mode == GameMode::Spectator {
        return;
    }
    let pos = block_pos(entity.as_ref().pos());
    if let Some(state) = env.blocks.block_state(pos) {
        let block = state.block();
        if env.facts.is_climbable(block) {
            player.survival.last_climbable = Some(FallLocation::of_block(
                block.name(),
                env.facts.is_trapdoor(block),
            ));
        }
    }
}

/// `LivingEntity.checkFallDamage` → `Entity.checkFallDamage` → `Block.fallOn`.
fn check_fall_damage(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    movement: Vec3,
    (on_ground, crouching): (bool, bool),
    known_movement: Vec3,
) {
    let dy = movement.y;
    // 26.4 no longer updates the fluids here (`LivingEntity.checkFallDamage`).
    let pos = entity.as_ref().pos();
    if dy < 0.0 {
        fall_damage_resetting_hack(entity, player, env, movement);
    }
    let on_pos = super::travel::on_pos(env, player, pos, 0.2);
    let Some(on_state) = env.blocks.block_state(on_pos) else {
        // `touchingUnloadedChunk`.
        return;
    };
    // `updateFallDistanceAndCheckFallDamage`: the fall of the move, scaled by
    // `EntityFluidInteraction.getFallDistanceMultiplier` (water touched on the way or around
    // the player ends it, lava halves it).
    if dy < 0.0 {
        player.survival.fall_distance -= dy;
    }
    let fluids = player.survival.fluids;
    let multiplier = if player.survival.water_touched_while_moving || fluids.in_water() {
        0.0
    } else if fluids.in_lava() {
        0.5
    } else {
        1.0
    };
    player.survival.fall_distance *= multiplier;
    if on_ground {
        mace_landing_particles(player, env, on_pos, on_state);
    }
    if on_ground {
        let fall = player.survival.fall_distance;
        if fall > 0.0 {
            // `onChangedBlock` of a landing.
            if Game::on_changed_block(entity, player, env) {
                player.survival.equipment_dirty = true;
            }
            // The context is the supporting block, else the block 0.2 below.
            let context = player
                .survival
                .supporting
                .pos
                .and_then(|p| env.blocks.block_state(p))
                .unwrap_or(on_state);
            player.survival.game_events.push((
                crate::game_events::events().hit_ground,
                pos,
                Some(context),
            ));
            // `TurtleEggBlock.fallOn`: one egg in three breaks (spawn protection is not
            // checked).
            if on_state.block() == hybrid_data::block::ids::TURTLE_EGG {
                player.survival.world_actions.push(
                    crate::state::mob::world_action::WorldAction::TrampleTurtleEgg {
                        pos: on_pos,
                        can_destroy: true,
                        randomness: 3,
                    },
                );
            }
            match env.facts.landing(on_state) {
                Landing::Fall(multiplier) => {
                    cause_fall_damage(entity, player, env, fall, multiplier, env.types.fall);
                }
                Landing::Slime => {
                    // `SlimeBlock.fallOn`: a sneaking player neither bounces nor takes damage.
                    if !crouching {
                        cause_fall_damage(entity, player, env, fall, 0.0, env.types.fall);
                    }
                }
                Landing::Honey => {
                    let id = entity.as_ref().id();
                    player_sound(env, id, pos, "minecraft:block.honey_block.slide");
                    env.out.push(Effect::Tracking {
                        entity: id,
                        with_self: true,
                        packet: SharedPacket::of(&EntityEvent {
                            entity_id: entity.as_ref().network_id().0,
                            event: entity_event::HONEY_SLIDE,
                        }),
                    });
                    if cause_fall_damage(entity, player, env, fall, 0.2, env.types.fall) {
                        // The honey block's fall sound (`soundType.getFallSound()`).
                        let sound = crate::output::sound_event("minecraft:block.honey_block.fall");
                        step_sound_event(env, id, pos, sound, 0.5, 0.75);
                    }
                }
                Landing::Stalagmite => {
                    let kind = env.types.stalagmite;
                    cause_fall_damage(entity, player, env, fall + 2.5, 2.0, kind);
                }
                Landing::Bed => {
                    let fall = fall * f64::from(1.0_f32 - 0.5);
                    cause_fall_damage(entity, player, env, fall, 1.0, env.types.fall);
                }
                Landing::Farmland => {
                    // `FarmlandBlock.fallOn` (spawn protection is not checked).
                    if f64::from(env.random.next_float()) < fall - 0.5 {
                        let dims = entity.as_ref().dims();
                        if crate::block::contact::can_trample(dims.width, dims.height) {
                            let id = entity.as_ref().id();
                            player.survival.world_actions.push(
                                crate::state::mob::world_action::WorldAction::TrampleFarmland(
                                    on_pos,
                                    id,
                                    Some(known_movement),
                                ),
                            );
                        }
                    }
                    cause_fall_damage(entity, player, env, fall, 1.0, env.types.fall);
                }
                Landing::PowderSnow => {
                    if fall >= 4.0 {
                        let id = entity.as_ref().id();
                        let sound = if fall < 7.0 {
                            "minecraft:entity.player.small_fall"
                        } else {
                            "minecraft:entity.player.big_fall"
                        };
                        player_sound(env, id, pos, sound);
                    }
                }
            }
        }
        reset_fall_distance(player);
        player.survival.last_climbable = None;
    }
}

/// `ServerPlayer.checkFallDamage` of a landing: after a mace smash on the ground the landing
/// bursts block particles.
fn mace_landing_particles(
    player: &mut PlayerData,
    env: &mut Env<'_>,
    on_pos: BlockPos,
    on_state: hybrid_data::block::BlockState,
) {
    if player.survival.spawn_extra_particles_on_fall && player.survival.fall_distance > 0.0 {
        let center = Vec3::new(
            f64::from(on_pos.x) + 0.5,
            f64::from(on_pos.y) + 1.0,
            f64::from(on_pos.z) + 0.5,
        );
        let count = (50.0 * player.survival.fall_distance).clamp(0.0, 200.0) as i32;
        let mut particle = crate::level::particles::simple("minecraft:block");
        hybrid_protocol::codec::write_varint(&mut particle.options, i32::from(on_state.0));
        let packet = crate::level::particles::packet(
            particle,
            center,
            count,
            Vec3::new(0.3, 0.3, 0.3),
            f64::from(0.15_f32),
        );
        env.out.push(Effect::Nearby {
            pos: center,
            range: 32.0,
            except: None,
            packet: SharedPacket::of(&packet),
        });
        player.survival.spawn_extra_particles_on_fall = false;
    }
}

/// `ServerPlayer.fallDamageResettingHack` of a downward client move: the blocks its box
/// passes from `position - movement` to the player's position. A climbable block, cobweb or
/// sweet berry bush the player's position passes (`#fall_damage_resetting`) and an End portal,
/// End gateway or instant Nether portal reset the fall; water on the way zeroes the fall
/// distance multiplier until the next fluid update (`visitedFluidDuringMovement`).
fn fall_damage_resetting_hack(
    entity: &EntityMut<'_>,
    player: &mut PlayerData,
    env: &Env<'_>,
    movement: Vec3,
) {
    use crate::survival::inside::{collided_along_vector, for_each_block_intersected_between};
    let e = entity.as_ref();
    let to = e.pos();
    let from = to - movement;
    let target = e.aabb();
    let start = target.offset(-movement.x, -movement.y, -movement.z);
    let instant_nether = env.rules.get(Rule::PLAYERS_NETHER_PORTAL_DEFAULT_DELAY) == 0;
    let (mut reset, mut water) = (false, false);
    for_each_block_intersected_between(from, to, target, |pos, _| {
        let Some(state) = env.blocks.block_state(pos) else {
            return true;
        };
        let block = state.block();
        let portal = block == hybrid_data::block::ids::END_PORTAL
            || block == hybrid_data::block::ids::END_GATEWAY
            || (block == hybrid_data::block::ids::NETHER_PORTAL && instant_nether);
        if portal
            || (Game::in_block_tag(
                env.data,
                state,
                hybrid_data::tags::block::FALL_DAMAGE_RESETTING,
            ) && clips_block(pos, from, to))
        {
            reset = true;
        }
        let fluid = state.fluid_state();
        if !fluid.is_empty() && env.facts.is_water(fluid) {
            // `collidedWithFluid`: the fluid's box (`FluidState.getAABB`) on the way.
            let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
            let height = crate::survival::blocks::fluid_height(env.blocks, env.facts, pos, fluid);
            let part = hybrid_base::Aabb::new(x, y, z, x + 1.0, y + f64::from(height), z + 1.0);
            water |= collided_along_vector(start, movement, part);
        }
        true
    });
    if reset {
        reset_fall_distance(player);
    }
    if water {
        player.survival.water_touched_while_moving = true;
    }
}

/// `Shapes.block().clip(from, to, pos) != null`: the way from `from` to `to` starts in or
/// passes through the block at `pos`.
fn clips_block(pos: BlockPos, from: Vec3, to: Vec3) -> bool {
    let diff = to - from;
    if diff.length_sqr() < 1.0e-7 {
        return false;
    }
    let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let b = hybrid_base::Aabb::new(x, y, z, x + 1.0, y + 1.0, z + 1.0);
    let test = from + diff * 0.001;
    let inside = (x..x + 1.0).contains(&test.x)
        && (y..y + 1.0).contains(&test.y)
        && (z..z + 1.0).contains(&test.z);
    inside || crate::clipping::aabb_clip(&b, from, to).is_some()
}

/// `ShelfMushroomBlock.bounceOn`: the bounce sound at the block below that affects the
/// movement (`getBlockPosBelowThatAffectsMyMovement`) of an entity at `pos`.
pub fn shelf_mushroom_bounce(seeds: &crate::seeds::Seeds, out: &mut Vec<Effect>, pos: Vec3) {
    let below = BlockPos::new(
        hybrid_base::math::floor(pos.x),
        hybrid_base::math::floor(pos.y - 0.500_001),
        hybrid_base::math::floor(pos.z),
    );
    play_sound(
        out,
        None,
        Vec3::new(
            f64::from(below.x) + 0.5,
            f64::from(below.y) + 0.5,
            f64::from(below.z) + 0.5,
        ),
        "minecraft:block.shelf_mushroom.bounce",
        hybrid_protocol::packets::play::clientbound::SoundSource::Blocks,
        1.0,
        1.0,
        crate::output::sound_seed(seeds),
    );
}

/// `calculateFallDamage`.
#[cfg(test)]
pub fn fall_damage(fall_distance: f64, multiplier: f32) -> i32 {
    fall_damage_with(fall_distance, multiplier, SAFE_FALL_DISTANCE)
}

/// `calculateFallDamage` with the `safe_fall_distance` attribute value (Jump Boost raises it).
pub fn fall_damage_with(fall_distance: f64, multiplier: f32, safe_fall_distance: f64) -> i32 {
    let power = fall_distance + 1.0e-6 - safe_fall_distance;
    // `Mth.floor(double)`.
    hybrid_base::math::floor(power * f64::from(multiplier))
}

/// `Entity.propagateFallToPassengers` for a player riding a falling mob.
pub(crate) fn passenger_fall(
    ents: &mut crate::state::Entities,
    env: &mut Env<'_>,
    player: EntityId,
    fall_distance: f64,
    multiplier: f32,
    kind: DamageKind,
) {
    // The plugins' events of the hurt see the player in the world.
    super::lend_player(None, ents, env, &mut None, player, |entity, data, env| {
        cause_fall_damage(entity, data, env, fall_distance, multiplier, kind);
    });
}

/// `Player.causeFallDamage` → `LivingEntity.causeFallDamage`.
fn cause_fall_damage(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    fall_distance: f64,
    multiplier: f32,
    kind: DamageKind,
) -> bool {
    if player.survival.abilities.mayfly && player.connection.paper.flying_spares_falls() {
        return false;
    }
    // `LivingEntity.causeFallDamage`: a fall after an impulse counts from its impact point.
    let fall_distance = match player.survival.impulse_impact {
        Some(impact) => {
            let effective = fall_distance.min(impact.y - entity.as_ref().pos().y);
            if effective <= 0.0 || player.survival.impulse_grace == 0 {
                player.survival.impulse_impact = None;
                player.survival.impulse_grace = 0;
            }
            effective
        }
        None => fall_distance,
    };
    if fall_distance >= 2.0 {
        let cm = (fall_distance * 100.0).round() as i32;
        player.stats.award(custom::FALL_ONE_CM, cm);
    }
    let safe = player.survival.effects.attribute(
        crate::status::attribute::Attribute::SAFE_FALL_DISTANCE,
        SAFE_FALL_DISTANCE,
    );
    let damage = fall_damage_with(fall_distance, multiplier, safe);
    if damage > 0 {
        let id = entity.as_ref().id();
        let pos = entity.as_ref().pos();
        let sound = if damage > 4 {
            "minecraft:entity.player.big_fall"
        } else {
            "minecraft:entity.player.small_fall"
        };
        player_sound(env, id, pos, sound);
        // `playBlockFallSound`: the block 0.2 below the feet.
        if let Some(st) = env.blocks.block_state(BlockPos::new(
            hybrid_base::math::floor(pos.x),
            hybrid_base::math::floor(pos.y - f64::from(0.2_f32)),
            hybrid_base::math::floor(pos.z),
        )) && !st.is_air()
        {
            let t = st.block().sound();
            let sound =
                hybrid_protocol::packets::play::clientbound::SoundEvent(i32::from(t.fall_sound));
            step_sound_event(env, id, pos, sound, t.volume * 0.5, t.pitch * 0.75);
        }
        player.survival.impulse_impact = None;
        player.survival.impulse_grace = 0;
        let amount = damage as f32;
        hurt(entity, player, env, DamageSource::of(kind), amount);
    }
    damage > 0
}

/// `ServerPlayer.checkMovementStatistics`: the distance statistics and the exhaustion of
/// swimming, walking in water and sprinting (players never ride yet).
fn movement_statistics(
    player: &mut PlayerData,
    entity: &EntityMut<'_>,
    env: &Env<'_>,
    mv: MoveRecord,
) {
    let (dx, dy, dz) = (
        mv.to.x - mv.from.x,
        mv.to.y - mv.from.y,
        mv.to.z - mv.from.z,
    );
    // `didNotMove`.
    if dx * dx + dy * dy + dz * dz < 1.0e-5 {
        return;
    }
    // `Math.round((float)Math.sqrt(...) * 100.0F)`.
    let cm = |d: f64| ((d.sqrt() as f32) * 100.0).round() as i32;
    let cost = |per_meter: f32, cm: i32| per_meter * cm as f32 * 0.01;
    let flags = entity.as_ref().flags();
    let fluids = player.survival.fluids;
    // `onClimbable`.
    let climbable = player.game_mode != GameMode::Spectator
        && env
            .blocks
            .block_state(block_pos(entity.as_ref().pos()))
            .is_some_and(|s| env.facts.is_climbable(s.block()));
    let in_fluid = |player: &mut PlayerData, stat, d: i32, reason: u32| {
        if d > 0 {
            player.stats.award(stat, d);
            cause_food_exhaustion(player, cost(exhaustion::SWIM, d), reason);
        }
    };
    if flags.contains(EntityFlags::SWIMMING) {
        let d = cm(dx * dx + dy * dy + dz * dz);
        in_fluid(
            player,
            custom::SWIM_ONE_CM,
            d,
            crate::gameplay_events::exhaustion_reason::SWIM,
        );
    } else if fluids.eye_in_water {
        let d = cm(dx * dx + dy * dy + dz * dz);
        in_fluid(
            player,
            custom::WALK_UNDER_WATER_ONE_CM,
            d,
            crate::gameplay_events::exhaustion_reason::WALK_UNDERWATER,
        );
    } else if fluids.in_water() {
        let d = cm(dx * dx + dz * dz);
        in_fluid(
            player,
            custom::WALK_ON_WATER_ONE_CM,
            d,
            crate::gameplay_events::exhaustion_reason::WALK_ON_WATER,
        );
    } else if climbable {
        if dy > 0.0 {
            let up = (dy * 100.0).round() as i32;
            player.stats.award(custom::CLIMB_ONE_CM, up);
        }
    } else if mv.on_ground {
        let d = cm(dx * dx + dz * dz);
        if d > 0 {
            if mv.sprinting {
                player.stats.award(custom::SPRINT_ONE_CM, d);
                cause_food_exhaustion(
                    player,
                    cost(exhaustion::SPRINT, d),
                    crate::gameplay_events::exhaustion_reason::SPRINT,
                );
            } else if entity.as_ref().pose() == Pose::Crouching {
                player.stats.award(custom::CROUCH_ONE_CM, d);
            } else {
                player.stats.award(custom::WALK_ONE_CM, d);
            }
        }
    } else if flags.contains(EntityFlags::FALL_FLYING) {
        player
            .stats
            .award(custom::AVIATE_ONE_CM, cm(dx * dx + dy * dy + dz * dz));
    } else {
        let d = cm(dx * dx + dz * dz);
        if d > 25 {
            player.stats.award(custom::FLY_ONE_CM, d);
        }
    }
}
