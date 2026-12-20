//! Mob spawners (`SpawnerBlockEntity` with `BaseSpawner`) and what trial spawners share with
//! them: the spawn data (`SpawnData` with its custom spawn rules), weighted spawn potentials,
//! the player-in-range check and creating a mob from spawn data.
//!
//! Spawn data is kept as its NBT (`SpawnData.CODEC`) so stored spawners round-trip unchanged;
//! only entity types with a [`Kind`] can be spawned, other types make the spawner wait for its
//! next delay as if the entity could not be created.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, MobKinds, MobNbt, MobUndead, Spawn};

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_data::entity::EntityTypeId;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::{Dimensions, EntityId};

use super::BlockBehaviour;
use crate::game_events::events;
use crate::item::EquipmentSlot;
use crate::mob_kind::Kind;
use crate::output::GameEventContext;
use crate::physics;
use crate::rules::Difficulty;
use crate::spawn_data::Category;
use crate::state::Level;
use crate::state::environment::Environment;
use crate::state::level::block_entity::BlockEntity;
use crate::state::mob::MobData;
pub use hybrid_gamedata::spawn_data::{CustomSpawnRules, SpawnData, SpawnPotentials};

pub use crate::state::block::spawner::{MobSpawner, SpawnerEnv};

impl Default for SpawnerEnv {
    fn default() -> Self {
        SpawnerEnv {
            env: Environment::default(),
            difficulty: Difficulty::Normal,
            spawner_blocks_work: true,
            spawn_mobs: true,
            spawn_monsters: true,
        }
    }
}

/// `EquipmentUser.equip(lootTable, params, dropChances)` of a mob at `at` (`ORIGIN` and
/// `THIS_ENTITY`): the table's items (its random sequence, else the level random) go to their
/// `equippable` slot or the main hand, one item per slot, with the slot's drop chance.
pub fn equip_from_table(
    level: &mut Level,
    mob: &mut MobData,
    at: Vec3,
    table: &str,
    chances: &[(EquipmentSlot, f32)],
) {
    let level_data = level.game_data_arc().cloned();
    let Some(data) = level_data.as_deref() else {
        return;
    };
    let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let holder_set = |registry: &str, entry: &str| data.holder_set(registry, entry);
    let ctx = crate::loot::LootContext {
        origin: Some(at),
        item_in_tag: &item_in_tag,
        enchanting: Some(&data.enchanting),
        holder_set: &holder_set,
        this_present: true,
        ..crate::loot::LootContext::empty()
    };
    let mut items = Vec::new();
    match data.loot.random_sequence(table) {
        Some(key) => {
            level.with_random_sequence(key, |r| {
                data.loot
                    .roll(level_data.as_deref(), table, &ctx, r, &mut items);
            });
        }
        None => data.loot.roll(
            level_data.as_deref(),
            table,
            &ctx,
            level.random(),
            &mut items,
        ),
    }
    let mut inserted: Vec<EquipmentSlot> = Vec::new();
    for mut stack in items {
        if stack.is_empty() {
            continue;
        }
        // `resolveSlot`: the `equippable` slot, else the main hand; each slot once.
        let own = crate::item::equippable_slot(&stack).unwrap_or(EquipmentSlot::MainHand);
        if inserted.contains(&own) {
            continue;
        }
        // `EquipmentSlot.limit`: armour, body and saddle slots hold one item.
        if !matches!(own, EquipmentSlot::MainHand | EquipmentSlot::OffHand) {
            stack.count = stack.count.min(1);
        }
        mob.equipment.set(own, stack);
        if let Some(&(_, chance)) = chances.iter().find(|(s, _)| *s == own) {
            mob.equipment.set_drop_chance(own, chance);
        }
        inserted.push(own);
    }
}

/// `CustomSpawnRules.isValidPosition`: block light and effective sky light within the ranges.
pub fn custom_rules_valid(level: &Level, rules: CustomSpawnRules, pos: BlockPos) -> bool {
    let (sky, block) = level.light(pos);
    let sky = sky - level.spawner_env.env.sky_darken;
    let within = |(lo, hi): (i32, i32), v: i32| (lo..=hi).contains(&v);
    within(rules.block_light, block) && within(rules.sky_light, sky)
}

