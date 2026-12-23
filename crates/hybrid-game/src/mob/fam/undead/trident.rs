//! Thrown tridents (`ThrownTrident`, `AbstractArrow` flight) as the drowned throw them.
//!
//! The missile fields: `ints[0]` the ticks in the ground (despawn), `ints[1]` the block state
//! it sticks in plus one, `ints[2]` bit 0 dealt damage, bit 1 returning (no physics), the
//! bits above the ticks in the ground of `inGroundTime`, `ints[3]` the loyalty level.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ExperienceOrbActions, Game};
use hybrid_data::names;

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityFlags, EntityId, Rotation};

use crate::entity_data::DataWriter;
use crate::item::ItemStack;
use crate::mob::missile::{MissileData, MissileKind, MissileTick};
use crate::mob::physics::{self, Blocks};
use crate::mob::projectile::{lerp_rotation, segment_box, shoot};
use crate::mob::{Tick, atan2_deg, combat};
use crate::output::play_sound;

const DEALT: i32 = 1;
pub(crate) const RETURNING: i32 = 2;

/// Throws a trident from `start` along `dir` (`spawnProjectileUsingShoot` with power 1.6).
pub fn throw(t: &mut Tick<'_, '_>, start: Vec3, dir: Vec3, item: ItemStack, uncertainty: f32) {
    let mut own = crate::mob::missile::new_projectile_random(&t.level.seeds);
    let (velocity, rot) = shoot(&mut own, dir, 1.6, uncertainty);
    let mut d = MissileData::new(MissileKind::Trident);
    d.ints[3] = loyalty(&t.level.seeds, t.level.game_data(), &item);
    d.foil = has_foil(&item);
    *d.item = item;
    d.random_state = own.state();
    crate::mob::missile::spawn_shot(t, start, velocity, rot, d);
}

/// `ItemStack.hasFoil`: the glint override, else whether it is enchanted.
pub fn has_foil(item: &ItemStack) -> bool {
    use hybrid_protocol::components::ids::ENCHANTMENT_GLINT_OVERRIDE;
    match hybrid_item::item_nbt::effective_component(item, ENCHANTMENT_GLINT_OVERRIDE) {
        Some(v) => v.first().is_some_and(|&b| b != 0),
        None => !crate::item::enchantments(item).is_empty(),
    }
}

/// The return acceleration of a trident (`getTridentReturnToOwnerAcceleration`: Loyalty).
pub fn loyalty(
    seeds: &crate::seeds::Seeds,
    data: Option<&hybrid_gamedata::GameData>,
    item: &ItemStack,
) -> i32 {
    let combat = crate::mob::attack::combat_data(data);
    let enchants = &combat.enchants;
    Game::with_entity_random(seeds, |r| {
        enchants.trident_return_acceleration(data, item, r)
    })
    .clamp(0, 127)
}

fn in_ground_time(d: &MissileData) -> i32 {
    d.ints[2] >> 2
}

fn set_in_ground_time(d: &mut MissileData, v: i32) {
    d.ints[2] = (d.ints[2] & 3) | (v.max(0) << 2);
}

fn sound(t: &mut MissileTick<'_, '_>, pos: Vec3, s: &str, volume: f32, pitch: f32) {
    let seed = crate::output::sound_seed(&t.level.seeds);
    play_sound(
        t.env.out,
        None,
        pos,
        s,
        SoundSource::Neutral,
        volume,
        pitch,
        seed,
    );
}

/// The owner a loyal trident returns to (`getOwner()`): whether it is alive (and no
/// spectator), its eyes, its width and whether it is a player.
fn returns_to(
    t: &MissileTick<'_, '_>,
    d: &MissileData,
    owner: Option<EntityId>,
) -> Option<(bool, Vec3, f64, bool)> {
    match owner {
        Some(o) => t.ents.store.get(o).map(|oe| {
            // `isAcceptibleReturnOwner`: alive, and no spectator.
            let alive = t.ents.mob(o).is_some_and(crate::state::MobData::is_alive)
                || t.ents
                    .player(o)
                    .is_some_and(|p| !p.survival.is_dead_or_dying() && !p.unseen());
            let eye_height = crate::mob::missile::eye_height(t.ents, o);
            let eye = Vec3::new(oe.pos().x, oe.pos().y + eye_height, oe.pos().z);
            let player = t.ents.player(o).is_some();
            (alive, eye, f64::from(oe.dims().width), player)
        }),
        None => d
            .owner_uuid
            .and_then(|u| t.ents.elsewhere.find(u))
            .map(|r| (r.alive && !r.spectator, r.eye, 0.0, true)),
    }
}

