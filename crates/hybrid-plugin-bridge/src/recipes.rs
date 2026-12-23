//! `hybrid.recipes` for plugins: the loaded recipes, recipes plugins add (as
//! recipe files of the plugin's namespace, through the same recipe manager) and the recipes
//! players have discovered.

use hybrid_abi::recipes::{
    PatternKey, Recipe, RecipeChoice, RecipeIngredient, choice_kind, recipe_category, recipe_type,
};
use hybrid_abi::{ItemStack as Handle, Items, Str, Uuid as AbiUuid, WorldHandle, status};
use hybrid_data::names;
use hybrid_data::registry::ITEM;
use hybrid_game::item::ItemStack;
use hybrid_game::recipe::{
    CookingKind, Crafting, CraftingInput, EXACT_STACKS, Ingredient, Recipes, Smithing,
};
use hybrid_nbt::Tag;
use hybrid_plugin_host::api::{
    Caller, Error, RecipesGlobal, RecipesRead, RecipesWrite, Result, generate,
};
use serde_json::{Map, Value};

use super::{LevelView, PluginWorld, ReadWorld, Services};
use crate::PluginFrame;

/// A recipe id: `namespace:path`; without a namespace `default`'s.
fn qualified(key: &str, default: &str) -> Result<String> {
    let (namespace, path) = key.split_once(':').unwrap_or((default, key));
    let valid = |s: &str, slash: bool| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'_' | b'-' | b'.')
                    || (slash && b == b'/')
            })
    };
    if valid(namespace, false) && valid(path, true) {
        Ok(format!("{namespace}:{path}"))
    } else {
        Err(Error::invalid("the key is no resource location"))
    }
}

// ----- Records to recipe files

/// The JSON of an NBT value, as Vanilla's codecs read both.
fn json_of(tag: &Tag) -> Value {
    match tag {
        Tag::Byte(v) => Value::from(*v),
        Tag::Short(v) => Value::from(*v),
        Tag::Int(v) => Value::from(*v),
        Tag::Long(v) => Value::from(*v),
        Tag::Float(v) => Value::from(*v),
        Tag::Double(v) => Value::from(*v),
        Tag::String(v) => Value::from(v.as_str()),
        Tag::ByteArray(v) => Value::from(v.clone()),
        Tag::IntArray(v) => Value::from(v.clone()),
        Tag::LongArray(v) => Value::from(v.clone()),
        Tag::List(l) => Value::Array(l.0.iter().map(json_of).collect()),
        Tag::Compound(c) => Value::Object(
            c.iter()
                .map(|(k, v)| (k.to_owned(), json_of(v)))
                .collect::<Map<String, Value>>(),
        ),
    }
}

/// An `ItemStackTemplate` of a stack: `{"id", "count", "components"}`.
fn template(stack: &ItemStack) -> Result<Value> {
    if stack.is_empty() {
        return Err(Error::invalid("the result is empty"));
    }
    Ok(json_of(&Tag::Compound(super::items::compound_of(stack))))
}

/// An ingredient: `"item"`, `["item", ...]`, `"#tag"` or exact stacks
/// (`{"hybrid:stacks": ["snbt", ...]}`).
fn ingredient_json(ingredient: &RecipeIngredient) -> Result<Value> {
    // SAFETY: the plugin's choices and their strings are valid for the call.
    let choices = unsafe { ingredient.choices.as_slice() };
    let mut items = Vec::new();
    let mut stacks = Vec::new();
    for choice in choices {
        // SAFETY: as above.
        let key = unsafe { generate::str_arg(choice.key) }?;
        match choice.kind {
            choice_kind::STACK => stacks.push(Value::from(exact_stack(key)?)),
            choice_kind::TAG if choices.len() == 1 => {
                return Ok(Value::from(format!("#{}", qualified(key, "minecraft")?)));
            }
            choice_kind::TAG => {
                return Err(Error::invalid("a tag is an ingredient's only choice"));
            }
            choice_kind::ITEM => items.push(Value::from(qualified(key, "minecraft")?)),
            _ => return Err(Error::invalid("unknown choice kind")),
        }
    }
    if !stacks.is_empty() {
        if !items.is_empty() {
            return Err(Error::invalid("an ingredient mixes stacks and items"));
        }
        let mut m = Map::new();
        m.insert(EXACT_STACKS.to_owned(), Value::Array(stacks));
        return Ok(Value::Object(m));
    }
    match items.len() {
        0 => Err(Error::invalid("an ingredient without choices")),
        1 => Ok(items.remove(0)),
        _ => Ok(Value::Array(items)),
    }
}

