//! Groups of generation steps: the chunks of one area that wait for the same step run as one
//! job instead of one job each (#1348).
//!
//! A chunk whose next generation step could start joins the group of its step and area
//! ([`ChunkSettings::pregen_group_side`] chunks square, aligned) instead of getting its own job. A
//! group is one job: the neighbours are gathered once for all its targets, and the generator
//! keeps the chunks its features write into in its working form from one target to the next
//! ([`ChunkGenerator::generates_groups`]). Everything else is as for one chunk: the world
//! thread owns every chunk, the job gets the targets exclusively and copies of the
//! neighbours, and its result is applied here like any other step.
//!
//! A forming group is a job that waits in the system's own queue: its members are reserved
//! (busy, [`ProtoHolder::group`]), so no other step takes them, and it grows while the
//! workers have enough to do. At the end of every dispatch a group starts once its area is
//! complete, and the most urgent groups start while fewer than [`FEED`] steps per worker are
//! queued or running, so a worker never waits for a group to grow. A features step also
//! reserves the chunks it writes; a chunk of the same area reserved that way may still join as
//! a target. The features of a group run in Vanilla's order ([`ChunkSystem::decoration_order`]):
//! a chunk joins only once every chunk that decorates before it is decorated or in the group.
//!
//! Only steps requested by pregeneration tickets can join, and only in a world without
//! player load tickets. A group of one is an ordinary step.
//!
//! [`ChunkSettings::pregen_group_side`]: crate::chunks::ChunkSettings::pregen_group_side
//! [`ChunkGenerator::generates_groups`]: hybrid_chunk::slots::ChunkGenerator::generates_groups
//! [`ProtoHolder::group`]: super::ProtoHolder::group

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::ChunkStatus;

use super::step::GenerationJob;
use super::{ChunkSystem, LivePort};
use crate::chunks::order::{job_priority, urgency};

/// Steps per worker queued or running below which forming groups start.
const FEED: usize = 2;

/// Chunks of a step per unit of the job budget: a features step of one chunk takes its 3×3
/// area, so a group counts its targets and written chunks in such units.
const CHUNKS_PER_JOB: usize = 9;

/// The groups being formed.
#[derive(Debug, Default)]
pub(in crate::chunks) struct Groups {
    forming: FxHashMap<u32, Forming>,
    /// The forming group of each step and area.
    by_area: FxHashMap<(ChunkStatus, (i32, i32)), u32>,
    next_id: u32,
    stats: GroupStats,
}

impl Groups {
    /// Whether no group is forming.
    pub(super) fn is_empty(&self) -> bool {
        self.forming.is_empty()
    }

    /// Grouped steps so far.
    pub(in crate::chunks) fn stats(&self) -> GroupStats {
        self.stats
    }
}

/// A group being formed.
#[derive(Debug)]
struct Forming {
    next: ChunkStatus,
    /// The area: chunk position divided by the group side.
    cell: (i32, i32),
    /// The members, in the order they joined.
    targets: Vec<ChunkPos>,
    /// The chunks the features of the members write that are not members.
    ring: Vec<ChunkPos>,
    /// The most urgent job priority of a member.
    priority: u32,
}

impl Forming {
    fn weight(&self) -> usize {
        (self.targets.len() + self.ring.len())
            .div_ceil(CHUNKS_PER_JOB)
            .max(1)
    }
}

/// How many grouped steps ran (benchmarks).
#[derive(Clone, Copy, Debug, Default)]
pub struct GroupStats {
    /// Jobs that ran a group of more than one chunk.
    pub jobs: usize,
    /// Chunk steps in them.
    pub chunks: usize,
}

impl ChunkSystem {
    fn cell(&self, pos: ChunkPos) -> (i32, i32) {
        let side = i32::from(self.settings.pregen_group_side.max(1));
        (pos.x.div_euclid(side), pos.z.div_euclid(side))
    }