/// `spawnAtLocation(getPickupItem(), 0.1)` of a trident whose owner is gone.
fn drop_pickup_item(t: &mut MissileTick<'_, '_>, d: &MissileData, pos: Vec3) {
    let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(&t.level.seeds);
    t.env.out.push(crate::output::Effect::DropItem {
        dropper: None,
        random: item_random,
        uuid,
        pos: Vec3::new(pos.x, pos.y + 0.1, pos.z),
        velocity,
        y_rot,
        pickup_delay: 10,
        stack: d.item.clone(),
    });
}

/// A trident in the ground: falls out when its block changed, else counts the ticks in the
/// ground and despawns. The new velocity.
fn tick_in_ground(
    t: &mut MissileTick<'_, '_>,
    d: &mut MissileData,
    own: &mut hybrid_base::random::LegacyRandom,
    (pos, state): (Vec3, BlockState),
    loyalty: i32,
    mut velocity: Vec3,
) -> Vec3 {
    let last = u16::try_from(d.ints[1] - 1).ok().map(BlockState);
    let probe = Aabb::new(pos.x, pos.y, pos.z, pos.x, pos.y, pos.z).inflate(0.06, 0.06, 0.06);
    if last != Some(state) && physics::no_collision(&t.level.view(), &probe, &mut t.cx.boxes) {
        d.in_ground = false;
        let r = own;
        velocity = velocity.multiply(
            f64::from(r.next_float() * 0.2),
            f64::from(r.next_float() * 0.2),
            f64::from(r.next_float() * 0.2),
        );
        d.ints[0] = 0;
    } else {
        let ticks = in_ground_time(d) + 1;
        set_in_ground_time(d, ticks);
        // `tickDespawn`: tridents that return to their owner stay.
        if d.pickup != 1 || loyalty <= 0 {
            d.ints[0] += 1;
            if d.ints[0] >= 1200 {
                d.removed = true;
            }
        }
    }
    velocity
}

/// A trident flying with `velocity` hits the block at `hit_pos` at `at`
/// (`AbstractArrow.onHitBlock`) and sticks in it; its new position.
fn hit_block(
    t: &mut MissileTick<'_, '_>,
    d: &mut MissileData,
    own: &mut hybrid_base::random::LegacyRandom,
    (hit_pos, at): (BlockPos, Vec3),
    velocity: Vec3,
) -> Vec3 {
    let id = t.id;
    let sign = |v: f64| {
        if v > 0.0 {
            1.0
        } else if v < 0.0 {
            -1.0
        } else {
            0.0
        }
    };
    let offset =
        Vec3::new(sign(velocity.x), sign(velocity.y), sign(velocity.z)) * f64::from(0.05_f32);
    let pos = at - offset;
    let speed = velocity.length();
    d.ints[1] = i32::from(t.level.block(hit_pos).0) + 1;
    crate::mob::missile::hit_block_at_speed(t.level, t.cx, id, hit_pos, at, speed);
    // `AbstractArrow.onHitBlock`: the enchantment effects, the hit ground sound
    // (`entity.arrow.hit` from the second landing on), the shake.
    hit_block_effects(t, d, hit_pos, at);
    d.in_ground = true;
    let pitch = 1.2 / (own.next_float() * 0.2 + 0.9);
    let ground_sound = if d.arrow_hit_sound {
        names::sound_event::ENTITY_ARROW_HIT
    } else {
        names::sound_event::ITEM_TRIDENT_HIT_GROUND
    };
    sound(t, pos, ground_sound, 1.0, pitch);
    d.shake = 7;
    d.arrow_hit_sound = true;
    crate::mob::missile::land_event(t.env.out, t.level, id, d.owner, Some(hit_pos), at);
    pos
}

