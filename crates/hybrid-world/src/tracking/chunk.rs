//! The built-in tracker: Vanilla's `ChunkMap.TrackedEntity` and `ServerEntity` over
//! chunk-indexed nearby-player sets.
//!
//! Scaling: every viewer is registered in the cells of 4×4 chunks that overlap a square
//! around it covering the largest tracking range, updated incrementally when that set of
//! cells changes. An entity that changes section checks only the viewers registered in its
//! chunk's cell and those that see it; a viewer that changes section checks only the entities
//! in its square and those it sees. No step iterates all pairs. The per-tick cost is one pass over the entities (Vanilla's
//! `sendChanges`) plus work proportional to the section changes.

mod adopt;
mod crowd;
mod send;
mod square;
mod visible;

use std::sync::{Mutex, PoisonError};

use hybrid_base::java_int_map::JavaIntMap;
use hybrid_base::math::pack_degrees;
use hybrid_base::slot_map::SlotKey;
use hybrid_base::{ChunkPos, SectionPos, Vec3};
use hybrid_data::entity::EntityTypeId;
use rustc_hash::FxHashMap;

use super::{
    EntityTracker, EntityTrackerProvider, EntityUpdate, TrackerInput, TrackerOutput,
    TrackerSettings, Viewer, ViewerSpan,
};
use crate::entity::push_grown;
use crate::entity::{CoreColumns, EntityFlags, EntityId, EntityStore, LevelChange, NetworkId};
use crowd::Crowd;
use square::{cell_of, for_square, in_square, move_square, remove_from, remove_unordered};
use visible::is_visible;

/// `ServerEntity`: movements below this squared distance are not sent.
const MIN_MOVE_SQR: f64 = 7.629_394_5e-6_f32 as f64;
/// `ServerEntity`: ticks after which an absolute position is forced.
const TELEPORT_DELAY: i32 = 400;
/// `ServerEntity`: the position is resent at least this often (in update ticks).
const FORCE_POS_INTERVAL: i32 = 60;

/// Provides [`ChunkTracker`]s.
#[derive(Debug, Default)]
pub struct ChunkTrackerProvider;

impl EntityTrackerProvider for ChunkTrackerProvider {
    fn create(&self, settings: &TrackerSettings) -> Box<dyn EntityTracker> {
        Box::new(ChunkTracker::new(settings.clone()))
    }
}

/// What was last sent for an entity (`ServerEntity` fields).
#[derive(Debug)]
struct SyncState {
    tick_count: i32,
    teleport_delay: i32,
    base: Vec3,
    y_rot: i8,
    x_rot: i8,
    y_head_rot: i8,
    movement: Vec3,
    was_on_ground: bool,
    was_riding: bool,
    /// `SteppedInterpolationTracker.ticksSinceLastStep` of a living entity.
    since_step: i32,
}

impl SyncState {
    /// The state of an entity the tracker sees for the first time. Vanilla's `ServerEntity`
    /// starts from the position the entity was added at (`addEntity`): one added before its
    /// first tick this tick (the dragon of a fight) is still at its tick's start position.
    fn new(core: &CoreColumns, row: usize) -> SyncState {
        let rot = core.rot[row];
        SyncState {
            tick_count: 0,
            teleport_delay: 0,
            base: core.old_pos[row],
            y_rot: pack_degrees(rot.y_rot),
            x_rot: pack_degrees(rot.x_rot),
            y_head_rot: pack_degrees(core.head_rot(row)),
            movement: core.velocity[row],
            was_on_ground: core.flags[row].contains(EntityFlags::ON_GROUND),
            was_riding: false,
            since_step: -1,
        }
    }
}

/// One tracked entity.
#[derive(Debug)]
struct Tracked {
    id: EntityId,
    /// Its row in the store at the last update ([`ChunkTracker::stamp`] = `stamp`).
    row: u32,
    stamp: u32,
    network_id: NetworkId,
    kind: EntityTypeId,
    /// Section at the last update; `None` before the first.
    section: Option<SectionPos>,
    /// Chunk it is registered under in `by_chunk`.
    chunk: Option<ChunkPos>,
    /// Viewers that see it.
    seen_by: Vec<EntityId>,
    /// The slots of the viewers that see it: the pair checks of an entity that moved test
    /// one bit set instead of each viewer's.
    seen_slots: SlotSet,
    sync: SyncState,
}

/// One viewer.
#[derive(Debug)]
struct ViewerState {
    entity: EntityId,
    /// Its row in the store at this update.
    row: u32,
    /// Its position at this update.
    pos: Vec3,
    view: Viewer,
    /// Centre of the square it is registered in (`nearby`).
    square: Option<ChunkPos>,
    /// Its section at the last update (`TrackedEntity.lastSectionPos`).
    section: Option<SectionPos>,
    /// Entity indices of the entities it sees.
    viewing: SlotSet,
    present: bool,
    /// The update in which it was queued in `moved`.
    queued: u32,
    /// The last update in which the server moved it for its client (`ChunkMap.move`).
    client_moved: u32,
    /// [`EntityFlags::VIEW_FILTERED`] at this update.
    filtered: bool,
}

/// A set of entity indices as a bit set: one bit per index instead of a hashed entity id, so
/// a viewer that sees thousands of entities costs bytes, not tens of kilobytes, and a lookup
/// is one bit test.
#[derive(Debug, Default)]
struct SlotSet(Vec<u64>);

impl SlotSet {
    #[inline]
    fn contains(&self, slot: u32) -> bool {
        self.0
            .get(slot as usize / 64)
            .is_some_and(|word| word & (1 << (slot % 64)) != 0)
    }

    #[inline]
    fn insert(&mut self, slot: u32) {
        let word = slot as usize / 64;
        if self.0.len() <= word {
            self.0.resize(word + 1, 0);
        }
        self.0[word] |= 1 << (slot % 64);
    }

    /// The word of the bits `64 * index ..`.
    #[inline]
    fn word(&self, index: usize) -> u64 {
        self.0.get(index).copied().unwrap_or(0)
    }

    #[inline]
    fn remove(&mut self, slot: u32) {
        if let Some(word) = self.0.get_mut(slot as usize / 64) {
            *word &= !(1 << (slot % 64));
        }
    }

    fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.iter().zip(0u32..).flat_map(|(&word, index)| {
            let mut bits = word;
            std::iter::from_fn(move || {
                (bits != 0).then(|| {
                    let bit = bits.trailing_zeros();
                    bits &= bits - 1;
                    index * 64 + bit
                })
            })
        })
    }
}

/// No viewer slot.
const NONE: u32 = u32::MAX;

/// The dense index of an entity in the store (reused after it is removed).
#[inline]
fn index(id: EntityId) -> u32 {
    id.raw().index()
}

/// The viewer slot of `id`, if it is a viewer.
#[inline]
fn viewer_of(viewer_slot: &[u32], viewers: &[Option<ViewerState>], id: EntityId) -> Option<u32> {
    let slot = *viewer_slot.get(index(id) as usize)?;
    viewers
        .get(slot as usize)?
        .as_ref()
        .is_some_and(|state| state.entity == id)
        .then_some(slot)
}

/// The built-in `entity-tracker`. Entities and viewers are kept in vectors by dense index
/// (entity index, viewer slot), so the per-pair work of the visibility checks does no hashing.
#[derive(Debug)]
pub struct ChunkTracker {
    settings: TrackerSettings,
    /// Chebyshev radius in chunks of a viewer's registration square.
    radius: i32,
    /// Tracked entities by entity index.
    tracked: Vec<Option<Tracked>>,
    /// Entity index by network id in the slots of Vanilla's `ChunkMap.entityMap`
    /// (`Int2ObjectOpenHashMap`): its iteration order is the order the tracker walks the
    /// entities in.
    entity_map: JavaIntMap<u32>,
    /// The rows of the tracked entities in [`Self::entity_map`]'s order at this update.
    order: Vec<u32>,
    /// Viewer slot by entity index ([`NONE`] = not a viewer).
    viewer_slot: Vec<u32>,
    viewers: Vec<Option<ViewerState>>,
    free_viewers: Vec<u32>,
    /// Entity indices of the tracked entities per chunk.
    by_chunk: FxHashMap<i64, Vec<u32>>,
    /// Slots of the viewers whose square overlaps a cell of chunks ([`cell_of`]), sorted.
    nearby: FxHashMap<i64, Vec<u32>>,
    /// Number of the current update.
    stamp: u32,
    /// Crowd mode (`performance.crowd`), `None` while it is off.
    crowd: Option<Box<Crowd>>,
    // Scratch buffers, kept for their capacity.
    moved: Vec<u32>,
    candidates: Vec<u32>,
    added: Vec<EntityId>,
    gone: Vec<EntityId>,
    gone_slots: Vec<u32>,
    /// Rows of the entities that changed section (or are new) this update.
    changed: Vec<u32>,
    /// Pairs whose visibility changes through the section changes: (row, viewer slot).
    changes: Vec<(u32, u32)>,
    /// What the re-checks of the moved viewers change.
    rechecks: Vec<Recheck>,
    /// What the re-checks read of each tracked entity, by entity index: one compact record
    /// instead of the entity's [`Tracked`] and its store columns.
    lite: Vec<Lite>,
    /// Entity indices taken over since the last [`EntityTracker::pair_changes`]
    /// ([`EntityTracker::adopt`]), which re-checks their viewers.
    adopted: Vec<u32>,
}

/// What a viewer's re-check reads of one tracked entity this update ([`ChunkTracker::lite`]).
#[derive(Clone, Copy, Debug)]
struct Lite {
    /// The update it was last tracked in ([`Tracked::stamp`]).
    stamp: u32,
    id: EntityId,
    target: Target,
}

impl ChunkTracker {
    /// A tracker with the given ranges.
    pub fn new(settings: TrackerSettings) -> ChunkTracker {
        let radius = settings.max_range().div_euclid(16) + 2;
        let crowd = Crowd::new(settings.crowd()).map(Box::new);
        ChunkTracker {
            settings,
            radius,
            tracked: Vec::new(),
            entity_map: JavaIntMap::new(),
            order: Vec::new(),
            viewer_slot: Vec::new(),
            viewers: Vec::new(),
            free_viewers: Vec::new(),
            by_chunk: FxHashMap::default(),
            nearby: FxHashMap::default(),
            stamp: 0,
            crowd,
            moved: Vec::new(),
            candidates: Vec::new(),
            added: Vec::new(),
            gone: Vec::new(),
            gone_slots: Vec::new(),
            changed: Vec::new(),
            changes: Vec::new(),
            rechecks: Vec::new(),
            lite: Vec::new(),
            adopted: Vec::new(),
        }
    }

    /// Starts tracking the entities this update sees for the first time (`ChunkMap.addEntity`
    /// puts them into `entityMap`); their pairing follows as a section change.
    fn admit_new(&mut self, input: &TrackerInput<'_>, out: &mut TrackerOutput) {
        let core = input.entities.columns();
        for row in 0..core.id.len() {
            let id = core.id[row];
            let i = index(id);
            if self.tracked.len() <= i as usize {
                self.tracked.resize_with(i as usize + 1, || None);
            }
            if self.tracked[i as usize]
                .as_ref()
                .is_some_and(|t| t.id == id)
            {
                continue;
            }
            // An entity that left without a removal record: forget it like a removed one.
            if let Some(stale) = self.tracked[i as usize].take() {
                forget(
                    &stale,
                    &mut self.entity_map,
                    &mut self.by_chunk,
                    &self.viewer_slot,
                    &mut self.viewers,
                    self.crowd.as_deref_mut(),
                    out,
                );
            }
            self.entity_map.insert(core.network_id[row].0, i);
            self.tracked[i as usize] = Some(Tracked {
                id,
                row: 0,
                stamp: 0,
                network_id: core.network_id[row],
                kind: core.kind[row],
                section: None,
                chunk: None,
                seen_by: Vec::new(),
                seen_slots: SlotSet::default(),
                sync: SyncState::new(core, row),
            });
        }
    }

    /// Sends `Remove` for despawned entities and forgets them.
    fn forget_removed(&mut self, store: &EntityStore, out: &mut TrackerOutput) {
        for change in store.changes() {
            // An entity that entered and left since the last call was never tracked: nothing.
            let LevelChange::Left(removed) = change else {
                continue;
            };
            let i = index(removed.id);
            let Some(tracked) = self
                .tracked
                .get_mut(i as usize)
                .and_then(|t| t.take_if(|t| t.id == removed.id))
            else {
                continue;
            };
            forget(
                &tracked,
                &mut self.entity_map,
                &mut self.by_chunk,
                &self.viewer_slot,
                &mut self.viewers,
                self.crowd.as_deref_mut(),
                out,
            );
        }
    }

