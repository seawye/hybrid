//! The journal cut's view of the entities (design B+, `docs/architecture/journal-cut.md`):
//! which entity records changed in an item-relevant way since they were last written, and the
//! mark that they are written.

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashSet;
use hybrid_data::entity::ids;
use hybrid_world::entity::{Dense, EntityId};

use super::Entities;
use super::kinds::{KindData, KindStore};
use crate::state::cut::CutTracked;

/// A kind store the cut looks at: its rows' tracked fields.
trait CutRows {
    /// Calls `f` with every entity whose row changed in an item-relevant way.
    fn dirty_rows<F: FnMut(EntityId)>(&self, f: &mut F);
    /// Marks the row as written.
    fn clean_row(&mut self, row: u32);
}

impl<T: CutTracked> CutRows for Dense<T> {
    fn dirty_rows<F: FnMut(EntityId)>(&self, f: &mut F) {
        let (ids, rows) = self.rows();
        for (&id, row) in ids.iter().zip(rows) {
            if row.cut_dirty() {
                f(id);
            }
        }
    }

    fn clean_row(&mut self, row: u32) {
        if let Some(data) = self.get_mut(row) {
            data.cut_clean();
        }
    }
}

/// Players are checkpointed whole at every cut ([`crate::state::PlayerData`] is not looked at).
impl CutRows for Dense<crate::state::PlayerData> {
    fn dirty_rows<F: FnMut(EntityId)>(&self, _: &mut F) {}

    fn clean_row(&mut self, _: u32) {}
}

impl KindData {
    /// Calls `f` with every entity whose kind data or side state changed in an item-relevant
    /// way since it was last written.
    fn dirty_entities<F: FnMut(EntityId)>(&self, f: &mut F) {
        macro_rules! scan {
            ($($v:ident => $field:ident),*) => {
                $( self.$field.dirty_rows(f); )*
            };
        }
        kind_stores!(scan);
        // Every side table a save writes into the entity's data: a field added to `KindData`
        // must be named here.
        let KindData {
            tags,
            persistent,
            foreign,
            paper,
            extras,
            // Not saved, or saved from the spawn event only (Paper's spawn reason).
            spawn_info: _,
            orb_info: _,
            stuck_arrows: _,
            combat: _,
            leash_momentum: _,
            portals: _,
            max_damage_cooldown: _,
            registered_attributes: _,
            equipment_seen: _,
            pathing: _,
            wanted_items: _,
            // The kind stores, scanned above.
            players: _,
            items: _,
            falling_blocks: _,
            mobs: _,
            arrows: _,
            primed_tnts: _,
            clouds: _,
            experience_orbs: _,
            specials: _,
            boats: _,
            knots: _,
            missiles: _,
            minecarts: _,
            bolts: _,
            decor: _,
        } = self;
        tags.changed_keys().for_each(&mut *f);
        persistent.changed_keys().for_each(&mut *f);
        foreign.changed_keys().for_each(&mut *f);
        paper.changed_keys().for_each(&mut *f);
        extras.changed_keys().for_each(&mut *f);
    }

    /// Drops the side tables' change notes of the entities `keep` rejects.
    fn retain_changed(&mut self, mut keep: impl FnMut(&EntityId) -> bool) {
        self.tags.retain_changed(&mut keep);
        self.persistent.retain_changed(&mut keep);
        self.foreign.retain_changed(&mut keep);
        self.paper.retain_changed(&mut keep);
        self.extras.retain_changed(&mut keep);
    }

    /// Marks the kind data and side state of `id` (in `store` at `row`) as written.
    fn clean(&mut self, id: EntityId, store: KindStore, row: u32) {
        macro_rules! clean {
            ($($v:ident => $field:ident),*) => {
                match store {
                    $(KindStore::$v => self.$field.clean_row(row),)*
                }
            };
        }
        kind_stores!(clean);
        self.tags.clean(&id);
        self.persistent.clean(&id);
        self.foreign.clean(&id);
        self.paper.clean(&id);
        self.extras.clean(&id);
    }
}

