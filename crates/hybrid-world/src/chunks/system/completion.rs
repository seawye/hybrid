//! Applying the system's finished jobs and store results: loads, generation steps, light
//! steps and light updates.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::light::{ChunkLight, LightNibbles};
use hybrid_chunk::slots::{Decoded, RecordMeta, StoreResult, TooOldRecord};
use hybrid_chunk::{ChunkStatus, ProtoChunk};

use super::{ChunkSystem, LivePort};
use crate::chunks::order::{NOT_URGENT, job_priority, urgency};
use crate::chunks::{LoadedRecords, MAX_LEVEL, finished, guard};

/// A load waiting for the store: the chunk and the entities record.
#[derive(Default)]
pub(in crate::chunks) struct PendingLoad {
    pub(in crate::chunks) pos: ChunkPos,
    pub(super) chunk: Option<StoreResult>,
    pub(super) entities: Option<StoreResult>,
    pub(super) poi: Option<StoreResult>,
}

/// A finished job of the system.
pub(in crate::chunks) enum SystemDone {
    /// A chunk was read (`None`: never saved) with its stored entities and POI (`None`: no
    /// record); records the codec upgraded are saved again ([`Decoded::upgraded`]).
    Loaded(
        ChunkPos,
        io::Result<Option<Decoded<Box<ProtoChunk>>>>,
        LoadedRecords,
    ),
    Stepped {
        status: ChunkStatus,
        targets: Vec<ProtoChunk>,
        written: Vec<Arc<ProtoChunk>>,
        /// The blocks of written chunks at `InitializeLight` or later whose change can change
        /// light, found on the worker that wrote them.
        relight: Vec<(ChunkPos, Vec<BlockPos>)>,
        /// What went into the sections of finished chunks ([`finished`]).
        patches: Vec<finished::Patch>,
        /// What the job counted against the job budget.
        weight: usize,
    },
    /// A light step: the chunks with only the light it computed (no stored light), so light
    /// that changed while it ran does not come back.
    Lit {
        targets: Vec<ProtoChunk>,
        neighbours: Vec<Arc<ProtoChunk>>,
    },
    /// A generation step that was not needed any more when it started: nothing changed.
    Skipped {
        targets: Vec<ChunkPos>,
        written: Vec<ChunkPos>,
        /// What the job counted against the job budget.
        weight: usize,
    },
    /// A light update: the changed blocks per chunk, the chunks it read and the new light.
    Relit {
        changes: Vec<(ChunkPos, Vec<BlockPos>)>,
        read: Vec<Arc<ProtoChunk>>,
        light: Vec<(ChunkPos, ChunkLight)>,
        /// How long the light took to compute.
        took: Duration,
    },
}

