//! The natural spawn round: chunk selection, mob picking and placement per category.

use crate::actions::{Game, LightningActions};
use hybrid_data::names;

use super::super::MobData;
use super::super::fam::{ExtraMob, GroupData, Relation, SpawnReason};
use super::super::kinds::Kind;
use super::super::nearby::{NearbyPlayers, RADIUS, chunk_center_distance_sqr};
use super::{
    AroundMemo, Category, LocalCaps, NewMob, Placed, Potential, Round, SpawnEntry, SpawnFlags,
    SpawnInput, SpawnLimits, SpawnState, SpawnTable, Spawner, TickingMemo, TileRound, WorldRound,
    add_mob_looking, counts_for_caps, distance, finalize_in_group, natural_look, pick, spawn_cost,
    surface_y_of, valid_position_for_mob, valid_position_for_type,
};
use crate::level::tiles::{PHASE_PART, Phase, Phases, TilePos, TileRun, sort_chunks, tile_seed};
use crate::state::Level;
use distance::right_distance;
use hybrid_base::hash::FxHashMap;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_chunk::{HeightmapKind, ProtoChunk};
use hybrid_data::block::{BlockState, flags, ids};
use hybrid_platform::time::{Duration, Instant};
use std::sync::Arc;

/// `ServerChunkCache.tickChunks`' spawning chunks: counts, caps, and per shuffled chunk near
/// players the thunder (`tickThunder`) and one attempt per category.
pub fn tick(
    level: &mut Level,
    table: &SpawnTable,
    spawner: &mut Spawner,
    input: &SpawnInput<'_>,
    phases: &Phases<'_>,
) {
    if input.players.is_empty() {
        return;
    }
    spawner.nearby.update(input.players);
    player_spawn_ranges(level, &mut spawner.nearby, input);
    update_reach(spawner, table, input);
    tick_world(level, table, spawner, input, phases);
}

/// Paper's `PlayerNaturallySpawnCreaturesEvent` of every player while mobs spawn: the chunk
/// radius around each player that natural spawning picks from ([`RADIUS`], Vanilla's 128
/// blocks, unless a plugin changes it), or none for a cancelled one.
fn player_spawn_ranges(level: &Level, nearby: &mut NearbyPlayers, input: &SpawnInput<'_>) {
    use crate::gameplay_actions::{action, fire, kind_of};
    let ents = &level.entities;
    if !input.thunder.spawn_mobs
        || ents
            .hooks_for(kind_of(action::PLAYER_NATURAL_SPAWN))
            .is_none()
    {
        nearby.reset_spawn_ranges();
        return;
    }
    for &(id, _) in input.players {
        let fired = fire(ents, action::PLAYER_NATURAL_SPAWN, id, |a| {
            a.value(i64::from(RADIUS))
        });
        let radius = match fired {
            None => Some(RADIUS),
            Some(f) if f.cancelled || f.value < 0 => None,
            Some(f) => Some(i32::try_from(f.value).unwrap_or(RADIUS)),
        };
        nearby.set_spawn_range(id, radius);
    }
}

/// The players of the tick for `performance.spawning.skip-out-of-reach`.
fn update_reach(spawner: &mut Spawner, table: &SpawnTable, input: &SpawnInput<'_>) {
    let players = spawner.nearby.players().map(|(_, pos, _)| pos);
    let limits = &input.limits;
    spawner
        .reach
        .update(limits.skip_out_of_reach, players, table, |c| {
            limits.despawn_distance(c)
        });
}

/// [`tick`] after the players were taken over: the round on the world itself.
fn tick_world(
    level: &mut Level,
    table: &SpawnTable,
    spawner: &mut Spawner,
    input: &SpawnInput<'_>,
    phases: &Phases<'_>,
) {
    spawner.close.clear();
    if !input.thunder.spawn_mobs || !input.due.contains(&true) {
        // No categories: only the shuffled chunks and their thunder.
        collect_spawning_chunks(level, spawner, phases, &input.limits);
        let chunks = std::mem::take(&mut spawner.chunks);
        for &chunk in &chunks {
            tick_spawning_chunk(level, chunk, input);
        }
        spawner.chunks = chunks;
        return;
    }
    let mut state = create_state(level, table, spawner, input, phases);
    let categories = spawn_categories(&state, input);
    collect_spawning_chunks(level, spawner, phases, &input.limits);
    let chunks = std::mem::take(&mut spawner.chunks);
    let out_of_reach = std::mem::take(&mut spawner.out_of_reach);
    let flags = &spawner.flags;
    // The categories that may try at all: with every one out of reach, a chunk only ticks.
    let tried = categories.iter().fold(0u8, |m, c| m | 1 << c.index());
    let mut round = WorldRound {
        level,
        structures: &mut spawner.structures,
        potential: &mut spawner.potential,
        close: &mut spawner.close,
        state: &mut state,
        spawns: 0,
    };
    let mut times = CategoryTimes::new(round.level.timings.is_some());
    let mut wants = [false; 7];
    for (i, &chunk) in chunks.iter().enumerate() {
        // The chunks ahead start loading into the cache while this one spawns.
        for (ahead, stage) in [(3, 0), (2, 3)] {
            if let Some(&next) = chunks.get(i + ahead) {
                round.level.chunks.prefetch(next, stage);
            }
        }
        tick_spawning_chunk(round.level, chunk, input);
        let unreachable = out_of_reach.get(i).copied().unwrap_or(0);
        let skipped = |c: Category| unreachable & 1 << c.index() != 0;
        if tried & !unreachable == 0
            || !flags
                .get(chunk)
                .unwrap_or_else(|| can_spawn_entities_in_chunk(round.level, chunk))
        {
            continue;
        }
        let mut here = round.level.chunks.chunk(chunk).cloned();
        // `canSpawnForCategoryLocal` of every category: the local caps only change when a mob
        // is added, so the answers hold until then.
        let mut attempts = 0;
        for (want, &c) in wants.iter_mut().zip(&categories) {
            *want = !skipped(c) && round.can_spawn_local(c, &spawner.nearby, chunk);
            attempts += usize::from(*want);
        }
        if let Some(c) = &here {
            prefetch_starts(round.level, round.level.random_ref(), c, chunk, attempts);
        }
        let spawns = round.spawns;
        for (&want, &c) in wants.iter().zip(&categories) {
            let want = if round.spawns == spawns || skipped(c) {
                want
            } else {
                round.can_spawn_local(c, &spawner.nearby, chunk)
            };
            if want {
                let mark = times.start();
                spawn_category_for_chunk(
                    &mut round,
                    table,
                    &spawner.nearby,
                    flags,
                    input,
                    c,
                    chunk,
                    &mut here,
                );
                times.record(c, mark);
            }
        }
    }
    times.add_to(round.level);
    spawner.chunks = chunks;
    spawner.out_of_reach = out_of_reach;
}