/// The pitch and yaw a flying trident turns to along `movement`; a returning trident comes
/// back handle first.
fn flight_rotation(movement: Vec3, returning: bool) -> (f32, f32) {
    let y_rot = if returning {
        atan2_deg(-movement.x, -movement.z)
    } else {
        atan2_deg(movement.x, movement.z)
    } as f32;
    let hd = (movement.x * movement.x + movement.z * movement.z).sqrt();
    (atan2_deg(movement.y, hd) as f32, y_rot)
}

/// `ThrownTrident.tick` with `AbstractArrow.tick`. The trident's own random (`random_state`)
/// draws the factors of a fall out of the ground, the turn after it hit an entity and the
/// pitch of the hit ground sound; everything else draws from the level random.
pub fn tick(t: &mut MissileTick<'_, '_>) {
    let id = t.id;
    let Some(mut d) = t.ents.missile(id).cloned() else {
        return;
    };
    if d.kind != MissileKind::Trident {
        return;
    }
    let was_in_ground = d.in_ground;
    let was_returning = d.ints[2] & RETURNING != 0;
    let mut own = hybrid_base::random::LegacyRandom::from_state(d.random_state);
    let Some(e) = t.ents.store.get(id) else {
        return;
    };
    let mut pos = e.pos();
    let start = pos;
    let mut velocity = e.velocity();
    let mut rot = e.rot();
    let aabb = e.aabb();
    let no_gravity = e.flags().contains(EntityFlags::NO_GRAVITY);
    if in_ground_time(&d) > 4 {
        d.ints[2] |= DEALT;
    }
    // Loyalty: return to the owner once it hit something.
    let loyalty = d.ints[3];
    let owner = d.owner.filter(|&o| t.ents.store.contains(o));
    // `getOwner()`: the owner here, else a player owner in another world
    // (`getPlayerInAnyDimension`).
    let returns_to = returns_to(t, &d, owner);
    if loyalty > 0
        && d.ints[2] & (DEALT | RETURNING) != 0
        && let Some((alive, eye, width, player)) = returns_to
    {
        if !alive {
            if d.pickup == 1 {
                drop_pickup_item(t, &d, pos);
            }
            d.removed = true;
        } else if !player && pos.distance_to_sqr(eye).sqrt() < width + 1.0 {
            d.removed = true;
        } else {
            if d.ints[2] & RETURNING == 0 {
                sound(t, pos, names::sound_event::ITEM_TRIDENT_RETURN, 10.0, 1.0);
            }
            d.ints[2] |= RETURNING;
            let v = eye - pos;
            pos.y += v.y * 0.015 * f64::from(loyalty);
            velocity = velocity * 0.95 + v.normalize() * (0.05 * f64::from(loyalty));
        }
        if d.removed {
            if let Some(m) = t.ents.missile_mut(id) {
                *m = d;
            }
            return;
        }
    }
    let no_physics = d.ints[2] & RETURNING != 0;
    let block_pos = BlockPos::containing(pos.x, pos.y, pos.z);
    let state = t.level.block(block_pos);
    if !no_physics && !state.is_air() && inside_shape(state, block_pos, pos) {
        velocity = Vec3::ZERO;
        d.in_ground = true;
    }
    d.shake = d.shake.saturating_sub(1);
    let rests = d.in_ground && !no_physics;
    if rests {
        velocity = tick_in_ground(t, &mut d, &mut own, (pos, state), loyalty, velocity);
    } else {
        set_in_ground_time(&mut d, 0);
        // The step and the rotation use the motion from the start of the tick; in water
        // (`isInWater` of the last `baseTick`: never in the first tick) the inertia comes
        // before the step, else after it.
        let movement = velocity;
        let in_water = d.fluids.in_water;
        if in_water {
            velocity = velocity * f64::from(0.99_f32);
        }
        let (x_rot, y_rot) = flight_rotation(movement, no_physics);
        rot.x_rot = lerp_rotation(rot.x_rot, x_rot);
        rot.y_rot = lerp_rotation(rot.y_rot, y_rot);
        if !d.left_owner {
            let grown = aabb
                .expand_towards(velocity.x, velocity.y, velocity.z)
                .inflate(1.0, 1.0, 1.0);
            d.left_owner = crate::mob::projectile::outside_owner_range(t.ents, owner, &grown);
        }
        let to = pos + movement;
        if no_physics {
            pos = to;
        } else {
            let block_hit = physics::clip(t.level as &dyn Blocks, pos, to);
            let end = block_hit.map_or(to, |(_, p)| p);
            let entity_hit = if d.ints[2] & DEALT == 0 {
                find_hit(t, &d, aabb, pos, end, velocity)
            } else {
                None
            };
            // Bukkit's `ProjectileHitEvent`: a cancelled hit is ignored, the trident flies on.
            let hit_event =
                |what| crate::mob::missile::hit_event(t.level, t.ents, id, d.owner, what);
            let entity_hit = entity_hit
                .filter(|&(target, _)| hit_event(crate::mob::missile::HitWhat::Entity(target)));
            let block_hit = block_hit.filter(|&(hit_pos, at)| {
                entity_hit.is_some() || hit_event(crate::mob::missile::HitWhat::Block(hit_pos, at))
            });
            let deflector = entity_hit.map(|(target, _)| target).filter(|&target| {
                crate::mob::missile::deflects(
                    t.level.game_data(),
                    t.ents,
                    target,
                    hybrid_data::entity::ids::TRIDENT,
                )
            });
            if let Some(target) = deflector {
                // `hitTargetOrDeflectSelf`: a breeze turns the trident back, once in a row.
                if d.last_deflected != Some(target) {
                    (velocity, rot) = crate::mob::missile::reverse(
                        t.ents, t.env, target, velocity, rot, &mut own,
                    );
                    d.last_deflected = Some(target);
                }
            } else if let Some((target, hit)) = entity_hit {
                pos = hit;
                // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along the
                // owner's look.
                crate::mob::attack::aim_deflect(t.ents, target, d.owner, d.owner);
                // `projectileReceivesSideEffectsOnHit(wasHurt)`: the hit sound and the bounce
                // (`deflect(REVERSE, .., (0.02, 0.2, 0.02))`), not for an enderman that dodged.
                if hit_entity(t, &mut d, target, pos) {
                    sound(t, pos, names::sound_event::ITEM_TRIDENT_HIT, 1.0, 1.0);
                    velocity = velocity.multiply(-0.01, -0.1, -0.01);
                    let turn = 170.0 + own.next_float() * 20.0;
                    rot.y_rot += turn;
                }
                crate::mob::missile::land_event(t.env.out, t.level, id, d.owner, None, hit);
            } else if let Some((hit_pos, at)) = block_hit {
                pos = hit_block(t, &mut d, &mut own, (hit_pos, at), velocity);
                velocity = Vec3::ZERO;
            } else {
                pos = to;
            }
        }
        // `applyInertia` in the air: tridents keep their speed in water (0.99) like in the air.
        if !in_water {
            velocity = velocity * f64::from(0.99_f32);
        }
        if !no_physics && !d.in_ground && !no_gravity {
            // `applyGravity`: `movement.add(0, -gravity, 0)` (turns -0.0 into 0.0); nothing
            // without gravity (`NoGravity`).
            velocity = velocity + Vec3::new(0.0, -0.05, 0.0);
        }
    }
    // `applyEffectsFromBlocks` in flight, while returning and in the ground (buttons,
    // tripwires, pressure plates).
    if !d.removed {
        crate::mob::projectile::inside_blocks(t.level, t.cx, id, aabb, start, pos);
    }
    d.random_state = own.state();
    // Only `IN_GROUND` of the synched values changes here; resending it would restart the
    // client's shake.
    let dirty = d.in_ground != was_in_ground || (d.ints[2] & RETURNING != 0) != was_returning;
    store(t, d, (pos, velocity, rot), dirty);
    // `super.tick()` of the flight: `baseTick` where the trident is now.
    if !rests {
        crate::mob::missile::update_fluids(t);
    }
}

