//! The large tables of Vanilla's fixer classes that upgrading worlds of 1.12 to 1.19 needs
//! (`hybrid_datafix::pre120`): `BlockStateData` (numeric block ids with metadata to the block
//! states of 1.13, the named states and block names of 1.12), the maps of
//! `ItemStackTheFlatteningFix` and `EntityBlockStateFix`. Extracted from the pinned server jar
//! like the rest of the data; sorted tables are for binary search.

pub use crate::generated::datafix::{
    BLOCK_DEFAULTS, BLOCK_STATE_BY_ID, BLOCK_STATES, DAMAGE_IDS, ENTITY_BLOCK_IDS, ID_BY_OLD,
    ID_BY_OLD_NAME, ITEM_FLATTENING, ITEM_FLATTENING_IDS,
};

/// A block state tag of the fixer tables (`{Name, Properties}`): its properties sorted by name,
/// empty when the tag has no `Properties` (no tag of the tables has empty ones).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StateTag {
    pub name: &'static str,
    pub properties: &'static [(&'static str, &'static str)],
}

/// No entry in [`BLOCK_STATE_BY_ID`] and [`BLOCK_DEFAULTS`].
pub const NONE: u16 = u16::MAX;
