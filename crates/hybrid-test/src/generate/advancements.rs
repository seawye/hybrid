//! The `advancements` family: every advancement of the Vanilla data pack (the recipe
//! advancements come with the `recipes` family, which makes their recipes):
//!
//! - `gen_advancements_grant_<path>`: granted (rewards: experience, loot, recipes, functions;
//!   parents shown), revoked, then granted criterion by criterion.
//! - `gen_advancements_criteria_<path>`: the player does what each criterion's trigger waits
//!   for, built from the criterion's conditions ([`DRIVEN`]): items picked up, food eaten,
//!   effects, mobs killed and hurt, blocks placed and used, dimensions entered, falls,
//!   totems. Advancements with no such criterion have no such scenario.
//!
//! A trigger the generator neither drives nor lists in [`NOT_DRIVEN`] fails the family.

use serde_json::{Value, json};
use hybrid_protocol::packets::play::serverbound::{Hand, UseItem};

use super::client::{PLAYER, Pack, Script, name_part, scenario};

/// Triggers a criterion scenario drives.
const DRIVEN: &[&str] = &[
    "minecraft:inventory_changed",
    "minecraft:consume_item",
    "minecraft:using_item",
    "minecraft:player_killed_entity",
    "minecraft:player_hurt_entity",
    "minecraft:entity_hurt_player",
    "minecraft:entity_killed_player",
    "minecraft:effects_changed",
    "minecraft:changed_dimension",
    "minecraft:enter_block",
    "minecraft:placed_block",
    "minecraft:item_used_on_block",
    "minecraft:levitation",
    "minecraft:fall_from_height",
    "minecraft:used_totem",
    "minecraft:recipe_unlocked",
    "minecraft:tick",
];

/// Triggers that need more than one player action can build from the conditions (breeding,
/// taming, structures and biomes, trading, raids, brewing…): only granted.
const NOT_DRIVEN: &[&str] = &[
    "minecraft:impossible",
    "minecraft:location",
    "minecraft:recipe_crafted",
    "minecraft:crafter_recipe_crafted",
    "minecraft:bred_animals",
    "minecraft:tame_animal",
    "minecraft:player_generates_container_loot",
    "minecraft:player_interacted_with_entity",
    "minecraft:filled_bucket",
    "minecraft:fishing_rod_hooked",
    "minecraft:summoned_entity",
    "minecraft:killed_by_arrow",
    "minecraft:villager_trade",
    "minecraft:thrown_item_picked_up_by_entity",
    "minecraft:thrown_item_picked_up_by_player",
    "minecraft:construct_beacon",
    "minecraft:target_hit",
    "minecraft:started_riding",
    "minecraft:spear_mobs",
    "minecraft:slide_down_block",
    "minecraft:slept_in_bed",
    "minecraft:shot_crossbow",
    "minecraft:ride_entity_in_lava",
    "minecraft:player_sheared_equipment",
    "minecraft:nether_travel",
    "minecraft:lightning_strike",
    "minecraft:kill_mob_near_sculk_catalyst",
    "minecraft:item_durability_changed",
    "minecraft:hero_of_the_village",
    "minecraft:voluntary_exile",
    "minecraft:fall_after_explosion",
    "minecraft:cured_zombie_villager",
    "minecraft:channeled_lightning",
    "minecraft:brewed_potion",
    "minecraft:enchanted_item",
    "minecraft:bee_nest_destroyed",
    "minecraft:avoid_vibration",
    "minecraft:allay_drop_item_on_block",
    "minecraft:used_ender_eye",
    "minecraft:default_block_use",
    "minecraft:any_block_use",
];

pub(super) fn advancements() -> Result<Vec<(String, Value)>, String> {
    for trigger in hybrid_data::registry::TRIGGER_TYPE.entries {
        if !DRIVEN.contains(trigger) && !NOT_DRIVEN.contains(trigger) {
            return Err(format!("trigger {trigger}: neither driven nor listed"));
        }
    }
    let pack = Pack::vanilla()?;
    let mut out = Vec::new();
    for (id, advancement) in pack.files("advancement")? {
        if id.starts_with("minecraft:recipes/") {
            continue;
        }
        let criteria = advancement["criteria"]
            .as_object()
            .ok_or_else(|| format!("advancement {id}: no criteria"))?;
        out.push((
            format!("gen_advancements_grant_{}", name_part(&id)),
            grant(&id, criteria.keys()),
        ));
        let mut s = Script::new();
        let mut driven = 0;
        for (i, (name, criterion)) in criteria.iter().enumerate() {
            let trigger = criterion["trigger"].as_str().unwrap_or_default();
            if NOT_DRIVEN.contains(&trigger) {
                continue;
            }
            if !DRIVEN.contains(&trigger) {
                return Err(format!(
                    "advancement {id}: criterion {name}: unknown trigger {trigger}"
                ));
            }
            if drive(&pack, &mut s, trigger, &criterion["conditions"], i) {
                driven += 1;
            }
        }
        if driven > 0 {
            let description = format!("Generated: the criteria of advancement {id} done.");
            let mut json = scenario(&description, &s, 10);
            json["entities"][0]["food"] = json!(4);
            out.push((
                format!("gen_advancements_criteria_{}", name_part(&id)),
                json,
            ));
        }
    }
    Ok(out)
}

fn grant<'a>(id: &str, criteria: impl Iterator<Item = &'a String>) -> Value {
    let mut s = Script::new();
    s.command(format!("advancement grant {PLAYER} only {id}"));
    s.wait(2);
    s.command(format!("advancement revoke {PLAYER} only {id}"));
    s.wait(2);
    for criterion in criteria {
        s.command(format!("advancement grant {PLAYER} only {id} {criterion}"));
        s.wait(1);
    }
    let description = format!("Generated: advancement {id} granted, revoked, granted by criteria.");
    scenario(&description, &s, 5)
}