/// Writes the ticked trident back; `dirty` when one of its synched values changed.
fn store(
    t: &mut MissileTick<'_, '_>,
    d: MissileData,
    (pos, velocity, rot): (Vec3, Vec3, Rotation),
    dirty: bool,
) {
    if let Some(mut e) = t.ents.store.get_mut(t.id) {
        e.set_pos(pos);
        e.set_velocity(velocity);
        e.set_rot(rot);
        if dirty {
            e.mark_data_dirty();
        }
    }
    if let Some(m) = t.data() {
        *m = d;
    }
}

/// Whether `pos` is inside the collision shape of the block at `bp`.
fn inside_shape(state: BlockState, bp: BlockPos, pos: Vec3) -> bool {
    let mut moved = Vec::new();
    let offset = crate::mob::physics::collision_offset(state, bp.x, bp.z);
    let shape = crate::mob::physics::moved_shape(state.collision_shape(), offset, &mut moved);
    shape.iter().any(|b| {
        Aabb::new(
            f64::from(bp.x) + b[0],
            f64::from(bp.y) + b[1],
            f64::from(bp.z) + b[2],
            f64::from(bp.x) + b[3],
            f64::from(bp.y) + b[4],
            f64::from(bp.z) + b[5],
        )
        .contains(pos.x, pos.y, pos.z)
    })
}

