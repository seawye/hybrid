//! The ring positions of concentric rings placements (strongholds): each is a biome search of
//! its own around a start the seed gives at once (`generateRingPositions`).
//!
//! The starts are cheap, the searches are not (above all where a plugin computes the climate).
//! So nobody waits for all of them: a chunk needs only the searches that can end in it, a
//! search for the nearest structure only those that can beat what it has, and the rest is
//! found in the background ([`StructureState::search_rings`]). Every search has its own random,
//! so the order they run in changes nothing.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, ChunkPos, jcast};

use super::placement::{ConcentricRings, java_round};
use super::state::StructureState;
use crate::biome::climate::SearchCache;

/// How much the nice value of background ring searches is raised: under full load they get
/// about a tenth of a core each next to a generation worker.
const BACKGROUND_NICE: i32 = 10;

/// The blocks a ring's biome search reaches from its start on each axis.
const REACH_BLOCKS: i32 = 112;

/// The chunks it can move the ring position on each axis: from the start's centre 28 quarts
/// either way, at most quart `4c - 26` or `4c + 30`.
const REACH_CHUNKS: u32 = 7;

/// The rows of quarts a search samples at once; between them it looks whether it should stop.
const ROWS: i32 = 4;

/// Ends the ring searches of a world that stops, shared by the generators built for it.
#[derive(Debug, Default)]
pub struct SearchControl {
    stopped: AtomicBool,
    gave_up: AtomicBool,
}

impl SearchControl {
    /// Ends the searches running now and refuses new ones.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    /// Whether [`Self::stop`] was called.
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// Whether a generation step went on without a ring position it needed (after [`Self::stop`]
    /// or the failure of a plugin's density function): its result is wrong and must be dropped.
    pub fn gave_up(&self) -> bool {
        self.gave_up.load(Ordering::Acquire)
    }
}

/// A ring position that is not found yet, asked for by a thread that must not wait for it
/// ([`Ring::position_now`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StillSearching;

/// The search for one ring position.
#[derive(Debug)]
pub(crate) struct RingSearch {
    /// The chunk it starts in, and its position when no preferred biome is near.
    start: ChunkPos,
    /// Its fork of the placement's random.
    random: LegacyRandom,
    found: OnceLock<ChunkPos>,
    /// Held by the generation worker that searches: it does not wait for a background search
    /// of lower priority, the other workers wait for it.
    foreground: Mutex<()>,
}

impl RingSearch {
    /// Whether it can end in chunk (`x`, `z`).
    fn reaches(&self, x: i32, z: i32) -> bool {
        self.start.x.abs_diff(x) <= REACH_CHUNKS && self.start.z.abs_diff(z) <= REACH_CHUNKS
    }

    pub(crate) fn found(&self) -> Option<ChunkPos> {
        self.found.get().copied()
    }

    /// Takes over a position found before.
    pub(crate) fn restore(&self, position: ChunkPos) {
        let _ = self.found.set(position);
    }
}

/// One ring position of a placement.
#[derive(Clone, Copy, Debug)]
pub struct Ring<'g> {
    state: StructureState<'g>,
    rings: &'g ConcentricRings,
    search: &'g RingSearch,
}

impl Ring<'_> {
    /// The least squared distance from `origin` to the point `height` blocks up in the middle
    /// of the chunk the ring position can turn out to be.
    pub fn least_dist_sqr(&self, origin: BlockPos, height: i32) -> f64 {
        let gap = |start: i32, origin: i32| {
            let center = f64::from(start) * 16.0 + 8.0;
            ((f64::from(origin) - center).abs() - f64::from(REACH_BLOCKS)).max(0.0)
        };
        let (x, z) = (
            gap(self.search.start.x, origin.x),
            gap(self.search.start.z, origin.z),
        );
        let y = f64::from(origin.y) - f64::from(height);
        x * x + y * y + z * z
    }

    /// The position for a thread that must not wait long (a world's tick): searched now, as
    /// Vanilla does, but not where plugin density functions compute the climate
    /// ([`TerrainGenerator::samples_plugins`](crate::TerrainGenerator::samples_plugins)): one
    /// search can take seconds there.
    pub fn position_now(&self) -> Result<ChunkPos, StillSearching> {
        if let Some(position) = self.search.found() {
            return Ok(position);
        }
        if self.state.generator().samples_plugins() {
            return Err(StillSearching);
        }
        self.state
            .search_ring(self.rings, self.search)
            .ok_or(StillSearching)
    }
}