impl ChunkSystem {
    /// Installs a store result of a load of the system ([`ChunkSystem::owns`]).
    pub(in crate::chunks) fn apply_load_result(
        &mut self,
        token: hybrid_chunk::slots::Token,
        index: usize,
        result: StoreResult,
        port: &mut impl LivePort,
    ) {
        let Some(load) = self.loads.get_mut(&token) else {
            return;
        };
        match index {
            0 => load.chunk = Some(result),
            1 => load.entities = Some(result),
            _ => load.poi = Some(result),
        }
        if load.chunk.is_none() || load.entities.is_none() || load.poi.is_none() {
            return;
        }
        let Some(PendingLoad {
            pos,
            chunk: Some(chunk),
            entities: Some(entities),
            poi: Some(poi),
        }) = self.loads.remove(&token)
        else {
            return;
        };
        if let Some(holder) = self.protos.get_mut(&pos) {
            holder.loading = None;
        }
        if matches!(chunk, StoreResult::Cancelled)
            || matches!(entities, StoreResult::Cancelled)
            || matches!(poi, StoreResult::Cancelled)
        {
            self.waste.loads_cancelled += 1;
            self.in_flight -= 1;
            if let Some(holder) = self.protos.get_mut(&pos) {
                holder.busy = false;
            }
            self.wake(pos, port);
            return;
        }
        let needs_decode = matches!(chunk, StoreResult::Record(..))
            || matches!(entities, StoreResult::Record(..))
            || matches!(poi, StoreResult::Record(..));
        if !needs_decode {
            let chunk = load_result(chunk).map(|_| None);
            let entities = load_result(entities).map(|_| None);
            let poi = load_result(poi).map(|_| None);
            self.apply_done(SystemDone::Loaded(pos, chunk, (entities, poi)), port);
            return;
        }
        let codec = Arc::clone(&self.slots.codec);
        // Their stored heightmaps may be wrong ([`ChunkGenerator::plugins_write_blocks`]).
        let prime = self.slots.generator.plugins_write_blocks();
        let tx = self.done_tx.clone();
        let (priority, urgent) = self.protos.get(&pos).map_or(
            (job_priority(MAX_LEVEL + NOT_URGENT, MAX_LEVEL, 0), false),
            |h| {
                let reach = ChunkStatus::Empty.reach();
                let priority = job_priority(urgency(h.level, reach, h.urgent), h.level, h.rank);
                (priority, h.urgent)
            },
        );
        super::step::spawn_step(
            &self.slots,
            urgent,
            priority,
            Box::new(move || {
                let chunk = load_result(chunk).and_then(|record| {
                    guard::decode(pos, || {
                        record
                            .map(|(meta, bytes)| {
                                codec.decode(pos, &meta, &bytes).map(|chunk| {
                                    chunk.map(|mut chunk| {
                                        if prime {
                                            chunk.chunk.prime_live_heightmaps();
                                        }
                                        Box::new(chunk)
                                    })
                                })
                            })
                            .transpose()
                    })
                });
                let entities = load_result(entities).and_then(|record| {
                    guard::decode(pos, || {
                        record
                            .map(|(meta, bytes)| codec.decode_entities(pos, &meta, &bytes))
                            .transpose()
                    })
                });
                let poi = load_result(poi).and_then(|record| {
                    guard::decode(pos, || {
                        record
                            .map(|(meta, bytes)| codec.decode_poi(pos, &meta, &bytes))
                            .transpose()
                    })
                });
                tx.send(SystemDone::Loaded(pos, chunk, (entities, poi)));
            }),
        );
    }

    /// A finished load: the chunk (or a new one) goes into its holder with its stored entities;
    /// a full one goes to the world. What the codec upgraded from an older version is marked
    /// unsaved, so the next save writes it once in the current version (Vanilla saves every
    /// upgraded record).
    pub(super) fn apply_loaded(
        &mut self,
        pos: ChunkPos,
        result: io::Result<Option<Decoded<Box<ProtoChunk>>>>,
        (entities, poi): LoadedRecords,
        port: &mut impl LivePort,
    ) {
        let result = match result {
            Ok(value) => value,
            Err(e) => return self.refuse(pos, "terrain", &e, port),
        };
        let entities = match entities {
            Ok(value) => value,
            Err(e) => return self.refuse(pos, "entities", &e, port),
        };
        let poi = match poi {
            Ok(value) => value.unwrap_or_default(),
            Err(e) => return self.refuse(pos, "POI", &e, port),
        };
        if result.is_none() && (entities.is_some() || poi.value.is_some()) {
            return self.refuse(
                pos,
                "terrain",
                &io::Error::new(
                    io::ErrorKind::InvalidData,
                    "missing terrain with stored entities or POI",
                ),
                port,
            );
        }
        let upgraded = result.as_ref().is_some_and(|chunk| chunk.upgraded);
        let mut chunk =
            result.map_or_else(|| self.slots.generator.new_chunk(pos), |chunk| *chunk.value);
        let entities_stored = entities.is_some();
        let entities_upgraded = entities.as_ref().is_some_and(|e| e.upgraded);
        if let Some(entities) = entities {
            chunk.entities = entities.value;
        }
        let poi_upgraded = poi.upgraded;
        chunk.poi = poi.value;
        let mut dirty = upgraded || chunk.status == ChunkStatus::Empty;
        // Stored light that is not trusted is computed again (Vanilla: `isLightOn`): the
        // chunk runs the light steps again, the holder keeps its stored status.
        let mut relit_from = None;
        let retrogen = chunk.biome_retrogen;
        // So does a chunk whose biomes per block wait for the noise biomes around it (stored
        // before 26.4): the light step, which has them, zooms its biomes.
        if chunk.status > ChunkStatus::Features && (!chunk.light_on || chunk.biome_retrogen) {
            relit_from = Some(chunk.status);
            chunk.status = ChunkStatus::Features;
            // Its light is initialised again: the light the lit chunks around carried into it
            // before it was stored is gone, its light step gathers it.
            chunk.chunk.light_mut().set_gathers_lit_neighbours(true);
            dirty = true;
        }
        let lit = chunk.status >= ChunkStatus::InitializeLight;
        if lit && self.info.has_sky_light {
            chunk.chunk.light_mut().reset_sky_sources();
        }
        let full = chunk.status == ChunkStatus::Full;
        let Some(holder) = self.protos.get_mut(&pos) else {
            return;
        };
        holder.chunk = Some(Arc::new(chunk));
        holder.busy = false;
        holder.saved.entities_stored = entities_stored;
        holder.relit_from = relit_from;
        holder.light_read = lit || relit_from.is_some();
        holder.retrogen = retrogen;
        if dirty {
            holder.touch(pos, port);
        }
        holder.saved.entities_upgraded = entities_upgraded;
        if poi_upgraded {
            holder.touch_poi(pos, port);
        }
        if full {
            self.hand_over(pos, port);
        }
        if lit {
            self.restore_kept_light(pos, port);
        }
        self.wake(pos, port);
    }