/// `findHitEntity`: the closest living entity the flight crosses.
fn find_hit(
    t: &MissileTick<'_, '_>,
    d: &MissileData,
    aabb: Aabb,
    from: Vec3,
    to: Vec3,
    velocity: Vec3,
) -> Option<(EntityId, Vec3)> {
    let area = aabb
        .expand_towards(velocity.x, velocity.y, velocity.z)
        .inflate(1.0, 1.0, 1.0);
    let mut best: Option<(EntityId, f64, Vec3)> = None;
    t.ents.store.for_each_in(&area, false, |other| {
        if other == t.id
            || !crate::mob::projectile::can_hit_entity(t.ents, other, d.owner, d.left_owner)
        {
            return;
        }
        // `AbstractArrow.canHitEntity`: a player's trident flies through the players it may
        // not hurt (`canHarmPlayer`).
        if t.ents.player(other).is_some()
            && let Some(owner) = d.owner.filter(|&o| t.ents.player(o).is_some())
            && !crate::mob::attack::can_harm_player(t.ents, t.env, owner, other)
        {
            return;
        }
        let Some(oe) = t.ents.store.get(other) else {
            return;
        };
        let m = crate::mob::missile::margin(d.life);
        let grown = oe.aabb().inflate(m, m, m);
        if let Some(f) = segment_box(from, to, &grown) {
            let hit = from + (to - from) * f;
            // `ProjectileUtil.getEntityHitResult`: the nearest clip point.
            let dist = from.distance_to_sqr(hit);
            if best.is_none_or(|(_, b, _)| dist < b) {
                best = Some((other, dist, hit));
            }
        }
    });
    best.map(|(id, _, hit)| (id, hit))
}

