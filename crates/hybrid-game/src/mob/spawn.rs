//! Natural spawning (`NaturalSpawner`): mob caps per category, the spawn attempts per chunk
//! near players, the spawn rules of each mob, the animals of freshly generated chunks
//! (`spawnMobsForChunkGeneration`) and spawning a mob by command.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::hash::FxHashMap;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_data::names;

use crate::spawn_data::INSTALLED;
pub(crate) use crate::spawn_data::biome_at;
pub use crate::spawn_data::{BiomeSpawns, SpawnEntry};
use hybrid_data::entity::EntityTypeId;
use hybrid_world::entity::EntityId;
use hybrid_worldgen::random::{AnyPositional, AnyRandom};

use super::fam::{ExtraMob, GroupData, SpawnReason};
use super::kinds::Kind;

use super::nearby::{CloseForSpawning, NearbyPlayers, RADIUS, chunk_center_distance_sqr};
use super::physics;
use super::{Environment, MobData};
use crate::level::tiles::TilePos;
use crate::rules::Difficulty;
use crate::state::Level;
mod distance;
mod reach;

mod adding;
mod generated;
mod natural;
mod rules;
pub use adding::*;
pub use generated::GeneratedMobs;
pub use natural::*;
pub use rules::*;

pub use crate::spawn_data::Category;
/// Deviations from Vanilla's spawn numbers (`performance.spawning`). The default is Vanilla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnLimits {
    /// Mob cap per category, in [`Category::ALL`] order (`getMaxInstancesPerChunk`).
    pub caps: [i32; 7],
    /// Despawn distance of every category; `None` keeps each category's own.
    pub despawn_distance: Option<i32>,
    /// `performance.spawning.skip-out-of-reach`: attempts that cannot reach a player are left
    /// out ([`reach`]).
    pub skip_out_of_reach: bool,
}

impl Default for SpawnLimits {
    fn default() -> Self {
        SpawnLimits {
            caps: Category::ALL.map(Category::max_per_chunk),
            despawn_distance: None,
            skip_out_of_reach: false,
        }
    }
}

impl SpawnLimits {
    fn cap(&self, c: Category) -> i32 {
        self.caps[c.index()]
    }

    fn despawn_distance(&self, c: Category) -> i32 {
        self.despawn_distance
            .unwrap_or_else(|| c.despawn_distance())
    }
}

pub use crate::spawn_data::SpawnTable;

pub use crate::spawn_data::StructureOverride;

impl SpawnTable {
    /// A table of the biomes' spawn settings and the structures' spawn overrides.
    pub fn new(
        biomes: Vec<BiomeSpawns>,
        structures: FxHashMap<Box<str>, [Option<StructureOverride>; 7]>,
    ) -> Self {
        SpawnTable {
            biomes,
            structures,
            overridden: std::sync::OnceLock::new(),
            walk: std::sync::OnceLock::new(),
            costed: std::sync::OnceLock::new(),
        }
    }

    /// Whether any biome gives `t` a spawn cost: else no biome needs to be looked up for it.
    fn costs_anywhere(&self, t: EntityTypeId) -> bool {
        self.costed
            .get_or_init(|| {
                let mut types: Vec<EntityTypeId> = self
                    .biomes
                    .iter()
                    .flat_map(|b| b.spawn_costs.iter().map(|c| c.0))
                    .collect();
                types.sort_unstable();
                types.dedup();
                types
            })
            .binary_search(&t)
            .is_ok()
    }

    /// How far the attempts of `category` walk ([`reach::walk_of`]), over the biomes' lists,
    /// the structures' overrides and the fortress enemies.
    fn walk(&self, category: Category) -> i32 {
        self.walk.get_or_init(|| {
            Category::ALL.map(|c| {
                let i = c.index();
                let biomes = self.biomes.iter().flat_map(|b| &b.by_category[i]);
                let structures = self
                    .structures
                    .values()
                    .filter_map(|o| o[i].as_ref())
                    .flat_map(|o| &o.spawns);
                let fortress = if c == Category::Monster {
                    natural::fortress_enemies()
                } else {
                    &[]
                };
                reach::walk_of(biomes.chain(structures).chain(fortress))
            })
        })[category.index()]
    }

    /// Per category whether any structure overrides its spawns and whether any override
    /// lists mobs.
    fn overrides(&self, category: Category) -> (bool, bool) {
        self.overridden.get_or_init(|| {
            let mut any = [(false, false); 7];
            for o in self.structures.values() {
                for (a, o) in any.iter_mut().zip(o) {
                    a.0 |= o.is_some();
                    a.1 |= o.as_ref().is_some_and(|o| !o.spawns.is_empty());
                }
            }
            any
        })[category.index()]
    }

    /// Whether any structure overrides the spawns of `category`.
    fn any_override(&self, category: Category) -> bool {
        self.overrides(category).0
    }

    /// Whether a structure's override of `category` lists any mob (else every override
    /// empties the list).
    fn override_spawns(&self, category: Category) -> bool {
        self.overrides(category).1
    }
}