/// The time of the spawn attempts by category while the server measures
/// ([`BlockTimings::spawning`](crate::level::timings::BlockTimings::spawning)); without a
/// measurement one branch per attempt.
struct CategoryTimes(Option<[(Duration, u64); 7]>);

impl CategoryTimes {
    fn new(timed: bool) -> Self {
        CategoryTimes(timed.then_some([(Duration::ZERO, 0); 7]))
    }

    #[inline]
    fn start(&self) -> Option<Instant> {
        self.0.is_some().then(hybrid_platform::time::now)
    }

    #[inline]
    fn record(&mut self, category: Category, mark: Option<Instant>) {
        if let (Some(times), Some(mark)) = (self.0.as_mut(), mark)
            && let Some(slot) = times.get_mut(category.index())
        {
            slot.0 += mark.elapsed();
            slot.1 += 1;
        }
    }

    fn add_to(self, level: &mut Level) {
        if let (Some(times), Some(timings)) = (self.0, level.timings.as_mut()) {
            for (slot, (time, count)) in timings.spawning.iter_mut().zip(times) {
                slot.0 += time;
                slot.1 += count;
            }
        }
    }
}

/// `tickSpawningChunk`: inhabited time, and the thunder of entity ticking chunks (which only
/// draws while it thunders).
fn tick_spawning_chunk(level: &mut Level, chunk: ChunkPos, input: &SpawnInput<'_>) {
    level.chunks.increment_inhabited_time(chunk);
    if level.is_thundering() && level.is_raining() && level.chunks.in_entity_ticking_range(chunk) {
        Game::tick_thunder(level, chunk, input.thunder);
    }
}

/// Prefetch hint for the start blocks of a chunk's next `attempts` spawn attempts
/// (`getRandomPosWithin`), on a copy of the round's random and as if each attempt ended at its
/// start block, as most do: first their sections, then the blocks. Only reads.
fn prefetch_starts(
    level: &Level,
    random: &LegacyRandom,
    chunk: &ProtoChunk,
    pos: ChunkPos,
    attempts: usize,
) {
    let mut random = random.clone();
    let min_y = level.min_y();
    let mut starts = [(0u32, 0i32, 0u32); 7];
    let mut n = 0;
    for _ in 0..attempts.min(starts.len()) {
        let x = random.next_int_bounded(16);
        let z = random.next_int_bounded(16);
        let top = surface_y_of(
            level,
            Some(chunk),
            HeightmapKind::WorldSurface,
            pos.x * 16 + x,
            pos.z * 16 + z,
        );
        let y = random.next_int_between_inclusive(min_y, top);
        let Ok(index) = usize::try_from((y >> 4) - chunk.chunk.min_section()) else {
            continue;
        };
        if y < min_y + 1 || chunk.chunk.section_all_conductors(index) {
            continue;
        }
        chunk.chunk.prefetch_section(index);
        {
            starts[n] = (x as u32, y, z as u32);
        }
        n += 1;
    }
    for &(x, y, z) in &starts[..n] {
        chunk.chunk.prefetch_block(x, y, z);
    }
}

