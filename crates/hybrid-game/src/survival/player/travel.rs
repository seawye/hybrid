//! The server-side travel simulation of a player: gravity, air and fluid travel, gliding and the move itself.

use crate::actions::{ElytraActions, Game, MobActions, MobLiving};
use hybrid_data::names;

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

pub(super) fn cut_off(v: Vec3) -> Vec3 {
    let (x, z) = if v.x * v.x + v.z * v.z < 9.0e-6 {
        (0.0, 0.0)
    } else {
        (v.x, v.z)
    };
    let y = if v.y.abs() < 0.003 { 0.0 } else { v.y };
    Vec3::new(x, y, z)
}

/// `Player.travel` steers a swimmer toward the look direction before the collision move.
/// Without jump input, looking up only lifts the player while still below the surface.
pub(super) fn travel_velocity(
    entity: &hybrid_world::entity::EntityRef<'_>,
    player: &PlayerData,
    blocks: &dyn BlockAccess,
) -> Vec3 {
    let mut v = cut_off(entity.velocity());
    if entity.flags().contains(EntityFlags::SWIMMING)
        && !player.survival.flying
        && player.game_mode != GameMode::Spectator
    {
        let rot = entity.rot();
        let look = Game::mob_view_vector(rot.x_rot, rot.y_rot).y;
        let pos = entity.pos();
        if look <= 0.0
            || blocks
                .block_state(BlockPos::containing(pos.x, pos.y + 1.0 - 0.1, pos.z))
                .is_some_and(|s| !s.fluid_state().is_empty())
        {
            let rate = if look < -0.2 { 0.085 } else { 0.06 };
            v.y += (look - v.y) * rate;
        }
    }
    v
}

/// `LivingEntity.aiStep` → `Player.travel` without input, for a player the server moves itself
/// ([`Survival::simulate_movement`]): the small motion cut-off, then air or fluid travel with
/// gravity, friction and block collisions (`Entity.move`).
pub(super) fn simulate_travel(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) {
    let velocity = travel_velocity(&entity.as_ref(), player, env.blocks);
    entity.set_velocity(velocity);
    // A dying player keeps moving (`travel` runs for immobile entities too).
    let fluids = player.survival.fluids;
    if fluids.in_water() || fluids.in_lava() {
        travel_in_fluid(entity, player, env);
    } else if entity.as_ref().flags().contains(EntityFlags::FALL_FLYING) {
        travel_fall_flying(entity, player, env);
    } else {
        travel_in_air(entity, player, env);
    }
}

/// `move(SELF, (0, dy, 0))` of a player the server moves itself (the riptide lift).
pub fn lift_player(
    ents: &mut crate::state::Entities,
    env: &mut Env<'_>,
    player: EntityId,
    dy: f64,
) {
    // The move may hurt (fall damage): its events see the player in the world.
    super::lend_player(None, ents, env, &mut None, player, |entity, data, env| {
        let v = entity.as_ref().velocity();
        let stuck = data.connection.movement.stuck;
        simulate_move(entity, data, env, Vec3::new(0.0, dy, 0.0));
        // A cobweb's slowed move stops the motion.
        if stuck == data.connection.movement.stuck {
            entity.set_velocity(v);
        }
    });
}

/// `travelFallFlying`: the glide (`updateFallFlyingMovement`), the move, and the damage of
/// flying into a wall; on a climbable block the player falls normally and stops gliding.
fn travel_fall_flying(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    if player.survival.last_climbable.is_some() {
        travel_in_air(entity, player, env);
        if Game::may_stop_gliding(entity, player, env) {
            // `stopFallFlying`: set and cleared, sent also when it started this tick.
            entity.set_flags(EntityFlags::FALL_FLYING, false);
            entity.force_data_item(hybrid_world::entity::SHARED_FLAGS_ITEM);
        }
        return;
    }
    let last = entity.as_ref().velocity();
    let last_speed = (last.x * last.x + last.z * last.z).sqrt();
    let rot = entity.as_ref().rot();
    let gravity = player_gravity(entity, player);
    let m = Game::fall_flying_movement(last, rot.x_rot, rot.y_rot, gravity);
    entity.set_velocity(m);
    simulate_move(entity, player, env, m);
    fall_flying_collisions(entity, player, env, last_speed);
}

