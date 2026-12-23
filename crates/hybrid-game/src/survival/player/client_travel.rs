//! The server's own `Player.travel` of a player its client moves (`ServerPlayer.doTick`):
//! the climbable limits, the collision move and the motion it leaves; the position stays the
//! client's.

use crate::actions::{ElytraActions, Game, MobActions, MobLiving, SpearActions};
use hybrid_data::names;

use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_config::GameMode;
use hybrid_world::entity::{EntityFlags, EntityId, EntityMut, EntityRef};

use super::{
    Env, MoveBlocks, MoveRecord, block_pos, emits_movement, movement_emission, player_gravity,
    reset_fall_distance,
};
use crate::state::PlayerData;
use crate::state::motion::SupportingBlock;

/// The vertical collision of the server's own move of a player (`Entity.move`).
#[derive(Clone, Copy, Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the collision flags of `Entity.move`"
)]
pub(super) struct VerticalCollision {
    /// `verticalCollision`: the move hit a block above or below.
    pub(super) any: bool,
    /// `verticalCollisionBelow`.
    pub(super) below: bool,
    /// The move had a vertical part (`movedVertically`): only then does it set `onGround`.
    pub(super) moved: bool,
    /// `xCollision` and `zCollision`: the move hit a block on that axis.
    pub(super) x: bool,
    pub(super) z: bool,
    /// The vertical part of the collided movement.
    dy: f64,
    /// The collided movement (`setPos` adds it unless it is tiny): the bounce looks at the
    /// block below where it took the player.
    movement: Vec3,
    /// The collided movement even where it is too tiny to move the player
    /// (`setOnGroundWithMovement` checks the supporting block with it).
    pub(super) collided: Vec3,
    /// The way `Entity.move` records for the move (`addMovementThisTick`): the block effects
    /// of the tick walk it too.
    pub(super) way: Option<crate::survival::inside::Movement>,
}

/// `handleOnClimbable` before the server's own move of a player its client moves
/// (`travelInAir`): on a climbable block the fall distance resets and the motion is limited to
/// 0.15 sideways and downwards, or stops falling while sneaking (not in scaffolding). Returns
/// whether the player is on a climbable block (`onClimbable`) and travels in the air.
pub(super) fn handle_on_climbable(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &Env<'_>,
) -> bool {
    let flags = entity.as_ref().flags();
    let fluids = player.survival.fluids;
    if player.game_mode == GameMode::Spectator || fluids.in_water() || fluids.in_lava() {
        return false;
    }
    let Some(state) = env.blocks.block_state(block_pos(entity.as_ref().pos())) else {
        return false;
    };
    if !env.facts.is_climbable(state.block()) {
        return false;
    }
    reset_fall_distance(player);
    let v = entity.as_ref().velocity();
    // The small motion cut-off of `aiStep` comes first.
    let (x, z) = if v.x * v.x + v.z * v.z < 9.0e-6 {
        (0.0, 0.0)
    } else {
        (v.x, v.z)
    };
    let y = if v.y.abs() < 0.003 { 0.0 } else { v.y };
    let max = f64::from(0.15_f32);
    let mut y = y.max(-max);
    if y < 0.0
        && state.block() != hybrid_data::block::ids::SCAFFOLDING
        && flags.contains(EntityFlags::CROUCHING)
    {
        y = 0.0;
    }
    entity.set_velocity(Vec3::new(x.clamp(-max, max), y, z.clamp(-max, max)));
    true
}

/// `ServerPlayer.getKnownMovement` of the player `id` riding a vehicle (the vehicle's known
/// movement unless the player steers it, e.g. a minecart a mob pushes), noted before its
/// `aiStep` reads it.
pub fn note_vehicle_movement(ents: &mut crate::state::Entities, id: EntityId) {
    let known = ents.vehicle_of(id).map(|_| Game::known_movement(ents, id));
    if let Some(p) = ents.player_mut(id) {
        p.connection.movement.vehicle_movement = known;
    }
}

