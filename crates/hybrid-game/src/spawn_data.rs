#[cfg(feature = "embedding")]
use hybrid_base::session;
#[cfg(not(feature = "embedding"))]
use hybrid_base::session::fixed as session;

use crate::state::{Level, MobData};
use hybrid_base::hash::FxHashMap;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::entity::EntityTypeId;
use hybrid_data::registry::qualify;
use hybrid_data::tags::BiomeTag;
use hybrid_world::entity::EntityId;
use std::sync::Arc;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnReason {
    Natural,
    ChunkGeneration,
    Spawner,
    Structure,
    Breeding,
    MobSummoned,
    Jockey,
    Event,
    Conversion,
    Reinforcement,
    Triggered,
    Bucket,
    SpawnItemUse,
    Command,
    Dispenser,
    Patrol,
    TrialSpawner,
    Load,
    DimensionTravel,
}

impl SpawnReason {
    /// The event code ([`crate::hooks::codes::spawn_reason`]; `LOAD` never fires an event).
    pub fn code(self) -> u32 {
        use crate::hooks::codes::spawn_reason as r;
        match self {
            SpawnReason::Natural => r::NATURAL,
            SpawnReason::ChunkGeneration => r::CHUNK_GENERATION,
            SpawnReason::Spawner => r::SPAWNER,
            SpawnReason::Structure => r::STRUCTURE,
            SpawnReason::Breeding => r::BREEDING,
            SpawnReason::MobSummoned => r::MOB_SUMMONED,
            SpawnReason::Jockey => r::JOCKEY,
            SpawnReason::Event => r::EVENT,
            SpawnReason::Conversion => r::CONVERSION,
            SpawnReason::Reinforcement => r::REINFORCEMENT,
            SpawnReason::Triggered => r::TRIGGERED,
            SpawnReason::Bucket => r::BUCKET,
            SpawnReason::SpawnItemUse => r::SPAWN_ITEM_USE,
            SpawnReason::Command => r::COMMAND,
            SpawnReason::Dispenser => r::DISPENSER,
            SpawnReason::Patrol => r::PATROL,
            SpawnReason::TrialSpawner => r::TRIAL_SPAWNER,
            SpawnReason::Load => r::DEFAULT,
            SpawnReason::DimensionTravel => r::DIMENSION_TRAVEL,
        }
    }
}

/// How a mob that spawns together with another one relates to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// It rides the new mob (a skeleton on a spider).
    RidesIt,
    /// The new mob rides it (a baby zombie on a chicken).
    CarriesIt,
    /// Spawned next to it.
    Beside,
    /// It rides an earlier extra mob (by its index in [`SpawnContext::extra`]): the second
    /// rider of a camel husk.
    RidesExtra(usize),
    /// The new mob rides this existing entity (the mob of the entry is unused).
    Existing(EntityId),
}

/// A mob spawned together with the one being finalized (jockeys, the horses of a skeleton
/// trap).
#[derive(Debug)]
pub struct ExtraMob {
    pub mob: MobData,
    /// Offset from the new mob's position.
    pub offset: Vec3,
    pub relation: Relation,
}
/// Farm animal climate of a biome (`spawns_warm/cold_variant_farm_animals`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FarmClimate {
    #[default]
    Temperate,
    Warm,
    Cold,
}

/// `MobCategory` without `MISC`, in Vanilla's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Monster,
    Creature,
    Ambient,
    Axolotls,
    UndergroundWaterCreature,
    WaterCreature,
    WaterAmbient,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Monster,
        Category::Creature,
        Category::Ambient,
        Category::Axolotls,
        Category::UndergroundWaterCreature,
        Category::WaterCreature,
        Category::WaterAmbient,
    ];

    /// The category of an entity type, `None` for `misc`.
    pub fn of(t: EntityTypeId) -> Option<Category> {
        Category::by_name(t.info().category)
    }

    /// The category by its name in data packs (`monster`, `creature`, …).
    pub fn by_name(name: &str) -> Option<Category> {
        Some(match name {
            "monster" => Category::Monster,
            "creature" => Category::Creature,
            "ambient" => Category::Ambient,
            "axolotls" => Category::Axolotls,
            "underground_water_creature" => Category::UndergroundWaterCreature,
            "water_creature" => Category::WaterCreature,
            "water_ambient" => Category::WaterAmbient,
            _ => return None,
        })
    }

    /// The name in data packs, as [`Category::by_name`] takes it.
    pub fn name(self) -> &'static str {
        match self {
            Category::Monster => "monster",
            Category::Creature => "creature",
            Category::Ambient => "ambient",
            Category::Axolotls => "axolotls",
            Category::UndergroundWaterCreature => "underground_water_creature",
            Category::WaterCreature => "water_creature",
            Category::WaterAmbient => "water_ambient",
        }
    }

    /// The position in [`Category::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// `getMaxInstancesPerChunk`.
    pub fn max_per_chunk(self) -> i32 {
        match self {
            Category::Monster => 70,
            Category::Creature => 10,
            Category::Ambient => 15,
            Category::Axolotls | Category::UndergroundWaterCreature | Category::WaterCreature => 5,
            Category::WaterAmbient => 20,
        }
    }

    /// `isFriendly`.
    pub fn is_friendly(self) -> bool {
        self != Category::Monster
    }

    /// `isPersistent`.
    pub fn is_persistent(self) -> bool {
        self == Category::Creature
    }

    /// `getDespawnDistance`.
    pub fn despawn_distance(self) -> i32 {
        if self == Category::WaterAmbient {
            64
        } else {
            128
        }
    }
}

