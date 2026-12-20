//! The loaded tags of the item, block and entity type registries, resolved once per (re)load
//! into one bit per entry and tag: testing a tag is a bit test, by typed handle
//! ([`hybrid_data::tags`]) for the tags code names or by name for tags data names. The
//! ordered members (holder sets) are the [`RegistryTags`]. Code that reads both gets them through
//! [`TagSource`], which the game data implements.

use hybrid_data::names;
use std::collections::HashMap;
use std::sync::Arc;

use hybrid_data::entity::EntityTypeId;
use hybrid_data::tags::{BlockTag, EntityTypeTag, ItemTag};

/// The tags of the registries in tag order: registry → tag id (without `#`) → entry ids.
pub type RegistryTags = HashMap<String, HashMap<String, Vec<u32>>>;

/// The loaded tags the item rules read: the typed tags and the ordered registry tags. The game
/// data implements it; the rules take it as a generic argument (no dynamic calls).
pub trait TagSource {
    /// The typed item, block and entity type tags.
    fn tags(&self) -> &GameTags;
    /// The ordered tags of every registry.
    fn registry_tags(&self) -> &RegistryTags;
}

/// A tag index alone, without ordered registry tags (tests, tools).
impl TagSource for GameTags {
    #[inline]
    fn tags(&self) -> &GameTags {
        self
    }

    #[inline]
    fn registry_tags(&self) -> &RegistryTags {
        static EMPTY: std::sync::OnceLock<RegistryTags> = std::sync::OnceLock::new();
        EMPTY.get_or_init(RegistryTags::new)
    }
}

/// The tags of one registry as bits per entry: the built-in tags at the numbers of their
/// handles, data pack tags after them.
#[derive(Clone, Debug, Default)]
pub struct TagIndex {
    /// Tag name (qualified, without `#`) → number, for the data pack tags beyond the built-in
    /// ones.
    extra: HashMap<String, usize>,
    /// The number of built-in tags of the registry.
    builtin: usize,
    /// Words per entry in `bits`.
    words: usize,
    /// Entry-major: the tag bits of entry `e` are `bits[e * words..(e + 1) * words]`.
    bits: Box<[u64]>,
}

impl TagIndex {
    /// Resolves `tags` (tag name → entry ids) of a registry of `entries` entries; `builtin`
    /// numbers the built-in tags.
    pub fn build(
        tags: Option<&HashMap<String, Vec<u32>>>,
        entries: usize,
        builtin_count: usize,
        builtin: impl Fn(&str) -> Option<usize>,
    ) -> TagIndex {
        let Some(tags) = tags.filter(|t| !t.is_empty()) else {
            return TagIndex::default();
        };
        let mut extra: Vec<&str> = tags
            .keys()
            .map(String::as_str)
            .filter(|t| builtin(t).is_none())
            .collect();
        extra.sort_unstable();
        let extra: HashMap<String, usize> = extra
            .into_iter()
            .enumerate()
            .map(|(i, t)| (t.to_owned(), builtin_count + i))
            .collect();
        let count = builtin_count + extra.len();
        let words = count.div_ceil(64).max(1);
        let mut bits = vec![0u64; words * entries];
        for (name, members) in tags {
            let Some(tag) = builtin(name).or_else(|| extra.get(name).copied()) else {
                continue;
            };
            let (word, bit) = (tag / 64, 1u64 << (tag % 64));
            for &e in members {
                let Ok(e) = usize::try_from(e) else { continue };
                if e < entries
                    && let Some(w) = bits.get_mut(e * words + word)
                {
                    *w |= bit;
                }
            }
        }
        TagIndex {
            extra,
            builtin: builtin_count,
            words,
            bits: bits.into_boxed_slice(),
        }
    }

    /// Whether no tags are loaded (no data packs).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bits.is_empty()
    }

    /// Whether entry `entry` is in tag number `tag`.
    #[inline]
    fn has(&self, entry: usize, tag: usize) -> bool {
        self.bits
            .get(entry * self.words + tag / 64)
            .is_some_and(|w| w & (1u64 << (tag % 64)) != 0)
    }

    /// The number of the tag `name` (qualified, without `#`), built-in or loaded.
    fn number(&self, name: &str, builtin: impl Fn(&str) -> Option<usize>) -> Option<usize> {
        builtin(name)
            .filter(|&t| t < self.builtin)
            .or_else(|| self.extra.get(name).copied())
    }
}

/// The loaded item, block and entity type tags.
#[derive(Clone, Debug, Default)]
pub struct GameTags {
    pub items: Arc<TagIndex>,
    pub blocks: Arc<TagIndex>,
    pub entities: Arc<TagIndex>,
}

fn item_number(name: &str) -> Option<usize> {
    ItemTag::by_name(name).map(ItemTag::index)
}

fn block_number(name: &str) -> Option<usize> {
    BlockTag::by_name(name).map(BlockTag::index)
}

fn entity_number(name: &str) -> Option<usize> {
    EntityTypeTag::by_name(name).map(EntityTypeTag::index)
}