/// `Level.hasNearbyAlivePlayer(x, y, z, range)`: a living non-spectator player closer than
/// `range` (any distance for a negative range). Only players within the range on X and Z can
/// be closer, and the player regions find all of them (`players_around`); the
/// answer does not depend on the order, so it is Vanilla's without a look at every player
/// (every spawner asks it every tick).
pub fn has_nearby_alive_player(level: &Level, pos: Vec3, range: f64) -> bool {
    let ents = &level.entities;
    let near = |id: EntityId, p: &crate::state::PlayerData| {
        if p.unseen() || p.survival.is_dead_or_dying() || !ents.affects_spawning(id) {
            return false;
        }
        let Some(e) = ents.store.get(id) else {
            return false;
        };
        range < 0.0 || e.pos().distance_to_sqr(pos) < range * range
    };
    if range < 0.0 {
        return ents.all_players().any(|(id, p)| near(id, p));
    }
    let mut found = false;
    ents.store.players_around(pos, range, |id| {
        found = ents.player(id).is_some_and(|p| near(id, p));
        found
    });
    found
}

/// The block's centre (`Vec3.atCenterOf`).
pub fn center(pos: BlockPos) -> Vec3 {
    Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    )
}

/// `EntityType.getSpawnAABB(x, y, z)`: the type's box scaled by its `spawnDimensionsScale`
/// (slimes and magma cubes 4, sulfur cubes 2: room for the largest cube), in float.
pub fn spawn_aabb(type_id: EntityTypeId, pos: Vec3) -> Aabb {
    use hybrid_data::entity::ids as types;
    let scale: f32 = if type_id == types::SLIME || type_id == types::MAGMA_CUBE {
        4.0
    } else if type_id == types::SULFUR_CUBE {
        2.0
    } else {
        1.0
    };
    let d = Dimensions::of(type_id);
    let half = f64::from(scale * d.width / 2.0);
    let height = f64::from(scale * d.height);
    Aabb::new(
        pos.x - half,
        pos.y,
        pos.z - half,
        pos.x + half,
        pos.y + height,
        pos.z + half,
    )
}

/// `Level.noCollision(type.getSpawnAABB(x, y, z))`: blocks, boats and shulkers.
pub fn no_collision_at(level: &Level, type_id: EntityTypeId, pos: Vec3) -> bool {
    let aabb = spawn_aabb(type_id, pos);
    let mut scratch = Vec::new();
    if !physics::no_collision(&level.view(), &aabb, &mut scratch) {
        return false;
    }
    // `getEntityCollisions(null, box)`: boats and living shulkers are solid.
    let mut solid = false;
    level.entities.store.for_each_in(&aabb, false, |id| {
        solid |= level.entities.boat(id).is_some()
            || level
                .entities
                .mob(id)
                .is_some_and(|m| m.kind == Kind::Shulker && m.is_alive());
    });
    !solid
}

/// `SpawnPlacements.checkSpawnRules(type, level, SPAWNER or TRIAL_SPAWNER, pos, random)`:
/// nothing that is not allowed in Peaceful spawns there (no random drawn), then the type's own
/// placement predicate (blazes, silverfish and slimes any light, magma cubes always, most
/// monsters darkness except for trial spawners, animals grass and light).
pub fn spawner_spawn_rules(level: &mut Level, kind: Kind, pos: BlockPos, trial: bool) -> bool {
    let name = kind.type_id().info().name;
    if level.spawner_env.difficulty == Difficulty::Peaceful
        && !Game::allowed_in_peaceful(name.trim_start_matches("minecraft:"))
    {
        return false;
    }
    let env = level.spawner_env.env;
    let mut random = level.random().clone();
    let ok = Game::check_spawn_rules(
        level,
        &env,
        kind,
        pos,
        &mut random,
        if trial {
            crate::spawn_data::SpawnReason::TrialSpawner
        } else {
            crate::spawn_data::SpawnReason::Spawner
        },
    );
    *level.random() = random;
    ok
}

