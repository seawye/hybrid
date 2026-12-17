//! Where every entity of a world is ([`Locator`]): a generational slot table, `EntityId` →
//! [`Loc`].

use hybrid_base::slot_map::{RawKey, SlotKey};
use hybrid_data::entity::EntityTypeId;

use super::EntityId;
use super::store::Loc;

/// One slot. The generation is odd while occupied and even while vacant; a vacant slot keeps
/// the next vacant slot of the free list in `loc.row`.
#[derive(Clone, Copy, Debug)]
struct Slot {
    generation: u32,
    loc: Loc,
}

const VACANT: Slot = Slot {
    generation: 0,
    loc: Loc {
        row: NO_FREE,
        kind_row: 0,
        kind: EntityTypeId(0),
    },
};

const NO_FREE: u32 = u32::MAX;

/// The slot table.
#[derive(Debug, Default)]
pub(super) struct Locator {
    slots: Vec<Slot>,
    free_head: Option<u32>,
    len: u32,
}

impl Locator {
    /// Number of entries.
    #[inline]
    pub(super) fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether there are none.
    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    fn slot(&self, id: EntityId) -> Option<&Slot> {
        let raw = id.raw();
        let slot = self.slots.get(raw.index() as usize)?;
        (slot.generation == raw.generation()).then_some(slot)
    }

    /// The location of `id`, `None` if it is stale.
    #[inline]
    pub(super) fn get(&self, id: EntityId) -> Option<Loc> {
        self.slot(id).map(|s| s.loc)
    }

    /// Changes the location of `id` with `f`; `false` if it is stale.
    #[inline]
    pub(super) fn update(&mut self, id: EntityId, f: impl FnOnce(&mut Loc)) -> bool {
        let raw = id.raw();
        match self.slots.get_mut(raw.index() as usize) {
            Some(slot) if slot.generation == raw.generation() => {
                f(&mut slot.loc);
                true
            }
            _ => false,
        }
    }

    /// Adds an entry and returns its id.
    ///
    /// # Panics
    /// When more than `u32::MAX - 1` slots would be needed.
    pub(super) fn insert(&mut self, loc: Loc) -> EntityId {
        self.len += 1;
        let index = self.take_vacant();
        let slot = &mut self.slots[index as usize];
        slot.generation = slot.generation.wrapping_add(1);
        slot.loc = loc;
        EntityId::from_raw(raw_key(index, slot.generation))
    }

    /// A vacant slot of the world's table: the free list's first, else a new one.
    fn take_vacant(&mut self) -> u32 {
        if let Some(index) = self.free_head {
            let next = self.slots[index as usize].loc.row;
            self.free_head = (next != NO_FREE).then_some(next);
            return index;
        }
        let index = next_index(self.slots.len());
        self.slots.push(VACANT);
        index
    }

    /// Removes `id`; returns where it was. Its id and all copies go stale.
    pub(super) fn remove(&mut self, id: EntityId) -> Option<Loc> {
        let loc = self.get(id)?;
        let index = id.raw().index();
        let slot = &mut self.slots[index as usize];
        // An even generation marks the slot vacant. A slot whose generation wraps around to 0
        // is retired instead of reused, so stale ids can never become valid again.
        slot.generation = slot.generation.wrapping_add(1);
        let reuse = slot.generation != 0;
        self.len -= 1;
        if reuse {
            self.push_free(index);
        }
        Some(loc)
    }

    fn push_free(&mut self, index: u32) {
        if let Some(slot) = self.slots.get_mut(index as usize) {
            slot.loc.row = self.free_head.unwrap_or(NO_FREE);
            self.free_head = Some(index);
        }
    }

    /// Frees spare capacity.
    pub(super) fn shrink_to_fit(&mut self) {
        self.slots.shrink_to_fit();
    }
}

/// The index of a new slot at the end of a table `len` long.
///
/// # Panics
/// When the table is full.
fn next_index(len: usize) -> u32 {
    #[allow(
        clippy::expect_used,
        reason = "u32 rows: four billion live entries exceed any memory first"
    )]
    u32::try_from(len)
        .ok()
        .filter(|&i| i != NO_FREE)
        .expect("entity table full")
}

fn raw_key(index: u32, generation: u32) -> RawKey {
    #[allow(
        clippy::expect_used,
        reason = "occupied generations are odd, which `from_bits` always accepts"
    )]
    RawKey::from_bits((u64::from(generation) << 32) | u64::from(index)).expect("odd generation")
}
