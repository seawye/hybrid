//! Starting a generation step for a chunk.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{ChunkGenerator, LightEngine, Neighbours};
use hybrid_chunk::{ChunkStatus, ProtoChunk};

use super::{ChunkSystem, LivePort, SystemDone};
use crate::chunks::order::{job_priority, urgency};
use crate::chunks::{ChunkSlots, DoneSender, finished, guard};

impl ChunkSystem {
    pub(super) fn run_step(
        &mut self,
        pos: ChunkPos,
        next: ChunkStatus,
        radius: i32,
        write: i32,
        port: &mut impl LivePort,
    ) {
        match next {
            ChunkStatus::Spawn | ChunkStatus::Full => {
                self.finish_step(pos, next, port);
                return;
            }
            ChunkStatus::Light => self.mark_light_read(pos),
            _ => {}
        }
        let Some(holder) = self.protos.get_mut(&pos) else {
            return;
        };
        let (level, rank, urgent) = (holder.level, holder.rank, holder.urgent);
        // The holder keeps the current version for readers; the job works on a copy
        // (sections are shared until written).
        let Some(target) = holder.chunk.as_deref().cloned() else {
            return;
        };
        holder.busy = true;
        // A chunk stored before biomes were kept per block zooms them in the first step that
        // has its neighbours (`MoveNoiseBiomesFix` retrogen).
        let zoom_seed = target
            .biome_retrogen
            .then(|| hybrid_chunk::biome_zoom::obfuscate_seed(self.info.seed));
        let (neighbours, written, finished) =
            self.step_neighbours::<false>(&[pos], radius, write, port);
        let tx = self.done_tx.clone();
        let priority = job_priority(urgency(level, next.reach(), urgent), level, rank);
        // Set once nobody needs the step any more: it is skipped if it did not start.
        let unneeded_flag = Arc::new(AtomicBool::new(false));
        if let Some(holder) = self.protos.get_mut(&pos) {
            holder.unneeded = Some(Arc::clone(&unneeded_flag));
        }
        let unneeded = Arc::clone(&unneeded_flag);
        let skip = move |tx: &DoneSender, written: &mut Vec<ChunkPos>| {
            let skip = unneeded.load(Ordering::Relaxed);
            if skip {
                let written = std::mem::take(written);
                tx.send(SystemDone::Skipped {
                    targets: vec![pos],
                    written,
                    weight: 1,
                });
            }
            skip
        };
        if matches!(next, ChunkStatus::InitializeLight | ChunkStatus::Light) {
            self.in_flight += 1;
            self.step_jobs += 1;
        }
        let mut written = written;
        match next {
            ChunkStatus::InitializeLight => {
                let light = Arc::clone(&self.slots.light);
                spawn_step(
                    &self.slots,
                    urgent,
                    priority,
                    Box::new(move || {
                        if skip(&tx, &mut written) {
                            return;
                        }
                        let mut targets = vec![target];
                        guard::run(pos, next, || light.initialize_light(&mut targets));
                        tx.send(SystemDone::Stepped {
                            status: next,
                            targets,
                            written: Vec::new(),
                            relight: Vec::new(),
                            patches: Vec::new(),
                            weight: 1,
                        });
                    }),
                );
            }
            ChunkStatus::Light => {
                let light = Arc::clone(&self.slots.light);
                spawn_step(
                    &self.slots,
                    urgent,
                    priority,
                    Box::new(move || {
                        if skip(&tx, &mut written) {
                            return;
                        }
                        guard::ensure_fp_default();
                        let mut targets = vec![target];
                        let mut neighbours = neighbours;
                        retrogen_biomes(&mut targets, &neighbours, zoom_seed);
                        // Only the light the step computes goes back: the stored light starts
                        // dark (its layers keep whether they exist).
                        for chunk in targets
                            .iter_mut()
                            .chain(neighbours.iter_mut().map(Arc::make_mut))
                        {
                            chunk.chunk.light_mut().darken();
                        }
                        let mut area = Neighbours::new(&mut neighbours);
                        guard::run(pos, next, || light.light_chunks(&mut targets, &mut area));
                        // The blocks are packed here, off the world thread, which takes the
                        // packed sections when it applies the light (nothing writes the blocks
                        // of a busy chunk meanwhile), instead of packing them itself at full.
                        for target in &mut targets {
                            target.chunk.pack_blocks();
                        }
                        tx.send(SystemDone::Lit {
                            targets,
                            neighbours,
                        });
                    }),
                );
            }
            _ => self.spawn_generation(
                GenerationJob {
                    next,
                    targets: vec![target],
                    neighbours,
                    written,
                    finished,
                    zoom_seed,
                    unneeded: Some(unneeded_flag),
                    weight: 1,
                },
                urgent,
                priority,
            ),
        }
    }

