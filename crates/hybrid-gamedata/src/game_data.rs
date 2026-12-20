//! The game data of a server: everything the data packs define that the simulation reads
//! (tags, loot tables, recipes, enchantments and the other dynamic registries).
//!
//! Owner: the server's game data cell; each level holds an `Arc<GameData>` and code gets it as
//! an argument, never through a thread binding.

use hybrid_data::names;
use std::collections::HashMap;

use hybrid_item::item::{self, ItemStack, ToolTable};

use crate::loot::LootTables;

/// Static gameplay data the handlers read: tool rules, loot tables and enchantment ids.
#[derive(Clone, Debug, Default)]
pub struct GameData {
    /// Tool rules with resolved tags.
    pub tools: ToolTable,
    /// Block loot tables.
    pub loot: std::sync::Arc<LootTables>,
    /// The item, block and entity type tags as bits ([`crate::tags`]).
    pub tags: crate::tags::GameTags,
    /// The combat effects of the enchantments, by registry id.
    pub enchants: crate::enchant::Enchantments,
    /// Recipes.
    pub recipes: std::sync::Arc<crate::recipe::Recipes>,
    /// Enchantment data.
    pub enchanting: std::sync::Arc<crate::enchant::Enchanting>,
    /// The `minecraft:trial_spawner` registry.
    pub trial_spawner_configs: crate::trial_spawner::TrialConfigs,
    /// The `minecraft:block_transformer` registry.
    pub block_transformers: crate::transformer::BlockTransformers,
    /// The `minecraft:banner_pattern` registry.
    pub banner_patterns: crate::banner::BannerPatterns,
    /// The tags of the registries: registry → tag id (without `#`) → entry ids in tag order.
    pub registry_tags: std::sync::Arc<HashMap<String, HashMap<String, Vec<u32>>>>,
    /// The `minecraft:instrument` registry, by id.
    pub instruments: Vec<crate::instrument::Instrument>,
    /// The `minecraft:painting_variant` registry: width and height by id.
    pub painting_variants: Vec<(i32, i32)>,
    /// The `minecraft:context_int_provider` registry (compostable layers).
    pub compostables: HashMap<String, crate::int_provider::IntProvider>,
    /// The `minecraft:villager_trade` and `minecraft:trade_set` registries.
    pub trades: std::sync::Arc<crate::trading::data::TradeData>,
    /// The `minecraft:jukebox_song` registry, by registry id.
    pub jukebox_songs: Vec<crate::jukebox_song::JukeboxSong>,
    /// The mob variant and sound variant registries.
    pub variants: std::sync::Arc<crate::variants::Variants>,
    /// The float environment attributes of the dimension types, biomes and timelines.
    pub environment: std::sync::Arc<crate::environment::EnvironmentAttributes>,
    /// The `minecraft:sulfur_cube_archetype` registry.
    pub sulfur_archetypes: std::sync::Arc<crate::archetypes::Archetypes>,
}

impl hybrid_item::TagSource for GameData {
    #[inline]
    fn tags(&self) -> &crate::tags::GameTags {
        &self.tags
    }

    #[inline]
    fn registry_tags(&self) -> &hybrid_item::RegistryTags {
        &self.registry_tags
    }
}

impl crate::predicate::EntityTags for GameData {
    #[inline]
    fn entity_in_tag(&self, kind: hybrid_data::entity::EntityTypeId, tag: &str) -> bool {
        self.tags.entity_named(kind, tag)
    }
}

impl GameData {
    /// `LootTable.getRandomItems(params, random)` of a table with the level's registries (the
    /// enchantments and tags its functions read) and an optional `origin`.
    pub fn random_items(
        &self,
        game_data: Option<&GameData>,
        table: &str,
        origin: Option<hybrid_base::Vec3>,
        rng: &mut dyn crate::loot::LootRandom,
        out: &mut Vec<hybrid_item::item::ItemStack>,
    ) {
        let item_in_tag = |item: u16, tag: &str| self.item_in_tag(item, tag);
        let holder_set = |registry: &str, entry: &str| self.holder_set(registry, entry);
        let ctx = crate::loot::LootContext {
            origin,
            item_in_tag: &item_in_tag,
            enchanting: Some(&self.enchanting),
            holder_set: &holder_set,
            ..crate::loot::LootContext::empty()
        };
        self.loot.random_items_in(game_data, table, &ctx, rng, out);
    }