/// `ThrownTrident.onHitEntity`: 8 damage (with the weapon's enchantments), then it bounces.
/// Returns `projectileReceivesSideEffectsOnHit(wasHurt)`: false for an enderman it missed.
fn hit_entity(
    t: &mut MissileTick<'_, '_>,
    d: &mut MissileData,
    target: EntityId,
    pos: Vec3,
) -> bool {
    let enderman = t
        .ents
        .mob(target)
        .is_some_and(|m| m.kind == crate::mob::Kind::Enderman);
    let owner = d
        .owner
        .filter(|o| t.ents.store.contains(*o))
        .unwrap_or(t.id);
    let kind = t.env.types.trident;
    let mut source = combat::entity_source(t.ents, kind, owner, t.id);
    source.position = Some(pos);
    // `getOwner()` finds an owner in another world too (`getEntityInAnyDimension`).
    if d.owner.is_none()
        && let Some(remote) = t.ents.elsewhere.cause(d.owner_uuid)
    {
        source.cause = None;
        source.remote = Some(remote);
    }
    let mut damage = 8.0_f32;
    if !d.item.is_empty() {
        let combat = crate::mob::attack::combat_data(t.level.game_data());
        let (enchants, tags): (
            &hybrid_gamedata::enchant::Enchantments,
            &dyn hybrid_gamedata::predicate::EntityTags,
        ) = (&combat.enchants, combat);
        let world = crate::loot::EnchantWorld::new(Some(t.level), t.ents);
        let mut cx = crate::mob::attack::damage_context(
            &world,
            t.level.game_data(),
            t.env.types,
            tags,
            target,
            &source,
        );
        // The trident is at the hit, its stored position still at the start of the tick.
        if let Some(trident) = &mut cx.direct_attacker {
            trident.pos = Some(pos);
        }
        if let Some(s) = &mut cx.source {
            s.direct = cx.direct_attacker;
        }
        damage = enchants.modify_damage(t.level.game_data(), &d.item, &cx, t.env.random, damage);
    }
    d.ints[2] |= DEALT;
    let hurt = combat::hurt(t.level, t.ents, t.env, t.cx, target, source, damage);
    if hurt && !d.item.is_empty() {
        // `doPostAttackEffectsWithItemSource` with the trident (Channeling).
        crate::mob::attack::post_attack(
            t.level,
            t.ents,
            t.env,
            t.cx,
            target,
            &source,
            Some(&d.item),
        );
    }
    hurt || !enderman
}

/// Paper's `Projectile.hitEntity` of a thrown trident: `onHitEntity` on `target` at `at`
/// with its side effects (the hit sound and the bounce), then `PROJECTILE_LAND`; false for
/// another kind.
pub(crate) fn forced_hit(t: &mut MissileTick<'_, '_>, target: EntityId, at: Vec3) -> bool {
    let Some(mut d) = t
        .ents
        .missile(t.id)
        .filter(|d| d.kind == MissileKind::Trident)
        .cloned()
    else {
        return false;
    };
    let Some((velocity, rot)) = t.core().map(|e| (e.velocity(), e.rot())) else {
        return false;
    };
    let mut own = hybrid_base::random::LegacyRandom::from_state(d.random_state);
    crate::mob::attack::aim_deflect(t.ents, target, d.owner, d.owner);
    if hit_entity(t, &mut d, target, at) {
        sound(t, at, names::sound_event::ITEM_TRIDENT_HIT, 1.0, 1.0);
        let turn = 170.0 + own.next_float() * 20.0;
        if let Some(mut e) = t.ents.store.get_mut(t.id) {
            e.set_velocity(velocity.multiply(-0.01, -0.1, -0.01));
            e.set_rot(Rotation {
                y_rot: rot.y_rot + turn,
                ..rot
            });
        }
    }
    crate::mob::missile::land_event(t.env.out, t.level, t.id, d.owner, None, at);
    d.random_state = own.state();
    if let Some(m) = t.ents.missile_mut(t.id) {
        *m = d;
    }
    true
}

/// `hitBlockEnchantmentEffects`: the `hit_block` effects of the trident (Channeling on a
/// lightning rod in a thunderstorm).
fn hit_block_effects(t: &mut MissileTick<'_, '_>, d: &MissileData, block: BlockPos, at: Vec3) {
    let owner = d.owner;
    crate::mob::attack::hit_block_effects(
        t.level,
        t.ents,
        t.env,
        t.cx,
        &d.item,
        t.id,
        owner,
        None,
        block,
        t.level.block(block),
        at,
    );
}