    /// Queues the job of a generation step (single chunk or group, [`super::group`]).
    pub(super) fn spawn_generation(&mut self, job: GenerationJob, urgent: bool, priority: u32) {
        self.in_flight += job.weight;
        self.step_jobs += 1;
        let tx = self.done_tx.clone();
        let generator = Arc::clone(&self.slots.generator);
        let light = Arc::clone(&self.slots.light);
        spawn_step(
            &self.slots,
            urgent,
            priority,
            Box::new(move || job.run(&*generator, &*light, &tx)),
        );
    }

    /// The last steps (spawn, full): they run on the world thread, without a job. A chunk that
    /// became full goes to the world.
    #[inline]
    fn finish_step(&mut self, pos: ChunkPos, next: ChunkStatus, port: &mut impl LivePort) {
        let mut full = false;
        if let Some(holder) = self.protos.get_mut(&pos)
            && let Some(chunk) = holder.chunk.as_mut()
        {
            let chunk = Arc::make_mut(chunk);
            chunk.status = next;
            // A loaded chunk lit again had this step before.
            let stored = holder.relit_from.is_some_and(|status| status >= next);
            if next == ChunkStatus::Full {
                let noise = chunk.noise_biomes.take();
                if holder.retrogen {
                    chunk.retrogen_noise_biomes = noise;
                }
                if let Some(generation) = chunk.generation.take()
                    && Arc::strong_count(&generation.state) == 1
                {
                    self.dead.other.push(Box::new(generation));
                }
                chunk.chunk.pack_blocks();
                if !stored {
                    port.generated_full(pos);
                }
                holder.relit_from = None;
                holder.retrogen = false;
                full = true;
            }
            holder.touch(pos, port);
            if next == ChunkStatus::Spawn && !stored && self.slots.generator.spawns_original_mobs()
            {
                port.generated(pos);
            }
        }
        if full {
            self.hand_over(pos, port);
        }
        if next == ChunkStatus::Full {
            self.drop_retrogen_noise(pos, port);
        }
        self.wake(pos, port);
    }