/// `NaturalSpawner.createState`: the non-persistent mobs per category, globally and per
/// player, and the charges of the mobs with a spawn cost.
fn create_state(
    level: &mut Level,
    table: &SpawnTable,
    spawner: &mut Spawner,
    input: &SpawnInput<'_>,
    phases: &Phases<'_>,
) -> SpawnState {
    let mut state = SpawnState {
        // `getNaturalSpawnChunkCount` ([`NearbyPlayers::spawn_chunk_count`]).
        spawnable_chunks: spawner.nearby.spawn_chunk_count(level),
        counts: [0; 7],
        local: LocalCaps::default(),
    };
    spawner.potential.charges.clear();
    spawner.mob_chunks.clear();
    // `createState`: the non-persistent mobs per category, globally and per player, and the
    // charges of the mobs with a spawn cost. The checks only read and run as a parallel
    // phase; the counts and charges are added in the mobs' order.
    let level: &Level = level;
    let mobs: Vec<(hybrid_world::entity::EntityId, &MobData)> =
        level.entities.all_mobs().collect();
    let counted = phases.map(&mobs, PHASE_PART, |part, out| {
        for &(id, m) in part {
            if !counts_for_caps(level, id, m) {
                continue;
            }
            let Some(e) = level.entities.store.get(id) else {
                continue;
            };
            let Some(c) = Category::of(e.kind()) else {
                continue;
            };
            let pos = e.pos();
            let block = BlockPos::containing(pos.x, pos.y, pos.z);
            if !level.chunks.is_loaded_full(block.chunk()) {
                continue;
            }
            let charge = spawn_cost(level, table, e.kind(), block).map(|(charge, _)| charge);
            out.push((c, block, charge));
        }
    });
    for (c, block, charge) in counted {
        if let Some(charge) = charge {
            spawner.potential.add(block, charge);
        }
        state.counts[c.index()] += 1;
        spawner.mob_chunks.entry(block.chunk()).or_insert([0; 7])[c.index()] += 1;
    }
    // The local counts: the sums do not depend on the order.
    state.local = LocalCaps::count(&spawner.nearby, &spawner.mob_chunks, input.limits.caps);
    state
}

/// The categories that spawn this tick (`getFilteredSpawningCategories`).
fn spawn_categories(state: &SpawnState, input: &SpawnInput<'_>) -> Vec<Category> {
    Category::ALL
        .into_iter()
        .filter(|c| {
            (input.spawn_enemies || c.is_friendly())
                && input.due[c.index()]
                && state.can_spawn_global(*c, &input.limits)
        })
        .collect()
}

/// The most chunks within [`RADIUS`] of one player.
const NEARBY_CHUNKS: usize = ((2 * RADIUS + 1) * (2 * RADIUS + 1)) as usize;

/// [`tick`] with parallel chunk ticks ([`crate::level::tiles`]): the spawning chunks are grouped by
/// tile; every tile shuffles its chunks and runs its spawn attempts in parallel on the level
/// as it is at the start of the round, with its own random; then the tiles' chunks tick
/// (inhabited time, thunder) and their mobs are added, tile by tile. Falls back to [`tick`]'s
/// order when the round does not apply (see [`TileRun`]).
pub fn tick_tiled(
    level: &mut Level,
    table: &SpawnTable,
    spawner: &mut Spawner,
    input: &SpawnInput<'_>,
    run: &TileRun<'_>,
    phases: &Phases<'_>,
) {
    if input.players.is_empty() {
        return;
    }
    spawner.nearby.update(input.players);
    player_spawn_ranges(level, &mut spawner.nearby, input);
    update_reach(spawner, table, input);
    // Too few players for the chunks a tiled round needs: the world round, without
    // collecting the chunks around them first.
    if input.players.len().saturating_mul(NEARBY_CHUNKS) < run.min_chunks {
        spawner.tiles.clear();
        tick_world(level, table, spawner, input, phases);
        return;
    }
    let mut chunks = std::mem::take(&mut spawner.chunks);
    chunks.clear();
    chunks.extend(spawner.nearby.chunks());
    let chunks = chunks;
    if !run.applies(&chunks) {
        spawner.chunks = chunks;
        spawner.tiles.clear();
        tick_world(level, table, spawner, input, phases);
        return;
    }
    // Without categories only the chunks tick (their thunder).
    let (state, categories) = if input.thunder.spawn_mobs && input.due.contains(&true) {
        let state = create_state(level, table, spawner, input, phases);
        let categories = spawn_categories(&state, input);
        (state, categories)
    } else {
        (SpawnState::default(), Vec::new())
    };
    let caps = (!categories.is_empty()).then_some(&state.local);
    let groups = split_headroom(
        level,
        &spawner.nearby,
        &run.group(&chunks),
        run.size,
        caps,
        phases,
    );
    let mut jobs = Vec::with_capacity(groups.len());
    for (tile, chunks, left) in groups {
        let own = spawner.tiles.remove(&tile).unwrap_or_default();
        jobs.push((tile, (chunks, own, left)));
    }
    // Tiles that are no longer busy drop their caches.
    spawner.tiles.clear();
    let shared: &Level = level;
    let nearby = &spawner.nearby;
    let reach = &spawner.reach;
    let world_potential = &spawner.potential;
    let (seed, time) = (shared.seed(), shared.game_time());
    let caps = &state.local;
    let categories = &categories;
    let timed = shared.timings.is_some();
    let replies = run.map(
        Phase::Spawning,
        jobs,
        |tile, (mut spawning, mut own, left)| {
            let mut random = LegacyRandom::new(tile_seed(seed, time, tile, Phase::Spawning));
            // `collectSpawningChunks` of the tile, shuffled with its random.
            sort_chunks(&mut spawning);
            shuffle(&mut spawning, &mut random);
            own.close.clear();
            own.reach.prepare(reach, &spawning);
            let mut round = TileRound {
                level: shared,
                random,
                seeds: LegacyRandom::new(tile_seed(seed, time, tile, Phase::SpawnSeeds)),
                structures: &mut own.structures,
                close: &mut own.close,
                world_potential,
                potential: Potential::default(),
                caps,
                left,
                out: Vec::new(),
            };
            let mut spent = CategoryTimes::new(timed);
            let attempts = TileAttempts {
                table,
                nearby,
                reach,
                input,
                categories,
            };
            attempts.run(&mut round, &own.reach, &spawning, &mut spent);
            let mobs = round.out;
            (own, spawning, mobs, spent)
        },
    );
    for reply in replies {
        // The tile's changes: its spawning chunks and its new mobs. Its caches stay with it.
        let (own, spawning, mobs, spent) = reply.changes;
        spent.add_to(level);
        spawner.tiles.insert(reply.tile, own);
        for chunk in spawning {
            // `tickSpawningChunk`.
            level.chunks.increment_inhabited_time(chunk);
            if level.chunks.in_entity_ticking_range(chunk) {
                Game::tick_thunder(level, chunk, input.thunder);
            }
        }
        let mut added = Vec::with_capacity(mobs.len());
        for mut new in mobs {
            // A mount another mob of this tick took already is not taken twice.
            new.extra.retain(|e| match e.relation {
                Relation::Existing(vehicle) => {
                    level.entities.store.contains(vehicle)
                        && level.entities.passengers_of(vehicle).is_empty()
                }
                _ => true,
            });
            let id = add_mob_looking(
                level,
                new.mob,
                new.pos,
                (new.y_rot, new.look),
                new.extra,
                SpawnReason::Natural,
            );
            if let Some(Placed::Index(i)) = new.follows
                && let Some(&leader) = added.get(i)
            {
                super::super::fam::wildlife::fish::follow_from_spawn(
                    &mut level.entities,
                    id,
                    leader,
                );
            }
            added.push(id);
        }
    }
    spawner.chunks = chunks;
}

