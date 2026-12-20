//! Parity scenarios generated from the game's registries (`cargo xtask parity fuzz --generate
//! <family>`): instead of being written by hand, one small scenario per block, item and mob
//! and situation, so new content of a version is covered without anyone writing a scenario.
//!
//! Families ([`FAMILIES`]):
//!
//! - `blocks`: every block (not air or the moving piston) is placed next to a player, gets a
//!   neighbour placed and removed, is clicked with an empty hand and hit; variants: on its own
//!   (`plain`), with a water source next to it (`water`), pushed by a piston (`piston`) and
//!   next to an exploding TNT (`explosion`).
//! - `items`: every item is used in the air and released, used on the ground, used on a cow
//!   and hit the cow with.
//! - `mobs`: every summonable mob lives 300 ticks in a pen: on grass by day (`day`), at night
//!   (`night`), in water (`water`) and next to a survival player (`player`).
//!
//!
//! The game-system families come from the Vanilla data pack and registries and are played by
//! a client player that sends a real client's packets (`player_state`, `progress_state`,
//! block entities and command feedback in every frame):
//!
//! - `recipes`: every recipe made the way a player makes it ([`recipes`]).
//! - `menus`: every menu worked with every class of container click ([`menus`]).
//! - `loot`: every loot table rolled the ways the game rolls it ([`loot`]).
//! - `advancements`: every advancement granted, and its criteria done ([`advancements`]).
//! - `scoreboard`: objectives of every criterion, display slots, team options and game rules
//!   ([`scoreboard`]).
//! - `gamemodes`: every game mode and hardcore doing every kind of thing a player does
//!   ([`gamemodes`]).
//! - `vehicles`: every minecart, boat and rideable mob doing every kind of thing a vehicle
//!   does: tracks, collisions, crowds, falls, riders, menus, chunk borders and portals
//!   ([`vehicles`]).
//! - `redstone`: item sorters, piston doors, multi-piston extenders, flying machines, a world
//!   eater, zero-tick pulses and update-order races in every rotation and mirrored, at chunk
//!   and section borders, negative and far coordinates and the world's height limits, and
//!   random connected circuits from a seed ([`redstone`]).
//!
//! A family meets content it does not know (a new recipe or loot table type, menu, trigger or
//! vehicle) with an error, so a new version cannot leave it out unnoticed.
//!
//! Names are `gen_<family>_<variant>_<registry path>`. `shard` (`k/n`) keeps every n-th
//! scenario from the k-th on, to spread a family over several runs.

mod advancements;
mod client;
mod gamemodes;
mod loot;
mod menus;
mod recipes;
mod redstone;
mod scoreboard;
mod vehicles;

use serde_json::{Value, json};

/// The start of every generated scenario's name.
pub const PREFIX: &str = "gen_";

/// The families [`family`] generates.
pub const FAMILIES: &[&str] = &[
    "blocks",
    "items",
    "mobs",
    "recipes",
    "menus",
    "loot",
    "advancements",
    "scoreboard",
    "gamemodes",
    "vehicles",
    "redstone",
];

/// Blocks no player can have in a world.
const TECHNICAL_BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:cave_air",
    "minecraft:void_air",
    "minecraft:moving_piston",
];

/// A part of a family: every `count`-th scenario from the `index`-th on (`k/n`).
#[derive(Clone, Copy, Debug)]
pub struct Shard {
    pub index: usize,
    pub count: usize,
}

impl Shard {
    /// All scenarios.
    pub const ALL: Shard = Shard { index: 0, count: 1 };

    /// `k/n` with `k < n`.
    pub fn parse(text: &str) -> Result<Shard, String> {
        let bad = || format!("shard {text}: not k/n with k < n");
        let (k, n) = text.split_once('/').ok_or_else(bad)?;
        let (index, count) = (
            k.parse::<usize>().map_err(|_| bad())?,
            n.parse::<usize>().map_err(|_| bad())?,
        );
        if index >= count {
            return Err(bad());
        }
        Ok(Shard { index, count })
    }

