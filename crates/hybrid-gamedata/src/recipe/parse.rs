//! Parsing of recipe JSON: ingredients, results, components and shaped patterns.

use super::{Crafting, Ingredient, PatchEntry};
use serde_json::Value;
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, ITEM, MOB_EFFECT};
use hybrid_item::item::ItemStack;
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::components::ids as components;
use std::collections::HashMap;

pub(super) fn item_id(name: &str) -> Result<u16, String> {
    ITEM.id(name).ok_or_else(|| format!("unknown item {name}"))
}

pub(super) fn count_of(v: &Value) -> i32 {
    v.get("count")
        .and_then(Value::as_i64)
        .and_then(|n| i32::try_from(n).ok())
        .unwrap_or(1)
}

/// The ingredient key of plugin recipes' exact stacks (Bukkit's `ExactChoice`), which no
/// Vanilla recipe file has: `{"hybrid:stacks": ["<item stack SNBT>", ...]}`. SNBT keeps the
/// components' NBT types, which matching compares.
pub const EXACT_STACKS: &str = "hybrid:stacks";

/// The most exact stacks of one ingredient.
const MAX_EXACT_STACKS: usize = 256;

/// An ingredient of exact stacks ([`EXACT_STACKS`]).
fn exact_ingredient(list: &Value) -> Result<Ingredient, String> {
    let list = list.as_array().ok_or("bad exact stacks")?;
    if list.is_empty() || list.len() > MAX_EXACT_STACKS {
        return Err("bad number of exact stacks".to_owned());
    }
    let mut stacks = Vec::with_capacity(list.len());
    for e in list {
        let snbt = e.as_str().ok_or("bad exact stack")?;
        let c = hybrid_nbt::snbt::parse_compound(snbt)
            .map_err(|e| format!("exact stack SNBT: {e}"))?;
        let stack = hybrid_item::item_nbt::stack_from_nbt(&c);
        if stack.is_empty() {
            return Err("empty or unknown exact stack".to_owned());
        }
        stacks.push(stack);
    }
    let mut items: Vec<u16> = stacks.iter().map(|s| s.item).collect();
    items.sort_unstable();
    items.dedup();
    Ok(Ingredient {
        items: items.into_boxed_slice(),
        tag: None,
        listed: None,
        exact: Some(stacks.into_boxed_slice()),
    })
}

/// An `Ingredient` (a holder set of items): `"id"`, `"#tag"` or a list of ids; for plugin
/// recipes also exact stacks ([`EXACT_STACKS`]).
pub(super) fn ingredient(
    v: &Value,
    tag: &dyn Fn(&str) -> Option<Vec<u16>>,
) -> Result<Ingredient, String> {
    if let Some(list) = v.get(EXACT_STACKS) {
        return exact_ingredient(list);
    }
    let mut name = None;
    let mut items: Vec<u16> = match v {
        Value::String(s) => match HolderSetRef::parse(s) {
            HolderSetRef::Tag(t) => {
                let t: Box<str> = t.into();
                // `ExtraCodecs.nonEmptyHolderSet` only rejects empty direct lists: an existing
                // but empty tag is an ingredient that never matches.
                let items =
                    tag(&t).ok_or_else(|| format!("Missing tag: '{t}' in 'minecraft:item'"))?;
                name = Some(t);
                items
            }
            HolderSetRef::Id(_) => vec![item_id(s)?],
        },
        Value::Array(list) => list
            .iter()
            .map(|e| {
                e.as_str()
                    .ok_or_else(|| format!("ingredient is not an item id: {e}"))
                    .and_then(item_id)
            })
            .collect::<Result<_, _>>()?,
        _ => {
            return Err(format!(
                "ingredient is not an item id, a #tag or a list of item ids: {v}"
            ));
        }
    };
    items.retain(|&i| i != 0);
    let stored = name.is_none().then(|| items.clone());
    items.sort_unstable();
    items.dedup();
    if items.is_empty() && name.is_none() {
        return Err("empty ingredient".to_owned());
    }
    Ok(Ingredient {
        listed: stored
            .filter(|stored| *stored != items)
            .map(Vec::into_boxed_slice),
        items: items.into_boxed_slice(),
        tag: name,
        exact: None,
    })
}

