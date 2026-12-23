//! Lightning: `ServerLevel.tickThunder` (where a strike lands) and the `LightningBolt` entity
//! (fire, lightning rods, copper, and the entities it hits).

#![allow(
    clippy::cast_possible_wrap,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, ChunkPos, Vec3};
use hybrid_block::PosExt;
use hybrid_chunk::HeightmapKind;
use hybrid_data::entity::ids;
use hybrid_data::names;
use hybrid_world::entity::{EntityId, NewEntity};

use crate::block::redstone::{is_lightning_rod, strike_lightning_rod};
use crate::block::{fire, place, weather};
use crate::level::game_event::{GameEventContext, events};
use crate::mob::{Kind, MobContext, combat};
use crate::rules::Difficulty;
use crate::state::Entities;
use crate::state::Level;
use crate::state::damage::DamageSource;
use crate::survival::player::{self, Env};

/// `ServerLevel.tickThunder`: one strike in `1 / THUNDER_CHANCE` per spawning chunk and tick.
const THUNDER_CHANCE: i32 = 100_000;

/// `findLightningRod`: the search radius of the `lightning_rod` points of interest.
const ROD_RADIUS: i32 = 128;

pub use crate::state::lightning::LightningData;

pub use crate::state::lightning::StrikeInput;

/// `ServerLevel.tickThunder(chunk)` of one spawning chunk in entity ticking range.
pub fn tick_thunder(level: &mut Level, chunk: ChunkPos, input: StrikeInput) -> Option<EntityId> {
    let raining = level.is_raining();
    if !(raining && level.is_thundering() && level.random().next_int_bounded(THUNDER_CHANCE) == 0) {
        return None;
    }
    let column = level.block_random_pos(chunk.x * 16, 0, chunk.z * 16, 15);
    strike(level, column, input)
}

/// The strike of `tickThunder` in the column of `column` after its chance roll: the target
/// (`findLightningTargetAround`), `isRainingAt`, the skeleton trap and the bolt.
pub fn strike(level: &mut Level, column: BlockPos, input: StrikeInput) -> Option<EntityId> {
    let pos = find_target_around(level, column);
    if !level.is_raining_at(pos) {
        return None;
    }
    let trap = input.spawn_mobs
        && level.random().next_double()
            < f64::from(effective_difficulty(level, pos, input.clock_time)) * 0.01
        && !crate::block::place::tags::LIGHTNING_RODS
            .has(level.game_data(), level.block(pos.below()));
    let center = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    let cause = if trap {
        crate::hooks::codes::lightning_cause::TRAP
    } else {
        crate::hooks::codes::lightning_cause::WEATHER
    };
    if !may_strike(level, center, trap, cause) {
        return None;
    }
    if trap {
        // `SkeletonHorse` (`setTrap(true)`, `setAge(0)`) at the block corner, without
        // `finalizeSpawn`: its `SkeletonTrapGoal` springs when a player comes near.
        let mut horse = crate::state::MobData::new(
            Kind::SkeletonHorse,
            crate::seeds::new_entity_seed(&level.seeds),
        );
        crate::mob::fam::companion::st_mut(&mut horse).trap = true;
        horse.age = 0;
        horse.baby = false;
        let uuid = crate::seeds::new_uuid(&level.seeds);
        let at = Vec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
        let network_ids = std::sync::Arc::clone(level.network_ids_arc());
        let rot = hybrid_world::entity::Rotation::default();
        crate::mob::spawn(&mut level.entities, &network_ids, uuid, at, rot, horse);
    }
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    let id = spawn(level, at, trap);
    level
        .spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, 0)
        .then_some(id)
}

/// Whether plugins let lightning strike at `pos` (`LIGHTNING_STRIKE`, Bukkit's
/// `LightningStrikeEvent`; `cause` from `lightning_cause`). `true` when no plugin listens.
pub fn may_strike(level: &Level, pos: Vec3, visual_only: bool, cause: u32) -> bool {
    may_strike_as(level, pos, visual_only, cause, 0)
}

