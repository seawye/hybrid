//! Fishing (`FishingRodItem`, `FishingHook`): a cast bobber flies until it lands in water, on
//! the ground or in an entity. In water it bobs; after `100..600` ticks (minus Lure) a fish
//! swims toward it and bites for `20..40` ticks; reeling in then rolls the `gameplay/fishing`
//! loot table (Luck of the Sea and luck raise the treasure chance, open water allows it). A
//! hooked entity is pulled toward the player.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_block::{PosExt, StateExt};
use hybrid_config::GameMode;
use hybrid_data::names;
use hybrid_nbt::Compound;
use hybrid_protocol::packets::play::clientbound::{EntityEvent, SoundSource};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::{EntityFlags, EntityId, NetworkIds, Rotation};

use crate::entity_data::DataWriter;
use crate::item::{self, ItemStack};
use crate::mob::MobContext;
use crate::mob::missile::{self, MissileData, MissileKind, MissileTick};
use crate::mob::physics::{self, Blocks};
use crate::output::play_sound;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::using::Used;

pub use crate::state::fishing::{Bobber, HookState};

/// Paper's `PlayerFishEvent` of a fish (`CAUGHT_FISH`) about to drop with `amount`
/// experience: the experience, `None` when cancelled.
fn catch_event(
    env: &Env<'_>,
    world: crate::hooks::HookWorld<'_>,
    player: u128,
    catch: &mut crate::hooks::FishCatch,
    item: u128,
    stack: &ItemStack,
    amount: i32,
) -> Option<i32> {
    if !env.hooks.wants(crate::hooks::EventKind::PlayerFish) {
        return Some(amount);
    }
    catch.caught = item;
    catch.experience = amount;
    catch.item = Some(stack.clone());
    env.hooks
        .player_fish(world, player, "caught_fish", catch)
        .then_some(catch.experience)
}

/// The `hand` number of a hand.
fn hand_code(hand: Hand) -> u32 {
    match hand {
        Hand::MainHand => 0,
        Hand::OffHand => 1,
    }
}

/// `FishingRodItem.use`: reels in the player's bobber or casts a new one.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn use_rod(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    network_ids: &NetworkIds,
    player: EntityId,
    stack: &mut ItemStack,
    hand: Hand,
) -> Used {
    let Some(pos) = ents.store.get(player).map(|e| e.pos()) else {
        return Used::Pass;
    };
    let fishing = ents
        .player(player)
        .and_then(|p| p.survival.fishing)
        .filter(|&b| active_owner(ents, b) == Some(player));
    let uuid = ents.store.get(player).map_or(0, |e| e.uuid());
    if let Some(bobber) = fishing {
        let damage = retrieve(
            level,
            ents,
            env,
            cx,
            network_ids,
            bobber,
            player,
            stack,
            hand,
        );
        hurt_rod(ents, env, player, stack, damage, hand);
        let pitch = 0.4 / (env.random.next_float() * 0.4 + 0.8);
        play_sound(
            env.out,
            None,
            pos,
            names::sound_event::ENTITY_FISHING_BOBBER_RETRIEVE,
            SoundSource::Neutral,
            1.0,
            pitch,
            crate::output::sound_seed(env.seeds),
        );
        return Used::Success;
    }
    let mut catch = crate::hooks::FishCatch {
        hand: hand_code(hand),
        ..crate::hooks::FishCatch::default()
    };
    if !env.hooks.player_fish(
        crate::hooks::HookWorld::split(level, ents),
        uuid,
        "fishing",
        &mut catch,
    ) {
        return Used::Pass;
    }
    let pitch = 0.4 / (env.random.next_float() * 0.4 + 0.8);
    play_sound(
        env.out,
        None,
        pos,
        names::sound_event::ENTITY_FISHING_BOBBER_THROW,
        SoundSource::Neutral,
        0.5,
        pitch,
        crate::output::sound_seed(env.seeds),
    );
    let combat = crate::mob::attack::combat_data(env.data);
    let enchants = &combat.enchants;
    let (lure, luck) = crate::experience_orb::with_entity_random(env.seeds, |r| {
        (
            enchants.fishing_time_reduction(env.data, stack, r),
            enchants.fishing_luck_bonus(env.data, stack, r),
        )
    });
    let lure_speed = (lure * 20.0) as i32;
    cast(env.seeds, ents, network_ids, player, luck, lure_speed);
    if let Some(p) = ents.player_mut(player) {
        p.stats.award(
            crate::stats::Stat::of(crate::stats::StatType::Used, stack.item),
            1,
        );
    }
    Used::Success
}