/// An `ItemStackTemplate`: `{"id", "count", "components"}`.
pub(super) fn result(v: &Value) -> Result<ItemStack, String> {
    let id = match v {
        Value::String(s) => s.as_str(),
        _ => v.get("id").and_then(Value::as_str).ok_or("no result id")?,
    };
    let mut stack = ItemStack::new(item_id(id)?, count_of(v));
    if let Some(Value::Object(comps)) = v.get("components") {
        for (key, value) in comps {
            match key.as_str() {
                names::data_component_type::SUSPICIOUS_STEW_EFFECTS => {
                    let list = value.as_array().ok_or("bad stew effects")?;
                    let mut bytes = Vec::new();
                    write_varint(&mut bytes, i32::try_from(list.len()).unwrap_or(0));
                    for e in list {
                        let effect = e
                            .get("id")
                            .and_then(Value::as_str)
                            .and_then(|n| MOB_EFFECT.id(n))
                            .ok_or("unknown effect")?;
                        write_varint(&mut bytes, i32::from(effect));
                        let duration = e
                            .get("duration")
                            .and_then(Value::as_i64)
                            .and_then(|n| i32::try_from(n).ok())
                            .unwrap_or(160);
                        write_varint(&mut bytes, duration);
                    }
                    stack.set_component(
                        components::SUSPICIOUS_STEW_EFFECTS,
                        bytes.into_boxed_slice(),
                    );
                }
                other => result_component(&mut stack, other, value)?,
            }
        }
    }
    Ok(stack)
}

/// One entry of a result's `DataComponentPatch` (`!name` removes a default component).
fn result_component(stack: &mut ItemStack, key: &str, value: &Value) -> Result<(), String> {
    match patch_entry(key, value)? {
        (t, None) => stack.remove_component(t),
        (t, Some(wire)) => stack.set_component(t, wire),
    }
    Ok(())
}

/// A `DataComponentPatch` entry: the type and its wire value, `None` for a removal.
fn patch_entry(key: &str, value: &Value) -> Result<PatchEntry, String> {
    use hybrid_protocol::components_nbt as conv;
    let unknown = || format!("unknown component {key}");
    if let Some(name) = key.strip_prefix('!') {
        return Ok((conv::type_by_name(name).ok_or_else(unknown)?, None));
    }
    let t = conv::type_by_name(key).ok_or_else(unknown)?;
    let wire = hybrid_item::item_nbt::component_from_nbt(
        t,
        &hybrid_item::item_nbt::component_json_to_nbt(t, value),
    )
    .ok_or_else(|| format!("unsupported result component {key}"))?;
    Ok((t, Some(wire)))
}

/// The `components` of a `TransmuteResult` (`DataComponentPatch`), `None` without any.
pub(super) fn transmute_components(v: &Value) -> Result<Option<Box<[PatchEntry]>>, String> {
    let Some(Value::Object(comps)) = v.get("components") else {
        return Ok(None);
    };
    let list = comps
        .iter()
        .map(|(k, v)| patch_entry(k, v))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((!list.is_empty()).then(|| list.into_boxed_slice()))
}

