//! The `recipes` family: every recipe of the Vanilla data pack made by a client player the way
//! a player makes it, with the recipe book packets, advancements and statistics it causes.
//!
//! - crafting recipes (`gen_recipes_crafting_<id>`): the ingredients are put into a crafting
//!   table's grid one by one with container clicks and the result is shift-clicked; shaped
//!   recipes once in place and once mirrored in the opposite corner. Tag ingredients use the
//!   tag's first item.
//! - cooking recipes (`gen_recipes_<furnace>_<id>`): two inputs in a furnace, blast furnace
//!   or smoker with fuel; after cooking the player shift-clicks the result out (experience,
//!   recipes used). Campfire recipes: the player puts the input on a campfire.
//! - stonecutting (`gen_recipes_stonecutting_<input>`): per input item, every recipe button
//!   of the stonecutter, each result taken by hand, the last one shift-clicked.
//! - smithing (`gen_recipes_smithing_<id>`): template, base and addition clicked into a
//!   smithing table, the result shift-clicked.
//! - brewing (`gen_recipes_brewing_<id>`): three input bottles, the reagent and blaze powder
//!   in a brewing stand; after brewing the player shift-clicks the bottles out.
//!
//! A recipe type the generator does not know fails the family: new types must get a way to
//! be made.

use std::collections::BTreeMap;

use hybrid_protocol::packets::play::serverbound::ContainerInput;
use serde_json::{Value, json};

use super::client::{Pack, STATION, Script, max_stack, name_part, scenario};

/// Fields of a recipe that are no ingredients.
const META: &[&str] = &[
    "type",
    "group",
    "category",
    "result",
    "show_notification",
    "cookingtime",
    "experience",
];

/// Ticks a scenario runs after its last action.
const SETTLE: u32 = 5;

pub(super) fn recipes() -> Result<Vec<(String, Value)>, String> {
    let pack = Pack::vanilla()?;
    let mut out = Vec::new();
    // Stonecutting recipes by input item: how many there are.
    let mut cut: BTreeMap<String, u32> = BTreeMap::new();
    for (id, recipe) in pack.files("recipe")? {
        let kind = recipe["type"].as_str().unwrap_or_default();
        match kind {
            "minecraft:smelting" | "minecraft:blasting" | "minecraft:smoking" => {
                out.push(cooking(&pack, &id, &recipe, kind)?);
            }
            "minecraft:campfire_cooking" => out.push(campfire(&pack, &id, &recipe)?),
            "minecraft:brewing" => out.push(brewing(&pack, &id, &recipe)?),
            "minecraft:stonecutting" => {
                let input = ingredient(&pack, &id, &recipe["ingredient"])?;
                *cut.entry(input).or_default() += 1;
            }
            "minecraft:smithing_transform" | "minecraft:smithing_trim" => {
                out.push(smithing(&pack, &id, &recipe)?);
            }
            k if k.starts_with("minecraft:crafting_") => {
                out.push(crafting(&pack, &id, &recipe, k)?);
            }
            other => return Err(format!("recipe {id}: unknown recipe type {other}")),
        }
    }
    for (input, count) in cut {
        out.push(stonecutting(&input, count));
    }
    Ok(out)
}

fn ingredient(pack: &Pack, id: &str, value: &Value) -> Result<String, String> {
    pack.first_item(value)
        .ok_or_else(|| format!("recipe {id}: no item for ingredient {value}"))
}

/// The item id of a stack text such as `minecraft:iron_pickaxe[damage=100]`.
fn item_id(stack: &str) -> &str {
    stack.split_once('[').map_or(stack, |(id, _)| id)
}

/// The cells (0..9, row by row) of a crafting grid and the stacks they get.
type Grid = Vec<(usize, String)>;

