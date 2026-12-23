//! The entity store: the core columns, a locator from id to row, the tick order, the section
//! index and the UUID index.

use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::{Aabb, Vec3};

use super::locator::Locator;
use super::sections::Subset;
use super::tick_order::{self, TickCursor, TickOrder};
use super::{
    CoreColumns, Dimensions, EntityFlags, EntityId, EntityMut, EntityRef, LevelChange, NO_SEQ,
    NewEntity, Pose, Removed, SectionIndex, class_of, section_of,
};
use crate::entity::KindSet;
use hybrid_data::entity::EntityTypeId;

/// Where an entity's data is: its row in the core columns, and its kind with its row in the
/// kind store (copies of the core columns, so a lookup by id needs no column read).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Loc {
    /// The row in the core columns.
    pub row: u32,
    /// The row in the kind store (as [`CoreColumns::kind_row`]).
    pub kind_row: u32,
    /// The kind.
    pub kind: EntityTypeId,
}

/// The entities of one world.
///
/// Positions and sections change only through [`EntityMut::set_pos`] and spawn/despawn, which
/// keep the [`SectionIndex`] and its member marks for the journal cut up to date; the columns
/// cannot be written from outside:
///
/// ```compile_fail
/// let mut store = hybrid_world::entity::EntityStore::new();
/// store.core.pos.push(hybrid_base::Vec3::ZERO);
/// ```
#[derive(Debug, Default)]
pub struct EntityStore {
    pub(super) rows: Locator,
    pub(super) core: CoreColumns,
    /// Slot in the tick order per row, [`tick_order::NONE`] while not ticking.
    pub(super) order_slot: Vec<u32>,
    pub(super) sections: SectionIndex,
    /// Entities added and removed since the last [`EntityStore::clear_changes`].
    pub(super) changes: Vec<LevelChange>,
    /// Chunks whose entities tick (Vanilla's `Visibility.TICKING`), set by the world: only
    /// entities in these chunks are in the tick order.
    pub(super) ticking_chunks: FxHashSet<(i32, i32)>,
    /// UUID → entity (`EntityLookup.byUuid`). With duplicate UUIDs it names one of them.
    pub(super) by_uuid: FxHashMap<u128, EntityId>,
    /// Entities whose UUID another live entity had when they were added (not in `by_uuid`).
    pub(super) duplicate_uuids: usize,
    /// The removed mob still holding its row until its tick returns.
    detached: Option<EntityId>,
    /// The next `tick_seq`.
    pub(super) next_seq: u64,
    /// The tick order.
    pub(super) tick_order: TickOrder,
    /// Grows with every entity added or removed ([`EntityStore::members_seq`]).
    members_seq: u64,
    /// Synched data items set since the last [`EntityStore::clear_forced_data`] by entity, as a
    /// bit per item index: sent with the next update also when their value is back to the one
    /// sent last (Vanilla's dirty items: `set` with a change or `forceDirty`).
    pub(super) forced_data: FxHashMap<EntityId, u64>,
}

impl EntityStore {
    /// An empty store.
    pub fn new() -> EntityStore {
        EntityStore::default()
    }

    /// Gives back the room of removed entities (for a world nobody plays in).
    pub fn shrink_to_fit(&mut self) {
        self.core.shrink_to_fit();
        self.order_slot.shrink_to_fit();
        self.sections.shrink_to_fit();
        self.tick_order.shrink_to_fit();
        self.rows.shrink_to_fit();
        self.changes.shrink_to_fit();
        self.ticking_chunks.shrink_to_fit();
        self.by_uuid.shrink_to_fit();
        self.forced_data.shrink_to_fit();
    }

    /// The synched data items of `id` set since the data was last sent, as a bit per item
    /// index ([`EntityMut::force_data_item`]).
    #[inline]
    pub fn forced_data(&self, id: EntityId) -> u64 {
        if self.forced_data.is_empty() {
            return 0;
        }
        self.forced_data.get(&id).copied().unwrap_or(0)
    }