/// `ShapedRecipePattern` from its key and pattern rows, shrunk to the used area.
pub(super) fn shaped(
    json: &Value,
    tag: &dyn Fn(&str) -> Option<Vec<u16>>,
) -> Result<Crafting, String> {
    let rows: Vec<Vec<char>> = json
        .get("pattern")
        .and_then(Value::as_array)
        .ok_or("no pattern")?
        .iter()
        .map(|r| r.as_str().map(|s| s.chars().collect()).ok_or("bad row"))
        .collect::<Result<_, _>>()?;
    let keys = json.get("key").and_then(Value::as_object).ok_or("no key")?;
    let mut ingredients = Vec::new();
    let mut by_char = HashMap::new();
    for (k, v) in keys {
        let c = k.chars().next().ok_or("bad key")?;
        by_char.insert(c, ingredients.len());
        ingredients.push(ingredient(v, tag)?);
    }
    let width_full = rows.iter().map(Vec::len).max().unwrap_or(0);
    let used = |c: char| c != ' ';
    let first_col = (0..width_full)
        .find(|&x| rows.iter().any(|r| r.get(x).is_some_and(|&c| used(c))))
        .ok_or("empty pattern")?;
    let last_col = (0..width_full)
        .rev()
        .find(|&x| rows.iter().any(|r| r.get(x).is_some_and(|&c| used(c))))
        .unwrap_or(first_col);
    let first_row = rows
        .iter()
        .position(|r| r.iter().any(|&c| used(c)))
        .ok_or("empty pattern")?;
    let last_row = rows
        .iter()
        .rposition(|r| r.iter().any(|&c| used(c)))
        .unwrap_or(first_row);
    let width = last_col - first_col + 1;
    let height = last_row - first_row + 1;
    let mut cells = Vec::with_capacity(width * height);
    for row in rows.get(first_row..=last_row).unwrap_or_default() {
        for x in first_col..=last_col {
            let c = row.get(x).copied().unwrap_or(' ');
            cells.push(if used(c) {
                Some(*by_char.get(&c).ok_or_else(|| format!("unknown key {c}"))?)
            } else {
                None
            });
        }
    }
    let symmetrical = (0..height).all(|y| {
        (0..width / 2).all(|x| cells.get(x + y * width) == cells.get(width - x - 1 + y * width))
    });
    Ok(Crafting::Shaped {
        width,
        height,
        cells: cells.into_boxed_slice(),
        ingredients,
        symmetrical,
        result: result(json.get("result").ok_or("no result")?)?,
    })
}

/// Evaluates context int and float providers for furnace fuels: numbers, references,
/// `div`, `conditional` with the `block/fast_cooking` predicate.
pub(super) struct ProviderContext<'a> {
    pub(super) ints: &'a HashMap<String, Value>,
    pub(super) floats: &'a HashMap<String, Value>,
    /// The furnace is a blast furnace or smoker.
    pub(super) fast: bool,
}