/// Creates the mob of `data` at `pos` (`EntityType.loadEntityRecursive`): a fresh mob for an
/// entity with only its id, else the mob read from the entity NBT. `None` for types without
/// mob behaviour or broken data.
pub fn create_mob(level: &mut Level, data: &SpawnData, pos: Vec3) -> Option<(MobData, Vec3)> {
    let kind = Kind::of(data.entity_type()?)?;
    // The new entity's random takes the next seed of the entity seed stream.
    let seed = crate::seeds::new_entity_seed(&level.seeds);
    let entity = data.entity()?;
    if entity.len() <= 1 {
        return Some((MobData::new(kind, seed), pos));
    }
    let mut tag = entity.clone();
    if tag.get("Pos").is_none() {
        tag.insert(
            "Pos",
            List(vec![
                Tag::Double(pos.x),
                Tag::Double(pos.y),
                Tag::Double(pos.z),
            ]),
        );
    }
    let loaded = Game::load_mob(&tag, seed)?;
    Some((loaded.data, loaded.pos))
}

/// `BaseSpawner.serverTick` for an entity that is not a mob (primed TNT, items, minecarts, …):
/// created from the spawn data at `at` (its constructor takes the next entity seed and a
/// UUID), refused when `max_nearby` entities of its type are around the spawner, turned to a
/// random yaw (level random) and added. `None`: the caller delays the spawner and stops.
fn spawn_other(
    level: &mut Level,
    data: &SpawnData,
    type_id: EntityTypeId,
    at: Vec3,
    pos: BlockPos,
    spawn_range: i32,
    max_nearby: i32,
) -> Option<EntityId> {
    let mut tag = data.entity()?.clone();
    let (uuid, seed) = level.new_uuid_and_seed();
    let range = f64::from(spawn_range);
    let area = Aabb::new(
        f64::from(pos.x) - range,
        f64::from(pos.y) - range,
        f64::from(pos.z) - range,
        f64::from(pos.x + 1) + range,
        f64::from(pos.y + 1) + range,
        f64::from(pos.z + 1) + range,
    );
    let mut nearby = 0;
    level.entities.store.for_each_in(&area, false, |id| {
        if level
            .entities
            .store
            .get(id)
            .is_some_and(|e| e.kind() == type_id)
        {
            nearby += 1;
        }
    });
    if nearby >= max_nearby {
        return None;
    }
    let y_rot = level.random().next_float() * 360.0;
    tag.insert(
        "Pos",
        List(vec![
            Tag::Double(at.x),
            Tag::Double(at.y),
            Tag::Double(at.z),
        ]),
    );
    tag.insert("Rotation", List(vec![Tag::Float(y_rot), Tag::Float(0.0)]));
    tag.insert("UUID", Tag::uuid(uuid));
    level.add_fresh_entity(tag, seed, crate::hooks::codes::spawn_reason::SPAWNER)
}

/// `Mob.checkSpawnRules(level, SPAWNER)` (the walk target value is not negative) and
/// `checkSpawnObstruction` (no liquid and no entity that blocks building in the box, with the
/// kinds' overrides).
pub fn mob_spawn_checks(
    level: &Level,
    mob: &crate::state::MobData,
    pos: Vec3,
    check_rules: bool,
) -> bool {
    let block = BlockPos::containing(pos.x, pos.y, pos.z);
    if check_rules && Game::walk_target_value(mob.kind, level, &level.spawner_env.env, block) < 0.0
    {
        return false;
    }
    Game::check_spawn_obstruction(level, &level.spawner_env.env, mob, pos)
}

/// `level.gameEvent(entity, GameEvent.ENTITY_PLACE, pos)`.
pub fn entity_place_event(level: &mut Level, entity: EntityId, pos: BlockPos) {
    level.game_event_block(
        events().entity_place,
        pos,
        GameEventContext::of(Some(entity)),
    );
}