    /// Takes over the current viewers: registers squares, notes new viewers and view changes
    /// in `moved`, and drops viewers that left (without packets: their client is gone, changes
    /// dimension, which clears its entities, or got its removals through [`ChunkTracker::seen_of`]).
    fn sync_viewers(&mut self, input: &TrackerInput<'_>) {
        let core = input.entities.columns();
        for state in self.viewers.iter_mut().flatten() {
            state.present = false;
        }
        for viewer in input.viewers {
            let Some(row) = input.entities.row(viewer.entity) else {
                continue;
            };
            let chunk = core.section[row].chunk();
            let slot =
                if let Some(slot) = viewer_of(&self.viewer_slot, &self.viewers, viewer.entity) {
                    slot
                } else {
                    let state = ViewerState {
                        entity: viewer.entity,
                        row: 0,
                        pos: Vec3::ZERO,
                        view: *viewer,
                        square: None,
                        section: None,
                        viewing: SlotSet::default(),
                        present: false,
                        queued: self.stamp.wrapping_sub(1),
                        client_moved: self.stamp.wrapping_sub(1),
                        filtered: false,
                    };
                    let slot = if let Some(slot) = self.free_viewers.pop() {
                        self.viewers[slot as usize] = Some(state);
                        slot
                    } else {
                        self.viewers.push(Some(state));
                        u32::try_from(self.viewers.len() - 1).unwrap_or(NONE)
                    };
                    let i = index(viewer.entity) as usize;
                    if self.viewer_slot.len() <= i {
                        self.viewer_slot.resize(i + 1, NONE);
                    }
                    self.viewer_slot[i] = slot;
                    if let Some(crowd) = self.crowd.as_deref_mut() {
                        crowd.new_viewer(slot);
                    }
                    slot
                };
            let Some(Some(state)) = self.viewers.get_mut(slot as usize) else {
                continue;
            };
            state.row = u32::try_from(row).unwrap_or(u32::MAX);
            state.pos = core.pos[row];
            state.filtered = core.flags[row].contains(EntityFlags::VIEW_FILTERED);
            // `ChunkMap.tick`: a player that changed sections is checked against every entity
            // again (so is one whose view changed); chunks sent to it alone pair nothing.
            let section = core.section[row];
            let recheck = state.square.is_none()
                || state.section != Some(section)
                || state.view.view_center != viewer.view_center
                || state.view.view_distance != viewer.view_distance;
            state.view = *viewer;
            state.section = Some(section);
            if recheck {
                queue(&mut self.moved, state, slot, self.stamp);
            }
            state.present = true;
            if state.square != Some(chunk) {
                move_square(
                    &mut self.nearby,
                    slot,
                    state.square,
                    Some(chunk),
                    self.radius,
                );
                state.square = Some(chunk);
            }
        }
        self.gone_slots.clear();
        self.gone_slots.extend(
            self.viewers
                .iter()
                .zip(0u32..)
                .filter(|(state, _)| state.as_ref().is_some_and(|state| !state.present))
                .map(|(_, slot)| slot),
        );
        for &slot in &self.gone_slots {
            let Some(state) = self.viewers.get_mut(slot as usize).and_then(Option::take) else {
                continue;
            };
            self.free_viewers.push(slot);
            if let Some(at) = self.viewer_slot.get_mut(index(state.entity) as usize)
                && *at == slot
            {
                *at = NONE;
            }
            move_square(&mut self.nearby, slot, state.square, None, self.radius);
            for i in state.viewing.iter() {
                if let Some(Some(tracked)) = self.tracked.get_mut(i as usize) {
                    remove_unordered(&mut tracked.seen_by, state.entity);
                    tracked.seen_slots.remove(slot);
                }
            }
        }
        self.gone_slots.clear();
    }

    /// The pairs whose visibility changes through the section changes of this update
    /// ([`Self::changes`]), and through the moves of the viewers the server moved for their
    /// client: `ChunkMap.move` updates the moved player's own entity with every player
    /// (`updatePlayers`), whether or not its section changed
    /// ([`TrackerSettings::move_rechecks_viewers`]).
    fn find_section_changes(
        &mut self,
        input: &TrackerInput<'_>,
        regions: Option<&crate::regions::ThreadedRegionizer>,
    ) {
        let core = input.entities.columns();
        let ChunkTracker {
            settings,
            tracked,
            viewer_slot,
            viewers,
            nearby,
            crowd,
            changed,
            changes,
            order,
            stamp,
            ..
        } = self;
        let stamp = *stamp;
        // The visibility checks of the section changes read only the last update's pairs and
        // this update's positions, so they run first, in parallel; the loop below applies the
        // pairs that change in Vanilla's order.
        changed.clear();
        changed.extend(order.iter().filter_map(|&row| {
            let row = row as usize;
            let id = core.id[row];
            let same = tracked
                .get(index(id) as usize)
                .and_then(Option::as_ref)
                .is_some_and(|t| t.id == id && t.section == Some(core.section[row]));
            let moved = settings.move_rechecks_viewers()
                && !input.moved_viewers.is_empty()
                && viewer_of(viewer_slot, viewers, id)
                    .and_then(|slot| viewers.get(slot as usize)?.as_ref())
                    .is_some_and(|state| state.client_moved == stamp);
            (!same || moved).then(|| u32::try_from(row).unwrap_or(u32::MAX))
        }));
        changes.clear();
        {
            let (tracked, viewers, nearby, crowd) =
                (&*tracked, &*viewers, &*nearby, crowd.as_deref());
            let check = |rows: &[u32], out: &mut Vec<(u32, u32)>| {
                let mut near_set = SlotSet::default();
                let mut candidates = Vec::new();
                for &row in rows {
                    section_changes(
                        input,
                        settings,
                        tracked,
                        viewers,
                        nearby,
                        crowd,
                        row as usize,
                        &mut near_set,
                        &mut candidates,
                        out,
                    );
                }
            };
            if let Some(regions) = regions.filter(|r| r.region_count() > 1) {
                // Entity rows include players. Route changes directly to the current
                // destination, even after a teleport or a split of the old region.
                transfer_checks(
                    input.fork,
                    changed,
                    |row| regions.owner(core.section[row as usize].chunk()),
                    changes,
                    check,
                );
            } else {
                map_parts(
                    input,
                    changed.len() * viewers.len(),
                    changed,
                    changes,
                    check,
                );
            }
        }
    }
}