/// What the spawn attempts of every tile in [`tick_tiled`] share.
struct TileAttempts<'a> {
    table: &'a SpawnTable,
    nearby: &'a NearbyPlayers,
    reach: &'a super::reach::ReachIndex,
    input: &'a SpawnInput<'a>,
    categories: &'a [Category],
}

impl TileAttempts<'_> {
    /// One attempt per category in each of the tile's shuffled `spawning` chunks.
    fn run(
        &self,
        round: &mut TileRound<'_>,
        memo: &super::reach::ReachMemo,
        spawning: &[ChunkPos],
        spent: &mut CategoryTimes,
    ) {
        if self.categories.is_empty() {
            return;
        }
        let shared = round.level;
        let no_flags = SpawnFlags::default();
        for (i, &chunk) in spawning.iter().enumerate() {
            // The chunks ahead start loading into the cache while this one spawns.
            for (ahead, stage) in [(3, 0), (2, 3)] {
                if let Some(&next) = spawning.get(i + ahead) {
                    shared.chunks.prefetch(next, stage);
                }
            }
            if !can_spawn_entities_in_chunk(shared, chunk) {
                continue;
            }
            let mut here = shared.chunks.chunk(chunk).cloned();
            let unreachable = if self.reach.on {
                let despawn = |c| self.input.limits.despawn_distance(c);
                memo.unreachable(self.reach, despawn, chunk, here.as_deref(), shared.min_y())
            } else {
                0
            };
            let attempts = self
                .categories
                .iter()
                .filter(|c| unreachable & 1 << c.index() == 0)
                .count();
            if let Some(c) = &here
                && attempts > 0
            {
                prefetch_starts(shared, &round.random, c, chunk, attempts);
            }
            for &c in self.categories {
                if unreachable & 1 << c.index() == 0 && round.can_spawn_local(c, self.nearby, chunk)
                {
                    let mark = spent.start();
                    spawn_category_for_chunk(
                        round,
                        self.table,
                        self.nearby,
                        &no_flags,
                        self.input,
                        c,
                        chunk,
                        &mut here,
                    );
                    spent.record(c, mark);
                }
            }
        }
    }
}

/// A player of [`split_headroom`] whose chunk square reaches a tile.
#[derive(Clone, Copy)]
struct Reach {
    slot: u32,
    pos: Vec3,
    chunk: ChunkPos,
    range: f64,
}

/// Per tile the close players with their number of the tile's spawning chunks.
type TileCount = (TilePos, Vec<ChunkPos>, Vec<(u32, u32)>);

/// A tile with its spawning chunks and its share of the players' headroom per slot.
type TileShare = (TilePos, Vec<ChunkPos>, FxHashMap<u32, [i32; 7]>);