impl Default for MobSpawner {
    fn default() -> Self {
        MobSpawner {
            spawn_delay: 20,
            spawn_potentials: SpawnPotentials::default(),
            next_spawn_data: None,
            min_spawn_delay: 200,
            max_spawn_delay: 800,
            spawn_count: 4,
            max_nearby_entities: 6,
            required_player_range: 16,
            spawn_range: 4,
        }
    }
}

fn short(c: &Compound, key: &str, default: i32) -> i32 {
    c.get(key)
        .and_then(Tag::as_i64)
        .and_then(|v| i16::try_from(v).ok())
        .map_or(default, i32::from)
}

fn int(c: &Compound, key: &str, default: i32) -> i32 {
    c.get(key)
        .and_then(Tag::as_i64)
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(default)
}

fn to_short(v: i32) -> i16 {
    v as i16
}

impl MobSpawner {
    /// `BaseSpawner.load`.
    pub fn load(nbt: &Compound) -> MobSpawner {
        let next_spawn_data = nbt
            .get("SpawnData")
            .and_then(Tag::as_compound)
            .map(|c| SpawnData::from_nbt(c.clone()));
        let spawn_potentials = SpawnPotentials::from_nbt(nbt.get("SpawnPotentials"))
            .unwrap_or_else(|| {
                SpawnPotentials(vec![(next_spawn_data.clone().unwrap_or_default(), 1)])
            });
        MobSpawner {
            spawn_delay: short(nbt, "Delay", 20),
            spawn_potentials,
            next_spawn_data,
            min_spawn_delay: int(nbt, "MinSpawnDelay", 200),
            max_spawn_delay: int(nbt, "MaxSpawnDelay", 800),
            spawn_count: int(nbt, "SpawnCount", 4),
            max_nearby_entities: int(nbt, "MaxNearbyEntities", 6),
            required_player_range: int(nbt, "RequiredPlayerRange", 16),
            spawn_range: int(nbt, "SpawnRange", 4),
        }
    }

    /// `BaseSpawner.setEntityId` (a spawn egg used on the spawner): the next spawn data,
    /// drawn from the potentials if there is none, spawns `name`.
    pub fn set_entity_id(&mut self, name: &str, random: &mut impl RandomSource) {
        self.set_entity_data(name, &Compound::new(), random);
    }

    /// `setEntityData` (`TypedEntityData.loadInto(spawnData)`): the next spawn data's entity
    /// gets the type `name` and `extra` merged in (an operator's spawn egg with entity data).
    pub fn set_entity_data(
        &mut self,
        name: &str,
        extra: &Compound,
        random: &mut impl RandomSource,
    ) {
        let mut data = match self.next_spawn_data.take() {
            Some(data) => data,
            None => self
                .spawn_potentials
                .get_random(random)
                .cloned()
                .unwrap_or_else(|| SpawnData::from_nbt(Compound::new())),
        };
        if let Some(Tag::Compound(entity)) = data.0.get_mut("entity") {
            entity.insert("id", Tag::String(name.to_owned()));
            entity.merge(extra);
        }
        self.next_spawn_data = Some(data);
    }

    /// `BaseSpawner.save`; `with_potentials` is false for the update tag.
    pub fn save(&self, out: &mut Compound, with_potentials: bool) {
        out.insert("Delay", to_short(self.spawn_delay));
        out.insert("MinSpawnDelay", to_short(self.min_spawn_delay));
        out.insert("MaxSpawnDelay", to_short(self.max_spawn_delay));
        out.insert("SpawnCount", to_short(self.spawn_count));
        out.insert("MaxNearbyEntities", to_short(self.max_nearby_entities));
        out.insert("RequiredPlayerRange", to_short(self.required_player_range));
        out.insert("SpawnRange", to_short(self.spawn_range));
        if let Some(d) = &self.next_spawn_data {
            out.insert("SpawnData", d.0.clone());
        }
        if with_potentials {
            out.insert("SpawnPotentials", self.spawn_potentials.to_nbt());
        }
    }

