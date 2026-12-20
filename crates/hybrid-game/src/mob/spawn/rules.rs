//! Spawn position checks, placements, spawn rules and heightmap lookups.

use super::super::fam::SpawnReason;
use super::super::kinds::{self, Kind};
use super::super::physics;
use super::super::{Environment, MobData, max_local_raw_brightness};
use super::{Category, SpawnEntry, SpawnInput, SpawnTable, mobs_at};
use crate::state::Level;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_chunk::{HeightmapKind, ProtoChunk};
use hybrid_data::block::{BlockState, flags, ids};
use hybrid_data::entity::{EntityTypeId, ids as entity_ids};

/// `isValidSpawnPostitionForType`.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(super) fn valid_position_for_type(
    level: &Level,
    table: &SpawnTable,
    structures: &mut super::super::structures::StructureIndex,
    input: &SpawnInput<'_>,
    category: Category,
    entry: SpawnEntry,
    pos: BlockPos,
    nearest: f64,
    known: Option<&[SpawnEntry]>,
    random: &mut LegacyRandom,
) -> bool {
    let info = entry.type_id.info();
    let despawn = f64::from(input.limits.despawn_distance(category));
    if !info.can_spawn_far_from_player && nearest > despawn * despawn {
        return false;
    }
    if !info.summonable {
        return false;
    }
    // `canSpawnMobAt`: the entry is still in the list there.
    let list = match known {
        Some(list) => list,
        None => mobs_at(level, table, structures, category, pos, None),
    };
    if !list.contains(&entry) {
        return false;
    }
    if !spawn_position_ok(level, entry.type_id, pos) {
        return false;
    }
    let Some(kind) = Kind::of(entry.type_id) else {
        return true;
    };
    // `SpawnPlacements.checkSpawnRules(..., level.random)`.
    if !check_spawn_rules(level, &input.env, kind, pos, random, SpawnReason::Natural) {
        return false;
    }
    // `level.noCollision(type.getSpawnAABB(x + 0.5, y, z + 0.5))`: cubes need room for the
    // largest of their sizes.
    crate::block::spawner::no_collision_at(
        level,
        entry.type_id,
        Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y),
            f64::from(pos.z) + 0.5,
        ),
    )
}

/// `Mob.checkSpawnRules` of a fresh mob: pathfinder mobs need a walk target value of at
/// least 0 (`PathfinderMob`), the others always pass.
pub fn mob_check_spawn_rules(
    level: &Level,
    env: &Environment,
    mob: &MobData,
    pos: BlockPos,
) -> bool {
    let pathfinder = !matches!(
        mob.kind,
        Kind::Slime | Kind::MagmaCube | Kind::SulfurCube | Kind::Ghast | Kind::Phantom | Kind::Bat
    );
    !pathfinder || kinds::mob_walk_target_value(mob, level, env, pos) >= 0.0
}

/// `Mob.checkSpawnObstruction` with the kinds' overrides (water mobs only need room).
pub fn check_spawn_obstruction(level: &Level, env: &Environment, mob: &MobData, pos: Vec3) -> bool {
    let aabb = kinds::mob_dimensions(mob).bounding_box(pos);
    let liquid = || physics::contains_any_liquid(level, &aabb);
    // `level.isUnobstructed(mob)`: no entity that blocks building in the box.
    let unobstructed = || {
        let mut blocked = false;
        level.entities.store.for_each_in(&aabb, false, |id| {
            blocked |= crate::block::dispenser::blocks_building(level, id);
        });
        !blocked
    };
    match mob.kind {
        Kind::Squid
        | Kind::GlowSquid
        | Kind::Dolphin
        | Kind::Cod
        | Kind::Salmon
        | Kind::Pufferfish
        | Kind::TropicalFish
        | Kind::Nautilus
        | Kind::ZombieNautilus
        | Kind::Axolotl
        | Kind::Guardian
        | Kind::ElderGuardian
        | Kind::Strider
        | Kind::Drowned => unobstructed(),
        Kind::Ravager | Kind::ZombifiedPiglin => !liquid(),
        Kind::Ocelot => {
            if !unobstructed() || liquid() {
                return false;
            }
            let block = BlockPos::containing(pos.x, pos.y, pos.z);
            if block.y < env.sea_level {
                return false;
            }
            let below = level.block(BlockPos::new(block.x, block.y - 1, block.z));
            below.block() == ids::GRASS_BLOCK
                || in_block_tag(
                    level.game_data(),
                    below,
                    hybrid_data::tags::block::LEAVES,
                )
        }
        Kind::IronGolem => {
            let block = BlockPos::containing(pos.x, pos.y, pos.z);
            let below = level.block(BlockPos::new(block.x, block.y - 1, block.z));
            if !below.has(flags::COLLISION_FULL_BLOCK) && below.collision_shape().is_empty() {
                return false;
            }
            let t = mob.kind.type_id();
            (1..3).all(|i| {
                let s = level.block(BlockPos::new(block.x, block.y + i, block.z));
                valid_empty_spawn_block(level.game_data(), s, t)
            }) && {
                let s = level.block(block);
                !s.has(flags::COLLISION_FULL_BLOCK)
                    && !s.has(flags::SIGNAL_SOURCE)
                    && valid_empty_spawn_block_ignoring_fluid(level.game_data(), s, t)
            }
        }
        _ => !liquid() && unobstructed(),
    }
}

