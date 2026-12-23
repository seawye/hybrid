//! Experience orbs (`ExperienceOrb`): awarding experience as orbs, their movement towards the
//! nearest player, merging, despawning, pickup and Mending.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, ItemEntityActions};
use hybrid_data::names;

use std::cell::RefCell;

use hybrid_base::math::floor;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::entity::ids as entity_ids;
use hybrid_world::entity::{EntityFlags, EntityId, NetworkIds, NewEntity, Rotation};

use crate::inventory::PlayerInventory;
use crate::item::{self, EquipmentSlot, ItemStack};
use crate::state::Entities;
use crate::state::Level;
use hybrid_gamedata::enchant::Enchanting;

/// `LIFETIME`: ticks until an orb despawns.
pub const LIFETIME: i32 = 6000;
/// `ORB_GROUPS_PER_AREA`.
const ORB_GROUPS_PER_AREA: i32 = 40;
/// `getDefaultGravity()`.
const GRAVITY: f64 = 0.03;
/// `MAX_FOLLOW_DIST`.
const MAX_FOLLOW_DIST: f64 = 8.0;
/// `DEFAULT_HEALTH`.
const DEFAULT_HEALTH: i32 = 5;
/// `takeXpDelay` after a pickup.
pub const TAKE_XP_DELAY: i32 = 2;

pub use crate::state::experience_orb::ExperienceOrbData;

impl ExperienceOrbData {
    /// A fresh orb of `value`.
    pub fn new(value: i32) -> ExperienceOrbData {
        ExperienceOrbData {
            value,
            count: 1,
            age: 0,
            health: DEFAULT_HEALTH,
            following: None,
            tick_count: 0,
            fire_ticks: 0,
            random_state: 0,
            fall_distance: 0.0,
            fluid_tracked: false,
            fresh: false,
            stuck: Vec3::ZERO,
            supporting: crate::mob::supporting::SupportingBlock::default(),
        }
    }
}

/// `ExperienceOrb.getExperienceValue(maxValue)`: the largest orb size up to `max`.
pub fn experience_value(max: i32) -> i32 {
    const SIZES: [i32; 10] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3];
    SIZES.into_iter().find(|&s| max >= s).unwrap_or(1)
}

/// `getIcon()`: the client's orb sprite for a value.
pub fn icon(value: i32) -> i32 {
    const SIZES: [i32; 10] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3];
    SIZES
        .iter()
        .position(|&s| value >= s)
        .and_then(|i| i32::try_from(10 - i).ok())
        .unwrap_or(0)
}

/// Runs `f` with the random of entities that is not the level random (`Entity.random` of
/// orbs and players: pickup choice and Mending, [`crate::seeds::Seeds::with_entity_random`]).
pub fn with_entity_random<R>(
    seeds: &crate::seeds::Seeds,
    f: impl FnOnce(&mut LegacyRandom) -> R,
) -> R {
    seeds.with_entity_random(f)
}

/// `ExperienceOrb.award(level, pos, amount)`.
pub fn award(level: &mut Level, pos: Vec3, amount: i32) {
    award_with_direction(level, pos, Vec3::default(), amount);
}

/// `ExperienceOrb.awardWithDirection`: the amount in Vanilla's orb sizes, each merged into an
/// orb of the same size nearby or spawned.
pub fn award_with_direction(level: &mut Level, pos: Vec3, direction: Vec3, amount: i32) {
    let mut random = level.lend_random();
    let seeds = level.seeds.clone();
    level.with_spawn_world(|entities, level, network_ids| {
        award_in(
            &seeds,
            entities,
            level,
            network_ids,
            &mut random,
            pos,
            direction,
            amount,
        );
    });
    level.restore_random(random);
}

/// [`award_with_direction`] on the parts of a level: its entities, network ids and random.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn award_in<R: RandomSource>(
    seeds: &crate::seeds::Seeds,
    entities: &mut Entities,
    level: Option<&crate::state::Level>,
    network_ids: &NetworkIds,
    random: &mut R,
    pos: Vec3,
    direction: Vec3,
    mut amount: i32,
) {
    while amount > 0 {
        let value = experience_value(amount);
        amount -= value;
        if !try_merge_to_existing(entities, random, pos, value) {
            spawn(seeds, entities, level, network_ids, pos, direction, value);
        }
    }
}

/// `tryMergeToExisting`: an orb of the same value and merge group in the block around `pos`
/// takes one more orb.
fn try_merge_to_existing<R: RandomSource>(
    entities: &mut Entities,
    random: &mut R,
    pos: Vec3,
    value: i32,
) -> bool {
    let area = Aabb::new(
        pos.x - 0.5,
        pos.y - 0.5,
        pos.z - 0.5,
        pos.x + 0.5,
        pos.y + 0.5,
        pos.z + 0.5,
    );
    let group = random.next_int_bounded(ORB_GROUPS_PER_AREA);
    let mut found = None;
    entities.store.for_each_in(&area, false, |other| {
        if found.is_none() && can_merge(entities, other, group, value) {
            found = Some(other);
        }
    });
    let Some(found) = found else {
        return false;
    };
    let Some(orb) = entities.experience_orb_mut(found) else {
        return false;
    };
    orb.count = orb.count.saturating_add(1);
    orb.age = 0;
    // The experience joins this orb's record: it goes into the next cut.
    entities.cut_mark(found);
    true
}

/// `canMerge(orb, id, value)`: a live orb of the value whose network id is in the group.
fn can_merge(entities: &Entities, orb: EntityId, group: i32, value: i32) -> bool {
    let Some(entity) = entities.store.get(orb) else {
        return false;
    };
    let network_id = entity.network_id().0;
    entities
        .experience_orb(orb)
        .is_some_and(|d| d.count > 0 && d.value == value)
        && network_id.wrapping_sub(group) % ORB_GROUPS_PER_AREA == 0
}