/// An exact stack's SNBT as the server writes it (checked, its count 1).
fn exact_stack(snbt: &str) -> Result<String> {
    let mut stack = super::items::stack_of(&super::items::snbt_compound(snbt)?)?;
    if stack.is_empty() {
        return Err(Error::invalid("an exact stack is empty"));
    }
    stack.count = 1;
    Ok(stack_snbt(&stack))
}

fn stack_snbt(stack: &ItemStack) -> String {
    hybrid_nbt::snbt::to_string(&Tag::Compound(super::items::compound_of(stack)))
}

fn category_name(category: u32, cooking: bool) -> Option<&'static str> {
    Some(match category {
        recipe_category::BUILDING if !cooking => "building",
        recipe_category::REDSTONE if !cooking => "redstone",
        recipe_category::EQUIPMENT if !cooking => "equipment",
        recipe_category::FOOD if cooking => "food",
        recipe_category::BLOCKS if cooking => "blocks",
        recipe_category::MISC => "misc",
        _ => return None,
    })
}

fn category_code(name: &str) -> u32 {
    match name {
        "building" => recipe_category::BUILDING,
        "redstone" => recipe_category::REDSTONE,
        "equipment" => recipe_category::EQUIPMENT,
        "misc" => recipe_category::MISC,
        "food" => recipe_category::FOOD,
        "blocks" => recipe_category::BLOCKS,
        _ => recipe_category::UNKNOWN,
    }
}

