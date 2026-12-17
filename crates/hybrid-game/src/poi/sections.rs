//! The POI sections of a manager by position, with the section ys of every chunk column in
//! order: `getInChunk`, saving and unloading visit one column bottom up without searching all
//! the sections of the dimension.

use std::collections::hash_map::Entry;

use hybrid_base::hash::FxHashMap;
use hybrid_base::{ChunkPos, SectionPos};

use super::PoiSection;

/// The sections by position and the occupied section ys per chunk column (ascending).
#[derive(Clone, Debug, Default)]
pub(super) struct Sections {
    map: FxHashMap<SectionPos, PoiSection>,
    columns: FxHashMap<ChunkPos, Vec<i32>>,
}

impl Sections {
    /// The section at `pos`.
    #[inline]
    pub(super) fn get(&self, pos: &SectionPos) -> Option<&PoiSection> {
        self.map.get(pos)
    }

    /// The section at `pos`, mutably.
    #[inline]
    pub(super) fn get_mut(&mut self, pos: &SectionPos) -> Option<&mut PoiSection> {
        self.map.get_mut(pos)
    }

    /// The section at `pos`, made with `new` when there is none.
    pub(super) fn get_or_insert_with(
        &mut self,
        pos: SectionPos,
        new: impl FnOnce() -> PoiSection,
    ) -> &mut PoiSection {
        match self.map.entry(pos) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                index(&mut self.columns, pos);
                e.insert(new())
            }
        }
    }

    /// Puts `section` at `pos`; returns the one it replaces.
    pub(super) fn insert(&mut self, pos: SectionPos, section: PoiSection) -> Option<PoiSection> {
        let old = self.map.insert(pos, section);
        if old.is_none() {
            index(&mut self.columns, pos);
        }
        old
    }

    /// Drops the sections of a chunk column.
    pub(super) fn remove_column(&mut self, chunk: ChunkPos) {
        for y in self.columns.remove(&chunk).unwrap_or_default() {
            self.map.remove(&SectionPos::new(chunk.x, y, chunk.z));
        }
    }

    /// The sections of a chunk column, bottom up.
    pub(super) fn column(&self, chunk: ChunkPos) -> impl Iterator<Item = (i32, &PoiSection)> {
        self.columns
            .get(&chunk)
            .into_iter()
            .flatten()
            .filter_map(move |&y| {
                self.map
                    .get(&SectionPos::new(chunk.x, y, chunk.z))
                    .map(|s| (y, s))
            })
    }

    /// The positions of all sections.
    #[cfg(test)]
    pub(super) fn keys(&self) -> impl Iterator<Item = &SectionPos> {
        self.map.keys()
    }

    /// Whether the column index holds exactly the sections of the map.
    #[cfg(test)]
    pub(super) fn consistent(&self) -> bool {
        let indexed: usize = self.columns.values().map(Vec::len).sum();
        indexed == self.map.len()
            && self.map.keys().all(|p| {
                self.columns
                    .get(&p.chunk())
                    .is_some_and(|ys| ys.binary_search(&p.y).is_ok())
            })
            && self
                .columns
                .values()
                .all(|ys| ys.windows(2).all(|w| w[0] < w[1]))
    }
}

/// Adds the y of `pos` to its column.
fn index(columns: &mut FxHashMap<ChunkPos, Vec<i32>>, pos: SectionPos) {
    let ys = columns.entry(pos.chunk()).or_default();
    if let Err(i) = ys.binary_search(&pos.y) {
        ys.insert(i, pos.y);
    }
}