/// Queues a viewer in `moved` once per update.
#[inline]
fn queue(moved: &mut Vec<u32>, state: &mut ViewerState, slot: u32, stamp: u32) {
    if state.queued != stamp {
        state.queued = stamp;
        moved.push(slot);
    }
}

/// Forgets a tracked entity and sends `Remove` to its viewers.
/// The rows of the tracked entities in the iteration order of `entity_map` (Vanilla's
/// `ChunkMap.entityMap`).
fn fill_order(
    entity_map: &JavaIntMap<u32>,
    tracked: &[Option<Tracked>],
    input: &TrackerInput<'_>,
    order: &mut Vec<u32>,
) {
    let core = input.entities.columns();
    order.clear();
    order.extend(entity_map.iter().filter_map(|(_, i)| {
        let id = tracked.get(i as usize)?.as_ref()?.id;
        let row = input.entities.row(id)?;
        (core.id.get(row) == Some(&id)).then(|| u32::try_from(row).unwrap_or(u32::MAX))
    }));
}

fn forget(
    tracked: &Tracked,
    entity_map: &mut JavaIntMap<u32>,
    by_chunk: &mut FxHashMap<i64, Vec<u32>>,
    viewer_slot: &[u32],
    viewers: &mut [Option<ViewerState>],
    mut crowd: Option<&mut Crowd>,
    out: &mut TrackerOutput,
) {
    let i = index(tracked.id);
    if entity_map.get(tracked.network_id.0) == Some(i) {
        entity_map.remove(tracked.network_id.0);
    }
    if let Some(chunk) = tracked.chunk {
        remove_from(by_chunk, chunk.as_long(), i);
    }
    for &viewer in &tracked.seen_by {
        if let Some(slot) = viewer_of(viewer_slot, viewers, viewer)
            && let Some(Some(state)) = viewers.get_mut(slot as usize)
        {
            state.viewing.remove(i);
            if let Some(crowd) = crowd.as_deref_mut() {
                crowd.pair_changed(i, slot, tracked.kind, false);
            }
        }
    }
    let span = out.push_viewers(tracked.seen_by.iter().copied());
    out.push(tracked.id, tracked.network_id, EntityUpdate::Remove, span);
}

impl EntityTracker for ChunkTracker {
    fn release_memory(&mut self) {
        while matches!(self.tracked.last(), Some(None)) {
            self.tracked.pop();
        }
        self.tracked.shrink_to_fit();
        while self.viewer_slot.last() == Some(&NONE) {
            self.viewer_slot.pop();
        }
        self.viewer_slot.shrink_to_fit();
        self.viewers.shrink_to_fit();
        self.free_viewers.shrink_to_fit();
        self.by_chunk.shrink_to_fit();
        self.nearby.shrink_to_fit();
        self.moved = Vec::new();
        self.candidates = Vec::new();
        self.added = Vec::new();
        self.gone = Vec::new();
        self.gone_slots = Vec::new();
        self.changed = Vec::new();
        self.changes = Vec::new();
        self.lite = Vec::new();
        self.adopted = Vec::new();
    }

    fn seen_by(&self, entity: EntityId) -> &[EntityId] {
        self.tracked
            .get(index(entity) as usize)
            .and_then(Option::as_ref)
            .filter(|t| t.id == entity)
            .map_or(&[], |t| &t.seen_by)
    }

    fn pairs_at_once(&self) -> bool {
        true
    }

    fn adopt(
        &mut self,
        input: &TrackerInput<'_>,
        pairing: (EntityId, &[EntityId], &EntityUpdate),
        out: &mut TrackerOutput,
    ) {
        self.adopt_entity(input, pairing, out);
    }

    fn tracked_count(&self) -> Option<usize> {
        Some(self.entity_map.len())
    }

    fn tracks(&self, entity: EntityId) -> bool {
        self.tracked
            .get(index(entity) as usize)
            .and_then(Option::as_ref)
            .is_some_and(|t| t.id == entity)
    }

    fn range(&self, kind: EntityTypeId) -> i32 {
        self.settings.range(kind)
    }

    fn seen_of(&self, viewer: EntityId, out: &mut Vec<NetworkId>) {
        let Some(slot) = viewer_of(&self.viewer_slot, &self.viewers, viewer) else {
            return;
        };
        let Some(Some(state)) = self.viewers.get(slot as usize) else {
            return;
        };
        // In the order of `entityMap`, which `removePlayer` walks.
        out.extend(
            self.entity_map
                .iter()
                .filter(|&(_, i)| state.viewing.contains(i))
                .filter_map(|(_, i)| self.tracked.get(i as usize).and_then(Option::as_ref))
                .map(|t| t.network_id),
        );
    }

    fn send_changes(&mut self, input: &TrackerInput<'_>, out: &mut TrackerOutput) {
        let core = input.entities.columns();
        let scale = input.update_scale;
        fill_order(&self.entity_map, &self.tracked, input, &mut self.order);
        let ChunkTracker {
            tracked,
            viewer_slot,
            viewers,
            crowd,
            order,
            ..
        } = self;
        // `ChunkMap.sendEntityChanges` walks `entityMap`.
        for &row in order.iter() {
            let row = row as usize;
            let id = core.id[row];
            let Some(Some(entry)) = tracked.get_mut(index(id) as usize) else {
                continue;
            };
            if entry.id != id {
                continue;
            }
            entry.row = u32::try_from(row).unwrap_or(u32::MAX);
            let is_viewer = viewer_of(viewer_slot, viewers, id).is_some();
            match crowd.as_deref_mut().filter(|c| c.tiers(entry.kind)) {
                None => send::send_changes(entry, None, core, row, is_viewer, scale, out),
                Some(crowd) => {
                    let far_due = crowd.far_due(entry.sync.tick_count, scale);
                    if far_due || sends(entry, core, row, scale) {
                        crowd.split(entry, core, row, viewers, far_due);
                    } else {
                        crowd.clear_tiers();
                    }
                    send::send_changes(entry, Some(&crowd.near), core, row, is_viewer, scale, out);
                    crowd.send_far(entry, core, row, out);
                }
            }
        }
    }

