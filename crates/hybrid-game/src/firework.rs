//! Firework rockets (`FireworkRocketEntity`, `FireworkRocketItem`): launched from a block
//! (`useOn`), from a crossbow (shot at an angle) or held by a gliding player (attached: they
//! push the glider along its look direction). A rocket flies `10 * (flight + 1) + 0..5 + 0..6`
//! ticks and explodes then (entity event 17, the client draws the stars); rockets with stars
//! hurt the living entities within 5 blocks it can see.
//!
//! Kind specific data ([`MissileData`]): `ints[0]` the lifetime, `ints[1]` the network id of
//! the entity it is attached to plus one, `ints[2]` 1 when shot at an angle, `ints[3]` 1 after
//! a horizontal collision; `target` the attached entity.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, Direction, Vec3};
use hybrid_config::GameMode;
use hybrid_data::entity::ids as entity_ids;
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::codec::Reader;
use hybrid_protocol::packets::play::clientbound::{EntityEvent, SoundSource};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::{EntityFlags, EntityId, NetworkIds, Rotation};

use crate::entity_data::DataWriter;
use crate::item::ItemStack;
use crate::mob::missile::{self, MissileData, MissileKind, MissileTick};
use crate::mob::physics::{self, Blocks};
use crate::output::play_sound;
pub use crate::output::{RocketElsewhere, RocketHurt};
use crate::state::Entities;
use crate::state::context::Env;
use crate::state::damage::DamageSource;
use crate::state::presence::RemotePlayer;
use crate::state::using::Used;

const LIFETIME: usize = 0;
const ATTACHED: usize = 1;
const SHOT_AT_ANGLE: usize = 2;
const HORIZONTAL_COLLISION: usize = 3;

/// The `fireworks` component of a rocket: the flight duration and the number of explosions.
pub fn fireworks(stack: &ItemStack) -> (i32, usize) {
    let id = hybrid_protocol::components::ids::FIREWORKS;
    if let Some(p) = stack.patch() {
        if let Some(v) = p.get(id) {
            let mut r = Reader::new(v);
            let flight = r.varint().unwrap_or(0);
            let count = r.varint().ok().and_then(|n| usize::try_from(n).ok());
            return (flight, count.unwrap_or(0));
        }
        if p.is_removed(id) {
            return (0, 0);
        }
    }
    if crate::item::item_id(stack).name() == names::item::FIREWORK_ROCKET {
        (1, 0)
    } else {
        (0, 0)
    }
}

/// A new rocket at `pos` (`FireworkRocketEntity(level, x, y, z, stack)`): its random draws
/// the start motion and the lifetime. Returns the data, the motion and the random's state.
fn new_rocket(seeds: &crate::seeds::Seeds, stack: &ItemStack) -> (MissileData, Vec3) {
    let mut own = LegacyRandom::new(crate::seeds::new_entity_seed(seeds));
    let (flight, _) = fireworks(stack);
    let x = own.triangle(0.0, 0.002_297);
    let z = own.triangle(0.0, 0.002_297);
    let lifetime = 10 * (1 + flight) + own.next_int_bounded(6) + own.next_int_bounded(7);
    let mut d = MissileData::new(MissileKind::FireworkRocket);
    *d.item = stack.clone();
    d.ints[LIFETIME] = lifetime;
    d.random_state = own.state();
    (d, Vec3::new(x, 0.05, z))
}

/// Spawns a rocket (`Projectile.spawnProjectile`).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn spawn_rocket(
    seeds: &crate::seeds::Seeds,
    ents: &mut Entities,
    network_ids: &NetworkIds,
    owner: Option<EntityId>,
    pos: Vec3,
    stack: &ItemStack,
    attached: Option<EntityId>,
    shot: Option<Vec3>,
) -> EntityId {
    let (mut d, mut velocity) = new_rocket(seeds, stack);
    let uuid = crate::seeds::new_uuid(seeds);
    d.owner = owner;
    d.owner_uuid = owner.and_then(|o| ents.store.get(o)).map(|e| e.uuid());
    if let Some(a) = attached {
        d.target = Some(a);
        d.ints[ATTACHED] = ents
            .store
            .get(a)
            .map_or(0, |e| e.network_id().0.saturating_add(1));
        // A player stays the same object through dimension changes (`ServerPlayer.teleport`).
        if let Some(p) = ents.player(a) {
            d.target_uuid = ents.store.get(a).map(|e| e.uuid());
            d.target_lives = p.connection.presence.lives();
        }
    }
    let mut rot = Rotation::default();
    if let Some(v) = shot {
        d.ints[SHOT_AT_ANGLE] = 1;
        velocity = v;
        let h = (v.x * v.x + v.z * v.z).sqrt();
        {
            rot.y_rot = crate::mob::atan2_deg(v.x, v.z) as f32;
            rot.x_rot = crate::mob::atan2_deg(v.y, h) as f32;
        }
    }
    missile::spawn(ents, network_ids, uuid, pos, velocity, rot, d)
}

