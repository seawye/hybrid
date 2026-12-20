//! Falling blocks (`FallingBlock`, `ConcretePowderBlock`, `AnvilBlock`, `BrushableBlock`) and
//! the `falling_block` entity (`FallingBlockEntity`).
//!
//! A falling block schedules a tick when it is placed or a neighbour changes; the tick turns it
//! into a `falling_block` entity if the block below is free. The entity falls with gravity
//! 0.04 and drag 0.98 and becomes a block again where it lands, or drops as an item where it
//! cannot.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{BlockNbt, Game, ItemEntityActions, MobCombat, PortalActions};

use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::{self as shared, Class, class_of};
use hybrid_block::{PosExt, StateExt};
use hybrid_data::block::property::{
    BOTTOM, DISTANCE, FACING, LAYERS, THICKNESS, VERTICAL_DIRECTION, WATERLOGGED,
};
use hybrid_data::block::values::DripstoneThickness;
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_data::entity::ids as entity_ids;
use hybrid_world::entity::{EntityFlags, EntityId, NewEntity};

use super::{can_be_replaced, drops, fluid, is_fire};
use crate::level_view::LevelView;
use crate::state::Level;
use crate::state::entities::FallingBlockData;

/// `LevelEvent.SOUND_ANVIL_LAND`.
const ANVIL_LAND: i32 = 1031;
/// `LevelEvent.SOUND_ANVIL_BROKEN`.
const ANVIL_BROKEN: i32 = 1029;

/// `getDelayAfterPlace()`.
fn delay_after_place(state: BlockState) -> i32 {
    if state.is(ids::DRAGON_EGG) { 5 } else { 2 }
}

/// `FallingBlock.onPlace`.
pub fn on_place(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    _old: BlockState,
    _moved: bool,
) {
    level.schedule_block_tick(pos, state.block(), delay_after_place(state));
}

/// `FallingBlock.tick`: falls if the block below is free.
pub fn tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    if is_free(level.game_data(), level.block(pos.below())) && pos.y >= level.min_y() {
        fall(level, pos, state, true);
    }
}

/// `BrushableBlock.onPlace`.
pub fn brushable_on_place(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    _old: BlockState,
    _moved: bool,
) {
    level.schedule_block_tick(pos, state.block(), 2);
}

/// `BrushableBlock.tick`: falls and breaks where it lands (`disableDrop`: the entity is
/// removed instead of placing the block; it still drops its item when it times out).
pub fn brushable_tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    super::brushable::check_reset(level, pos);
    if is_free(level.game_data(), level.block(pos.below())) && pos.y >= level.min_y() {
        let id = fall(level, pos, state, true);
        if let Some(d) = level.entities.falling_block_mut(id) {
            d.cancel_drop = true;
        }
    }
}

/// `ScaffoldingBlock.onPlace`: the distance is checked on the next tick.
pub fn scaffolding_on_place(
    level: &mut Level,
    _state: BlockState,
    pos: BlockPos,
    _old: BlockState,
    _moved: bool,
) {
    level.schedule_block_tick(pos, ids::SCAFFOLDING, 1);
}

/// `ScaffoldingBlock.tick`: takes its distance to support; without support it falls (if it
/// had none before) or breaks.
pub fn scaffolding_tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    let distance = hybrid_block::scaffolding_distance(level, pos);
    let bottom = distance > 0 && !level.block(pos.below()).is(ids::SCAFFOLDING);
    let new = state.set(DISTANCE, distance).set(BOTTOM, bottom);
    if distance == 7 {
        if state.get(DISTANCE) == Some(7) {
            fall(level, pos, new, true);
        } else {
            level.destroy_block(pos, true, None);
        }
    } else if state != new {
        level.set_block_and_update(pos, new);
    }
}

/// `FallingBlock.isFree(state)`.
pub fn is_free(data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
    state.is_air()
        || is_fire(data, state)
        || state.has(hybrid_data::block::flags::LIQUID)
        || can_be_replaced(state)
}

/// `FallingBlockEntity.fall(level, pos, state)`: the block becomes its fluid and an entity
/// takes its place.
pub fn fall(level: &mut Level, pos: BlockPos, state: BlockState, drop_item: bool) -> EntityId {
    let falling = state.with(WATERLOGGED, false).unwrap_or(state);
    let below = state.fluid_state().block_state();
    let spawn_pos = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    // The entity takes its own random (not drawn from at creation) with its UUID.
    let (uuid, seed) = level.new_uuid_and_seed();
    let network_id = level.network_ids().next();
    let new = NewEntity::new(entity_ids::FALLING_BLOCK, network_id, uuid, spawn_pos);
    let mut data = FallingBlockData::new(falling, drop_item, pos, seed);
    if is_anvil(level.game_data(), falling.block()) {
        // `AnvilBlock.falling`: `setHurtsEntities(2.0F, 40)`.
        data.hurt_entities = true;
        data.fall_hurt_amount = 2.0;
    }
    let id = level.entities.spawn_falling_block(new, data);
    // Bukkit's `EntityChangeBlockEvent` of the block becoming its fluid: cancelled, the block
    // stays and the entity is not added.
    if !crate::hook_events::change_block_in(level, id, pos, below) {
        level.entities.despawn_unspawned(id);
        return id;
    }
    level.set_block_and_update(pos, below);
    level.spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, 0);
    id
}