/// `EntityType.immuneTo`: the block tag of the type's builder (`isBlockDangerous` is false
/// for those blocks).
fn immune_to(type_id: EntityTypeId, state: BlockState) -> bool {
    use hybrid_data::entity::ids as e;
    let tags = super::super::fam::wildlife::block_tags();
    let tag = match type_id {
        t if t == e::FOX => &tags.fox_immune_to,
        t if t == e::POLAR_BEAR => &tags.polar_bear_immune_to,
        t if t == e::SNOW_GOLEM => &tags.snow_golem_immune_to,
        t if t == e::STRAY => &tags.stray_immune_to,
        t if t == e::WITHER => &tags.wither_immune_to,
        t if t == e::WITHER_SKELETON => &tags.wither_skeleton_immune_to,
        _ => return false,
    };
    tag.contains(state)
}

/// `isValidEmptySpawnBlock` with an empty fluid state.
fn valid_empty_spawn_block_ignoring_fluid(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    type_id: EntityTypeId,
) -> bool {
    if crate::block::place::tags::PREVENT_MOB_SPAWNING_INSIDE.has(data, state) {
        return false;
    }
    let fire_immune = type_id.info().fire_immune;
    let dangerous = (!fire_immune && crate::block::bed::is_burning(data, state))
        || state.block() == ids::WITHER_ROSE
        || state.block() == ids::SWEET_BERRY_BUSH
        || state.block() == ids::CACTUS
        || state.block() == ids::POWDER_SNOW;
    !dangerous || immune_to(type_id, state)
}

/// `isValidPositionForMob`.
pub(super) fn valid_position_for_mob(
    level: &Level,
    input: &SpawnInput<'_>,
    mob: &MobData,
    pos: Vec3,
    nearest: f64,
) -> bool {
    let category = Category::of(mob.kind.type_id()).unwrap_or(Category::Monster);
    let despawn = f64::from(input.limits.despawn_distance(category));
    if nearest > despawn * despawn && super::super::fam::remove_when_far_away_mob(mob, nearest) {
        return false;
    }
    let block = BlockPos::containing(pos.x, pos.y, pos.z);
    mob_check_spawn_rules(level, &input.env, mob, block)
        && check_spawn_obstruction(level, &input.env, mob, pos)
}
/// `SpawnPlacementType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    OnGround,
    InWater,
    InLava,
    NoRestrictions,
}