    /// Drops the noise biomes that `pos` and the full chunks around it kept for their
    /// neighbours' retrogen ([`ProtoChunk::retrogen_noise_biomes`]) once no loaded neighbour
    /// waits for it any more. Only chunks below full wait (a full chunk has its biomes).
    fn drop_retrogen_noise(&mut self, pos: ChunkPos, port: &mut impl LivePort) {
        let around = |at: ChunkPos| {
            (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| ChunkPos::new(at.x + dx, at.z + dz)))
        };
        for at in around(pos) {
            let keeps = match self.protos.get(&at) {
                Some(holder) => holder
                    .chunk
                    .as_ref()
                    .is_some_and(|c| c.retrogen_noise_biomes.is_some()),
                None => port
                    .snapshot(at)
                    .is_some_and(|c| c.retrogen_noise_biomes.is_some()),
            };
            let waits = |other: ChunkPos| {
                other != at
                    && self
                        .protos
                        .get(&other)
                        .and_then(|h| h.chunk.as_ref())
                        .is_some_and(|c| c.biome_retrogen)
            };
            if !keeps || around(at).any(waits) {
                continue;
            }
            match self.protos.get_mut(&at).and_then(|h| h.chunk.as_mut()) {
                Some(chunk) => Arc::make_mut(chunk).retrogen_noise_biomes = None,
                None => port.drop_retrogen_noise(at),
            }
        }
    }

    /// The neighbours a step of `targets` reads (copies), the positions it writes and the
    /// finished neighbours in its write radius: every chunk within `radius` of a target, those
    /// within `write` of one written. A group writing only its targets reads their original
    /// versions too. Other steps omit the targets.
    pub(super) fn step_neighbours<const GROUP: bool>(
        &mut self,
        targets: &[ChunkPos],
        radius: i32,
        write: i32,
        port: &impl LivePort,
    ) -> (Vec<Arc<ProtoChunk>>, Vec<ChunkPos>, Vec<Arc<ProtoChunk>>) {
        let Some(area) = Area::around(targets, radius) else {
            return (Vec::new(), Vec::new(), Vec::new());
        };
        let mut neighbours = Vec::with_capacity(area.len().saturating_sub(targets.len()));
        let (mut written, mut finished) = (Vec::new(), Vec::new());
        for other in area.positions() {
            let (is_target, in_write) = if GROUP {
                // Beyond the reach of every target (a corner of a group's area).
                if !within(targets, other, radius) {
                    continue;
                }
                let is_target = targets.contains(&other);
                (is_target, write > 0 && within(targets, other, write))
            } else {
                (
                    other == targets[0],
                    write > 0 && other.chessboard_distance(targets[0]) <= write,
                )
            };
            if is_target && (!GROUP || write > 0) {
                continue;
            }
            let in_write = in_write && !is_target;
            let Some(holder) = self.protos.get_mut(&other) else {
                // A full chunk of the world: read-only for generation, as in Vanilla
                // (`ImposterProtoChunk`, #774).
                if let Some(chunk) = port.snapshot(other) {
                    if in_write {
                        finished.push(Arc::clone(&chunk));
                    }
                    neighbours.push(chunk);
                }
                continue;
            };
            let Some(chunk) = holder.chunk.as_ref() else {
                continue;
            };
            // One lit again keeps its stored status for the generator and is finished like
            // a full chunk. One with biome retrogen is a proto chunk until it is full.
            let relit_full = holder.relit_from == Some(ChunkStatus::Full) && !holder.retrogen;
            if !relit_full && in_write {
                holder.busy = true;
                written.push(other);
            }
            let chunk = if relit_full && write > 0 {
                let mut stored = ProtoChunk::clone(chunk);
                stored.status = ChunkStatus::Full;
                Arc::new(stored)
            } else {
                Arc::clone(chunk)
            };
            if relit_full && in_write {
                finished.push(Arc::clone(&chunk));
            }
            neighbours.push(chunk);
        }
        (neighbours, written, finished)
    }
}

/// Whether `pos` lies within `radius` (chessboard distance) of one of `targets`.
#[inline]
fn within(targets: &[ChunkPos], pos: ChunkPos, radius: i32) -> bool {
    targets
        .iter()
        .any(|t| pos.chessboard_distance(*t) <= radius)
}

/// The square of chunks around a set of targets: their bounding box grown by a radius.
pub(super) struct Area {
    min: ChunkPos,
    max: ChunkPos,
}

impl Area {
    /// The area within `radius` of `targets`' bounding box; `None` without targets.
    pub(super) fn around(targets: &[ChunkPos], radius: i32) -> Option<Self> {
        let first = *targets.first()?;
        let (mut min, mut max) = (first, first);
        for t in targets {
            min = ChunkPos::new(min.x.min(t.x), min.z.min(t.z));
            max = ChunkPos::new(max.x.max(t.x), max.z.max(t.z));
        }
        Some(Area {
            min: ChunkPos::new(min.x - radius, min.z - radius),
            max: ChunkPos::new(max.x + radius, max.z + radius),
        })
    }

    fn len(&self) -> usize {
        let side = |a: i32, b: i32| usize::try_from(b - a + 1).unwrap_or(0);
        side(self.min.x, self.max.x) * side(self.min.z, self.max.z)
    }

    /// The positions, row after row (z, then x).
    fn positions(&self) -> impl Iterator<Item = ChunkPos> + use<> {
        let (min, max) = (self.min, self.max);
        (min.z..=max.z).flat_map(move |z| (min.x..=max.x).map(move |x| ChunkPos::new(x, z)))
    }
}