/// The pre-pass of [`tick_tiled`]: keeps the tiles' spawning chunks (block ticking, a player
/// close enough for spawning), checked as a parallel phase, and with `caps` gives every tile
/// its share of each close player's room below the local cap per category, in proportion to
/// that player's spawning chunks in the tile ([`share`]). Each tile only sees its own spawns:
/// without the split every tile would fill the whole room.
fn split_headroom(
    level: &Level,
    nearby: &NearbyPlayers,
    tiles: &[(TilePos, Vec<ChunkPos>)],
    size: i32,
    caps: Option<&LocalCaps>,
    phases: &Phases<'_>,
) -> Vec<TileShare> {
    let slots = if caps.is_some() {
        nearby.slot_count()
    } else {
        0
    };
    let size = size.max(1);
    // The players whose chunk square reaches each tile: the same as looking up the players
    // around every chunk, without a lookup per chunk.
    let r = nearby.radius();
    let mut reaching: FxHashMap<TilePos, Vec<Reach>> = FxHashMap::default();
    for (slot, pos, chunk) in nearby.players() {
        let lo = TilePos::of(ChunkPos::new(chunk.x - r, chunk.z - r), size);
        let hi = TilePos::of(ChunkPos::new(chunk.x + r, chunk.z + r), size);
        let reach = Reach {
            slot,
            pos,
            chunk,
            range: nearby.spawn_range(slot),
        };
        for x in lo.x..=hi.x {
            for z in lo.z..=hi.z {
                reaching.entry(TilePos { x, z }).or_default().push(reach);
            }
        }
    }
    let reaching = &reaching;
    let counted: Vec<TileCount> = phases.map(tiles, 1, |part, out| {
        let side = usize::try_from(size).unwrap_or(0);
        // Per chunk of the tile: 1 block ticking, 2 with a player close enough for spawning.
        let mut cells = vec![0u8; side * side];
        for (tile, chunks) in part {
            let (x0, z0) = (tile.x * size, tile.z * size);
            let cell = |x: i32, z: i32| {
                usize::try_from(z - z0).unwrap_or(0) * side + usize::try_from(x - x0).unwrap_or(0)
            };
            let mut ticking = Vec::with_capacity(chunks.len());
            level.chunks.block_ticking_of(chunks, &mut ticking);
            for c in &ticking {
                cells[cell(c.x, c.z)] = 1;
            }
            let mut counts = Vec::new();
            for p in reaching.get(tile).map_or(&[][..], Vec::as_slice) {
                let mut n = 0;
                for x in (p.chunk.x - r).max(x0)..=(p.chunk.x + r).min(x0 + size - 1) {
                    for z in (p.chunk.z - r).max(z0)..=(p.chunk.z + r).min(z0 + size - 1) {
                        let i = cell(x, z);
                        if cells[i] != 0
                            && chunk_center_distance_sqr(ChunkPos::new(x, z), p.pos) < p.range
                        {
                            cells[i] = 2;
                            n += 1;
                        }
                    }
                }
                if n > 0 && (p.slot as usize) < slots {
                    counts.push((p.slot, n));
                }
            }
            let mut kept = Vec::with_capacity(ticking.len());
            for c in ticking {
                let i = cell(c.x, c.z);
                if cells[i] == 2 {
                    kept.push(c);
                }
                cells[i] = 0;
            }
            out.push((*tile, kept, counts));
        }
    });
    let Some(caps) = caps else {
        return counted
            .into_iter()
            .map(|(tile, chunks, _)| (tile, chunks, FxHashMap::default()))
            .collect();
    };
    let mut total = vec![0u32; slots];
    for (_, _, counts) in &counted {
        for &(s, n) in counts {
            total[s as usize] += n;
        }
    }
    // The shares in tile order; `before` is a player's spawning chunks in earlier tiles.
    let time = level.game_time();
    let mut before = vec![0u32; slots];
    counted
        .into_iter()
        .map(|(tile, chunks, counts)| {
            let left = counts
                .into_iter()
                .map(|(s, n)| {
                    let (all, prior) = (total[s as usize], before[s as usize]);
                    before[s as usize] += n;
                    let count = &caps.counts[s as usize];
                    let left = std::array::from_fn(|c| {
                        let headroom = (caps.caps[c] - count[c]).max(0);
                        share(headroom, prior, n, all, time)
                    });
                    (s, left)
                })
                .collect();
            (tile, chunks, left)
        })
        .collect()
}

/// The mobs a share of the headroom is handed out in: `Mob.getMaxSpawnClusterSize` of most
/// mobs, the most one chunk's spawn attempt usually adds. A tile spawns while its share is
/// not used up, so its last pack overshoots it; whole lots keep the tiles that get a share
/// (and overshoot) few, like Vanilla's one last pack per player.
const LOT: i32 = 4;

/// The part of `headroom` for `n` of a player's `all` spawning chunks that follow `prior`
/// others. The headroom is handed out in [`LOT`]s, each part gets its proportional number of
/// lots rounded down or up, and the parts of all chunks add up to `headroom` exactly (the
/// last lot is short). Which parts round up turns with `time`, so a small headroom does not
/// always go to the same tile.
pub(super) fn share(headroom: i32, prior: u32, n: u32, all: u32, time: i64) -> i32 {
    if all == 0 || headroom <= 0 {
        return 0;
    }
    let h = i64::from(headroom);
    let (lots, all) = ((h + i64::from(LOT) - 1) / i64::from(LOT), i64::from(all));
    let offset = time.rem_euclid(all);
    let upto = |k: u32| ((lots * i64::from(k) + offset) / all * i64::from(LOT)).min(h);
    i32::try_from(upto(prior + n) - upto(prior)).unwrap_or(0)
}

/// `Util.shuffle`.
fn shuffle<T>(chunks: &mut [T], random: &mut LegacyRandom) {
    let n = chunks.len();
    for i in (1..n).rev() {
        let j = usize::try_from(random.next_int_bounded(i32::try_from(i + 1).unwrap_or(i32::MAX)))
            .unwrap_or(0);
        chunks.swap(i, j);
    }
}