/// Installs the process' spawn table (later calls are ignored).
pub fn install_table(table: std::sync::Arc<SpawnTable>) {
    let _ = INSTALLED.set(table);
}

/// `WeightedList.getRandom`.
fn pick(list: &[SpawnEntry], random: &mut LegacyRandom) -> Option<SpawnEntry> {
    let total: i32 = list.iter().map(|e| e.weight).sum();
    if total <= 0 {
        return None;
    }
    let mut roll = random.next_int_bounded(total);
    for e in list {
        roll -= e.weight;
        if roll < 0 {
            return Some(*e);
        }
    }
    None
}

/// What the spawner needs to know about the world besides the level.
#[derive(Clone, Copy, Debug)]
pub struct SpawnInput<'a> {
    /// Non-spectator players with their position.
    pub players: &'a [(EntityId, Vec3)],
    pub spawn_point: Option<BlockPos>,
    /// `spawnEnemies`: the `spawn_monsters` game rule (`isSpawningMonsters`, no difficulty check).
    pub spawn_enemies: bool,
    pub difficulty: Difficulty,
    pub env: Environment,
    pub limits: SpawnLimits,
    /// The `spawn_mobs` rule and the clock for lightning (`tickThunder` runs in every spawning
    /// chunk, whether mobs spawn or not).
    pub thunder: crate::state::lightning::StrikeInput,
    /// The categories whose natural spawn round is this tick, by [`Category::index`]
    /// ([`due_categories`]). None: only the shuffled chunks and their thunder.
    pub due: [bool; 7],
}

/// The categories whose natural spawn round is at `game_time`, given the ticks between rounds
/// per category in [`Category::ALL`] order (`performance.spawning.*-interval`). Vanilla's
/// intervals (1, and 400 for the persistent `creature`) give `spawnPersistent` and every other
/// category each tick.
pub fn due_categories(intervals: [u16; 7], game_time: i64) -> [bool; 7] {
    intervals.map(|n| n <= 1 || game_time.rem_euclid(i64::from(n)) == 0)
}

/// Per-player mob counts (`LocalMobCapCalculator.MobCounts`), by [`NearbyPlayers`] slot.
#[derive(Debug, Default)]
struct LocalCaps {
    counts: Vec<[i32; 7]>,
    /// The number of players below the cap per category (counts only grow during a tick).
    below: [usize; 7],
    /// The mob cap per category ([`SpawnLimits::caps`]).
    caps: [i32; 7],
}

impl LocalCaps {
    /// `addMob` for one player.
    fn add(&mut self, slot: u32, c: Category, n: i32) {
        let count = &mut self.counts[slot as usize][c.index()];
        let max = self.caps[c.index()];
        if *count < max && *count + n >= max {
            self.below[c.index()] -= 1;
        }
        *count += n;
    }

    /// `canSpawn` for the players close to a chunk.
    fn can_spawn(&self, c: Category, nearby: &NearbyPlayers, chunk: ChunkPos) -> bool {
        self.below[c.index()] > 0
            && nearby.around(chunk).iter().any(|&s| {
                self.counts[s as usize][c.index()] < self.caps[c.index()]
                    && nearby.is_close_for_spawning(s, chunk)
            })
    }

    /// The counts of every player in `nearby` (`addMob` for every counted mob): the mobs of
    /// the chunks close enough for spawning to the player. The chunks close to a player form
    /// one run of x per row of chunks, so the counts are prefix sums per row instead of every
    /// mob's chunk times every close player.
    fn count(
        nearby: &NearbyPlayers,
        mob_chunks: &FxHashMap<ChunkPos, [i32; 7]>,
        caps: [i32; 7],
    ) -> LocalCaps {
        let mut rows: FxHashMap<i32, Vec<ChunkCounts>> = FxHashMap::default();
        for (&chunk, &n) in mob_chunks {
            rows.entry(chunk.z).or_default().push((chunk.x, n));
        }
        let mut rows: Vec<(i32, Vec<ChunkCounts>)> = rows.into_iter().collect();
        rows.sort_unstable_by_key(|r| r.0);
        for (_, row) in &mut rows {
            row.sort_unstable_by_key(|e| e.0);
            let mut sum = [0; 7];
            for (_, n) in row.iter_mut() {
                for (s, v) in sum.iter_mut().zip(n.iter_mut()) {
                    *s += *v;
                    *v = *s;
                }
            }
        }
        let mut local = LocalCaps {
            counts: vec![[0; 7]; nearby.slot_count()],
            below: [0; 7],
            caps,
        };
        for (slot, pos, home) in nearby.players() {
            let mut total = [0; 7];
            let first = rows.partition_point(|r| r.0 < home.z - RADIUS);
            let last = rows.partition_point(|r| r.0 <= home.z + RADIUS);
            for (z, row) in rows.get(first..last).unwrap_or(&[]) {
                let z = *z;
                let range = nearby.spawn_range(slot);
                let close = |x| chunk_center_distance_sqr(ChunkPos::new(x, z), pos) < range;
                // The own column is the nearest one of the row.
                if !close(home.x) {
                    continue;
                }
                let dz = f64::from(z) * 16.0 + 8.0 - pos.z;
                let half = (range - dz * dz).max(0.0).sqrt();
                let guess = |x: f64| ((x - 8.0) / 16.0).floor() as i32;
                let mut lo = guess(pos.x - half).clamp(home.x - RADIUS, home.x);
                while lo < home.x && !close(lo) {
                    lo += 1;
                }
                while lo > home.x - RADIUS && close(lo - 1) {
                    lo -= 1;
                }
                let mut hi = guess(pos.x + half).clamp(home.x, home.x + RADIUS);
                while hi > home.x && !close(hi) {
                    hi -= 1;
                }
                while hi < home.x + RADIUS && close(hi + 1) {
                    hi += 1;
                }
                let start = row.partition_point(|e| e.0 < lo);
                let end = row.partition_point(|e| e.0 <= hi);
                if end > start {
                    let below = start.checked_sub(1).map_or([0; 7], |i| row[i].1);
                    for ((t, a), b) in total.iter_mut().zip(row[end - 1].1).zip(below) {
                        *t += a - b;
                    }
                }
            }
            local.counts[slot as usize] = total;
            for c in Category::ALL {
                if total[c.index()] < caps[c.index()] {
                    local.below[c.index()] += 1;
                }
            }
        }
        local
    }
}