/// A crossbow's rocket (`CrossbowItem.createProjectile`, `shootProjectile`): the rocket is made
/// first (its random draws the start motion and lifetime), then `shoot` draws the spread from
/// it and sets the motion. Returns None if the shot is cancelled.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn crossbow_rocket(
    seeds: &crate::seeds::Seeds,
    ents: &mut Entities,
    network_ids: &NetworkIds,
    owner: EntityId,
    pos: Vec3,
    weapon: &ItemStack,
    stack: &ItemStack,
    dir: Vec3,
    power: f32,
    uncertainty: f32,
) -> Option<EntityId> {
    let (mut d, _) = new_rocket(seeds, stack);
    let mut own = LegacyRandom::from_state(d.random_state);
    let (velocity, rot) = crate::mob::projectile::shoot(&mut own, dir, power, uncertainty);
    d.random_state = own.state();
    d.ints[SHOT_AT_ANGLE] = 1;
    d.owner = Some(owner);
    d.owner_uuid = ents.store.get(owner).map(|e| e.uuid());
    let uuid = crate::seeds::new_uuid(seeds);
    if !crate::hook_events::shoot_bow_of(
        ents,
        owner,
        weapon,
        stack,
        (uuid, entity_ids::FIREWORK_ROCKET.name()),
        power,
    ) {
        return None;
    }
    let id = missile::spawn(
        ents,
        network_ids,
        uuid,
        pos,
        velocity,
        Rotation {
            y_head_rot: 0.0,
            ..rot
        },
        d,
    );
    // `shoot`: `needsSync`.
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_flags(EntityFlags::HAS_IMPULSE, true);
    }
    Some(id)
}

/// `FireworkRocketItem.useOn`: a rocket from the clicked point, 0.15 off the face (gliding
/// players use it in the air instead).
pub fn use_on(
    ents: &mut Entities,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    player: EntityId,
    stack: &mut ItemStack,
    face: Direction,
    location: Vec3,
) -> bool {
    let _ = env;
    // A gliding player's click passes on to `use` (the boost).
    if is_fall_flying(ents, player) {
        return false;
    }
    let [dx, dy, dz] = face.normal();
    let pos = Vec3::new(
        location.x + f64::from(dx) * 0.15,
        location.y + f64::from(dy) * 0.15,
        location.z + f64::from(dz) * 0.15,
    );
    spawn_rocket(
        env.seeds,
        ents,
        network_ids,
        Some(player),
        pos,
        stack,
        None,
        None,
    );
    let creative = ents
        .player(player)
        .is_some_and(|p| p.game_mode == GameMode::Creative);
    // `itemStack.shrink(1)` (also in creative: `useOn` restores the count there).
    if !creative {
        stack.shrink(1);
    }
    true
}

/// Attaches a rocket to the living entity `to` as one used while gliding
/// (`attachedToEntity`, Paper's `fireworkBoost`); `false` when `rocket` is no rocket.
pub fn attach(ents: &mut Entities, rocket: EntityId, to: EntityId) -> bool {
    let Some(network) = ents.store.get(to).map(|e| e.network_id().0) else {
        return false;
    };
    let Some(d) = ents
        .missile_mut(rocket)
        .filter(|d| d.kind == MissileKind::FireworkRocket)
    else {
        return false;
    };
    d.target = Some(to);
    d.ints[ATTACHED] = network.saturating_add(1);
    if let Some(mut e) = ents.store.get_mut(rocket) {
        e.mark_data_dirty();
    }
    true
}

/// Paper's `setAttachedTo(null)`: the rocket flies on its own.
pub fn detach(ents: &mut Entities, rocket: EntityId) -> bool {
    let Some(d) = ents
        .missile_mut(rocket)
        .filter(|d| d.kind == MissileKind::FireworkRocket)
    else {
        return false;
    };
    d.target = None;
    d.ints[ATTACHED] = 0;
    if let Some(mut e) = ents.store.get_mut(rocket) {
        e.mark_data_dirty();
    }
    true
}

