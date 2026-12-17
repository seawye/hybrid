//! Figures for Hybrid's own commands (#250), read only when a command asks: the process
//! (memory and CPU, `hybrid_platform::limits::process`) and what each world holds (chunks, entities, block entities
//! and their memory). The ticks keep nothing for them beyond the tick history of
//! [`TickTimes`](crate::tick_rate::TickTimes) and the profiler's flag.
#![allow(
    clippy::cast_precision_loss,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

use hybrid_base::jcast;
use hybrid_platform::time::{Duration, Instant};
use std::sync::{Arc, Mutex};

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_data::entity::EntityTypeId;

use crate::profiler::Profiler;
use crate::profiler::lag::LagReport;
use crate::world::ServerWorld;

/// Server-wide state of the diagnostics (in [`Global`](crate::global::Global)).
#[derive(Debug)]
pub(crate) struct Diagnostics {
    /// `/hybrid profile` and `/hybrid lag`.
    pub(crate) profiler: Profiler,
    /// The report of the last `/hybrid lag`, for its pages.
    pub(crate) lag: Mutex<Option<Arc<LagReport>>>,
    /// When the server started.
    pub(crate) started: Instant,
    /// The CPU time of the process at the last `/hybrid status`.
    cpu: Mutex<Option<(Instant, f64)>>,
}

impl Diagnostics {
    pub(crate) fn new() -> Self {
        Diagnostics {
            profiler: Profiler::default(),
            lag: Mutex::new(None),
            started: hybrid_platform::time::now(),
            cpu: Mutex::new(None),
        }
    }

    /// The CPU use of the process in percent of one core since the last call (at most the
    /// last minute is not tracked: the first call covers the time since the start), and the
    /// time it covers.
    pub(crate) fn cpu_percent(&self, cpu_seconds: f64) -> (f64, Duration) {
        let now = hybrid_platform::time::now();
        let mut last = self
            .cpu
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (since, before) = last.unwrap_or((self.started, 0.0));
        *last = Some((now, cpu_seconds));
        let wall = now.saturating_duration_since(since);
        let percent = if wall.as_secs_f64() > 0.0 {
            (cpu_seconds - before).max(0.0) * 100.0 / wall.as_secs_f64()
        } else {
            0.0
        };
        (percent, wall)
    }
}

/// What a command wants to know of each world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Detail {
    /// Counts only.
    Counts,
    /// Counts and memory.
    Memory,
    /// Counts and the chunks with the most entities and block entities.
    Chunks,
    /// Counts, entities by type and the chunks with the most entities (of one type).
    Entities(Option<EntityTypeId>),
}

/// The memory a world's data takes, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct WorldMemory {
    pub(crate) chunks: usize,
    pub(crate) entities: usize,
    pub(crate) block_entities: usize,
    /// The chunk packets cached for sending.
    pub(crate) packets: usize,
    /// What the chunks carry for storage besides blocks, light and heightmaps.
    pub(crate) chunk_stored: usize,
    /// What chunks being generated keep between their steps (the generator's state, noise
    /// biomes).
    pub(crate) generation_state: usize,
    /// The chunk copies the generation jobs running now work on, and how many jobs run.
    pub(crate) generation: usize,
    pub(crate) generation_jobs: usize,
    /// The world generator's tables are in memory.
    pub(crate) generator: bool,
}

/// One chunk of a top list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChunkCount {
    pub(crate) pos: ChunkPos,
    pub(crate) entities: usize,
    pub(crate) block_entities: usize,
    /// The most frequent entity types in the chunk.
    pub(crate) types: Vec<(EntityTypeId, usize)>,
}

/// What a world reports of itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WorldSnapshot {
    pub(crate) dimension: String,
    pub(crate) chunks: usize,
    pub(crate) full_chunks: usize,
    pub(crate) entities: usize,
    pub(crate) block_entities: usize,
    pub(crate) ticking_block_entities: usize,
    pub(crate) players: usize,
    pub(crate) memory: Option<WorldMemory>,
    pub(crate) top_chunks: Vec<ChunkCount>,
    /// Entities by type, most first.
    pub(crate) types: Vec<(EntityTypeId, usize)>,
    /// Chunk work done for nothing since the world started.
    pub(crate) waste: hybrid_world::chunks::ChunkWaste,
}

/// Entries of the top lists.
pub(crate) const TOP: usize = 10;