/// `state.is(BlockTags.ANVIL)`.
pub fn is_anvil(data: Option<&hybrid_gamedata::GameData>, block: BlockId) -> bool {
    crate::block::place::tags::ANVIL.contains(data, block)
}

/// `FallingBlockEntity.setHurtsEntities(damagePerDistance, max)`.
pub fn set_hurts_entities(level: &mut Level, id: EntityId, per_distance: f32, max: i32) {
    if let Some(d) = level.entities.falling_block_mut(id) {
        d.hurt_entities = true;
        d.fall_hurt_amount = per_distance;
        d.fall_hurt_max = max;
    }
}

pub use crate::state::block::falling::{FallingDamage, FallingHurt};

fn aabb_center_bottom(aabb: &Aabb) -> Vec3 {
    Vec3::new(
        f64::midpoint(aabb.min_x, aabb.max_x),
        aabb.min_y,
        f64::midpoint(aabb.min_z, aabb.max_z),
    )
}

/// Applies the damage of landing falling blocks (`entity.hurt(source, damage)` with
/// `damageSources().anvil(this)` and the like).
pub fn apply_falling_hurts(
    level: &Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut crate::state::context::MobContext,
    hurts: Vec<FallingHurt>,
) {
    for hurt in hurts {
        let kind = match hurt.kind {
            FallingDamage::Block => env.types.falling_block,
            FallingDamage::Anvil => env.types.falling_anvil,
            FallingDamage::Stalactite => env.types.falling_stalactite,
        };
        let mut source = crate::state::damage::DamageSource::of(kind);
        source.cause = Some(hurt.source);
        source.direct = Some(hurt.source);
        source.position = Some(hurt.pos);
        Game::combat_hurt(level, ents, env, cx, hurt.target, source, hurt.amount);
    }
}

/// `Block.fallOn` of the block a falling block lands on: the fall distance its
/// `causeFallDamage` sees, `None` for blocks that never call it (powder snow).
fn falling_block_fall_on(level: &mut Level, on: BlockState, distance: f64) -> Option<f64> {
    use crate::contact_blocks::Landing;
    use crate::contact_blocks::bounce_restitution;
    let landing = match on.block() {
        b if b == ids::HAY_BLOCK || b == ids::SLIME_BLOCK || b == ids::HONEY_BLOCK => {
            Landing::Fall(1.0)
        }
        b if b == ids::FARMLAND => Landing::Farmland,
        b if b == ids::POWDER_SNOW => Landing::PowderSnow,
        b if (b == ids::POINTED_DRIPSTONE || b == ids::ICICLE)
            && on.get(VERTICAL_DIRECTION) == Some(Direction::Up)
            && on.get(THICKNESS) == Some(DripstoneThickness::Tip) =>
        {
            Landing::Stalagmite
        }
        b if bounce_restitution(b) > 0.0 => Landing::Bed,
        _ => Landing::Fall(1.0),
    };
    match landing {
        Landing::PowderSnow => None,
        Landing::Stalagmite => Some(distance + 2.5),
        Landing::Bed => Some(distance * f64::from(1.0_f32 - 0.5)),
        Landing::Farmland => {
            // `level.getRandom().nextFloat() < fallDistance - 0.5` runs for every entity.
            let _ = hybrid_base::random::RandomSource::next_float(level.random());
            Some(distance)
        }
        _ => Some(distance),
    }
}

