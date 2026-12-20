//! The server's tags the item translation needs.

/// Most tags and entries per tag kept from `update_tags`.
const MAX_TAGS: usize = 4096;
const MAX_TAG_ENTRIES: usize = 4096;

/// The server's tags the item translation needs (`update_tags`): block tags for the
/// can-place-on and can-break lists and the bundle items (`minecraft:bundles`, their contents
/// are a Bedrock container). One copy is shared by all sessions with the same tags.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tags {
    pub(super) blocks: rustc_hash::FxHashMap<Box<str>, Box<[u16]>>,
    /// Item tags (recipes name them).
    items: rustc_hash::FxHashMap<Box<str>, Box<[u16]>>,
    bundles: Box<[u16]>,
    /// The tool rules resolved with the block tags (built on first use).
    tools: ToolCell,
}

/// The [`ToolTable`](hybrid_item::item::ToolTable) of a [`Tags`]; equal for equal tags.
#[derive(Debug, Default)]
struct ToolCell(std::sync::OnceLock<hybrid_item::item::ToolTable>);

impl PartialEq for ToolCell {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for ToolCell {}

impl Tags {
    /// The tags of an `update_tags` packet; `None` if it has no block or item tags.
    pub fn from_update(
        registries: &[hybrid_protocol::packets::common::RegistryTags],
    ) -> Option<Self> {
        let find = |name: &str| registries.iter().find(|r| r.registry.as_str() == name);
        let (blocks, items) = (find("minecraft:block"), find("minecraft:item"));
        if blocks.is_none() && items.is_none() {
            return None;
        }
        let ids = |e: &[i32]| -> Box<[u16]> {
            e.iter()
                .take(MAX_TAG_ENTRIES)
                .filter_map(|&i| u16::try_from(i).ok())
                .collect()
        };
        Some(Self {
            blocks: blocks
                .map(|r| {
                    r.tags
                        .iter()
                        .take(MAX_TAGS)
                        .map(|t| (Box::from(t.name.as_str()), ids(&t.entries.0)))
                        .collect()
                })
                .unwrap_or_default(),
            items: items
                .map(|r| {
                    r.tags
                        .iter()
                        .take(MAX_TAGS)
                        .map(|t| (Box::from(t.name.as_str()), ids(&t.entries.0)))
                        .collect()
                })
                .unwrap_or_default(),
            bundles: items
                .and_then(|r| {
                    r.tags
                        .iter()
                        .find(|t| t.name.as_str() == "minecraft:bundles")
                })
                .map(|t| ids(&t.entries.0))
                .unwrap_or_default(),
            tools: ToolCell::default(),
        })
    }

    /// The default tool components with their block tags resolved (`ItemStack.getDestroySpeed`,
    /// `isCorrectToolForDrops`).
    pub fn tools(&self) -> &hybrid_item::item::ToolTable {
        self.tools.0.get_or_init(|| {
            hybrid_item::item::ToolTable::new(&|tag| {
                self.blocks.get(tag).map(|b| b.to_vec()).unwrap_or_default()
            })
        })
    }

    /// The Java items of an item tag (none if unknown).
    pub fn item_tag(&self, name: &str) -> &[u16] {
        self.items.get(name).map_or(&[], |items| items)
    }

    /// Whether a Java item is a bundle.
    pub fn is_bundle(&self, item: u16) -> bool {
        self.bundles.contains(&item)
    }
}