/// `new FishingHook(player, level, luck, lureSpeed)` and `addFreshEntity`.
fn cast(
    seeds: &crate::seeds::Seeds,
    ents: &mut Entities,
    network_ids: &NetworkIds,
    player: EntityId,
    luck: i32,
    lure: i32,
) {
    let Some(e) = ents.store.get(player) else {
        return;
    };
    let (pos, rot, uuid) = (e.pos(), e.rot(), e.uuid());
    let eye = missile::eye_height(ents, player);
    let mut own = LegacyRandom::new(crate::seeds::new_entity_seed(seeds));
    let hook_uuid = crate::seeds::new_uuid(seeds);
    let rad = crate::mob::DEG_TO_RAD;
    let pi = std::f32::consts::PI;
    let sin = |a: f32| hybrid_base::math::sin(f64::from(a));
    let cos = |a: f32| hybrid_base::math::cos(f64::from(a));
    let y_cos = cos(-rot.y_rot * rad - pi);
    let y_sin = sin(-rot.y_rot * rad - pi);
    let x_cos = -cos(-rot.x_rot * rad);
    let x_sin = sin(-rot.x_rot * rad);
    let start = Vec3::new(
        pos.x - f64::from(y_sin) * 0.3,
        pos.y + eye,
        pos.z - f64::from(y_cos) * 0.3,
    );
    let mut m = Vec3::new(
        f64::from(-y_sin),
        f64::from((-(x_sin / x_cos)).clamp(-5.0, 5.0)),
        f64::from(-y_cos),
    );
    let dist = m.length();
    let fx = 0.6 / dist + own.triangle(0.5, 0.010_336_5);
    let fy = 0.6 / dist + own.triangle(0.5, 0.010_336_5);
    let fz = 0.6 / dist + own.triangle(0.5, 0.010_336_5);
    m = m.multiply(fx, fy, fz);
    let h = (m.x * m.x + m.z * m.z).sqrt();
    let r = Rotation {
        y_rot: crate::mob::atan2_deg(m.x, m.z) as f32,
        x_rot: crate::mob::atan2_deg(m.y, h) as f32,
        y_head_rot: 0.0,
    };
    let mut d = MissileData::new(MissileKind::FishingBobber);
    d.owner = Some(player);
    d.owner_uuid = Some(uuid);
    d.random_state = own.state();
    d.bobber = Some(Box::new(Bobber {
        open_water: true,
        luck: luck.max(0),
        lure_speed: lure.max(0),
        synced_state: LegacyRandom::new(0).state(),
        ..Bobber::default()
    }));
    let id = missile::spawn(ents, network_ids, hook_uuid, start, m, r, d);
    if let Some(p) = ents.player_mut(player) {
        p.survival.fishing = Some(id);
    }
}

/// `hurtAndBreak(damage, player, hand)` of the rod.
fn hurt_rod(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    rod: &mut ItemStack,
    damage: i32,
    hand: Hand,
) {
    let creative = ents
        .player(player)
        .is_some_and(|p| p.game_mode == GameMode::Creative);
    let owner = crate::gameplay_events::ItemOwner::of(ents, env.hooks, env.hook_world, player);
    let points = crate::durability::change_by(env.data, rod, damage, creative, env.random, owner);
    if points == 0 {
        return;
    }
    let d = item::damage(rod) + points;
    let broke =
        crate::gameplay_events::apply_damage(owner, rod, |rod| match ents.player_mut(player) {
            Some(p) => crate::advancements::view::apply_damage(
                Some(&mut p.advancements),
                Some(&mut p.stats),
                rod,
                d,
            ),
            None => crate::advancements::view::apply_damage(None, None, rod, d),
        });
    if broke {
        let slot = match hand {
            Hand::MainHand => item::EquipmentSlot::MainHand,
            Hand::OffHand => item::EquipmentSlot::OffHand,
        };
        crate::durability::broken_in_env(ents, env, player, slot);
    }
}

/// The player owning a bobber, if it is a loaded player.
fn player_owner(ents: &Entities, d: &MissileData) -> Option<EntityId> {
    d.owner.filter(|o| ents.player(*o).is_some())
}

fn active_owner(ents: &Entities, bobber: EntityId) -> Option<EntityId> {
    let d = ents.missile(bobber)?;
    if d.removed || d.kind != MissileKind::FishingBobber || d.bobber.is_none() {
        return None;
    }
    let owner = player_owner(ents, d)?;
    (d.owner_uuid == Some(ents.store.get(owner)?.uuid())).then_some(owner)
}

/// `shouldStopFishing`: the owner must be alive, hold a rod and be within 32 blocks.
fn should_stop(ents: &Entities, bobber: EntityId, owner: EntityId) -> bool {
    let Some(p) = ents.player(owner) else {
        return true;
    };
    let usable = !p.survival.is_dead_or_dying() && p.game_mode != GameMode::Spectator;
    let is_rod =
        |s: &ItemStack| !s.is_empty() && item::item_id(s).name() == names::item::FISHING_ROD;
    let holds = is_rod(p.inventory.selected_item()) || is_rod(&p.inventory.offhand);
    // Paper's `maxFishHookDistance` (Vanilla's 32 blocks).
    let max = f64::from(ents.hook_mods(bobber).max_distance);
    let near = match (ents.store.get(bobber), ents.store.get(owner)) {
        (Some(b), Some(o)) => b.pos().distance_to_sqr(o.pos()) <= max * max,
        _ => false,
    };
    !(usable && holds && near)
}

/// Removes the bobber and clears the owner's `fishing`.
fn discard(ents: &mut Entities, bobber: EntityId) {
    let owner = ents.missile(bobber).and_then(|d| d.owner);
    if let Some(m) = ents.missile_mut(bobber) {
        m.removed = true;
    }
    if let Some(p) = owner.and_then(|o| ents.player_mut(o))
        && p.survival.fishing == Some(bobber)
    {
        p.survival.fishing = None;
    }
}

/// The water height at `pos` (`FluidState.getHeight` of water), 0 elsewhere.
fn water_height(level: &Level, pos: BlockPos) -> f32 {
    let fluid = level.block(pos).fluid_state();
    if fluid.is_empty() || !crate::mob::is_water(level.block(pos)) {
        return 0.0;
    }
    if crate::mob::is_water(level.block(pos.above())) {
        1.0
    } else {
        fluid.info().own_height
    }
}