/// `FallingBlockEntity.causeFallDamage`: anvils and stalactite tips hurt the living entities
/// in their box; an anvil may chip (or break: `cancelDrop`).
fn falling_block_fall_damage(level: &mut Level, id: EntityId, distance: f64) {
    let Some(data) = level.entities.falling_block(id).cloned() else {
        return;
    };
    if !data.hurt_entities {
        return;
    }
    let n = (distance - 1.0).ceil() as i32;
    if n < 0 {
        return;
    }
    let block = data.state.block();
    let kind = if is_anvil(level.game_data(), block) {
        FallingDamage::Anvil
    } else if class_of(data.state) == Class::Speleothem {
        // `SpeleothemBlock.getFallDamageSource`.
        FallingDamage::Stalactite
    } else {
        FallingDamage::Block
    };
    let damage = ((n as f32 * data.fall_hurt_amount).floor() as i32).min(data.fall_hurt_max) as f32;
    let Some(aabb) = level.entities.store.get(id).map(|e| e.aabb()) else {
        return;
    };
    let mut targets = Vec::new();
    let ents = &level.entities;
    ents.store.for_each_in(&aabb, false, |e| {
        if e == id {
            return;
        }
        // `NO_CREATIVE_OR_SPECTATOR` and `LIVING_ENTITY_STILL_ALIVE`.
        let alive = if let Some(p) = ents.player(e) {
            !matches!(
                p.game_mode,
                hybrid_config::GameMode::Creative | hybrid_config::GameMode::Spectator
            ) && p.survival.health > 0.0
        } else {
            ents.mob(e).is_some_and(crate::state::MobData::is_alive)
        };
        if alive {
            targets.push(e);
        }
    });
    for target in targets {
        level.output().falling_hurts.push(FallingHurt {
            target,
            source: id,
            pos: aabb_center_bottom(&aabb),
            kind,
            amount: damage,
        });
    }
    if is_anvil(level.game_data(), block) && damage > 0.0 {
        // The entity's own random: its first draw.
        let mut random = hybrid_base::random::LegacyRandom::new(data.seed);
        let chance = 0.05 + n as f32 * 0.05;
        if hybrid_base::random::RandomSource::next_float(&mut random) < chance
            && let Some(d) = level.entities.falling_block_mut(id)
        {
            // `AnvilBlock.damage`.
            let next = if block == ids::ANVIL {
                Some(ids::CHIPPED_ANVIL)
            } else if block == ids::CHIPPED_ANVIL {
                Some(ids::DAMAGED_ANVIL)
            } else {
                None
            };
            match next {
                Some(next) => {
                    let facing = d.state.get(FACING).unwrap_or(Direction::North);
                    d.state = next
                        .default_state()
                        .with(FACING, facing)
                        .unwrap_or_else(|| next.default_state());
                }
                None => d.cancel_drop = true,
            }
        }
    }
}

/// `FallingBlockEntity.tick` outside the End, with the portal requests left in `cx`.
pub fn tick_entity(level: &mut Level, id: EntityId) {
    let mut cx = crate::state::context::MobContext::default();
    if let Some(resume) = tick_until_hurt(level, id, false, &mut cx) {
        resume_tick(level, id, resume, false, &mut cx);
    }
}

/// Where [`tick_until_hurt`] stopped: the rest of the tick after the entities it hurt took
/// their damage.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Resume {
    /// The velocity after the move and the effects of the blocks.
    velocity: Vec3,
    moved: Vec3,
    new_pos: Vec3,
    time: i32,
    horizontal: bool,
    vertical: bool,
    on_ground: bool,
}

/// `FallingBlockEntity.tick` up to the landing damage: returns `Some` when the falling block
/// hurt entities ([`crate::level::LevelOutput::falling_hurts`]); the caller applies the damage
/// (deaths drop their loot before the block lands) and finishes with [`resume_tick`].
/// `in_end`: the level is the End; `cx` takes the portal's gateway and travel requests.
pub fn tick_until_hurt(
    level: &mut Level,
    id: EntityId,
    in_end: bool,
    cx: &mut crate::state::context::MobContext,
) -> Option<Resume> {
    let resume = tick_move(level, id)?;
    if level.output().falling_hurts.is_empty() {
        resume_tick(level, id, resume, in_end, cx);
        return None;
    }
    Some(resume)
}