/// A queued generation step of one chunk or of a group ([`super::group`]).
pub(super) struct GenerationJob {
    pub(super) next: ChunkStatus,
    /// The chunks the step runs for, in order.
    pub(super) targets: Vec<ProtoChunk>,
    pub(super) neighbours: Vec<Arc<ProtoChunk>>,
    /// The neighbours the step writes (busy until it is applied).
    pub(super) written: Vec<ChunkPos>,
    /// The finished neighbours in the write radius.
    pub(super) finished: Vec<Arc<ProtoChunk>>,
    /// Set when a target needs its biomes zoomed ([`retrogen_biomes`]).
    pub(super) zoom_seed: Option<i64>,
    /// Set once nobody needs the step any more: it is skipped if it did not start.
    pub(super) unneeded: Option<Arc<AtomicBool>>,
    /// What the job counts against the job budget ([`ChunkSystem::in_flight`]).
    pub(super) weight: usize,
}

impl GenerationJob {
    fn run(self, generator: &dyn ChunkGenerator, light: &dyn LightEngine, tx: &DoneSender) {
        let GenerationJob {
            next,
            mut targets,
            mut neighbours,
            mut written,
            finished,
            zoom_seed,
            unneeded,
            weight,
        } = self;
        let positions = |targets: &[ProtoChunk]| targets.iter().map(|t| t.pos).collect::<Vec<_>>();
        if unneeded.is_some_and(|u| u.load(Ordering::Relaxed)) {
            let targets = positions(&targets);
            let written = std::mem::take(&mut written);
            tx.send(SystemDone::Skipped {
                targets,
                written,
                weight,
            });
            return;
        }
        let Some(first) = targets.first().map(|t| t.pos) else {
            return;
        };
        guard::ensure_fp_default();
        retrogen_biomes(&mut targets, &neighbours, zoom_seed);
        let grouped = targets.len() > 1;
        if grouped {
            written.sort_unstable();
        }
        let is_written = |pos: ChunkPos| {
            if grouped {
                written.binary_search(&pos).is_ok()
            } else {
                written.contains(&pos)
            }
        };
        // Written chunks whose light is initialised: their blocks before.
        let before: Vec<Arc<ProtoChunk>> = neighbours
            .iter()
            .filter(|n| n.status >= ChunkStatus::InitializeLight && is_written(n.pos))
            .cloned()
            .collect();
        guard::generate(generator, first, next, &mut targets, &mut neighbours);
        if generator.failed() {
            let targets = positions(&targets);
            tx.send(SystemDone::Skipped {
                targets,
                written,
                weight,
            });
            return;
        }
        let relight = before
            .iter()
            .filter_map(|old| {
                let new = neighbours.iter().find(|n| n.pos == old.pos)?;
                let blocks = finished::light_changes(light, old, new);
                (!blocks.is_empty()).then_some((old.pos, blocks))
            })
            .collect();
        drop(before);
        let patches = finished::patches(&finished, &neighbours);
        drop(finished);
        let written = neighbours
            .into_iter()
            .filter(|n| is_written(n.pos))
            .collect();
        tx.send(SystemDone::Stepped {
            status: next,
            targets,
            written,
            relight,
            patches,
            weight,
        });
    }
}

/// The biomes per block of targets stored before biomes were kept per block
/// ([`ProtoChunk::biome_retrogen`]), zoomed with the noise biomes of the chunks around
/// (`neighbours`, the step's area); `zoom_seed` is set when a target needs it.
fn retrogen_biomes(
    targets: &mut [ProtoChunk],
    neighbours: &[Arc<ProtoChunk>],
    zoom_seed: Option<i64>,
) {
    let Some(seed) = zoom_seed else {
        return;
    };
    for target in targets.iter_mut().filter(|t| t.biome_retrogen) {
        hybrid_chunk::biome_zoom::retrogen(target, seed, |pos| {
            neighbours.iter().find(|n| n.pos == pos).map(|n| &**n)
        });
    }
}

/// Queues a step's job: one of a chunk in an urgent area as a job a player waits for
/// ([`crate::chunks::Executor::spawn_awaited`]). It runs as a job of this world
/// ([`super::super::jobs_key`]): a synchronous load of the world declines the calls its plugin
/// generator code makes on it.
pub(super) fn spawn_step(
    slots: &ChunkSlots,
    urgent: bool,
    priority: u32,
    job: Box<dyn FnOnce() + Send>,
) {
    let key = super::super::jobs_key(slots);
    let executor = &*slots.executor;
    let job: Box<dyn FnOnce() + Send> = Box::new(move || hybrid_handover::as_job(key, job));
    if urgent {
        executor.spawn_awaited(priority, job);
    } else {
        executor.spawn(priority, job);
    }
}