    /// `isNearPlayer`.
    fn is_near_player(&self, level: &Level, pos: BlockPos) -> bool {
        has_nearby_alive_player(level, center(pos), f64::from(self.required_player_range))
    }
}

/// Where a `BaseSpawner` lives: in a spawner block or in a spawner minecart.
#[derive(Clone, Copy, Debug)]
enum Holder {
    Block(BlockPos),
    Minecart(EntityId),
}

fn spawner_mut(level: &mut Level, holder: Holder) -> Option<&mut MobSpawner> {
    match holder {
        Holder::Block(pos) => match level.block_entity_mut(pos) {
            Some(BlockEntity::Spawner(s)) => Some(s),
            _ => None,
        },
        Holder::Minecart(id) => level.entities.minecart_mut(id)?.spawner.as_deref_mut(),
    }
}

/// `setNextSpawnData`: the clients see the new display entity of a spawner block.
fn set_next_spawn_data(level: &mut Level, holder: Holder, data: SpawnData) {
    if let Some(s) = spawner_mut(level, holder) {
        s.next_spawn_data = Some(data);
    }
    if let Holder::Block(pos) = holder {
        level.send_block_entity_updated(pos);
    }
}

/// `getOrCreateNextSpawnData`.
fn next_spawn_data(level: &mut Level, holder: Holder) -> Option<SpawnData> {
    let s = spawner_mut(level, holder)?;
    if let Some(d) = &s.next_spawn_data {
        return Some(d.clone());
    }
    let potentials = s.spawn_potentials.clone();
    let data = potentials
        .get_random(level.random())
        .cloned()
        .unwrap_or_default();
    set_next_spawn_data(level, holder, data.clone());
    Some(data)
}

/// `BaseSpawner.delay`: a new delay, the next spawn data and the event that resets the
/// clients' spin (`broadcastEvent`: a block event, or the minecart's entity event).
fn delay(level: &mut Level, holder: Holder) {
    let Some(s) = spawner_mut(level, holder) else {
        return;
    };
    let (min, max) = (s.min_spawn_delay, s.max_spawn_delay);
    let potentials = s.spawn_potentials.clone();
    let delay = if max <= min {
        min
    } else {
        min + level.random().next_int_bounded(max - min)
    };
    if let Some(s) = spawner_mut(level, holder) {
        s.spawn_delay = delay;
    }
    if let Some(data) = potentials.get_random(level.random()).cloned() {
        set_next_spawn_data(level, holder, data);
    }
    match holder {
        Holder::Block(pos) => level.block_event(pos, ids::SPAWNER, 1, 0),
        Holder::Minecart(id) => {
            if let Some(e) = level.entities.store.get(id) {
                let (at, entity_id) = (e.pos(), e.network_id().0);
                let packet = hybrid_protocol::SharedPacket::of(
                    &hybrid_protocol::packets::play::clientbound::EntityEvent {
                        entity_id,
                        event: 1,
                    },
                );
                level.output().push_nearby((at, 160.0, packet));
            }
        }
    }
}

/// `SpawnerBlockEntity.serverTick` (`BaseSpawner.serverTick`).
pub fn tick(level: &mut Level, pos: BlockPos, _state: BlockState) {
    server_tick(level, Holder::Block(pos), pos);
}

/// `MinecartSpawner.tick` after the minecart moved: its spawner ticks at the block the
/// minecart is in.
pub fn tick_minecart(level: &mut Level, id: EntityId) {
    let Some(pos) = level.entities.store.get(id).map(|e| e.pos()) else {
        return;
    };
    server_tick(
        level,
        Holder::Minecart(id),
        BlockPos::containing(pos.x, pos.y, pos.z),
    );
}