fn tick_move(level: &mut Level, id: EntityId) -> Option<Resume> {
    let data = level.entities.falling_block(id).cloned()?;
    if data.state.is_air() {
        level.entities.despawn(id);
        return None;
    }
    let time = data.time + 1;
    if let Some(d) = level.entities.falling_block_mut(id) {
        d.time = time;
    }
    let entity = level.entities.store.get(id)?;
    let (pos, aabb) = (entity.pos(), entity.aabb());
    // `applyGravity` (none with `NoGravity`) and `move(SELF, deltaMovement)`.
    // Added as a vector: a -0.0 of x or z becomes 0.0 like in Java.
    let mut velocity = if entity.flags().contains(EntityFlags::NO_GRAVITY) {
        entity.velocity()
    } else {
        entity.velocity() + Vec3::new(0.0, -0.04, 0.0)
    };
    let mut delta = velocity;
    if data.stuck.length_sqr() > 1.0e-7 {
        // `stuckSpeedMultiplier`: the slowed move, then the block stands still.
        delta = velocity.multiply(data.stuck.x, data.stuck.y, data.stuck.z);
        velocity = Vec3::ZERO;
        if let Some(d) = level.entities.falling_block_mut(id) {
            d.stuck = Vec3::ZERO;
        }
    }
    // `PowderSnowBlock.getCollisionShape`: a falling block lands on powder snow, on the lower
    // falling shape after a fall of more than 2.5 blocks.
    let snow = if data.fall_distance > 2.5 {
        crate::physics::SnowCollision::Falling
    } else {
        crate::physics::SnowCollision::Solid
    };
    let solid = solid_boxes(level, id, aabb, delta);
    let moved = collide_with_snow(&level.view(), aabb, delta, snow, &solid);
    let vertical = moved.y != delta.y;
    let on_ground = vertical && delta.y < 0.0;
    let new_pos = Vec3::new(pos.x + moved.x, pos.y + moved.y, pos.z + moved.z);
    if let Some(mut entity) = level.entities.store.get_mut(id) {
        entity.set_pos(new_pos);
        entity.set_flags(EntityFlags::ON_GROUND, on_ground);
    }
    // `getOnPosLegacy` and its state before `stepOn`.
    let on_pos = BlockPos::containing(new_pos.x, new_pos.y - f64::from(0.2_f32), new_pos.z);
    let on_state = level.block(on_pos);
    // `Mth.equal`: within the float 1.0E-5F.
    let equal = |a: f64, b: f64| (b - a).abs() < f64::from(1.0e-5_f32);
    let (x_collision, z_collision) = (!equal(delta.x, moved.x), !equal(delta.z, moved.z));
    let horizontal = x_collision || z_collision;
    // `restituteMovementAfterCollisions` without bounciness: `-v * 0.0` keeps the sign bit.
    if x_collision {
        velocity.x = -velocity.x * 0.0;
    }
    if z_collision {
        velocity.z = -velocity.z * 0.0;
    }
    if vertical {
        // Without bounce: `(0.0 - y) * 1.0 * 0.0` keeps the opposite sign bit.
        velocity.y = (0.0 - velocity.y) * 0.0;
    }
    // `Entity.move`: the block speed factor (soul sand, honey).
    let factor = f64::from(Game::block_speed_factor(
        &level.view(),
        new_pos,
        None,
        0.500_001,
    ));
    velocity = Vec3::new(velocity.x * factor, velocity.y, velocity.z * factor);
    // `applyEffectsFromBlocks`: `stepOn` of the block below (redstone ore lights up), then
    // `entityInside` of the plates, tripwire and kin on the way.
    if on_ground {
        let block = level.block(on_pos).block();
        if block == ids::SLIME_BLOCK {
            // `SlimeBlock.stepOn`.
            let dy = velocity.y.abs();
            if dy < 0.1 {
                let factor = 0.4 + dy * 0.2;
                velocity = Vec3::new(velocity.x * factor, velocity.y, velocity.z * factor);
            }
        } else if super::contact::has_step_on(block) {
            super::contact::step_on(level, on_pos, id);
        }
    }
    if let Some(dims) = level.entities.store.get(id).map(|e| e.dims()) {
        let way = [crate::contact_inside::Movement::plain(
            new_pos - moved,
            new_pos,
        )];
        velocity = inside_blocks(level, id, dims, &way, velocity);
        if !level.entities.store.contains(id) {
            return None;
        }
    }
    // 26.4 `updateFallDistanceAndCheckFallDamage` at the end of `applyEffectsFromBlocks`: the
    // height moved, in double, times the fluids' multiplier (falling blocks never update their
    // fluids: water once touched on the way ends every later fall), then the landing on the
    // block below as it was before `stepOn`.
    let dy = new_pos.y - pos.y;
    if let Some(d) = level.entities.falling_block_mut(id) {
        if dy < 0.0 {
            d.fall_distance -= dy;
        }
        if d.water_touched {
            d.fall_distance = 0.0;
        }
    }
    if on_ground {
        let distance = level
            .entities
            .falling_block(id)
            .map_or(0.0, |d| d.fall_distance);
        // Paper's `EntityLandEvent`: cancelled, the landing does nothing.
        if distance > 0.0
            && let Some(distance) =
                crate::gameplay_actions::entity_land(level, &level.entities, id, on_pos, distance)
        {
            if on_state.is(ids::HONEY_BLOCK) {
                super::contact::honey_fall_on(level, id, crate::output::SOUND_NEUTRAL);
            }
            if let Some(distance) = falling_block_fall_on(level, on_state, distance) {
                falling_block_fall_damage(level, id, distance);
            }
            level.game_event(
                crate::game_events::events().hit_ground,
                new_pos,
                crate::output::GameEventContext {
                    source: Some(id),
                    affected: Some(on_state),
                    owner: None,
                },
            );
        }
        if let Some(d) = level.entities.falling_block_mut(id) {
            d.fall_distance = 0.0;
        }
    }
    Some(Resume {
        velocity,
        moved,
        new_pos,
        time,
        horizontal,
        vertical,
        on_ground,
    })
}