/// The recipe file of a plugin's record.
fn recipe_json(r: &Recipe, result: &ItemStack) -> Result<Value> {
    // SAFETY: the plugin's record is valid for the call.
    let (group, ingredients, pattern, keys, trim) = unsafe {
        (
            generate::str_arg(r.group)?,
            r.ingredients.as_slice(),
            r.pattern.as_slice(),
            r.keys.as_slice(),
            generate::str_arg(r.trim_pattern)?,
        )
    };
    let ing = |i: usize| -> Result<Value> {
        ingredients
            .get(i)
            .ok_or_else(|| Error::invalid("too few ingredients"))
            .and_then(ingredient_json)
    };
    let cooking = matches!(
        r.recipe_type,
        recipe_type::SMELTING
            | recipe_type::BLASTING
            | recipe_type::SMOKING
            | recipe_type::CAMPFIRE_COOKING
    );
    let mut m = Map::new();
    let kind = match r.recipe_type {
        recipe_type::SHAPED => {
            let mut rows = Vec::new();
            for row in pattern {
                // SAFETY: as above.
                rows.push(Value::from(unsafe { generate::str_arg(*row) }?));
            }
            let mut symbols = Map::new();
            for k in keys {
                let symbol = char::from_u32(k.symbol)
                    .filter(|c| *c != ' ')
                    .ok_or_else(|| Error::invalid("a pattern symbol is no character"))?;
                symbols.insert(symbol.to_string(), ingredient_json(&k.ingredient)?);
            }
            m.insert("pattern".to_owned(), Value::Array(rows));
            m.insert("key".to_owned(), Value::Object(symbols));
            "crafting_shaped"
        }
        recipe_type::SHAPELESS => {
            let list = ingredients
                .iter()
                .map(ingredient_json)
                .collect::<Result<Vec<_>>>()?;
            m.insert("ingredients".to_owned(), Value::Array(list));
            "crafting_shapeless"
        }
        recipe_type::TRANSMUTE => {
            m.insert("input".to_owned(), ing(0)?);
            m.insert("material".to_owned(), ing(1)?);
            "crafting_transmute"
        }
        recipe_type::SMELTING => "smelting",
        recipe_type::BLASTING => "blasting",
        recipe_type::SMOKING => "smoking",
        recipe_type::CAMPFIRE_COOKING => "campfire_cooking",
        recipe_type::STONECUTTING => {
            m.insert("ingredient".to_owned(), ing(0)?);
            "stonecutting"
        }
        recipe_type::SMITHING_TRANSFORM | recipe_type::SMITHING_TRIM => {
            m.insert("template".to_owned(), ing(0)?);
            m.insert("base".to_owned(), ing(1)?);
            m.insert("addition".to_owned(), ing(2)?);
            if r.recipe_type == recipe_type::SMITHING_TRIM {
                m.insert(
                    "pattern".to_owned(),
                    Value::from(qualified(trim, "minecraft")?),
                );
                "smithing_trim"
            } else {
                "smithing_transform"
            }
        }
        recipe_type::BREWING => {
            if ingredients.len() != 2 {
                return Err(Error::invalid("brewing needs an input and a reagent"));
            }
            return Ok(serde_json::json!({
                "type": hybrid_data::registry::qualify("brewing"),
                "input": {"item": ing(0)?},
                "reagent": {"item": ing(1)?},
                "output": template(result)?,
            }));
        }
        _ => return Err(Error::invalid("unknown recipe type")),
    };
    if cooking {
        m.insert("ingredient".to_owned(), ing(0)?);
        m.insert("experience".to_owned(), Value::from(r.experience));
        m.insert("cookingtime".to_owned(), Value::from(r.cooking_time));
    }
    if r.recipe_type != recipe_type::SMITHING_TRIM {
        m.insert("result".to_owned(), template(result)?);
    }
    m.insert(
        "type".to_owned(),
        Value::from(hybrid_data::registry::qualify(kind)),
    );
    if let Some(category) = category_name(r.category, cooking) {
        m.insert("category".to_owned(), Value::from(category));
    }
    if !group.is_empty() {
        m.insert("group".to_owned(), Value::from(group));
    }
    if r.show_notification == 0 {
        m.insert("show_notification".to_owned(), Value::Bool(false));
    }
    Ok(Value::Object(m))
}

/// `Bukkit.addRecipe`: checks the recipe with the recipe manager and adds it; the recipes are
/// rebuilt at the next tick.
pub(super) fn add(global: &dyn PluginFrame, id: String, json: Value) -> Result<bool> {
    let game = global.parts().world.game();
    let plugin = &global.parts().systems.packs.plugin_recipes;
    // The loaded recipes keep a plugin recipe that was just removed until the rebuild: adding
    // it again (remove then add, as plugins replace a recipe) must not see it as a data pack's.
    if plugin.contains(&id) || game.recipes.contains(&id) && !plugin.is_removed(&id) {
        return Ok(false);
    }
    Recipes::check(&id, &json, &|tag| {
        game.tag_entries(names::registry::ITEM, tag)
    })
    .map_err(|e| Error::invalid(format!("the recipe manager rejects the recipe: {e}")))?;
    if !global.parts().systems.packs.plugin_recipes.insert(id, json) {
        return Ok(false);
    }
    global.recipes_changed();
    Ok(true)
}

// ----- Loaded recipes to records

/// A loaded recipe in the record's terms, with owned strings.
#[derive(Default)]
struct Described {
    kind: u32,
    result: ItemStack,
    pattern: Vec<String>,
    keys: Vec<(u32, Vec<(u32, String)>)>,
    ingredients: Vec<Vec<(u32, String)>>,
    experience: f32,
    cooking_time: i32,
    trim_pattern: String,
}

/// An ingredient's choices: its items, or its exact stacks.
fn names(i: &Ingredient) -> Vec<(u32, String)> {
    if let Some(exact) = i.exact() {
        return exact
            .iter()
            .map(|s| (choice_kind::STACK, stack_snbt(s)))
            .collect();
    }
    i.items()
        .iter()
        .filter_map(|&id| Some((choice_kind::ITEM, ITEM.name(id)?.to_owned())))
        .collect()
}

