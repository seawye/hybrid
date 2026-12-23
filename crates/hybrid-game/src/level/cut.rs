//! The journal cut of a level's entity and block entity records (design B+,
//! `docs/architecture/journal-cut.md`).
//!
//! A cut writes only the records whose item-relevant content changed since they were last
//! written ([`crate::entities::cut`] for entities, the change sequence for block entities). A
//! save round between the ticks ([`Level::start_record_round`]) writes every other record
//! from the time left in the ticks, so positions and timers in the journal are at most one
//! round older than the cut. Every record keeps a state its items had at the cut: no copy and
//! no loss on recovery.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use hybrid_base::ChunkPos;
use hybrid_config::JournalCut;
use hybrid_nbt::snbt::to_sorted_string;
use hybrid_nbt::{Budget, Compound, Tag};
use hybrid_world::chunks::Visibility;
use hybrid_world::entity::EntityId;

use super::Level;
use super::block_entity::fork_map;
use super::tiles::Fork;

/// Most time one step of a record round takes (of the time left in the tick): 20k entities
/// are written in about ten ticks.
const ROUND_STEP: Duration = Duration::from_millis(2);

/// Entities per part of a chunk's entity list worked out on one thread.
const LIST_PART: usize = 16;

impl Level {
    /// Sets `storage.journal-cut` and `storage.journal-cut-verify`.
    pub fn set_journal_cut(&mut self, mode: JournalCut, verify: bool) {
        self.record_cut.mode = mode;
        self.record_cut.verify = verify;
    }

    /// [`Level::save_on`] of a save point that does not flush (a commit, the autosave): with
    /// `storage.journal-cut = "incremental"` it writes only the entity and block entity
    /// records whose items, chunk membership or riding changed since they were last written.
    pub fn save_cut(&mut self, fork: &Fork<'_>) {
        if self.record_cut.mode == JournalCut::Full {
            self.save_on(false, fork);
            return;
        }
        self.write_cut_block_entities(fork);
        self.write_cut_entities(fork);
        self.write_all_poi();
        if (self.record_cut.verify || cfg!(debug_assertions))
            && let Some(divergence) = self.cut_divergence()
        {
            // A missed change: tests fail, a server writes this cut in full, so nothing is lost.
            debug_assert!(false, "journal cut divergence: {divergence}");
            log::error!("Journal cut divergence (written in full): {divergence}");
            self.save_on(false, fork);
            return;
        }
        self.chunks.save_all(false);
    }

    /// The block entity chunks with a change since their records were last written.
    fn write_cut_block_entities(&mut self, fork: &Fork<'_>) {
        let mut chunks: Vec<ChunkPos> = self.block_entities.cut_chunks();
        chunks.sort_unstable_by_key(|c| (c.x, c.z));
        let lists = fork_map(fork, &chunks, |chunk| self.block_entity_list(chunk));
        for (chunk, list) in chunks.into_iter().zip(lists) {
            if let Some(list) = list {
                self.put_block_entities(chunk, list);
            }
        }
    }

    /// Unloads the entities of the hidden chunks, as every save does: their removal and a chunk
    /// they load fire plugin events. The server runs it before it captures any world of a joint
    /// cut, so what a listener moves between the worlds is in none or all of their records.
    pub fn unload_hidden(&mut self) {
        let mut hidden: Vec<ChunkPos> = self
            .entities
            .store
            .sections()
            .chunks()
            .map(|(x, z)| ChunkPos::new(x, z))
            .filter(|&c| self.chunks.visibility(c) == Visibility::Hidden)
            .collect();
        hidden.sort_unstable_by_key(|c| (c.x, c.z));
        for chunk in hidden {
            self.unload_hidden_entities(chunk);
        }
    }

    /// The entity chunks whose records changed in an item-relevant way, after the hidden
    /// chunks unloaded their entities as in a full cut.
    fn write_cut_entities(&mut self, fork: &Fork<'_>) {
        self.unload_hidden();
        let mut chunks: Vec<ChunkPos> = self
            .entities
            .cut_chunks()
            .into_iter()
            .filter(|&c| {
                self.chunks.visibility(c) != Visibility::Hidden && self.chunks.entities_loaded(c)
            })
            .collect();
        chunks.sort_unstable_by_key(|c| (c.x, c.z));
        self.write_entity_chunks(fork, &chunks);
        self.entities.cut_prune();
        let store = &self.entities.store;
        self.entity_nbt.retain(|&id, _| store.contains(id));
    }

    /// Starts a record round ahead of a cut unless one is still running: every chunk with
    /// live entities or block entities is written back by [`Level::step_record_round`].
    pub fn start_record_round(&mut self) {
        if self.record_cut.mode == JournalCut::Full || !self.record_cut.round.is_empty() {
            return;
        }
        let mut round: Vec<ChunkPos> = self
            .entities
            .store
            .sections()
            .chunks()
            .map(|(x, z)| ChunkPos::new(x, z))
            .collect();
        round.extend(self.block_entities.chunks.keys().copied());
        // Popped from the end: the lowest chunks first.
        round.sort_unstable_by_key(|c| std::cmp::Reverse((c.x, c.z)));
        round.dedup();
        self.record_cut.round = round;
    }