impl GameTags {
    /// Resolves the tags of the registries (registry → tag name → entry ids).
    pub fn build(registry_tags: &HashMap<String, HashMap<String, Vec<u32>>>) -> GameTags {
        use hybrid_data::registry::{BLOCK, ENTITY_TYPE, ITEM};
        GameTags {
            items: Arc::new(TagIndex::build(
                registry_tags.get(names::registry::ITEM),
                ITEM.len(),
                ItemTag::COUNT,
                item_number,
            )),
            blocks: Arc::new(TagIndex::build(
                registry_tags.get(names::registry::BLOCK),
                BLOCK.len(),
                BlockTag::COUNT,
                block_number,
            )),
            entities: Arc::new(TagIndex::build(
                registry_tags.get(names::registry::ENTITY_TYPE),
                ENTITY_TYPE.len(),
                EntityTypeTag::COUNT,
                entity_number,
            )),
        }
    }

    /// Whether item `item` is in `tag`.
    #[inline]
    pub fn item(&self, item: u16, tag: ItemTag) -> bool {
        self.items.has(usize::from(item), tag.index())
    }

    /// Whether block `block` (block id) is in `tag`.
    #[inline]
    pub fn block(&self, block: u16, tag: BlockTag) -> bool {
        self.blocks.has(usize::from(block), tag.index())
    }

    /// Whether entity type `kind` is in `tag`.
    #[inline]
    pub fn entity(&self, kind: EntityTypeId, tag: EntityTypeTag) -> bool {
        self.entities.has(usize::from(kind.0), tag.index())
    }

    /// Whether item `item` is in `tag`; `None` without item tags (no data packs: callers
    /// fall back to their built-in lists).
    #[inline]
    pub fn item_known(&self, item: u16, tag: ItemTag) -> Option<bool> {
        (!self.items.is_empty()).then(|| self.item(item, tag))
    }

    /// Whether block `block` is in `tag`; `None` without block tags (no data packs).
    #[inline]
    pub fn block_known(&self, block: u16, tag: BlockTag) -> Option<bool> {
        (!self.blocks.is_empty()).then(|| self.block(block, tag))
    }

    /// Whether entity type `kind` is in `tag`; `None` without entity type tags (no data
    /// packs).
    #[inline]
    pub fn entity_known(&self, kind: EntityTypeId, tag: EntityTypeTag) -> Option<bool> {
        (!self.entities.is_empty()).then(|| self.entity(kind, tag))
    }

    /// Whether item `item` is in the tag `name` (qualified, without `#`); unknown tags hold
    /// nothing.
    #[inline]
    pub fn item_named(&self, item: u16, name: &str) -> bool {
        self.items
            .number(name, item_number)
            .is_some_and(|t| self.items.has(usize::from(item), t))
    }

    /// Whether block `block` is in the tag `name` (qualified, without `#`).
    #[inline]
    pub fn block_named(&self, block: u16, name: &str) -> bool {
        self.blocks
            .number(name, block_number)
            .is_some_and(|t| self.blocks.has(usize::from(block), t))
    }

    /// Whether entity type `kind` is in the tag `name` (qualified, without `#`).
    #[inline]
    pub fn entity_named(&self, kind: EntityTypeId, name: &str) -> bool {
        self.entities
            .number(name, entity_number)
            .is_some_and(|t| self.entities.has(usize::from(kind.0), t))
    }
}

impl TagIndex {
    /// Whether block `block` is in the tag `name` (qualified, without `#`) of this block tag
    /// index.
    #[inline]
    pub fn block_named(&self, block: u16, name: &str) -> bool {
        self.number(name, block_number)
            .is_some_and(|t| self.has(usize::from(block), t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_data::entity::ids;
    use hybrid_data::tags::{entity_type, item};

    #[test]
    fn loaded_tags_resolve_to_bits() {
        let empty = GameTags::default();
        assert_eq!(
            empty.entity_known(ids::COW, entity_type::BURN_IN_DAYLIGHT),
            None
        );
        let custom = "custom:cows".to_owned();
        let registry_tags = HashMap::from([(
            "minecraft:entity_type".to_owned(),
            HashMap::from([
                (
                    "minecraft:burn_in_daylight".to_owned(),
                    vec![u32::from(ids::COW.0)],
                ),
                (custom.clone(), vec![u32::from(ids::COW.0)]),
            ]),
        )]);
        let tags = GameTags::build(&registry_tags);
        assert_eq!(
            tags.entity_known(ids::COW, entity_type::BURN_IN_DAYLIGHT),
            Some(true)
        );
        assert_eq!(
            tags.entity_known(ids::ZOMBIE, entity_type::BURN_IN_DAYLIGHT),
            Some(false)
        );
        // A tag the packs do not have is empty, like Vanilla.
        assert_eq!(
            tags.entity_known(ids::COW, entity_type::FALL_DAMAGE_IMMUNE),
            Some(false)
        );
        assert!(tags.entity_named(ids::COW, &custom));
        assert!(!tags.entity_named(ids::ZOMBIE, &custom));
        assert!(!tags.item(0, item::LOGS));
    }
}