    fn pair_changes(&mut self, input: &TrackerInput<'_>, out: &mut TrackerOutput) {
        let core = input.entities.columns();
        self.forget_removed(input.entities, out);
        // The viewers where they are now; their sections and views stay as the last update
        // saw them, for its re-checks.
        for state in self.viewers.iter_mut().flatten() {
            state.present = false;
        }
        for viewer in input.viewers {
            if let Some(row) = input.entities.row(viewer.entity)
                && let Some(slot) = viewer_of(&self.viewer_slot, &self.viewers, viewer.entity)
                && let Some(Some(state)) = self.viewers.get_mut(slot as usize)
            {
                state.row = u32::try_from(row).unwrap_or(u32::MAX);
                state.pos = core.pos[row];
                state.filtered = core.flags[row].contains(EntityFlags::VIEW_FILTERED);
                state.present = true;
            }
        }
        let ChunkTracker {
            settings,
            tracked,
            viewer_slot,
            viewers,
            by_chunk,
            nearby,
            stamp,
            crowd,
            candidates,
            added,
            gone,
            entity_map,
            adopted,
            ..
        } = self;
        let mut pairing = Pairing {
            input,
            settings,
            viewers,
            crowd: crowd.as_deref_mut(),
            added,
            gone,
        };
        // The entities added since the last call, in the order they entered; one that left
        // again has no row.
        for change in input.entities.changes() {
            let &LevelChange::Entered(id) = change else {
                continue;
            };
            let Some(row) = input.entities.row(id) else {
                continue;
            };
            let i = index(id);
            if tracked.len() <= i as usize {
                tracked.resize_with(i as usize + 1, || None);
            }
            let slot = &mut tracked[i as usize];
            let chunk = core.section[row].chunk();
            if slot.as_ref().is_some_and(|t| t.id == id) {
                // Paired at once by the world ([`EntityTracker::adopt`]): its viewers are
                // checked like a new entity's.
                if !adopted.contains(&i) {
                    continue;
                }
            } else {
                if let Some(stale) = slot.take() {
                    let crowd = pairing.crowd.as_deref_mut();
                    forget(
                        &stale,
                        entity_map,
                        by_chunk,
                        viewer_slot,
                        pairing.viewers,
                        crowd,
                        out,
                    );
                }
                by_chunk.entry(chunk.as_long()).or_default().push(i);
                entity_map.insert(core.network_id[row].0, i);
                *slot = Some(Tracked {
                    id,
                    row: u32::try_from(row).unwrap_or(u32::MAX),
                    stamp: *stamp,
                    network_id: core.network_id[row],
                    kind: core.kind[row],
                    section: Some(core.section[row]),
                    chunk: Some(chunk),
                    seen_by: Vec::new(),
                    seen_slots: SlotSet::default(),
                    sync: SyncState::new(core, row),
                });
            }
            let Some(entry) = slot.as_mut() else {
                continue;
            };
            candidates.clear();
            if let Some(list) = nearby.get(&cell_of(chunk)) {
                let viewers = &*pairing.viewers;
                candidates.extend(list.iter().copied().filter(|&slot| {
                    viewers
                        .get(slot as usize)
                        .and_then(Option::as_ref)
                        .is_some_and(|state| state.present)
                }));
            }
            if !candidates.is_empty() {
                pairing.update(entry, row, candidates, out);
            }
        }
        adopted.clear();
    }

    fn update(&mut self, input: &TrackerInput<'_>, out: &mut TrackerOutput) {
        self.update_regions(input, out, None);
    }

    fn update_regions(
        &mut self,
        input: &TrackerInput<'_>,
        out: &mut TrackerOutput,
        regions: Option<&crate::regions::ThreadedRegionizer>,
    ) {
        let store = input.entities;
        let core = input.entities.columns();
        self.stamp = self.stamp.wrapping_add(1);
        self.moved.clear();
        self.forget_removed(store, out);
        self.sync_viewers(input);
        // Viewers the server moved for their client: check them again.
        for &viewer in input.moved_viewers {
            if let Some(slot) = viewer_of(&self.viewer_slot, &self.viewers, viewer)
                && let Some(Some(state)) = self.viewers.get_mut(slot as usize)
            {
                state.client_moved = self.stamp;
                queue(&mut self.moved, state, slot, self.stamp);
            }
        }
        self.admit_new(input, out);
        fill_order(&self.entity_map, &self.tracked, input, &mut self.order);
        self.find_section_changes(input, regions);

        let ChunkTracker {
            settings,
            radius,
            tracked,
            viewer_slot,
            viewers,
            by_chunk,
            stamp,
            crowd,
            moved,
            candidates,
            added,
            gone,
            changes,
            rechecks,
            lite,
            entity_map,
            order,
            ..
        } = self;
        let radius = *radius;
        let stamp = *stamp;

        let mut next_change = 0;

        let mut pairing = Pairing {
            input,
            settings,
            viewers,
            crowd: crowd.as_deref_mut(),
            added,
            gone,
        };

        // `ChunkMap.tick`: section changes update the entity's viewers (`sendChanges` runs
        // after the entities ticked, in `send_changes`), in the order of `entityMap`.
        for &row in order.iter() {
            let row = row as usize;
            let id = core.id[row];
            let section = core.section[row];
            let i = index(id);
            if tracked.len() <= i as usize {
                tracked.resize_with(i as usize + 1, || None);
            }
            let slot = &mut tracked[i as usize];
            // An entity that left without a removal record: forget it like a removed one.
            if let Some(stale) = slot.take_if(|t| t.id != id) {
                forget(
                    &stale,
                    entity_map,
                    by_chunk,
                    viewer_slot,
                    pairing.viewers,
                    pairing.crowd.as_deref_mut(),
                    out,
                );
            }
            let entry = slot.get_or_insert_with(|| Tracked {
                id,
                row: 0,
                stamp: 0,
                network_id: core.network_id[row],
                kind: core.kind[row],
                section: None,
                chunk: None,
                seen_by: Vec::new(),
                seen_slots: SlotSet::default(),
                sync: SyncState::new(core, row),
            });
            entry.row = u32::try_from(row).unwrap_or(u32::MAX);
            entry.stamp = stamp;
            let own_slot = viewer_of(viewer_slot, pairing.viewers, id);
            let section_changed = entry.section != Some(section);
            if section_changed {
                let chunk = section.chunk();
                if entry.chunk != Some(chunk) {
                    if let Some(old) = entry.chunk {
                        remove_from(by_chunk, old.as_long(), i);
                    }
                    by_chunk.entry(chunk.as_long()).or_default().push(i);
                    entry.chunk = Some(chunk);
                }
                entry.section = Some(section);
            }
            // The pairs of a section change or of a moved viewer's own entity.
            candidates.clear();
            let row32 = u32::try_from(row).unwrap_or(u32::MAX);
            while let Some(&(r, slot)) = changes.get(next_change)
                && r == row32
            {
                candidates.push(slot);
                next_change += 1;
            }
            if !candidates.is_empty() {
                pairing.update(entry, row, candidates, out);
            }
            if section_changed
                && let Some(slot) = own_slot
                && let Some(Some(state)) = pairing.viewers.get_mut(slot as usize)
            {
                queue(moved, state, slot, stamp);
            }
        }

        // Viewers whose count of visible players left the band around the cap.
        if let Some(crowd) = pairing.crowd.as_deref_mut() {
            crowd.take_rechecks(|slot| {
                if let Some(Some(state)) = pairing.viewers.get_mut(slot as usize) {
                    queue(moved, state, slot, stamp);
                }
            });
        }

        // Viewers that moved to another section (or joined) re-check what they can see: the
        // checks in parallel (each reads its own viewer's pairs), the changes in their order.
        rechecks.clear();
        if !moved.is_empty() {
            fill_lite(lite, input, settings, stamp);
        }
        let view = RecheckView {
            tracked: &*tracked,
            viewers: &*pairing.viewers,
            by_chunk: &*by_chunk,
            lite: &*lite,
            crowd: pairing.crowd.as_deref(),
            radius,
            stamp,
        };
        collect_rechecks(input, view, moved, rechecks);
        apply_rechecks(rechecks, tracked, &mut pairing, out);
    }
}