/// The chunk x of a row of chunks and the mob counts summed up to it.
type ChunkCounts = (i32, [i32; 7]);

/// `NaturalSpawner.SpawnState` of one tick.
#[derive(Debug, Default)]
struct SpawnState {
    spawnable_chunks: i32,
    counts: [i32; 7],
    local: LocalCaps,
}

impl SpawnState {
    fn can_spawn_global(&self, c: Category, limits: &SpawnLimits) -> bool {
        let max = limits.cap(c) * self.spawnable_chunks / 289;
        self.counts[c.index()] < max
    }
}

/// `PotentialCalculator`: the charges of the mobs with a spawn cost.
#[derive(Debug, Default)]
struct Potential {
    charges: Vec<(BlockPos, f64)>,
}

impl Potential {
    fn add(&mut self, pos: BlockPos, charge: f64) {
        if charge != 0.0 {
            self.charges.push((pos, charge));
        }
    }

    /// `getPotentialEnergyChange`.
    fn energy_change(&self, pos: BlockPos, charge: f64) -> f64 {
        if charge == 0.0 {
            return 0.0;
        }
        let mut sum = 0.0;
        for &(p, c) in &self.charges {
            let d = p.dist_sqr(pos);
            sum += if d == 0.0 {
                f64::INFINITY
            } else {
                c / d.sqrt()
            };
        }
        sum * charge
    }
}

/// The reusable state of a world's spawner.
#[derive(Debug, Default)]
pub struct Spawner {
    chunks: Vec<ChunkPos>,
    nearby: NearbyPlayers,
    close: CloseForSpawning,
    mob_chunks: FxHashMap<ChunkPos, [i32; 7]>,
    potential: Potential,
    /// Parsed structure data of chunks.
    pub structures: super::structures::StructureIndex,
    /// Chunks that passed the spawn step and wait for their animals.
    pub generated: Vec<ChunkPos>,
    /// What each busy tile keeps between ticks with parallel chunk ticks ([`tick_tiled`]).
    tiles: FxHashMap<TilePos, TileSpawner>,
    /// The chunks around the players and their flags ([`collect_spawning_chunks`]).
    candidates: Vec<ChunkPos>,
    flags: SpawnFlags,
    /// The players by cell for `performance.spawning.skip-out-of-reach`, and the world
    /// round's memo.
    reach: reach::ReachIndex,
    reach_memo: reach::ReachMemo,
    /// The categories out of reach of each of `chunks` (bit [`Category::index`]).
    out_of_reach: Vec<u8>,
}

/// `canSpawnEntitiesInChunk` (ticking and inside the world border) of the chunks around the
/// players, worked out for the tick as a parallel phase: a grid over their bounding box,
/// "unknown" outside.
#[derive(Debug, Default)]
struct SpawnFlags {
    min: ChunkPos,
    width: i32,
    height: i32,
    /// 0 = unknown, 1 = no, 2 = yes.
    cells: Vec<u8>,
}

/// Largest grid of [`SpawnFlags`] in chunks; larger boxes go without one.
const FLAGS_AREA: i64 = 1 << 22;