/// `FishingHook.tick`.
pub fn tick(t: &mut MissileTick<'_, '_>) {
    let id = t.id;
    let Some(mut d) = t.ents.missile(id).filter(|d| !d.removed).cloned() else {
        return;
    };
    let Some(mut b) = d.bobber.take().map(|b| *b) else {
        discard(t.ents, id);
        return;
    };
    let Some(e) = t.core() else {
        return;
    };
    let (pos, aabb, rot, on_ground, uuid) = (
        e.pos(),
        e.aabb(),
        e.rot(),
        e.flags().contains(EntityFlags::ON_GROUND),
        e.uuid(),
    );
    let mut v = e.velocity();
    let mut synced = LegacyRandom::from_state(b.synced_state);
    let mut own = LegacyRandom::from_state(d.random_state);
    // `Projectile.tick`: `checkLeftOwner`.
    if !d.left_owner {
        let area = aabb.expand_towards(v.x, v.y, v.z).inflate(1.0, 1.0, 1.0);
        d.left_owner = crate::mob::projectile::outside_owner_range(t.ents, d.owner, &area);
    }
    let Some(owner) = player_owner(t.ents, &d) else {
        store(t, d, b, &own);
        discard(t.ents, id);
        return;
    };
    if should_stop(t.ents, id, owner) {
        store(t, d, b, &own);
        discard(t.ents, id);
        return;
    }
    if on_ground {
        b.ground_life += 1;
        if b.ground_life >= 1200 {
            store(t, d, b, &own);
            discard(t.ents, id);
            return;
        }
    } else {
        b.ground_life = 0;
    }
    let block = BlockPos::containing(pos.x, pos.y, pos.z);
    let liquid = water_height(t.level, block);
    let in_water = liquid > 0.0;
    let mut data_dirty = false;
    match b.state {
        HookState::Flying => {
            let Some(dirty) = tick_flying(t, &d, &mut b, pos, aabb, in_water, &mut v) else {
                store(t, d, b, &own);
                return;
            };
            data_dirty = dirty;
        }
        HookState::HookedInEntity => {
            data_dirty = follow_hooked(t, &mut b);
            store(t, d, b, &own);
            if data_dirty && let Some(mut e) = t.ents.store.get_mut(id) {
                e.mark_data_dirty();
            }
            return;
        }
        HookState::Bobbing => {
            let mut force = pos.y + v.y - f64::from(block.y) - f64::from(liquid);
            if force.abs() < 0.01 {
                force += hybrid_base::math::signum(force) * 0.1;
            }
            v = Vec3::new(
                v.x * 0.9,
                v.y - force * f64::from(own.next_float()) * 0.2,
                v.z * 0.9,
            );
            if b.nibble <= 0 && b.time_until_hooked <= 0 {
                b.open_water = true;
            } else {
                b.open_water =
                    b.open_water && b.out_of_water_time < 10 && open_water(t.level, block);
            }
            if in_water {
                b.out_of_water_time = (b.out_of_water_time - 1).max(0);
                if b.biting {
                    // `setSynchronizedRandomSeed`: uuid.leastSignificantBits ^ gameTime.
                    synced = LegacyRandom::new((uuid as u64 as i64) ^ t.env.game_time);
                    let dy = -0.1 * f64::from(synced.next_float()) * f64::from(synced.next_float());
                    v = v + Vec3::new(0.0, dy, 0.0);
                }
                set_velocity(t, v);
                data_dirty |= catching_fish(t, &mut b, &mut own, &mut synced, block);
                b.synced_state = synced.state();
                v = t.core().map_or(v, |e| e.velocity());
            } else {
                b.out_of_water_time = (b.out_of_water_time + 1).min(10);
            }
        }
    }
    let fluid_water = crate::mob::is_water(t.level.block(block));
    if !fluid_water && !on_ground && b.hooked.is_none() {
        // `add(0, -gravity, 0)` (a negative zero becomes positive).
        v = v + Vec3::new(0.0, -f64::from(0.03_f32), 0.0);
    }
    // `move(SELF, movement)`.
    let mut scratch = Vec::new();
    let moved = physics::collide(
        t.level as &dyn Blocks,
        aabb,
        v,
        0.0,
        on_ground,
        &mut scratch,
    );
    let new_pos = pos + moved;
    let x_hit = (moved.x - v.x).abs() > 1.0e-7;
    let z_hit = (moved.z - v.z).abs() > 1.0e-7;
    let vertical = v.y != moved.y;
    let landed = vertical && v.y < 0.0;
    let mut after = Vec3::new(
        if x_hit { 0.0 } else { v.x },
        if vertical { 0.0 } else { v.y },
        if z_hit { 0.0 } else { v.z },
    );
    let new_rot = update_rotation(rot, after);
    if b.state == HookState::Flying && (landed || x_hit || z_hit) {
        after = Vec3::ZERO;
    }
    after = after * 0.92;
    if let Some(mut e) = t.ents.store.get_mut(id) {
        e.set_pos(new_pos);
        e.set_velocity(after);
        e.set_rot(new_rot);
        e.set_flags(EntityFlags::ON_GROUND, landed);
        if data_dirty {
            e.mark_data_dirty();
        }
    }
    store(t, d, b, &own);
}