/// `AbstractArrow.playerTouch` of a trident (`ThrownTrident.playerTouch` and `tryPickup`):
/// its owner (or anybody, for one without owner) takes it once it is in the ground or
/// returning. Returns whether it was taken.
pub fn try_pickup(
    ents: &mut crate::state::Entities,
    trident: EntityId,
    player: &mut crate::state::PlayerData,
    player_id: EntityId,
) -> bool {
    let Some(d) = ents.missile(trident) else {
        return false;
    };
    if d.kind != MissileKind::Trident || d.removed {
        return false;
    }
    // `ownedBy` compares the UUID; `getOwner() == null` for an owner that is not here.
    let player_uuid = ents.store.get(player_id).map(|e| e.uuid());
    let owned = d.owner_uuid.is_some() && d.owner_uuid == player_uuid;
    let ownerless = crate::mob::missile::resolve_owner(ents, d.owner, d.owner_uuid).is_none()
        && d.owner_uuid
            .is_none_or(|u| ents.elsewhere.find(u).is_none());
    if !(owned || ownerless) {
        return false;
    }
    let returning = d.ints[2] & RETURNING != 0;
    if !(d.in_ground || returning) || d.shake > 0 {
        return false;
    }
    let infinite = player.game_mode == hybrid_config::GameMode::Creative;
    let mut item = d.item.clone();
    let taken = match d.pickup {
        1 => player.inventory.add(None, &mut item, infinite),
        2 => infinite,
        _ => false,
    } || (returning && owned && player.inventory.add(None, &mut item, infinite));
    if taken && let Some(m) = ents.missile_mut(trident) {
        m.removed = true;
    }
    taken
}

/// `AbstractArrow` and `ThrownTrident` NBT.
pub fn save(d: &MissileData, out: &mut Compound) {
    if d.kind != MissileKind::Trident {
        return;
    }
    out.insert(
        "life",
        i16::try_from(d.ints[0].clamp(0, 32767)).unwrap_or(0),
    );
    out.insert("inGround", d.in_ground);
    if let Some(state) = d.ints[1].checked_sub(1).and_then(|s| u16::try_from(s).ok()) {
        out.insert(
            "inBlockState",
            crate::level::block_entity::write_state_codec(BlockState(state)),
        );
    }
    out.insert("shake", i8::try_from(d.shake).unwrap_or(0));
    out.insert("pickup", i8::try_from(d.pickup).unwrap_or(0));
    out.insert("damage", d.base_damage);
    out.insert("crit", false);
    out.insert("PierceLevel", 0_i8);
    out.insert(
        "SoundEvent",
        if d.arrow_hit_sound {
            names::sound_event::ENTITY_ARROW_HIT
        } else {
            names::sound_event::ITEM_TRIDENT_HIT_GROUND
        },
    );
    out.insert("DealtDamage", d.ints[2] & DEALT != 0);
    if !d.item.is_empty() {
        out.insert("item", crate::inventory::stack_to_nbt(&d.item));
    }
}

/// Reads `ThrownTrident` NBT.
pub fn load(
    seeds: &crate::seeds::Seeds,
    data: Option<&hybrid_gamedata::GameData>,
    d: &mut MissileData,
    tag: &Compound,
) {
    if d.kind != MissileKind::Trident {
        return;
    }
    d.in_ground = tag.get_bool_or("inGround", false);
    d.ints[0] = crate::mob::entity_nbt::get_int(tag, "life").unwrap_or(0);
    d.shake = crate::mob::entity_nbt::get_int(tag, "shake")
        .map_or(0, |v| u8::try_from(v & 255).unwrap_or(0));
    d.arrow_hit_sound =
        tag.get("SoundEvent").and_then(Tag::as_str) == Some(names::sound_event::ENTITY_ARROW_HIT);
    d.ints[1] = tag
        .get("inBlockState")
        .and_then(crate::level::block_entity::read_state_codec)
        .map_or(0, |state| i32::from(state.0) + 1);
    d.ints[2] = (d.ints[2] & !DEALT)
        | if tag.get_bool_or("DealtDamage", false) {
            DEALT
        } else {
            0
        };
    d.base_damage = crate::mob::entity_nbt::get_double(tag, "damage").unwrap_or(2.0);
    d.pickup = crate::mob::entity_nbt::get_int(tag, "pickup")
        .map_or(0, |v| u8::try_from(v).unwrap_or(0).min(2));
    // `AbstractArrow.readAdditionalSaveData`: a missing item is the default pickup item.
    if d.item.is_empty() {
        *d.item = match tag.get("item") {
            Some(Tag::Compound(c)) => crate::inventory::stack_from_nbt(c),
            _ => crate::mob::equipment::stack(names::entity_type::TRIDENT),
        };
    }
    d.ints[3] = loyalty(seeds, data, &d.item);
}

