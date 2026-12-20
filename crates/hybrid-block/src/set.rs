//! Sets of blocks: resolved block tags, one bit per block id.

use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::names;
use hybrid_data::registry::qualify;
use hybrid_datapack::LoadedPacks;

/// A set of blocks (a resolved block tag), one bit per block id.
#[derive(Clone, Debug, Default)]
pub struct BlockSet {
    bits: Vec<u64>,
}

impl BlockSet {
    /// The blocks of tag `tag` (with or without `#`, e.g. `minecraft:uncarvable`); an unknown tag
    /// is an empty set, as Vanilla treats it.
    pub fn from_tag(packs: &LoadedPacks, tag: &str) -> Self {
        let tag = qualify(tag.trim_start_matches('#'));
        let mut set = Self::default();
        if let Some(entries) = packs
            .tags(names::registry::BLOCK)
            .and_then(|t| t.get(&*tag))
        {
            for entry in entries {
                if let Some(block) = BlockId::by_name(entry) {
                    set.insert(block);
                }
            }
        }
        set
    }

    /// Adds the blocks of `other`.
    pub fn extend(&mut self, other: &BlockSet) {
        if self.bits.len() < other.bits.len() {
            self.bits.resize(other.bits.len(), 0);
        }
        for (word, other) in self.bits.iter_mut().zip(&other.bits) {
            *word |= other;
        }
    }

    /// Adds a block.
    pub fn insert(&mut self, block: BlockId) {
        let index = usize::from(block.0);
        if self.bits.len() <= index / 64 {
            self.bits.resize(index / 64 + 1, 0);
        }
        self.bits[index / 64] |= 1 << (index % 64);
    }

    /// `state.is(tag)`.
    #[inline]
    pub fn contains(&self, state: BlockState) -> bool {
        let index = usize::from(state.block().0);
        self.bits
            .get(index / 64)
            .is_some_and(|word| word & (1 << (index % 64)) != 0)
    }
}
