//! TNT (`TntBlock`) and the primed TNT entity (`PrimedTnt`).
//!
//! A TNT block primes when it receives a signal (on placement or a neighbour update) or when an
//! explosion hits it; priming replaces it with a `tnt` entity that falls with gravity 0.04 and
//! drag 0.98 and explodes with power 4 when its fuse (80 ticks) runs out.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ExperienceOrbActions, Game, MobLiving, PlayerUse};

use crate::hooks::codes::tnt_cause;
use hybrid_base::math::{floor, lerp};
use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_block::{Class, StateExt, class_of_block};
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_data::entity::ids as entity_ids;
use hybrid_world::entity::{EntityFlags, EntityId, NewEntity};

use super::{BlockBehaviour, falling, sound_id};
use crate::output::SOUND_BLOCKS;
use crate::state::entities::PrimedTntData;
use crate::state::level::Level;
use hybrid_gamedata::explosion::BlockInteraction;

/// `PrimedTnt.DEFAULT_FUSE_TIME`.
pub const DEFAULT_FUSE: i32 = 80;
/// `PrimedTnt.DEFAULT_EXPLOSION_POWER`.
pub const DEFAULT_POWER: f32 = 4.0;
/// `getDefaultGravity()`.
const GRAVITY: f64 = 0.04;

/// Fills the TNT behaviours of `block`.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::TNT {
        b.on_place = Some(on_place);
        b.neighbor_changed = Some(neighbor_changed);
        b.use_item_on = Some(use_item_on);
    }
}

/// `TntBlock.useItemOn`: flint and steel or a fire charge primes the TNT (adventure players
/// need `can_break`).
fn use_item_on(
    level: &mut Level,
    _state: BlockState,
    pos: BlockPos,
    ctx: &super::UseContext,
    stack: &mut crate::item::ItemStack,
) -> super::ItemInteraction {
    use super::{Interaction, ItemInteraction};
    use hybrid_data::item::ids as items;
    let id = crate::item::item_id(stack);
    if id != items::FLINT_AND_STEEL && id != items::FIRE_CHARGE {
        return ItemInteraction::TryWithEmptyHand;
    }
    let allowed = ctx.may_build
        || level.game_data().is_some_and(|data| {
            Game::adventure_allows(
                data,
                Some(level),
                stack.component(hybrid_protocol::components::ids::CAN_BREAK),
                pos,
            )
        });
    if !level.settings.tnt_explodes {
        // `sendOverlayMessage(block.minecraft.tnt.disabled)`.
        if let Some(p) = level.entities.player(ctx.player) {
            p.connection
                .sink
                .send(&hybrid_protocol::packets::play::clientbound::SystemChat {
                    content: hybrid_protocol::text::Component::translatable(
                        "block.minecraft.tnt.disabled",
                        Vec::new(),
                    ),
                    overlay: true,
                });
        }
        return ItemInteraction::Done(Interaction::Pass);
    }
    let allowed = allowed && may_prime(level, pos, tnt_cause::PLAYER, Some(ctx.player), None);
    if allowed {
        prime(level, pos, Some(ctx.player));
        level.set_block(pos, BlockState::AIR, crate::update::ALL_IMMEDIATE);
        // 26.4: the item's own use sound after the block is gone.
        if id == items::FLINT_AND_STEEL {
            let pitch = hybrid_base::random::RandomSource::next_float(level.random()) * 0.4 + 0.8;
            let sound = super::sound_id("item.flintandsteel.use");
            level.play_block_sound(None, pos, sound, crate::output::SOUND_PLAYERS, 1.0, pitch);
        } else {
            Game::play_fire_charge_sound(level, pos);
        }
        if id == items::FLINT_AND_STEEL {
            if !ctx.infinite {
                super::hurt_used_item(level, stack, 1, ctx.player, ctx.hand_slot(), ctx.infinite);
            }
        } else {
            stack.shrink(1);
        }
        let used = crate::stats::Stat::of(crate::stats::StatType::Used, id.0);
        level.award_stat(ctx.player, used, 1);
    }
    ItemInteraction::Done(Interaction::Success)
}