    /// A chunk with an unreadable stream: it is never generated again and never saved over its
    /// record (its entities and POI records are not taken either). The holder keeps an empty
    /// placeholder that takes no step ([`super::ProtoHolder::refused`]), so the chunk stays
    /// unloaded for players and the chunks next to it that still need generating wait, like
    /// they do while the generator failed.
    #[cold]
    fn refuse(&mut self, pos: ChunkPos, stream: &str, error: &io::Error, port: &mut impl LivePort) {
        if self.refused.insert(pos) {
            if let Some(old) = TooOldRecord::of(error) {
                log::error!(
                    "Chunk {}, {} of the world {} ({}) was last saved by a Minecraft version older \
                 than 1.20 (data version {}); this server upgrades chunks from 1.20 on. The \
                 chunk stays unloaded and is neither generated again nor saved. Stop the \
                 server, open the world once with Vanilla {} (`java -jar server.jar \
                 --forceUpgrade`) and start again.",
                    pos.x,
                    pos.z,
                    self.info.dir.display(),
                    self.info.dimension,
                    old.data_version,
                    hybrid_data::version::VERSION_ID
                );
            } else {
                log::error!(
                    "Cannot load {stream} of chunk {}, {} in {} ({}): {error}. All streams stay unloaded and unsaved. Check storage and restore a consistent world backup if needed.",
                    pos.x,
                    pos.z,
                    self.info.dir.display(),
                    self.info.dimension
                );
            }
        }
        let chunk = ProtoChunk::empty(pos, &self.info);
        if let Some(holder) = self.protos.get_mut(&pos) {
            holder.chunk = Some(Arc::new(chunk));
            holder.busy = false;
            holder.refused = true;
            self.wake(pos, port);
        }
    }

    /// Applies a finished job.
    pub(in crate::chunks) fn apply_done(&mut self, done: SystemDone, port: &mut impl LivePort) {
        self.apply_job(done, port);
        if !self.deferred_patches.is_empty() {
            let free: Vec<ChunkPos> = self
                .deferred_patches
                .keys()
                .copied()
                .filter(|pos| self.protos.get(pos).is_none_or(|holder| !holder.busy))
                .collect();
            for pos in free {
                if let Some(blocks) = self.deferred_patches.remove(&pos) {
                    self.patch_finished(vec![(pos, blocks)], port);
                }
            }
        }
    }