/// The first value under a key `key` anywhere in `v`.
fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(map) => map.iter().find_map(|(k, inner)| {
            if k == key {
                Some(inner)
            } else {
                find(inner, key)
            }
        }),
        Value::Array(list) => list.iter().find_map(|e| find(e, key)),
        _ => None,
    }
}

/// The first entry a value under `key` names (`id`, a list of them; no tags).
fn find_id(v: &Value, key: &str) -> Option<String> {
    match find(v, key)? {
        Value::String(s) if !s.starts_with('#') => Some(s.clone()),
        Value::Array(list) => list.iter().find_map(|e| e.as_str()).map(str::to_owned),
        _ => None,
    }
}

/// The item of an item predicate somewhere in `v` (a tag gives its first item).
fn item(pack: &Pack, v: &Value) -> Option<String> {
    pack.first_item(find(v, "items")?)
}

/// The actions that meet a criterion of `trigger` with `conditions`; whether there are any.
/// `i` numbers the criterion (its entities' tag).
fn drive(pack: &Pack, s: &mut Script, trigger: &str, conditions: &Value, i: usize) -> bool {
    let tag = format!("c{i}");
    let summon = |s: &mut Script, entity: &str| {
        s.command(format!(
            "summon {entity} 2.5 -60 5.5 {{NoAI:1b,Silent:1b,Tags:[\"{tag}\"]}}"
        ));
    };
    let mob = || find_id(conditions, "type").filter(|t| t.starts_with("minecraft:"));
    match trigger {
        "minecraft:inventory_changed" => {
            let Some(item) = item(pack, conditions) else {
                return false;
            };
            s.give(9 + i % 27, &item, 1);
        }
        "minecraft:consume_item" | "minecraft:using_item" => {
            let Some(item) = item(pack, conditions) else {
                return false;
            };
            s.give(0, &item, 1);
            s.wait(1);
            s.packet(
                &UseItem {
                    hand: Hand::MainHand,
                    sequence: 0,
                    y_rot: 0.0,
                    x_rot: 30.0,
                },
                None,
            );
            s.wait(45);
        }
        "minecraft:player_killed_entity" | "minecraft:player_hurt_entity" => {
            let Some(entity) = mob() else { return false };
            summon(s, &entity);
            let amount = if trigger == "minecraft:player_hurt_entity" {
                1
            } else {
                1000
            };
            s.command(format!(
                "damage @e[tag={tag},limit=1] {amount} minecraft:player_attack by {PLAYER}"
            ));
            s.wait(25);
        }
        "minecraft:entity_hurt_player" | "minecraft:entity_killed_player" => {
            let Some(entity) = mob() else { return false };
            summon(s, &entity);
            let amount = if trigger == "minecraft:entity_hurt_player" {
                1
            } else {
                1000
            };
            s.command(format!(
                "damage {PLAYER} {amount} minecraft:mob_attack by @e[tag={tag},limit=1]"
            ));
            s.wait(5);
        }
        "minecraft:effects_changed" => {
            let Some(effects) = find(conditions, "effects").and_then(Value::as_object) else {
                return false;
            };
            for effect in effects.keys() {
                s.command(format!("effect give {PLAYER} {effect} 30"));
            }
        }
        "minecraft:changed_dimension" => {
            let to = find_id(conditions, "to").unwrap_or_else(|| "minecraft:the_nether".to_owned());
            s.command(format!("execute in {to} run tp {PLAYER} 0.5 100 0.5"));
            s.wait(5);
            s.command(format!(
                "execute in minecraft:overworld run tp {PLAYER} 2.5 -60 2.5"
            ));
        }
        "minecraft:enter_block" => {
            let Some(block) = find_id(conditions, "block") else {
                return false;
            };
            s.command(format!("setblock 2 -60 2 {block}"));
            s.wait(2);
            s.command("setblock 2 -60 2 minecraft:air");
        }
        "minecraft:placed_block" | "minecraft:item_used_on_block" => {
            let used = item(pack, conditions).or_else(|| find_id(conditions, "blocks"));
            let Some(used) = used else { return false };
            if trigger == "minecraft:item_used_on_block"
                && let Some(block) = find_id(conditions, "blocks")
            {
                s.command(format!("setblock 2 -61 4 {block}"));
            }
            s.give(0, &used, 1);
            s.wait(1);
            s.use_on([2, -61, 4]);
            s.wait(1);
            s.command("setblock 2 -60 4 minecraft:air");
            s.command("setblock 2 -61 4 minecraft:stone");
        }
        "minecraft:levitation" => {
            s.command(format!("effect give {PLAYER} minecraft:levitation 2 5"));
            s.wait(60);
        }
        "minecraft:fall_from_height" => {
            s.command(format!("tp {PLAYER} 2.5 -36 2.5"));
            s.wait(60);
        }
        "minecraft:used_totem" => {
            s.command(format!(
                "item replace entity {PLAYER} weapon.offhand with minecraft:totem_of_undying"
            ));
            s.command(format!("damage {PLAYER} 1000 minecraft:generic"));
        }
        "minecraft:recipe_unlocked" => {
            let Some(recipe) = find_id(conditions, "recipe") else {
                return false;
            };
            s.command(format!("recipe give {PLAYER} {recipe}"));
        }
        // `tick`: every tick.
        _ => {}
    }
    s.wait(1);
    true
}