/// `handleFallFlyingCollisions` after the glide's move: losing horizontal speed against a wall
/// (`horizontalCollision`) hurts by [`Game::fly_into_wall_damage`] with a fall sound.
pub(super) fn fall_flying_collisions(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    last_speed: f64,
) {
    if !player.survival.horizontal_collision {
        return;
    }
    let now = entity.as_ref().velocity();
    let new_speed = (now.x * now.x + now.z * now.z).sqrt();
    let Some(damage) = Game::fly_into_wall_damage(last_speed, new_speed) else {
        return;
    };
    // `getFallDamageSound((int) damage)`.
    let sound = if damage as i32 > 4 {
        names::sound_event::ENTITY_PLAYER_BIG_FALL
    } else {
        names::sound_event::ENTITY_PLAYER_SMALL_FALL
    };
    // `Player.playSound`: everyone near but the player hears it.
    let (id, pos) = (entity.as_ref().id(), entity.as_ref().pos());
    super::player_sound(env, id, pos, sound);
    let source = DamageSource::of(env.types.fly_into_wall);
    hurt(entity, player, env, source, damage);
}

/// The `minecraft:gravity` attribute of players.
const GRAVITY: f64 = 0.08;

/// `getEffectiveGravity` of a player.
pub(super) fn player_gravity(entity: &EntityMut<'_>, player: &PlayerData) -> f64 {
    gravity_for_motion(
        entity.as_ref().flags(),
        player,
        entity.as_ref().velocity().y,
    )
}

pub(super) fn gravity_for_motion(flags: EntityFlags, player: &PlayerData, dy: f64) -> f64 {
    let gravity = if flags.contains(EntityFlags::NO_GRAVITY) {
        0.0
    } else {
        GRAVITY
    };
    player
        .survival
        .effects
        .effective_gravity(gravity, dy <= 0.0)
}

/// `getOnPos(offset)` of the player at `pos`, from its supporting block.
pub(super) fn on_pos(env: &Env<'_>, player: &PlayerData, pos: Vec3, offset: f32) -> BlockPos {
    let blocks = MoveBlocks(env.blocks, env.border);
    player.survival.supporting.on_pos(&blocks, pos, offset)
}

/// `getBlockPosBelowThatAffectsMyMovement`.
pub(super) fn pos_below_affecting_movement(
    env: &Env<'_>,
    player: &PlayerData,
    pos: Vec3,
) -> BlockPos {
    on_pos(env, player, pos, 0.500_001)
}

/// `checkSupportingBlock(onGround, movement)` of the player with its feet at `at`.
pub(super) fn check_supporting(
    entity: &EntityMut<'_>,
    player: &mut PlayerData,
    env: &Env<'_>,
    on_ground: bool,
    at: Vec3,
    movement: Option<Vec3>,
) {
    let aabb = entity.as_ref().dims().bounding_box(at);
    let blocks = MoveBlocks(env.blocks, env.border);
    // `findSupportingBlock` collides in the player's context: after a fall of more than 2.5
    // blocks powder snow has its falling shape (the server's fall distance is the one from
    // before the move, which only the packets update).
    let snow = snow_collision(player.survival.fall_distance);
    player
        .survival
        .supporting
        .check(&blocks, on_ground, &aabb, at, movement, snow);
}

/// The powder snow shape of a player's collisions with the fall distance `fall_distance`.
pub(super) fn snow_collision(fall_distance: f64) -> crate::physics::SnowCollision {
    if fall_distance > 2.5 {
        crate::physics::SnowCollision::Falling
    } else {
        crate::physics::SnowCollision::None
    }
}

fn travel_in_air(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let pos = entity.as_ref().pos();
    let on_ground = entity.as_ref().flags().contains(EntityFlags::ON_GROUND);
    let below = pos_below_affecting_movement(env, player, pos);
    let below_state = env.blocks.block_state(below);
    let block_friction = match below_state {
        Some(state) if on_ground => state.block().info().friction,
        _ => 1.0,
    };
    let v = entity.as_ref().velocity();
    simulate_move(entity, player, env, v);
    let movement = entity.as_ref().velocity();
    let mut y = movement.y;
    if let Some(a) = player
        .survival
        .effects
        .amplifier(hybrid_item::effect::MobEffect::LEVITATION)
    {
        y += (0.05 * f64::from(a + 1) - movement.y) * 0.2;
    } else {
        // `travelInAir`: the server always applies gravity, also below the world.
        y -= player_gravity(entity, player);
    }
    let friction = block_friction * 0.91;
    entity.set_velocity(Vec3::new(
        movement.x * f64::from(friction),
        y * f64::from(0.98_f32),
        movement.z * f64::from(friction),
    ));
}