impl SpawnFlags {
    /// An empty grid over the bounding box of `chunks` (none when it is too large).
    fn reset(&mut self, chunks: &[ChunkPos]) {
        self.cells.clear();
        self.width = 0;
        self.height = 0;
        let Some(first) = chunks.first() else {
            return;
        };
        let (mut min, mut max) = (*first, *first);
        for c in chunks {
            min = ChunkPos::new(min.x.min(c.x), min.z.min(c.z));
            max = ChunkPos::new(max.x.max(c.x), max.z.max(c.z));
        }
        let width = i64::from(max.x) - i64::from(min.x) + 1;
        let height = i64::from(max.z) - i64::from(min.z) + 1;
        if width * height > FLAGS_AREA {
            return;
        }
        self.min = min;
        self.width = i32::try_from(width).unwrap_or(0);
        self.height = i32::try_from(height).unwrap_or(0);
        self.cells
            .resize(usize::try_from(width * height).unwrap_or(0), 0);
    }

    #[inline]
    fn cell(&self, c: ChunkPos) -> Option<usize> {
        let (x, z) = (c.x.wrapping_sub(self.min.x), c.z.wrapping_sub(self.min.z));
        ((0..self.width).contains(&x) && (0..self.height).contains(&z))
            .then(|| usize::try_from(z * self.width + x).unwrap_or(0))
    }

    fn set(&mut self, c: ChunkPos, yes: bool) {
        if let Some(i) = self.cell(c) {
            self.cells[i] = 1 + u8::from(yes);
        }
    }

    /// The flag of `c`, `None` when it was not worked out.
    #[inline]
    fn get(&self, c: ChunkPos) -> Option<bool> {
        match self.cells.get(self.cell(c)?)? {
            0 => None,
            v => Some(*v == 2),
        }
    }
}

/// A tile's own caches with parallel chunk ticks.
#[derive(Debug, Default)]
struct TileSpawner {
    structures: super::structures::StructureIndex,
    close: CloseForSpawning,
    reach: reach::ReachMemo,
}

/// A mob a spawn round finished: what `addFreshEntityWithPassengers` and `afterSpawn` need.
struct NewMob {
    mob: MobData,
    pos: Vec3,
    y_rot: f32,
    /// Head and body yaw ([`natural_look`]).
    look: (f32, f32),
    extra: Vec<ExtraMob>,
    /// The block position, with the charge of the mob's spawn cost.
    block: BlockPos,
    charge: f64,
    /// The school leader of the spawn group this fish follows (`SchoolSpawnGroupData`).
    follows: Option<Placed>,
}

/// A mob a spawn round placed: added to the world, or the index in a tile's list.
#[derive(Clone, Copy, Debug)]
enum Placed {
    Id(EntityId),
    Index(usize),
}

/// Where a spawn round reads, draws its random numbers and puts its mobs: the world itself in
/// Vanilla's order ([`WorldRound`]) or one tile of the parallel chunk ticks ([`TileRound`]). The
/// spawn logic ([`spawn_category_for_chunk`]) is the same for both.
trait Round {
    /// The level, for reads.
    fn level(&self) -> &Level;
    /// The round's random (`level.random`).
    fn random(&mut self) -> &mut LegacyRandom;
    /// Runs `f` with the level next to the round's random.
    fn with_level_random<T>(&mut self, f: impl FnOnce(&Level, &mut LegacyRandom) -> T) -> T;
    /// The level next to the structure index.
    fn level_structures(&mut self) -> (&Level, &mut super::structures::StructureIndex);
    /// Runs `f` with the level, the structure index and the round's random.
    fn with_level_structures_random<T>(
        &mut self,
        f: impl FnOnce(&Level, &mut super::structures::StructureIndex, &mut LegacyRandom) -> T,
    ) -> T;
    /// The seed of a new mob's own random.
    fn entity_seed(&mut self) -> i64;
    /// `PotentialCalculator.getPotentialEnergyChange`.
    fn energy_change(&self, pos: BlockPos, charge: f64) -> f64;
    /// `canSpawnForCategoryLocal`.
    fn can_spawn_local(&self, c: Category, nearby: &NearbyPlayers, chunk: ChunkPos) -> bool;
    /// `addFreshEntityWithPassengers` and `afterSpawn`: the mob, its charge and the counts.
    fn spawned(
        &mut self,
        nearby: &NearbyPlayers,
        chunk: ChunkPos,
        c: Category,
        new: NewMob,
    ) -> Placed;
}

/// A spawn round on the world itself: mobs are added at once and the level's random is used
/// in place, as in Vanilla.
struct WorldRound<'a> {
    level: &'a mut Level,
    structures: &'a mut super::structures::StructureIndex,
    potential: &'a mut Potential,
    close: &'a mut CloseForSpawning,
    state: &'a mut SpawnState,
    /// Mobs added so far: the local caps only change with them.
    spawns: u32,
}

