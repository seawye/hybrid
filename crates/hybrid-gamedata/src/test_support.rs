//! Game data of the Vanilla data pack for tests (feature `test-support`).

#![allow(
    clippy::expect_used,
    reason = "test support: tests fail on a missing Vanilla data pack"
)]

use hybrid_data::names;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use crate::GameData;
use crate::recipe::Recipes;

/// Game data with the Vanilla recipes, enchantments, banner patterns, trades and tags (once per
/// test binary).
pub fn vanilla_data() -> std::sync::Arc<GameData> {
    static DATA: OnceLock<Arc<GameData>> = OnceLock::new();
    let data = DATA.get_or_init(|| {
        let cache = hybrid_platform::env::var_os("HYBRID_CACHE").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
            PathBuf::from,
        );
        let jar = hybrid_platform::env::var_os("HYBRID_SERVER_JAR").map(PathBuf::from);
        let pack = hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
            .expect("Vanilla data pack (set HYBRID_SERVER_JAR for an offline copy)");
        let packs = hybrid_datapack::load(&[pack.as_path()]).expect("load Vanilla data pack");
        let tag = |t: &str| -> Option<Vec<u16>> {
            packs.tag_ids(names::registry::ITEM, t).ok().map(|ids| {
                ids.into_iter()
                    .filter_map(|i| u16::try_from(i).ok())
                    .collect()
            })
        };
        let recipes = Recipes::load(packs.roots(), &tag);
        let registry = |name: &str| -> Vec<(String, serde_json::Value)> {
            packs
                .registry(name)
                .map(|r| {
                    r.entries()
                        .iter()
                        .map(|e| {
                            (
                                e.id.clone(),
                                serde_json::from_str(e.json.get()).unwrap_or_default(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let entries = registry(names::registry::ENCHANTMENT);
        let mut enchanting =
            crate::enchant::Enchanting::load(&entries, &|t| tag(t).unwrap_or_default(), &|t| {
                packs
                    .tag_ids(names::registry::ENCHANTMENT, t)
                    .unwrap_or_default()
            });
        let names = |r: &str| registry(r).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        enchanting.set_trims(
            &names(names::registry::TRIM_MATERIAL),
            &names(names::registry::TRIM_PATTERN),
        );
        let banner_patterns = crate::banner::BannerPatterns {
            names: names(names::registry::BANNER_PATTERN),
            tags: packs
                .tags(names::registry::BANNER_PATTERN)
                .map(|tags| {
                    tags.keys()
                        .map(|t| {
                            let ids = packs
                                .tag_ids(names::registry::BANNER_PATTERN, t)
                                .unwrap_or_default();
                            (t.clone(), ids)
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let registry_tags = packs
            .tagged_registries()
            .map(|registry| {
                let tags = packs
                    .tags(registry)
                    .map(|tags| {
                        tags.keys()
                            .map(|t| (t.clone(), packs.tag_ids(registry, t).unwrap_or_default()))
                            .collect()
                    })
                    .unwrap_or_default();
                (registry.to_owned(), tags)
            })
            .collect();
        let trades = crate::trading::data::TradeData::load(
            &registry(names::registry::VILLAGER_TRADE),
            &registry(names::registry::TRADE_SET),
            &|t| {
                packs
                    .tag_ids(names::registry::VILLAGER_TRADE, t)
                    .unwrap_or_default()
            },
            &|id| {
                packs
                    .registry(names::registry::VILLAGER_TRADE)
                    .and_then(|r| r.id_of(id))
                    .and_then(|i| u32::try_from(i).ok())
            },
            None,
        );
        let registry_tags: std::collections::HashMap<
            String,
            std::collections::HashMap<String, Vec<u32>>,
        > = registry_tags;
        Arc::new(GameData {
            trades: Arc::new(trades),
            loot: Arc::new(crate::loot::LootTables::empty()),
            recipes: Arc::new(recipes),
            enchanting: Arc::new(enchanting),
            banner_patterns,
            tags: crate::tags::GameTags::build(&registry_tags),
            registry_tags: Arc::new(registry_tags),
            ..GameData::default()
        })
    });
    Arc::clone(data)
}