fn travel_in_fluid(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let falling = entity.as_ref().velocity().y <= 0.0;
    let old_y = entity.as_ref().pos().y;
    let gravity = player_gravity(entity, player);
    let v = entity.as_ref().velocity();
    let slow_down = player_water_slow_down(player, entity.as_ref().flags());
    simulate_move(entity, player, env, v);
    let movement = entity.as_ref().velocity();
    if player.survival.fluids.in_water() {
        // `travelInWater` without input.
        entity.set_velocity(water_motion(
            movement,
            slow_down,
            gravity,
            falling,
            entity.as_ref().flags(),
        ));
    } else {
        entity.set_velocity(Game::lava_motion(
            movement,
            gravity,
            falling,
            player.survival.fluids.lava_height <= 0.4,
            entity.as_ref().flags().contains(EntityFlags::SPRINTING),
        ));
    }
    // `jumpOutOfFluid`.
    let v = entity.as_ref().velocity();
    if player.survival.horizontal_collision {
        let pos = entity.as_ref().pos();
        let probe =
            entity
                .as_ref()
                .aabb()
                .offset(v.x, v.y + f64::from(0.6_f32) - pos.y + old_y, v.z);
        let blocks = MoveBlocks(env.blocks, env.border);
        let mut scratch = Vec::new();
        let snow = snow_collision(player.survival.fall_distance);
        if crate::physics::no_collision_in_context(&blocks, &probe, pos.y, snow, &mut scratch)
            && !crate::physics::contains_any_liquid(&blocks, &probe)
        {
            entity.set_velocity(Vec3::new(v.x, f64::from(0.3_f32), v.z));
        }
    }
}

/// Water drag and `getFluidFallingAdjustedMovement` after the collision.
pub(super) fn water_motion(
    velocity: Vec3,
    slow_down: f32,
    gravity: f64,
    falling: bool,
    flags: EntityFlags,
) -> Vec3 {
    let mut v = velocity.multiply(
        f64::from(slow_down),
        f64::from(0.8_f32),
        f64::from(slow_down),
    );
    if gravity != 0.0 && !flags.contains(EntityFlags::SPRINTING) {
        v.y = if falling && (v.y - 0.005).abs() >= 0.003 && (v.y - gravity / 16.0).abs() < 0.003 {
            -0.003
        } else {
            v.y - gravity / 16.0
        };
    }
    v
}

/// `travelInWater`'s horizontal slow down of a player, taken before the move: 0.9 while
/// sprinting (a swimming player sprints) instead of the player's 0.8, pulled towards 0.546 by
/// the water movement efficiency (Depth Strider, halved off the ground), 0.96 with Dolphin's
/// Grace.
pub(super) fn player_water_slow_down(player: &PlayerData, flags: EntityFlags) -> f32 {
    let mut slow_down = if flags.contains(EntityFlags::SPRINTING) {
        0.9_f32
    } else {
        0.8
    };
    let mut walker = Game::player_data_attribute(
        player,
        names::attribute::WATER_MOVEMENT_EFFICIENCY,
        0.0,
        0.0,
        1.0,
    ) as f32;
    if !flags.contains(EntityFlags::ON_GROUND) {
        walker *= 0.5;
    }
    if walker > 0.0 {
        slow_down += (0.546_000_06 - slow_down) * walker;
    }
    if player
        .survival
        .effects
        .has(hybrid_item::effect::MobEffect::DOLPHINS_GRACE)
    {
        slow_down = 0.96;
    }
    slow_down
}

/// The world's blocks for [`crate::mob::physics`] (air where nothing is loaded).
pub(super) struct MoveBlocks<'a>(
    pub(super) &'a dyn BlockAccess,
    pub(super) Option<&'a crate::state::level::border::WorldBorder>,
);

impl crate::physics::Blocks for MoveBlocks<'_> {
    fn state(&self, pos: BlockPos) -> hybrid_data::block::BlockState {
        self.0
            .block_state(pos)
            .unwrap_or(hybrid_data::block::BlockState::AIR)
    }

    fn states_in(&self, min: BlockPos, max: BlockPos, out: &mut [hybrid_data::block::BlockState]) {
        let mut slots = out.iter_mut();
        self.0.block_states_in(min, max, &mut |state| {
            if let Some(slot) = slots.next() {
                *slot = state.unwrap_or(hybrid_data::block::BlockState::AIR);
            }
        });
    }

    fn border(&self) -> Option<&crate::state::level::border::WorldBorder> {
        self.1
    }

    fn moving_piston_boxes(
        &self,
        pos: BlockPos,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static hybrid_data::block::CollisionGrid> {
        self.0.moving_piston_boxes(pos, out)
    }
}