/// The `Flying` state of `FishingHook.tick`: hooked or in water it changes the state and
/// the tick ends (`None`); otherwise the first hit on the way. `Some(data_dirty)`.
#[inline]
fn tick_flying(
    t: &mut MissileTick<'_, '_>,
    d: &MissileData,
    b: &mut Bobber,
    pos: Vec3,
    aabb: Aabb,
    in_water: bool,
    v: &mut Vec3,
) -> Option<bool> {
    let mut dirty = false;
    if b.hooked.is_some() {
        set_velocity(t, Vec3::ZERO);
        b.state = HookState::HookedInEntity;
        return None;
    }
    if in_water {
        set_velocity(t, v.multiply(0.3, 0.2, 0.3));
        b.state = HookState::Bobbing;
        return None;
    }
    // `checkCollision`: the first block or entity on the way.
    match find_hit(t, d, pos, *v, aabb) {
        Hit::Entity(target) => {
            // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along
            // the owner's look.
            crate::mob::attack::aim_deflect(t.ents, target, d.owner, d.owner);
            b.hooked = Some(target);
            b.hooked_network = t.ents.store.get(target).map_or(0, |e| e.network_id().0 + 1);
            dirty = true;
        }
        Hit::Block(block, at) => {
            // `Projectile.onHitBlock`: the block's `onProjectileHit` (target blocks,
            // bells, dripleaves, …) first.
            missile::hit_block(t.level, t.cx, t.id, block, at);
            // `onHitBlock`: `normalize().scale(hitResult.distanceTo(this))`, a squared
            // distance.
            let len = v.length();
            *v = if len < 1.0e-5 {
                Vec3::ZERO
            } else {
                Vec3::new(v.x / len, v.y / len, v.z / len) * at.distance_to_sqr(pos)
            };
        }
        Hit::Miss => {}
    }
    Some(dirty)
}

/// The `HookedInEntity` state of `FishingHook.tick`: the hook sits on the hooked entity, or
/// flies again once it is gone. Whether the entity data changed.
#[inline]
fn follow_hooked(t: &mut MissileTick<'_, '_>, b: &mut Bobber) -> bool {
    let mut dirty = false;
    let target = b
        .hooked
        .and_then(|h| t.ents.store.get(h).map(|e| (e.pos(), e.dims().height)));
    match target {
        Some((p, h)) if alive(t.ents, b.hooked) => {
            if let Some(mut e) = t.ents.store.get_mut(t.id) {
                e.set_pos(Vec3::new(p.x, p.y + f64::from(h) * 0.8, p.z));
            }
        }
        _ => {
            b.hooked = None;
            b.hooked_network = 0;
            b.state = HookState::Flying;
            dirty = true;
        }
    }
    dirty
}

/// `updateRotation`: the rotation turned towards the motion `after`.
#[inline]
fn update_rotation(rot: Rotation, after: Vec3) -> Rotation {
    let h = (after.x * after.x + after.z * after.z).sqrt();
    Rotation {
        y_rot: crate::mob::projectile::lerp_rotation(
            rot.y_rot,
            crate::mob::atan2_deg(after.x, after.z) as f32,
        ),
        x_rot: crate::mob::projectile::lerp_rotation(
            rot.x_rot,
            crate::mob::atan2_deg(after.y, h) as f32,
        ),
        y_head_rot: 0.0,
    }
}

/// `pullEntity`: a tenth of `delta` (the hook to its owner) onto the entity's motion; only
/// entities the server moves.
fn pull(ents: &mut Entities, hooked: EntityId, delta: Vec3) {
    let simulated = ents
        .player(hooked)
        .is_none_or(|p| p.survival.simulate_movement);
    if simulated && let Some(mut e) = ents.store.get_mut(hooked) {
        let v = e.as_ref().velocity();
        e.set_velocity(v + delta * 0.1);
    }
}

/// A plugin's `pullEntity(hookedIn)`: `false` when the hook is hooked in nothing; a hook
/// without an owner pulls nothing.
pub fn pull_hooked(ents: &mut Entities, bobber: EntityId) -> bool {
    let Some(d) = ents.missile(bobber) else {
        return false;
    };
    let (owner, hooked) = (d.owner, d.bobber.as_ref().and_then(|b| b.hooked));
    let Some(hooked) = hooked else {
        return false;
    };
    let from = ents.store.get(bobber).map(|e| e.pos());
    let to = owner.and_then(|o| ents.store.get(o)).map(|e| e.pos());
    if let (Some(from), Some(to)) = (from, to) {
        pull(ents, hooked, to - from);
    }
    true
}

/// Paper's `Projectile.hitEntity` of a hook: `onHitEntity` hooks `target`; false for no hook.
pub(crate) fn forced_hit(ents: &mut Entities, bobber: EntityId, target: EntityId) -> bool {
    let Some(owner) = ents
        .missile(bobber)
        .filter(|d| d.bobber.is_some())
        .map(|d| d.owner)
    else {
        return false;
    };
    crate::mob::attack::aim_deflect(ents, target, owner, owner);
    set_hooked(ents, bobber, Some(target))
}