/// One `SpawnerData` of a biome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnEntry {
    pub type_id: EntityTypeId,
    pub weight: i32,
    pub min: i32,
    pub max: i32,
    /// `count` is a `ConstantInt` (a plain number): sampling it draws nothing.
    pub constant: bool,
}

impl SpawnEntry {
    /// `count().sample(random)`.
    pub fn sample_count(&self, random: &mut impl RandomSource) -> i32 {
        if self.constant {
            self.min
        } else {
            random.next_int_between_inclusive(self.min, self.max)
        }
    }
}

/// The spawn settings of one biome.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BiomeSpawns {
    /// The biome id (`minecraft:plains`).
    pub name: Box<str>,
    /// The biome tags that contain the biome (`minecraft:is_forest`), sorted.
    pub tags: Vec<Box<str>>,
    pub by_category: [Vec<SpawnEntry>; 7],
    /// `spawn_costs` (`MobSpawnCost`): charge and energy budget by entity type.
    pub spawn_costs: Vec<(EntityTypeId, f64, f64)>,
    /// `creature_world_gen_spawn_probability`.
    pub creature_probability: f32,
    pub climate: FarmClimate,
    /// The base temperature of the biome.
    pub temperature: f32,
    /// `minecraft:gameplay/can_pillager_patrol_spawn`.
    pub patrol_spawn: bool,
    /// `minecraft:gameplay/snow_golem_melts` where the biome sets it (else the dimension's).
    pub snow_golem_melts: Option<bool>,
    /// `minecraft:gameplay/increased_fire_burnout` where the biome sets it.
    pub increased_fire_burnout: Option<bool>,
    /// `minecraft:gameplay/piglins_zombify` where the biome sets it (else the dimension's).
    pub piglins_zombify: Option<bool>,
}

impl BiomeSpawns {
    /// `biome.is(tag)` (`BiomeTags`).
    pub fn is(&self, tag: BiomeTag) -> bool {
        self.is_named(tag.name())
    }

    /// `biome.is(tag)` of a tag named by data (with or without `#` and the `minecraft:`
    /// namespace); code names built-in tags with [`BiomeSpawns::is`].
    pub fn is_named(&self, tag: &str) -> bool {
        let tag = qualify(tag.strip_prefix('#').unwrap_or(tag));
        self.tags.binary_search_by(|t| (**t).cmp(&*tag)).is_ok()
    }

    /// The spawn cost of an entity type (`getMobSpawnCost`).
    pub fn spawn_cost(&self, t: EntityTypeId) -> Option<(f64, f64)> {
        self.spawn_costs
            .iter()
            .find(|c| c.0 == t)
            .map(|&(_, charge, budget)| (charge, budget))
    }
}

/// The spawn settings of every biome, by protocol id, and the structures' spawn overrides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpawnTable {
    pub biomes: Vec<BiomeSpawns>,
    /// `Structure.spawnOverrides` by structure id and category.
    pub structures: FxHashMap<Box<str>, [Option<StructureOverride>; 7]>,
    /// Per category whether any structure overrides its spawns, and whether any of those
    /// overrides lists mobs; worked out on first use (a table is not changed once spawning
    /// uses it).
    pub(crate) overridden: std::sync::OnceLock<[(bool, bool); 7]>,
    /// Per category how far its attempts walk ([`SpawnTable::walk`]).
    pub(crate) walk: std::sync::OnceLock<[i32; 7]>,
    /// The entity types some biome gives a spawn cost, sorted ([`SpawnTable::costs_anywhere`]).
    pub(crate) costed: std::sync::OnceLock<Vec<EntityTypeId>>,
}

/// `StructureSpawnOverride`: the spawns inside a structure (its pieces or its whole box).
#[derive(Clone, Debug, PartialEq)]
pub struct StructureOverride {
    /// `bounding_box: piece` (else `full`).
    pub piece: bool,
    pub spawns: Vec<SpawnEntry>,
}

impl SpawnTable {
    /// The spawn settings of a biome by protocol id.
    pub fn biome(&self, id: u16) -> Option<&BiomeSpawns> {
        self.biomes.get(usize::from(id))
    }
}

/// The spawn table of the loaded data packs for code without a world's table at hand (spawn
/// rules that check the biome); data packs are frozen for the process.
pub(crate) static INSTALLED: session::Table<Arc<SpawnTable>> = session::Table::new();

/// The spawn settings of the biome at `pos`, `None` without data packs.
pub fn biome_at(
    level: &Level,
    pos: BlockPos,
) -> Option<impl std::ops::Deref<Target = BiomeSpawns>> {
    struct Biome(session::Snapshot<Arc<SpawnTable>>, usize);
    impl std::ops::Deref for Biome {
        type Target = BiomeSpawns;
        fn deref(&self) -> &Self::Target {
            &self.0.biomes[self.1]
        }
    }
    let table = INSTALLED.get()?;
    let id = level.biome(pos);
    table.biome(id)?;
    Some(Biome(table, usize::from(id)))
}