    fn apply_job(&mut self, done: SystemDone, port: &mut impl LivePort) {
        match done {
            SystemDone::Loaded(pos, Ok(Some(chunk)), entities)
                if self.between_ticks
                    && chunk.value.status == ChunkStatus::Full
                    && chunk.value.light_on
                    && !chunk.value.biome_retrogen =>
            {
                // The job is done; the chunk stays busy until it goes live.
                self.in_flight -= 1;
                self.count_unneeded(pos);
                self.loaded_between_ticks.push((pos, chunk, entities));
                self.due_new.push(pos);
            }
            SystemDone::Loaded(pos, result, entities) => {
                self.in_flight -= 1;
                self.count_unneeded(pos);
                self.apply_loaded(pos, result, entities, port);
            }
            SystemDone::Stepped {
                status,
                targets,
                written,
                relight,
                patches,
                weight,
            } => {
                self.in_flight -= weight;
                self.step_jobs -= 1;
                self.patch_finished(patches, port);
                for mut target in targets {
                    target.status = status;
                    let pos = target.pos;
                    self.count_unneeded(pos);
                    self.put_back(pos, Arc::new(target), port);
                    if let Some(holder) = self.protos.get_mut(&pos) {
                        holder.busy = false;
                        holder.unneeded = None;
                    }
                    self.wake(pos, port);
                }
                for mut chunk in written {
                    let pos = chunk.pos;
                    if chunk.status >= ChunkStatus::InitializeLight {
                        self.keep_light(&mut chunk);
                    }
                    self.put_back(pos, chunk, port);
                    if let Some(holder) = self.protos.get_mut(&pos) {
                        holder.busy = false;
                    }
                    self.wake(pos, port);
                }
                for (pos, blocks) in relight {
                    // Without light computed from its blocks yet, the light steps to come take
                    // the blocks as they are.
                    if self.protos.get(&pos).is_none_or(|holder| holder.light_read) {
                        port.relight_queue().entry(pos).or_default().extend(blocks);
                    }
                }
            }
            SystemDone::Lit {
                mut targets,
                neighbours,
            } => {
                self.in_flight -= 1;
                self.step_jobs -= 1;
                for target in &mut targets {
                    let pos = target.pos;
                    self.count_unneeded(pos);
                    if let Some(holder) = self.protos.get_mut(&pos)
                        && let Some(current) = holder.chunk.as_mut()
                    {
                        let current = Arc::make_mut(current);
                        let light = current.chunk.light_mut();
                        light.merge_max(target.chunk.light());
                        light.set_gathers_lit_neighbours(false);
                        // The chunk keeps the layers the step found from the whole area
                        // around it.
                        light.adopt_layers(target.chunk.light(), true);
                        current.chunk.adopt_packed_blocks(&target.chunk);
                        current.chunk.adopt_sky_sources(&mut target.chunk);
                        current.light_on = true;
                        if current.biome_retrogen && !target.biome_retrogen {
                            for (index, section) in target.chunk.biome_sections().iter().enumerate()
                            {
                                *current.chunk.biomes_mut(index) = section.biomes().clone();
                            }
                            current.biome_retrogen = false;
                            current.noise_biomes.clone_from(&target.noise_biomes);
                        }
                        current.status = ChunkStatus::Light;
                        holder.busy = false;
                        holder.touch(pos, port);
                    }
                    self.wake(pos, port);
                }
                for neighbour in &neighbours {
                    self.merge_light(neighbour, port);
                }
                for target in &targets {
                    self.forget_kept_sources(target.pos, port);
                }
                self.dead.other.push(Box::new(targets));
                for neighbour in neighbours {
                    self.dead.chunk(neighbour);
                }
            }
            SystemDone::Skipped {
                targets,
                written,
                weight,
            } => {
                self.in_flight -= weight;
                self.step_jobs -= 1;
                self.waste.steps_skipped += 1;
                for &pos in &targets {
                    if let Some(holder) = self.protos.get_mut(&pos) {
                        holder.busy = false;
                        holder.unneeded = None;
                    }
                    self.wake(pos, port);
                }
                for pos in written {
                    if let Some(holder) = self.protos.get_mut(&pos) {
                        holder.busy = false;
                    }
                    self.wake(pos, port);
                }
            }
            SystemDone::Relit {
                changes,
                read,
                light,
                took,
            } => {
                self.relighting.clear();
                self.relights.time += took;
                self.apply_relit(changes, read, light, port);
                self.start_relights(port);
            }
        }
    }