/// Paper's `FishHook.resetFishingState`: the nibble and the bite countdown end and the next
/// wait is rolled with the hook's lure (`timeUntilLured`); `false` for no hook.
pub fn reset_fishing(ents: &mut Entities, bobber: EntityId) -> bool {
    let mods = ents.hook_mods(bobber);
    let Some(d) = ents.missile_mut(bobber) else {
        return false;
    };
    let mut own = LegacyRandom::from_state(d.random_state);
    let Some(b) = d.bobber.as_deref_mut() else {
        return false;
    };
    let was_biting = b.biting;
    b.nibble = 0;
    b.time_until_hooked = 0;
    b.biting = false;
    b.time_until_lured = mods.wait_time(&mut own, b.lure_speed);
    d.random_state = own.state();
    if was_biting && let Some(mut e) = ents.store.get_mut(bobber) {
        e.mark_data_dirty();
    }
    true
}

/// Paper's `FishHook.retrieve(slot)`: the owner reels the hook in with the rod in `hand`
/// (`retrieve(rod)`, the fish event included) without the rod taking the damage; the damage
/// it would take. `None` for no hook, an owner that is no player or holds no rod there.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn plugin_retrieve(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    network_ids: &NetworkIds,
    bobber: EntityId,
    hand: Hand,
) -> Option<i32> {
    let owner = active_owner(ents, bobber)?;
    let p = ents.player(owner)?;
    let rod = match hand {
        Hand::MainHand => p.inventory.selected_item(),
        Hand::OffHand => &p.inventory.offhand,
    };
    if rod.is_empty() || item::item_id(rod).name() != names::item::FISHING_ROD {
        return None;
    }
    let rod = rod.clone();
    Some(retrieve(
        level,
        ents,
        env,
        cx,
        network_ids,
        bobber,
        owner,
        &rod,
        hand,
    ))
}

/// `setHookedEntity`: the hook's entity and its `DATA_HOOKED_ENTITY`; `false` for no hook.
pub fn set_hooked(ents: &mut Entities, bobber: EntityId, hooked: Option<EntityId>) -> bool {
    let network = hooked
        .and_then(|h| ents.store.get(h))
        .map_or(0, |e| e.network_id().0 + 1);
    let Some(b) = ents
        .missile_mut(bobber)
        .and_then(|d| d.bobber.as_deref_mut())
    else {
        return false;
    };
    b.hooked = hooked;
    b.hooked_network = network;
    if let Some(mut e) = ents.store.get_mut(bobber) {
        e.mark_data_dirty();
    }
    true
}

fn alive(ents: &Entities, id: Option<EntityId>) -> bool {
    let Some(id) = id else {
        return false;
    };
    if let Some(m) = ents.mob(id) {
        return m.is_alive();
    }
    if let Some(p) = ents.player(id) {
        return !p.survival.is_dead_or_dying() && !p.unseen();
    }
    ents.store.get(id).is_some()
}

fn set_velocity(t: &mut MissileTick<'_, '_>, v: Vec3) {
    if let Some(mut e) = t.ents.store.get_mut(t.id) {
        e.set_velocity(v);
    }
}

/// Writes the bobber state back.
fn store(t: &mut MissileTick<'_, '_>, mut d: MissileData, b: Bobber, own: &LegacyRandom) {
    d.bobber = Some(Box::new(b));
    d.random_state = own.state();
    if let Some(m) = t.ents.missile_mut(t.id) {
        let removed = m.removed;
        *m = d;
        m.removed |= removed;
    }
}

/// What a flying bobber hits.
enum Hit {
    Miss,
    Entity(EntityId),
    /// The block and where on it.
    Block(hybrid_base::BlockPos, Vec3),
}

/// `ProjectileUtil.getHitResultOnMoveVector(this, canHitEntity)`: living entities, vehicles
/// and item entities.
fn find_hit(t: &mut MissileTick<'_, '_>, d: &MissileData, pos: Vec3, v: Vec3, aabb: Aabb) -> Hit {
    let to = pos + v;
    let block_hit = physics::clip(t.level as &dyn Blocks, pos, to);
    let end = block_hit.map_or(to, |(_, p)| p);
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
    let mut best: Option<(EntityId, f64)> = None;
    for &other in &candidates {
        let hittable = crate::mob::projectile::can_hit_entity(t.ents, other, d.owner, d.left_owner);
        let item = t.ents.item(other).is_some_and(|i| !i.stack.is_empty());
        if !(hittable || item) {
            continue;
        }
        let Some(oe) = t.ents.store.get(other) else {
            continue;
        };
        let grown = oe.aabb().inflate(m, m, m);
        if let Some(f) = crate::mob::projectile::segment_box(pos, end, &grown)
            && best.is_none_or(|(_, b)| f < b)
        {
            best = Some((other, f));
        }
    }
    t.cx.ids = candidates;
    match (best, block_hit) {
        (Some((e, _)), _) => Hit::Entity(e),
        (None, Some((block, at))) => Hit::Block(block, at),
        (None, None) => Hit::Miss,
    }
}