/// `new ExperienceOrb(level, pos, roughly, value)` and `addFreshEntity`.
pub(crate) fn spawn(
    seeds: &crate::seeds::Seeds,
    entities: &mut Entities,
    level: Option<&crate::state::Level>,
    network_ids: &NetworkIds,
    pos: Vec3,
    direction: Vec3,
    value: i32,
) -> EntityId {
    // The orb's own random (seeded from the entity seed stream): the yaw, then the motion.
    let (y_rot, mut motion, random_state) = {
        let mut r = LegacyRandom::new(crate::seeds::new_entity_seed(seeds));
        let y_rot = r.next_float() * 360.0;
        let x = (r.next_double() * 0.2 - 0.1) * 2.0;
        let y = r.next_double() * 0.2 * 2.0;
        let z = (r.next_double() * 0.2 - 0.1) * 2.0;
        (y_rot, Vec3::new(x, y, z), r.state())
    };
    let length_sqr = direction.length_sqr();
    let mut at = pos;
    if length_sqr > 0.0 {
        if direction.x * motion.x + direction.y * motion.y + direction.z * motion.z < 0.0 {
            motion = Vec3::new(-motion.x, -motion.y, -motion.z);
        }
        // `pos.add(roughly.normalize().scale(size * 0.5))` with the box size 0.5.
        let length = length_sqr.sqrt();
        let scale = 0.25 / length;
        at = Vec3::new(
            pos.x + direction.x * scale,
            pos.y + direction.y * scale,
            pos.z + direction.z * scale,
        );
    }
    let mut new = NewEntity::new(
        entity_ids::EXPERIENCE_ORB,
        network_ids.next(),
        crate::block::tnt::insecure_uuid(seeds),
        at,
    );
    new.velocity = motion;
    new.rot = Rotation {
        y_rot,
        x_rot: 0.0,
        y_head_rot: y_rot,
    };
    let mut data = ExperienceOrbData::new(value);
    data.random_state = random_state;
    data.fresh = true;
    let id = entities.spawn_experience_orb(new, data);
    entities.record_orb(id);
    entities.spawned(level, id, crate::hooks::codes::spawn_reason::DEFAULT, 0);
    id
}

thread_local! {
    static SCRATCH: RefCell<Vec<Aabb>> = const { RefCell::new(Vec::new()) };
}

/// Whether the box collides with a block (`!noCollision(box)`, in the empty collision
/// context: scaffolding holds it like an entity above).
fn collides(level: &Level, b: &Aabb) -> bool {
    SCRATCH.with_borrow_mut(|scratch| Game::collides_in_context(b, None, level, scratch))
}

/// `!level.noCollision(box)`: a block or an entity that can be collided with
/// (`EntitySelector.CAN_BE_COLLIDED_WITH`: shulkers, boats) touches `b`.
fn collides_any(level: &Level, id: EntityId, b: &Aabb) -> bool {
    collides(level, b) || !crate::block::falling::solid_boxes(level, id, *b, Vec3::ZERO).is_empty()
}

/// The constructor's `unstuckIfPossible(size)` of an orb made inside a block: its centre
/// moves to the nearest point where its box is free (`CollisionGetter.findFreePosition`),
/// within half its size. Done before the orb's first tick: the spawn paths have no block
/// access, and nothing reads the position in between.
fn unstuck_if_possible(level: &mut Level, id: EntityId) {
    if let Some(d) = level.entities.experience_orb_mut(id) {
        d.fresh = false;
    }
    let Some(entity) = level.entities.store.get(id) else {
        return;
    };
    let aabb = entity.aabb();
    if !collides(level, &aabb) {
        return;
    }
    let size = aabb.max_x - aabb.min_x;
    let pos = entity.pos();
    let half_height = (aabb.max_y - aabb.min_y) / 2.0;
    let center = Vec3::new(pos.x, pos.y + half_height, pos.z);
    let allowed = Aabb::new(
        center.x - size / 2.0,
        center.y - size / 2.0,
        center.z - size / 2.0,
        center.x + size / 2.0,
        center.y + size / 2.0,
        center.z + size / 2.0,
    );
    let width = aabb.max_x - aabb.min_x;
    let height = aabb.max_y - aabb.min_y;
    let Some(free) = find_free_position(level, &allowed, center, [width, height, width]) else {
        return;
    };
    if let Some(mut e) = level.entities.store.get_mut(id) {
        e.set_pos(Vec3::new(free.x, free.y - height / 2.0, free.z));
    }
}