/// The boxes of the entities (boats, shulkers, happy ghasts) the server's own move of the
/// player `id` ([`server_step`]) may collide with (`getEntityCollisions`), into `out`: those
/// around its motion and its step up. Costs a few bit tests in a world without such entities.
pub fn server_step_solids(ents: &crate::state::Entities, id: EntityId, out: &mut Vec<Aabb>) {
    out.clear();
    if let Some(e) = ents.store.get(id) {
        let v = e.velocity();
        let mut area = e
            .aabb()
            .expand_towards(v.x, v.y, v.z)
            .expand_towards(0.0, 0.6, 0.0);
        if e.flags().contains(EntityFlags::SPRINTING) {
            // A dive can start this tick, before the swimming flag was set.
            area = area.expand_towards(0.0, -0.085, 0.0);
        }
        if e.flags().contains(EntityFlags::FALL_FLYING)
            && let Some(player) = ents.player(id)
        {
            let glide = client_motion(&e, player, false, None, super::travel::cut_off(v)).delta;
            area = area.expand_towards(glide.x - v.x, glide.y - v.y, glide.z - v.z);
        }
        crate::block::piston::solid_entity_boxes(ents, id, area, out);
    }
}

/// The `Entity.move(MoverType.SELF, deltaMovement)` of `Player.travel` for a player its client
/// moves: how far the motion takes it past the blocks and the `solid` entity boxes in the way
/// (backed off from edges with the fall distance [`edge_fall`]), and its vertical collision.
#[allow(
    clippy::float_cmp,
    reason = "`Entity.move` compares the asked and the collided motion exactly"
)]
pub(super) fn server_step(
    entity: &EntityMut<'_>,
    env: &Env<'_>,
    solid: &[Aabb],
    asked: Vec3,
    edge_fall: Option<f64>,
    fast_fall: bool,
) -> (Vec3, VerticalCollision) {
    let e = entity.as_ref();
    let (aabb, on_ground) = (e.aabb(), e.flags().contains(EntityFlags::ON_GROUND));
    let row = usize::try_from(e.kind_row()).unwrap_or(usize::MAX);
    let step = (aabb, asked, on_ground, edge_fall, fast_fall);
    let (delta, movement) = env
        .ahead
        .get(row)
        .and_then(|a| a.step(env.blocks, step, solid))
        .unwrap_or_else(|| server_collide(env.blocks, env.border, step, solid));
    let any = delta.y != movement.y;
    // `Mth.equal`.
    let differs = |a: f64, b: f64| (b - a).abs() >= 1.0e-5;
    let vertical = VerticalCollision {
        any,
        below: any && delta.y < 0.0,
        moved: delta.y != 0.0,
        x: differs(delta.x, movement.x),
        z: differs(delta.z, movement.z),
        dy: movement.y,
        movement,
        collided: movement,
        way: None,
    };
    let way = step_way(e.pos(), delta, movement);
    let step = way.map_or(Vec3::ZERO, |_| movement);
    (
        step,
        VerticalCollision {
            movement: step,
            way,
            ..vertical
        },
    )
}

/// The way `Entity.move` records (`addMovementThisTick`) when the motion `delta` collided to
/// `movement` takes the player from `pos`: none when the collided movement is tiny and the
/// collision took most of the motion (the player stays where it is then).
pub(super) fn step_way(
    pos: Vec3,
    delta: Vec3,
    movement: Vec3,
) -> Option<crate::survival::inside::Movement> {
    let length = movement.length_sqr();
    (length > 1.0e-7 || delta.length_sqr() - length < 1.0e-7).then_some(
        crate::survival::inside::Movement {
            from: pos,
            to: pos + movement,
            original: Some(delta),
        },
    )
}

#[derive(Clone, Copy)]
pub(super) struct ClientMotion {
    pub(super) delta: Vec3,
    pub(super) velocity: Vec3,
    pub(super) gliding: bool,
    /// The horizontal speed before the glide's motion update (`travelFallFlying`'s
    /// `lastSpeed`).
    last_speed: f64,
}