/// The rest of `FallingBlockEntity.tick` after [`tick_until_hurt`]: the effects of the blocks
/// on the way, `handlePortal` and the landing.
pub fn resume_tick(
    level: &mut Level,
    id: EntityId,
    r: Resume,
    in_end: bool,
    cx: &mut crate::state::context::MobContext,
) {
    let Resume {
        velocity,
        moved,
        new_pos,
        time,
        horizontal,
        vertical,
        on_ground,
    } = r;
    // `handlePortal` right after `applyEffectsFromBlocks` (which entered the portals).
    let Some(duplicate) = handle_portal(level, id, velocity, in_end, cx) else {
        return;
    };
    // A gateway moved it: `xo` is the new position too.
    let now = level.entities.store.get(id).map_or(new_pos, |e| e.pos());
    let from = if now == new_pos { new_pos - moved } else { now };
    let landing = Landing {
        velocity,
        from,
        new_pos: now,
        on_ground,
        time,
        keep: duplicate,
    };
    let (removed, velocity) = land(level, id, landing);
    if duplicate {
        if let Some(crate::state::portal::TravelRequest::Portal { removed_here, .. }) =
            cx.travel.last_mut()
        {
            *removed_here = removed;
        }
        return;
    }
    if !removed && let Some(mut entity) = level.entities.store.get_mut(id) {
        // `scale(getAirDrag())`: the float 0.98F widened to double.
        let drag = f64::from(0.98_f32);
        entity.set_velocity(Vec3::new(
            velocity.x * drag,
            velocity.y * drag,
            velocity.z * drag,
        ));
        entity.set_flags(EntityFlags::PRECISE_POSITION, horizontal || vertical);
    }
}

/// `handlePortal` of a falling block after its move: `None` when it left this world;
/// `Some(true)` when it went out of or into the End and keeps its landing step here
/// (`forceTickAfterTeleportToDuplicate`, the gravity block duplication, when the exploit is
/// allowed).
fn handle_portal(
    level: &mut Level,
    id: EntityId,
    velocity: Vec3,
    in_end: bool,
    cx: &mut crate::state::context::MobContext,
) -> Option<bool> {
    let mut ents = std::mem::take(&mut level.entities);
    Game::enter_portals(level, &mut ents, id, &mut cx.gateways);
    let leaves = Game::tick_portal(level, &mut ents, id, in_end, &mut cx.travel);
    level.entities = ents;
    if !leaves {
        return Some(false);
    }
    // `restoreFrom`: the copy in the other world takes the data of now (the world saves it
    // after the tick; nothing below changes it).
    if let Some(mut entity) = level.entities.store.get_mut(id) {
        entity.set_velocity(velocity);
    }
    let end = in_end
        || matches!(
            cx.travel.last(),
            Some(crate::state::portal::TravelRequest::Portal {
                kind: crate::state::portal::PortalKind::End,
                ..
            })
        );
    (end && level.settings.exploits.gravity_block_duplication).then_some(true)
}

/// The state of a falling block at its landing step.
#[derive(Clone, Copy)]
struct Landing {
    velocity: Vec3,
    /// `xo, yo, zo`.
    from: Vec3,
    new_pos: Vec3,
    on_ground: bool,
    time: i32,
    /// The entity went to another world in `handlePortal`: it is not removed here (its world
    /// sends it), and the velocity it took along stays.
    keep: bool,
}