/// `catchingFish`: the lure and hook countdowns, the fish's approach and the bite. Returns
/// whether the biting state changed.
fn catching_fish(
    t: &mut MissileTick<'_, '_>,
    b: &mut Bobber,
    own: &mut LegacyRandom,
    synced: &mut LegacyRandom,
    block: BlockPos,
) -> bool {
    let above = block.above();
    let mut speed = 1;
    // Paper's `rainInfluenced` and `skyInfluenced` skip the checks; the rolls stay.
    let mods = t.ents.hook_mods(t.id);
    if own.next_float() < 0.25 && mods.rain && (t.env.raining_at)(above) {
        speed += 1;
    }
    if own.next_float() < 0.5 && mods.sky && !crate::mob::can_see_sky(t.level, above) {
        speed -= 1;
    }
    let pos = t.core().map_or(Vec3::ZERO, |e| e.pos());
    let width = t.core().map_or(0.25, |e| e.dims().width);
    if b.nibble > 0 {
        b.nibble -= 1;
        if b.nibble <= 0 {
            b.time_until_lured = 0;
            b.time_until_hooked = 0;
            b.biting = false;
            return true;
        }
    } else if b.time_until_hooked > 0 {
        b.time_until_hooked -= speed;
        if b.time_until_hooked > 0 {
            {
                b.fish_angle += own.triangle(0.0, 9.188) as f32;
            }
            let angle = b.fish_angle * crate::mob::DEG_TO_RAD;
            let (s, c) = (
                hybrid_base::math::sin(f64::from(angle)),
                hybrid_base::math::cos(f64::from(angle)),
            );
            let dist = b.time_until_hooked as f32 * 0.1;
            let fish = Vec3::new(
                pos.x + f64::from(s * dist),
                f64::from(hybrid_base::math::floor(pos.y)) + 1.0,
                pos.z + f64::from(c * dist),
            );
            let below = BlockPos::containing(fish.x, fish.y - 1.0, fish.z);
            if t.level.block(below).is(hybrid_data::block::ids::WATER) {
                if own.next_float() < 0.15 {
                    t.cx.send_particles(
                        crate::level::particles::simple(names::particle_type::BUBBLE),
                        Vec3::new(fish.x, fish.y - f64::from(0.1_f32), fish.z),
                        1,
                        Vec3::new(f64::from(s), 0.1, f64::from(c)),
                        0.0,
                    );
                }
                let (px, pz) = (s * 0.04, c * 0.04);
                t.cx.send_particles(
                    crate::level::particles::simple(names::particle_type::FISHING),
                    fish,
                    0,
                    Vec3::new(f64::from(pz), 0.01, f64::from(-px)),
                    1.0,
                );
                t.cx.send_particles(
                    crate::level::particles::simple(names::particle_type::FISHING),
                    fish,
                    0,
                    Vec3::new(f64::from(-pz), 0.01, f64::from(px)),
                    1.0,
                );
            }
        } else {
            let pitch = 1.0 + (own.next_float() - own.next_float()) * 0.4;
            play_sound(
                t.env.out,
                None,
                pos,
                names::sound_event::ENTITY_FISHING_BOBBER_SPLASH,
                SoundSource::Neutral,
                0.25,
                pitch,
                crate::output::sound_seed(&t.level.seeds),
            );
            let y = pos.y + 0.5;
            let count = (1.0 + width * 20.0) as i32;
            for particle in [names::particle_type::BUBBLE, names::particle_type::FISHING] {
                t.cx.send_particles(
                    crate::level::particles::simple(particle),
                    Vec3::new(pos.x, y, pos.z),
                    count,
                    Vec3::new(f64::from(width), 0.0, f64::from(width)),
                    f64::from(0.2_f32),
                );
            }
            b.nibble = own.next_int_between_inclusive(20, 40);
            b.biting = true;
            // `onSyncedDataUpdated(DATA_BITING)`: the bobber dips.
            if let Some(mut e) = t.ents.store.get_mut(t.id) {
                let v = e.as_ref().velocity();
                let dip = -0.4 * (0.6 + synced.next_float() * 0.4);
                e.set_velocity(Vec3::new(v.x, f64::from(dip), v.z));
            }
            return true;
        }
    } else if b.time_until_lured > 0 {
        b.time_until_lured -= speed;
        let mut tease = 0.15_f32;
        if b.time_until_lured < 20 {
            tease += (20 - b.time_until_lured) as f32 * 0.05;
        } else if b.time_until_lured < 40 {
            tease += (40 - b.time_until_lured) as f32 * 0.02;
        } else if b.time_until_lured < 60 {
            tease += (60 - b.time_until_lured) as f32 * 0.01;
        }
        if own.next_float() < tease {
            let angle = own.next_float() * 360.0 * crate::mob::DEG_TO_RAD;
            let dist = 25.0 + own.next_float() * 35.0;
            let fish = Vec3::new(
                pos.x
                    + f64::from(hybrid_base::math::sin(f64::from(angle)))
                        * f64::from(dist)
                        * 0.1,
                f64::from(hybrid_base::math::floor(pos.y)) + 1.0,
                pos.z
                    + f64::from(hybrid_base::math::cos(f64::from(angle)))
                        * f64::from(dist)
                        * 0.1,
            );
            let below = BlockPos::containing(fish.x, fish.y - 1.0, fish.z);
            if t.level.block(below).is(hybrid_data::block::ids::WATER) {
                let count = 2 + own.next_int_bounded(2);
                t.cx.send_particles(
                    crate::level::particles::simple(names::particle_type::SPLASH),
                    fish,
                    count,
                    Vec3::new(f64::from(0.1_f32), 0.0, f64::from(0.1_f32)),
                    0.0,
                );
            }
        }
        if b.time_until_lured <= 0 {
            let mods = t.ents.hook_mods(t.id);
            b.fish_angle = mods.fish_angle(own);
            b.time_until_hooked = mods.bite_time(own);
        }
    } else {
        b.time_until_lured = t.ents.hook_mods(t.id).wait_time(own, b.lure_speed);
    }
    false
}