/// `BaseSpawner.serverTick(level, pos)`.
fn server_tick(level: &mut Level, holder: Holder, pos: BlockPos) {
    let Some(s) = spawner_mut(level, holder) else {
        return;
    };
    let s = s.clone();
    if !s.is_near_player(level, pos) || !level.spawner_env.spawner_blocks_work {
        return;
    }
    if s.spawn_delay == -1 {
        delay(level, holder);
    }
    let Some(spawner) = spawner_mut(level, holder) else {
        return;
    };
    if spawner.spawn_delay > 0 {
        spawner.spawn_delay -= 1;
        return;
    }
    let (spawn_count, spawn_range, max_nearby) =
        (s.spawn_count, s.spawn_range, s.max_nearby_entities);
    let mut delayed = false;
    let Some(data) = next_spawn_data(level, holder) else {
        return;
    };
    for _ in 0..spawn_count {
        let Some(type_id) = data.entity_type() else {
            delay(level, holder);
            return;
        };
        let spawn_pos =
            fixed_pos(&data).unwrap_or_else(|| random_spawn_pos(level.random(), pos, spawn_range));
        if !no_collision_at(level, type_id, spawn_pos) {
            continue;
        }
        let block = BlockPos::containing(spawn_pos.x, spawn_pos.y, spawn_pos.z);
        let custom = data.custom_spawn_rules();
        let kind = Kind::of(type_id);
        if let Some(rules) = custom {
            let friendly = Category::of(type_id).is_some_and(Category::is_friendly);
            if !friendly && level.spawner_env.difficulty == Difficulty::Peaceful {
                continue;
            }
            if !custom_rules_valid(level, rules, block) {
                continue;
            }
        } else if let Some(kind) = kind
            && !spawner_spawn_rules(level, kind, block, false)
        {
            continue;
        }
        // Paper's `PreSpawnerSpawnEvent`: cancelled, the spawner starts a new delay.
        let pre = crate::gameplay_events::pre_spawn_in(level, type_id, spawn_pos, Some(pos));
        if pre != crate::gameplay_events::PreSpawn::Spawn {
            delayed = true;
            if pre == crate::gameplay_events::PreSpawn::Abort {
                break;
            }
            continue;
        }
        if kind.is_none() {
            // Entities besides mobs (`EntityType.loadEntityRecursive`): no mob checks, no
            // finalizeSpawn, no spawn animation.
            let Some(id) = spawn_other(
                level,
                &data,
                type_id,
                spawn_pos,
                pos,
                spawn_range,
                max_nearby,
            ) else {
                delay(level, holder);
                return;
            };
            level.level_event(None, 2004, pos, 0);
            entity_place_event(level, id, block);
            delayed = true;
            continue;
        }
        let Some((mob, at)) = create_mob(level, &data, spawn_pos) else {
            delay(level, holder);
            return;
        };
        // Entities of the same type around the spawner.
        let range = f64::from(spawn_range);
        let area = Aabb::new(
            f64::from(pos.x) - range,
            f64::from(pos.y) - range,
            f64::from(pos.z) - range,
            f64::from(pos.x + 1) + range,
            f64::from(pos.y + 1) + range,
            f64::from(pos.z + 1) + range,
        );
        let mut nearby = 0;
        level.entities.store.for_each_in(&area, false, |id| {
            if level
                .entities
                .mob(id)
                .is_some_and(|m| m.kind.type_id() == type_id)
            {
                nearby += 1;
            }
        });
        if nearby >= max_nearby {
            delay(level, holder);
            return;
        }
        let y_rot = level.random().next_float() * 360.0;
        if !mob_spawn_checks(level, &mob, at, custom.is_none()) {
            continue;
        }
        let mut mob = mob;
        let extra = if data.has_no_configuration() {
            finalize_spawner_mob(level, &mut mob, at, crate::spawn_data::SpawnReason::Spawner)
        } else {
            Vec::new()
        };
        // `nextSpawnData.getEquipment().ifPresent(mob::equip)`.
        if let Some((table, chances)) = data.equipment() {
            let table = table.to_owned();
            equip_from_table(level, &mut mob, at, &table, &chances);
        }
        // `AbstractCubeMob.onSyncedDataUpdated(ID_SIZE)`: a cube whose spawn size changed
        // turns to its head yaw (the loaded 0).
        let cube_turned = matches!(mob.kind, Kind::Slime | Kind::MagmaCube | Kind::SulfurCube)
            && Game::size(&mob) != 1;
        let id = Game::add_mob_with(
            level,
            mob,
            at,
            y_rot,
            extra,
            crate::spawn_data::SpawnReason::Spawner,
        );
        if !level.entities.store.contains(id) {
            // `tryAddFreshEntityWithPassengers` failed (a plugin cancelled the spawn).
            delay(level, holder);
            return;
        }
        // `Entity.load` turned head and body to the loaded yaw (0 without `Rotation`); the
        // random yaw of `snapTo` turns the entity only.
        if let Some(m) = level.entities.mob_mut(id) {
            m.y_body_rot = 0.0;
        }
        if let Some(mut e) = level.entities.store.get_mut(id) {
            let rot = e.as_ref().rot();
            e.set_rot(hybrid_world::entity::Rotation {
                y_head_rot: 0.0,
                y_rot: if cube_turned { 0.0 } else { rot.y_rot },
                ..rot
            });
        }
        level.level_event(None, 2004, pos, 0);
        entity_place_event(level, id, block);
        // `Mob.spawnAnim`: the poof particles.
        level.spawn_anim(id);
        delayed = true;
    }
    if delayed {
        delay(level, holder);
    }
}