/// `collectSpawningChunks`: ticking chunks with a player within 128 blocks, shuffled with the
/// level random (`Util.shuffle`). A ticking chunk is one of the holder (`getTickingChunk`, the
/// player tickets cover the view distance), not of the simulation distance: mobs also spawn
/// out to 128 blocks when the simulation distance is smaller. The checks of the chunks around the players run as a
/// parallel phase; their `canSpawnEntitiesInChunk` is kept for the tick ([`SpawnFlags`]), and
/// the categories out of every player's reach ([`reach`]) for each spawning chunk
/// (`Spawner::out_of_reach`, in the order of the chunks).
fn collect_spawning_chunks(
    level: &mut Level,
    spawner: &mut Spawner,
    phases: &Phases<'_>,
    limits: &SpawnLimits,
) {
    const TICKING: u16 = 1;
    const CAN_SPAWN: u16 = 2;
    const CLOSE: u16 = 4;
    spawner.chunks.clear();
    spawner.out_of_reach.clear();
    let mut candidates = std::mem::take(&mut spawner.candidates);
    candidates.clear();
    // The natural spawn counter of the server's player tickets gives Vanilla's order; a
    // level without them (tests) takes the chunks around the players, sorted.
    level.chunks.spawn_candidates(&mut candidates);
    let ordered = !candidates.is_empty();
    if !ordered {
        candidates.extend(spawner.nearby.chunks());
    }
    spawner.reach_memo.prepare(&spawner.reach, &candidates);
    let mut spawning = Vec::new();
    {
        let shared: &Level = level;
        let nearby = &spawner.nearby;
        let (reach, memo) = (&spawner.reach, &spawner.reach_memo);
        let flags = phases.map(&candidates, crate::level::tiles::PHASE_PART, |part, out| {
            out.extend(part.iter().map(|&c| {
                let ticking = shared.chunks.is_ticking_chunk(c);
                let can_spawn = can_spawn_entities_in_chunk(shared, c);
                let close = ticking && nearby.any_close_for_spawning(c);
                let out_of_reach = if close && can_spawn && reach.on {
                    let here = shared.chunks.chunk(c).map(|a| &**a);
                    memo.unreachable(
                        reach,
                        |k| limits.despawn_distance(k),
                        c,
                        here,
                        shared.min_y(),
                    )
                } else {
                    0
                };
                (if ticking { TICKING } else { 0 })
                    | (if can_spawn { CAN_SPAWN } else { 0 })
                    | (if close { CLOSE } else { 0 })
                    | u16::from(out_of_reach) << 8
            }));
        });
        spawner.flags.reset(&candidates);
        for (&c, f) in candidates.iter().zip(flags) {
            spawner.flags.set(c, f & CAN_SPAWN != 0);
            if f & CLOSE != 0 {
                spawning.push((c, (f >> 8) as u8));
            }
        }
    }
    spawner.candidates = candidates;
    if !ordered {
        spawning.sort_unstable_by_key(|(c, _)| (c.x, c.z));
    }
    shuffle(&mut spawning, level.random());
    let (chunks, out_of_reach) = (&mut spawner.chunks, &mut spawner.out_of_reach);
    for (c, mask) in spawning {
        chunks.push(c);
        out_of_reach.push(mask);
    }
}

/// `ServerLevel.canSpawnEntitiesInChunk`: the chunk's entities tick (`canPositionTick`, its
/// level is entity ticking) and it is inside the world border.
pub(super) fn can_spawn_entities_in_chunk(level: &Level, chunk: ChunkPos) -> bool {
    level.chunks.visibility(chunk) == hybrid_world::chunks::Visibility::Ticking
        && level.border.is_chunk_within_bounds(chunk)
}

/// The nether fortress enemies (`NetherFortressStructure.FORTRESS_ENEMIES`).
pub(super) fn fortress_enemies() -> &'static [SpawnEntry] {
    use hybrid_data::entity::ids as e;
    static LIST: std::sync::OnceLock<[SpawnEntry; 5]> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let entry = |type_id, weight, min, max| SpawnEntry {
            type_id,
            weight,
            min,
            max,
            constant: min == max,
        };
        [
            entry(e::BLAZE, 10, 2, 3),
            entry(e::ZOMBIFIED_PIGLIN, 5, 4, 4),
            entry(e::WITHER_SKELETON, 8, 5, 5),
            entry(e::SKELETON, 2, 5, 5),
            entry(e::MAGMA_CUBE, 3, 4, 4),
        ]
    })
}

/// `NaturalSpawner.mobsAt`: the fortress enemies on nether bricks in a fortress, a
/// structure's spawn override, else the biome's list.
pub(super) fn mobs_at<'t>(
    level: &Level,
    table: &'t SpawnTable,
    index: &mut super::super::structures::StructureIndex,
    category: Category,
    pos: BlockPos,
    near: Option<&ProtoChunk>,
) -> &'t [SpawnEntry] {
    let mut fortress = false;
    let mut overridden: Option<&'t [SpawnEntry]> = None;
    // Only structures that can change the list are looked up: the fortress (for monsters on
    // nether bricks) and those with an override for this category. The block below is only
    // read inside a fortress.
    let monster = category == Category::Monster;
    let in_biome = || {
        table
            .biome(level.biome_near(pos, near))
            .map_or(&[][..], |b| &b.by_category[category.index()])
    };
    // Where every override of the category only empties the list (axolotls, bats, ...), the
    // structures can only change a biome list with mobs: an empty one answers at once.
    let mut biome = None;
    if !monster && !table.override_spawns(category) {
        let list = in_biome();
        if list.is_empty() {
            return list;
        }
        biome = Some(list);
    }
    let below_bricks =
        || level.block(BlockPos::new(pos.x, pos.y - 1, pos.z)).block() == ids::NETHER_BRICKS;
    let overrides = |name: &str| {
        table
            .structures
            .get(name)
            .is_some_and(|o| o[category.index()].is_some())
    };
    let wanted =
        |name: &str| (monster && name == names::worldgen::structure::FORTRESS) || overrides(name);
    if monster || table.any_override(category) {
        index.structures_at_of(level, pos, near, wanted, |name, in_piece, in_box| {
            if monster && in_box && name == names::worldgen::structure::FORTRESS && below_bricks() {
                fortress = true;
            }
            if overridden.is_none()
                && let Some(o) = table
                    .structures
                    .get(name)
                    .and_then(|o| o[category.index()].as_ref())
                && (if o.piece { in_piece } else { in_box })
            {
                overridden = Some(&o.spawns);
            }
        });
    }
    if fortress {
        return fortress_enemies();
    }
    if let Some(list) = overridden {
        return list;
    }
    biome.unwrap_or_else(in_biome)
}

