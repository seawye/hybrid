//! The `loot` family: every loot table of the Vanilla data pack rolled the ways the game rolls
//! it (`gen_loot_<table path>`), each roll into its own barrel (block entities and command
//! feedback compared; the tables' random sequences come from the world seed, which both sides
//! share):
//!
//! - every table: `loot insert … loot <table>` as the server and as the player;
//! - block tables of a block: the block mined with an empty hand, shears, a silk touch and a
//!   fortune III pickaxe (`loot insert … mine`);
//! - entity tables of an entity type: the entity's loot as the server and as a player whose
//!   sword has looting III (`loot insert … kill`);
//! - fishing tables: `loot insert … fish` with a luck of the sea III rod;
//! - chest tables: a seeded barrel (`LootTable`, `LootTableSeed`) that a hopper below opens.
//!
//! A loot table type the generator does not know fails the family.

use serde_json::{Value, json};

use super::client::{PLAYER, Pack, Script, name_part, scenario};

/// The loot table types the generator knows.
const TYPES: &[&str] = &[
    "minecraft:archaeology",
    "minecraft:barter",
    "minecraft:block",
    "minecraft:block_interact",
    "minecraft:chest",
    "minecraft:entity",
    "minecraft:entity_interact",
    "minecraft:equipment",
    "minecraft:fishing",
    "minecraft:gift",
    "minecraft:shearing",
];

/// The tools a block table is rolled with (`loot … mine <pos> <tool>`).
const TOOLS: &[&str] = &[
    "minecraft:air",
    "minecraft:shears",
    "minecraft:netherite_pickaxe[enchantments={silk_touch:1}]",
    "minecraft:netherite_pickaxe[enchantments={fortune:3}]",
];

/// Where the barrels stand: a row along x at z = 6.
const ROW_Z: i32 = 6;
const Y: i32 = -60;

pub(super) fn loot() -> Result<Vec<(String, Value)>, String> {
    let pack = Pack::vanilla()?;
    let mut out = Vec::new();
    for (id, table) in pack.files("loot_table")? {
        let kind = table["type"].as_str().unwrap_or("minecraft:generic");
        if !TYPES.contains(&kind) {
            return Err(format!("loot table {id}: unknown type {kind}"));
        }
        out.push((
            format!("gen_loot_{}", name_part(&id)),
            table_scenario(&id, kind),
        ));
    }
    Ok(out)
}

/// The rolls of one table, each into the barrel at (x, -60, 6) for x counting from 0.
struct Rolls {
    script: Script,
    x: i32,
}

impl Rolls {
    /// A barrel for the next roll: its `loot insert` target.
    fn barrel(&mut self) -> String {
        let x = self.x;
        self.x += 1;
        self.script
            .command(format!("setblock {x} {Y} {ROW_Z} minecraft:barrel"));
        format!("{x} {Y} {ROW_Z}")
    }

    fn roll(&mut self, source: &str) {
        let at = self.barrel();
        self.script.command(format!("loot insert {at} {source}"));
        self.script.wait(1);
    }

    fn roll_as_player(&mut self, source: &str) {
        let at = self.barrel();
        self.script.command(format!(
            "execute as {PLAYER} at {PLAYER} run loot insert {at} {source}"
        ));
        self.script.wait(1);
    }
}

fn table_scenario(id: &str, kind: &str) -> Value {
    let mut r = Rolls {
        script: Script::new(),
        x: 0,
    };
    r.script
        .give(0, "minecraft:netherite_sword[enchantments={looting:3}]", 1);
    r.script.wait(1);
    r.roll(&format!("loot {id}"));
    r.roll_as_player(&format!("loot {id}"));
    let path = id.trim_start_matches("minecraft:");
    match kind {
        "minecraft:block" => {
            if let Some(block) = path
                .strip_prefix("blocks/")
                .map(|b| format!("minecraft:{b}"))
                .filter(|b| hybrid_data::block::BlockId::by_name(b).is_some())
            {
                for tool in TOOLS {
                    let (x, y, z) = (r.x, Y + 2, ROW_Z);
                    r.script.command(format!("setblock {x} {y} {z} {block}"));
                    r.roll(&format!("mine {x} {y} {z} {tool}"));
                }
            }
        }
        "minecraft:entity" => {
            if let Some(entity) = path
                .strip_prefix("entities/")
                .map(|e| format!("minecraft:{e}"))
                .filter(|e| hybrid_data::registry::ENTITY_TYPE.id(e).is_some())
            {
                r.script.command(format!(
                    "summon {entity} 8.5 {Y} 12.5 {{NoAI:1b,Tags:[\"loot\"],Silent:1b}}"
                ));
                r.script.wait(1);
                let target = "kill @e[tag=loot,limit=1]";
                r.roll(target);
                r.roll_as_player(target);
            }
        }
        "minecraft:fishing" => r.roll(&format!(
            "fish {id} 3 {Y} 3 minecraft:fishing_rod[enchantments={{luck_of_the_sea:3}}]"
        )),
        "minecraft:chest" => {
            // A hopper below the barrel opens it (`RandomizableContainer.unpackLootTable`
            // with the table's seed).
            let x = r.x;
            r.script
                .command(format!("setblock {x} {Y} {ROW_Z} minecraft:hopper"));
            r.script.command(format!(
                "setblock {x} {} {ROW_Z} minecraft:barrel{{LootTable:\"{id}\",LootTableSeed:42L}}",
                Y + 1
            ));
            r.script.wait(10);
        }
        _ => {}
    }
    let description =
        format!("Generated: loot table {id} ({kind}) rolled the ways the game rolls it.");
    let mut json = scenario(&description, &r.script, 5);
    json["region"] = json!([[-16, -61, -16], [31, -55, 31]]);
    json
}