/// The grids of a crafting recipe: one, or two for a shaped recipe (in place and mirrored in
/// the opposite corner).
fn grids(pack: &Pack, id: &str, recipe: &Value, kind: &str) -> Result<Vec<Grid>, String> {
    let item = |v: &Value| ingredient(pack, id, v);
    let in_order = |items: Vec<String>| items.into_iter().enumerate().collect::<Grid>();
    Ok(match kind {
        "minecraft:crafting_shaped" => {
            let rows: Vec<&str> = recipe["pattern"]
                .as_array()
                .map(|p| p.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let height = rows.len();
            let width = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
            if height == 0 || height > 3 || width > 3 {
                return Err(format!("recipe {id}: pattern {rows:?}"));
            }
            let (mut plain, mut mirrored) = (Grid::new(), Grid::new());
            for (y, row) in rows.iter().enumerate() {
                for (x, key) in row.chars().enumerate() {
                    if key == ' ' {
                        continue;
                    }
                    let stack = item(&recipe["key"][key.to_string()])?;
                    plain.push((y * 3 + x, stack.clone()));
                    let (my, mx) = (y + 3 - height, 3 - width + (width - 1 - x));
                    mirrored.push((my * 3 + mx, stack));
                }
            }
            vec![plain, mirrored]
        }
        "minecraft:crafting_shapeless" => vec![in_order(
            recipe["ingredients"]
                .as_array()
                .ok_or_else(|| format!("recipe {id}: no ingredients"))?
                .iter()
                .map(item)
                .collect::<Result<_, _>>()?,
        )],
        // `TippedArrowRecipe`-like: the source in the middle, the material around it.
        "minecraft:crafting_imbue" => {
            let material = item(&recipe["material"])?;
            let mut grid: Grid = (0..9).map(|c| (c, material.clone())).collect();
            grid[4].1 = item(&recipe["source"])?;
            vec![grid]
        }
        // `DecoratedPotRecipe`: back on top, left and right in the middle row, front below.
        "minecraft:crafting_decorated_pot" => vec![
            [(1, "back"), (3, "left"), (5, "right"), (7, "front")]
                .into_iter()
                .map(|(cell, side)| Ok((cell, item(&recipe[side])?)))
                .collect::<Result<_, String>>()?,
        ],
        // `RepairItemRecipe` names no ingredients: two worn tools of one kind.
        "minecraft:crafting_special_repairitem" => vec![vec![
            (0, "minecraft:iron_pickaxe[damage=200]".to_owned()),
            (1, "minecraft:iron_pickaxe[damage=150]".to_owned()),
        ]],
        // Every other crafting recipe lists its ingredients as named fields (a map of them
        // counts with its first entry; numbers, flags and ranges are no ingredients): side by
        // side, in name order.
        _ => {
            let mut items = Vec::new();
            for (field, value) in recipe.as_object().into_iter().flatten() {
                if META.contains(&field.as_str()) {
                    continue;
                }
                let value = match value {
                    Value::Object(map) if map.values().all(Value::is_string) => map.values().next(),
                    Value::String(_) | Value::Array(_) => Some(value),
                    _ => None,
                };
                if let Some(value) = value {
                    items.push(item(value)?);
                }
            }
            if items.is_empty() {
                return Err(format!("recipe {id}: {kind} without ingredients"));
            }
            vec![in_order(items)]
        }
    })
}

/// Player inventory slot `slot` (main 9..=35) in a menu whose own slots are `menu_slots`.
fn menu_slot(menu_slots: usize, slot: usize) -> i16 {
    i16::try_from(menu_slots + slot - 9).unwrap_or(i16::MAX)
}

fn crafting(pack: &Pack, id: &str, recipe: &Value, kind: &str) -> Result<(String, Value), String> {
    let grids = grids(pack, id, recipe, kind)?;
    let mut s = Script::new();
    s.command(format!(
        "setblock {} {} {} minecraft:crafting_table",
        STATION[0], STATION[1], STATION[2]
    ));
    s.wait(1);
    let container = s.open(STATION);
    s.wait(1);
    for grid in &grids {
        // Each cell takes from its own stack in main inventory slot 9 + cell.
        for (cell, stack) in grid {
            let count = max_stack(item_id(stack)).min(64);
            s.give(9 + cell, stack, count);
        }
        s.wait(1);
        for (cell, _) in grid {
            // Crafting menu: result 0, grid 1..=9, then the player's inventory.
            let to = i16::try_from(1 + cell).unwrap_or(1);
            s.place_one(container, menu_slot(10, 9 + cell), to);
        }
        s.wait(1);
        s.click(container, 0, 0, ContainerInput::QuickMove);
        s.wait(1);
        // What is left in the grid goes back to the inventory.
        for cell in 1..=9 {
            s.click(container, cell, 0, ContainerInput::QuickMove);
        }
        s.wait(1);
    }
    s.close(container);
    let description = format!("Generated: recipe {id} ({kind}) crafted on a crafting table.");
    Ok((
        format!("gen_recipes_crafting_{}", name_part(id)),
        with_recipes(scenario(&description, &s, SETTLE)),
    ))
}

/// Recipe scenarios also compare the recipe book packets.
fn with_recipes(mut scenario: Value) -> Value {
    scenario["client_view"] = json!(true);
    scenario["client_recipes"] = json!(true);
    scenario
}

fn cooking(pack: &Pack, id: &str, recipe: &Value, kind: &str) -> Result<(String, Value), String> {
    let block = match kind {
        "minecraft:smelting" => "furnace",
        "minecraft:blasting" => "blast_furnace",
        _ => "smoker",
    };
    let input = ingredient(pack, id, &recipe["ingredient"])?;
    // `AbstractCookingRecipe`: 200 ticks by default, halved by blast furnaces and smokers.
    let default = if kind == "minecraft:smelting" {
        200
    } else {
        100
    };
    let time = recipe["cookingtime"]
        .as_u64()
        .and_then(|t| u32::try_from(t).ok())
        .unwrap_or(default);
    let [x, y, z] = STATION;
    let mut s = Script::new();
    s.command(format!("setblock {x} {y} {z} minecraft:{block}"));
    s.command(format!(
        "item replace block {x} {y} {z} container.0 with {input} 2"
    ));
    s.command(format!(
        "item replace block {x} {y} {z} container.1 with minecraft:coal 4"
    ));
    s.wait(time * 2 + 4);
    let container = s.open(STATION);
    s.wait(1);
    // Furnace menus: input 0, fuel 1, result 2.
    s.click(container, 2, 0, ContainerInput::QuickMove);
    s.wait(1);
    s.close(container);
    let description = format!("Generated: recipe {id} cooked twice in a {block}, taken out.");
    Ok((
        format!("gen_recipes_{block}_{}", name_part(id)),
        with_recipes(scenario(&description, &s, SETTLE)),
    ))
}

fn campfire(pack: &Pack, id: &str, recipe: &Value) -> Result<(String, Value), String> {
    let input = ingredient(pack, id, &recipe["ingredient"])?;
    let time = recipe["cookingtime"]
        .as_u64()
        .and_then(|t| u32::try_from(t).ok())
        .unwrap_or(100);
    let [x, y, z] = STATION;
    let mut s = Script::new();
    s.command(format!("setblock {x} {y} {z} minecraft:campfire"));
    s.give(0, &input, 2);
    s.wait(1);
    s.use_on(STATION);
    s.wait(1);
    s.use_on(STATION);
    s.wait(time + 4);
    let description = format!("Generated: recipe {id}: two inputs put on a campfire.");
    Ok((
        format!("gen_recipes_campfire_{}", name_part(id)),
        with_recipes(scenario(&description, &s, SETTLE)),
    ))
}

/// `BrewingStandBlockEntity.BREW_TIME`.
const BREW_TIME: u32 = 400;

/// A stack of a brewing recipe's `input` or `output`: an item (or tag) with its potion.
fn potion_stack(pack: &Pack, id: &str, part: &Value) -> Result<String, String> {
    let item = ingredient(
        pack,
        id,
        part.get("item").or_else(|| part.get("id")).unwrap_or(part),
    )?;
    let potion = part["potion_contents"]["potions"]
        .as_str()
        .or_else(|| part["components"]["minecraft:potion_contents"]["potion"].as_str());
    Ok(match potion {
        Some(p) => format!("{item}[potion_contents={{potion:\"{p}\"}}]"),
        None => item,
    })
}

fn brewing(pack: &Pack, id: &str, recipe: &Value) -> Result<(String, Value), String> {
    let input = potion_stack(pack, id, &recipe["input"])?;
    let reagent = ingredient(pack, id, &recipe["reagent"]["item"])?;
    let [x, y, z] = STATION;
    let mut s = Script::new();
    s.command(format!("setblock {x} {y} {z} minecraft:brewing_stand"));
    // Brewing stand: bottles 0..=2, ingredient 3, fuel 4.
    for slot in 0..3 {
        s.command(format!(
            "item replace block {x} {y} {z} container.{slot} with {input}"
        ));
    }
    s.command(format!(
        "item replace block {x} {y} {z} container.3 with {reagent}"
    ));
    s.command(format!(
        "item replace block {x} {y} {z} container.4 with minecraft:blaze_powder"
    ));
    s.wait(BREW_TIME + 4);
    let container = s.open(STATION);
    s.wait(1);
    for slot in 0..3 {
        s.click(container, slot, 0, ContainerInput::QuickMove);
    }
    s.wait(1);
    s.close(container);
    let description = format!("Generated: recipe {id} brewed in a brewing stand, taken out.");
    Ok((
        format!("gen_recipes_{}", name_part(id)),
        with_recipes(scenario(&description, &s, SETTLE)),
    ))
}

fn stonecutting(input: &str, recipes: u32) -> (String, Value) {
    let [x, y, z] = STATION;
    let mut s = Script::new();
    s.command(format!("setblock {x} {y} {z} minecraft:stonecutter"));
    s.give(9, input, 64);
    s.wait(1);
    let container = s.open(STATION);
    s.wait(1);
    // Stonecutter menu: input 0, result 1, then the player's inventory (main from 2).
    s.click(container, menu_slot(2, 9), 0, ContainerInput::Pickup);
    s.click(container, 0, 0, ContainerInput::Pickup);
    s.wait(1);
    for button in 0..recipes {
        s.button(container, i32::try_from(button).unwrap_or(0));
        s.click(container, 1, 0, ContainerInput::Pickup);
        let to = 10 + usize::try_from(button).unwrap_or(0) % 26;
        s.click(container, menu_slot(2, to), 0, ContainerInput::Pickup);
        s.wait(1);
    }
    s.click(container, 1, 0, ContainerInput::QuickMove);
    s.wait(1);
    s.close(container);
    let description =
        format!("Generated: all {recipes} stonecutter recipes of {input}, each result taken.");
    (
        format!("gen_recipes_stonecutting_{}", name_part(input)),
        with_recipes(scenario(&description, &s, SETTLE)),
    )
}

fn smithing(pack: &Pack, id: &str, recipe: &Value) -> Result<(String, Value), String> {
    let [x, y, z] = STATION;
    let mut s = Script::new();
    s.command(format!("setblock {x} {y} {z} minecraft:smithing_table"));
    let parts = ["template", "base", "addition"];
    for (i, part) in parts.iter().enumerate() {
        let item = ingredient(pack, id, &recipe[*part])?;
        s.give(9 + i, &item, max_stack(&item).min(2));
    }
    s.wait(1);
    let container = s.open(STATION);
    s.wait(1);
    // Smithing menu: template 0, base 1, addition 2, result 3, then the player's inventory.
    for i in 0..parts.len() {
        let to = i16::try_from(i).unwrap_or(0);
        s.place_one(container, menu_slot(4, 9 + i), to);
    }
    s.wait(1);
    s.click(container, 3, 0, ContainerInput::QuickMove);
    s.wait(1);
    s.close(container);
    let description = format!("Generated: recipe {id} on a smithing table.");
    Ok((
        format!("gen_recipes_smithing_{}", name_part(id)),
        with_recipes(scenario(&description, &s, SETTLE)),
    ))
}