/// `travelFallFlying` updates the motion before `Entity.move`, so a landing stops the
/// descent even when the next packet places the player beyond the edge of the block.
pub(super) fn client_motion(
    entity: &EntityRef<'_>,
    player: &PlayerData,
    climbing: bool,
    stuck: Option<Vec3>,
    mut velocity: Vec3,
) -> ClientMotion {
    let flags = entity.flags();
    let fluids = player.survival.fluids;
    let last_speed = (velocity.x * velocity.x + velocity.z * velocity.z).sqrt();
    let gliding = flags.contains(EntityFlags::FALL_FLYING)
        && !player.survival.flying
        && !climbing
        && !fluids.in_water()
        && !fluids.in_lava();
    if gliding {
        let rot = entity.rot();
        let gravity = super::travel::gravity_for_motion(flags, player, velocity.y);
        velocity = Game::fall_flying_movement(velocity, rot.x_rot, rot.y_rot, gravity);
    }
    ClientMotion {
        delta: stuck.map_or(velocity, |s| velocity.multiply(s.x, s.y, s.z)),
        velocity: if stuck.is_some() {
            Vec3::ZERO
        } else {
            velocity
        },
        gliding,
        last_speed,
    }
}

/// The fall distance of a player whose own moves back off from edges
/// (`isStayingOnGroundSurface`: sneaking, and not flying); `None`: they do not.
pub(super) fn edge_fall(flags: EntityFlags, player: &PlayerData) -> Option<f64> {
    (flags.contains(EntityFlags::CROUCHING) && !player.survival.flying)
        .then_some(player.survival.fall_distance)
}

/// The question of the server's step: the box, the motion, `onGround` and the fall distance
/// of a player that backs off from edges ([`edge_fall`]).
pub(super) type StepQuestion = (Aabb, Vec3, bool, Option<f64>, bool);

/// The motion of the server's step of the box past the edges it backs off from
/// (`maybeBackOffFromEdge`) and how far that takes it past the blocks and the `solid` entity
/// boxes (the collision of [`server_step`]); only reads the blocks.
pub(super) fn server_collide(
    blocks: &dyn super::BlockAccess,
    border: Option<&crate::state::level::border::WorldBorder>,
    (aabb, delta, on_ground, edge_fall, fast_fall): StepQuestion,
    solid: &[Aabb],
) -> (Vec3, Vec3) {
    let blocks = MoveBlocks(blocks, border);
    let delta = edge_fall.map_or(delta, |fall_distance| {
        let edge = crate::edge::Edge {
            on_ground,
            fall_distance,
            max_step: 0.6,
        };
        crate::edge::back_off(&blocks, solid, aabb, delta, edge)
    });
    let movement = crate::physics::collide_with_entities(
        &blocks,
        aabb,
        delta,
        0.6,
        on_ground,
        &mut Vec::new(),
        false,
        if fast_fall {
            crate::physics::SnowCollision::Falling
        } else {
            crate::physics::SnowCollision::None
        },
        true,
        solid,
    );
    (delta, movement)
}