impl<'g> StructureState<'g> {
    /// The searches of `rings`; none for placements of sets that cannot generate.
    pub(crate) fn ring_searches(self, rings: &'g ConcentricRings) -> &'g [RingSearch] {
        if !rings.placeable {
            return &[];
        }
        rings
            .searches
            .get_or_init(|| Arc::from(ring_starts(rings, self.generator().concentric_rings_seed())))
    }

    /// The ring positions of `rings`, in ring order.
    pub fn rings(self, rings: &'g ConcentricRings) -> impl Iterator<Item = Ring<'g>> {
        self.ring_searches(rings).iter().map(move |search| Ring {
            state: self,
            rings,
            search,
        })
    }

    /// `getRingPositionsFor(placement)`, all of them searched now: `None` for placements of sets
    /// that cannot generate.
    pub fn ring_positions_for(&self, rings: &'g ConcentricRings) -> Option<Vec<ChunkPos>> {
        if !rings.placeable {
            return None;
        }
        self.search_rings(rings, false);
        self.ring_searches(rings)
            .iter()
            .map(RingSearch::found)
            .collect()
    }

    /// Whether chunk (`x`, `z`) is a ring position. Waits only for the searches that can end in
    /// it.
    pub(crate) fn is_ring_chunk(self, rings: &'g ConcentricRings, x: i32, z: i32) -> bool {
        let position = ChunkPos::new(x, z);
        let near = || {
            self.ring_searches(rings)
                .iter()
                .filter(|search| search.reaches(x, z))
        };
        // Found ones first: a chunk known to be one needs no other search.
        near().any(|search| search.found() == Some(position))
            || near().any(|search| self.ring_position(rings, search) == Some(position))
    }

    /// The position of `search` for a generation step, searched now if it is not known.
    fn ring_position(self, rings: &ConcentricRings, search: &RingSearch) -> Option<ChunkPos> {
        if let Some(position) = search.found() {
            return Some(position);
        }
        let _searching = search
            .foreground
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let position = self.search_ring(rings, search);
        if position.is_none() {
            let control = self.generator().search_control();
            control.gave_up.store(true, Ordering::Release);
        }
        position
    }

    /// Searches every position of `rings` that is not known yet, on all cores (Vanilla runs
    /// each as a task of its own on the worker pool, #325). With `background`
    /// (`ensureStructuresGenerated` when a level loads) at a lower OS priority, so the searches
    /// take only the cores chunk generation leaves idle.
    pub fn search_rings(&self, rings: &'g ConcentricRings, background: bool) {
        let open: Vec<&RingSearch> = self
            .ring_searches(rings)
            .iter()
            .filter(|search| search.found().is_none())
            .collect();
        let threads = hybrid_platform::thread::cores()
            .map_or(1, std::num::NonZeroUsize::get)
            .min(open.len());
        let next = AtomicUsize::new(0);
        let work = || {
            while let Some(search) = open.get(next.fetch_add(1, Ordering::Relaxed)) {
                if self.search_ring(rings, search).is_none() {
                    return;
                }
            }
        };
        if threads <= 1 && !background {
            work();
            return;
        }
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    if background {
                        let nice = hybrid_platform::thread::nice() + BACKGROUND_NICE;
                        let class = hybrid_platform::thread::ThreadClass::Nice(nice);
                        if let Err(e) = hybrid_platform::thread::set_class(class) {
                            log::debug!("ring search priority unchanged: {e}");
                        }
                    }
                    work();
                });
            }
        });
    }

    /// The position of `search`, searched on this thread if it is not known; `None` once the
    /// world stops ([`SearchControl::stop`]) or a plugin's density function failed.
    fn search_ring(self, rings: &ConcentricRings, search: &RingSearch) -> Option<ChunkPos> {
        if let Some(position) = search.found() {
            return Some(position);
        }
        let position = self.find_ring_biome(rings, search)?;
        Some(*search.found.get_or_init(|| position))
    }

    /// `biomeSource.findBiomeHorizontal(sectionToBlockCoord(x, 8), 0, sectionToBlockCoord(z, 8),
    /// 112, preferredBiomes::contains, random, randomState)`, as a chunk position; the start
    /// without a preferred biome. `None` when it was stopped or a density function failed.
    fn find_ring_biome(self, rings: &ConcentricRings, search: &RingSearch) -> Option<ChunkPos> {
        let generator = self.generator();
        let mut random = search.random.clone();
        let (center_x, center_z) = (
            ((search.start.x << 4) + 8) >> 2,
            ((search.start.z << 4) + 8) >> 2,
        );
        let radius = REACH_BLOCKS >> 2;
        let noise_y = 0;
        let mut result = None;
        let mut found = 0;
        // `findClosest == false`: only the outermost radius, scanned row by row, all from
        // one caching resolver.
        let side = 2 * radius + 1;
        let min_x = center_x - radius;
        let mut cache = SearchCache::default();
        let mut min_z = center_z - radius;
        let mut rows = side;
        if generator.search_control().stopped() {
            return None;
        }
        while rows > 0 {
            if let Some(position) = search.found() {
                // Another thread was faster.
                return Some(position);
            }
            let count = rows.min(ROWS);
            let quarts =
                (min_z..min_z + count).flat_map(|z| (min_x..min_x + side).map(move |x| (x, z)));
            let biomes = match generator.custom_biomes() {
                Some(plugin) => {
                    let quarts: Vec<[i32; 3]> =
                        quarts.clone().map(|(x, z)| [x, noise_y, z]).collect();
                    let mut out = vec![Default::default(); quarts.len()];
                    plugin.biomes(&quarts, &mut out);
                    out
                }
                None => generator.biome_source().noise_biomes_rows(
                    generator.program(),
                    generator.climate(),
                    (min_x, noise_y, min_z),
                    (side, count),
                    &mut cache,
                ),
            };
            // Read after sampling: a plugin that failed left these biomes wrong.
            if generator.search_control().stopped()
                || generator.program().externals().iter().any(|e| e.failed())
            {
                return None;
            }
            for ((x, z), &biome) in quarts.zip(&biomes) {
                if rings.preferred_biomes.contains(biome) {
                    if result.is_none() || random.next_int_bounded(found + 1) == 0 {
                        result = Some(ChunkPos::new((x << 2) >> 4, (z << 2) >> 4));
                    }
                    found += 1;
                }
            }
            min_z += count;
            rows -= count;
        }
        Some(result.unwrap_or(search.start))
    }
}