/// `isFallFlying` (shared flag 7).
pub fn is_fall_flying(ents: &Entities, id: EntityId) -> bool {
    ents.store
        .get(id)
        .is_some_and(|e| e.flags().contains(EntityFlags::FALL_FLYING))
}

/// `FireworkRocketItem.use`: a gliding player's rocket, attached to it.
pub fn use_while_gliding(
    ents: &mut Entities,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    player: EntityId,
    stack: &mut ItemStack,
    hand: Hand,
) -> Used {
    if !is_fall_flying(ents, player) {
        return Used::Pass;
    }
    // `dropAllLeashConnections`: the player's leashed mobs go free.
    if crate::mob::tame::drop_leashes_of(ents, env, player) {
        crate::survival::play_entity_sound(
            env.seeds,
            env.out,
            ents,
            None,
            player,
            names::sound_event::ITEM_LEAD_BREAK,
            SoundSource::Neutral,
            1.0,
            1.0,
        );
    }
    let Some(pos) = ents.store.get(player).map(|e| e.pos()) else {
        return Used::Pass;
    };
    let rocket = spawn_rocket(
        env.seeds,
        ents,
        network_ids,
        Some(player),
        pos,
        stack,
        Some(player),
        None,
    );
    // Paper's `PlayerElytraBoostEvent`: cancelled, the rocket goes again; it may keep the item.
    let mut consume = true;
    if let Some(f) = crate::gameplay_actions::fire(
        ents,
        crate::gameplay_actions::action::ELYTRA_BOOST,
        player,
        |a| {
            a.other_of(ents, Some(rocket))
                .item(stack)
                .cause(u32::from(hand == Hand::OffHand))
                .flags(1)
        },
    ) {
        if f.cancelled {
            ents.despawn(rocket);
            return Used::Pass;
        }
        consume = f.flags & 1 != 0;
    }
    let creative = ents.player_mut(player).is_some_and(|p| {
        p.stats.award(
            crate::stats::Stat::of(crate::stats::StatType::Used, stack.item),
            1,
        );
        p.game_mode == GameMode::Creative
    });
    if !creative && consume {
        stack.shrink(1);
    }
    Used::Success
}

/// `Entity.calculateViewVector(xRot, yRot)`.
pub fn view_vector(x_rot: f32, y_rot: f32) -> Vec3 {
    let rad = crate::mob::DEG_TO_RAD;
    let (rx, ry) = (x_rot * rad, -y_rot * rad);
    let cos = |a: f32| hybrid_base::math::cos(f64::from(a));
    let sin = |a: f32| hybrid_base::math::sin(f64::from(a));
    let (y_cos, y_sin, x_cos, x_sin) = (cos(ry), sin(ry), cos(rx), sin(rx));
    Vec3::new(
        f64::from(y_sin * x_cos),
        f64::from(-x_sin),
        f64::from(y_cos * x_cos),
    )
}

/// `getHandHoldingItemAngle(FIREWORK_ROCKET)` of a player.
pub(crate) fn hand_angle(ents: &Entities, player: EntityId) -> Vec3 {
    let Some(p) = ents.player(player) else {
        return Vec3::ZERO;
    };
    let Some(e) = ents.store.get(player) else {
        return Vec3::ZERO;
    };
    let is_rocket = |s: &ItemStack| {
        !s.is_empty() && crate::item::item_id(s).name() == names::item::FIREWORK_ROCKET
    };
    let only_off = is_rocket(&p.inventory.offhand) && !is_rocket(p.inventory.selected_item());
    let right = (p.client.main_hand == crate::state::player::MainHand::Right) != only_off;
    let y = e.rot().y_rot + if right { 80.0 } else { -80.0 };
    view_vector(0.0, y) * 0.5
}