    fn keeps(self, i: usize) -> bool {
        i % self.count == self.index
    }
}

/// The scenarios of family `name` in `shard`: name and scenario JSON.
pub fn family(name: &str, shard: Shard) -> Result<Vec<(String, Value)>, String> {
    let all = match name {
        "blocks" => blocks(),
        "items" => items(),
        "mobs" => mobs(),
        "recipes" => recipes::recipes()?,
        "menus" => menus::menus()?,
        "loot" => loot::loot()?,
        "advancements" => advancements::advancements()?,
        "scoreboard" => scoreboard::scoreboard()?,
        "gamemodes" => gamemodes::gamemodes()?,
        "vehicles" => vehicles::vehicles_family()?,
        "redstone" => redstone::redstone(),
        other => {
            return Err(format!(
                "unknown family {other} (known: {})",
                FAMILIES.join(", ")
            ));
        }
    };
    Ok(all
        .into_iter()
        .enumerate()
        .filter(|(i, _)| shard.keeps(*i))
        .map(|(_, s)| s)
        .collect())
}

/// `minecraft:oak_log` → `oak_log`.
fn path(name: &str) -> &str {
    name.split_once(':').map_or(name, |(_, p)| p)
}

fn player(x: f64, z: f64) -> Value {
    json!({"name": "steve", "type": "minecraft:player", "pos": [x, -60.0, z]})
}

/// Walls of stone around the 16 × 16 pen at the origin, three blocks high.
fn pen() -> Vec<Value> {
    [
        ([0, -60, 0], [15, -58, 0]),
        ([0, -60, 15], [15, -58, 15]),
        ([0, -60, 0], [0, -58, 15]),
        ([15, -60, 0], [15, -58, 15]),
    ]
    .into_iter()
    .map(|(from, to)| json!({"op": "fill", "from": from, "to": to, "block": "minecraft:stone"}))
    .collect()
}

fn blocks() -> Vec<(String, Value)> {
    let names = hybrid_data::block::BLOCKS
        .iter()
        .map(|b| b.name)
        .filter(|n| !TECHNICAL_BLOCKS.contains(n));
    let mut out = Vec::new();
    for name in names {
        for variant in ["plain", "water", "piston", "explosion"] {
            out.push((
                format!("gen_blocks_{variant}_{}", path(name)),
                block_scenario(name, variant),
            ));
        }
    }
    out
}

/// The block at (3, -60, 3) next to a player at (3.5, -60, 0.5).
fn block_scenario(name: &str, variant: &str) -> Value {
    let at = [3, -60, 3];
    let mut actions = vec![
        json!({"tick": 1, "op": "place", "pos": at, "block": name}),
        json!({"tick": 3, "op": "place", "pos": [4, -60, 3], "block": "minecraft:stone"}),
        json!({"tick": 5, "op": "use", "entity": "steve", "item": "minecraft:air", "pos": at}),
        json!({"tick": 8, "op": "attack", "entity": "steve", "pos": at}),
        json!({"tick": 12, "op": "place", "pos": [4, -60, 3], "block": "minecraft:air"}),
    ];
    let mut setup = Vec::new();
    match variant {
        "water" => actions.push(
            json!({"tick": 15, "op": "place", "pos": [2, -60, 3], "block": "minecraft:water"}),
        ),
        "piston" => {
            setup.push(json!({"op": "set", "pos": [1, -60, 3],
                "block": "minecraft:piston[facing=east]"}));
            actions.push(json!({"tick": 15, "op": "place", "pos": [2, -60, 3], "block": name}));
            actions.push(json!({"tick": 17, "op": "place", "pos": [0, -60, 3],
                "block": "minecraft:redstone_block"}));
        }
        "explosion" => actions.push(json!({"tick": 15, "op": "command",
            "command": "summon minecraft:tnt 3.5 -60 5.5 {fuse:1}"})),
        _ => {}
    }
    json!({
        "description": format!("Generated: {name} placed, updated, used, hit ({variant})."),
        "tier": "bulk",
        "region": [[0, -61, 0], [7, -56, 7]],
        "ticks": 40,
        "block_entities": true,
        "player_state": true,
        "setup": setup,
        "entities": [player(3.5, 0.5)],
        "actions": actions,
    })
}