/// `TntBlock.onPlace`: a TNT block placed next to a signal primes at once.
fn on_place(level: &mut Level, state: BlockState, pos: BlockPos, old: BlockState, _moved: bool) {
    if old.block() != state.block()
        && level.has_neighbor_signal(pos)
        && may_prime(level, pos, tnt_cause::REDSTONE, None, None)
        && prime(level, pos, None)
    {
        level.remove_block(pos, false);
    }
}

/// `TntBlock.neighborChanged`.
fn neighbor_changed(
    level: &mut Level,
    _state: BlockState,
    pos: BlockPos,
    _source: BlockId,
    _moved: bool,
) {
    if level.has_neighbor_signal(pos)
        && may_prime(level, pos, tnt_cause::REDSTONE, None, None)
        && prime(level, pos, None)
    {
        level.remove_block(pos, false);
    }
}

/// Whether plugins let the TNT at `pos` prime (`TNT_PRIME`, Bukkit's `TNTPrimeEvent`): `cause`
/// from `tnt_cause`, `entity` and `block` what primed it. `true` when no plugin listens.
pub fn may_prime(
    level: &Level,
    pos: BlockPos,
    cause: u32,
    entity: Option<EntityId>,
    block: Option<BlockPos>,
) -> bool {
    super::hook_events::passes(level, crate::hooks::EventKind::TntPrime, |base| {
        let from = block.unwrap_or(pos);
        crate::hooks::Event {
            pos,
            cause,
            entity: super::hook_events::uuid(level, entity),
            flags: u32::from(block.is_some()),
            from: crate::hooks::Place {
                pos: [f64::from(from.x), f64::from(from.y), f64::from(from.z)],
                ..crate::hooks::Place::default()
            },
            ..base
        }
    })
}