/// `Mob.getMaxSpawnClusterSize`.
pub fn max_spawn_cluster_size(kind: Kind) -> i32 {
    match kind {
        Kind::Wolf => 8,
        Kind::Horse
        | Kind::Donkey
        | Kind::Mule
        | Kind::SkeletonHorse
        | Kind::ZombieHorse
        | Kind::Llama
        | Kind::TraderLlama
        | Kind::Camel
        | Kind::CamelHusk => 6,
        Kind::Ghast | Kind::HappyGhast | Kind::Pillager => 1,
        Kind::Cod | Kind::Pufferfish | Kind::TropicalFish => 8,
        Kind::Salmon => 5,
        _ => 4,
    }
}

/// `spawnCategoryForChunk` and `spawnCategoryForPosition`. `here` keeps the chunk for the
/// next category of the same chunk (Vanilla reads its height and start block from the chunk
/// itself); it is dropped before a mob is added, so it never outlives a change of the level.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
fn spawn_category_for_chunk<R: Round>(
    round: &mut R,
    table: &SpawnTable,
    nearby: &NearbyPlayers,
    flags: &SpawnFlags,
    input: &SpawnInput<'_>,
    category: Category,
    chunk: ChunkPos,
    here: &mut Option<Arc<ProtoChunk>>,
) {
    if here.is_none() {
        *here = round.level().chunks.chunk(chunk).cloned();
    }
    let x0 = chunk.x * 16 + round.random().next_int_bounded(16);
    let z0 = chunk.z * 16 + round.random().next_int_bounded(16);
    // `chunk.getHeight(WORLD_SURFACE) + 1`: the first free y above the column.
    let top = surface_y_of(
        round.level(),
        here.as_deref(),
        HeightmapKind::WorldSurface,
        x0,
        z0,
    );
    let min_y = round.level().min_y();
    let y = round.random().next_int_between_inclusive(min_y, top);
    if y < min_y + 1 {
        return;
    }
    let start = BlockPos::new(x0, y, z0);
    if is_conductor(round.level(), here.as_deref(), start) {
        return;
    }
    // `canSpawnEntitiesInChunk` of the chunks the positions fall into, and the spawn list of
    // the first position (`getRandomSpawnMobAt` and `canSpawnMobAt` ask for the same one).
    let mut ticking = TickingMemo::default();
    let mut around = AroundMemo::default();
    let mut listed: Option<(BlockPos, &[SpawnEntry])> = None;
    let mut cluster = 0;
    for _ in 0..3 {
        let (mut x, mut z) = (x0, z0);
        let mut current: Option<SpawnEntry> = None;
        let mut max = (round.random().next_float() * 4.0).ceil() as i32;
        let mut group_index = 0u32;
        let mut group = GroupData::None;
        let mut members: Vec<Placed> = Vec::new();
        let mut group_size = 0;
        let mut ll = 0;
        while ll < max {
            ll += 1;
            x += round.random().next_int_bounded(6) - round.random().next_int_bounded(6);
            z += round.random().next_int_bounded(6) - round.random().next_int_bounded(6);
            let pos = BlockPos::new(x, y, z);
            let (xx, zz) = (f64::from(x) + 0.5, f64::from(z) + 0.5);
            let at = Vec3::new(xx, f64::from(y), zz);
            // `getNearestPlayer`: only compared with 24 (`isRightDistanceToPlayerAndSpawnPoint`
            // rejects closer positions) and the despawn distances up to 128.
            let nearest = nearby.nearest_distance_sqr_around(at, 576.0, around.get(nearby, pos));
            if !right_distance(
                round.level(),
                input,
                chunk,
                pos,
                nearest,
                flags,
                &mut ticking,
            ) {
                continue;
            }
            if current.is_none() {
                let Some(entry) =
                    random_spawn_mob_at(round, table, category, pos, here.as_deref(), &mut listed)
                else {
                    break;
                };
                max = entry.sample_count(round.random());
                current = Some(entry);
            }
            let Some(entry) = current else {
                break;
            };
            let known = listed.filter(|l| l.0 == pos).map(|l| l.1);
            let valid = round.with_level_structures_random(|level, structures, random| {
                valid_position_for_type(
                    level, table, structures, input, category, entry, pos, nearest, known, random,
                )
            });
            if !valid {
                continue;
            }
            // `SpawnState.canSpawn`: the spawn cost's energy budget.
            let cost = spawn_cost(round.level(), table, entry.type_id, pos);
            if let Some((charge, budget)) = cost
                && round.energy_change(pos, charge) > budget
            {
                continue;
            }
            // Paper's `PreCreatureSpawnEvent`.
            let pos_v = Vec3::new(xx, f64::from(y), zz);
            match crate::gameplay_events::pre_spawn_in(round.level(), entry.type_id, pos_v, None) {
                crate::gameplay_events::PreSpawn::Spawn => {}
                crate::gameplay_events::PreSpawn::Skip => continue,
                crate::gameplay_events::PreSpawn::Abort => return,
            }
            let Some(kind) = Kind::of(entry.type_id) else {
                // Types without behaviour yet do not spawn; the attempt ends like a failed
                // creation in Vanilla.
                return;
            };
            let seed = round.entity_seed();
            let mut mob = MobData::new(kind, seed);
            let y_rot = round.random().next_float() * 360.0;
            if !valid_position_for_mob(round.level(), input, &mob, pos_v, nearest) {
                // The rejected mob was created all the same: its entity id is taken.
                let _ = round.level().network_ids().next();
                continue;
            }
            let follows = super::super::fam::wildlife::fish::school_leader(kind, group)
                .and_then(|l| members.get(usize::try_from(l).ok()?).copied());
            let extra =
                finalize_natural(round, table, input, &mut mob, pos, group_index, &mut group);
            let (y_rot, look) = spawn_rotation(kind, &mob, seed, y_rot);
            group_index += 1;
            cluster += 1;
            group_size += 1;
            let group_reached = super::super::fam::is_max_group_size_reached(&mob, group_size);
            *here = None;
            // `afterSpawn`: the charge, the counts.
            let placed = round.spawned(
                nearby,
                chunk,
                category,
                NewMob {
                    mob,
                    pos: pos_v,
                    y_rot,
                    look,
                    extra,
                    block: pos,
                    charge: cost.map_or(0.0, |c| c.0),
                    follows,
                },
            );
            members.push(placed);
            if cluster >= max_spawn_cluster_size(kind) {
                return;
            }
            if group_reached {
                break;
            }
        }
    }
}

