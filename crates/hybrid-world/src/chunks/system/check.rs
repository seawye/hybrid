//! Checking queued chunks: the next step of a chunk runs once its neighbours are ready.

use hybrid_base::{ChunkPos, jcast};
use hybrid_chunk::ChunkStatus;
use hybrid_chunk::slots::{Priority, RecordKey, StoreOp};

use super::{ChunkSystem, LivePort, PendingLoad, ProtoHolder};
use crate::chunks::MAX_LEVEL;
use crate::chunks::guard;
use crate::chunks::levels::required_status;

/// What a scheduling check of one chunk found.
enum Check {
    /// Nothing more to do.
    Done,
    /// Waits for this chunk to make progress.
    Blocked(ChunkPos),
    /// A job started or a step ran inline.
    Progress,
    /// The job budget is used up.
    Full,
}

/// What the system knows of a neighbour in a check: below full (`Some` status) or full.
enum Neighbour<'a> {
    Proto(&'a ProtoHolder),
    Full,
    Missing,
}

impl ChunkSystem {
    #[inline]
    pub(in crate::chunks) fn blocked_by_refusal(&self, mut pos: ChunkPos) -> bool {
        if self.refused.is_empty() {
            return false;
        }
        // Follow only the dependency where check_chunk stopped. Each step needs a
        // strictly lower status, so the chain is bounded by the generation pyramid.
        let mut required = ChunkStatus::Full;
        while let Some(holder) = self.protos.get(&pos) {
            if holder.refused {
                return true;
            }
            let Some(next) = holder.status().and_then(ChunkStatus::next) else {
                break;
            };
            if next > required || holder.planned != Some(next) || holder.busy {
                break;
            }
            let radius = next.requirement_radius().cast_signed();
            let side = 2 * radius + 1;
            let index = i32::from(holder.scan_from);
            let dx = index % side - radius;
            let dz = index / side - radius;
            let Some(needed) = next.direct_requirement_at(dx.unsigned_abs().max(dz.unsigned_abs()))
            else {
                break;
            };
            required = needed;
            pos = ChunkPos::new(pos.x + dx, pos.z + dz);
        }
        false
    }

    /// Checks the queued chunks until the queue is empty or the job budget is used up.
    pub(in crate::chunks) fn dispatch(&mut self, port: &mut impl LivePort) -> bool {
        if port.pregen().is_some()
            && self.settings.pregen_group_side > 1
            && self.slots.generator.generates_groups()
        {
            self.dispatch_steps::<true>(port)
        } else {
            if !self.groups.is_empty() {
                self.release_groups(port);
            }
            self.dispatch_steps::<false>(port)
        }
    }

    fn dispatch_steps<const GROUP: bool>(&mut self, port: &mut impl LivePort) -> bool {
        let mut progress = false;
        while let Some(&(job, urgency, level, rank, pos)) = self.check.first() {
            // Spawn and full steps (first in the queue) need no job slot: they must not wait
            // until the generation of the whole area is through, or every chunk of a new area
            // would become full in the same tick.
            let forming = if GROUP { self.forming_weight() } else { 0 };
            if job && self.in_flight + forming >= self.settings.max_jobs {
                break;
            }
            self.check.remove(&(job, urgency, level, rank, pos));
            self.queued.remove(&pos);
            match self.check_chunk::<GROUP>(pos, port) {
                Check::Done => {}
                Check::Progress => progress = true,
                Check::Blocked(on) => self.waiters.entry(on).or_default().push(pos),
                Check::Full => {
                    self.enqueue(pos, port);
                    break;
                }
            }
        }
        (GROUP && self.start_groups(port)) || progress
    }