/// The landing step of `FallingBlockEntity.tick`: places the block, breaks or drops it, or
/// lets it fall on. Returns whether the entity was removed (with [`Landing::keep`]: would
/// have been) and its velocity.
fn land(level: &mut Level, id: EntityId, l: Landing) -> (bool, Vec3) {
    let Landing {
        mut velocity,
        from,
        new_pos,
        on_ground,
        time,
        keep,
    } = l;
    // Bukkit's removal cause of a landed falling block: `DESPAWN`.
    let remove = |level: &mut Level| {
        if !keep {
            level
                .entities
                .despawn_for(id, crate::gameplay_actions::remove_cause::DESPAWN);
        }
    };
    let Some(data) = level.entities.falling_block(id).cloned() else {
        return (true, velocity);
    };
    let mut block_pos = BlockPos::containing(new_pos.x, new_pos.y, new_pos.z);
    let block = data.state.block();
    let concrete = class_of(data.state) == Class::ConcretePowder;
    // `isStuckInWater`.
    let mut stuck_in_water = concrete && fluid::is_water(level.fluid(block_pos));
    if concrete && velocity.length_sqr() > 1.0 {
        // Fast concrete powder solidifies at the first water source it passed.
        if let Some((hit, _)) = crate::physics::clip_source_fluids(&level.view(), from, new_pos)
            && fluid::is_water(level.fluid(hit))
        {
            block_pos = hit;
            stuck_in_water = true;
        }
    }
    let mut removed = false;
    if !on_ground && !stuck_in_water {
        // Paper's `autoExpire`.
        let expires = level
            .entities
            .paper(id)
            .is_none_or(|p| p.more.falling_expire);
        if expires
            && (time > 100 && (block_pos.y <= level.min_y() || block_pos.y > level.max_y())
                || time > 600)
        {
            if data.drop_item && level.settings.entity_drops {
                drops::spawn_block_item(level, new_pos, block);
            }
            remove(level);
            removed = true;
        }
    } else {
        let current = level.block(block_pos);
        velocity = Vec3::new(velocity.x * 0.7, velocity.y * -0.5, velocity.z * 0.7);
        if current.is(ids::MOVING_PISTON) {
            // A block moved by a piston: the entity stays for another tick.
        } else if data.cancel_drop {
            remove(level);
            removed = true;
            on_broken_after_fall(level, data.state, block_pos, new_pos, id);
        } else {
            let may_replace = can_be_replaced_by_falling(current);
            let would_continue = is_free(level.game_data(), level.block(block_pos.below()))
                && (!concrete || !stuck_in_water);
            let would_survive = level.can_survive(data.state, block_pos) && !would_continue;
            if may_replace && would_survive {
                let mut state = data.state;
                if level.fluid(block_pos).is_source_of(fluid::WATER)
                    && let Some(waterlogged) = state.with(WATERLOGGED, true)
                {
                    state = waterlogged;
                }
                if !crate::hook_events::change_block_in(level, id, block_pos, state) {
                    // Bukkit's `EntityChangeBlockEvent` cancelled: the entity goes, no block,
                    // no drop.
                    remove(level);
                    removed = true;
                } else if level.set_block_and_update(block_pos, state) {
                    landed_packets(level, id, block_pos);
                    remove(level);
                    removed = true;
                    on_land(level, block_pos, state, current);
                    if let Some(extra) = &*data.block_data {
                        merge_block_data(level, block_pos, state, extra);
                    }
                } else if data.drop_item && level.settings.entity_drops {
                    // A block that could not be set stays an entity unless it drops.
                    remove(level);
                    removed = true;
                    on_broken_after_fall(level, data.state, block_pos, new_pos, id);
                    drops::spawn_block_item(level, new_pos, block);
                }
            } else {
                remove(level);
                removed = true;
                if data.drop_item && level.settings.entity_drops {
                    on_broken_after_fall(level, data.state, block_pos, new_pos, id);
                    drops::spawn_block_item(level, new_pos, block);
                }
            }
        }
    }
    (removed, velocity)
}

/// The landing's `blockData` merge: the keys of `TileEntityData` go over the landed block
/// entity's saved data, which it then loads (`loadWithComponents`, `setChanged`).
fn merge_block_data(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    extra: &hybrid_nbt::Compound,
) {
    if state.block().info().block_entity == u16::MAX {
        return;
    }
    let Some(mut merged) = level.block_entity_nbt(pos) else {
        return;
    };
    for (key, tag) in extra.iter() {
        merged.insert(key, tag.clone());
    }
    level.load_block_entity_nbt(pos, &merged);
}

/// `applyEffectsFromBlocks` of a falling block on `way`: cobwebs and powder snow slow its
/// next move (`makeStuckInBlock`, resetting the fall distance), bubble columns drag it, and
/// the blocks with an `entityInside` of their own (plates, tripwire, frogspawn) react, in the
/// order of the walk. Returns the velocity.
fn inside_blocks(
    level: &mut Level,
    id: EntityId,
    dims: hybrid_world::entity::Dimensions,
    way: &[crate::contact_inside::Movement],
    mut velocity: Vec3,
) -> Vec3 {
    enum Hit {
        Stuck(Vec3),
        Bubble(BlockPos),
        Honey(BlockPos),
        Hook(BlockPos),
    }
    let mut hits = Vec::new();
    let mut water = false;
    {
        let view = level.view();
        let facts = crate::contact_blocks::fluid_facts();
        let walker = crate::contact_inside::Walker {
            blocks: &view,
            facts: Some(facts),
            dims,
            fast_fall: false,
        };
        walker.walk(way, |cell| {
            // `visitedFluidDuringMovement`.
            if cell.in_fluid && facts.is_water(cell.state.fluid_state()) {
                water = true;
            }
            if !cell.in_block {
                return true;
            }
            let block = cell.state.block();
            if block == ids::BUBBLE_COLUMN {
                if cell.precise {
                    hits.push(Hit::Bubble(cell.pos));
                }
            } else if !cell.in_block {
            } else if let Some(m) = stuck_multiplier(block) {
                hits.push(Hit::Stuck(m));
            } else if block == ids::HONEY_BLOCK {
                hits.push(Hit::Honey(cell.pos));
            } else if level.has_entity_inside(cell.state) {
                hits.push(Hit::Hook(cell.pos));
            }
            true
        });
    }
    if water && let Some(d) = level.entities.falling_block_mut(id) {
        d.water_touched = true;
    }
    for hit in hits {
        if !level.entities.store.contains(id) {
            break;
        }
        match hit {
            Hit::Stuck(multiplier) => {
                if let Some(d) = level.entities.falling_block_mut(id) {
                    d.fall_distance = 0.0;
                    d.stuck = multiplier;
                }
            }
            Hit::Bubble(pos) => {
                let (v, reset) = crate::particles::bubble_column_drag(level, pos, velocity);
                velocity = v;
                if reset && let Some(d) = level.entities.falling_block_mut(id) {
                    d.fall_distance = 0.0;
                }
            }
            Hit::Honey(pos) => {
                // `HoneyBlock.entityInside`: the slide down its side (no slide effects).
                let Some(e) = level.entities.store.get(id) else {
                    break;
                };
                let ground = e
                    .flags()
                    .contains(hybrid_world::entity::EntityFlags::ON_GROUND);
                if super::contact::honey_slide(pos, e.pos(), ground, dims.width, &mut velocity)
                    && let Some(d) = level.entities.falling_block_mut(id)
                {
                    d.fall_distance = 0.0;
                }
            }
            Hit::Hook(pos) => level.entity_inside(pos, id),
        }
    }
    velocity
}