    /// Writes back chunks of the running record round for at most `budget`, each one's
    /// records worked out on `fork`'s threads. A chunk whose records would take longer than
    /// the budget left at the time a record took so far waits for the next step; every step
    /// writes at least one chunk.
    pub fn step_record_round(&mut self, budget: Duration, fork: &Fork<'_>) {
        if self.record_cut.round.is_empty() || budget.is_zero() {
            return;
        }
        let budget = budget.min(ROUND_STEP);
        let started = hybrid_platform::time::now();
        let mut first = true;
        while let Some(&chunk) = self.record_cut.round.last() {
            let records = self.round_records(chunk);
            let expected = self
                .record_cut
                .per_record
                .saturating_mul(u32::try_from(records).unwrap_or(u32::MAX));
            if !first && started.elapsed().saturating_add(expected) > budget {
                break;
            }
            first = false;
            self.record_cut.round.pop();
            let chunk_started = hybrid_platform::time::now();
            if self.write_round_chunk(chunk, fork) && records > 0 {
                let per = chunk_started.elapsed() / u32::try_from(records).unwrap_or(u32::MAX);
                self.record_cut.per_record = (self.record_cut.per_record * 3 + per) / 4;
            }
            if started.elapsed() >= budget {
                break;
            }
        }
    }

    /// The live records a record round writes in `chunk`: its entities and block entities.
    fn round_records(&self, chunk: ChunkPos) -> usize {
        let entities = self
            .entities
            .store
            .sections()
            .in_chunk(chunk.x, chunk.z)
            .count();
        entities
            + self
                .block_entities
                .chunks
                .get(&chunk)
                .map_or(0, std::collections::HashMap::len)
    }

    /// The records of one chunk of a record round; false if it had none to write. Hidden
    /// chunks are left to the cut, which unloads their entities.
    fn write_round_chunk(&mut self, chunk: ChunkPos, fork: &Fork<'_>) -> bool {
        if !self.chunks.is_loaded_full(chunk) || self.chunks.visibility(chunk) == Visibility::Hidden
        {
            return false;
        }
        if let Some(list) = self.block_entity_list(chunk) {
            self.put_block_entities(chunk, list);
        }
        if self.chunks.entities_loaded(chunk) {
            self.write_entity_chunks(fork, &[chunk]);
        }
        true
    }

    /// [`Level::entity_list`] with the records worked out on `fork`'s threads in parts of
    /// [`LIST_PART`] entities, in the same order.
    pub(super) fn entity_list_with(
        &self,
        chunk: ChunkPos,
        fork: &Fork<'_>,
    ) -> Option<super::entity_storage::EntityList> {
        if !self.chunks.is_loaded_full(chunk) {
            return None;
        }
        let ids: Vec<EntityId> = self
            .entities
            .store
            .sections()
            .in_chunk(chunk.x, chunk.z)
            .collect();
        let parts: Vec<Mutex<super::entity_storage::EntityList>> =
            ids.chunks(LIST_PART).map(|_| Mutex::default()).collect();
        fork(parts.len(), &|i| {
            let part = ids
                .chunks(LIST_PART)
                .nth(i)
                .map(|ids| self.entity_records(ids))
                .unwrap_or_default();
            *parts[i].lock().unwrap_or_else(PoisonError::into_inner) = part;
        });
        let mut list = Vec::with_capacity(ids.len());
        let mut written = Vec::with_capacity(ids.len());
        for part in parts {
            let (records, members) = part.into_inner().unwrap_or_else(PoisonError::into_inner);
            list.extend(records);
            written.extend(members);
        }
        if let Some(parked) = self.parked_entities.get(&chunk) {
            list.extend(parked.iter().cloned());
        }
        Some((list, written))
    }

