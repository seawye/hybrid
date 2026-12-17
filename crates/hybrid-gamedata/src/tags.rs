//! The typed tags of the data packs ([`hybrid_item::tags`]) and their lookups in the game
//! data.

pub use hybrid_item::tags::*;

use hybrid_data::entity::EntityTypeId;
use hybrid_data::tags::{BlockTag, EntityTypeTag, ItemTag};

/// Whether entity type `kind` is in `tag` of the game data `data`; `None` without data packs.
#[inline]
pub fn entity_known(
    data: Option<&crate::GameData>,
    kind: EntityTypeId,
    tag: EntityTypeTag,
) -> Option<bool> {
    data?.tags.entity_known(kind, tag)
}

/// Whether block `block` is in `tag` of the game data `data`; `None` without data packs.
#[inline]
pub fn block_known(data: Option<&crate::GameData>, block: u16, tag: BlockTag) -> Option<bool> {
    data?.tags.block_known(block, tag)
}

/// Whether item `item` is in `tag` of the game data `data`; `None` without data packs.
#[inline]
pub fn item_known(data: Option<&crate::GameData>, item: u16, tag: ItemTag) -> Option<bool> {
    data?.tags.item_known(item, tag)
}