/// `SpawnPlacements`: the placement type and heightmap of an entity type (unregistered types
/// have no restrictions).
pub fn placement(t: EntityTypeId) -> (Placement, HeightmapKind) {
    use hybrid_data::entity::ids as e;
    let no_leaves = HeightmapKind::MotionBlockingNoLeaves;
    let p = if [
        e::AXOLOTL,
        e::COD,
        e::DOLPHIN,
        e::DROWNED,
        e::GUARDIAN,
        e::PUFFERFISH,
        e::SALMON,
        e::SQUID,
        e::TROPICAL_FISH,
        e::GLOW_SQUID,
        e::NAUTILUS,
        e::ELDER_GUARDIAN,
    ]
    .contains(&t)
    {
        Placement::InWater
    } else if t == e::STRIDER {
        Placement::InLava
    } else if [
        e::EVOKER,
        e::FOX,
        e::ILLUSIONER,
        e::PANDA,
        e::PHANTOM,
        e::SHULKER,
        e::TRADER_LLAMA,
        e::VEX,
        e::VINDICATOR,
        e::WARDEN,
    ]
    .contains(&t)
        || !Kind::of(t).is_some_and(registered_placement)
    {
        Placement::NoRestrictions
    } else {
        Placement::OnGround
    };
    let heightmap = if t == e::OCELOT || t == e::PARROT {
        HeightmapKind::MotionBlocking
    } else {
        no_leaves
    };
    (p, heightmap)
}

/// Whether a kind has a `SpawnPlacements` entry (the others have no restrictions).
fn registered_placement(k: Kind) -> bool {
    !matches!(
        k,
        Kind::ZombieNautilus | Kind::CopperGolem | Kind::Allay | Kind::Sniffer | Kind::Tadpole
    )
}

/// `SpawnPlacements.isSpawnPositionOk` by the type's placement.
pub fn spawn_position_ok(level: &Level, type_id: EntityTypeId, pos: BlockPos) -> bool {
    let above = BlockPos::new(pos.x, pos.y + 1, pos.z);
    match placement(type_id).0 {
        Placement::NoRestrictions => true,
        Placement::InWater => {
            super::super::is_water(level.block(pos))
                && !level.block(above).has(flags::REDSTONE_CONDUCTOR)
        }
        Placement::InLava => super::super::is_lava(level.block(pos)),
        Placement::OnGround => {
            let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
            if !is_valid_spawn(level, level.block(below), type_id) {
                return false;
            }
            valid_empty_spawn_block(level.game_data(), level.block(pos), type_id)
                && valid_empty_spawn_block(level.game_data(), level.block(above), type_id)
        }
    }
}

/// `BlockState.isValidSpawn(level, pos, type)` with the light check of the block below.
pub fn is_valid_spawn(_level: &Level, state: BlockState, type_id: EntityTypeId) -> bool {
    valid_spawn_floor(state, type_id)
}

/// `BlockState.isValidSpawn` for a mob: a sturdy top face that is not too bright, except the
/// blocks with their own rule in `Blocks` (`never`, `always`, `ocelotOrParrot`, ice for polar
/// bears, magma for fire immune mobs).
pub fn valid_spawn_floor(state: BlockState, type_id: EntityTypeId) -> bool {
    let name = state.block().name();
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    // `Blocks::never`.
    if matches!(
        name,
        "bedrock"
            | "glass"
            | "tinted_glass"
            | "moving_piston"
            | "barrier"
            | "chorus_flower"
            | "scaffolding"
    ) || name.ends_with("_stained_glass")
        || name.ends_with("trapdoor")
        || name.ends_with("copper_grate")
    {
        return false;
    }
    // `Blocks::always`.
    if matches!(
        name,
        "soul_sand" | "carved_pumpkin" | "jack_o_lantern" | "redstone_lamp" | "mud"
    ) {
        return true;
    }
    // `Blocks::ocelotOrParrot` (every leaves block).
    if name.ends_with("leaves") {
        return type_id == entity_ids::OCELOT || type_id == entity_ids::PARROT;
    }
    if matches!(name, "ice" | "frosted_ice" | "brittle_ice") {
        return type_id == entity_ids::POLAR_BEAR;
    }
    if state.block() == ids::MAGMA_BLOCK {
        return type_id.info().fire_immune;
    }
    // Bit 1 of `sturdy_full` is the up face.
    state.misc().sturdy_full & 2 != 0 && state.light_emission() < 14
}