    /// The group forming for `next` in the area of `pos`.
    pub(super) fn own_group(&self, pos: ChunkPos, next: ChunkStatus) -> Option<u32> {
        if self.groups.is_empty() {
            return None;
        }
        self.groups.by_area.get(&(next, self.cell(pos))).copied()
    }

    /// Whether `pos`, reserved for group `group`, is only written by it and lies in its area:
    /// it may still join it as a target.
    pub(super) fn may_join_reserved(&self, pos: ChunkPos, group: u32) -> bool {
        self.groups.forming.get(&group).is_some_and(|g| {
            g.next == ChunkStatus::Features && g.cell == self.cell(pos) && !g.targets.contains(&pos)
        })
    }

    /// Whether `pos` is a member of group `group`.
    pub(super) fn is_member(&self, group: u32, pos: ChunkPos) -> bool {
        self.groups
            .forming
            .get(&group)
            .is_some_and(|g| g.targets.contains(&pos))
    }

    /// Whether the step of `pos` to `next` may run in a group: grouping is on, the step is a
    /// generator step, and nobody waits for the chunk.
    pub(super) fn may_group(&self, pos: ChunkPos, next: ChunkStatus, port: &impl LivePort) -> bool {
        if !matches!(
            next,
            ChunkStatus::StructureStarts
                | ChunkStatus::StructureReferences
                | ChunkStatus::Biomes
                | ChunkStatus::Terrain
                | ChunkStatus::Features
        ) {
            return false;
        }
        self.protos.get(&pos).is_some_and(|holder| {
            !holder.urgent
                && !holder.retrogen
                && holder.relit_from.is_none()
                && holder.chunk.as_ref().is_some_and(|c| !c.biome_retrogen)
                && port.pregen().is_some_and(|levels| {
                    levels.level(pos) <= crate::chunks::FULL_LEVEL + next.reach()
                })
        })
    }

    /// The job budget the forming groups will take.
    pub(super) fn forming_weight(&self) -> usize {
        self.groups.forming.values().map(Forming::weight).sum()
    }

    /// Lets `pos`, whose step to `next` could start now and [may be
    /// grouped](Self::may_group), join the group of its area. The chunks parked on it check
    /// again: those that decorate after it may join too.
    pub(super) fn join_group(&mut self, pos: ChunkPos, next: ChunkStatus, port: &impl LivePort) {
        let cell = self.cell(pos);
        let Some(holder) = self.protos.get_mut(&pos) else {
            return;
        };
        let priority = job_priority(
            urgency(holder.level, next.reach(), holder.urgent),
            holder.level,
            holder.rank,
        );
        let groups = &mut self.groups;
        let id = *groups.by_area.entry((next, cell)).or_insert_with(|| {
            let id = groups.next_id;
            groups.next_id = groups.next_id.wrapping_add(1);
            groups.forming.insert(
                id,
                Forming {
                    next,
                    cell,
                    targets: Vec::new(),
                    ring: Vec::new(),
                    priority,
                },
            );
            id
        });
        holder.busy = true;
        holder.group = Some(id);
        let Some(forming) = groups.forming.get_mut(&id) else {
            return;
        };
        forming.priority = forming.priority.min(priority);
        forming.ring.retain(|&p| p != pos);
        forming.targets.push(pos);
        let write = next.write_radius().cast_signed();
        for dz in -write..=write {
            for dx in -write..=write {
                let other = ChunkPos::new(pos.x + dx, pos.z + dz);
                let Some(holder) = self.protos.get_mut(&other) else {
                    continue;
                };
                // One lit again is finished, as in `step_neighbours`.
                let relit_full = holder.relit_from == Some(ChunkStatus::Full) && !holder.retrogen;
                if holder.busy || relit_full {
                    continue;
                }
                holder.busy = true;
                holder.group = Some(id);
                forming.ring.push(other);
            }
        }
        self.wake_waiters(pos, port);
    }