/// [`may_strike`] of a bolt whose UUID was given out before it strikes (a plugin's queued
/// strike): the event names it, as Paper's names the bolt it then adds.
pub fn may_strike_as(level: &Level, pos: Vec3, visual_only: bool, cause: u32, bolt: u128) -> bool {
    crate::block::hook_events::passes(level, crate::hooks::EventKind::LightningStrike, |base| {
        crate::hooks::Event {
            to: crate::hooks::Place::at(pos),
            flags: u32::from(visual_only),
            cause,
            entity: bolt,
            ..base
        }
    })
}

/// Adds a lightning bolt at `pos` (`EntityTypes.LIGHTNING_BOLT.create`): it draws its seed and
/// flashes from its own random.
pub fn spawn(level: &mut Level, pos: Vec3, visual_only: bool) -> EntityId {
    spawn_with(level, pos, visual_only, None)
}

/// [`spawn`] of a bolt whose UUID was given out before it was added (a plugin's queued strike).
pub fn spawn_as(level: &mut Level, pos: Vec3, visual_only: bool, uuid: u128) -> EntityId {
    spawn_with(level, pos, visual_only, Some(uuid))
}

fn spawn_with(level: &mut Level, pos: Vec3, visual_only: bool, uuid: Option<u128>) -> EntityId {
    let network_ids = std::sync::Arc::clone(level.network_ids_arc());
    spawn_into(
        &level.seeds,
        &mut level.entities,
        &network_ids,
        (pos, visual_only),
        uuid,
    )
}

/// [`spawn`] into the entities of a level (from inside an entity's tick).
pub fn spawn_in(
    seeds: &crate::seeds::Seeds,
    ents: &mut Entities,
    network_ids: &hybrid_world::entity::NetworkIds,
    pos: Vec3,
    visual_only: bool,
) -> EntityId {
    spawn_into(seeds, ents, network_ids, (pos, visual_only), None)
}

fn spawn_into(
    seeds: &crate::seeds::Seeds,
    ents: &mut Entities,
    network_ids: &hybrid_world::entity::NetworkIds,
    (pos, visual_only): (Vec3, bool),
    uuid: Option<u128>,
) -> EntityId {
    let mut random = LegacyRandom::new(crate::seeds::new_entity_seed(seeds));
    let seed = random.next_long();
    let flashes = random.next_int_bounded(3) + 1;
    // The bolt's random took the entity's seed: the UUID takes none.
    let uuid = uuid.unwrap_or_else(|| crate::seeds::new_uuid(seeds));
    let network_id = network_ids.next();
    ents.spawn_bolt(
        NewEntity::new(ids::LIGHTNING_BOLT, network_id, uuid, pos),
        LightningData {
            life: 2,
            seed,
            flashes,
            visual_only,
            random,
            blocks_set_on_fire: 0,
            hit_entities: Vec::new(),
            cause: None,
        },
    )
}

/// `ServerLevel.findLightningTargetAround`: the nearest lightning rod on top of its column, else
/// a random living entity under the open sky above the column, else the column's top.
pub fn find_target_around(level: &mut Level, column: BlockPos) -> BlockPos {
    let mut center = BlockPos::new(
        column.x,
        level.heightmap_y(HeightmapKind::MotionBlocking, column),
        column.z,
    );
    if let Some(rod) = find_lightning_rod(level, center) {
        return rod.above();
    }
    // `AABB.encapsulatingFullBlocks(center, center.atY(maxY + 1)).inflate(3)`.
    let area = Aabb::new(
        f64::from(center.x) - 3.0,
        f64::from(center.y) - 3.0,
        f64::from(center.z) - 3.0,
        f64::from(center.x) + 4.0,
        f64::from(level.max_y()) + 2.0 + 3.0,
        f64::from(center.z) + 4.0,
    );
    let mut found = Vec::new();
    level
        .entities
        .store
        .for_each_in(&area, false, |id| found.push(id));
    found.retain(|&id| {
        living_alive(&level.entities, id)
            && level
                .entities
                .store
                .get(id)
                .is_some_and(|e| level.light(block_position(e.pos())).0 >= 15)
    });
    if !found.is_empty() {
        let pick = level
            .random()
            .next_int_bounded(i32::try_from(found.len()).unwrap_or(i32::MAX));
        let id = found[usize::try_from(pick).unwrap_or(0)];
        if let Some(e) = level.entities.store.get(id) {
            return block_position(e.pos());
        }
    }
    if center.y == level.min_y() - 1 {
        center = center.above().above();
    }
    center
}