/// `FrogspawnBlock.entityInside`: a falling block destroys the frogspawn.
pub fn frogspawn_entity_inside(level: &mut Level, _: BlockState, pos: BlockPos, entity: EntityId) {
    if level.entities.falling_block(entity).is_some() {
        level.destroy_block(pos, false, None);
    }
}

/// `currentState.canBeReplaced(new DirectionalPlaceContext(..., ItemStack.EMPTY, ...))`.
fn can_be_replaced_by_falling(state: BlockState) -> bool {
    if state.is(ids::SNOW) {
        // `SnowLayerBlock.canBeReplaced`: without the snow item only a single layer.
        return state.get(LAYERS) == Some(1);
    }
    can_be_replaced(state)
}

/// `Fallable.onLand`.
fn on_land(level: &mut Level, pos: BlockPos, state: BlockState, replaced: BlockState) {
    match class_of(state) {
        Class::Anvil => level.level_event(None, ANVIL_LAND, pos, 0),
        Class::ConcretePowder => {
            // `shouldSolidify`.
            if (fluid::is_water(replaced.fluid_state()) || shared::touches_liquid(level, pos))
                && let Some(concrete) = shared::concrete_of(state)
            {
                super::hook_events::set_block_and_update(
                    level,
                    crate::hooks::EventKind::BlockForm,
                    pos,
                    concrete.default_state(),
                );
            }
        }
        _ => {}
    }
}

/// `Fallable.onBrokenAfterFall` of the block `state` that fell as `entity` (at `entity_pos`):
/// anvils and stalactites sound, suspicious sand and gravel break.
fn on_broken_after_fall(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    entity_pos: Vec3,
    entity: EntityId,
) {
    match class_of(state) {
        Class::Anvil => level.level_event(None, ANVIL_BROKEN, pos, 0),
        Class::Speleothem => {
            // `getStalactiteLandingSound`.
            let event = if state.is(ids::SULFUR_SPIKE) {
                1052
            } else if state.is(ids::ICICLE) {
                1055
            } else {
                1045
            };
            level.level_event(None, event, pos, 0);
        }
        Class::Brushable => {
            // The centre of the entity's box (0.98 high).
            let centre = Vec3::new(
                entity_pos.x,
                entity_pos.y + f64::from(0.98_f32) / 2.0,
                entity_pos.z,
            );
            let at = BlockPos::containing(centre.x, centre.y, centre.z);
            level.level_event(None, 2001, at, i32::from(state.0));
            level.game_event(
                crate::game_events::events().block_destroy,
                centre,
                crate::output::GameEventContext::of(Some(entity)),
            );
        }
        _ => {}
    }
}

/// The `makeStuckInBlock` multiplier of a non-living entity inside `block`: cobweb, powder
/// snow.
pub(crate) fn stuck_multiplier(block: BlockId) -> Option<Vec3> {
    if block == ids::COBWEB {
        Some(Vec3::new(0.25, f64::from(0.05_f32), 0.25))
    } else if block == ids::POWDER_SNOW {
        Some(Vec3::new(f64::from(0.9_f32), 1.5, f64::from(0.9_f32)))
    } else {
        None
    }
}