    /// Puts a chunk a job wrote back into its holder.
    fn put_back(&mut self, pos: ChunkPos, chunk: Arc<ProtoChunk>, port: &mut impl LivePort) {
        if let Some(holder) = self.protos.get_mut(&pos) {
            if let Some(old) = holder.chunk.replace(chunk) {
                self.dead.chunk(old);
            }
            holder.touch(pos, port);
        }
    }

    /// Light a neighbour's light step brought into a chunk: merged by maximum.
    fn merge_light(&mut self, from: &ProtoChunk, port: &mut impl LivePort) {
        let pos = from.pos;
        let Some(holder) = self.protos.get_mut(&pos) else {
            port.merge_light(from);
            return;
        };
        let Some(current) = holder.chunk.as_mut() else {
            return;
        };
        let current = Arc::make_mut(current);
        let unlit = !current.light_on;
        let light = current.chunk.light_mut();
        if unlit {
            // Sky layers its blocks need that the step created in its copy: the light the lit
            // chunks around carried into them before is missing, its own light step adds it.
            let mut created = false;
            for (layer, from) in light.sky_mut().iter_mut().zip(from.chunk.light().sky()) {
                if *layer == LightNibbles::Absent && *from != LightNibbles::Absent {
                    *layer = LightNibbles::Uniform(0);
                    created = true;
                }
            }
            if created {
                light.set_gathers_lit_neighbours(true);
            }
        }
        light.merge_max(from.chunk.light());
        // Layers the blocks of the chunk lit next to it added (a copy from before the
        // neighbour's own light step keeps the layers it started with).
        if from.light_on {
            light.adopt_layers(from.chunk.light(), false);
        }
        holder.touch(pos, port);
    }

    /// A chunk at `InitializeLight` or later that a neighbour's features wrote blocks into
    /// keeps the light merged into it meanwhile; the blocks whose change can change light
    /// (found by the job, [`finished::light_changes`]) get their light updated like any block
    /// change.
    fn keep_light(&self, chunk: &mut Arc<ProtoChunk>) {
        if let Some(old) = self
            .protos
            .get(&chunk.pos)
            .and_then(|holder| holder.chunk.as_ref())
        {
            Arc::make_mut(chunk)
                .chunk
                .light_mut()
                .clone_from(old.chunk.light());
        }
    }

    /// Blocks a features job wrote into finished chunks: below full (lit again from a stored
    /// full chunk) they go in here, into full chunks through the world. One that another job
    /// holds (its own light steps) gets them when that job is done: the job puts its copy back.
    fn patch_finished(&mut self, patches: Vec<finished::Patch>, port: &mut impl LivePort) {
        for (pos, blocks) in patches {
            let Some(holder) = self.protos.get_mut(&pos) else {
                port.patch((pos, blocks));
                continue;
            };
            if holder.busy {
                self.deferred_patches.entry(pos).or_default().extend(blocks);
                continue;
            }
            let Some(chunk) = holder.chunk.as_mut() else {
                continue;
            };
            let mut relight = Vec::new();
            if finished::apply_patch(
                &mut Arc::make_mut(chunk).chunk,
                blocks,
                &*self.slots.light,
                &mut relight,
            ) {
                holder.touch(pos, port);
            }
            if !relight.is_empty() {
                port.relight_queue().entry(pos).or_default().extend(relight);
            }
        }
    }
}

/// A store result of a load: the record, `None` if it is missing.
fn load_result(result: StoreResult) -> io::Result<Option<(RecordMeta, Arc<[u8]>)>> {
    match result {
        StoreResult::Record(meta, bytes) => Ok(Some((meta, bytes))),
        StoreResult::Missing => Ok(None),
        StoreResult::Failed(e) => Err(e),
        StoreResult::Meta(_) | StoreResult::Done | StoreResult::Cancelled => {
            Err(io::Error::other("unexpected store result for a load"))
        }
    }
}