/// `CollisionGetter.findFreePosition`: the point of `allowed` nearest to `preferred` where a
/// box of `size` centred there touches no block collision box (each grown by half the size).
pub fn find_free_position(
    level: &dyn crate::mob::physics::Blocks,
    allowed: &Aabb,
    preferred: Vec3,
    size: [f64; 3],
) -> Option<Vec3> {
    let search = allowed.inflate(size[0], size[1], size[2]);
    let blocked: Vec<Aabb> = SCRATCH.with_borrow_mut(|scratch| {
        Game::collides(&search, level, scratch);
        scratch
            .iter()
            .map(|b| b.inflate(size[0] / 2.0, size[1] / 2.0, size[2] / 2.0))
            .collect()
    });
    // The free space (`join(allowed, blocked, ONLY_FIRST)`) as the cells between every box
    // edge inside `allowed`; `closestPointTo` takes the first nearest.
    let cuts = |lo: f64, hi: f64, edges: &mut dyn Iterator<Item = f64>| {
        let mut v = vec![lo, hi];
        v.extend(edges.filter(|&e| e > lo && e < hi));
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    let xs = cuts(
        allowed.min_x,
        allowed.max_x,
        &mut blocked.iter().flat_map(|b| [b.min_x, b.max_x]),
    );
    let ys = cuts(
        allowed.min_y,
        allowed.max_y,
        &mut blocked.iter().flat_map(|b| [b.min_y, b.max_y]),
    );
    let zs = cuts(
        allowed.min_z,
        allowed.max_z,
        &mut blocked.iter().flat_map(|b| [b.min_z, b.max_z]),
    );
    let mut best: Option<(f64, Vec3)> = None;
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            for z in zs.windows(2) {
                let mid = [
                    (x[0] + x[1]) / 2.0,
                    (y[0] + y[1]) / 2.0,
                    (z[0] + z[1]) / 2.0,
                ];
                let inside = blocked.iter().any(|b| {
                    mid[0] > b.min_x
                        && mid[0] < b.max_x
                        && mid[1] > b.min_y
                        && mid[1] < b.max_y
                        && mid[2] > b.min_z
                        && mid[2] < b.max_z
                });
                if inside {
                    continue;
                }
                let p = Vec3::new(
                    preferred.x.clamp(x[0], x[1]),
                    preferred.y.clamp(y[0], y[1]),
                    preferred.z.clamp(z[0], z[1]),
                );
                let (dx, dy, dz) = (p.x - preferred.x, p.y - preferred.y, p.z - preferred.z);
                let d = dx * dx + dy * dy + dz * dz;
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// `ExperienceOrb.tick`.
pub fn tick_entity(level: &mut Level, id: EntityId) {
    if level.entities.experience_orb(id).is_some_and(|d| d.fresh) {
        unstuck_if_possible(level, id);
    }
    let Some(mut data) = level.entities.experience_orb(id).copied() else {
        return;
    };
    let Some(entity) = level.entities.store.get(id) else {
        return;
    };
    let (pos, aabb) = (entity.pos(), entity.aabb());
    let mut v = entity.velocity();
    data.tick_count = data.tick_count.wrapping_add(1);
    if !base_tick(level, id, &mut data, pos, aabb) {
        return;
    }
    let (in_water, in_lava, colliding) = fluid_movement(level, id, &mut data, pos, aabb, &mut v);
    if let Some(d) = level.entities.experience_orb_mut(id) {
        *d = data;
    }
    if data.tick_count % 20 == 1 {
        let radius = level.settings.xp_merge_radius;
        scan_for_merges(&mut level.entities, id, aabb, radius);
    }
    let following = follow_nearby_player(level, id, pos, &mut v);
    let needs_sync = following.is_none()
        && colliding
        && move_out_of_blocks(level, id, pos, aabb, data.random_state, &mut v);
    let fall_speed = v.y;
    // `move(MoverType.SELF, delta)`: a stuck orb makes the slowed move and stands still.
    let delta = if data.stuck.length_sqr() > 1.0e-7 {
        let d = v.multiply(data.stuck.x, data.stuck.y, data.stuck.z);
        v = Vec3::ZERO;
        if let Some(d) = level.entities.experience_orb_mut(id) {
            d.stuck = Vec3::ZERO;
        }
        d
    } else {
        v
    };
    let mut support = data.supporting;
    let (new_pos, below) = move_and_collide(
        level,
        id,
        (pos, aabb, delta),
        (&mut support, fall_speed != 0.0),
        &mut v,
    );
    let mut fall_distance = data.fall_distance;
    let on_ground = if fall_speed == 0.0 {
        level
            .entities
            .store
            .get(id)
            .is_some_and(|e| e.flags().contains(EntityFlags::ON_GROUND))
    } else {
        below
    };
    // `applyEffectsFromBlocks`: `stepOn` of the block below (`getOnPosLegacy`).
    let on = support.on_pos(&level.view(), new_pos, 0.2);
    let on_block = level.block(on).block();
    if on_ground && on_block == hybrid_data::block::ids::SLIME_BLOCK {
        v = crate::block::contact::slime_step_on(v);
    }
    let InsideWalk {
        dims,
        cacti,
        fire,
        lava,
        extinguish,
        reacting,
        bubbles,
        stuck,
        water_visited,
        snowflakes,
    } = walk_inside(level, id, pos, new_pos);
    if v.x != 0.0 || v.z != 0.0 {
        Game::snow_particles(level, new_pos, &snowflakes);
    }
    if stuck.is_some() {
        fall_distance = 0.0;
    }
    for (at, state) in bubbles.into_iter().flatten() {
        let above = BlockPos::new(at.x, at.y + 1, at.z);
        let (top, y) = crate::block::bubble::drag(level.block(above), state, v.y);
        v.y = y;
        if top {
            crate::block::bubble::send_particles(level, at);
        } else {
            fall_distance = 0.0;
        }
    }
    // 26.4 `updateFallDistanceAndCheckFallDamage`: the height moved times the fluids'
    // multiplier (water touched ends the fall, lava halves it), then the landing.
    let ya = new_pos.y - pos.y;
    if ya < 0.0 {
        fall_distance -= ya;
    }
    if water_visited || in_water {
        fall_distance = 0.0;
    } else if in_lava {
        fall_distance *= 0.5;
    }
    let landed = on_ground && fall_distance > 0.0;
    if on_ground {
        fall_distance = 0.0;
    }
    if !burn_effects(level, id, new_pos, fire, lava, extinguish) {
        return;
    }
    let under = support.on_pos(&level.view(), new_pos, 0.999_999);
    v = air_drag_and_friction(level, under, below, fall_speed, v);
    let Some(d) = level.entities.experience_orb_mut(id) else {
        return;
    };
    d.supporting = support;
    d.age = d.age.saturating_add(1);
    d.fall_distance = fall_distance;
    if let Some(m) = stuck {
        d.stuck = m;
    }
    let expired = d.age >= LIFETIME;
    if let Some(mut e) = level.entities.store.get_mut(id) {
        e.set_pos(new_pos);
        e.set_velocity(v);
        if fall_speed != 0.0 {
            e.set_flags(EntityFlags::ON_GROUND, below);
        }
        if needs_sync {
            e.set_flags(EntityFlags::HAS_IMPULSE, true);
        }
    }
    if on_ground
        && crate::block::contact::has_step_on(on_block)
        && level.entities.store.contains(id)
    {
        crate::block::contact::step_on(level, on, id);
    }
    // `applyEffectsFromBlocks`: cacti hurt the orb, plates and tripwire react.
    if dims.is_some() && !inside_blocks_react(level, id, reacting, cacti) {
        return;
    }
    // The landing after the blocks acted (26.4).
    if landed && level.entities.store.contains(id) {
        crate::block::contact::non_living_land(
            level,
            id,
            new_pos,
            on,
            crate::output::SOUND_AMBIENT,
        );
    }
    if expired {
        level.despawn(id);
    }
}

/// `checkBelowWorld` and the fire of `baseTick`: whether the orb is still there.
#[inline]
fn base_tick(
    level: &mut Level,
    id: EntityId,
    data: &mut ExperienceOrbData,
    pos: Vec3,
    aabb: Aabb,
) -> bool {
    // `checkBelowWorld`.
    if pos.y < f64::from(level.min_y()) - 64.0 {
        level.despawn(id);
        return false;
    }
    // `baseTick`: a burning orb takes one fire damage every second outside lava.
    if data.fire_ticks > 0 {
        let in_lava =
            crate::survival::blocks::fluid_contact(&level.view(), facts(), aabb, pos).in_lava();
        if data.fire_ticks % 20 == 0 && !in_lava {
            data.health -= 1;
            if data.health <= 0 {
                level.despawn(id);
                return false;
            }
        }
        data.fire_ticks -= 1;
    }
    if let Some(mut e) = level.entities.store.get_mut(id) {
        e.set_flags(EntityFlags::ON_FIRE, data.fire_ticks > 0);
    }
    true
}

/// The fluid pushes, the swimming up or gravity and the lava hop of a tick:
/// `(in_water, colliding)`.
#[inline]
fn fluid_movement(
    level: &Level,
    id: EntityId,
    data: &mut ExperienceOrbData,
    pos: Vec3,
    aabb: Aabb,
    v: &mut Vec3,
) -> (bool, bool, bool) {
    // `baseTick`: `updateFluidInteraction` (flowing water and lava push the orb, which never
    // splashes: its `onEnterFluid` is empty), then `ExperienceOrb.tick` swims up with its eyes
    // in water.
    let eye = Vec3::new(pos.x, pos.y + f64::from(0.425_f32), pos.z);
    let (contact, currents) = crate::mob::living::fluid_currents(
        level,
        crate::survival::blocks::BlockFacts::fluids_only(),
        aabb,
        eye,
    );
    // 26.4 no longer ends the fall here: the fluids' fall distance multiplier does.
    let in_water = contact.in_water();
    let in_lava = contact.in_lava();
    let fluids = (in_water, in_lava);
    *v = currents.apply(*v, fluids, data.fluid_tracked, lava_current_scale(level));
    data.fluid_tracked = contact.tracked();
    let colliding = collides_any(level, id, &aabb);
    if contact.eye_in_water {
        // `setUnderwaterMovement` (float constants).
        let drag = f64::from(0.99_f32);
        let rise = (v.y + f64::from(5.0e-4_f32)).min(f64::from(0.06_f32));
        *v = Vec3::new(v.x * drag, rise, v.z * drag);
    } else if !colliding
        && !level
            .entities
            .store
            .get(id)
            .is_some_and(|e| e.flags().contains(EntityFlags::NO_GRAVITY))
    {
        // `applyGravity` adds a vector: a -0.0 of x or z becomes 0.0.
        *v = *v + Vec3::new(0.0, -GRAVITY, 0.0);
    }
    let feet = BlockPos::new(floor(pos.x), floor(pos.y), floor(pos.z));
    if crate::block::fluid::is_lava(level.fluid(feet)) {
        // 26.4 `setSynchronizedRandomSeed`: a random seeded from the low UUID bits and the
        // game time, not the orb's own one.
        let low = level.entities.store.get(id).map_or(0, |e| {
            u64::try_from(e.uuid() & u128::from(u64::MAX))
                .unwrap_or(0)
                .cast_signed()
        });
        let mut r = LegacyRandom::new(low ^ level.game_time());
        let x = (r.next_float() - r.next_float()) * 0.2;
        let z = (r.next_float() - r.next_float()) * 0.2;
        let y = 0.2_f32;
        *v = Vec3::new(f64::from(x), f64::from(y), f64::from(z));
    }
    (in_water, in_lava, colliding)
}

/// An orb in blocks whose next move collides moves towards the closest space; whether it
/// did.
#[inline]
fn move_out_of_blocks(
    level: &mut Level,
    id: EntityId,
    pos: Vec3,
    aabb: Aabb,
    random_state: i64,
    v: &mut Vec3,
) -> bool {
    let next = aabb.offset(v.x, v.y, v.z);
    if !collides_any(level, id, &next) {
        return false;
    }
    let mut r = LegacyRandom::from_state(random_state);
    *v = Game::move_towards_closest_space(
        pos,
        (aabb.min_y + aabb.max_y) / 2.0,
        *v,
        level,
        &mut || r.next_float(),
    );
    if let Some(d) = level.entities.experience_orb_mut(id) {
        d.random_state = r.state();
    }
    true
}

/// `Entity.move` of `delta`: the collided move, the velocity after the collisions and the
/// block speed factor; `(new_pos, below)`.
#[inline]
/// `support`: `setOnGroundWithMovement` checks the supporting block (the orb's moves keep the
/// ground state without a vertical motion).
fn move_and_collide(
    level: &Level,
    id: EntityId,
    (pos, aabb, delta): (Vec3, Aabb, Vec3),
    (support, check): (&mut crate::mob::supporting::SupportingBlock, bool),
    v: &mut Vec3,
) -> (Vec3, bool) {
    let solid = crate::block::falling::solid_boxes(level, id, aabb, delta);
    let movement = crate::block::falling::collide(&level.view(), aabb, delta, &solid);
    // `Entity.move` keeps the position when the collision left almost nothing of the motion.
    let moved = movement.length_sqr();
    let new_pos = if moved > 1.0e-7 || delta.length_sqr() - moved < 1.0e-7 {
        pos + movement
    } else {
        pos
    };
    let hit_x = (delta.x - movement.x).abs() >= 1.0e-5;
    let hit_z = (delta.z - movement.z).abs() >= 1.0e-5;
    let hit_y = delta.y != movement.y;
    let below = hit_y && delta.y < 0.0;
    if check {
        let moved_box = aabb.offset(new_pos.x - pos.x, new_pos.y - pos.y, new_pos.z - pos.z);
        let snow = crate::physics::SnowCollision::None;
        support.check(
            &level.view(),
            below,
            &moved_box,
            new_pos,
            Some(movement),
            snow,
        );
    }
    // `restituteMovementAfterCollisions` without bounciness: `-v * 0.0` keeps the sign bit.
    if hit_x {
        v.x = -v.x * 0.0;
    }
    if hit_z {
        v.z = -v.z * 0.0;
    }
    if hit_y {
        // `restituteMovementAfterCollisions` without bounce: `(0.0 - y) * 1.0 * 0.0` keeps
        // the opposite sign bit.
        v.y = (0.0 - v.y) * 0.0;
    }
    // `Entity.move`: the block speed factor (soul sand, honey) at the new position; orbs look
    // `0.999999F` below (`getBlockPosBelowThatAffectsMyMovement`).
    let factor = f64::from(Game::block_speed_factor(
        &level.view(),
        new_pos,
        support.pos,
        0.999_999,
    ));
    *v = Vec3::new(v.x * factor, v.y, v.z * factor);
    (new_pos, below)
}

/// `EXTINGUISH` on an orb's way, with the first powder snow a burning orb melts and the first
/// filled cauldron it lowers before it goes out.
#[derive(Clone, Copy, Default)]
struct Extinguish {
    acts: bool,
    snow: Option<BlockPos>,
    cauldron: Option<BlockPos>,
}

/// What the blocks on an orb's way do (`applyEffectsFromBlocks`).
struct InsideWalk {
    dims: Option<hybrid_world::entity::Dimensions>,
    cacti: i32,
    /// The `InsideBlockEffectType`s of the walk: fire damage and fire blocks, lava blocks,
    /// extinguishing.
    fire: Option<(f32, u8)>,
    lava: u8,
    extinguish: Extinguish,
    reacting: Vec<BlockPos>,
    bubbles: [Option<(BlockPos, hybrid_data::block::BlockState)>; 4],
    /// `makeStuckInBlock` of cobweb and powder snow (the last one on the way).
    stuck: Option<Vec3>,
    /// `visitedFluidDuringMovement` of water.
    water_visited: bool,
    snowflakes: Vec<i32>,
}

/// `applyEffectsFromBlocks`: the blocks on the way (one walk; bubble columns act at once,
/// cacti, plates and tripwire after the move is stored).
#[inline]
fn walk_inside(level: &Level, id: EntityId, pos: Vec3, new_pos: Vec3) -> InsideWalk {
    let dims = level.entities.store.get(id).map(|e| e.dims());
    let mut snowflakes = Vec::new();
    let mut cacti = 0;
    // The `InsideBlockEffectType`s of the walk: fire damage, lava, extinguishing.
    let mut fire: Option<(f32, u8)> = None;
    let mut lava = 0_u8;
    let mut extinguish = Extinguish::default();
    let mut reacting = Vec::new();
    let mut bubbles = [None; 4];
    // `makeStuckInBlock` of cobweb and powder snow (the last one on the way).
    let mut stuck = None;
    let mut water_visited = false;
    if let Some(dims) = dims {
        let way = [crate::survival::inside::Movement::plain(pos, new_pos)];
        let view = level.view();
        let walker = crate::survival::inside::Walker {
            blocks: &view,
            facts: Some(facts()),
            dims,
            fast_fall: false,
        };
        let mut count = 0;
        walker.walk(&way, |cell| {
            let block = cell.state.block();
            if cell.in_fluid {
                let fluid = cell.state.fluid_state();
                if facts().is_lava(fluid) {
                    lava = lava.saturating_add(1);
                } else if facts().is_water(fluid) {
                    extinguish.acts = true;
                    water_visited = true;
                }
            }
            if cell.in_block {
                use hybrid_data::block::ids;
                if block == ids::POWDER_SNOW {
                    snowflakes.push(cell.pos.y);
                }
                if block == ids::LAVA_CAULDRON {
                    lava = lava.saturating_add(1);
                } else if block == ids::WATER_CAULDRON || block == ids::POWDER_SNOW_CAULDRON {
                    extinguish.acts = true;
                    extinguish.cauldron.get_or_insert(cell.pos);
                } else if block == ids::POWDER_SNOW {
                    extinguish.acts = true;
                    extinguish.snow.get_or_insert(cell.pos);
                }
                if let Some(m) = crate::block::falling::stuck_multiplier(block) {
                    stuck = Some(m);
                } else if let Some(damage) = facts().fire_damage(cell.state) {
                    fire = Some(fire.map_or((damage, 1), |(d, n): (f32, u8)| {
                        (d.max(damage), n.saturating_add(1))
                    }));
                }
            }
            if cell.in_block {
                if cell.state.block() == hybrid_data::block::ids::CACTUS {
                    cacti += 1;
                } else if cell.state.block() == hybrid_data::block::ids::BUBBLE_COLUMN {
                    if cell.precise
                        && let Some(slot) = bubbles.get_mut(count)
                    {
                        *slot = Some((cell.pos, cell.state));
                        count += 1;
                    }
                } else if level.has_entity_inside(cell.state) {
                    reacting.push(cell.pos);
                }
            }
            true
        });
    }
    InsideWalk {
        dims,
        cacti,
        fire,
        lava,
        extinguish,
        reacting,
        bubbles,
        stuck,
        water_visited,
        snowflakes,
    }
}

/// `getAirDrag()` (0.98F) times the block friction, in float, and the bounce of a fall.
#[inline]
fn air_drag_and_friction(
    level: &Level,
    under: BlockPos,
    below: bool,
    fall_speed: f64,
    v: Vec3,
) -> Vec3 {
    // `getAirDrag()` (0.98F) times the block friction, in float.
    let mut friction: f32 = 0.98;
    if below {
        friction *= level.block(under).block().info().friction;
    }
    let friction = f64::from(friction);
    let mut v = Vec3::new(v.x * friction, v.y * friction, v.z * friction);
    if below && fall_speed < -GRAVITY {
        v.y = -fall_speed * 0.4;
    }
    v
}

/// `applyEffectsFromBlocks` after the move: plates and tripwire react, cacti hurt the orb
/// (`CactusBlock.entityInside` -> `ExperienceOrb.hurtServer`). Whether the orb is still
/// there.
#[inline]
fn inside_blocks_react(
    level: &mut Level,
    id: EntityId,
    reacting: Vec<BlockPos>,
    cacti: i32,
) -> bool {
    for block in reacting {
        if !level.entities.store.contains(id) {
            return false;
        }
        level.entity_inside(block, id);
    }
    // `CactusBlock.entityInside` -> `ExperienceOrb.hurtServer`.
    let invulnerable = crate::mob::entity_nbt::is_invulnerable(&level.entities, id);
    for _ in 0..cacti {
        if invulnerable {
            break;
        }
        let Some(d) = level.entities.experience_orb_mut(id) else {
            return false;
        };
        d.health -= 1;
        if d.health <= 0 {
            level.despawn(id);
            return false;
        }
    }
    true
}

/// `ExperienceOrb.getSoundSource`: `SoundSource.AMBIENT`.
const SOUND_AMBIENT: u8 = 8;

use crate::survival::blocks::fluid_facts as facts;

/// The fire part of `applyEffectsFromBlocks` (`insideEffectCollector.applyAndClear`, then
/// rain): fire blocks ignite the orb and hurt it (`BaseFireBlock.fireIgnite`), lava ignites it
/// for 15 s and hurts it by 4 (`lavaHurt`, with its burn sound from the orb's random), water
/// and powder snow put it out (`clearFire`). Whether the orb is still there.
fn burn_effects(
    level: &mut Level,
    id: EntityId,
    pos: Vec3,
    fire: Option<(f32, u8)>,
    lava: u8,
    extinguish: Extinguish,
) -> bool {
    let Some(d) = level.entities.experience_orb(id).copied() else {
        return false;
    };
    if fire.is_none() && lava == 0 && d.fire_ticks == 0 {
        return true;
    }
    let mut d = d;
    let previous = d.fire_ticks;
    let was_on_fire = previous > 0;
    let mut removed = false;
    // `ExperienceOrb.hurtServer`: nothing once the orb is gone (`isRemoved`).
    let mut hurt = |d: &mut ExperienceOrbData, damage: f32| {
        if removed {
            return false;
        }
        let health = (d.health as f32 - damage) as i32;
        d.health = health;
        removed = health <= 0;
        true
    };
    if let Some((damage, blocks)) = fire {
        if d.fire_ticks < 0 {
            d.fire_ticks += 1;
        }
        if d.fire_ticks >= 0 {
            d.fire_ticks = d.fire_ticks.max(160);
        }
        // `runAfter(FIRE_IGNITE)`: every fire block touched hurts the orb.
        for _ in 0..blocks {
            hurt(&mut d, damage);
        }
    }
    let mut burn_pitches = Vec::new();
    if lava > 0 {
        // `lavaIgnite` once, then `lavaHurt` for every lava block touched (with its sound).
        d.fire_ticks = d.fire_ticks.max(300);
        for _ in 0..lava {
            if hurt(&mut d, 4.0) {
                let mut r = LegacyRandom::from_state(d.random_state);
                let pitch = 2.0 + r.next_float() * 0.4;
                d.random_state = r.state();
                burn_pitches.push(pitch);
            }
        }
    }
    if extinguish.acts {
        if d.fire_ticks > 0 && !removed {
            if let Some(snow) = extinguish.snow
                && level.settings.mob_griefing
                && crate::hook_events::change_block_in(
                    level,
                    id,
                    snow,
                    hybrid_data::block::BlockState::AIR,
                )
            {
                level.destroy_block(snow, false, None);
            }
            if let Some(cauldron) = extinguish.cauldron {
                crate::block::cauldron::burning_inside(level, cauldron);
            }
        }
        d.fire_ticks = d.fire_ticks.min(0);
    }
    for pitch in burn_pitches {
        level.play_sound(
            None,
            pos.x,
            pos.y,
            pos.z,
            crate::block::sound_id(names::sound_event::ENTITY_GENERIC_BURN),
            SOUND_AMBIENT,
            0.4,
            pitch,
        );
    }
    if removed {
        level.despawn(id);
        return false;
    }
    if d.fire_ticks > 0 {
        // `isInRain`.
        let feet = BlockPos::new(floor(pos.x), floor(pos.y), floor(pos.z));
        let top = BlockPos::new(feet.x, floor(pos.y + 0.5), feet.z);
        if level.is_raining_at(feet) || level.is_raining_at(top) {
            d.fire_ticks = d.fire_ticks.min(0);
        }
    }
    if was_on_fire && d.fire_ticks <= 0 {
        // `playEntityOnFireExtinguishedSound`.
        let mut r = LegacyRandom::from_state(d.random_state);
        let pitch = 1.6 + (r.next_float() - r.next_float()) * 0.4;
        d.random_state = r.state();
        level.play_sound(
            None,
            pos.x,
            pos.y,
            pos.z,
            crate::block::sound_id(names::sound_event::ENTITY_GENERIC_EXTINGUISH_FIRE),
            SOUND_AMBIENT,
            0.7,
            pitch,
        );
    }
    // Not burning and not ignited this tick: `-getFireImmuneTicks()`.
    if d.fire_ticks <= 0 && d.fire_ticks <= previous {
        d.fire_ticks = 0;
    }
    if let Some(slot) = level.entities.experience_orb_mut(id) {
        *slot = d;
    }
    true
}

/// The scale of the lava current (`applyCurrentTo(LAVA, ...)`): faster where lava is fast.
pub(crate) fn lava_current_scale(level: &Level) -> f64 {
    if level.settings.fast_lava {
        0.007
    } else {
        0.002_333_333_333_333_333_5
    }
}

/// `scanForMerges`: orbs of the same value and merge group within `radius` (Vanilla half a
/// block) join this one.
fn scan_for_merges(entities: &mut Entities, id: EntityId, aabb: Aabb, radius: f64) {
    let Some(this) = entities.experience_orb(id).copied() else {
        return;
    };
    let Some(network_id) = entities.store.get(id).map(|e| e.network_id().0) else {
        return;
    };
    let mut near = Vec::new();
    entities
        .store
        .for_each_in(&aabb.inflate(radius, radius, radius), false, |other| {
            if other != id && can_merge(entities, other, network_id, this.value) {
                near.push(other);
            }
        });
    for other in near {
        let Some(that) = entities.experience_orb(other).copied() else {
            continue;
        };
        // Paper's `ExperienceOrbMergeEvent`.
        if !crate::gameplay_events::merge(entities, other, id) {
            continue;
        }
        if let Some(d) = entities.experience_orb_mut(id) {
            d.count = d.count.saturating_add(that.count);
            d.age = d.age.min(that.age);
        }
        // The other orb's experience moves into this one's record (maybe of another chunk).
        entities.cut_mark(id);
        entities.despawn(other);
    }
}

/// `followNearbyPlayer`: keeps or finds the nearest non-spectator player within 8 blocks and
/// accelerates towards its middle.
fn follow_nearby_player(
    level: &mut Level,
    id: EntityId,
    pos: Vec3,
    v: &mut Vec3,
) -> Option<EntityId> {
    let entities = &level.entities;
    let mut following = entities.experience_orb(id).and_then(|d| d.following);
    let keep = following.and_then(|p| {
        let player = entities.player(p)?;
        let at = entities.store.get(p)?.pos();
        // `isRemoved`: a dead player leaves the level after its death animation.
        (!player.survival.removed && !player.unseen() && distance_sqr(at, pos) <= 64.0)
            .then_some(at)
    });
    let mut cancelled = false;
    if keep.is_none() {
        let old = following;
        following = nearest_player(entities, pos);
        // Paper's `EntityTargetLivingEntityEvent` of a newly followed player: cancelled, the
        // orb is not pulled this tick.
        cancelled = following.is_some()
            && !crate::mob::goals::target_event(
                entities,
                id,
                old,
                following,
                crate::hooks::codes::target_reason::CLOSEST_PLAYER,
            );
    }
    if let Some(d) = level.entities.experience_orb_mut(id) {
        d.following = following;
    }
    let player = following.filter(|_| !cancelled)?;
    let entity = level.entities.store.get(player)?;
    let at = entity.pos();
    let eye = crate::player_size::player_eye_height(&level.entities, player);
    let delta = Vec3::new(at.x - pos.x, at.y + eye / 2.0 - pos.y, at.z - pos.z);
    let length_sqr = delta.length_sqr();
    let power = 1.0 - length_sqr.sqrt() / 8.0;
    // `delta.normalize().scale(power * power * 0.1)`, in Vanilla's order of operations.
    let pull = delta.normalize() * (power * power * 0.1);
    *v = Vec3::new(v.x + pull.x, v.y + pull.y, v.z + pull.z);
    Some(player)
}

/// `level.getNearestPlayer(orb, 8.0)` of a player in the level that is no spectator and alive.
fn nearest_player(entities: &Entities, pos: Vec3) -> Option<EntityId> {
    let d = MAX_FOLLOW_DIST;
    let area = Aabb::new(
        pos.x - d,
        pos.y - d,
        pos.z - d,
        pos.x + d,
        pos.y + d,
        pos.z + d,
    );
    let mut best: Option<(f64, EntityId)> = None;
    entities.store.for_each_in(&area, true, |id| {
        let Some(player) = entities.player(id) else {
            return;
        };
        // `level.players()` holds no removed (dead after the animation) player.
        if player.unseen() || player.survival.removed {
            return;
        }
        let Some(at) = entities.store.get(id).map(|e| e.pos()) else {
            return;
        };
        let dist = distance_sqr(at, pos);
        if dist < d * d && best.is_none_or(|(b, _)| dist < b) {
            best = Some((dist, id));
        }
    });
    let (_, id) = best?;
    let alive = entities.player(id).is_some_and(|p| p.survival.health > 0.0);
    alive.then_some(id)
}

fn distance_sqr(a: Vec3, b: Vec3) -> f64 {
    let (dx, dy, dz) = (a.x - b.x, a.y - b.y, a.z - b.z);
    dx * dx + dy * dy + dz * dz
}

/// The inventory index of an equipment slot.
fn inventory_index(inv: &PlayerInventory, slot: EquipmentSlot) -> Option<usize> {
    match slot {
        EquipmentSlot::MainHand => Some(inv.selected),
        EquipmentSlot::OffHand => Some(crate::inventory::OFFHAND),
        EquipmentSlot::Feet => Some(36),
        EquipmentSlot::Legs => Some(37),
        EquipmentSlot::Chest => Some(38),
        EquipmentSlot::Head => Some(39),
        EquipmentSlot::Body | EquipmentSlot::Saddle => None,
    }
}

/// `isDamaged`.
fn is_damaged(stack: &ItemStack) -> bool {
    item::is_damageable(stack) && item::damage(stack) > 0
}

/// `ExperienceOrb.repairPlayerItems`: Mending repairs a random damaged item that has an
/// enchantment with `repair_with_xp` in a matching slot, recursively with the experience left;
/// returns the experience that is left for the player.
pub fn repair_player_items(
    inv: &mut PlayerInventory,
    enchanting: &Enchanting,
    amount: i32,
    random: &mut dyn FnMut(i32) -> i32,
) -> i32 {
    repair_player_items_with(
        inv,
        enchanting,
        amount,
        random,
        &mut |_, _, _, repair, _| Some(repair),
    )
}

/// What decides a Mending repair (Bukkit's `PlayerItemMendEvent`): it gets the inventory, the
/// item in it, its slot, the repair and the experience used for it and answers the repair, `None` when
/// cancelled (the experience then goes to the player).
pub type MendFn<'a> =
    dyn FnMut(&PlayerInventory, &ItemStack, EquipmentSlot, i32, i32) -> Option<i32> + 'a;

/// [`repair_player_items`] where `mend` decides each repair.
pub fn repair_player_items_with(
    inv: &mut PlayerInventory,
    enchanting: &Enchanting,
    amount: i32,
    random: &mut dyn FnMut(i32) -> i32,
    mend: &mut MendFn<'_>,
) -> i32 {
    let mut amount = amount;
    loop {
        // `EnchantmentHelper.getRandomItemWith(REPAIR_WITH_XP, player, ItemStack::isDamaged)`.
        let mut candidates: Vec<(usize, EquipmentSlot)> = Vec::new();
        for slot in EquipmentSlot::ALL {
            let Some(index) = inventory_index(inv, slot) else {
                continue;
            };
            let stack = inv.get(index);
            if !is_damaged(stack) {
                continue;
            }
            for (enchantment, _) in item::enchantments(stack) {
                if enchanting
                    .get(enchantment)
                    .is_some_and(|e| e.repairs_with_xp() && e.matches_slot(slot))
                {
                    candidates.push((index, slot));
                }
            }
        }
        if candidates.is_empty() {
            return amount;
        }
        let n = i32::try_from(candidates.len()).unwrap_or(i32::MAX);
        let Some(&(index, slot)) = usize::try_from(random(n))
            .ok()
            .and_then(|i| candidates.get(i))
        else {
            return amount;
        };
        let stack = inv.get(index);
        // `EnchantmentHelper.modifyDurabilityToRepairFromXp`.
        let to_repair = enchanting.durability_to_repair_from_xp(stack, amount);
        let damage = item::damage(stack);
        let repair = to_repair.min(damage);
        let used = if to_repair > 0 {
            repair.saturating_mul(amount) / to_repair
        } else {
            0
        };
        let Some(repair) = mend(inv, stack, slot, repair, used) else {
            return amount;
        };
        let repair = repair.clamp(0, damage);
        if let Some(stack) = inv.get_mut(index) {
            item::set_damage(stack, damage - repair);
        }
        if repair <= 0 || to_repair <= 0 {
            return 0;
        }
        let remaining = amount - repair.saturating_mul(amount) / to_repair;
        if remaining <= 0 {
            return 0;
        }
        amount = remaining;
    }
}

/// `ExperienceOrb.playerTouch` of a player with an empty `takeXpDelay`: one orb of the stack
/// is taken, repairs with Mending and gives the rest as experience points. Returns the points
/// to give (the caller runs `giveExperiencePoints`), `None` if the orb is gone.
pub fn take_one(
    entities: &mut Entities,
    orb: EntityId,
    inv: &mut PlayerInventory,
    enchanting: &Enchanting,
    random: &mut dyn FnMut(i32) -> i32,
    mend: &mut MendFn<'_>,
) -> Option<i32> {
    let value = take(entities, orb)?;
    Some(repair_player_items_with(
        inv, enchanting, value, random, mend,
    ))
}

/// One orb of the stack `orb` is taken: its value, `None` if the orb is gone.
pub fn take(entities: &mut Entities, orb: EntityId) -> Option<i32> {
    let data = entities.experience_orb_mut(orb)?;
    if data.count <= 0 {
        return None;
    }
    data.count -= 1;
    Some(data.value)
}

/// The orbs a player's pickup box touches, in entity order.
pub fn touching(entities: &Entities, reach: &Aabb, out: &mut Vec<EntityId>) {
    out.clear();
    entities.store.for_each_non_player_in(reach, |id| {
        if entities.experience_orb(id).is_some_and(|d| d.count > 0) {
            out.push(id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_split_like_vanilla() {
        let split = |mut amount: i32| {
            let mut out = Vec::new();
            while amount > 0 {
                let v = experience_value(amount);
                amount -= v;
                out.push(v);
            }
            out
        };
        assert_eq!(split(1), vec![1]);
        assert_eq!(split(2), vec![1, 1]);
        assert_eq!(split(10), vec![7, 3]);
        assert_eq!(split(100), vec![73, 17, 7, 3]);
        assert_eq!(split(5000), vec![2477, 2477, 37, 7, 1, 1]);
        assert_eq!(icon(2477), 10);
        assert_eq!(icon(3), 1);
        assert_eq!(icon(2), 0);
    }

    #[test]
    fn awards_merge_into_orbs_of_the_same_group() {
        let seeds = &crate::seeds::Seeds::default();
        let ids = NetworkIds::new();
        let mut entities = Entities::new();
        let mut random = LegacyRandom::new(1);
        let pos = Vec3::new(0.5, 64.0, 0.5);
        // Spawn 40 orbs of value 1: one per merge group (network ids are consecutive).
        for _ in 0..40 {
            spawn(seeds, &mut entities, None, &ids, pos, Vec3::default(), 1);
        }
        let before = entities.all_orbs().count();
        award_in(
            seeds,
            &mut entities,
            None,
            &ids,
            &mut random,
            pos,
            Vec3::default(),
            1,
        );
        assert_eq!(entities.all_orbs().count(), before);
        let total: i32 = entities.all_orbs().map(|(_, d)| d.count).sum();
        assert_eq!(total, 41);
        // Another value never merges.
        award_in(
            seeds,
            &mut entities,
            None,
            &ids,
            &mut random,
            pos,
            Vec3::default(),
            3,
        );
        assert_eq!(entities.all_orbs().count(), before + 1);
    }

    #[test]
    fn mending_repairs_and_returns_the_rest() {
        use hybrid_data::item::ids as items;
        let mending: serde_json::Value = serde_json::from_str(
            r#"{"effects": {"minecraft:repair_with_xp": [{"effect":
                {"type": "minecraft:multiply", "factor": 2.0}}]},
                "slots": ["any"], "max_level": 1}"#,
        )
        .unwrap_or_default();
        let enchanting = Enchanting::load(
            &[("minecraft:mending".to_owned(), mending)],
            &|_| Vec::new(),
            &|_| Vec::new(),
        );
        let mut pick = ItemStack::new(items::DIAMOND_PICKAXE.0, 1);
        pick.set_component(
            hybrid_protocol::components::ids::ENCHANTMENTS,
            hybrid_gamedata::enchant::write(&[(0, 1)]),
        );
        item::set_damage(&mut pick, 10);
        let mut inv = PlayerInventory::default();
        inv.set(0, pick);
        let mut random = |_| 0;
        // 3 experience repair 6 durability and are used up.
        assert_eq!(
            repair_player_items(&mut inv, &enchanting, 3, &mut random),
            0
        );
        assert_eq!(item::damage(inv.get(0)), 4);
        // 5 experience could repair 10: the 4 points of damage take 2, 3 are left.
        assert_eq!(
            repair_player_items(&mut inv, &enchanting, 5, &mut random),
            3
        );
        assert_eq!(item::damage(inv.get(0)), 0);
        // Without Mending everything is left.
        let mut plain = PlayerInventory::default();
        let mut damaged = ItemStack::new(items::DIAMOND_PICKAXE.0, 1);
        item::set_damage(&mut damaged, 10);
        plain.set(0, damaged);
        assert_eq!(
            repair_player_items(&mut plain, &enchanting, 5, &mut random),
            5
        );
    }
}