/// `findLightningRod`: the closest lightning rod point of interest within 128 blocks that is
/// the top block of its column (`WORLD_SURFACE`). A rod can only pass that test on top of its
/// column, so the columns' tops of the loaded chunks are searched; ties go to the first in
/// Vanilla's chunk order (`ChunkPos.rangeClosed`: x fastest).
pub fn find_lightning_rod(level: &Level, center: BlockPos) -> Option<BlockPos> {
    let chunk_radius = ROD_RADIUS.div_euclid(16) + 1;
    let c = center.chunk();
    let mut best: Option<(i64, BlockPos)> = None;
    for cz in c.z - chunk_radius..=c.z + chunk_radius {
        for cx in c.x - chunk_radius..=c.x + chunk_radius {
            let Some(chunk) = level.chunks.chunk(ChunkPos::new(cx, cz)) else {
                continue;
            };
            let Some(heights) = chunk.chunk.heightmaps().get(HeightmapKind::WorldSurface) else {
                continue;
            };
            let min_y = chunk.chunk.min_y();
            for z in 0..16u32 {
                for x in 0..16u32 {
                    let pos = BlockPos::new(
                        cx * 16 + x as i32,
                        heights.get(x, z) as i32 + min_y - 1,
                        cz * 16 + z as i32,
                    );
                    let (dx, dy, dz) = (
                        i64::from(pos.x - center.x),
                        i64::from(pos.y - center.y),
                        i64::from(pos.z - center.z),
                    );
                    let radius = i64::from(ROD_RADIUS);
                    if dx.abs() > radius || dz.abs() > radius {
                        continue;
                    }
                    let distance = dx * dx + dy * dy + dz * dz;
                    if distance > radius * radius
                        || best.is_some_and(|(d, _)| d <= distance)
                        || !is_lightning_rod(level.block(pos))
                    {
                        continue;
                    }
                    best = Some((distance, pos));
                }
            }
        }
    }
    best.map(|(_, pos)| pos)
}

/// `getCurrentDifficultyAt(pos).getEffectiveDifficulty()`.
fn effective_difficulty(level: &Level, pos: BlockPos, clock_time: i64) -> f32 {
    let (inhabited, moon) = level
        .chunks
        .inhabited_time(pos.chunk())
        .map_or((0, 0.0), |t| (t, level.settings.moon_brightness));
    crate::level::difficulty::DifficultyInstance::new(
        level.settings.difficulty,
        clock_time,
        inhabited,
        moon,
    )
    .effective
}

/// `Entity.blockPosition()`.
fn block_position(p: Vec3) -> BlockPos {
    BlockPos::containing(p.x, p.y, p.z)
}

/// `instanceof LivingEntity && isAlive()`.
fn living_alive(ents: &Entities, id: EntityId) -> bool {
    if let Some(p) = ents.player(id) {
        return p.survival.health > 0.0;
    }
    ents.mob(id).is_some_and(super::mob::MobData::is_alive)
}

/// `isAlive()` of the entities lightning can hit.
pub(crate) fn alive(ents: &Entities, id: EntityId) -> bool {
    if let Some(item) = ents.item(id) {
        return item.health > 0;
    }
    living_alive(ents, id)
        || ents.experience_orb(id).is_some()
        || ents.boat(id).is_some()
        || ents.minecart(id).is_some()
        || ents.decor(id).is_some()
}