/// `NaturalSpawner.isValidEmptySpawnBlock`.
pub fn valid_empty_spawn_block(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    type_id: EntityTypeId,
) -> bool {
    if state.has(flags::COLLISION_FULL_BLOCK) || state.has(flags::SIGNAL_SOURCE) {
        return false;
    }
    if !state.fluid_state().is_empty() {
        return false;
    }
    if crate::block::place::tags::PREVENT_MOB_SPAWNING_INSIDE.has(data, state) {
        return false;
    }
    // `EntityType.isBlockDangerous`.
    let fire_immune = type_id.info().fire_immune;
    let dangerous = (!fire_immune && crate::block::bed::is_burning(data, state))
        || state.block() == ids::WITHER_ROSE
        || state.block() == ids::SWEET_BERRY_BUSH
        || state.block() == ids::CACTUS
        || state.block() == ids::POWDER_SNOW;
    !dangerous || immune_to(type_id, state)
}

/// The spawn rules (`SpawnPlacements.checkSpawnRules`) of a kind.
pub fn check_spawn_rules(
    level: &Level,
    env: &Environment,
    kind: Kind,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    // Peaceful rejects the types built with `notInPeaceful()` before any rule draws.
    if level.settings.difficulty == crate::rules::Difficulty::Peaceful
        && !kind.allowed_in_peaceful()
    {
        return false;
    }
    super::super::fam::check_spawn_rules(kind, level, env, pos, random, reason)
}

/// `Monster.checkMonsterSpawnRules` for monsters, `Animal.checkAnimalSpawnRules` for the
/// others.
pub fn default_spawn_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    if kind.is_monster() {
        check_monster_spawn_rules(kind, level, env, pos, random, reason)
    } else {
        check_animal_spawn_rules(kind, level, env, pos, reason)
    }
}

/// The entity types built with `notInPeaceful()` (`EntityType.isAllowedInPeaceful`).
pub const NOT_IN_PEACEFUL: [&str; 38] = [
    "blaze",
    "bogged",
    "breeze",
    "cave_spider",
    "creaking",
    "creeper",
    "drowned",
    "elder_guardian",
    "enderman",
    "endermite",
    "evoker",
    "ghast",
    "giant",
    "guardian",
    "hoglin",
    "husk",
    "illusioner",
    "magma_cube",
    "parched",
    "phantom",
    "piglin_brute",
    "pillager",
    "ravager",
    "silverfish",
    "skeleton",
    "slime",
    "spider",
    "stray",
    "vex",
    "vindicator",
    "warden",
    "witch",
    "wither",
    "wither_skeleton",
    "zoglin",
    "zombie",
    "zombie_villager",
    "zombified_piglin",
];

/// `EntityType.isAllowedInPeaceful` of the type `path` (without namespace).
pub fn allowed_in_peaceful(path: &str) -> bool {
    !NOT_IN_PEACEFUL.contains(&path)
}

/// `EntitySpawnReason.isSpawner`.
pub fn is_spawner(reason: SpawnReason) -> bool {
    matches!(reason, SpawnReason::Spawner | SpawnReason::TrialSpawner)
}

/// `Mob.checkMobSpawnRules`: a valid spawn block below (spawners ignore it).
pub fn check_mob_spawn_rules(
    kind: Kind,
    level: &Level,
    pos: BlockPos,
    reason: SpawnReason,
) -> bool {
    let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
    is_spawner(reason) || is_valid_spawn(level, level.block(below), kind.type_id())
}

/// `Monster.checkMonsterSpawnRules`: dark enough (trial spawners ignore light) and the mob
/// rules.
pub fn check_monster_spawn_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    (reason == SpawnReason::TrialSpawner || is_dark_enough_to_spawn(level, env, pos, random))
        && check_mob_spawn_rules(kind, level, pos, reason)
}

/// `Monster.checkAnyLightMonsterSpawnRules`.
pub fn check_any_light_monster_spawn_rules(
    kind: Kind,
    level: &Level,
    pos: BlockPos,
    reason: SpawnReason,
) -> bool {
    check_mob_spawn_rules(kind, level, pos, reason)
}

/// `Monster.checkSurfaceMonstersSpawnRules`: the monster rules under the open sky.
pub fn check_surface_monsters_spawn_rules(
    kind: Kind,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
    reason: SpawnReason,
) -> bool {
    check_monster_spawn_rules(kind, level, env, pos, random, reason)
        && (is_spawner(reason) || super::super::can_see_sky(level, pos))
}