fn items() -> Vec<(String, Value)> {
    hybrid_data::item::ITEMS
        .iter()
        .map(|i| i.name)
        .filter(|n| *n != "minecraft:air")
        .map(|name| (format!("gen_items_use_{}", path(name)), item_scenario(name)))
        .collect()
}

/// A player with `name` in its hand, a cow in front of it.
fn item_scenario(name: &str) -> Value {
    json!({
        "description": format!("Generated: {name} used in the air, on the ground and on a cow, \
            and hit the cow with."),
        "tier": "bulk",
        "region": [[0, -61, 0], [7, -56, 7]],
        "ticks": 40,
        "player_state": true,
        "entities": [
            player(3.5, 1.5),
            {"name": "cow", "type": "minecraft:cow", "pos": [3.5, -60.0, 3.5], "seed": 1},
        ],
        "actions": [
            {"tick": 1, "op": "use_item", "entity": "steve", "item": name},
            {"tick": 5, "op": "release_item", "entity": "steve"},
            {"tick": 8, "op": "use", "entity": "steve", "item": name, "pos": [3, -61, 2]},
            {"tick": 12, "op": "interact", "entity": "steve", "item": name, "target": "cow"},
            {"tick": 16, "op": "attack_entity", "entity": "steve", "item": name,
             "target": "cow"},
        ],
    })
}

fn mobs() -> Vec<(String, Value)> {
    let names = hybrid_data::entity::ENTITY_TYPES
        .iter()
        .filter(|t| t.summonable && t.category != "misc" && !t.attributes.is_empty())
        .map(|t| t.name);
    let mut out = Vec::new();
    for name in names {
        for variant in ["day", "night", "water", "player"] {
            out.push((
                format!("gen_mobs_{variant}_{}", path(name)),
                mob_scenario(name, variant),
            ));
        }
    }
    out
}

/// The mob in the pen at the origin.
fn mob_scenario(name: &str, variant: &str) -> Value {
    let mut setup = pen();
    if variant == "water" {
        setup.push(
            json!({"op": "fill", "from": [1, -60, 1], "to": [14, -59, 14],
            "block": "minecraft:water"}),
        );
    }
    let mut entities = Vec::new();
    if variant == "player" {
        entities.push(player(7.5, 12.5));
    }
    entities.push(json!({"name": "mob", "type": name, "pos": [7.5, -60.0, 7.5], "seed": 11}));
    json!({
        "description": format!("Generated: {name} for 300 ticks in a pen ({variant})."),
        "tier": "bulk",
        "time": if variant == "night" { 18000 } else { 6000 },
        "region": [[0, -61, 0], [15, -56, 15]],
        "ticks": 300,
        "setup": setup,
        "entities": entities,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_parse_as_scenarios() {
        for name in FAMILIES {
            let all = family(name, Shard::ALL).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(all.len() > 50, "{name}: {}", all.len());
            let names: std::collections::BTreeSet<&String> = all.iter().map(|s| &s.0).collect();
            assert_eq!(names.len(), all.len(), "{name}: scenario names repeat");
            for (scenario, json) in &all {
                crate::scenario::Scenario::parse(scenario, &json.to_string())
                    .unwrap_or_else(|e| panic!("{scenario}: {e}"));
            }
            println!("{name}: {} scenarios", all.len());
        }
        let half = family("items", Shard::parse("1/2").unwrap()).unwrap().len();
        let all = family("items", Shard::ALL).unwrap().len();
        assert_eq!(half, all / 2);
    }
}