/// `FireworkRocketEntity.tick`.
pub fn tick(t: &mut MissileTick<'_, '_>) {
    let Some(d) = t.ents.missile(t.id).cloned() else {
        return;
    };
    let Some(e) = t.core() else {
        return;
    };
    let (pos, mut v, aabb, rot) = (e.pos(), e.velocity(), e.aabb(), e.rot());
    // `Projectile.tick`: `checkLeftOwner`.
    let left = d.left_owner || {
        let area = aabb.expand_towards(v.x, v.y, v.z).inflate(1.0, 1.0, 1.0);
        let left = crate::mob::projectile::outside_owner_range(t.ents, d.owner, &area);
        if let Some(m) = t.data() {
            m.left_owner = left;
        }
        left
    };
    let mut new_pos = pos;
    let hit;
    if d.ints[ATTACHED] != 0 {
        let followed = match attached_to(t.ents, &d) {
            Attached::Here(a) => {
                if d.target != Some(a)
                    && let Some(m) = t.data()
                {
                    m.target = Some(a);
                }
                follow_here(t, a)
            }
            Attached::Away(r) => Some(follow_away(t, &d, &r)),
            Attached::Gone => None,
        };
        if let Some((at, motion)) = followed {
            (new_pos, v) = (at, motion);
            if let Some(mut e) = t.ents.store.get_mut(t.id) {
                e.set_pos(new_pos);
                e.set_velocity(v);
            }
        }
        hit = find_hit(t, &d, new_pos, v, left);
    } else {
        if d.ints[SHOT_AT_ANGLE] == 0 {
            let h = if d.ints[HORIZONTAL_COLLISION] != 0 {
                1.0
            } else {
                1.15
            };
            v = Vec3::new(v.x * h, v.y + 0.04, v.z * h);
        }
        hit = find_hit(t, &d, pos, v, left);
        // `move(SELF, movement)` with block collisions, then the motion stays.
        let mut scratch = Vec::new();
        let moved = physics::collide(t.level as &dyn Blocks, aabb, v, 0.0, false, &mut scratch);
        new_pos = pos + moved;
        // `applyEffectsFromBlocks`.
        crate::mob::projectile::inside_blocks(t.level, t.cx, t.id, aabb, pos, new_pos);
        let horizontal = (moved.x - v.x).abs() > 1.0e-7 || (moved.z - v.z).abs() > 1.0e-7;
        if let Some(m) = t.data() {
            m.ints[HORIZONTAL_COLLISION] = i32::from(horizontal);
        }
        if let Some(mut e) = t.ents.store.get_mut(t.id) {
            e.set_pos(new_pos);
            e.set_velocity(v);
            e.set_flags(EntityFlags::ON_GROUND, moved.y != v.y && v.y < 0.0);
        }
    }
    let mut exploded = false;
    let data = t.level.game_data();
    // `hitTargetOrDeflectSelf`: a breeze turns the rocket back (once in a row) instead.
    if let Hit::Entity(target, _) = hit
        && missile::deflects(data, t.ents, target, entity_ids::FIREWORK_ROCKET)
    {
        if d.last_deflected != Some(target) {
            let mut own = hybrid_base::random::LegacyRandom::from_state(d.random_state);
            let (rv, rrot) = missile::reverse(t.ents, t.env, target, v, rot, &mut own);
            v = rv;
            if let Some(mut e) = t.ents.store.get_mut(t.id) {
                e.set_velocity(v);
                e.set_rot(rrot);
            }
            if let Some(m) = t.data() {
                m.last_deflected = Some(target);
                m.random_state = own.state();
            }
        }
    } else {
        match hit {
            Hit::Entity(target, at) => {
                // `Projectile.onHit`: a `#redirectable_projectile` flies off, `onHitEntity`
                // explodes, then `PROJECTILE_LAND`.
                crate::mob::attack::aim_deflect(t.ents, target, d.owner, d.owner);
                explode(t, &d);
                exploded = true;
                missile::land_event(t.env.out, t.level, t.id, d.owner, None, at);
            }
            Hit::Block(block, at) => {
                // `onHitBlock`: `entityInside` of the block, the explosion with stars, then
                // `onProjectileHit` (target blocks, bells) and `PROJECTILE_LAND`.
                t.cx.actions
                    .push(crate::mob::WorldAction::EntityInside(block, t.id));
                if fireworks(&d.item).1 > 0 {
                    explode(t, &d);
                    exploded = true;
                }
                missile::hit_block(t.level, t.cx, t.id, block, at);
                missile::land_event(t.env.out, t.level, t.id, d.owner, Some(block), at);
            }
            Hit::Miss => {}
        }
    }
    // `updateRotation`.
    let h = (v.x * v.x + v.z * v.z).sqrt();
    let new_rot = Rotation {
        y_rot: crate::mob::projectile::lerp_rotation(
            rot.y_rot,
            crate::mob::atan2_deg(v.x, v.z) as f32,
        ),
        x_rot: crate::mob::projectile::lerp_rotation(
            rot.x_rot,
            crate::mob::atan2_deg(v.y, h) as f32,
        ),
        y_head_rot: 0.0,
    };
    if let Some(mut e) = t.ents.store.get_mut(t.id) {
        e.set_rot(new_rot);
    }
    // `life == 0` before this tick's increment: the launch sound.
    if d.life == 1 {
        let at = t.core().map_or(new_pos, |e| e.pos());
        play_sound(
            t.env.out,
            None,
            at,
            names::sound_event::ENTITY_FIREWORK_ROCKET_LAUNCH,
            SoundSource::Ambient,
            3.0,
            1.0,
            crate::output::sound_seed(&t.level.seeds),
        );
    }
    if !exploded && d.life > d.ints[LIFETIME] {
        explode(t, &d);
    }
}