    /// The first difference between the records as written and a full cut now, in what
    /// decides items: the item stacks with their place in each record, the entities' UUIDs,
    /// riding, leashes and the data plugins keep. `None` if they agree.
    pub(super) fn cut_divergence(&self) -> Option<String> {
        let mut chunks: Vec<ChunkPos> = self.entity_chunks.iter().copied().collect();
        chunks.extend(
            self.entities
                .store
                .sections()
                .chunks()
                .map(|(x, z)| ChunkPos::new(x, z)),
        );
        chunks.sort_unstable_by_key(|c| (c.x, c.z));
        chunks.dedup();
        for chunk in chunks {
            if self.chunks.visibility(chunk) == Visibility::Hidden
                || !self.chunks.entities_loaded(chunk)
            {
                continue;
            }
            let Some((full, _)) = self.entity_list(chunk) else {
                continue;
            };
            let stored = self.chunks.stored_entities(chunk);
            let now = project_records(full.iter().map(|b| &b[..]));
            let written = project_records(stored.iter().map(|b| &b[..]));
            if now != written {
                return Some(describe(chunk, "entities", &now, &written));
            }
        }
        let mut chunks: Vec<ChunkPos> = self.block_entities.chunks.keys().copied().collect();
        chunks.sort_unstable_by_key(|c| (c.x, c.z));
        for chunk in chunks {
            let Some(full) = self.block_entity_list(chunk) else {
                continue;
            };
            let stored = self.chunks.stored_block_entities(chunk).unwrap_or(&[]);
            let key = |d: &hybrid_chunk::slots::BlockEntityData| {
                let mut lines = project_records(std::iter::once(&d.nbt[..]));
                for line in &mut lines {
                    line.insert_str(0, &format!("{:?} {:?} ", d.pos, d.kind));
                }
                lines
            };
            let mut now: Vec<String> = full.iter().flat_map(key).collect();
            let mut written: Vec<String> = stored.iter().flat_map(key).collect();
            now.sort_unstable();
            written.sort_unstable();
            if now != written {
                return Some(describe(chunk, "block entities", &now, &written));
            }
        }
        None
    }
}

/// The first line in which two projections differ.
fn describe(chunk: ChunkPos, what: &str, now: &[String], written: &[String]) -> String {
    let missing = now.iter().find(|l| written.binary_search(l).is_err());
    let extra = written.iter().find(|l| now.binary_search(l).is_err());
    format!(
        "{what} of chunk {} {}: live {:?}, written {:?}",
        chunk.x, chunk.z, missing, extra
    )
}

/// The item-relevant projection of stored records (network NBT), sorted: one line per item
/// stack, UUID and kept key, with its path in the record. Values are written as SNBT with
/// sorted compound keys, so the same data in another key order projects the same.
pub(crate) fn project_records<'a>(records: impl Iterator<Item = &'a [u8]>) -> Vec<String> {
    let mut out = Vec::new();
    for (i, data) in records.enumerate() {
        let mut input = data;
        match hybrid_nbt::read::read_network(&mut input, &mut Budget::record(data.len())) {
            Ok(Some(Tag::Compound(nbt))) => {
                // Records in another order are the same records: the path starts at the
                // record's UUID, not its index.
                let root = match nbt.get("UUID") {
                    Some(tag) => to_sorted_string(tag),
                    None => format!("#{i}"),
                };
                project(&nbt, &root, &mut out);
            }
            _ => out.push(format!("#{i} unreadable")),
        }
    }
    out.sort_unstable();
    out
}

/// Keys whose whole value decides items or what plugins keep.
const KEPT_KEYS: &[&str] = &[
    "UUID",
    "leash",
    "BukkitValues",
    "PublicBukkitValues",
    "Tags",
    "Sheared",
    "carriedBlockState",
];

fn project(nbt: &Compound, path: &str, out: &mut Vec<String>) {
    if let (Some(Tag::String(id)), Some(count)) = (nbt.get("id"), nbt.get("count")) {
        // A missing and an empty component patch are the same stack.
        let components = match nbt.get("components") {
            Some(tag) => to_sorted_string(tag),
            None => "{}".to_owned(),
        };
        let count = count
            .as_i64()
            .map_or_else(|| to_sorted_string(count), |n| n.to_string());
        out.push(format!("{path} item {id} {count} {components}"));
        return;
    }
    for (key, value) in nbt.iter() {
        if KEPT_KEYS.contains(&key) {
            out.push(format!("{path}.{key} {}", kept_value(key, value)));
            continue;
        }
        project_tag(value, &format!("{path}.{key}"), out);
    }
}

/// A kept value in a form free of order where the order means nothing: compound keys, and
/// the scoreboard tags, which an entity keeps as a set.
fn kept_value(key: &str, value: &Tag) -> String {
    match value {
        Tag::List(list) if key == "Tags" => {
            let mut tags: Vec<String> = list.0.iter().map(to_sorted_string).collect();
            tags.sort_unstable();
            tags.join(",")
        }
        _ => to_sorted_string(value),
    }
}

fn project_tag(tag: &Tag, path: &str, out: &mut Vec<String>) {
    match tag {
        Tag::Compound(c) => project(c, path, out),
        Tag::List(list) => {
            for (i, t) in list.0.iter().enumerate() {
                // A slotted entry (`Items`, `Inventory`) is placed by its slot, not its index.
                let slot = match t {
                    Tag::Compound(c) => c.get("Slot").and_then(Tag::as_i64),
                    _ => None,
                };
                let path = match slot {
                    Some(slot) => format!("{path}[slot {slot}]"),
                    None => format!("{path}[{i}]"),
                };
                project_tag(t, &path, out);
            }
        }
        _ => {}
    }
}