/// The records the re-checks read, by entity index, in one pass over the rows.
fn fill_lite(
    lite: &mut Vec<Lite>,
    input: &TrackerInput<'_>,
    settings: &TrackerSettings,
    stamp: u32,
) {
    let core = input.entities.columns();
    for row in 0..core.id.len() {
        let id = core.id[row];
        let i = index(id) as usize;
        let entry = Lite {
            stamp,
            id,
            target: Target::new(input, settings, row),
        };
        if lite.len() <= i {
            // Indices without an entity this update: an older stamp.
            let stale = Lite {
                stamp: stamp.wrapping_sub(1),
                ..entry
            };
            lite.resize(i + 1, stale);
        }
        lite[i] = entry;
    }
}

/// What the re-checks of the moved viewers read ([`viewer_changes`]).
#[derive(Clone, Copy)]
struct RecheckView<'a> {
    tracked: &'a [Option<Tracked>],
    viewers: &'a [Option<ViewerState>],
    by_chunk: &'a FxHashMap<i64, Vec<u32>>,
    lite: &'a [Lite],
    crowd: Option<&'a Crowd>,
    radius: i32,
    stamp: u32,
}

/// The re-checks of the viewers in `moved`, in parallel (each reads its own viewer's pairs).
fn collect_rechecks(
    input: &TrackerInput<'_>,
    view: RecheckView<'_>,
    moved: &[u32],
    rechecks: &mut Vec<Recheck>,
) {
    let RecheckView {
        tracked,
        viewers,
        by_chunk,
        lite,
        crowd,
        radius,
        stamp,
    } = view;
    let entities = input.entities.columns().id.len();
    map_parts(
        input,
        moved.len() * entities,
        moved,
        rechecks,
        |slots, out| {
            let mut candidates = Vec::new();
            let mut distances = Vec::new();
            for &slot in slots {
                if let Some(Some(state)) = viewers.get(slot as usize) {
                    viewer_changes(
                        input,
                        tracked,
                        by_chunk,
                        lite,
                        crowd,
                        radius,
                        stamp,
                        state,
                        slot,
                        &mut candidates,
                        &mut distances,
                        out,
                    );
                }
            }
        },
    );
}

/// Applies the changes of the re-checks in their order.
fn apply_rechecks(
    rechecks: &[Recheck],
    tracked: &mut [Option<Tracked>],
    pairing: &mut Pairing<'_, '_>,
    out: &mut TrackerOutput,
) {
    for &recheck in rechecks {
        match recheck {
            Recheck::Range(viewer, range_sqr) => {
                if let Some(crowd) = pairing.crowd.as_deref_mut() {
                    crowd.set_range(viewer, range_sqr);
                }
            }
            Recheck::Pair(viewer, i) => {
                let Some(Some(entry)) = tracked.get_mut(i as usize) else {
                    continue;
                };
                let row = entry.row as usize;
                pairing.update_one(entry, row, viewer, out);
            }
        }
    }
}

/// Queue section changes at the barrier, once per destination. A transfer carries
/// only a row borrowed for this update. The store retains ownership of the entity
/// and its connection. Unloaded destinations stay on the world thread.
fn transfer_checks(
    fork: &super::Fork<'_>,
    rows: &[u32],
    destination: impl Fn(u32) -> Option<crate::regions::RegionId>,
    out: &mut Vec<(u32, u32)>,
    check: impl Fn(&[u32], &mut Vec<(u32, u32)>) + Sync,
) {
    let mut queues = FxHashMap::<_, Vec<u32>>::default();
    let mut local = Vec::new();
    for &row in rows {
        if let Some(owner) = destination(row) {
            queues.entry(owner).or_default().push(row);
        } else {
            local.push(row);
        }
    }
    let jobs: Vec<_> = queues
        .into_values()
        .map(|queue| (queue, Mutex::new(Vec::new())))
        .collect();
    fork(jobs.len(), &|i| {
        let (queue, reply) = &jobs[i];
        let mut changes = Vec::new();
        check(queue, &mut changes);
        *reply.lock().unwrap_or_else(PoisonError::into_inner) = changes;
    });
    // Scatter by row, then drain in the original entity order. Viewer order
    // within a row is preserved, including removals at the source.
    let mut by_row = FxHashMap::<_, Vec<_>>::default();
    let mut changes = Vec::new();
    check(&local, &mut changes);
    for (row, slot) in changes.into_iter().chain(
        jobs.into_iter()
            .flat_map(|(_, reply)| reply.into_inner().unwrap_or_else(PoisonError::into_inner)),
    ) {
        by_row.entry(row).or_default().push((row, slot));
    }
    for row in rows {
        if let Some(mut pairs) = by_row.remove(row) {
            out.append(&mut pairs);
        }
    }
}