/// The entity a rocket is attached to (`attachedToEntity`).
enum Attached {
    /// In this world.
    Here(EntityId),
    /// A player in another world: `ServerPlayer.teleport` keeps the player object the
    /// rocket holds. As its world published it before this tick.
    Away(RemotePlayer),
    /// None, or one that is gone: a respawn or a new login is a new player object.
    Gone,
}

/// Where the entity of an attached rocket is now: the entity it was attached to while it
/// lives here, else the same player object (UUID, network id and respawns) here or in
/// another world.
fn attached_to(ents: &Entities, d: &MissileData) -> Attached {
    if let Some(a) = d.target.filter(|&a| ents.store.contains(a)) {
        return Attached::Here(a);
    }
    let Some(uuid) = d.target_uuid else {
        return Attached::Gone;
    };
    let network_id = d.ints[ATTACHED].wrapping_sub(1);
    if let Some(id) = ents.player_by_uuid(uuid) {
        let same = ents
            .store
            .get(id)
            .is_some_and(|e| e.network_id().0 == network_id)
            && ents
                .player(id)
                .is_some_and(|p| p.connection.presence.lives() == d.target_lives);
        return if same {
            Attached::Here(id)
        } else {
            Attached::Gone
        };
    }
    match ents.elsewhere.find(uuid) {
        Some(r) if r.network_id == network_id && r.lives == d.target_lives => Attached::Away(r),
        _ => Attached::Gone,
    }
}

/// The boost a gliding player gets from an attached rocket: its motion `movement` pulled
/// towards 1.5 times its look direction.
fn boosted(movement: Vec3, look: Vec3) -> Vec3 {
    movement
        + Vec3::new(
            look.x * 0.1 + (look.x * 1.5 - movement.x) * 0.5,
            look.y * 0.1 + (look.y * 1.5 - movement.y) * 0.5,
            look.z * 0.1 + (look.z * 1.5 - movement.z) * 0.5,
        )
}

/// The attached branch of `FireworkRocketEntity.tick` for an entity here: a gliding one gets
/// the boost; the rocket's new position (at its hand) and motion.
fn follow_here(t: &mut MissileTick<'_, '_>, a: EntityId) -> Option<(Vec3, Vec3)> {
    let hand = if is_fall_flying(t.ents, a) {
        let (look, movement) = {
            let ae = t.ents.store.get(a);
            let r = ae
                .as_ref()
                .map_or(Rotation::default(), hybrid_world::entity::EntityRef::rot);
            (
                view_vector(r.x_rot, r.y_rot),
                ae.map_or(Vec3::ZERO, |e| e.velocity()),
            )
        };
        if let Some(mut ae) = t.ents.store.get_mut(a) {
            ae.set_velocity(boosted(movement, look));
        }
        hand_angle(t.ents, a)
    } else {
        Vec3::ZERO
    };
    t.ents
        .store
        .get(a)
        .map(|ae| (ae.pos() + hand, ae.velocity()))
}

/// The attached branch for a player in another world: the rocket stays here and takes the
/// player's coordinates; the boost goes to the player's world.
fn follow_away(t: &mut MissileTick<'_, '_>, d: &MissileData, r: &RemotePlayer) -> (Vec3, Vec3) {
    let mut motion = r.velocity;
    if r.fall_flying {
        motion = boosted(r.velocity, view_vector(r.rot.1, r.rot.0));
        if let Some(to) = elsewhere(d, None) {
            t.env.out.push(crate::output::Effect::RocketElsewhere(to));
        }
    }
    (r.pos + r.rocket_hand, motion)
}

/// A rocket's boost (`hurt` none) or damage for the player it is attached to in another world.
fn elsewhere(d: &MissileData, hurt: Option<RocketHurt>) -> Option<RocketElsewhere> {
    Some(RocketElsewhere {
        player: d.target_uuid?,
        network_id: d.ints[ATTACHED].wrapping_sub(1),
        lives: d.target_lives,
        hurt,
    })
}