/// `LightningBolt.tick`. Fills `hits` with the entities to strike (`thunderHit`, see
/// [`thunder_hit`]) in Vanilla's order; the bolt removes itself when its last flash ends.
pub fn tick(level: &mut Level, id: EntityId, hits: &mut Vec<EntityId>) {
    let level_data = level.game_data_arc().cloned();
    hits.clear();
    let Some(pos) = level.entities.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some(first) = level.entities.bolt_mut(id).map(|b| b.life == 2) else {
        return;
    };
    if first {
        if matches!(
            level.settings.difficulty,
            Difficulty::Normal | Difficulty::Hard
        ) {
            spawn_fire(level, id, pos, 4);
        }
        // `getStrikePosition`: the block the bolt stands on.
        let strike = BlockPos::containing(pos.x, pos.y - 1.0e-6, pos.z);
        strike_lightning_rod(level, strike);
        clear_copper(level, strike);
        level.game_event(
            events().lightning_strike,
            pos,
            GameEventContext::of(Some(id)),
        );
    }
    let Some(bolt) = level.entities.bolt_mut(id) else {
        return;
    };
    bolt.life -= 1;
    if bolt.life < 0 {
        if bolt.flashes == 0 {
            strike_triggers(level_data.as_deref(), &mut level.entities, id, pos);
            level.despawn_for(id, crate::gameplay_actions::remove_cause::DESPAWN);
            return;
        }
        if bolt.life < -bolt.random.next_int_bounded(10) {
            bolt.flashes -= 1;
            bolt.life = 1;
            bolt.seed = bolt.random.next_long();
            spawn_fire(level, id, pos, 0);
        }
    }
    let Some(bolt) = level.entities.bolt_mut(id) else {
        return;
    };
    if bolt.life < 0 || bolt.visual_only {
        return;
    }
    let area = Aabb::new(
        pos.x - 3.0,
        pos.y - 3.0,
        pos.z - 3.0,
        pos.x + 3.0,
        pos.y + 6.0 + 3.0,
        pos.z + 3.0,
    );
    let ents = &level.entities;
    ents.store.for_each_in(&area, false, |other| {
        if other != id && alive(ents, other) {
            hits.push(other);
        }
    });
    let mut cause = None;
    if let Some(bolt) = level.entities.bolt_mut(id) {
        for &h in hits.iter() {
            if !bolt.hit_entities.contains(&h) {
                bolt.hit_entities.push(h);
            }
        }
        cause = bolt.cause;
    }
    // `CHANNELED_LIGHTNING` of the player who caused the bolt, with the entities of this flash.
    if let Some(player) = cause {
        let kind = crate::state::advancements::trigger::TriggerKind::CHANNELED_LIGHTNING;
        crate::advancements::view::fire(&mut level.entities, player, kind, |ents| {
            crate::state::advancements::trigger::Event::ChanneledLightning(
                crate::advancements::view::snapshots(level_data.as_deref(), ents, hits.as_slice()),
            )
        });
    }
}

/// The `lightning_strike` trigger when the bolt goes: the players closer than 256 blocks, with
/// the alive entities around that no flash struck.
fn strike_triggers(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    pos: Vec3,
) {
    use crate::advancements::trigger::{Event, TriggerKind};
    use crate::advancements::view;
    let kind = TriggerKind::LIGHTNING_STRIKE;
    let players: Vec<EntityId> = ents
        .all_players()
        .map(|(p, _)| p)
        .filter(|&p| {
            view::listens(ents, p, kind)
                && ents
                    .store
                    .get(p)
                    .is_some_and(|e| e.pos().distance_to_sqr(pos) < 256.0 * 256.0)
        })
        .collect();
    if players.is_empty() {
        return;
    }
    let area = Aabb::new(
        pos.x - 15.0,
        pos.y - 15.0,
        pos.z - 15.0,
        pos.x + 15.0,
        pos.y + 6.0 + 15.0,
        pos.z + 15.0,
    );
    let hit = ents
        .bolt(id)
        .map(|b| b.hit_entities.clone())
        .unwrap_or_default();
    let mut viewers = Vec::new();
    ents.store.for_each_in(&area, false, |other| {
        if other != id && alive(ents, other) && !hit.contains(&other) {
            viewers.push(other);
        }
    });
    let Some(bolt) = view::snapshot(data, ents, id) else {
        return;
    };
    let around = view::snapshots(data, ents, &viewers);
    for p in players {
        if let Some(p) = ents.player_mut(p) {
            p.advancements
                .trigger(Event::LightningStrike(bolt.clone(), around.clone()));
        }
    }
}