/// `LivingEntity.aiStep` → `Player.travel` without input for a player its client moves
/// (`canSimulateMovement` is true for players on the server too): only the motion, as the next
/// movement packet replaces the position. Knockback and other impulses decay with friction and
/// gravity like in Vanilla, so the motion sent with a later hurt (`syncVelocity`, e.g. fall
/// damage) and the next knockback start from it instead of from a stale impulse.
#[allow(
    clippy::many_single_char_names,
    reason = "x, y and z of the motion like in Vanilla's travel"
)]
pub(super) fn travel_motion(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    vertical: VerticalCollision,
    motion: ClientMotion,
    support_before: SupportingBlock,
) {
    let v = motion.velocity;
    // `Entity.restituteMovementAfterCollisions`: a collision on a horizontal axis turns the
    // motion along it around by the player's bounciness (none while sneaking).
    let crouching = entity.as_ref().flags().contains(EntityFlags::CROUCHING);
    let restitution = if !(vertical.x || vertical.z || vertical.any) || crouching {
        0.0
    } else {
        Game::player_data_attribute(player, names::attribute::BOUNCINESS, 0.0, 0.0, 1.0)
    };
    let v = Vec3::new(
        if vertical.x { -v.x * restitution } else { v.x },
        v.y,
        if vertical.z { -v.z * restitution } else { v.z },
    );
    // A dying player travels on as well (`aiStep` only drops its input): its knockback decays
    // with friction and gravity, and `pushEntities` pushes from where that takes it.
    let flags = entity.as_ref().flags();
    let flying = player.survival.flying;
    let gravity = player_gravity(entity, player);
    let fluids = player.survival.fluids;
    let on_ground = flags.contains(EntityFlags::ON_GROUND);
    // A move into a block above or below stops the vertical motion, or bounces it
    // (`restituteMovementAfterCollisions`); the ground the client reports does not: over the
    // hole of a block it just broke, the server's motion keeps falling.
    let effect = if vertical.any || restitution > 0.0 {
        effect_pos(entity, player, env, vertical)
    } else {
        (entity.as_ref().pos(), BlockPos::new(0, 0, 0))
    };
    let (fall, bounced_up) = if vertical.any {
        vertical_restitution(
            env,
            vertical,
            v.y,
            (restitution, crouching),
            (gravity, effect.1),
        )
    } else {
        (v.y, false)
    };
    if bounced_up || restitution > 0.0 && (vertical.x || vertical.z) {
        bounced(player, env, effect);
    }
    step_emission(entity, player, env, vertical, Vec3::new(v.x, fall, v.z));
    if motion.gliding {
        // The glide keeps the motion the collisions left, then hurts against a wall.
        entity.set_velocity(Vec3::new(v.x, fall, v.z));
        super::travel::fall_flying_collisions(entity, player, env, motion.last_speed);
        return;
    }
    // The end of `Entity.move`: the block speed factor where the step took the player (honey
    // or soul sand below slows its knockback and pushes; `noPhysics`: none).
    let factor = if player.game_mode == GameMode::Spectator {
        1.0
    } else {
        f64::from(super::travel::block_speed_factor(
            env,
            player,
            flags,
            entity.as_ref().pos() + vertical.movement,
        ))
    };
    let v = Vec3::new(v.x * factor, v.y, v.z * factor);
    let m = if fluids.in_water() {
        let slow_down = super::travel::player_water_slow_down(player, flags);
        super::travel::water_motion(
            Vec3::new(v.x, fall, v.z),
            slow_down,
            gravity,
            v.y <= 0.0,
            flags,
        )
    } else if fluids.in_lava() {
        Game::lava_motion(
            Vec3::new(v.x, fall, v.z),
            gravity,
            v.y <= 0.0,
            fluids.lava_height <= 0.4,
            flags.contains(EntityFlags::SPRINTING),
        )
    } else {
        let pos = entity.as_ref().pos();
        // `getBlockPosBelowThatAffectsMyMovement` before the move.
        let blocks = MoveBlocks(env.blocks, env.border);
        let below = env
            .blocks
            .block_state(support_before.on_pos(&blocks, pos, 0.500_001));
        let block_friction = match below {
            Some(state) if on_ground => state.block().info().friction,
            _ => 1.0,
        };
        let friction = f64::from(block_friction * 0.91);
        // `handleRelativeFrictionAndCalculateMovement`: against a wall the player climbs when
        // the block the move took it into is climbable (`onClimbable` after `move`).
        let climbs = (vertical.x || vertical.z)
            && player.game_mode != GameMode::Spectator
            && env
                .blocks
                .block_state(block_pos(pos + vertical.movement))
                .is_some_and(|s| env.facts.is_climbable(s.block()));
        let fall = if climbs { 0.2 } else { fall };
        let y = if let Some(a) = player
            .survival
            .effects
            .amplifier(hybrid_item::effect::MobEffect::LEVITATION)
        {
            fall + (0.05 * f64::from(a + 1) - fall) * 0.2
        } else {
            // `travelInAir`: the server always applies gravity, also below the world.
            fall - gravity
        };
        Vec3::new(v.x * friction, y * f64::from(0.98_f32), v.z * friction)
    };
    // `Player.travel` while flying keeps 60 % of the vertical motion instead.
    let y = if flying { v.y * 0.6 } else { m.y };
    entity.set_velocity(Vec3::new(m.x, y, m.z));
}