/// The player a [`RocketElsewhere`] is for, here: while it is still the same player object.
pub fn rocket_target(ents: &Entities, r: &RocketElsewhere) -> Option<EntityId> {
    let id = ents.player_by_uuid(r.player)?;
    let same = ents
        .store
        .get(id)
        .is_some_and(|e| e.network_id().0 == r.network_id)
        && ents
            .player(id)
            .is_some_and(|p| p.connection.presence.lives() == r.lives);
    same.then_some(id)
}

/// The boost of a rocket in another world for the player `id` here, while it glides.
pub fn boost_from_elsewhere(ents: &mut Entities, id: EntityId) {
    if !is_fall_flying(ents, id) {
        return;
    }
    let Some(v) = ents.store.get(id).map(|e| {
        let r = e.rot();
        boosted(e.velocity(), view_vector(r.x_rot, r.y_rot))
    }) else {
        return;
    };
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_velocity(v);
    }
}

/// `damageSources().fireworks(rocket, owner)` here for a rocket in another world: its owner
/// when it is here, at the rocket's position.
pub fn source_from_elsewhere(
    ents: &Entities,
    kind: crate::state::damage::DamageKind,
    hurt: &RocketHurt,
) -> DamageSource {
    let mut source = DamageSource::of(kind);
    source.cause = hurt.owner.and_then(|u| ents.store.by_uuid(u));
    source.position = Some(hurt.pos);
    if let Some(m) = source.cause.and_then(|c| ents.mob(c)) {
        source.cause_is_mob = true;
        source.cause_name = Some(m.kind.translation_key());
    }
    source
}

/// What a rocket hits on its way.
enum Hit {
    Miss,
    /// The entity and the hit location.
    Entity(EntityId, Vec3),
    /// The block and the hit location.
    Block(hybrid_base::BlockPos, Vec3),
}

/// `ProjectileUtil.getHitResultOnMoveVector(this, canHitEntity)`: the first block on the way,
/// then the closest entity before it.
fn find_hit(t: &mut MissileTick<'_, '_>, d: &MissileData, pos: Vec3, v: Vec3, left: bool) -> Hit {
    let to = pos + v;
    let block_hit = physics::clip(t.level as &dyn Blocks, pos, to);
    let end = block_hit.map_or(to, |(_, p)| p);
    let Some(aabb) = t.core().map(|e| e.aabb()) else {
        return Hit::Miss;
    };
    let m = missile::margin(d.life);
    let area = aabb.expand_towards(v.x, v.y, v.z).inflate(1.0, 1.0, 1.0);
    let mut candidates = std::mem::take(&mut t.cx.ids);
    candidates.clear();
    let id = t.id;
    t.ents.store.for_each_in(&area, false, |other| {
        if other != id {
            candidates.push(other);
        }
    });
    let mut best: Option<(EntityId, f64, Vec3)> = None;
    for &other in &candidates {
        if !crate::mob::projectile::can_hit_entity(t.ents, other, d.owner, left) {
            continue;
        }
        let Some(oe) = t.ents.store.get(other) else {
            continue;
        };
        let grown = oe.aabb().inflate(m, m, m);
        if let Some(f) = crate::mob::projectile::segment_box(pos, end, &grown) {
            let dist = f * (end - pos).length();
            if best.is_none_or(|(_, b, _)| dist < b) {
                best = Some((other, dist, pos + (end - pos) * f));
            }
        }
    }
    t.cx.ids = candidates;
    match (best, block_hit) {
        (Some((target, _, at)), _) => Hit::Entity(target, at),
        (None, Some((block, at))) => Hit::Block(block, at),
        (None, None) => Hit::Miss,
    }
}

/// Paper's `Projectile.hitEntity` of a rocket: `onHitEntity` on `target` (it explodes), then
/// `PROJECTILE_LAND` at `at`; false for another kind.
pub(crate) fn forced_hit(t: &mut MissileTick<'_, '_>, target: EntityId, at: Vec3) -> bool {
    let Some(d) = t
        .ents
        .missile(t.id)
        .filter(|d| d.kind == MissileKind::FireworkRocket)
        .cloned()
    else {
        return false;
    };
    crate::mob::attack::aim_deflect(t.ents, target, d.owner, d.owner);
    explode(t, &d);
    missile::land_event(t.env.out, t.level, t.id, d.owner, None, at);
    true
}