/// `LightningBolt.spawnFire(additionalSources)`: fire at the bolt and at random blocks around
/// it, drawn from the bolt's random.
fn spawn_fire(level: &mut Level, id: EntityId, pos: Vec3, additional: i32) {
    let Some(mut random) = level
        .entities
        .bolt_mut(id)
        .filter(|b| !b.visual_only)
        .map(|b| b.random.clone())
    else {
        return;
    };
    let at = block_position(pos);
    if !fire::can_spread_fire_around(level, at) {
        return;
    }
    let bolt = level.entities.store.get(id).map_or(0, |e| e.uuid());
    let place_fire = |level: &mut Level, target: BlockPos| {
        let state = place::fire_state(level.game_data(), &*level, target);
        if level.block(target).is_air()
            && level.can_survive(state, target)
            && crate::block::hook_events::may_ignite(
                level,
                target,
                crate::hooks::codes::ignite_cause::LIGHTNING,
                bolt,
                0,
            )
        {
            level.set_block_and_update(target, state);
            return 1;
        }
        0
    };
    let mut set = place_fire(level, at);
    for _ in 0..additional {
        let x = random.next_int_bounded(3) - 1;
        let y = random.next_int_bounded(3) - 1;
        let z = random.next_int_bounded(3) - 1;
        set += place_fire(level, at.offset(x, y, z));
    }
    if let Some(bolt) = level.entities.bolt_mut(id) {
        bolt.random = random;
        bolt.blocks_set_on_fire += set;
    }
}

/// `LightningBolt.clearCopperOnLightningStrike`: struck copper loses its oxidation, and random
/// walks from it (level random) scrape one stage off the copper they reach.
fn clear_copper(level: &mut Level, struck: BlockPos) {
    let block = level.block(struck).block();
    let weathering = weather::is_weathering_copper(block);
    if !weathering && !weather::is_waxed_copper(block) {
        return;
    }
    if weathering && let Some(first) = weather::copper_first(level.block(struck)) {
        level.set_block_and_update(struck, first);
    }
    let strikes = level.random().next_int_bounded(3) + 3;
    for _ in 0..strikes {
        let steps = level.random().next_int_bounded(8) + 1;
        let mut work = struck;
        for _ in 0..steps {
            match random_step_cleaning_copper(level, work) {
                Some(next) => work = next,
                None => break,
            }
        }
    }
}

/// `randomStepCleaningCopper`: up to 10 random blocks of the cube around `pos`
/// (`BlockPos.randomInCube`); the first copper one goes back one stage.
fn random_step_cleaning_copper(level: &mut Level, pos: BlockPos) -> Option<BlockPos> {
    for _ in 0..10 {
        let x = level.random().next_int_bounded(3) - 1;
        let y = level.random().next_int_bounded(3) - 1;
        let z = level.random().next_int_bounded(3) - 1;
        let candidate = pos.offset(x, y, z);
        let state = level.block(candidate);
        if weather::is_weathering_copper(state.block()) {
            if let Some(previous) = weather::copper_previous(state) {
                level.set_block_and_update(candidate, previous);
            }
            level.level_event(None, 3002, candidate, -1);
            return Some(candidate);
        }
    }
    None
}

/// [`thunder_hit`] of a player: its hurt and burning lend the world to the plugins' events.
fn thunder_hit_player(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    bolt: EntityId,
) {
    let bolt = ents.store.get(bolt).map_or(0, |e| e.uuid());
    let spares = &mut cx.lend_spares;
    player::lend_player(
        Some(level),
        ents,
        env,
        spares,
        target,
        |entity, data, env| {
            player::thunder_hit(entity, data, env, bolt);
        },
    );
}