impl Round for WorldRound<'_> {
    #[inline]
    fn level(&self) -> &Level {
        self.level
    }

    #[inline]
    fn random(&mut self) -> &mut LegacyRandom {
        self.level.random()
    }

    #[inline]
    fn with_level_random<T>(&mut self, f: impl FnOnce(&Level, &mut LegacyRandom) -> T) -> T {
        with_level_random(self.level, f)
    }

    #[inline]
    fn level_structures(&mut self) -> (&Level, &mut super::structures::StructureIndex) {
        (self.level, self.structures)
    }

    #[inline]
    fn with_level_structures_random<T>(
        &mut self,
        f: impl FnOnce(&Level, &mut super::structures::StructureIndex, &mut LegacyRandom) -> T,
    ) -> T {
        let structures = &mut *self.structures;
        with_level_random(self.level, |level, random| f(level, structures, random))
    }

    #[inline]
    fn entity_seed(&mut self) -> i64 {
        self.level.seeds.entity_seed()
    }

    #[inline]
    fn energy_change(&self, pos: BlockPos, charge: f64) -> f64 {
        self.potential.energy_change(pos, charge)
    }

    #[inline]
    fn can_spawn_local(&self, c: Category, nearby: &NearbyPlayers, chunk: ChunkPos) -> bool {
        self.state.local.can_spawn(c, nearby, chunk)
    }

    fn spawned(
        &mut self,
        nearby: &NearbyPlayers,
        chunk: ChunkPos,
        c: Category,
        new: NewMob,
    ) -> Placed {
        let id = add_mob_looking(
            self.level,
            new.mob,
            new.pos,
            (new.y_rot, new.look),
            new.extra,
            SpawnReason::Natural,
        );
        if let Some(Placed::Id(leader)) = new.follows {
            super::fam::wildlife::fish::follow_from_spawn(&mut self.level.entities, id, leader);
        }
        self.potential.add(new.block, new.charge);
        self.spawns += 1;
        self.state.counts[c.index()] += 1;
        for &slot in self.close.get(nearby, chunk) {
            self.state.local.add(slot, c, 1);
        }
        Placed::Id(id)
    }
}

/// A spawn round of one tile with parallel chunk ticks: it only reads the level, draws from the
/// tile's random and collects its mobs; [`tick_tiled`] adds them afterwards. What other tiles
/// spawn in the same tick is not seen, so each tile only fills its share of every player's
/// headroom below the local cap (`natural::split_headroom`).
struct TileRound<'a> {
    level: &'a Level,
    random: LegacyRandom,
    seeds: LegacyRandom,
    structures: &'a mut super::structures::StructureIndex,
    close: &'a mut CloseForSpawning,
    world_potential: &'a Potential,
    potential: Potential,
    caps: &'a LocalCaps,
    /// The mobs this tile may still spawn this tick, per player slot and category: its share
    /// of the player's headroom, less what it spawned.
    left: FxHashMap<u32, [i32; 7]>,
    out: Vec<NewMob>,
}

impl Round for TileRound<'_> {
    #[inline]
    fn level(&self) -> &Level {
        self.level
    }

    #[inline]
    fn random(&mut self) -> &mut LegacyRandom {
        &mut self.random
    }

    #[inline]
    fn with_level_random<T>(&mut self, f: impl FnOnce(&Level, &mut LegacyRandom) -> T) -> T {
        f(self.level, &mut self.random)
    }

    #[inline]
    fn level_structures(&mut self) -> (&Level, &mut super::structures::StructureIndex) {
        (self.level, self.structures)
    }

    #[inline]
    fn with_level_structures_random<T>(
        &mut self,
        f: impl FnOnce(&Level, &mut super::structures::StructureIndex, &mut LegacyRandom) -> T,
    ) -> T {
        f(self.level, self.structures, &mut self.random)
    }

    #[inline]
    fn entity_seed(&mut self) -> i64 {
        self.seeds.next_long()
    }

    fn energy_change(&self, pos: BlockPos, charge: f64) -> f64 {
        self.world_potential.energy_change(pos, charge) + self.potential.energy_change(pos, charge)
    }

    fn can_spawn_local(&self, c: Category, nearby: &NearbyPlayers, chunk: ChunkPos) -> bool {
        self.caps.below[c.index()] > 0
            && nearby.around(chunk).iter().any(|&s| {
                self.left.get(&s).is_some_and(|l| l[c.index()] > 0)
                    && nearby.is_close_for_spawning(s, chunk)
            })
    }

    fn spawned(
        &mut self,
        nearby: &NearbyPlayers,
        chunk: ChunkPos,
        c: Category,
        new: NewMob,
    ) -> Placed {
        self.potential.add(new.block, new.charge);
        for &slot in self.close.get(nearby, chunk) {
            if let Some(l) = self.left.get_mut(&slot) {
                l[c.index()] -= 1;
            }
        }
        self.out.push(new);
        Placed::Index(self.out.len() - 1)
    }
}

/// The spawn cost of a type at a position (`getRoughBiome(pos).getMobSpawnCost(type)`); the
/// biome is only read for types that some biome gives a cost.
fn spawn_cost(
    level: &Level,
    table: &SpawnTable,
    t: EntityTypeId,
    pos: BlockPos,
) -> Option<(f64, f64)> {
    if !table.costs_anywhere(t) {
        return None;
    }
    table
        .biome(rough_biome(level, pos))
        .and_then(|b| b.spawn_cost(t))
}