/// `explode`: entity event 17 (the stars on the clients), the damage, gone.
fn explode(t: &mut MissileTick<'_, '_>, d: &MissileData) {
    // Bukkit's `FireworkExplodeEvent`: cancelled, the rocket goes without stars or damage.
    if !crate::gameplay_actions::allowed(
        t.ents,
        crate::gameplay_actions::action::FIREWORK_EXPLODE,
        t.id,
        |a| a,
    ) {
        if let Some(m) = t.data() {
            m.removed = true;
        }
        return;
    }
    if let Some(e) = t.ents.store.get(t.id) {
        let network_id = e.network_id().0;
        let id = t.id;
        // The rocket is discarded right after: the packet goes where it was.
        t.env.out.push(crate::output::Effect::TrackingAt {
            entity: id,
            pos: e.pos(),
            packet: hybrid_protocol::SharedPacket::of(&EntityEvent {
                entity_id: network_id,
                event: 17,
            }),
        });
    }
    // `gameEvent(EXPLODE, owner)`.
    if let Some(pos) = t.core().map(|e| e.pos()) {
        crate::output::game_event(
            t.env.out,
            crate::game_events::events().explode,
            pos,
            d.owner,
        );
    }
    deal_explosion_damage(t, d);
    if let Some(m) = t.data() {
        m.removed = true;
    }
}

/// `damageSources().fireworks(rocket, owner)`.
fn fireworks_source(t: &MissileTick<'_, '_>, owner: Option<EntityId>) -> DamageSource {
    let mut source = DamageSource::of(t.env.types.fireworks);
    source.direct = Some(t.id);
    source.cause = owner.filter(|o| t.ents.store.get(*o).is_some());
    source.position = t.core().map(|e| e.pos());
    if let Some(m) = source.cause.and_then(|c| t.ents.mob(c)) {
        source.cause_is_mob = true;
        source.cause_name = Some(m.kind.translation_key());
    }
    source
}

/// `dealExplosionDamage`: rockets with stars hurt the entity they are attached to by
/// `5 + 2 * stars` and the living entities within 5 blocks the rocket sees (their feet or
/// their middle) by that much scaled with the distance.
fn deal_explosion_damage(t: &mut MissileTick<'_, '_>, d: &MissileData) {
    let stars = fireworks(&d.item).1;
    if stars == 0 {
        return;
    }
    let damage = 5.0 + stars as f32 * 2.0;
    let mut attached = None;
    if d.ints[ATTACHED] != 0 {
        match attached_to(t.ents, d) {
            Attached::Here(a) => {
                attached = Some(a);
                let source = fireworks_source(t, d.owner);
                crate::mob::combat::hurt(t.level, t.ents, t.env, t.cx, a, source, damage);
            }
            Attached::Away(_) => {
                let hurt = RocketHurt {
                    amount: damage,
                    pos: t.core().map_or(Vec3::ZERO, |e| e.pos()),
                    owner: d.owner_uuid,
                };
                if let Some(to) = elsewhere(d, Some(hurt)) {
                    t.env.out.push(crate::output::Effect::RocketElsewhere(to));
                }
            }
            Attached::Gone => {}
        }
    }
    let Some((pos, aabb)) = t.core().map(|e| (e.pos(), e.aabb())) else {
        return;
    };
    let area: Aabb = aabb.inflate(5.0, 5.0, 5.0);
    let mut targets = Vec::new();
    t.ents
        .store
        .for_each_in(&area, false, |id| targets.push(id));
    for target in targets {
        if Some(target) == attached || !is_living(t.ents, target) {
            continue;
        }
        let Some(te) = t.ents.store.get(target) else {
            continue;
        };
        let (tp, height) = (te.pos(), f64::from(te.dims().height));
        if pos.distance_to_sqr(tp) > 25.0 {
            continue;
        }
        let sees = (0..2).any(|step| {
            let to = Vec3::new(tp.x, tp.y + height * 0.5 * f64::from(step), tp.z);
            physics::clip(t.level as &dyn Blocks, pos, to).is_none()
        });
        if !sees {
            continue;
        }
        let amount = damage * ((5.0 - pos.distance_to_sqr(tp).sqrt()) / 5.0).sqrt() as f32;
        let source = fireworks_source(t, d.owner);
        crate::mob::combat::hurt(t.level, t.ents, t.env, t.cx, target, source, amount);
    }
}

/// A living entity (`getEntitiesOfClass(LivingEntity.class)`).
fn is_living(ents: &Entities, id: EntityId) -> bool {
    ents.mob(id).is_some() || ents.player(id).is_some()
}

/// The rocket's NBT (`Life`, `LifeTime`, `FireworksItem`, `ShotAtAngle`).
pub fn save(d: &MissileData, out: &mut Compound) {
    out.insert("Life", d.life);
    out.insert("LifeTime", d.ints[LIFETIME]);
    out.insert(
        "FireworksItem",
        Tag::Compound(hybrid_item::item_nbt::stack_to_nbt(&d.item)),
    );
    out.insert("ShotAtAngle", d.ints[SHOT_AT_ANGLE] != 0);
}