/// `Entity.thunderHit` and its overrides: one more fire tick (eight seconds of fire when that
/// reached zero) and 5 lightning damage; creepers become charged.
///
/// Pigs and villagers convert (zombified piglin, witch); mooshrooms, turtles and copper golems
/// react on their own. `bolt` is the striking bolt (a copper golem loses one oxidation stage
/// per bolt, not per flash).
pub fn thunder_hit(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    bolt: EntityId,
) {
    if ents.player(target).is_some() {
        return thunder_hit_player(level, ents, env, cx, target, bolt);
    }
    let source = DamageSource::of(env.types.lightning_bolt);
    let invulnerable = crate::mob::entity_nbt::is_invulnerable(ents, target);
    if let Some(d) = ents.item_mut(target) {
        // One more fire tick; a fresh item (-1 in Vanilla, kept as 0 here) burns 8 seconds.
        if d.fire_ticks <= 0 {
            d.fire_ticks = 160;
        } else {
            d.fire_ticks += 1;
        }
        // `hurtServer(lightningBolt, 5)`: `Invulnerable` and `damage_resistant` keep it off.
        if invulnerable
            || !crate::item::can_be_hurt_by(&d.stack, env.types, env.types.lightning_bolt)
        {
            return;
        }
        // Bukkit's `EntityDamageByEntityEvent` with the bolt as the damager (as Paper fires it).
        let by_bolt = DamageSource {
            direct: Some(bolt),
            ..source
        };
        let Some(amount) =
            crate::mob::combat::plugin_damage(Some(level), ents, env, target, &by_bolt, 5.0)
        else {
            return;
        };
        let Some(d) = ents.item_mut(target) else {
            return;
        };
        d.health = item_health_after(d.health, amount);
        let destroyed = d.health <= 0;
        let contents = if destroyed {
            crate::item_entity::take_destroyed_contents(&mut d.stack)
        } else {
            Vec::new()
        };
        let Some(pos) = ents.store.get(target).map(|e| e.pos()) else {
            return;
        };
        crate::output::game_event(env.out, events().entity_damage, pos, None);
        if destroyed {
            // `Item.onDestroyed`: a bundle's or a shulker box's contents drop.
            for stack in contents {
                let (uuid, y_rot, velocity, random) = crate::seeds::new_item_entity(env.seeds);
                env.out.push(crate::output::Effect::DropItem {
                    dropper: None,
                    random,
                    uuid,
                    pos,
                    velocity,
                    y_rot,
                    pickup_delay: 0,
                    stack,
                });
            }
            // `discard` of a destroyed item: Paper reports its death.
            cx.discard_causes
                .insert(target, crate::gameplay_actions::remove_cause::DEATH);
            cx.discarded.push(target);
        }
        return;
    }
    if let Some(d) = ents.experience_orb_mut(target) {
        // `ExperienceOrb.hurtServer`: the bolt's 5 damage is an orb's whole health.
        d.health -= 5;
        if d.health <= 0 {
            cx.discarded.push(target);
        }
        return;
    }
    if ents.minecart(target).is_some() {
        crate::minecart::hurt(ents, env, cx, target, source, 5.0);
        return;
    }
    if ents.boat(target).is_some() {
        crate::vehicle::hurt_boat(ents, env, cx, target, source, 5.0);
        return;
    }
    if ents.decor(target).is_some() {
        // `BlockAttachedEntity.thunderHit` does nothing, cushions break; markers, displays and
        // interactions take no damage (`Entity.thunderHit` ignites them only).
        crate::decoration::thunder_hit(level, ents, env, cx, target, None);
        return;
    }
    let Some(kind) = ents.mob(target).filter(|m| m.is_alive()).map(|m| m.kind) else {
        return;
    };
    // `MushroomCow.thunderHit`: a bolt converts a mooshroom only once over all its flashes.
    if kind == Kind::Mooshroom {
        let uuid = ents.store.get(bolt).map_or(0, |e| e.uuid());
        if !crate::mob::fam::wildlife::mooshroom::new_bolt(ents, target, uuid) {
            return;
        }
    }
    if kind.family() != crate::mob::Family::Classic {
        let mut h = crate::mob::fam::Hurt {
            level,
            ents,
            env,
            cx,
            target,
            source,
        };
        if crate::mob::fam::thunder_hit(&mut h, kind) {
            discard_converted(ents, cx, target);
            return;
        }
    }
    if kind == Kind::Pig && pig_struck(level, ents, env, cx, target) {
        discard_converted(ents, cx, target);
        return;
    }
    let Some(m) = ents.mob_mut(target) else {
        return;
    };
    m.fire_ticks += 1;
    if m.fire_ticks == 0 {
        // `igniteForSeconds(8)`: scaled by the burning time, clears the freezing; Bukkit's
        // `EntityCombustByEntityEvent` of the bolt.
        let by = crate::hook_events::Combuster::of(ents, Some(bolt));
        if let Some(ticks) = crate::hook_events::combust_of(Some(level), ents, target, 160, by)
            && let Some(m) = ents.mob_mut(target)
        {
            crate::mob::attack::ignite_mob(env.data, m, ticks);
        }
    }
    let Some(m) = ents.mob(target) else {
        return;
    };
    let creeper = m.kind == Kind::Creeper;
    if let Some(mut e) = ents.store.get_mut(target) {
        e.mark_data_dirty();
    }
    combat::hurt(level, ents, env, cx, target, source, 5.0);
    // Bukkit's `CreeperPowerEvent` of the bolt.
    if creeper
        && crate::gameplay_actions::allowed(
            ents,
            crate::gameplay_actions::action::CREEPER_POWER,
            target,
            |a| {
                a.other_of(ents, Some(bolt))
                    .cause(crate::gameplay_actions::power_cause::LIGHTNING)
            },
        )
        && let Some(c) = ents
            .mob_mut(target)
            .and_then(crate::mob::fam::classic::try_creeper_mut)
    {
        c.powered = true;
    }
    if kind == Kind::CopperGolem {
        let bolt = ents.store.get(bolt).map_or(0, |e| e.network_id().0);
        crate::mob::fam::mount::copper_golem::thunder_hit(ents, target, bolt);
    }
}