/// `calculateOpenWater`: the 5×5 layers from one below to two above are water then air.
fn open_water(level: &Level, pos: BlockPos) -> bool {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Layer {
        Above,
        Inside,
        Invalid,
    }
    let block_type = |p: BlockPos| {
        let state = level.block(p);
        if state.is_air() || state.is(hybrid_data::block::ids::LILY_PAD) {
            return Layer::Above;
        }
        let fluid = state.fluid_state();
        let source = !fluid.is_empty() && fluid.info().amount == 8 && !fluid.info().falling;
        if crate::mob::is_water(state) && source && state.collision_shape().is_empty() {
            Layer::Inside
        } else {
            Layer::Invalid
        }
    };
    let mut previous = Layer::Invalid;
    for y in -1..=2 {
        let mut layer: Option<Layer> = None;
        for dx in -2..=2 {
            for dz in -2..=2 {
                let t = block_type(BlockPos::new(pos.x + dx, pos.y + y, pos.z + dz));
                layer = Some(match layer {
                    None => t,
                    Some(l) if l == t => l,
                    Some(_) => Layer::Invalid,
                });
            }
        }
        match layer.unwrap_or(Layer::Invalid) {
            Layer::Above if previous == Layer::Invalid => return false,
            Layer::Inside if previous == Layer::Above => return false,
            Layer::Invalid => return false,
            l => previous = l,
        }
    }
    true
}

/// The experience orb of a catch at `pos`, caused by the fishing `owner` (Paper's `FISHING`).
fn catch_orb(
    level: &Level,
    ents: &mut Entities,
    network_ids: &NetworkIds,
    owner: EntityId,
    pos: Vec3,
    amount: i32,
) {
    let owner_uuid = ents.store.get(owner).map_or(0, |e| e.uuid());
    let reason = crate::hooks::codes::xp_orb_reason::FISHING;
    let cause = crate::output::orb_cause(reason, 0, owner_uuid);
    ents.with_orb_cause(cause, |ents| {
        crate::experience_orb::spawn(
            &level.seeds,
            ents,
            Some(level),
            network_ids,
            pos,
            Vec3::ZERO,
            amount,
        );
    });
}

/// `FishingHook.retrieve(rod)`: pulls a hooked entity, or catches the loot of a biting fish;
/// returns the rod damage.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn retrieve(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    network_ids: &NetworkIds,
    bobber: EntityId,
    owner: EntityId,
    rod: &ItemStack,
    hand: Hand,
) -> i32 {
    let _ = cx;
    if should_stop(ents, bobber, owner) {
        discard(ents, bobber);
        return 0;
    }
    let Some(d) = ents.missile(bobber).cloned() else {
        return 0;
    };
    let Some(b) = d.bobber.as_deref().cloned() else {
        return 0;
    };
    let Some((bpos, on_ground, network_id)) = ents.store.get(bobber).map(|e| {
        (
            e.pos(),
            e.flags().contains(EntityFlags::ON_GROUND),
            e.network_id().0,
        )
    }) else {
        return 0;
    };
    let opos = ents.store.get(owner).map_or(bpos, |e| e.pos());
    let state = if b.hooked.is_some() {
        "caught_entity"
    } else if b.nibble > 0 {
        "caught_fish"
    } else if on_ground {
        "in_ground"
    } else {
        "reel_in"
    };
    let uuid = ents.store.get(owner).map_or(0, |e| e.uuid());
    let hook = ents.store.get(bobber).map_or(0, |e| e.uuid());
    // Paper fires a catch's event per item with its experience, below.
    let mut catch = crate::hooks::FishCatch {
        hook,
        caught: b
            .hooked
            .and_then(|h| ents.store.get(h))
            .map_or(0, |e| e.uuid()),
        hand: hand_code(hand),
        ..crate::hooks::FishCatch::default()
    };
    if state != "caught_fish"
        && !env.hooks.player_fish(
            crate::hooks::HookWorld::split(level, ents),
            uuid,
            state,
            &mut catch,
        )
    {
        return 0;
    }
    let mut damage = 0;
    if let Some(hooked) = b.hooked {
        pull(ents, hooked, opos - bpos);
        let view = crate::advancements::view::snapshot(env.data, ents, hooked);
        let hooked_item = ents.item(hooked).map(|i| i.stack.clone());
        if let Some(view) = view
            && let Some(p) = ents.player_mut(owner)
        {
            p.advancements.trigger(
                crate::state::advancements::trigger::Event::FishingRodHooked(
                    rod.clone(),
                    view,
                    hooked_item,
                    Vec::new(),
                ),
            );
        }
        env.out.push(crate::output::Effect::Tracking {
            entity: bobber,
            with_self: false,
            packet: hybrid_protocol::SharedPacket::of(&EntityEvent {
                entity_id: network_id,
                event: 31,
            }),
        });
        damage = if ents.item(hooked).is_some() { 3 } else { 5 };
    } else if b.nibble > 0 {
        let items = fishing_loot(level, ents, env.types, bobber, owner, rod, &b, bpos);
        if let Some(view) = crate::advancements::view::snapshot(env.data, ents, bobber)
            && let Some(p) = ents.player_mut(owner)
        {
            p.advancements.trigger(
                crate::state::advancements::trigger::Event::FishingRodHooked(
                    rod.clone(),
                    view,
                    None,
                    items.clone(),
                ),
            );
        }
        let mut own = LegacyRandom::from_state(d.random_state);
        for stack in items {
            let (item_uuid, y_rot, _, item_random) = crate::seeds::new_item_entity(env.seeds);
            let amount = own.next_int_bounded(6) + 1;
            let world = crate::hooks::HookWorld::split(level, ents);
            let Some(amount) = catch_event(env, world, uuid, &mut catch, item_uuid, &stack, amount)
            else {
                if let Some(m) = ents.missile_mut(bobber) {
                    m.random_state = own.state();
                }
                return 0;
            };
            let uuid = item_uuid;
            let (xa, ya, za) = (opos.x - bpos.x, opos.y - bpos.y, opos.z - bpos.z);
            let velocity = Vec3::new(
                xa * 0.1,
                ya * 0.1 + (xa * xa + ya * ya + za * za).sqrt().sqrt() * 0.08,
                za * 0.1,
            );
            let fish = level.game_data().is_some_and(|data| {
                data.tags
                    .item(stack.item, hybrid_data::tags::item::FISHES)
            });
            env.out.push(crate::output::Effect::DropItem {
                dropper: None,
                random: item_random,
                uuid,
                pos: bpos,
                velocity,
                y_rot,
                pickup_delay: 0,
                stack,
            });
            if amount > 0 {
                let at = Vec3::new(opos.x, opos.y + 0.5, opos.z + 0.5);
                catch_orb(level, ents, network_ids, owner, at, amount);
            }
            if fish && let Some(p) = ents.player_mut(owner) {
                p.stats.award(crate::stats::custom::FISH_CAUGHT, 1);
            }
        }
        if let Some(m) = ents.missile_mut(bobber) {
            m.random_state = own.state();
        }
        damage = 1;
    }
    if on_ground {
        damage = 2;
    }
    discard(ents, bobber);
    damage
}