fn describe_crafting(kind: &Crafting) -> Described {
    match kind {
        Crafting::Shaped {
            width,
            height,
            cells,
            ingredients,
            result,
            ..
        } => {
            let symbol = |i: usize| {
                char::from_u32(u32::from(b'A') + u32::try_from(i).unwrap_or(0)).unwrap_or('?')
            };
            let pattern = (0..*height)
                .map(|y| {
                    (0..*width)
                        .map(|x| {
                            cells
                                .get(y * width + x)
                                .copied()
                                .flatten()
                                .map_or(' ', symbol)
                        })
                        .collect()
                })
                .collect();
            let keys = ingredients
                .iter()
                .enumerate()
                .map(|(i, ing)| (u32::from(symbol(i)), names(ing)))
                .collect();
            Described {
                kind: recipe_type::SHAPED,
                result: result.clone(),
                pattern,
                keys,
                ..Described::default()
            }
        }
        Crafting::Shapeless {
            ingredients,
            result,
        } => Described {
            kind: recipe_type::SHAPELESS,
            result: result.clone(),
            ingredients: ingredients.iter().map(names).collect(),
            ..Described::default()
        },
        Crafting::Transmute {
            input,
            material,
            result,
            ..
        } => {
            let item = result
                .item()
                .or_else(|| input.items().first().copied())
                .unwrap_or(0);
            Described {
                kind: recipe_type::TRANSMUTE,
                result: ItemStack::new(item, result.count()),
                ingredients: vec![names(input), names(material)],
                ..Described::default()
            }
        }
        _ => Described::default(),
    }
}

/// A loaded recipe by id; `None` for an unknown one.
fn describe(recipes: &Recipes, id: &str) -> Option<Described> {
    if let Some(r) = recipes.crafting.iter().find(|r| r.id == id) {
        return Some(describe_crafting(&r.kind));
    }
    if let Some(c) = recipes.cooking.iter().find(|c| c.id == id) {
        return Some(Described {
            kind: match c.kind {
                CookingKind::Smelting => recipe_type::SMELTING,
                CookingKind::Blasting => recipe_type::BLASTING,
                CookingKind::Smoking => recipe_type::SMOKING,
                CookingKind::Campfire => recipe_type::CAMPFIRE_COOKING,
            },
            result: c.result.clone(),
            ingredients: vec![names(&c.ingredient)],
            experience: c.experience,
            cooking_time: c.cooking_time,
            ..Described::default()
        });
    }
    if let Some(s) = recipes.stonecutting.iter().find(|s| s.id == id) {
        return Some(Described {
            kind: recipe_type::STONECUTTING,
            result: s.result.clone(),
            ingredients: vec![names(&s.ingredient)],
            ..Described::default()
        });
    }
    let (_, smithing) = recipes.smithing.iter().find(|(i, _)| i == id)?;
    Some(match smithing {
        Smithing::Transform {
            template,
            base,
            addition,
            result,
        } => Described {
            kind: recipe_type::SMITHING_TRANSFORM,
            result: result.clone(),
            ingredients: [template, base, addition]
                .into_iter()
                .map(|i| i.as_ref().map(names).unwrap_or_default())
                .collect(),
            ..Described::default()
        },
        Smithing::Trim {
            template,
            base,
            addition,
            pattern,
        } => Described {
            kind: recipe_type::SMITHING_TRIM,
            ingredients: vec![names(template), names(base), names(addition)],
            trim_pattern: pattern.clone(),
            ..Described::default()
        },
    })
}

fn choices(items: &[(u32, String)]) -> Vec<RecipeChoice> {
    items
        .iter()
        .map(|(kind, key)| RecipeChoice {
            kind: *kind,
            key: Str::new(key),
        })
        .collect()
}