    /// Starts the groups whose area is complete, and the most urgent others while the workers
    /// have fewer than [`FEED`] steps each; a group of one runs as an ordinary step. Returns
    /// whether one started.
    pub(super) fn start_groups(&mut self, port: &mut impl LivePort) -> bool {
        if self.groups.is_empty() {
            return false;
        }
        let full = usize::from(self.settings.pregen_group_side).pow(2);
        let feed = FEED * self.slots.executor.parallelism();
        let mut order: Vec<(bool, u32, u32)> = self
            .groups
            .forming
            .iter()
            .map(|(&id, g)| (g.targets.len() < full, g.priority, id))
            .collect();
        order.sort_unstable();
        let mut started = false;
        for (partial, _, id) in order {
            if partial && self.step_jobs >= feed {
                break;
            }
            self.start_group(id, port);
            started = true;
        }
        started
    }

    /// A player arrived or pregeneration ended. Recheck all reservations individually;
    /// jobs already submitted still own their chunks until completion.
    pub(super) fn release_groups(&mut self, port: &impl LivePort) {
        self.groups.by_area.clear();
        for (_, group) in std::mem::take(&mut self.groups.forming) {
            for pos in group.targets.into_iter().chain(group.ring) {
                if let Some(holder) = self.protos.get_mut(&pos) {
                    holder.busy = false;
                    holder.group = None;
                }
                self.wake(pos, port);
            }
        }
    }

    fn start_group(&mut self, id: u32, port: &mut impl LivePort) {
        let Some(group) = self.groups.forming.remove(&id) else {
            return;
        };
        self.groups.by_area.remove(&(group.next, group.cell));
        // The reservations end; the step below takes its chunks again.
        for pos in group.targets.iter().chain(&group.ring) {
            if let Some(holder) = self.protos.get_mut(pos) {
                holder.busy = false;
                holder.group = None;
            }
        }
        let next = group.next;
        let radius = next.requirement_radius().cast_signed();
        let write = next.write_radius().cast_signed();
        match group.targets.as_slice() {
            [] => {}
            [pos] => self.run_step(*pos, next, radius, write, port),
            _ => self.run_group(group.targets, next, radius, write, port),
        }
    }

    /// Starts one job for the step to `next` of all `targets`.
    fn run_group(
        &mut self,
        mut targets: Vec<ChunkPos>,
        next: ChunkStatus,
        radius: i32,
        write: i32,
        port: &mut impl LivePort,
    ) {
        if next == ChunkStatus::Features && self.settings.vanilla_feature_order {
            targets.sort_by_cached_key(|&pos| self.decoration_order(pos, port));
        } else {
            targets.sort_unstable();
        }
        let mut chunks = Vec::with_capacity(targets.len());
        let mut priority = u32::MAX;
        for &pos in &targets {
            let Some(holder) = self.protos.get_mut(&pos) else {
                continue;
            };
            let Some(chunk) = holder.chunk.as_deref().cloned() else {
                continue;
            };
            holder.busy = true;
            holder.unneeded = None;
            priority = priority.min(job_priority(
                urgency(holder.level, next.reach(), holder.urgent),
                holder.level,
                holder.rank,
            ));
            chunks.push(chunk);
        }
        let positions: Vec<ChunkPos> = chunks.iter().map(|c| c.pos).collect();
        let (neighbours, written, finished) =
            self.step_neighbours::<true>(&positions, radius, write, port);
        let weight = (chunks.len() + written.len())
            .div_ceil(CHUNKS_PER_JOB)
            .max(1);
        self.groups.stats.jobs += 1;
        self.groups.stats.chunks += chunks.len();
        self.spawn_generation(
            GenerationJob {
                next,
                targets: chunks,
                neighbours,
                written,
                finished,
                zoom_seed: None,
                unneeded: None,
                weight,
            },
            false,
            priority,
        );
    }
}