/// `SpawnerBlockEntity.triggerEvent`: event 1 (the delay reset) goes to the clients.
fn trigger_event(_: &mut Level, _: BlockState, _: BlockPos, a: i32, _: i32) -> bool {
    a == 1
}

/// The behaviour of the spawner block.
pub fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::SPAWNER {
        b.trigger_event = Some(trigger_event);
    }
}

/// `getUpdateTag`: the spawner without its potentials.
pub fn update_tag(s: &MobSpawner) -> Compound {
    let mut c = Compound::new();
    s.save(&mut c, false);
    c
}

/// A random spawn position used by both spawners: `pos + (d - d) * range + 0.5` horizontally
/// and `nextInt(3) - 1` vertically.
pub fn random_spawn_pos(random: &mut LegacyRandom, pos: BlockPos, range: i32) -> Vec3 {
    let range = f64::from(range);
    let x = f64::from(pos.x) + (random.next_double() - random.next_double()) * range + 0.5;
    let y = f64::from(pos.y + random.next_int_bounded(3) - 1);
    let z = f64::from(pos.z) + (random.next_double() - random.next_double()) * range + 0.5;
    Vec3::new(x, y, z)
}

/// The `Pos` of the entity of `data`, if it has one.
pub fn fixed_pos(data: &SpawnData) -> Option<Vec3> {
    match data.entity()?.get("Pos") {
        Some(Tag::List(l)) if l.0.len() == 3 => {
            // `Vec3.CODEC`: numbers of any numeric tag type.
            let d = |i: usize| match l.0.get(i)? {
                Tag::Double(v) => Some(*v),
                Tag::Float(v) => Some(f64::from(*v)),
                Tag::Byte(v) => Some(f64::from(*v)),
                Tag::Short(v) => Some(f64::from(*v)),
                Tag::Int(v) => Some(f64::from(*v)),
                Tag::Long(v) => Some(*v as f64),
                _ => None,
            };
            Some(Vec3::new(d(0)?, d(1)?, d(2)?))
        }
        _ => None,
    }
}

/// `finalizeSpawn(level, difficulty, reason, null)` of a spawner's mob with the level random;
/// returns the mobs that spawn with it (`tryAddFreshEntityWithPassengers`).
pub(crate) fn finalize_spawner_mob(
    level: &mut Level,
    mob: &mut crate::state::MobData,
    at: hybrid_base::Vec3,
    reason: crate::spawn_data::SpawnReason,
) -> Vec<crate::spawn_data::ExtraMob> {
    let env = level.spawner_env.env;
    let difficulty = level.spawner_env.difficulty;
    let block = BlockPos::containing(at.x, at.y, at.z);
    Game::with_level_random(level, |level, random| {
        Game::mob_finalize(level, None, &env, mob, block, difficulty, 0, reason, random)
    })
}