/// `Entity.move(MoverType.SELF, delta)` of a player the server moves: collisions with step up,
/// the ground flag, fall damage, the colliding axes stopped, the step game events and the
/// block speed factor.
fn simulate_move(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    delta: Vec3,
) {
    // A cobweb slows the move and stops the motion.
    let delta = match player.connection.movement.take_stuck() {
        Some(s) => {
            entity.set_velocity(Vec3::ZERO);
            delta.multiply(s.x, s.y, s.z)
        }
        None => delta,
    };
    let from = entity.as_ref().pos();
    let was_on_ground = entity.as_ref().flags().contains(EntityFlags::ON_GROUND);
    let blocks = MoveBlocks(env.blocks, env.border);
    let mut scratch = Vec::new();
    // `CollisionContext.of(player)`: scaffolding beside the player lets it through.
    let movement = crate::physics::collide_in_context(
        &blocks,
        entity.as_ref().aabb(),
        delta,
        0.6,
        was_on_ground,
        &mut scratch,
        false,
        snow_collision(player.survival.fall_distance),
        true,
    );
    let length = movement.length_sqr();
    if length > 1.0e-7 || delta.length_sqr() - length < 1.0e-7 {
        crate::survival::inside::record(
            &mut player.connection.movement.path,
            crate::survival::inside::Movement {
                from,
                to: from + movement,
                original: Some(delta),
            },
        );
        entity.set_pos(from + movement);
    }
    let x_collision = !java_equal(delta.x, movement.x);
    let z_collision = !java_equal(delta.z, movement.z);
    let horizontal = x_collision || z_collision;
    player.survival.horizontal_collision = horizontal;
    let moved_vertically = delta.y.abs() > 0.0;
    let mut vertical = false;
    let mut on_ground = was_on_ground;
    if moved_vertically {
        vertical = delta.y != movement.y;
        on_ground = vertical && delta.y < 0.0;
        entity.set_flags(EntityFlags::ON_GROUND, on_ground);
        // `verticalCollisionBelow`, which the movement packets read.
        player.connection.movement.floating.player_below = on_ground;
        let at = entity.as_ref().pos();
        check_supporting(entity, player, env, on_ground, at, Some(movement));
    }
    // `isLocalInstanceAuthoritative` is false for players on the server: their fall damage
    // comes with their movement packets only.
    let collided = Collided {
        x: x_collision,
        z: z_collision,
        vertical: moved_vertically && vertical,
        below: delta.y < 0.0,
    };
    let to = entity.as_ref().pos();
    restitute_after_collisions(entity, player, env, collided, (to, movement));
    if emits_movement(player, entity.as_ref().flags(), on_ground) {
        let mv = MoveRecord {
            from,
            to,
            was_on_ground,
            on_ground,
            moved_upwards: false,
            accepted: true,
            sprinting: false,
            y_rot: entity.as_ref().rot().y_rot,
            stuck: false,
            collision: None,
            known_movement: player.connection.movement.known_movement,
        };
        let support = player.survival.supporting;
        movement_emission(entity, player, env, mv, movement, support);
    }
    let factor = f64::from(block_speed_factor(env, player, entity.as_ref().flags(), to));
    let v = entity.as_ref().velocity();
    entity.set_velocity(v.multiply(factor, 1.0, factor));
}

/// `Player.getBlockSpeedFactor` of the player standing at `pos`, which the end of every
/// `Entity.move` of a player (its own travel and its client's move packets) multiplies its
/// horizontal motion by: 1 while flying or gliding, else the block at its feet (or, if that
/// one has none, the block below that affects its movement) lerped towards 1 by its
/// `movement_efficiency`.
pub(super) fn block_speed_factor(
    env: &Env<'_>,
    player: &PlayerData,
    flags: EntityFlags,
    pos: Vec3,
) -> f32 {
    if player.survival.flying || flags.contains(EntityFlags::FALL_FLYING) {
        return 1.0;
    }
    let state = env.blocks.block_state(block_pos(pos));
    let here = state.map_or(1.0, |s| s.block().info().speed_factor);
    let in_water = state.is_some_and(|s| {
        let name = s.block().name();
        name == names::block::WATER || name == names::block::BUBBLE_COLUMN
    });
    let factor = if here == 1.0 && !in_water {
        env.blocks
            .block_state(pos_below_affecting_movement(env, player, pos))
            .map_or(1.0, |s| s.block().info().speed_factor)
    } else {
        here
    };
    let efficiency =
        Game::player_data_attribute(player, names::attribute::MOVEMENT_EFFICIENCY, 0.0, 0.0, 1.0)
            as f32;
    factor + efficiency * (1.0 - factor)
}