impl ProviderContext<'_> {
    fn condition(&self, v: &Value) -> bool {
        match v.as_str() {
            Some(names::predicate::BLOCK_FAST_COOKING) => self.fast,
            _ => false,
        }
    }

    pub(super) fn int(&self, v: &Value, depth: u32) -> i32 {
        if depth > 16 {
            return 0;
        }
        match v {
            Value::Number(n) => n.as_i64().and_then(|n| i32::try_from(n).ok()).unwrap_or(0),
            Value::String(id) => self
                .ints
                .get(id)
                .map_or(0, |v| self.int(v, depth.saturating_add(1))),
            Value::Object(_) => match v.get("type").and_then(Value::as_str) {
                Some(names::context_int_provider_type::DIV) => {
                    let left = v.get("left").map_or(0, |l| self.int(l, depth + 1));
                    let right = v.get("right").map_or(1, |r| self.int(r, depth + 1));
                    if right == 0 { 0 } else { left / right }
                }
                Some(names::context_int_provider_type::CONDITIONAL) => {
                    let branch = if v.get("condition").is_some_and(|c| self.condition(c)) {
                        "on_true"
                    } else {
                        "on_false"
                    };
                    v.get(branch).map_or(0, |b| self.int(b, depth + 1))
                }
                Some(names::context_int_provider_type::CONSTANT) => {
                    v.get("value").map_or(0, |b| self.int(b, depth + 1))
                }
                _ => 0,
            },
            _ => 0,
        }
    }

    pub(super) fn float(&self, v: &Value, depth: u32) -> f32 {
        if depth > 16 {
            return 1.0;
        }
        #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
        match v {
            Value::Number(n) => n.as_f64().unwrap_or(1.0) as f32,
            Value::String(id) => self
                .floats
                .get(id)
                .map_or(1.0, |v| self.float(v, depth.saturating_add(1))),
            Value::Object(_) => match v.get("type").and_then(Value::as_str) {
                Some(names::context_int_provider_type::CONDITIONAL) => {
                    let branch = if v.get("condition").is_some_and(|c| self.condition(c)) {
                        "on_true"
                    } else {
                        "on_false"
                    };
                    v.get(branch).map_or(1.0, |b| self.float(b, depth + 1))
                }
                Some(names::context_int_provider_type::CONSTANT) => {
                    v.get("value").map_or(1.0, |b| self.float(b, depth + 1))
                }
                _ => 1.0,
            },
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A direct list goes out as listed (Vanilla's `HolderSet.direct`); matching uses the
    /// sorted set.
    #[test]
    fn listed_ingredient_keeps_its_order() {
        let listed = serde_json::json!(["minecraft:iron_pickaxe", "minecraft:iron_shovel"]);
        let ingredient = ingredient(&listed, &|_| None).unwrap();
        let (pickaxe, shovel) = (
            item_id("minecraft:iron_pickaxe").unwrap(),
            item_id("minecraft:iron_shovel").unwrap(),
        );
        assert!(shovel < pickaxe);
        assert_eq!(&*ingredient.wire().items, &[pickaxe, shovel]);
        assert_eq!(ingredient.items(), &[shovel, pickaxe]);
    }

    /// A tag without a namespace (`"#netherite_tool_materials"`) is a `minecraft` tag, as in
    /// Vanilla's `TagKey` codec.
    #[test]
    fn tag_without_namespace_is_a_minecraft_tag() {
        let ingot = item_id("minecraft:netherite_ingot").unwrap();
        let tag = |t: &str| (t == "minecraft:netherite_tool_materials").then(|| vec![ingot]);
        let bare = serde_json::json!("#netherite_tool_materials");
        let ingredient = ingredient(&bare, &tag).unwrap();
        assert_eq!(ingredient.items(), &[ingot]);
    }

    /// An existing but empty tag loads as an ingredient that never matches; a missing tag and
    /// an empty list fail, as `Ingredient.CODEC` does.
    #[test]
    fn empty_tag_loads_and_missing_tag_fails() {
        let tag = |t: &str| (t == "minecraft:empty").then(Vec::new);
        let empty = ingredient(&serde_json::json!("#empty"), &tag).unwrap();
        assert!(empty.is_empty());
        assert!(!empty.test(&ItemStack::new(1, 1)));
        let missing = ingredient(&serde_json::json!("#minecraft:missing"), &tag).unwrap_err();
        assert_eq!(
            missing,
            "Missing tag: 'minecraft:missing' in 'minecraft:item'"
        );
        assert!(ingredient(&serde_json::json!([]), &tag).is_err());
    }

    /// Exact stacks (plugins' `ExactChoice`) match the same item with the same components,
    /// whatever its count, and not the plain item.
    #[test]
    fn exact_stacks_match_their_components() {
        let named =
            r#"{id:"minecraft:diamond",count:1,components:{"minecraft:custom_data":{eco:1b}}}"#;
        let exact = serde_json::json!({ "hybrid:stacks": [named] });
        let ingredient = ingredient(&exact, &|_| None).unwrap();
        let compound = hybrid_nbt::snbt::parse_compound(named).unwrap();
        let mut stack = hybrid_item::item_nbt::stack_from_nbt(&compound);
        stack.count = 5;
        assert!(ingredient.test(&stack));
        assert!(!ingredient.test(&ItemStack::new(stack.item, 1)));
        assert_eq!(ingredient.items(), &[stack.item]);
    }
}