impl Entities {
    /// Counts the record of `id` as changed for the next journal cut: its item-relevant state
    /// may have changed outside its tracked fields (a player's interaction, an NBT merge, an
    /// item or entity its own tick spawned, a block it changed).
    pub fn cut_mark(&mut self, id: EntityId) {
        if self.store.loc(id).is_some_and(|l| l.kind != ids::PLAYER) {
            self.cut.entities.insert(id);
        }
    }

    /// The chunk whose entity record holds `id` now: its root vehicle's.
    pub(crate) fn record_chunk(&self, id: EntityId) -> Option<ChunkPos> {
        let root = crate::mob::root_vehicle(self, id);
        let section = self.store.get(root)?.section();
        Some(ChunkPos::new(section.x, section.z))
    }

    /// Counts the record holding `id` now as changed (riding changes move an entity between
    /// records: the old and the new one are both marked).
    pub(crate) fn cut_mark_record(&mut self, id: EntityId) {
        if let Some(chunk) = self.record_chunk(id) {
            self.cut.chunks.insert(chunk);
        }
    }

    /// The chunks whose entity records the next journal cut must write: entities entered or
    /// left them, or an entity whose record they hold changed in an item-relevant way.
    pub fn cut_chunks(&self) -> FxHashSet<ChunkPos> {
        let mut out: FxHashSet<ChunkPos> = self.cut.chunks.iter().copied().collect();
        out.extend(
            self.store
                .sections()
                .members_changed()
                .map(|(x, z)| ChunkPos::new(x, z)),
        );
        let mut mark = |id: EntityId| {
            if let Some(chunk) = self.record_chunk(id).filter(|_| !self.cut_is_player(id)) {
                out.insert(chunk);
            }
        };
        for &id in &self.cut.entities {
            mark(id);
        }
        self.leashes.changed_keys().for_each(&mut mark);
        self.kinds.dirty_entities(&mut mark);
        out
    }

    /// The record of chunk `chunk` was written with the entities `written` (roots and their
    /// passengers): they and the chunk's membership count as written.
    pub fn cut_written(&mut self, chunk: ChunkPos, written: &[EntityId]) {
        self.cut.chunks.remove(&chunk);
        self.store.clean_members(chunk.x, chunk.z);
        for &id in written {
            self.cut_clean_entity(id);
        }
    }

    /// Marks the record content of `id` as written.
    fn cut_clean_entity(&mut self, id: EntityId) {
        let Some(loc) = self.store.loc(id) else {
            return;
        };
        self.cut.entities.remove(&id);
        self.leashes.clean(&id);
        if let Some(store) = KindStore::of(loc.kind) {
            self.kinds.clean(id, store, loc.kind_row);
        }
    }

    /// The entities `loaded` of a chunk are loaded from its record. Their marks go, the
    /// chunk's stays until a record round or a cut writes it: the load may change what a full
    /// write would write (legacy fields the upgrade keeps, a duplicate UUID dropped, an entity
    /// that lies in another chunk, a record it cannot read), so the record as loaded is not
    /// yet what the journal must hold.
    pub(crate) fn cut_loaded(&mut self, chunk: ChunkPos, loaded: &[EntityId]) {
        self.cut.chunks.insert(chunk);
        for &id in loaded {
            self.cut_clean_entity(id);
        }
    }

    /// Drops the marks of entities that left the world (their records changed with their
    /// chunks' membership) and of players (no chunk record holds them; their data is
    /// written whole at every cut).
    pub(crate) fn cut_prune(&mut self) {
        let store = &self.store;
        let keep = |id: &EntityId| store.loc(*id).is_some_and(|l| l.kind != ids::PLAYER);
        self.cut.entities.retain(keep);
        self.leashes.retain_changed(keep);
        self.kinds.retain_changed(keep);
    }

    /// Whether `id` is a player, whose changes no chunk record holds.
    fn cut_is_player(&self, id: EntityId) -> bool {
        self.store.loc(id).is_some_and(|l| l.kind == ids::PLAYER)
    }
}