/// `Entity.collide` against block collision shapes and the world border without stepping up:
/// the movement left after the shapes in the way, Y first, then X and Z (larger first).
/// `solid` are the boxes of the entities it collides with ([`solid_boxes`]).
pub(crate) fn collide(level: &LevelView<'_>, aabb: Aabb, movement: Vec3, solid: &[Aabb]) -> Vec3 {
    collide_with_snow(
        level,
        aabb,
        movement,
        crate::physics::SnowCollision::None,
        solid,
    )
}

/// `getEntityCollisions(entity, box.expandTowards(movement))` of the entity `id` of `level`
/// (empty in a world without boats, shulkers or happy ghasts).
pub(crate) fn solid_boxes(level: &Level, id: EntityId, aabb: Aabb, movement: Vec3) -> Vec<Aabb> {
    let mut out = Vec::new();
    crate::block::piston::solid_entity_boxes(
        &level.entities,
        id,
        aabb.expand_towards(movement.x, movement.y, movement.z),
        &mut out,
    );
    out
}

/// [`collide`] with the entity's powder snow collision.
fn collide_with_snow(
    level: &LevelView<'_>,
    aabb: Aabb,
    movement: Vec3,
    snow: crate::physics::SnowCollision,
    solid: &[Aabb],
) -> Vec3 {
    thread_local! {
        static SCRATCH: std::cell::RefCell<Vec<crate::physics::Collider>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    SCRATCH.with_borrow_mut(|scratch| {
        crate::physics::collide_with_entities(
            level, aabb, movement, 0.0, false, scratch, false, snow, true, solid,
        )
    })
}

/// `FallingBlockEntity.tick` after placing the block: `block_update` and
/// `add_transient_block` of the new state to the players tracking the entity, so the client
/// shows the block before the entity disappears.
fn landed_packets(level: &mut Level, id: EntityId, pos: BlockPos) {
    use hybrid_protocol::packets::play::clientbound::{AddTransientBlock, BlockUpdate};
    let Some(at) = level.entities.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let state = i32::from(level.block(pos).0);
    let range = f64::from(tracking_range());
    let out = level.output();
    out.push_nearby((
        at,
        range,
        hybrid_protocol::SharedPacket::of(&BlockUpdate { pos, state }),
    ));
    out.push_nearby((
        at,
        range,
        hybrid_protocol::SharedPacket::of(&AddTransientBlock { pos, state }),
    ));
}

/// The tracking range of falling blocks in blocks (`clientTrackingRange(10)`).
fn tracking_range() -> u32 {
    entity_ids::FALLING_BLOCK
        .info()
        .tracking_range
        .saturating_mul(16)
}

/// `FallingBlockEntity.addAdditionalSaveData`: the keys of a falling block's own data.
pub fn save_data(d: &FallingBlockData, out: &mut hybrid_nbt::Compound) {
    use hybrid_nbt::Tag;
    out.insert("BlockState", Game::write_state_codec(d.state));
    out.insert("Time", d.time);
    out.insert("DropItem", d.drop_item);
    out.insert("HurtEntities", d.hurt_entities);
    out.insert("FallHurtAmount", Tag::Float(d.fall_hurt_amount));
    out.insert("FallHurtMax", Tag::Int(d.fall_hurt_max));
    if let Some(c) = &*d.block_data {
        out.insert("TileEntityData", Tag::Compound(c.as_ref().clone()));
    }
    out.insert("CancelDrop", d.cancel_drop);
    out.insert("fall_distance", Tag::Double(d.fall_distance));
}

/// `FallingBlockEntity.readAdditionalSaveData` into a falling block: what [`save_data`]
/// writes, with Vanilla's defaults for missing keys. The start, the random and the movement
/// state are not saved and stay.
pub fn load_data(
    data: Option<&hybrid_gamedata::GameData>,
    d: &mut FallingBlockData,
    tag: &hybrid_nbt::Compound,
) {
    use crate::entity_nbt::get_double;
    use crate::entity_nbt::get_float;
    use crate::entity_nbt::get_int;
    d.state = tag
        .get("BlockState")
        .and_then(Game::read_state_codec)
        .unwrap_or_else(|| ids::SAND.default_state());
    d.time = get_int(tag, "Time").unwrap_or(0);
    d.drop_item = tag.get_bool_or("DropItem", true);
    d.hurt_entities = tag
        .get_bool("HurtEntities")
        .unwrap_or_else(|| is_anvil(data, d.state.block()));
    d.fall_hurt_amount = get_float(tag, "FallHurtAmount").unwrap_or(0.0);
    d.fall_hurt_max = get_int(tag, "FallHurtMax").unwrap_or(40);
    d.cancel_drop = tag.get_bool_or("CancelDrop", false);
    d.fall_distance = get_double(tag, "fall_distance").unwrap_or(0.0);
    *d.block_data = match tag.get("TileEntityData") {
        Some(hybrid_nbt::Tag::Compound(c)) => Some(Box::new(c.clone())),
        _ => None,
    };
}