/// Pairs per part below which a parallel visibility check is not worth a thread.
const PAIRS_PER_PART: usize = if cfg!(test) { 1 } else { 16 * 1024 };

/// Runs `job` over contiguous parts of `items` (about `work` pair checks in all) on
/// [`TrackerInput::fork`] and appends what the parts produced to `out` in the order of
/// `items`; inline when the work is small or there is one thread.
fn map_parts<T: Sync, R: Send>(
    input: &TrackerInput<'_>,
    work: usize,
    items: &[T],
    out: &mut Vec<R>,
    job: impl Fn(&[T], &mut Vec<R>) + Sync,
) {
    // More parts than threads, so uneven parts balance out.
    let parts = if input.threads > 1 {
        (input.threads * 2)
            .min(work / PAIRS_PER_PART)
            .min(items.len())
            .max(1)
    } else {
        1
    };
    if parts == 1 {
        job(items, out);
        return;
    }
    let per = items.len().div_ceil(parts);
    let slots: Vec<Mutex<Vec<R>>> = (0..parts).map(|_| Mutex::new(Vec::new())).collect();
    (input.fork)(parts, &|p| {
        let part = items
            .get(p * per..((p + 1) * per).min(items.len()))
            .unwrap_or(&[]);
        let mut local = Vec::new();
        job(part, &mut local);
        if let Some(slot) = slots.get(p) {
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = local;
        }
    });
    for slot in slots {
        out.append(&mut slot.into_inner().unwrap_or_else(PoisonError::into_inner));
    }
}

/// The viewers whose pairing with the entity in `row` changes because it changed section
/// (or is new): those registered near its chunk and those that see it. Appends
/// `(row, slot)` in Vanilla's candidate order. Reads only.
#[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
fn section_changes(
    input: &TrackerInput<'_>,
    settings: &TrackerSettings,
    tracked: &[Option<Tracked>],
    viewers: &[Option<ViewerState>],
    nearby: &FxHashMap<i64, Vec<u32>>,
    crowd: Option<&Crowd>,
    row: usize,
    near_set: &mut SlotSet,
    candidates: &mut Vec<u32>,
    out: &mut Vec<(u32, u32)>,
) {
    let core = input.entities.columns();
    let id = core.id[row];
    let chunk = core.section[row].chunk();
    let seen = tracked
        .get(index(id) as usize)
        .and_then(Option::as_ref)
        .filter(|t| t.id == id)
        .map(|t| &t.seen_slots);
    candidates.clear();
    if let Some(list) = nearby.get(&cell_of(chunk)) {
        candidates.extend_from_slice(list);
    }
    // Viewers that see it but are no longer registered near its chunk.
    if let Some(seen) = seen {
        let near = candidates.len();
        for &slot in candidates.iter() {
            near_set.insert(slot);
        }
        for (index, &word) in (0u32..).zip(&seen.0) {
            let mut bits = word & !near_set.word(index as usize);
            while bits != 0 {
                candidates.push(index * 64 + bits.trailing_zeros());
                bits &= bits - 1;
            }
        }
        for &slot in &candidates[..near] {
            near_set.remove(slot);
        }
    }
    let target = Target::new(input, settings, row);
    let row = u32::try_from(row).unwrap_or(u32::MAX);
    for &slot in candidates.iter() {
        let Some(Some(state)) = viewers.get(slot as usize) else {
            continue;
        };
        if state.entity == id {
            continue;
        }
        let was = seen.is_some_and(|s| s.contains(slot));
        let visible = crowd
            .is_none_or(|crowd| crowd.sees(slot, state.pos, target.kind, target.pos))
            && is_visible(input, &target, state);
        if visible != was {
            out.push((row, slot));
        }
    }
}

/// What the re-check of a moved viewer changes.
#[derive(Clone, Copy, Debug)]
enum Recheck {
    /// The viewer in this slot gets this squared cap radius (crowd mode).
    Range(u32, f64),
    /// The pair of the viewer in this slot and the entity with this index changes.
    Pair(u32, u32),
}

/// The entities whose pairing with the viewer in `slot` changes because it moved: those in
/// its square and those it sees. Appends the viewer's new cap radius (crowd mode), then its
/// changing pairs in Vanilla's candidate order. Reads only.
#[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
fn viewer_changes(
    input: &TrackerInput<'_>,
    tracked: &[Option<Tracked>],
    by_chunk: &FxHashMap<i64, Vec<u32>>,
    lite: &[Lite],
    crowd: Option<&Crowd>,
    radius: i32,
    stamp: u32,
    state: &ViewerState,
    slot: u32,
    candidates: &mut Vec<u32>,
    distances: &mut Vec<f64>,
    out: &mut Vec<Recheck>,
) {
    let Some(square) = state.square else {
        return;
    };
    candidates.clear();
    for_square(square, radius, |chunk| {
        if let Some(list) = by_chunk.get(&chunk.as_long()) {
            candidates.extend_from_slice(list);
        }
    });
    candidates.extend(state.viewing.iter().filter(|&i| {
        tracked
            .get(i as usize)
            .and_then(Option::as_ref)
            .and_then(|t| t.chunk)
            .is_none_or(|chunk| !in_square(square, radius, chunk))
    }));
    let core = input.entities.columns();
    let range_sqr =
        crowd.and_then(|c| c.fit_range(state, candidates, tracked, core, stamp, distances));
    if let Some(range_sqr) = range_sqr {
        out.push(Recheck::Range(slot, range_sqr));
    }
    for &i in candidates.iter() {
        // The tracked entity's record of this update ([`Lite`]); an entity not tracked in
        // this update has an older stamp.
        let Some(entry) = lite.get(i as usize) else {
            continue;
        };
        if entry.stamp != stamp || state.entity == entry.id {
            continue;
        }
        let target = &entry.target;
        let visible = range_sqr
            .is_none_or(|r| crowd::within(r, state.pos, target.kind, target.pos))
            && is_visible(input, target, state);
        if visible != state.viewing.contains(i) {
            out.push(Recheck::Pair(slot, i));
        }
    }
}