/// Writes a loaded recipe as a record (its result as a new handle).
fn info(
    services: &Services,
    global: &dyn PluginFrame,
    id: &str,
    out: &mut dyn FnMut(&Recipe),
) -> Result<()> {
    let game = global.parts().world.game();
    if global.parts().systems.packs.plugin_recipes.is_removed(id) {
        return Err(Error::not_found("recipe was removed"));
    }
    let d = describe(&game.recipes, id).ok_or_else(|| Error::not_found("no such recipe"))?;
    let info = game.recipes.info.get(id);
    let group = info.and_then(|i| i.group.as_deref()).unwrap_or("");
    let category = info
        .and_then(|i| i.category.as_deref())
        .map_or(recipe_category::UNKNOWN, category_code);
    let ingredient_choices: Vec<Vec<RecipeChoice>> =
        d.ingredients.iter().map(|i| choices(i)).collect();
    let ingredients: Vec<RecipeIngredient> = ingredient_choices
        .iter()
        .map(|c| RecipeIngredient {
            choices: Items::new(c),
        })
        .collect();
    let key_choices: Vec<Vec<RecipeChoice>> = d.keys.iter().map(|(_, i)| choices(i)).collect();
    let keys: Vec<PatternKey> = d
        .keys
        .iter()
        .zip(&key_choices)
        .map(|((symbol, _), c)| PatternKey {
            symbol: *symbol,
            ingredient: RecipeIngredient {
                choices: Items::new(c),
            },
        })
        .collect();
    let pattern: Vec<Str> = d.pattern.iter().map(|r| Str::new(r)).collect();
    let result = if d.result.is_empty() {
        hybrid_abi::item_stack::EMPTY
    } else {
        services.stacks.insert(d.result.clone())?
    };
    out(&Recipe {
        size: hybrid_abi::size_of::<Recipe>(),
        key: Str::new(id),
        recipe_type: d.kind,
        category,
        group: Str::new(group),
        result,
        pattern: Items::new(&pattern),
        keys: Items::new(&keys),
        ingredients: Items::new(&ingredients),
        experience: d.experience,
        cooking_time: d.cooking_time,
        show_notification: u32::from(info.is_none_or(|i| i.notify)),
        trim_pattern: Str::new(&d.trim_pattern),
    });
    Ok(())
}

impl RecipesGlobal for Services {
    fn list(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&Str)) -> Result<()> {
        let global = self.live()?;
        let parts = global.parts();
        let game = parts.world.game();
        for id in parts
            .systems
            .packs
            .plugin_recipes
            .visible(game.recipes.info.keys())
        {
            out(&Str::new(id));
        }
        Ok(())
    }

    fn info(&self, _caller: &Caller<'_>, key: &str, out: &mut dyn FnMut(&Recipe)) -> Result<()> {
        info(self, &*self.live()?, &qualified(key, "minecraft")?, out)
    }

    fn add(&self, caller: &Caller<'_>, recipe: &Recipe) -> Result<bool> {
        if (recipe.size as usize) < size_of::<Recipe>() {
            return Err(Error::invalid("the recipe record is too small"));
        }
        // SAFETY: the plugin's key is valid for the call.
        let id = qualified(unsafe { generate::str_arg(recipe.key) }?, caller.id())?;
        let result = self.stacks.get(recipe.result)?;
        add(&*self.live()?, id, recipe_json(recipe, &result)?)
    }

    fn remove(&self, caller: &Caller<'_>, key: &str) -> Result<bool> {
        let global = self.live()?;
        let recipes = &global.parts().systems.packs.plugin_recipes;
        if !recipes.remove(&qualified(key, caller.id())?) {
            // Bukkit's `removeRecipe` of a data pack recipe: gone until the server stops.
            let id = qualified(key, "minecraft")?;
            if recipes.contains(&id)
                || recipes.ever_added(&id)
                || !global.parts().world.game().recipes.contains(&id)
                || !recipes.remove_data_pack(&id)
            {
                return Ok(false);
            }
        }
        global.recipes_changed();
        Ok(true)
    }

    fn clear(&self, _caller: &Caller<'_>) -> Result<()> {
        let global = self.live()?;
        global.parts().systems.packs.plugin_recipes.clear();
        global.recipes_changed();
        Ok(())
    }
}