/// `Entity.move` → `applyMovementEmissionAndPlaySound` of the server's own move of a player its
/// client moves, with `velocity` the motion after the collision (the swim sound's volume): the
/// collided movement counts towards the next step or swim sound like a client move does, so a
/// player pushed by a current or knocked back gets its swim sounds (and their random pitch) and
/// step game events where Vanilla does.
fn step_emission(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    vertical: VerticalCollision,
    velocity: Vec3,
) {
    entity.set_velocity(velocity);
    let flags = entity.as_ref().flags();
    let was_on_ground = flags.contains(EntityFlags::ON_GROUND);
    let on_ground = if vertical.moved {
        vertical.below
    } else {
        was_on_ground
    };
    if !emits_movement(player, flags, on_ground) {
        return;
    }
    let from = entity.as_ref().pos();
    let mv = MoveRecord {
        from,
        to: from + vertical.movement,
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
    movement_emission(entity, player, env, mv, vertical.collided, support);
}

/// The vertical motion `restituteMovementAfterCollisions` leaves after the server's own move
/// of the player hit a block above or below, and whether it bounced: landing fast enough on a
/// bed, slime block or shelf mushroom bounces it up (not while sneaking, nor on
/// `suppresses_bounce` blocks), the player's own bounciness bounces it off any block; otherwise
/// it stops.
fn vertical_restitution(
    env: &Env<'_>,
    vertical: VerticalCollision,
    y: f64,
    (own, crouching): (f64, bool),
    (gravity, effect): (f64, BlockPos),
) -> (f64, bool) {
    let restitution = if vertical.below {
        match env.blocks.block_state(effect) {
            Some(state)
                if -y > gravity
                    && !crouching
                    && !crate::block::block_tags().suppresses_bounce.contains(state) =>
            {
                own.max(f64::from(crate::survival::blocks::bounce_restitution(
                    state.block(),
                )))
            }
            _ => 0.0,
        }
    } else {
        own
    };
    if restitution <= 0.0 {
        return (0.0, false);
    }
    let portion = vertical.dy / y;
    let drag = 1.0 + portion * (f64::from(0.98_f32) - 1.0);
    ((portion * gravity - y) * drag * restitution, true)
}

/// Where the server's own move took the player, and `getOnPosLegacy` there (from the
/// supporting block the move checked).
fn effect_pos(
    entity: &EntityMut<'_>,
    player: &PlayerData,
    env: &Env<'_>,
    vertical: VerticalCollision,
) -> (Vec3, BlockPos) {
    let to = entity.as_ref().pos() + vertical.movement;
    let blocks = MoveBlocks(env.blocks, env.border);
    (to, player.survival.supporting.on_pos(&blocks, to, 0.2))
}

/// `bounceOn` of the block below (the shelf mushroom's sound) and the `bounce` game event.
fn bounced(player: &mut PlayerData, env: &mut Env<'_>, (to, effect): (Vec3, BlockPos)) {
    if env
        .blocks
        .block_state(effect)
        .is_some_and(|s| s.block() == hybrid_data::block::ids::SHELF_MUSHROOM)
    {
        super::shelf_mushroom_bounce(env.seeds, env.out, to);
    }
    player
        .survival
        .game_events
        .push((crate::game_events::events().bounce, to, None));
}