    /// Forgets the forced items; called after the data updates were encoded.
    pub fn clear_forced_data(&mut self) {
        self.forced_data.clear();
    }

    /// Number of entities.
    #[inline]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the store is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Whether `id` refers to a live entity.
    #[inline]
    pub fn contains(&self, id: EntityId) -> bool {
        self.loc(id).is_some()
    }

    /// Where `id` lives.
    #[inline]
    pub fn loc(&self, id: EntityId) -> Option<Loc> {
        self.rows.get(id)
    }

    /// The core columns, for sweeps. Change entities through [`Self::get_mut`].
    #[inline]
    pub fn columns(&self) -> &CoreColumns {
        &self.core
    }

    /// The row of `id` in [`Self::columns`].
    #[inline]
    pub fn row(&self, id: EntityId) -> Option<usize> {
        Some(self.loc(id)?.row as usize)
    }

    /// The ids of all entities in row order: the order the rows were added in, a removal
    /// moving the last row into its place.
    pub fn ids(&self) -> impl DoubleEndedIterator<Item = EntityId> + '_ {
        self.core.id.iter().copied()
    }

    /// The entity in the last row ([`Self::ids`]).
    pub fn last_row(&self) -> Option<EntityId> {
        self.core.id.last().copied()
    }

    /// The entity with `uuid` in the last row that has it ([`Self::ids`]).
    pub fn last_with_uuid(&self, uuid: u128) -> Option<EntityId> {
        self.core
            .id
            .iter()
            .rev()
            .copied()
            .find(|&id| self.get(id).is_some_and(|e| e.uuid() == uuid))
    }

    /// The entity with a UUID (`getEntity(UUID)`), through the index.
    #[inline]
    pub fn by_uuid(&self, uuid: u128) -> Option<EntityId> {
        self.by_uuid.get(&uuid).copied()
    }

    /// Retire the ticking mob's UUID immediately while its tick still needs the columns.
    pub fn detach_ticking_mob(&mut self, id: EntityId) {
        if self.detached.is_none()
            && let Some(e) = self.get(id)
        {
            let uuid = e.uuid();
            self.detached = Some(id);
            self.unindex_uuid(id, uuid);
        }
    }

    /// Whether only the current tick may still use this row.
    pub fn detached(&self, id: EntityId) -> bool {
        self.detached == Some(id)
    }

    /// The section index.
    #[inline]
    pub fn sections(&self) -> &SectionIndex {
        &self.sections
    }

    /// The entities of the chunk are written into its record: entities that entered or left
    /// it before count as written ([`SectionIndex::members_changed`]).
    pub fn clean_members(&mut self, x: i32, z: i32) {
        self.sections.clean_members(x, z);
    }

    /// Read access to one entity.
    #[inline]
    pub fn get(&self, id: EntityId) -> Option<EntityRef<'_>> {
        let loc = self.loc(id)?;
        Some(EntityRef {
            core: &self.core,
            row: loc.row as usize,
        })
    }

    /// Read access to one entity, with where it lives.
    #[inline]
    pub fn get_at(&self, id: EntityId) -> Option<(EntityRef<'_>, Loc)> {
        let loc = self.loc(id)?;
        Some((
            EntityRef {
                core: &self.core,
                row: loc.row as usize,
            },
            loc,
        ))
    }

    /// Write access to one entity.
    #[inline]
    pub fn get_mut(&mut self, id: EntityId) -> Option<EntityMut<'_>> {
        let loc = self.loc(id)?;
        Some(EntityMut {
            store: self,
            row: loc.row as usize,
        })
    }

    /// Adds an entity and appends it to the tick order. `kind_row` gets the new id and returns
    /// the entity's row in its kind store (e.g. `|id| players.push(id, data)`).
    pub fn spawn(&mut self, new: NewEntity, kind_row: impl FnOnce(EntityId) -> u32) -> EntityId {
        #[allow(
            clippy::expect_used,
            reason = "u32 rows: four billion live entries exceed any memory first"
        )]
        let row = u32::try_from(self.core.len()).expect("entity store full");
        let id = self.rows.insert(Loc {
            row,
            kind_row: 0,
            kind: new.kind,
        });
        let dims = Dimensions::of(new.kind);
        let section = section_of(new.pos);
        let aabb = dims.bounding_box(new.pos);
        // `addEntity`: it starts ticking if its section ticks.
        let ticking = self.ticking_chunks.contains(&(section.x, section.z));
        let seq = if ticking { self.take_seq() } else { NO_SEQ };
        let slot = if ticking {
            self.order_push(id)
        } else {
            tick_order::NONE
        };
        let core = &mut self.core;
        core.id.push(id);
        core.network_id.push(new.network_id);
        core.uuid.push(new.uuid);
        core.kind.push(new.kind);
        let kind_row = kind_row(id);
        core.kind_row.push(kind_row);
        self.rows.update(id, |loc| loc.kind_row = kind_row);
        core.pos.push(new.pos);
        core.old_pos.push(new.pos);
        core.velocity.push(new.velocity);
        core.rot.push(new.rot);
        core.dims.push(dims);
        core.aabb.push(aabb);
        core.flags.push(new.flags);
        core.pose.push(Pose::Standing);
        core.section.push(section);
        core.tick_seq.push(seq);
        self.order_slot.push(slot);
        let section_slot = self
            .sections
            .insert(section, class_of(new.kind), new.kind, id, aabb);
        self.core.section_slot.push(section_slot);
        self.index_uuid(id, new.uuid);
        self.changes.push(LevelChange::Entered(id));
        self.members_seq += 1;
        id
    }

    /// Grows with every entity added or removed: whether a piece of code added or removed
    /// any entity (the journal cut counts what a mob's tick did).
    #[inline]
    pub fn members_seq(&self) -> u64 {
        self.members_seq
    }

    /// The next `tick_seq`.
    #[inline]
    fn take_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        seq
    }

    /// Indexes `id` under `uuid` (`EntityLookup.add`): another live entity with the UUID keeps
    /// the entry and `id` counts as a duplicate.
    pub(super) fn index_uuid(&mut self, id: EntityId, uuid: u128) {
        match self.by_uuid.entry(uuid) {
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(id);
            }
            std::collections::hash_map::Entry::Occupied(_) => self.duplicate_uuids += 1,
        }
    }

    /// Gives `id` another UUID (`Entity.setUUID` while loading a summoned entity's data).
    pub fn set_uuid(&mut self, id: EntityId, uuid: u128) {
        let Some(loc) = self.loc(id) else {
            return;
        };
        let Some(old) = self.get(id).map(|e| e.uuid()) else {
            return;
        };
        if old == uuid || self.detached(id) {
            return;
        }
        self.unindex_uuid(id, old);
        self.core.uuid[loc.row as usize] = uuid;
        self.index_uuid(id, uuid);
        let section = self.core.section[loc.row as usize];
        self.sections.mark_members(section.x, section.z);
    }

    /// Removes an entity. The caller removes the returned kind row from its kind store and
    /// reports the entity that moved into that row with [`Self::set_kind_row`]. The removal is
    /// also logged for the tracker until [`Self::clear_changes`].
    pub fn despawn(&mut self, id: EntityId) -> Option<Removed> {
        let loc = self.loc(id)?;
        self.rows.remove(id)?;
        let row = loc.row as usize;
        let uuid = self.core.uuid[row];
        if self.detached(id) {
            self.detached = None;
        } else {
            self.unindex_uuid(id, uuid);
        }
        let core = &mut self.core;
        let removed = Removed {
            id,
            network_id: core.network_id[row],
            kind: core.kind[row],
            kind_row: core.kind_row[row],
            uuid,
            pos: core.pos[row],
            rot: core.rot[row],
        };
        self.sections
            .remove(core.section[row], class_of(removed.kind), id);
        let slot = self.order_slot[row];
        core.swap_remove(row);
        self.order_slot.swap_remove(row);
        if let Some(&moved) = core.id.get(row) {
            self.rows.update(moved, |l| l.row = loc.row);
        }
        self.order_remove(slot);
        if !self.forced_data.is_empty() {
            self.forced_data.remove(&id);
        }
        self.changes.push(LevelChange::Left(removed));
        self.members_seq += 1;
        Some(removed)
    }

    /// Removes `id` from the UUID index once it left the columns; another entity with the
    /// same UUID takes its place.
    pub(super) fn unindex_uuid(&mut self, id: EntityId, uuid: u128) {
        if self.by_uuid.get(&uuid) != Some(&id) {
            self.duplicate_uuids = self.duplicate_uuids.saturating_sub(1);
            return;
        }
        self.by_uuid.remove(&uuid);
        if self.duplicate_uuids > 0 {
            self.index_duplicate(id, uuid);
        }
    }

    /// Indexes another live entity with `uuid` than `id`, if there is one (rare: duplicates).
    #[cold]
    fn index_duplicate(&mut self, id: EntityId, uuid: u128) {
        let other = self.ids().find(|&o| {
            o != id && !self.detached(o) && self.get(o).is_some_and(|e| e.uuid() == uuid)
        });
        if let Some(other) = other {
            self.by_uuid.insert(uuid, other);
            self.duplicate_uuids -= 1;
        }
    }

    /// Records that the kind store moved `id` to `kind_row`.
    pub fn set_kind_row(&mut self, id: EntityId, kind_row: u32) {
        if let Some(loc) = self.loc(id) {
            self.rows.update(id, |l| l.kind_row = kind_row);
            self.core.kind_row[loc.row as usize] = kind_row;
        }
    }

    /// Entities added and removed since the last [`Self::clear_changes`], in the order it
    /// happened.
    #[inline]
    pub fn changes(&self) -> &[LevelChange] {
        &self.changes
    }

    /// Clears the change log; called after the tracker took the changes.
    pub fn clear_changes(&mut self) {
        self.changes.clear();
    }

    /// Clears the per-tick sync flags (`hasImpulse`, `hurtMarked`, dirty data, position sync) of
    /// all entities;
    /// called after the tracker ran and the updates were encoded.
    pub fn clear_sync_flags(&mut self) {
        let sync = EntityFlags::HAS_IMPULSE
            | EntityFlags::HURT_MARKED
            | EntityFlags::DATA_DIRTY
            | EntityFlags::POSITION_SYNC;
        for flags in &mut self.core.flags {
            flags.set(sync, false);
        }
    }

    /// Appends `id` to the tick order and returns its slot.
    #[inline]
    pub(super) fn order_push(&mut self, id: EntityId) -> u32 {
        self.tick_order.push(id)
    }

    /// Takes the entity in `slot` out of the tick order (no-op for [`tick_order::NONE`]).
    #[inline]
    pub(super) fn order_remove(&mut self, slot: u32) {
        self.tick_order.remove(slot);
    }

    /// Whether an entity is in the tick order.
    pub fn is_ticking(&self, id: EntityId) -> bool {
        self.loc(id)
            .is_some_and(|loc| self.order_slot[loc.row as usize] != tick_order::NONE)
    }

    /// Whether the entities of a chunk tick.
    pub fn is_chunk_ticking(&self, x: i32, z: i32) -> bool {
        self.ticking_chunks.contains(&(x, z))
    }

    /// Sets whether the entities of a chunk tick (`updateChunkStatus`): its entities start
    /// ticking at the end of the tick order, section by section from the bottom, or stop.
    pub fn set_chunk_ticking(&mut self, x: i32, z: i32, ticking: bool) {
        let changed = if ticking {
            self.ticking_chunks.insert((x, z))
        } else {
            self.ticking_chunks.remove(&(x, z))
        };
        if !changed {
            return;
        }
        let ids: Vec<EntityId> = self.sections.in_chunk(x, z).collect();
        for id in ids {
            if ticking {
                self.start_ticking(id);
            } else {
                self.stop_ticking(id);
            }
        }
    }

    /// Adds an entity back to the end of the tick order (e.g. when its chunk starts ticking).
    pub fn start_ticking(&mut self, id: EntityId) {
        let Some(loc) = self.loc(id) else {
            return;
        };
        let row = loc.row as usize;
        if self.order_slot[row] != tick_order::NONE {
            return;
        }
        let seq = self.take_seq();
        let slot = self.order_push(id);
        self.order_slot[row] = slot;
        self.core.tick_seq[row] = seq;
    }

    /// Takes an entity out of the tick order. The others keep their order.
    pub fn stop_ticking(&mut self, id: EntityId) {
        if let Some(loc) = self.loc(id) {
            let row = loc.row as usize;
            let slot = std::mem::replace(&mut self.order_slot[row], tick_order::NONE);
            self.core.tick_seq[row] = NO_SEQ;
            self.order_remove(slot);
        }
    }

    /// Starts a walk over the tick order (Vanilla's `entityTickList.forEach`): entities added
    /// during the walk are not visited, removed ones are skipped. One walk at a time.
    pub fn tick_cursor(&mut self) -> TickCursor {
        let rows = &self.rows;
        let order_slot = &mut self.order_slot;
        self.tick_order.compact(|id, slot| {
            if let Some(loc) = rows.get(id)
                && let Some(s) = order_slot.get_mut(loc.row as usize)
            {
                *s = slot;
            }
        });
        TickCursor::new(self.tick_order.len())
    }

    /// The next entity of a walk started with [`Self::tick_cursor`].
    #[inline]
    pub fn next_to_tick(&self, cursor: &mut TickCursor) -> Option<EntityId> {
        cursor.next(&self.tick_order)
    }

    /// Calls `f` for every entity (or only every player) whose bounding box intersects `aabb`,
    /// in Vanilla's order (`EntitySectionStorage.getEntities`).
    pub fn for_each_in(&self, aabb: &Aabb, players_only: bool, f: impl FnMut(EntityId)) {
        let subset = if players_only {
            Subset::Players
        } else {
            Subset::All
        };
        self.for_each_in_subset(aabb, subset, f);
    }

    /// Whether the store holds any entity of a type in `kinds` (a few bit tests).
    #[inline]
    pub fn has_any_of(&self, kinds: &KindSet) -> bool {
        self.sections.any_of(kinds)
    }

    /// Like [`Self::for_each_in`] for the entities of the types in `kinds` (players too when
    /// the set has them): the order of [`Self::for_each_in`] without the other entities.
    pub fn for_each_of_kinds_in(&self, aabb: &Aabb, kinds: &KindSet, f: impl FnMut(EntityId)) {
        self.sections.for_each_intersecting_of(aabb, kinds, f);
    }

    /// Like [`Self::for_each_in`] for every entity that is not a player: queries for other
    /// kinds (items a player picks up) skip the players of crowded sections.
    pub fn for_each_non_player_in(&self, aabb: &Aabb, f: impl FnMut(EntityId)) {
        self.for_each_in_subset(aabb, Subset::Others, f);
    }

    /// Calls `f` for every player whose position is within `range` blocks of `pos` on the X
    /// and Z axes, and for some farther ones (the caller measures), in no particular order,
    /// until `f` returns `true`. For questions about positions without an order, like the
    /// distance to the nearest player; not for bounding boxes, which reach past a position.
    pub fn players_around(&self, pos: Vec3, range: f64, f: impl FnMut(EntityId) -> bool) {
        self.sections.players_around(pos.x, pos.z, range, f);
    }

    fn for_each_in_subset(&self, aabb: &Aabb, subset: Subset, mut f: impl FnMut(EntityId)) {
        if subset == Subset::All {
            self.sections.for_each_intersecting(aabb, f);
            return;
        }
        self.sections.for_each_near(aabb, subset, |id| {
            if let Some(e) = self.get(id)
                && e.aabb().intersects(aabb)
            {
                f(id);
            }
        });
    }
}
