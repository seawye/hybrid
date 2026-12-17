//! The villager fixes of 1.14 to 1.16: villager data (1918), levels and experience (1955),
//! gossips (1963, 2516), memories (2505), follow range (2533) and the trades (`1451_7`).

use hybrid_nbt::{Compound, Tag};

use super::{item, namespaced};
use crate::{Ctx, compound_mut, double_or, get_str, int_or, list, list_mut, number};

/// `VillagerRebuildLevelAndXpFix.LEVEL_XP_THRESHOLDS`.
const LEVEL_XP: [i32; 5] = [0, 10, 50, 100, 150];

/// The villager fixes of one version step.
pub(super) fn step(c: &mut Compound, key: i32, id: &str) {
    let villager = id == "minecraft:villager";
    let zombie = id == "minecraft:zombie_villager";
    match key {
        1918_0 if villager || zombie => villager_data(c),
        // `VillagerRebuildLevelAndXpFix`.
        1955_0 if villager => {
            let mut level = villager_level(c, 0);
            if level == 0 || level == 1 {
                let offers = c
                    .get("Offers")
                    .and_then(Tag::as_compound)
                    .map_or(0, |offers| list(offers, "Recipes").len());
                level = i32::try_from(offers / 2).unwrap_or(i32::MAX).clamp(1, 5);
                if level > 1
                    && let Some(data) = compound_mut(c, "VillagerData")
                {
                    data.insert("level", level);
                }
            }
            if c.get("Xp").and_then(number).is_none() {
                c.insert("Xp", min_xp(level));
            }
        }
        // `ZombieVillagerRebuildXpFix`.
        1955_0 if zombie => {
            if c.get("Xp").and_then(number).is_none() {
                let level = villager_level(c, 1);
                c.insert("Xp", min_xp(level));
            }
        }
        // `RemoveGolemGossipFix`.
        1963_0 if villager => {
            if let Some(Tag::List(gossips)) = c.get_mut("Gossips") {
                gossips.0.retain(|gossip| {
                    gossip
                        .as_compound()
                        .and_then(|g| get_str(g, "Type"))
                        .is_none_or(|kind| kind != "golem")
                });
            }
        }
        // `MemoryExpiryDataFix`.
        2505_0 if villager => {
            if let Some(brain) = compound_mut(c, "Brain")
                && let Some(memories) = compound_mut(brain, "memories")
            {
                for (_, memory) in memories.iter_mut() {
                    let value = std::mem::replace(memory, Tag::Byte(0));
                    *memory = Tag::Compound(Compound::new().with("value", value));
                }
            }
        }
        // `GossipUUIDFix`.
        2516_0 if villager || zombie => {
            for gossip in list_mut(c, "Gossips").into_iter().flatten() {
                if let Tag::Compound(gossip) = gossip {
                    super::uuid::replace_least_most(gossip, "Target", "Target");
                }
            }
        }
        // `VillagerFollowRangeFix`.
        2533_0 if villager => {
            for attribute in list_mut(c, "Attributes").into_iter().flatten() {
                if let Tag::Compound(attribute) = attribute
                    && get_str(attribute, "Name") == Some("generic.follow_range")
                    && double_or(attribute.get("Base"), 0.0) == 16.0
                {
                    attribute.insert("Base", 48.0f64);
                }
            }
        }
        _ => {}
    }
}

/// `VillagerData.level` (`asInt(default)`).
fn villager_level(c: &Compound, default: i32) -> i32 {
    let level = c
        .get("VillagerData")
        .and_then(Tag::as_compound)
        .and_then(|data| data.get("level"));
    int_or(level, default)
}

/// `VillagerRebuildLevelAndXpFix.getMinXpPerLevel`.
fn min_xp(level: i32) -> i32 {
    let index = usize::try_from(level.wrapping_sub(1)).unwrap_or(0).min(4);
    LEVEL_XP[index]
}

/// `VillagerDataFix` (1918): profession and career of 1.13 become `VillagerData`.
fn villager_data(c: &mut Compound) {
    let profession = int_or(c.get("Profession"), 0);
    let career = int_or(c.get("Career"), 0);
    let level = c.get("CareerLevel").cloned().unwrap_or(Tag::Int(1));
    let name = match profession {
        0 => match career {
            2 => "minecraft:fisherman",
            3 => "minecraft:shepherd",
            4 => "minecraft:fletcher",
            _ => "minecraft:farmer",
        },
        1 if career == 2 => "minecraft:cartographer",
        1 => "minecraft:librarian",
        2 => "minecraft:cleric",
        3 => match career {
            2 => "minecraft:weaponsmith",
            3 => "minecraft:toolsmith",
            _ => "minecraft:armorer",
        },
        4 if career == 2 => "minecraft:leatherworker",
        4 => "minecraft:butcher",
        5 => "minecraft:nitwit",
        _ => "minecraft:none",
    };
    for key in ["Profession", "Career", "CareerLevel"] {
        c.remove(key);
    }
    let data = Compound::new()
        .with("type", "minecraft:plains")
        .with("profession", name)
        .with("level", level);
    c.insert("VillagerData", data);
}

/// The items of the trades (`Offers.Recipes[]`, `VILLAGER_TRADE`). `VillagerTradeFix` (`1451_7`)
/// turns the carved pumpkins the item flattening (`1451_4`) made of the trades' pumpkins back
/// into pumpkins; no item fix after it tells the two apart, so it runs after the item walk.
pub(super) fn trades(c: &mut Compound, cx: Ctx) {
    let Some(offers) = compound_mut(c, "Offers") else {
        return;
    };
    for trade in list_mut(offers, "Recipes").into_iter().flatten() {
        let Tag::Compound(trade) = trade else {
            continue;
        };
        for field in ["buy", "buyB", "sell"] {
            let Some(stack) = trade.get_mut(field) else {
                continue;
            };
            item::item(stack, cx);
            if cx.runs(1451_7)
                && let Tag::Compound(stack) = stack
                && let Some(Tag::String(id)) = stack.get_mut("id")
                && namespaced(id) == "minecraft:carved_pumpkin"
            {
                "minecraft:pumpkin".clone_into(id);
            }
        }
    }
}