/// Visibility changes between entities and viewers (`TrackedEntity.updatePlayer`).
struct Pairing<'a, 'i> {
    input: &'a TrackerInput<'i>,
    settings: &'a TrackerSettings,
    viewers: &'a mut Vec<Option<ViewerState>>,
    crowd: Option<&'a mut Crowd>,
    added: &'a mut Vec<EntityId>,
    gone: &'a mut Vec<EntityId>,
}

impl Pairing<'_, '_> {
    /// [`Self::update`] for one viewer: tests the viewer's own bit set, which stays in cache
    /// while one viewer checks many entities.
    fn update_one(&mut self, entry: &mut Tracked, row: usize, slot: u32, out: &mut TrackerOutput) {
        let Some(Some(state)) = self.viewers.get(slot as usize) else {
            return;
        };
        if state.entity == entry.id {
            return;
        }
        let target = Target::new(self.input, self.settings, row);
        let visible = self
            .crowd
            .as_deref()
            .is_none_or(|crowd| crowd.sees(slot, state.pos, target.kind, target.pos))
            && is_visible(self.input, &target, state);
        if visible != state.viewing.contains(index(entry.id)) {
            self.update(entry, row, &[slot], out);
        }
    }

    /// Re-checks the viewers in the slots `candidates` and emits `Remove` and `Spawn`.
    fn update(
        &mut self,
        entry: &mut Tracked,
        row: usize,
        candidates: &[u32],
        out: &mut TrackerOutput,
    ) {
        self.added.clear();
        self.gone.clear();
        let id = entry.id;
        let i = index(id);
        let target = Target::new(self.input, self.settings, row);
        for &slot in candidates {
            let Some(Some(state)) = self.viewers.get_mut(slot as usize) else {
                continue;
            };
            if state.entity == id {
                continue;
            }
            let visible = self
                .crowd
                .as_deref()
                .is_none_or(|crowd| crowd.sees(slot, state.pos, target.kind, target.pos))
                && is_visible(self.input, &target, state);
            let seen = entry.seen_slots.contains(slot);
            if visible == seen {
                continue;
            }
            if visible {
                state.viewing.insert(i);
                entry.seen_slots.insert(slot);
                push_grown(&mut entry.seen_by, state.entity);
                self.added.push(state.entity);
            } else {
                state.viewing.remove(i);
                entry.seen_slots.remove(slot);
                remove_unordered(&mut entry.seen_by, state.entity);
                self.gone.push(state.entity);
            }
            if let Some(crowd) = self.crowd.as_deref_mut() {
                crowd.pair_changed(i, slot, entry.kind, visible);
            }
        }
        if !self.gone.is_empty() {
            let span = out.push_viewers(self.gone.iter().copied());
            out.push(id, entry.network_id, EntityUpdate::Remove, span);
        }
        if !self.added.is_empty() {
            let core = self.input.entities.columns();
            let sync = &entry.sync;
            let spawn = EntityUpdate::Spawn {
                kind: entry.kind,
                uuid: core.uuid[row],
                pos: sync.base,
                velocity: sync.movement,
                y_rot: sync.y_rot,
                x_rot: sync.x_rot,
                y_head_rot: sync.y_head_rot,
            };
            let span = out.push_viewers(self.added.iter().copied());
            out.push(id, entry.network_id, spawn, span);
        }
    }
}

/// What the visibility checks of one entity read.
#[derive(Clone, Copy, Debug)]
struct Target {
    /// Its row in the store at this update.
    row: usize,
    kind: EntityTypeId,
    pos: Vec3,
    /// Tracking range in blocks.
    range: f64,
    chunk: ChunkPos,
    flags: EntityFlags,
}

impl Target {
    #[inline]
    fn new(input: &TrackerInput<'_>, settings: &TrackerSettings, row: usize) -> Target {
        let core = input.entities.columns();
        Target {
            row,
            kind: core.kind[row],
            pos: core.pos[row],
            range: f64::from(settings.range(core.kind[row])),
            chunk: core.section[row].chunk(),
            flags: core.flags[row],
        }
    }
}

/// Lazily stored viewer lists of one entity for one tick; the entity's own viewers are shared
/// with the tracker ([`TrackerOutput::seen_by_span`]).
#[derive(Default)]
struct Spans {
    moves: Option<ViewerSpan>,
    with_self: Option<ViewerSpan>,
}

impl Spans {
    /// The viewers of movement: all viewers, or in crowd mode the near tier (`movers`).
    fn moves(
        &mut self,
        out: &mut TrackerOutput,
        seen_by: &[EntityId],
        movers: Option<&[EntityId]>,
    ) -> ViewerSpan {
        match movers {
            None => TrackerOutput::seen_by_span(seen_by),
            Some(movers) => *self
                .moves
                .get_or_insert_with(|| out.push_viewer_list(movers, None)),
        }
    }

    /// `broadcastAndSend`: the viewers and, for players, the entity itself.
    fn with_self(
        &mut self,
        out: &mut TrackerOutput,
        seen_by: &[EntityId],
        id: EntityId,
        is_viewer: bool,
    ) -> ViewerSpan {
        if !is_viewer {
            return TrackerOutput::seen_by_span(seen_by);
        }
        *self
            .with_self
            .get_or_insert_with(|| out.push_viewer_list(seen_by, Some(id)))
    }
}

/// Whether [`send_changes`] sends movement or data of the entity this tick.
#[inline]
fn sends(entry: &Tracked, core: &CoreColumns, row: usize, update_scale: i32) -> bool {
    let flags = core.flags[row];
    let interval = entry
        .kind
        .info()
        .update_interval
        .max(1)
        .saturating_mul(update_scale.max(1));
    entry.sync.tick_count.wrapping_rem(interval) == 0
        || flags.contains(EntityFlags::HAS_IMPULSE)
        || flags.contains(EntityFlags::DATA_DIRTY)
}

#[cfg(test)]
mod tests;