/// The figures of a world (on its thread, between its ticks).
pub(crate) fn snapshot(world: &ServerWorld, detail: Detail) -> WorldSnapshot {
    let level = world.level();
    let entities = &level.entities;
    let store = &entities.store;
    let mut snapshot = WorldSnapshot {
        dimension: world.dimension().to_owned(),
        chunks: level.chunks.loaded(),
        full_chunks: level.chunks.full(),
        entities: store.len(),
        block_entities: level.block_entities.len(),
        ticking_block_entities: level.block_entities.ticking(),
        players: entities.player_count(),
        waste: level.chunks.waste(),
        ..WorldSnapshot::default()
    };
    let kinds = store.columns().kind.iter().zip(&store.columns().pos);
    match detail {
        Detail::Counts => {}
        Detail::Memory => {
            let (generation_jobs, generation) = level.chunks.generator_jobs();
            let (chunk_stored, generation_state) = level.chunks.carried_memory_bytes();
            snapshot.memory = Some(WorldMemory {
                chunks: level.chunks.memory_bytes(),
                entities: entity_bytes(entities),
                block_entities: level.block_entities.memory_bytes(),
                packets: world.chunk_packet_bytes(),
                chunk_stored,
                generation_state,
                generation,
                generation_jobs,
                generator: level.chunks.generator_in_memory(),
            });
        }
        Detail::Chunks | Detail::Entities(_) => {
            let only = match detail {
                Detail::Entities(only) => only,
                _ => None,
            };
            let mut types: FxHashMap<EntityTypeId, usize> = FxHashMap::default();
            let mut chunks: FxHashMap<ChunkPos, (usize, usize)> = FxHashMap::default();
            for (kind, pos) in kinds.clone() {
                *types.entry(*kind).or_default() += 1;
                if only.is_none_or(|o| o == *kind) {
                    let chunk = ChunkPos::new(
                        jcast::d2i(pos.x.floor()) >> 4,
                        jcast::d2i(pos.z.floor()) >> 4,
                    );
                    chunks.entry(chunk).or_default().0 += 1;
                }
            }
            if detail == Detail::Chunks {
                for (chunk, count) in level.block_entities.per_chunk() {
                    chunks.entry(chunk).or_default().1 += count;
                }
            }
            snapshot.types = top(types.into_iter().collect(), usize::MAX);
            let mut list: Vec<(ChunkPos, (usize, usize))> = chunks.into_iter().collect();
            list.sort_by(|a, b| {
                (b.1.0 + b.1.1)
                    .cmp(&(a.1.0 + a.1.1))
                    .then(a.0.x.cmp(&b.0.x))
                    .then(a.0.z.cmp(&b.0.z))
            });
            list.truncate(TOP);
            snapshot.top_chunks = list
                .into_iter()
                .map(|(pos, (entities, block_entities))| {
                    let mut in_chunk: FxHashMap<EntityTypeId, usize> = FxHashMap::default();
                    for (kind, p) in kinds.clone() {
                        if jcast::d2i(p.x.floor()) >> 4 == pos.x
                            && jcast::d2i(p.z.floor()) >> 4 == pos.z
                        {
                            *in_chunk.entry(*kind).or_default() += 1;
                        }
                    }
                    ChunkCount {
                        pos,
                        entities,
                        block_entities,
                        types: top(in_chunk.into_iter().collect(), 3),
                    }
                })
                .collect();
        }
    }
    snapshot
}

/// Sorted by count (most first, then by id), at most `n`.
fn top(mut list: Vec<(EntityTypeId, usize)>, n: usize) -> Vec<(EntityTypeId, usize)> {
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list.truncate(n);
    list
}

/// The bytes of the entities' columns and kind data (heap data behind them not counted).
fn entity_bytes(entities: &hybrid_game::entities::Entities) -> usize {
    fn vec<T>(v: &[T]) -> usize {
        std::mem::size_of_val(v)
    }
    fn dense<T>(d: &hybrid_world::entity::Dense<T>) -> usize {
        d.len() * size_of::<T>()
    }
    let c = entities.store.columns();
    let columns = vec(&c.id)
        + vec(&c.network_id)
        + vec(&c.uuid)
        + vec(&c.kind)
        + vec(&c.kind_row)
        + vec(&c.pos)
        + vec(&c.old_pos)
        + vec(&c.velocity)
        + vec(&c.rot)
        + vec(&c.dims)
        + vec(&c.aabb)
        + vec(&c.flags)
        + vec(&c.pose)
        + vec(&c.section)
        + vec(&c.tick_seq);
    let p = entities.kinds();
    let kinds = p.players.len() * size_of::<hybrid_game::player::PlayerData>()
        + dense(&p.items)
        + dense(&p.falling_blocks)
        + dense(&p.mobs)
        + dense(&p.arrows)
        + dense(&p.primed_tnts)
        + dense(&p.clouds)
        + dense(&p.experience_orbs)
        + dense(&p.specials);
    columns + kinds
}

/// Bytes as `12.3 MiB`.
pub(crate) fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{value:.1} {}", UNITS.get(unit).copied().unwrap_or("B"))
    }
}

/// A duration as `2d 3h 4m 5s` (leading zero units left out).
pub(crate) fn uptime(d: Duration) -> String {
    let s = d.as_secs();
    let (days, hours, minutes, seconds) = (s / 86_400, s / 3600 % 24, s / 60 % 60, s % 60);
    if days > 0 {
        format!("{days}d {hours}h {minutes}m {seconds}s")
    } else if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_and_uptime() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1536), "1.5 KiB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024), "3.0 GiB");
        assert_eq!(uptime(Duration::from_secs(59)), "59s");
        assert_eq!(uptime(Duration::from_secs(3 * 3600 + 61)), "3h 1m 1s");
        assert_eq!(uptime(Duration::from_secs(90_061)), "1d 1h 1m 1s");
    }

    #[test]
    fn cpu_percent_covers_the_time_since_the_last_call() {
        let d = Diagnostics::new();
        let (_, first) = d.cpu_percent(0.0);
        let (percent, second) = d.cpu_percent(0.0);
        assert!(second <= first + Duration::from_secs(1));
        assert!(percent.abs() < f64::EPSILON);
    }

    #[test]
    fn top_sorts_by_count_then_id() {
        let a = EntityTypeId(1);
        let b = EntityTypeId(2);
        let c = EntityTypeId(3);
        assert_eq!(top(vec![(c, 1), (b, 5), (a, 5)], 2), vec![(a, 5), (b, 5)]);
    }
}