/// `TntBlock.prime(level, pos, source, itemStack)`: a primed TNT entity at the block with the
/// priming sound. The caller removes the block. Fire (`FireBlock`), flint and steel and burning
/// projectiles call this too.
pub fn prime(level: &mut Level, pos: BlockPos, source: Option<EntityId>) -> bool {
    if !level.settings.tnt_explodes {
        return false;
    }
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    spawn_primed(level, at, source, None);
    level.play_sound(
        None,
        at.x,
        at.y,
        at.z,
        sound_id("entity.tnt.primed"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    level.game_event_at(source, crate::game_events::events().prime_fuse, pos);
    true
}

/// `TntBlock.wasExploded`: TNT hit by an explosion primes with a short random fuse.
pub fn was_exploded(level: &mut Level, pos: BlockPos, source: Option<EntityId>) {
    if !level.settings.tnt_explodes || !may_prime(level, pos, tnt_cause::EXPLOSION, source, None) {
        return;
    }
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    spawn_primed(level, at, source, Some(short_fuse));
}

/// `PrimedTnt.getRandomShortFuse(getFuse(), level.getRandom())` of a fresh TNT entity.
fn short_fuse(level: &mut Level) -> i32 {
    let fuse = DEFAULT_FUSE;
    level.random().next_int_bounded((fuse / 4).max(1)) + fuse / 8
}

/// `new PrimedTnt(level, x, y, z, owner)` and `addFreshEntity`: the constructor draws the
/// launch direction from the level random; `fuse` then replaces the default fuse.
pub(crate) fn spawn_primed(
    level: &mut Level,
    at: Vec3,
    owner: Option<EntityId>,
    fuse: Option<fn(&mut Level) -> i32>,
) -> EntityId {
    // The entity takes its own random (not drawn from at creation).
    let _ = level.new_entity_random();
    let rot = level.random().next_double() * f64::from(std::f32::consts::TAU);
    let velocity = Vec3::new(
        -hybrid_base::jmath::sin(rot) * 0.02,
        f64::from(0.2_f32),
        -hybrid_base::jmath::cos(rot) * 0.02,
    );
    let fuse = fuse.map_or(DEFAULT_FUSE, |f| f(level));
    let network_id = level.network_ids().next();
    let mut new = NewEntity::new(entity_ids::TNT, network_id, insecure_uuid(&level.seeds), at);
    new.velocity = velocity;
    let id = level.entities.spawn_primed_tnt(
        new,
        PrimedTntData {
            fuse,
            state: ids::TNT.default_state(),
            owner,
            explosion_power: DEFAULT_POWER,
            fall_distance: 0.0,
            fluid_tracked: false,
            stuck: Vec3::ZERO,
            used_portal: false,
            tick_count: 0,
        },
    );
    let parent = owner
        .and_then(|o| level.entities.store.get(o))
        .map_or(0, |e| e.uuid());
    level.spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, parent);
    id
}

/// `Mth.createInsecureUUID(entity.random)`: entities draw their UUID from their own random,
/// not the level's, so spawning one does not shift the level random ([`crate::seeds::Seeds::uuid`]).
pub fn insecure_uuid(seeds: &crate::seeds::Seeds) -> u128 {
    seeds.uuid()
}

/// The state a piston moves for a pushed block (`PistonBaseBlock.moveBlocks` puts the state it
/// read before the move into the moving block entity, even when the block is gone by then).
/// With the `tnt-duplication`, `carpet-duplication` or `rail-duplication` rule off, a TNT,
/// carpet or rail block that left its position while the structure moved (primed, or popped
/// off because its support became a moving piston) moves as air, so the moving piston does not
/// bring back a copy of it.
///
/// `cached` is the state read before the move (`toPushShapes.get(i)`), `current` the state read
/// at the same position in the move loop.
pub fn piston_moved_state(level: &Level, cached: BlockState, current: BlockState) -> BlockState {
    if cached.block() == current.block() {
        return cached;
    }
    let exploits = &level.settings.exploits;
    let allowed = match class_of_block(cached.block()) {
        _ if cached.is(ids::TNT) => exploits.tnt_duplication,
        Class::Carpet | Class::MossyCarpet => exploits.carpet_duplication,
        Class::Rail | Class::PoweredRail | Class::DetectorRail => exploits.rail_duplication,
        _ => true,
    };
    if allowed { cached } else { BlockState::AIR }
}

/// The blocks on the way of a primed TNT's move (`PrimedTnt.tick` in `applyEffectsFromBlocks`):
/// cobweb and powder snow make it stuck, honey blocks and bubble columns move it. Returns
/// whether the way went through water (`visitedFluidDuringMovement`).
#[inline]
fn inside_way(
    level: &mut Level,
    id: EntityId,
    dims: hybrid_world::entity::Dimensions,
    way: crate::contact_inside::Movement,
) -> bool {
    // `makeStuckInBlock` of cobweb and powder snow on the way; the honey blocks touched.
    let mut stuck = None;
    let mut honey = [None; 4];
    let mut water_visited = false;
    crate::contact_inside::Walker {
        blocks: &level.view(),
        facts: Some(crate::contact_blocks::fluid_facts()),
        dims,
        fast_fall: false,
    }
    .walk(&[way], |cell| {
        // `visitedFluidDuringMovement`.
        if cell.in_fluid && crate::contact_blocks::fluid_facts().is_water(cell.state.fluid_state())
        {
            water_visited = true;
        }
        if cell.in_block
            && let Some(m) = falling::stuck_multiplier(cell.state.block())
        {
            stuck = Some(m);
        }
        if cell.in_block
            && cell.state.is(ids::HONEY_BLOCK)
            && let Some(slot) = honey.iter_mut().find(|h| h.is_none())
        {
            *slot = Some(cell.pos);
        }
        true
    });
    if let Some(m) = stuck
        && let Some(d) = level.entities.primed_tnt_mut(id)
    {
        d.fall_distance = 0.0;
        d.stuck = m;
    }
    // `HoneyBlock.entityInside`: the slide down the side, with its effects.
    for block in honey.into_iter().flatten() {
        let Some(e) = level.entities.store.get(id) else {
            break;
        };
        let (p, ground, width) = (
            e.pos(),
            e.flags().contains(EntityFlags::ON_GROUND),
            e.dims().width,
        );
        let mut v = e.velocity();
        if super::contact::honey_slide(block, p, ground, width, &mut v) {
            if let Some(mut e) = level.entities.store.get_mut(id) {
                e.set_velocity(v);
            }
            if let Some(d) = level.entities.primed_tnt_mut(id) {
                d.fall_distance = 0.0;
            }
            super::contact::honey_slide_effects(level, id);
        }
    }
    // `BubbleColumnBlock.entityInside`.
    let mut pushed = level.entities.store.get(id).map(|e| e.velocity());
    if let Some(v) = pushed.as_mut()
        && super::bubble::along(level, dims, &[way], v)
        && let Some(d) = level.entities.primed_tnt_mut(id)
    {
        d.fall_distance = 0.0;
    }
    if let Some(v) = pushed
        && let Some(mut e) = level.entities.store.get_mut(id)
    {
        e.set_velocity(v);
    }
    water_visited
}

/// `PrimedTnt.tick`.
pub fn tick_entity(level: &mut Level, id: EntityId) {
    let Some(data) = level.entities.primed_tnt(id).copied() else {
        return;
    };
    let Some(entity) = level.entities.store.get(id) else {
        return;
    };
    let (pos, aabb, flags) = (entity.pos(), entity.aabb(), entity.flags());
    let mut velocity = entity.velocity();
    // `applyGravity`.
    let gravity = if flags.contains(EntityFlags::NO_GRAVITY) {
        0.0
    } else {
        GRAVITY
    };
    // Added as a vector: a -0.0 of x or z becomes 0.0 like in Java.
    if gravity != 0.0 {
        velocity = velocity + Vec3::new(0.0, -gravity, 0.0);
    }
    // The fluids of the last `updateFluidInteraction`: their fall distance multiplier.
    let contact = crate::contact_blocks::fluid_contact(
        &level.view(),
        crate::contact_blocks::fluid_facts(),
        aabb,
        pos,
    );
    let (in_water, in_lava) = (contact.in_water(), contact.in_lava());
    // `Entity.move`: a stuck entity makes the slowed move and stands still.
    let (delta, current) = if data.stuck.length_sqr() > 1.0e-7 {
        if let Some(d) = level.entities.primed_tnt_mut(id) {
            d.stuck = Vec3::ZERO;
        }
        (
            velocity.multiply(data.stuck.x, data.stuck.y, data.stuck.z),
            Vec3::ZERO,
        )
    } else {
        (velocity, velocity)
    };
    let moved = move_self(level, id, pos, aabb, delta, current, gravity);
    let Some(entity) = level.entities.store.get(id) else {
        return;
    };
    let (new_pos, dims) = (entity.pos(), entity.dims());
    let on_ground = entity.flags().contains(EntityFlags::ON_GROUND);
    // `applyEffectsFromBlocks`: `getOnPosLegacy()` and its state before `stepOn`.
    let on = BlockPos::new(
        floor(new_pos.x),
        floor(new_pos.y - f64::from(0.2_f32)),
        floor(new_pos.z),
    );
    let on_state = level.block(on);
    // `stepOn` of the block below, then the blocks on the way.
    if on_ground && level.entities.store.contains(id) {
        super::contact::non_living_step_on(level, on, id);
    }
    // `applyEffectsFromBlocks`: the blocks on the way of the move react.
    let way = if new_pos == pos {
        crate::contact_inside::Movement::still(pos)
    } else {
        crate::contact_inside::Movement {
            from: pos,
            to: new_pos,
            original: Some(delta),
        }
    };
    super::plate::entity_inside_along(level, id, dims, &[way], None);
    let water_visited = inside_way(level, id, dims, way);
    // 26.4 `updateFallDistanceAndCheckFallDamage`: the height moved times the fluids' fall
    // distance multiplier (water touched ends the fall, lava halves it), then the landing.
    let Some(d) = level.entities.primed_tnt_mut(id) else {
        return;
    };
    let mut fall_distance = d.fall_distance;
    if moved.movement_y < 0.0 {
        fall_distance -= moved.movement_y;
    }
    if water_visited || in_water {
        fall_distance = 0.0;
    } else if in_lava {
        fall_distance *= 0.5;
    }
    let landed = on_ground && fall_distance > 0.0;
    d.fall_distance = if on_ground { 0.0 } else { fall_distance };
    if landed {
        super::contact::non_living_land_on(
            level,
            id,
            new_pos,
            on_state,
            crate::output::SOUND_NEUTRAL,
        );
    }
    let Some(entity) = level.entities.store.get(id) else {
        return;
    };
    let on_ground = entity.flags().contains(EntityFlags::ON_GROUND);
    // `getAirDrag()`, then the ground friction.
    let drag = f64::from(0.98_f32);
    let mut velocity = entity.velocity() * drag;
    if on_ground {
        velocity = velocity.multiply(0.7, -0.5, 0.7);
    }
    let fuse = data.fuse - 1;
    if let Some(d) = level.entities.primed_tnt_mut(id) {
        d.fuse = fuse;
        d.tick_count = d.tick_count.saturating_add(1);
    }
    if fuse > 0 {
        // `updateFluidInteraction`: water resets the fall distance, flowing water and lava push.
        velocity = push_by_fluids(level, id, velocity);
    }
    if let Some(mut entity) = level.entities.store.get_mut(id) {
        entity.set_velocity(velocity);
        // `setFuse` changes synched data every tick.
        entity.mark_data_dirty();
        entity.set_flags(
            EntityFlags::PRECISE_POSITION,
            moved.horizontal || moved.vertical,
        );
    }
    if fuse <= 0 {
        // Paper's `isIncendiary` a plugin set (Vanilla's TNT sets no fire).
        let fire = level.entities.incendiary(id).unwrap_or(false);
        // Vanilla discards the TNT before `explode`; it leaves the store only afterwards so the
        // plugins' prime, explode and damage events name it (an explosion never touches its
        // source).
        explode(level, id, new_pos, data, fire);
        level.despawn_exploded(id);
    }
}

/// `Entity.updateFluidInteraction` of a primed TNT at its current place: in water its fall
/// distance resets; the currents of water and lava push `velocity`. It never splashes:
/// `PrimedTnt.tick` calls no `baseTick`, so its `firstTick` stays true.
fn push_by_fluids(level: &mut Level, id: EntityId, velocity: Vec3) -> Vec3 {
    let Some(entity) = level.entities.store.get(id) else {
        return velocity;
    };
    let aabb = entity.aabb();
    let eye = entity.pos() + Vec3::new(0.0, f64::from(0.15_f32), 0.0);
    let (contact, currents) = Game::fluid_currents(
        level,
        crate::contact_blocks::BlockFacts::fluids_only(),
        aabb,
        eye,
    );
    let mut was_tracked = false;
    if let Some(d) = level.entities.primed_tnt_mut(id) {
        if contact.in_water() {
            d.fall_distance = 0.0;
        }
        was_tracked = d.fluid_tracked;
        d.fluid_tracked = contact.tracked();
    }
    let scale = Game::lava_current_scale(level);
    let fluids = (contact.in_water(), contact.in_lava());
    currents.apply(velocity, fluids, was_tracked, scale)
}

/// `PrimedTnt.explode`: power 4 at a sixteenth of its height, breaking blocks like TNT
/// (`ExplosionInteraction.TNT`), if the `tnt_explodes` rule allows.
fn explode(level: &mut Level, id: EntityId, pos: Vec3, data: PrimedTntData, fire: bool) {
    if !level.settings.tnt_explodes {
        return;
    }
    let interaction = if level.settings.tnt_explosion_drop_decay {
        BlockInteraction::DestroyWithDecay
    } else {
        BlockInteraction::Destroy
    };
    let height = f64::from(entity_ids::TNT.info().height);
    let center = Vec3::new(pos.x, pos.y + height * 0.0625, pos.z);
    // Bukkit's `ExplosionPrimeEvent`: cancelled, the TNT goes without exploding.
    let Some((power, fire)) =
        crate::gameplay_actions::explosion_prime(&level.entities, id, data.explosion_power, fire)
    else {
        return;
    };
    // `USED_PORTAL_DAMAGE_CALCULATOR` after a portal.
    let style = hybrid_gamedata::explosion::ExplosionStyle {
        fire,
        resistance: if data.used_portal {
            hybrid_gamedata::explosion::BlockResistance::UsedPortal
        } else {
            hybrid_gamedata::explosion::BlockResistance::Default
        },
        ..Default::default()
    };
    level.explode_with(Some(id), data.owner, center, power, interaction, style);
}

/// The collisions of one move.
#[derive(Clone, Copy, Debug)]
struct Moved {
    horizontal: bool,
    vertical: bool,
    /// The height the move went (`to.y - from.y` of the recorded move, 26.4).
    movement_y: f64,
}

/// `Entity.move(MoverType.SELF, delta)` for an entity without step-up, movement emission or
/// fall damage: the collision, the ground flag, the bounce of beds and slime blocks
/// (`restituteMovementAfterCollisions`) and the block speed factor.
fn move_self(
    level: &mut Level,
    id: EntityId,
    pos: Vec3,
    aabb: Aabb,
    delta: Vec3,
    current: Vec3,
    gravity: f64,
) -> Moved {
    let solid = falling::solid_boxes(level, id, aabb, delta);
    let movement = falling::collide(&level.view(), aabb, delta, &solid);
    let movement_length = movement.length_sqr();
    let mut new_pos = pos;
    if movement_length > 1.0e-7 || delta.length_sqr() - movement_length < 1.0e-7 {
        new_pos = pos + movement;
    }
    let x_collision = !mth_equal(delta.x, movement.x);
    let z_collision = !mth_equal(delta.z, movement.z);
    let horizontal = x_collision || z_collision;
    let moved_vertically = delta.y.abs() > 0.0;
    let vertical = moved_vertically && delta.y != movement.y;
    let below = vertical && delta.y < 0.0;
    // `getOnPosLegacy()`.
    let effect_pos = BlockPos::new(
        floor(new_pos.x),
        floor(new_pos.y - f64::from(0.2_f32)),
        floor(new_pos.z),
    );
    let effect_state = level.block(effect_pos);
    let mut velocity = current;
    let mut bounced = false;
    if (moved_vertically && vertical) || horizontal {
        // `restituteMovementAfterCollisions` with the entity's bounciness of 0.
        if x_collision {
            velocity.x = -current.x * 0.0;
        }
        if z_collision {
            velocity.z = -current.z * 0.0;
        }
        if vertical {
            let mut restitution = 0.0;
            if below {
                restitution = if -current.y > gravity
                    && !super::block_tags().suppresses_bounce.contains(effect_state)
                {
                    block_bounciness(effect_state.block())
                } else {
                    0.0
                };
            }
            bounced = restitution > 0.0;
            velocity.y = if restitution > 0.0 {
                let portion = movement.y / current.y;
                let compensation = portion * gravity;
                let drag = lerp(portion, 1.0, f64::from(0.98_f32));
                (compensation - current.y) * drag * restitution
            } else {
                (0.0 - current.y) * 1.0 * restitution
            };
        }
    }
    // `getBlockSpeedFactor()`.
    let here = level.block(BlockPos::containing(new_pos.x, new_pos.y, new_pos.z));
    let mut speed = here.block().info().speed_factor;
    if speed == 1.0 && !here.is(ids::WATER) && !here.is(ids::BUBBLE_COLUMN) {
        let below_pos = BlockPos::new(
            floor(new_pos.x),
            floor(new_pos.y - f64::from(0.500_001_f32)),
            floor(new_pos.z),
        );
        speed = level.block(below_pos).block().info().speed_factor;
    }
    let speed = f64::from(speed);
    velocity = velocity.multiply(speed, 1.0, speed);
    if let Some(mut entity) = level.entities.store.get_mut(id) {
        entity.set_pos(new_pos);
        if moved_vertically {
            entity.set_flags(EntityFlags::ON_GROUND, below);
        }
        entity.set_velocity(velocity);
    }
    if bounced {
        level.game_event(
            crate::game_events::events().bounce,
            new_pos,
            crate::output::GameEventContext::of(Some(id)),
        );
    }
    Moved {
        horizontal,
        vertical,
        movement_y: new_pos.y - pos.y,
    }
}

/// `getBlockBounciness(block)` of a non-living entity: the block's bounce restitution times
/// 0.8 (slime blocks 1.0, beds and shelf mushrooms 0.75).
pub(crate) fn block_bounciness(block: BlockId) -> f64 {
    let restitution: f32 = if block == ids::SLIME_BLOCK {
        1.0
    } else if block == ids::SHELF_MUSHROOM
        || (class_of_block(block) == Class::AbstractBed && block != ids::STRAW_BED)
    {
        0.75
    } else {
        0.0
    };
    f64::from(restitution * 0.8)
}

/// `Mth.equal(a, b)`: `|b - a| < 1.0E-5F`.
fn mth_equal(a: f64, b: f64) -> bool {
    (b - a).abs() < f64::from(1.0e-5_f32)
}