// ----- Players' recipe books

fn discovered(w: &impl ReadWorld, player: u128, out: &mut dyn FnMut(&Str)) -> Result<()> {
    if let Some(play) = w.lent_play(player) {
        play.known_recipes(&mut |id| out(&Str::new(id)));
        return Ok(());
    }
    let entities = w.entities()?;
    let p = entities
        .player_by_uuid(player)
        .and_then(|id| entities.player(id))
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    for id in p.recipe_book.known() {
        out(&Str::new(id));
    }
    Ok(())
}

// ----- Crafting without a menu (Bukkit's `Server.craftItem`)

/// A grid's stacks, its crafting input, the matching recipe's index and the grid's width.
type Matched = (Vec<ItemStack>, CraftingInput, usize, usize);

/// The grid's stacks, its crafting input and the matching recipe (`getRecipeFor(CRAFTING)`).
fn match_grid(
    w: &impl ReadWorld,
    stacks: &super::items::Stacks,
    grid: &[Handle],
) -> Result<Option<Matched>> {
    let size = match grid.len() {
        9 => 3,
        4 => 2,
        _ => return Err(Error::invalid("a crafting grid has 9 or 4 slots")),
    };
    let items = grid
        .iter()
        .map(|h| stacks.get(*h))
        .collect::<Result<Vec<_>>>()?;
    let input = CraftingInput::of(size, size, &items);
    let level = w.level()?;
    let data = crate::game_data_of(w)
        .ok_or_else(|| Error::new(status::WRONG_PHASE, "the game data is not loaded yet"))?;
    let recipe = data.recipes.crafting_for_in(&input, &|m| {
        hybrid_game::map::info(level, m).map(|i| i.scale)
    });
    Ok(recipe.map(|r| (items, input, r, size)))
}

/// The result of the grid's recipe, then every slot after taking one of each ingredient and
/// putting back the remainders (`ResultSlot.onTake`); nothing when no recipe matches.
fn craft(
    w: &impl ReadWorld,
    stacks: &super::items::Stacks,
    grid: &[Handle],
    out: &mut dyn FnMut(&Handle),
) -> Result<()> {
    let Some((mut items, input, recipe, size)) = match_grid(w, stacks, grid)? else {
        return Ok(());
    };
    let data = crate::game_data_of(w)
        .ok_or_else(|| Error::new(status::WRONG_PHASE, "the game data is not loaded yet"))?;
    let result = data
        .recipes
        .assemble(crate::game_data_of(w).as_deref(), recipe, &input);
    if result.is_empty() {
        return Ok(());
    }
    let remaining = data.recipes.remainders(Some(recipe), &input);
    for stack in &mut items {
        if !stack.is_empty() {
            stack.shrink(1);
        }
    }
    for (i, mut rest) in remaining.into_iter().enumerate() {
        if rest.is_empty() || input.width == 0 {
            continue;
        }
        let slot = input.left + i % input.width + (input.top + i / input.width) * size;
        let Some(current) = items.get_mut(slot) else {
            continue;
        };
        if current.is_empty() {
            *current = rest;
        } else if current.same_item_same_components(&rest) {
            rest.grow(current.count);
            *current = rest;
        }
    }
    out(&stacks.insert(result)?);
    for stack in items {
        out(&stacks.insert(stack)?);
    }
    Ok(())
}

/// The id of the recipe [`craft`] would use; empty when none matches.
fn craft_recipe(
    w: &impl ReadWorld,
    stacks: &super::items::Stacks,
    grid: &[Handle],
) -> Result<String> {
    let Some((_, _, recipe, _)) = match_grid(w, stacks, grid)? else {
        return Ok(String::new());
    };
    let data = crate::game_data_of(w)
        .ok_or_else(|| Error::new(status::WRONG_PHASE, "the game data is not loaded yet"))?;
    Ok(data
        .recipes
        .crafting
        .get(recipe)
        .map(|r| r.id.clone())
        .unwrap_or_default())
}