/// `getRoughBiome`: the noise biome of the quart position without the biome zoom.
fn rough_biome(level: &Level, pos: BlockPos) -> u16 {
    let default = level.chunks.info().default_biome;
    let Some(c) = level.chunks.biome_chunk(pos.chunk()) else {
        return default;
    };
    let sections = c.chunk.sections();
    let min_quart = c.chunk.min_section() * 4;
    let len = i32::try_from(sections.len()).unwrap_or(0);
    let qy = (pos.y >> 2).clamp(min_quart, min_quart + len * 4 - 1);
    let index = usize::try_from((qy - min_quart) >> 2).unwrap_or(0);
    sections[index].biome(
        ((pos.x >> 2) & 3) as u32,
        (qy & 3) as u32,
        ((pos.z >> 2) & 3) as u32,
    )
}

/// Whether a mob counts for the caps (`!isPersistenceRequired && !requiresCustomPersistence`).
fn counts_for_caps(level: &Level, id: EntityId, m: &MobData) -> bool {
    !m.persistent
        && !super::fam::requires_custom_persistence(m)
        && level.entities.vehicle_of(id).is_none()
        && !level.entities.is_leashed(id)
}

/// `NaturalSpawner.spawnMobsForChunkGeneration`: the animals of a freshly generated chunk.
/// Vanilla spawns them into the proto chunk, so they load with the chunk's other entities: a
/// chunk that is not accessible (full but hidden, e.g. released by a pregeneration before its
/// first tick) keeps them in its stored entities instead of live in an unloaded chunk.
pub fn spawn_for_chunk_generation(
    level: &mut Level,
    table: &SpawnTable,
    env: &Environment,
    chunk: ChunkPos,
    (seed, region): (i64, &AnyPositional),
    difficulty: Difficulty,
) {
    spawn_animals(level, table, env, chunk, (seed, region), difficulty);
    if level.chunks.visibility(chunk) == hybrid_world::chunks::Visibility::Hidden {
        level.unload_hidden_entities(chunk);
    }
}

/// `RandomState.getOrCreateRandomFactory(WORLDGEN_REGION_RANDOM)` of a dimension: the factory
/// of `WorldGenRegion.getRandom()`. `legacy`: its noise settings' `legacy_random_source` (the
/// nether and the end).
pub fn region_random_factory(seed: i64, legacy: bool) -> AnyPositional {
    hybrid_worldgen::random_state::RandomState::without_noises(seed, legacy)
        .random_factory("minecraft:worldgen_region_random")
}

/// `WorldGenRegion.getRandom()` of the chunk whose corner is `(xo, zo)`: Vanilla's own in
/// legacy dimensions; the mobs draw from a legacy random, so a Xoroshiro one (the overworld)
/// seeds one, distribution equal.
fn region_random(factory: &AnyPositional, xo: i32, zo: i32) -> LegacyRandom {
    use hybrid_base::random::PositionalRandomFactory;
    match factory.at(xo, 0, zo) {
        AnyRandom::Legacy(r) => r,
        AnyRandom::Xoroshiro(mut r) => LegacyRandom::new(r.next_long()),
    }
}