/// `generateRingPositions(set, placement)` up to its searches, in ring order.
fn ring_starts(rings: &ConcentricRings, seed: i64) -> Vec<RingSearch> {
    if rings.count == 0 {
        return Vec::new();
    }
    let distance = rings.distance;
    let count = rings.count;
    let mut spread = rings.spread;
    // `RandomSource.create()` then `setSeed(concentricRingsSeed)`.
    let mut random = LegacyRandom::new(0);
    random.set_seed(seed);
    let mut angle = random.next_double() * std::f64::consts::PI * 2.0;
    let mut position_in_circle = 0;
    let mut circle = 0;
    let mut searches = Vec::with_capacity(jcast::index(count));
    for i in 0..count {
        let dist = f64::from(4 * distance + distance * circle * 6)
            + (random.next_double() - 0.5) * (f64::from(distance) * 2.5);
        let initial_x = java_round(hybrid_base::jmath::cos(angle) * dist);
        let initial_z = java_round(hybrid_base::jmath::sin(angle) * dist);
        searches.push(RingSearch {
            start: ChunkPos::new(initial_x, initial_z),
            random: random.fork(),
            found: OnceLock::new(),
            foreground: Mutex::new(()),
        });
        angle += (std::f64::consts::PI * 2.0) / f64::from(spread);
        position_in_circle += 1;
        if position_in_circle == spread {
            circle += 1;
            position_in_circle = 0;
            spread += 2 * spread / (circle + 1);
            spread = spread.min(count - i);
            angle += random.next_double() * std::f64::consts::PI * 2.0;
        }
    }
    searches
}