    fn neighbour<'a>(&'a self, pos: ChunkPos, port: &impl LivePort) -> Neighbour<'a> {
        match self.protos.get(&pos) {
            Some(holder) => Neighbour::Proto(holder),
            None if port.full(pos).is_some() => Neighbour::Full,
            None => Neighbour::Missing,
        }
    }

    /// A full chunk of the world in the queue: its generation ticket goes, and it goes live
    /// once its level asks for a full chunk.
    fn check_full(&mut self, pos: ChunkPos, port: &mut impl LivePort) -> Check {
        let Some((level, unpromoted)) = port.full(pos) else {
            return Check::Done;
        };
        let Some(required) = required_status(level) else {
            return Check::Done;
        };
        port.set_generation_ticket(pos, None);
        if !unpromoted || required != ChunkStatus::Full {
            return Check::Done;
        }
        if self.between_ticks && !self.promote_now.contains(&pos) {
            if self.due_next_tick.insert(pos) {
                self.due_new.push(pos);
            }
            return Check::Done;
        }
        port.promote(pos);
        self.wake(pos, port);
        Check::Progress
    }

    /// Advances a chunk by one step if it can.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "distances and scan positions are bounded by the view distance and the status list"
    )]
    fn check_chunk<const GROUP: bool>(&mut self, pos: ChunkPos, port: &mut impl LivePort) -> Check {
        let Some(holder) = self.protos.get(&pos) else {
            return self.check_full(pos, port);
        };
        let Some(required) = required_status(holder.level) else {
            return Check::Done;
        };
        // A chunk a forming group only writes may still join it ([`super::group`]).
        let reserved = holder.busy;
        if reserved
            && (!GROUP
                || holder
                    .group
                    .is_none_or(|group| !self.may_join_reserved(pos, group)))
        {
            return Check::Blocked(pos);
        }
        let Some(status) = holder.status() else {
            return self.start_load(pos, port);
        };
        if holder.refused {
            return Check::Done;
        }
        let Some(next) = status.next().filter(|_| status < required) else {
            if !reserved {
                port.set_generation_ticket(pos, None);
            }
            return Check::Done;
        };
        if reserved && next != ChunkStatus::Features {
            return Check::Blocked(pos);
        }
        // The first check of a step adds every missing neighbour it needs, so they load
        // together; later checks stop at the first one not ready.
        let plan = holder.planned != Some(next);
        if self.between_ticks
            && matches!(next, ChunkStatus::Spawn | ChunkStatus::Full)
            && !self.promote_now.contains(&pos)
        {
            if self.due_next_tick.insert(pos) {
                self.due_new.push(pos);
            }
            return Check::Done;
        }
        // Requirements by radius. A later check resumes at the neighbour the last one was
        // blocked on and wraps around, so every neighbour is still checked once before the
        // step runs, but a chunk woken by each of its neighbours in turn does not scan the
        // whole square every time.
        let radius = next.requirement_radius().cast_signed();
        let side = 2 * radius + 1;
        let cells = jcast::index(side * side);
        let resume = if plan {
            0
        } else {
            usize::from(holder.scan_from).min(cells)
        };
        let mut needs = [None; 16];
        for (distance, need) in needs.iter_mut().enumerate().take(jcast::index(radius) + 1) {
            *need = next.direct_requirement_at(distance as u32);
        }
        let mut blocked = None;
        for i in (resume..cells).chain(0..resume) {
            let (dz, dx) = (jcast::len(i) / side - radius, jcast::len(i) % side - radius);
            if dx == 0 && dz == 0 {
                continue;
            }
            let distance = dx.unsigned_abs().max(dz.unsigned_abs());
            let Some(needed) = needs[distance as usize] else {
                continue;
            };
            let other = ChunkPos::new(pos.x + dx, pos.z + dz);
            match self.neighbour(other, port) {
                // A full chunk has every status.
                Neighbour::Full => continue,
                Neighbour::Proto(holder)
                    if !holder.refused && holder.status().is_some_and(|s| s >= needed) =>
                {
                    continue;
                }
                Neighbour::Missing => self.add_dependency(pos, other, port),
                // Kept only by a generation ticket that is gone: this chunk's own
                // ticket keeps it.
                Neighbour::Proto(other) if required_status(other.level) < Some(needed) => {
                    port.add_generation_ticket(pos);
                }
                Neighbour::Proto(_) => {}
            }
            if !plan {
                if let Some(holder) = self.protos.get_mut(&pos) {
                    holder.scan_from = i as u16;
                }
                return Check::Blocked(other);
            }
            blocked.get_or_insert((i, other));
        }
        if let Some(holder) = self.protos.get_mut(&pos) {
            holder.planned = Some(next);
            holder.scan_from = blocked.map_or(0, |(i, _)| i as u16);
        }
        let blocked = blocked.map(|(_, other)| other);
        if let Some(other) = blocked {
            return Check::Blocked(other);
        }
        // The group of its area this step may join ([`super::group`]).
        let grouped = GROUP && self.may_group(pos, next, port);
        let own = if grouped {
            self.own_group(pos, next)
        } else {
            None
        };
        if reserved && own.is_none() {
            return Check::Blocked(pos);
        }
        if next == ChunkStatus::Features
            && self.settings.vanilla_feature_order
            && let Some(other) = self.decorates_before(pos, port, |other| {
                own.is_some_and(|group| self.is_member(group, other))
            })
        {
            // It may wait on this chunk after a level change swapped their order: it checks
            // again with the current order.
            self.enqueue(other, port);
            return Check::Blocked(other);
        }
        let write = next.write_radius().cast_signed();
        for dz in -write..=write {
            for dx in -write..=write {
                let other = ChunkPos::new(pos.x + dx, pos.z + dz);
                // Reserved by the group it joins: written in the same job.
                if self
                    .protos
                    .get(&other)
                    .is_some_and(|h| h.busy && (own.is_none() || h.group != own))
                {
                    return Check::Blocked(other);
                }
            }
        }
        if guard::stopped(&*self.slots.generator, next) {
            return Check::Done;
        }
        if grouped {
            self.join_group(pos, next, port);
        } else {
            self.run_step(pos, next, radius, write, port);
        }
        Check::Progress
    }

    /// Adds the holder of a chunk that a step of `of` needs but no ticket reaches.
    fn add_dependency(&mut self, of: ChunkPos, pos: ChunkPos, port: &mut impl LivePort) {
        port.add_generation_ticket(of);
        let level = port.level(pos);
        if level > MAX_LEVEL {
            return;
        }
        self.protos.insert(
            pos,
            ProtoHolder {
                level,
                ..ProtoHolder::default()
            },
        );
        self.enqueue(pos, port);
    }

    fn start_load(&mut self, pos: ChunkPos, port: &mut impl LivePort) -> Check {
        if self.in_flight >= self.settings.max_jobs {
            return Check::Full;
        }
        if self.recent_unloads.take(port.tick(), pos) {
            self.waste.reloaded += 1;
        }
        if let Some(encoding) = port.encoding(pos) {
            // A save being encoded answers the load; a full chunk goes to the world.
            let full = encoding.status == ChunkStatus::Full;
            if let Some(holder) = self.protos.get_mut(&pos) {
                holder.light_read = encoding.status >= ChunkStatus::InitializeLight;
                holder.chunk = Some(encoding);
                holder.saved.entities_stored = true;
                holder.touch(pos, port);
                holder.touch_entities(pos, port);
            }
            if full {
                self.hand_over(pos, port);
            }
            self.wake(pos, port);
            return Check::Progress;
        }
        let token = self.next_token();
        let Some(holder) = self.protos.get_mut(&pos) else {
            return Check::Done;
        };
        holder.busy = true;
        self.in_flight += 1;
        holder.loading = Some(token);
        let priority = Priority::View(holder.level);
        self.loads.insert(
            token,
            PendingLoad {
                pos,
                ..PendingLoad::default()
            },
        );
        let dimension = self.settings.save.dimension;
        self.slots.store.submit(
            token,
            vec![
                StoreOp::Get(RecordKey::chunk(dimension, pos)),
                StoreOp::Get(RecordKey::entities(dimension, pos)),
                StoreOp::Get(RecordKey::poi(dimension, pos)),
            ],
            priority,
            self.inbox_tx.clone(),
        );
        Check::Progress
    }
}