fn spawn_animals(
    level: &mut Level,
    table: &SpawnTable,
    env: &Environment,
    chunk: ChunkPos,
    (seed, region): (i64, &AnyPositional),
    difficulty: Difficulty,
) {
    // `sourcePos`: the chunk's corner at the top of the world.
    let biome = level.biome(BlockPos::new(chunk.x * 16, level.max_y(), chunk.z * 16));
    let Some(b) = table.biome(biome) else {
        return;
    };
    let mobs = b.by_category[Category::Creature.index()].clone();
    if mobs.is_empty() {
        return;
    }
    let probability = b.creature_probability;
    // `WorldgenRandom.setDecorationSeed(seed, minX, minZ)` on a fresh random.
    let mut random = LegacyRandom::new(seed);
    let a = random.next_long() | 1;
    let c = random.next_long() | 1;
    let decoration = i64::from(chunk.x * 16)
        .wrapping_mul(a)
        .wrapping_add(i64::from(chunk.z * 16).wrapping_mul(c))
        ^ seed;
    random.set_seed(decoration);
    let (xo, zo) = (chunk.x * 16, chunk.z * 16);
    // The region's own random for the spawn rules and `finalizeSpawn` (a strider's jockey),
    // so they draw nothing from the placement random above.
    let mut region = region_random(region, xo, zo);
    while random.next_float() < probability {
        let Some(entry) = pick(&mobs, &mut random) else {
            continue;
        };
        let count = entry.sample_count(&mut random);
        let mut x = xo + random.next_int_bounded(16);
        let mut z = zo + random.next_int_bounded(16);
        let (start_x, start_z) = (x, z);
        let mut group_index = 0;
        let mut group = GroupData::None;
        for _ in 0..count {
            let mut success = false;
            let mut attempts = 0;
            while !success && attempts < 4 {
                attempts += 1;
                let pos = top_non_colliding(level, env, entry.type_id, x, z);
                if entry.type_id.info().summonable && spawn_position_ok(level, entry.type_id, pos) {
                    let width = f64::from(entry.type_id.info().width);
                    let fx =
                        f64::from(x).clamp(f64::from(xo) + width, f64::from(xo) + 16.0 - width);
                    let fz =
                        f64::from(z).clamp(f64::from(zo) + width, f64::from(zo) + 16.0 - width);
                    let at = Vec3::new(fx, f64::from(pos.y), fz);
                    // `getSpawnAABB`; a region has no entities to collide with.
                    let aabb = crate::block::spawner::spawn_aabb(entry.type_id, at);
                    let mut scratch = Vec::new();
                    let block = BlockPos::containing(fx, f64::from(pos.y), fz);
                    let kind = Kind::of(entry.type_id);
                    // A blocked spot, failed spawn rules or a type that is no mob: Vanilla's
                    // `continue` tries the same spot again, without moving on.
                    let Some(kind) = kind.filter(|&k| {
                        physics::no_collision(&level.view(), &aabb, &mut scratch)
                            && check_spawn_rules(
                                level,
                                env,
                                k,
                                block,
                                &mut region,
                                SpawnReason::ChunkGeneration,
                            )
                    }) else {
                        continue;
                    };
                    let y_rot = random.next_float() * 360.0;
                    let seed = crate::seeds::new_entity_seed(&level.seeds);
                    let mut mob = MobData::new(kind, seed);
                    if mob_check_spawn_rules(level, env, &mob, block)
                        && check_spawn_obstruction(level, env, &mob, at)
                    {
                        let extra = finalize_in_group(
                            level,
                            Some(table),
                            env,
                            &mut mob,
                            block,
                            difficulty,
                            group_index,
                            &mut group,
                            SpawnReason::ChunkGeneration,
                            &mut region,
                        );
                        group_index += 1;
                        add_mob_looking(
                            level,
                            mob,
                            at,
                            (y_rot, natural_look(seed)),
                            extra,
                            SpawnReason::ChunkGeneration,
                        );
                        success = true;
                    } else {
                        // The rejected mob was created all the same: its entity id is taken.
                        let _ = level.network_ids().next();
                    }
                }
                x += random.next_int_bounded(5) - random.next_int_bounded(5);
                z += random.next_int_bounded(5) - random.next_int_bounded(5);
                while x < xo || x >= xo + 16 || z < zo || z >= zo + 16 {
                    x = start_x + random.next_int_bounded(5) - random.next_int_bounded(5);
                    z = start_z + random.next_int_bounded(5) - random.next_int_bounded(5);
                }
            }
        }
    }
}

/// A finalized mob and its riders before insertion into a level.
#[derive(Debug)]
pub struct PreparedMob {
    pub data: MobData,
    extra: Vec<ExtraMob>,
}

impl PreparedMob {
    /// Insert once, applying the caller's data before the event and pairing.
    pub fn spawn(
        self,
        level: &mut Level,
        pos: Vec3,
        reason: u32,
        loaded: impl FnOnce(&mut Level, EntityId),
    ) -> EntityId {
        add_mob_with_code(level, self.data, pos, 0.0, self.extra, reason, loaded)
    }
}

/// Construct a mob whose constructor already took its seed from the entity seed stream
/// (`seed`), else take the next one.
pub fn prepare_mob(
    level: &mut Level,
    table: Option<&SpawnTable>,
    kind: Kind,
    pos: Vec3,
    difficulty: Difficulty,
    finalize_spawn: bool,
    seed: Option<i64>,
) -> PreparedMob {
    let seed = seed.unwrap_or_else(|| level.seeds.entity_seed());
    if kind == Kind::EnderDragon {
        crate::mob::boss::dragon::part_seeds(&level.seeds);
    }
    let mut mob = MobData::new(kind, seed);
    let block = BlockPos::containing(pos.x, pos.y, pos.z);
    let env = Environment::default();
    let extra = if finalize_spawn {
        with_level_random(level, |level, random| {
            finalize(
                level,
                table,
                &env,
                &mut mob,
                block,
                difficulty,
                0,
                SpawnReason::Command,
                random,
            )
        })
    } else {
        Vec::new()
    };
    // `EntityType.loadEntityRecursive` of `{id}` reads no `Rotation`: yaw, head and body 0;
    // `snapTo` keeps it (no draw from the level random).
    PreparedMob { data: mob, extra }
}

/// `CatSpawner`'s state.
#[derive(Debug, Default)]
pub struct CatSpawner {
    next_tick: i32,
}