/// `convertTo` discards the struck mob at once (it does not wait for its next tick).
fn discard_converted(ents: &Entities, cx: &mut MobContext, target: EntityId) {
    if ents.mob(target).is_some_and(|m| m.removed) && !cx.discarded.contains(&target) {
        cx.discarded.push(target);
    }
}

/// `Pig.thunderHit`: a zombified piglin outside peaceful (with the equipment drawn from the
/// pig's random, persistent). `false`: the pig takes the plain hit.
fn pig_struck(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
) -> bool {
    if env.difficulty == Difficulty::Peaceful {
        return false;
    }
    let Some(mut random) = ents.mob_mut(target).map(|m| m.random.clone()) else {
        return false;
    };
    let mut t = crate::mob::Tick {
        level,
        ents,
        env,
        cx,
        id: target,
    };
    let new = crate::mob::fam::undead::convert_to(
        &mut t,
        Kind::ZombifiedPiglin,
        false,
        true,
        crate::hooks::codes::transform_reason::LIGHTNING,
        |z| {
            // `populateDefaultEquipmentSlots(pig.getRandom(), ...)`.
            let item = if random.next_int_bounded(20) == 0 {
                names::item::GOLDEN_SPEAR
            } else {
                names::item::GOLDEN_SWORD
            };
            z.equipment.set(
                crate::item::EquipmentSlot::MainHand,
                crate::mob::equipment::stack(item),
            );
            z.persistent = true;
        },
    );
    new.is_some()
}

/// `ItemEntity.hurtServer`: `health = (int) (health - amount)`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's (int) cast; `as` saturates"
)]
fn item_health_after(health: i16, amount: f32) -> i16 {
    (f32::from(health) - amount) as i16
}