    /// Level of the enchantment `name` on `stack`.
    pub fn enchantment_level(&self, stack: &ItemStack, name: &str) -> i32 {
        let Some(id) = self.enchantment_id(name) else {
            return 0;
        };
        item::enchantments(stack)
            .into_iter()
            .find(|(e, _)| *e == id)
            .map_or(0, |(_, level)| level)
    }

    /// `EnchantmentHelper.getEnchantmentLevel(enchantment, entity)`: the highest level of the
    /// enchantment `name` on the `equipment` of an entity ([`crate::mob::attack::equipment`]) in
    /// the slots it works in (Looting of a killer, whatever entity it is).
    pub fn equipment_enchantment_level(
        &self,
        equipment: &[(item::EquipmentSlot, ItemStack)],
        name: &str,
    ) -> i32 {
        let Some(info) = self
            .enchantment_id(name)
            .and_then(|id| self.enchanting.get(id))
        else {
            return 0;
        };
        equipment
            .iter()
            .filter(|(slot, _)| info.matches_slot(*slot))
            .map(|(_, stack)| self.enchantment_level(stack, name))
            .max()
            .unwrap_or(0)
    }

    /// `EnchantmentHelper.has(stack, PREVENT_ARMOR_CHANGE)` (Curse of Binding).
    #[inline]
    pub fn prevents_armor_change(&self, stack: &ItemStack) -> bool {
        self.enchants.of(stack).any(|(e, _)| e.prevent_armor_change)
    }

    /// `EnchantmentHelper.has(stack, PREVENT_EQUIPMENT_DROP)` (Curse of Vanishing).
    #[inline]
    pub fn prevents_equipment_drop(&self, stack: &ItemStack) -> bool {
        self.enchants
            .of(stack)
            .any(|(e, _)| e.prevent_equipment_drop)
    }

    /// The `minecraft:enchantment` id of the enchantment `name` (qualified).
    #[inline]
    pub fn enchantment_id(&self, name: &str) -> Option<u32> {
        self.enchanting.id(name)
    }

    /// Whether a block (by block id) is in the block tag `tag` (qualified, without `#`), a tag
    /// named by data; code tests built-in tags by handle ([`crate::tags::GameTags::block`]).
    #[inline]
    pub fn block_in_tag(&self, block: u16, tag: &str) -> bool {
        self.tags.block_named(block, tag)
    }

    /// Whether an item is in the item tag `tag` (qualified, without `#`), a tag named by data;
    /// code tests built-in tags by handle ([`crate::tags::GameTags::item`]).
    #[inline]
    pub fn item_in_tag(&self, item: u16, tag: &str) -> bool {
        self.tags.item_named(item, tag)
    }

    /// The entries of the tag `tag` (qualified, without `#`) of `registry` that fit a `u16`, in
    /// tag order; `None` for an unknown tag.
    pub fn tag_entries(&self, registry: &str, tag: &str) -> Option<Vec<u16>> {
        let entries = self.registry_tags.get(registry)?.get(tag)?;
        Some(
            entries
                .iter()
                .filter_map(|&e| u16::try_from(e).ok())
                .collect(),
        )
    }

    /// One holder set entry of `registry` (`"ns:id"` or `"#ns:tag"`) as entry ids, in tag
    /// order; unknown entries give none.
    pub fn holder_set(&self, registry: &str, entry: &str) -> Vec<u32> {
        use hybrid_protocol::components_nbt::RegistryNames;
        let entry = match hybrid_data::registry::HolderSetRef::parse(entry) {
            hybrid_data::registry::HolderSetRef::Tag(tag) => {
                return self
                    .registry_tags
                    .get(registry)
                    .and_then(|tags| tags.get(&*tag))
                    .cloned()
                    .unwrap_or_default();
            }
            hybrid_data::registry::HolderSetRef::Id(id) => id,
        };
        if registry == names::registry::ENCHANTMENT {
            return self.enchantment_id(&entry).into_iter().collect();
        }
        if let Some(r) = hybrid_data::registry::Registry::by_name(registry) {
            return r.id(&entry).map(u32::from).into_iter().collect();
        }
        hybrid_protocol::item::InstalledRegistries
            .entry_id(registry, &entry)
            .and_then(|id| u32::try_from(id).ok())
            .into_iter()
            .collect()
    }
}