/// `isRedstoneConductor` of the start position of a spawn attempt (part of
/// [`spawn_category_for_chunk`]), from the kept chunk when it holds the position.
#[inline]
fn is_conductor(level: &Level, here: Option<&ProtoChunk>, start: BlockPos) -> bool {
    let (x0, y, z0) = (start.x, start.y, start.z);
    let in_chunk = here.and_then(|c| {
        let index = usize::try_from((y >> 4) - c.chunk.min_section()).ok()?;
        (index < c.chunk.sections().len()).then_some((c, index))
    });
    match in_chunk {
        // A section of conductors only answers without visiting it.
        Some((c, index)) if c.chunk.section_all_conductors(index) => true,
        Some((c, index)) => BlockState(c.chunk.sections()[index].block(
            (x0 & 15) as u32,
            (y & 15) as u32,
            (z0 & 15) as u32,
        ))
        .has(flags::REDSTONE_CONDUCTOR),
        None => level.block(start).has(flags::REDSTONE_CONDUCTOR),
    }
}

/// `getRandomSpawnMobAt` for the first position of a group (part of
/// [`spawn_category_for_chunk`]): `listed` keeps the spawn list of `pos`; `None` ends the
/// group.
#[inline]
fn random_spawn_mob_at<'t, R: Round>(
    round: &mut R,
    table: &'t SpawnTable,
    category: Category,
    pos: BlockPos,
    here: Option<&ProtoChunk>,
    listed: &mut Option<(BlockPos, &'t [SpawnEntry])>,
) -> Option<SpawnEntry> {
    // `getRandomSpawnMobAt`: most water ambient spawns fail in some biomes.
    if category == Category::WaterAmbient
        && table
            .biome(round.level().biome(pos))
            .is_some_and(|b| b.is(hybrid_data::tags::biome::REDUCE_WATER_AMBIENT_SPAWNS))
        && round.random().next_float() < 0.98
    {
        return None;
    }
    let list = {
        let (level, structures) = round.level_structures();
        mobs_at(level, table, structures, category, pos, here)
    };
    *listed = Some((pos, list));
    pick(list, round.random())
}

/// `finalizeSpawn` of a naturally spawned mob in its group (part of
/// [`spawn_category_for_chunk`]).
#[inline]
fn finalize_natural<R: Round>(
    round: &mut R,
    table: &SpawnTable,
    input: &SpawnInput<'_>,
    mob: &mut MobData,
    pos: BlockPos,
    group_index: u32,
    group: &mut GroupData,
) -> Vec<ExtraMob> {
    round.with_level_random(|level, random| {
        finalize_in_group(
            level,
            Some(table),
            &input.env,
            mob,
            pos,
            input.difficulty,
            group_index,
            group,
            SpawnReason::Natural,
            random,
        )
    })
}

/// The yaw and the head look of a naturally spawned mob (part of
/// [`spawn_category_for_chunk`]).
#[inline]
fn spawn_rotation(kind: Kind, mob: &MobData, seed: i64, y_rot: f32) -> (f32, (f32, f32)) {
    // `AbstractCubeMob.onSyncedDataUpdated(ID_SIZE)`: a cube whose spawn size changed
    // turns (and its body) to its head yaw, the constructor's.
    let resized = matches!(kind, Kind::Slime | Kind::MagmaCube | Kind::SulfurCube)
        && super::super::fam::undead::cubes::size(mob) != 1;
    let y_rot = if resized {
        super::super::constructor_y_rot(seed)
    } else {
        y_rot
    };
    let look = if resized {
        (y_rot, y_rot)
    } else {
        natural_look(seed)
    };
    (y_rot, look)
}