/// The `gameplay/fishing` loot of a catch (`LootContextParamSets.FISHING`).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn fishing_loot(
    level: &Level,
    ents: &Entities,
    types: &crate::state::damage::DamageTypes,
    bobber: EntityId,
    owner: EntityId,
    rod: &ItemStack,
    b: &Bobber,
    origin: Vec3,
) -> Vec<ItemStack> {
    let Some(data) = level.game_data() else {
        return Vec::new();
    };
    let table = names::loot_table::GAMEPLAY_FISHING;
    let luck_attr = crate::mob::attack::player_attribute(
        ents,
        owner,
        names::mob_effect::LUCK,
        0.0,
        -1024.0,
        1024.0,
    );
    let luck = b.luck as f32 + luck_attr as f32;
    let at = BlockPos::containing(origin.x, origin.y, origin.z);
    let biome: Option<String> = level
        .climate()
        .map(|c| c.biomes.get(level.biome(at)).name.clone());
    // Biome tags are not resolved here (the fishing tables list plain biomes).
    let biome_matches = |entry: &str| biome.as_deref() == Some(entry);
    let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let holder_set = |registry: &str, entry: &str| data.holder_set(registry, entry);
    let enchant_level = |name: &str| data.enchantment_level(rod, name);
    let this = hybrid_gamedata::predicate::EntityFacts {
        kind: Some(hybrid_data::entity::ids::FISHING_BOBBER),
        fishing_hook: Some(b.open_water),
        ..Default::default()
    };
    let none_level = |_: &str| 0;
    let entity = crate::loot::EntityLootContext {
        this,
        attacker: None,
        direct_attacker: None,
        last_damage_player: None,
        source: None,
        types,
        tags: data,
        attacker_enchantment_level: &none_level,
        ids: crate::loot::LootEntities::default(),
    };
    let world = crate::loot::LevelLootWorld::of(level, ents, Some(bobber));
    let ctx = crate::loot::LootContext {
        origin: Some(origin),
        this_entity: Some(bobber),
        tool: Some(rod),
        luck,
        enchantment_level: &enchant_level,
        item_in_tag: &item_in_tag,
        enchanting: Some(&data.enchanting),
        holder_set: &holder_set,
        biome: Some(&biome_matches),
        this_present: true,
        entity: Some(&entity),
        world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
        ..crate::loot::LootContext::empty()
    };
    let mut out = Vec::new();
    match data.loot.random_sequence(table) {
        Some(key) => level.with_random_sequence(key, |r| {
            data.loot.roll(level.game_data(), table, &ctx, r, &mut out);
        }),
        None => data.loot.roll(
            level.game_data(),
            table,
            &ctx,
            &mut LegacyRandom::new(0),
            &mut out,
        ),
    }
    out
}

/// The bobber has no NBT of its own (`addAdditionalSaveData` is empty).
pub fn save(_d: &MissileData, _out: &mut Compound) {}

/// A loaded bobber has no owner and goes on its first tick.
pub fn load(_d: &mut MissileData, _tag: &Compound) {}

/// The synched data: the hooked entity (8, network id plus one) and biting (9).
pub fn encode(w: &mut DataWriter<'_>, d: &MissileData) {
    let (hooked, biting) = d
        .bobber
        .as_deref()
        .map_or((0, false), |b| (b.hooked_network, b.biting));
    w.raw(8, crate::entity_data::serializer::INT, hooked == 0, |o| {
        hybrid_protocol::codec::write_varint(o, hooked);
    });
    w.boolean(9, biting, false);
}

/// The bobber of a player that leaves or dies goes with it.
pub fn drop_player_bobber(ents: &mut Entities, player: EntityId) {
    if let Some(b) = ents
        .player_mut(player)
        .and_then(|p| p.survival.fishing.take())
        && active_owner(ents, b) == Some(player)
    {
        discard(ents, b);
    }
}