/// `CatSpawner.tick`: every minute a cat may spawn 8–24 blocks from a random player: in a
/// village (`isCloseToVillage(pos, 2)`, more than four occupied homes within 48 blocks and fewer
/// than five cats) or in a swamp hut (`#cats_spawn_in`, a black persistent cat when none is
/// within 16 blocks).
pub fn cat_spawner_tick(
    level: &mut Level,
    table: Option<&SpawnTable>,
    spawner: &mut CatSpawner,
    structures: &mut super::structures::StructureIndex,
    env: &Environment,
    difficulty: Difficulty,
    players: &[EntityId],
) {
    spawner.next_tick -= 1;
    if spawner.next_tick > 0 {
        return;
    }
    spawner.next_tick = 1200;
    if players.is_empty() {
        return;
    }
    // `getRandomPlayer`.
    let i = level
        .random()
        .next_int_bounded(i32::try_from(players.len()).unwrap_or(i32::MAX));
    let Some(p) = usize::try_from(i)
        .ok()
        .and_then(|i| players.get(i))
        .and_then(|&id| level.entities.store.get(id))
        .map(|e| e.pos())
    else {
        return;
    };
    let r = level.random();
    let x = (8 + r.next_int_bounded(24)) * if r.next_boolean() { -1 } else { 1 };
    let z = (8 + r.next_int_bounded(24)) * if r.next_boolean() { -1 } else { 1 };
    let base = BlockPos::containing(p.x, p.y, p.z);
    let pos = BlockPos::new(base.x + x, base.y, base.z + z);
    let loaded = (-10..=10).step_by(10).all(|dx| {
        (-10..=10)
            .step_by(10)
            .all(|dz| level.is_loaded(BlockPos::new(pos.x + dx, pos.y, pos.z + dz)))
    });
    if !loaded || !spawn_position_ok(level, hybrid_data::entity::ids::CAT, pos) {
        return;
    }
    if level.entities.poi.is_close_to_village(pos, 2) {
        // `spawnInVillage`.
        let homes = level.entities.poi.count_in_range(
            |t| t == crate::poi::PoiType::Home,
            pos,
            48,
            crate::poi::Occupancy::IsOccupied,
        );
        if homes <= 4 {
            return;
        }
        let area = hybrid_base::Aabb::new(
            f64::from(pos.x) - 48.0,
            f64::from(pos.y) - 8.0,
            f64::from(pos.z) - 48.0,
            f64::from(pos.x) + 49.0,
            f64::from(pos.y) + 9.0,
            f64::from(pos.z) + 49.0,
        );
        let mut cats = 0;
        let ents = &level.entities;
        ents.store.for_each_in(&area, false, |id| {
            cats += usize::from(ents.mob(id).is_some_and(|m| m.kind == Kind::Cat));
        });
        if cats < 5 {
            spawn_cat(level, table, env, difficulty, pos, false);
        }
        return;
    }
    let mut in_hut = false;
    structures.structures_at(level, pos, |name, in_piece, _| {
        in_hut |= in_piece && name == names::worldgen::structure::SWAMP_HUT;
    });
    if !in_hut {
        return;
    }
    // `spawnInHut`: no cat within 16 × 8 × 16.
    let area = hybrid_base::Aabb::new(
        f64::from(pos.x) - 16.0,
        f64::from(pos.y) - 8.0,
        f64::from(pos.z) - 16.0,
        f64::from(pos.x) + 17.0,
        f64::from(pos.y) + 9.0,
        f64::from(pos.z) + 17.0,
    );
    let mut cats = false;
    let ents = &level.entities;
    ents.store.for_each_in(&area, false, |id| {
        cats |= ents.mob(id).is_some_and(|m| m.kind == Kind::Cat);
    });
    if cats {
        return;
    }
    spawn_cat(level, table, env, difficulty, pos, true);
}

/// `CatSpawner.spawnCat(pos, level, makePersistent)`. Vanilla finalizes the cat before it is
/// moved to `pos`, so the variant's spawn conditions see the origin.
fn spawn_cat(
    level: &mut Level,
    table: Option<&SpawnTable>,
    env: &Environment,
    difficulty: Difficulty,
    pos: BlockPos,
    in_hut: bool,
) {
    let seed = crate::seeds::new_entity_seed(&level.seeds);
    let mut cat = MobData::new(Kind::Cat, seed);
    let extra = with_level_random(level, |level, random| {
        finalize(
            level,
            table,
            env,
            &mut cat,
            BlockPos::new(0, 0, 0),
            difficulty,
            0,
            SpawnReason::Natural,
            random,
        )
    });
    if in_hut {
        cat.persistent = true;
    }
    // `snapTo(BlockPos, 0, 0)`: the bottom centre, yaw 0; the head keeps the constructor's yaw.
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    let look = (0.0, (crate::mob::constructor_y_rot(seed), 0.0));
    add_mob_looking(level, cat, at, look, extra, SpawnReason::Event);
}

/// Retire the loaded packs after the server and its workers have stopped.
#[cfg(feature = "embedding")]
pub fn retire() {
    INSTALLED.clear();
}

#[cfg(test)]
mod tests;