/// The axes `Entity.move` of a player collided on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Collided {
    /// `xCollision` and `zCollision`.
    pub(super) x: bool,
    pub(super) z: bool,
    /// `movedVertically && verticalCollision`.
    pub(super) vertical: bool,
    /// The move went down (with `vertical`: `verticalCollisionBelow`).
    pub(super) below: bool,
}

/// `Entity.restituteMovementAfterCollisions` at the end of a player's `Entity.move` (the
/// server's own move or a client's move packet, `MoverType.PLAYER`), with `pos` where
/// `movement` took the player: the colliding axes stop, or bounce back by the player's
/// bounciness (none while sneaking); landing fast enough on a bed, slime block or shelf
/// mushroom bounces it up (not on `suppresses_bounce` blocks). Java's signed zeros stay.
pub(super) fn restitute_after_collisions(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    c: Collided,
    (pos, movement): (Vec3, Vec3),
) {
    if !(c.vertical || c.x || c.z) {
        return;
    }
    let crouching = entity.as_ref().flags().contains(EntityFlags::CROUCHING);
    let own = if crouching {
        0.0
    } else {
        Game::player_data_attribute(player, names::attribute::BOUNCINESS, 0.0, 0.0, 1.0)
    };
    let current = entity.as_ref().velocity();
    let mut v = current;
    if c.x {
        v.x = -current.x * own;
    }
    if c.z {
        v.z = -current.z * own;
    }
    let effect = on_pos(env, player, pos, 0.2);
    let effect_state = env.blocks.block_state(effect);
    let mut bounced = own > 0.0 && (c.x || c.z);
    if c.vertical {
        let gravity = player_gravity(entity, player);
        let restitution = if c.below {
            match effect_state {
                Some(state)
                    if -current.y > gravity
                        && !crouching
                        && !crate::block::block_tags().suppresses_bounce.contains(state) =>
                {
                    own.max(bounce_restitution(state))
                }
                _ => 0.0,
            }
        } else {
            own
        };
        v.y = if restitution > 0.0 {
            bounced = true;
            let portion = movement.y / current.y;
            let drag = 1.0 + portion * (f64::from(0.98_f32) - 1.0);
            (portion * gravity - current.y) * drag * restitution
        } else {
            // `(0.0 - y) * 1.0 * 0.0`: a resting `+0.0` stays `+0.0`.
            (0.0 - current.y) * 0.0
        };
    }
    if bounced {
        if effect_state.is_some_and(|s| s.block() == hybrid_data::block::ids::SHELF_MUSHROOM) {
            shelf_mushroom_bounce(env.seeds, env.out, pos);
        }
        player
            .survival
            .game_events
            .push((crate::game_events::events().bounce, pos, None));
    }
    entity.set_velocity(v);
}

/// `Block.getBounceRestitution` of the block a living entity lands on.
fn bounce_restitution(state: hybrid_data::block::BlockState) -> f64 {
    use hybrid_data::block::ids;
    let block = state.block();
    if block == ids::SLIME_BLOCK {
        1.0
    } else if block == ids::SHELF_MUSHROOM
        || (block.info().kind == hybrid_data::block::BlockKind::BedBlock)
    {
        f64::from(0.75_f32)
    } else {
        0.0
    }
}

/// `Math.abs(a - b) < 1.0E-5F` as `Mth.equal`.
pub(super) fn java_equal(a: f64, b: f64) -> bool {
    (b - a).abs() < f64::from(1.0e-5_f32)
}

/// `getAttributeValue(KNOCKBACK_RESISTANCE)` of a player: its equipment's and effects'
/// modifiers on the base.
pub(super) fn knockback_resistance(player: &PlayerData) -> f64 {
    Game::player_data_attribute(
        player,
        names::attribute::KNOCKBACK_RESISTANCE,
        0.0,
        0.0,
        1.0,
    )
}