/// Reads [`save`]'s fields.
pub fn load(d: &mut MissileData, tag: &Compound) {
    let int = |k: &str| match tag.get(k) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    };
    d.life = int("Life");
    d.ints[LIFETIME] = int("LifeTime");
    *d.item = match tag.get("FireworksItem") {
        Some(Tag::Compound(c)) => hybrid_item::item_nbt::stack_from_nbt(c),
        _ => crate::mob::equipment::stack(names::entity_type::FIREWORK_ROCKET),
    };
    d.ints[SHOT_AT_ANGLE] = i32::from(tag.get_bool_or("ShotAtAngle", false));
}

/// The synched data: the rocket item (8), the attached entity (9), shot at an angle (10).
pub fn encode(w: &mut DataWriter<'_>, d: &MissileData) {
    w.stack(8, &d.item);
    let attached = d.ints[ATTACHED];
    w.raw(
        9,
        crate::entity_data::serializer::OPTIONAL_UNSIGNED_INT,
        attached == 0,
        |o| hybrid_protocol::codec::write_varint(o, attached),
    );
    w.boolean(10, d.ints[SHOT_AT_ANGLE] != 0, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Level;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The attached player in another world as its world published it, with the respawns.
    struct Away {
        uuid: u128,
        network_id: i32,
        lives: AtomicU32,
    }

    impl crate::presence::PlayersElsewhere for Away {
        fn find(&self, uuid: u128) -> Option<RemotePlayer> {
            (uuid == self.uuid).then(|| RemotePlayer {
                eye: Vec3::new(100.0, 71.62, 100.0),
                pos: Vec3::new(100.0, 70.0, 100.0),
                rot: (0.0, 0.0),
                alive: true,
                spectator: false,
                world: 1,
                velocity: Vec3::new(1.0, 0.0, 0.0),
                fall_flying: true,
                rocket_hand: Vec3::new(0.5, 0.0, 0.0),
                network_id: self.network_id,
                lives: self.lives.load(Ordering::Relaxed),
            })
        }
    }

    /// `FireworkRocketEntity.tick` holds the attached `ServerPlayer`, which a dimension change
    /// keeps: the rocket stays in its world at the player's coordinates and boosts the player
    /// in the other world. A respawn is a new player object the rocket no longer follows.
    #[test]
    fn attached_rocket_follows_its_player_into_another_world() {
        let mut level = crate::level::tests::flat_level();
        let at = Vec3::new(0.5, -60.0, 0.5);
        let player = crate::block::spawner_tests::add_player(&mut level, at, GameMode::Survival);
        let network_ids = Arc::clone(level.network_ids_arc());
        let stack = crate::mob::equipment::stack("minecraft:firework_rocket");
        let rocket = spawn_rocket(
            &level.seeds,
            &mut level.entities,
            &network_ids,
            Some(player),
            at,
            &stack,
            Some(player),
            None,
        );
        let (uuid, network_id) = level
            .entities
            .store
            .get(player)
            .map(|e| (e.uuid(), e.network_id().0))
            .expect("player");
        assert!(level.entities.despawn_player(player).is_some());
        let away = Arc::new(Away {
            uuid,
            network_id,
            lives: AtomicU32::new(0),
        });
        level.entities.elsewhere = crate::presence::Elsewhere(Some(away.clone()));
        let tick = |level: &mut Level| {
            crate::level::mob_env::with_mob_env(level, |level, ents, env, cx| {
                crate::mob::missile::tick(level, ents, env, cx, rocket);
                env.out
                    .iter()
                    .filter(|e| matches!(e, crate::output::Effect::RocketElsewhere(_)))
                    .count()
            })
        };
        let rocket_at = |level: &Level| {
            let e = level.entities.store.get(rocket).expect("rocket");
            (e.pos(), e.velocity())
        };
        assert_eq!(tick(&mut level), 1, "the boost goes to the player's world");
        let boost = boosted(Vec3::new(1.0, 0.0, 0.0), view_vector(0.0, 0.0));
        assert_eq!(rocket_at(&level), (Vec3::new(100.5, 70.0, 100.0), boost));
        away.lives.store(1, Ordering::Relaxed);
        assert_eq!(tick(&mut level), 0, "a respawned player is another object");
        assert_eq!(rocket_at(&level).0, Vec3::new(100.5, 70.0, 100.0));
    }
}