macro_rules! recipes_read {
    ($ty:ty) => {
        impl RecipesRead for $ty {
            fn discovered(&self, player: AbiUuid, out: &mut dyn FnMut(&Str)) -> Result<()> {
                discovered(self, player.to_u128(), out)
            }

            fn craft(
                &self,
                _world: WorldHandle,
                grid: &[Handle],
                out: &mut dyn FnMut(&Handle),
            ) -> Result<()> {
                craft(self, super::blocks::HeldStacks::stacks(self), grid, out)
            }

            fn craft_recipe(&self, _world: WorldHandle, grid: &[Handle]) -> Result<String> {
                craft_recipe(self, super::blocks::HeldStacks::stacks(self), grid)
            }
        }
    };
}

recipes_read!(PluginWorld<'_>);
recipes_read!(LevelView<'_>);

impl RecipesWrite for LevelView<'_> {
    fn discover(&mut self, player: AbiUuid, key: &str, discovered: bool) -> Result<bool> {
        self.acting_player(player.to_u128())?
            .discover(&qualified(key, "minecraft")?, discovered)
            .ok_or_else(Error::wrong_owner)
    }
}

impl RecipesWrite for PluginWorld<'_> {
    /// `/recipe give` and `/recipe take` of one recipe.
    fn discover(&mut self, player: AbiUuid, key: &str, discovered: bool) -> Result<bool> {
        let data_arc = crate::game_data_of(self);
        let data = data_arc.as_deref();
        let key = qualified(key, "minecraft")?;
        let id = self
            .0
            .entities()
            .player_by_uuid(player.to_u128())
            .ok_or_else(|| Error::not_found("no such player in this world"))?;
        // `awardRecipes` with Bukkit's `PlayerRecipeDiscoverEvent`, as Paper's `discoverRecipe`.
        let recipes: &[&str] = if discovered { &[&key] } else { &[] };
        let changed = hybrid_game::player::with_recipe_events(
            self.0.level_mut(),
            id,
            data,
            recipes,
            |p, found| {
                if discovered {
                    p.unlock_recipes(data, found, &[&key])
                } else {
                    p.lock_recipes(data, &[&key])
                }
            },
        )
        .ok_or_else(|| Error::not_found("no such player"))?;
        // `CriterionTrigger.trigger` runs at once: the `recipe_unlocked` advancements (and
        // their Bukkit events) are granted within the call, as on Paper.
        if changed > 0 {
            let global = self.1;
            let parts = global.parts();
            let mut env = super::player_props::env(self, &parts);
            let dimension = global.parts().world.dimensions.name_or_overworld(env.world);
            global.settle_advancements(&mut env, dimension);
        }
        Ok(changed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_recipes_are_hidden_before_rebuild() {
        let recipes = hybrid_command_exec::plugin_recipes::PluginRecipes::default();
        let id = String::from("test:removed");
        let listed = || recipes.visible(std::iter::once(&id));
        assert!(recipes.remove_data_pack(&id));
        assert_eq!(listed(), Vec::<&String>::new());
        assert!(recipes.insert(id.clone(), serde_json::json!({})));
        assert_eq!(listed(), [&id]);
        assert!(recipes.remove(&id));
        assert!(recipes.is_removed(&id));
        recipes.clear();
        assert!(!recipes.remove_data_pack(&id));
        assert_eq!(listed(), Vec::<&String>::new());
    }

    #[test]
    fn nbt_becomes_json() {
        let c = hybrid_nbt::Compound::new()
            .with("id", Tag::String("minecraft:stone".to_owned()))
            .with("count", Tag::Int(3))
            .with("flag", Tag::Byte(1));
        assert_eq!(
            json_of(&Tag::Compound(c)),
            serde_json::json!({"id": "minecraft:stone", "count": 3, "flag": 1})
        );
    }

    #[test]
    fn keys_take_the_namespace() {
        assert_eq!(
            qualified("torch", "myplugin").ok().as_deref(),
            Some("myplugin:torch")
        );
        assert!(qualified("Bad Key", "myplugin").is_err());
    }
}