/// `AbstractArrow` (flags, pierce level, in ground) and `ThrownTrident` (loyalty, foil) data.
pub fn encode(w: &mut DataWriter<'_>, d: &MissileData) {
    if d.kind != MissileKind::Trident {
        return;
    }
    // `ID_FLAGS`: bit 2 no physics (returning).
    w.byte(8, if d.ints[2] & RETURNING != 0 { 2 } else { 0 }, 0);
    w.byte(9, 0, 0);
    w.boolean(10, d.in_ground, false);
    w.byte(11, u8::try_from(d.ints[3].clamp(0, 127)).unwrap_or(0), 0);
    w.boolean(12, d.foil, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ThrownTrident.playerTouch`: while its owner is online in another world
    /// (`getPlayerInAnyDimension`), nobody else takes the trident; once the owner is gone,
    /// anyone may (#286, I3-19).
    #[test]
    fn owner_in_another_world_keeps_the_trident() {
        const OWNER: u128 = 0x0123;
        struct Away;
        impl crate::presence::PlayersElsewhere for Away {
            fn find(&self, uuid: u128) -> Option<crate::presence::RemotePlayer> {
                (uuid == OWNER).then_some(crate::presence::RemotePlayer {
                    eye: Vec3::new(100.0, 70.0, 100.0),
                    pos: Vec3::new(100.0, 68.38, 100.0),
                    rot: (0.0, 0.0),
                    alive: true,
                    spectator: false,
                    world: 1,
                    velocity: Vec3::ZERO,
                    fall_flying: false,
                    rocket_hand: Vec3::ZERO,
                    network_id: 0,
                    lives: 0,
                })
            }
        }
        let mut level = crate::level::tests::flat_level();
        let at = Vec3::new(0.5, -60.0, 0.5);
        let player = crate::block::spawner_tests::add_player(
            &mut level,
            at,
            hybrid_config::GameMode::Survival,
        );
        let mut d = MissileData::new(MissileKind::Trident);
        d.owner_uuid = Some(OWNER);
        d.in_ground = true;
        d.pickup = 1;
        *d.item = ItemStack::new(hybrid_data::item::ids::TRIDENT.0, 1);
        let network_ids = std::sync::Arc::clone(level.network_ids_arc());
        let trident = crate::mob::missile::spawn(
            &mut level.entities,
            &network_ids,
            7,
            at,
            Vec3::ZERO,
            Rotation::default(),
            d,
        );
        let row = level.entities.player_row(player);
        let mut players = level.entities.lend_players();
        let data = row.and_then(|r| players.get_mut(r)).expect("player data");
        level.entities.elsewhere = crate::presence::Elsewhere(Some(std::sync::Arc::new(Away)));
        assert!(!try_pickup(&mut level.entities, trident, data, player));
        level.entities.elsewhere = crate::presence::Elsewhere(None);
        assert!(try_pickup(&mut level.entities, trident, data, player));
    }

    /// `AbstractArrow.addAdditionalSaveData` of a trident: base damage 2, the shake, the hit
    /// ground sound after its first landing and the block it is in; read back the same
    /// (#272, I3-28).
    #[test]
    fn trident_nbt_keeps_arrow_state() {
        let seeds = &crate::seeds::Seeds::default();
        let data: Option<&hybrid_gamedata::GameData> = None;
        let mut d = MissileData::new(MissileKind::Trident);
        d.shake = 5;
        d.arrow_hit_sound = true;
        d.in_ground = true;
        d.ints[1] = i32::from(hybrid_data::block::ids::STONE.default_state().0) + 1;
        let mut out = Compound::new();
        save(&d, &mut out);
        assert_eq!(out.get("damage"), Some(&Tag::Double(2.0)));
        assert_eq!(out.get("shake"), Some(&Tag::Byte(5)));
        assert_eq!(
            out.get("SoundEvent").and_then(Tag::as_str),
            Some("minecraft:entity.arrow.hit")
        );
        let mut back = MissileData::new(MissileKind::Trident);
        load(seeds, data, &mut back, &out);
        assert_eq!(back.shake, 5);
        assert!(back.arrow_hit_sound);
        assert_eq!(back.ints[1], d.ints[1]);
    }
}