/// `Animal.checkAnimalSpawnRules`: `#animals_spawnable_on` below and bright enough
/// (`isBrightEnoughToSpawn`; chunk generation ignores the light).
pub fn check_animal_spawn_rules(
    _kind: Kind,
    level: &Level,
    _env: &Environment,
    pos: BlockPos,
    reason: SpawnReason,
) -> bool {
    let below = level.block(BlockPos::new(pos.x, pos.y - 1, pos.z));
    let bright = reason == SpawnReason::ChunkGeneration || {
        let (sky, block) = level.light(pos);
        sky.max(block) > 8
    };
    in_block_tag(
        level.game_data(),
        below,
        hybrid_data::tags::block::ANIMALS_SPAWNABLE_ON,
    ) && bright
}

/// Whether a block is in a block tag of the data packs (`false` without data packs, except
/// the grass block for `#animals_spawnable_on`).
pub fn in_block_tag(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    tag: hybrid_data::tags::BlockTag,
) -> bool {
    crate::tags::block_known(data, state.block().0, tag).unwrap_or_else(|| {
        tag == hybrid_data::tags::block::ANIMALS_SPAWNABLE_ON
            && state.block() == ids::GRASS_BLOCK
    })
}

/// `Monster.isDarkEnoughToSpawn`.
pub fn is_dark_enough_to_spawn(
    level: &Level,
    env: &Environment,
    pos: BlockPos,
    random: &mut LegacyRandom,
) -> bool {
    let (sky, block) = level.light(pos);
    if sky > random.next_int_bounded(32) {
        return false;
    }
    if env.monster_block_light_limit < 15 && block > env.monster_block_light_limit {
        return false;
    }
    let brightness = if env.thundering {
        let darkened = Environment {
            sky_darken: 10,
            ..*env
        };
        max_local_raw_brightness(level, &darkened, pos)
    } else {
        max_local_raw_brightness(level, env, pos)
    };
    // `monsterSpawnLightTest.sample`: a constant (the Nether's 7) draws nothing.
    let (lo, hi) = env.monster_light_test;
    let limit = if lo == hi {
        lo
    } else {
        random.next_int_between_inclusive(lo, hi)
    };
    brightness <= limit
}

/// `getHeight(heightmap, x, z)`: the first free y of a column.
pub fn heightmap_y(level: &Level, kind: HeightmapKind, x: i32, z: i32) -> i32 {
    surface_y(level, kind, x, z)
}

pub fn surface_y(level: &Level, kind: HeightmapKind, x: i32, z: i32) -> i32 {
    surface_y_of(
        level,
        level
            .chunks
            .chunk(ChunkPos::new(x >> 4, z >> 4))
            .map(|c| &**c),
        kind,
        x,
        z,
    )
}

/// [`surface_y`] with the chunk of `x`/`z` already looked up.
pub(super) fn surface_y_of(
    level: &Level,
    chunk: Option<&ProtoChunk>,
    kind: HeightmapKind,
    x: i32,
    z: i32,
) -> i32 {
    let Some(c) = chunk else {
        return level.min_y();
    };
    let Some(h) = c.chunk.heightmaps().get(kind) else {
        return level.min_y();
    };

    h.get((x & 15) as u32, (z & 15) as u32) as i32 + c.chunk.min_y()
}

/// `getTopNonCollidingPos` for ground mobs.
pub(super) fn top_non_colliding(
    level: &Level,
    env: &Environment,
    type_id: EntityTypeId,
    x: i32,
    z: i32,
) -> BlockPos {
    let (placement, heightmap) = placement(type_id);
    let y = surface_y(level, heightmap, x, z);
    let mut pos = BlockPos::new(x, y, z);
    if env.has_ceiling {
        loop {
            pos = BlockPos::new(x, pos.y - 1, z);
            if level.block(pos).is_air() || pos.y <= level.min_y() {
                break;
            }
        }
        loop {
            pos = BlockPos::new(x, pos.y - 1, z);
            if !(level.block(pos).is_air() && pos.y > level.min_y()) {
                break;
            }
        }
    }
    // `adjustSpawnPosition` of `ON_GROUND`: onto a pathfindable block below.
    if placement == Placement::OnGround {
        let below = BlockPos::new(x, pos.y - 1, z);
        if super::super::path::is_pathfindable_land(level.block(below)) {
            return below;
        }
    }
    pos
}
