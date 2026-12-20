//! Recipes (`RecipeManager`): loaded from `data/<ns>/recipe/**.json` of the data packs, matched
//! like Vanilla.
//!
//! Recipes of one type are tried in the order of their ids (`RecipeManager` keeps a sorted
//! map; `Identifier` sorts by path, then namespace); the first one that matches wins.
//!
//! - crafting: `crafting_shaped` (with the mirrored pattern), `crafting_shapeless`,
//!   `crafting_transmute`, `crafting_imbue`, `crafting_dye`, `crafting_decorated_pot`,
//!   `crafting_special_repairitem`, `crafting_special_bookcloning`,
//!   `crafting_special_bannerduplicate`, `crafting_special_shielddecoration`,
//!   `crafting_special_mapextending` (with the level's maps, [`Recipes::crafting_for_in`]),
//!   `crafting_special_firework_star`, `crafting_special_firework_star_fade` and
//!   `crafting_special_firework_rocket`.
//! - cooking: `smelting`, `blasting`, `smoking`, `campfire_cooking`.
//! - `stonecutting`, `smithing_transform`, `smithing_trim`.
//!
//! Furnace fuels come from the items' `minecraft:cooking_fuel` burn time providers
//! (`data/<ns>/context_int_provider/`), evaluated per furnace kind.

pub mod book;
mod fuel;
mod remainder;
mod runtime;

pub use remainder::{crafting_remainder, default_remainders};
use hybrid_data::names;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde_json::Value;
use hybrid_data::registry::{ITEM, POTION, qualify};
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::components::ids as components;

use hybrid_item::item::{self, ItemStack};

mod crafting;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use crafting::*;
mod parse;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use parse::*;

/// A set of items (`Ingredient`): sorted item ids, and the tag they came from (a named
/// holder set, sent by name).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ingredient {
    items: Box<[u16]>,
    tag: Option<Box<str>>,
    /// A direct list in its stored order where that is not the sorted one: Vanilla sends the
    /// holder set's contents as listed.
    listed: Option<Box<[u16]>>,
    /// Exact stacks of a plugin's recipe (Bukkit's `ExactChoice`): a stack matches one of them
    /// with the same item and components, its count aside; `items` are their items.
    exact: Option<Box<[ItemStack]>>,
}

impl Ingredient {
    /// `Ingredient.test`.
    #[inline]
    pub fn test(&self, stack: &ItemStack) -> bool {
        if let Some(exact) = &self.exact {
            return !stack.is_empty() && exact.iter().any(|e| e.same_item_same_components(stack));
        }
        !stack.is_empty() && self.items.binary_search(&stack.item).is_ok()
    }

    /// The exact stacks of a plugin's recipe, `None` for an item set.
    #[inline]
    pub fn exact(&self) -> Option<&[ItemStack]> {
        self.exact.as_deref()
    }

    /// `Ingredient.isEmpty`: an existing but empty tag; recipes with one are
    /// `NOT_PLACEABLE` and never match.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items.
    #[inline]
    pub fn items(&self) -> &[u16] {
        &self.items
    }

    /// The holder set as sent to clients.
    #[inline]
    pub fn wire(&self) -> hybrid_protocol::recipe_display::ItemSet {
        hybrid_protocol::recipe_display::ItemSet {
            tag: self.tag.clone(),
            items: self.listed.as_ref().unwrap_or(&self.items).clone(),
        }
    }
}

/// A `DataComponentPatch` entry: the type and its wire value, `None` for a removal.
type PatchEntry = (u16, Option<Box<[u8]>>);

/// `TransmuteResult`: the item to turn the input into (`None` keeps the input's item), the
/// count and the result's own components.
#[derive(Clone, Debug)]
pub struct TransmuteResult {
    item: Option<u16>,
    count: i32,
    /// The result's own components, applied over the input's (`!` removals as `None`).
    components: Option<Box<[PatchEntry]>>,
}

/// A crafting recipe kind.
#[derive(Clone, Debug)]
pub enum Crafting {
    /// `crafting_shaped`.
    Shaped {
        width: usize,
        height: usize,
        /// Index into `ingredients` per cell, `None` for an empty cell.
        cells: Box<[Option<usize>]>,
        ingredients: Vec<Ingredient>,
        symmetrical: bool,
        result: ItemStack,
    },
    /// `crafting_shapeless`.
    Shapeless {
        ingredients: Vec<Ingredient>,
        result: ItemStack,
    },
    /// `crafting_transmute`.
    Transmute {
        input: Ingredient,
        material: Ingredient,
        min: i32,
        max: i32,
        add_material_count: bool,
        result: TransmuteResult,
    },
    /// `crafting_imbue` (tipped arrows).
    Imbue {
        source: Ingredient,
        material: Ingredient,
        result: ItemStack,
    },
    /// `crafting_decorated_pot`.
    DecoratedPot {
        back: Ingredient,
        left: Ingredient,
        right: Ingredient,
        front: Ingredient,
        result: ItemStack,
    },
    /// `crafting_special_repairitem`.
    RepairItem,
    /// `crafting_special_bookcloning`.
    BookCloning {
        source: Ingredient,
        material: Ingredient,
        result: ItemStack,
    },
    /// `crafting_dye`.
    Dye {
        target: Ingredient,
        dye: Ingredient,
        result: TransmuteResult,
    },
    /// `crafting_special_bannerduplicate`.
    BannerDuplicate {
        banner: Ingredient,
        result: TransmuteResult,
    },
    /// `crafting_special_shielddecoration`.
    ShieldDecoration {
        banner: Ingredient,
        target: Ingredient,
        result: TransmuteResult,
    },
    /// `crafting_special_mapextending`.
    MapExtending {
        map: Ingredient,
        material: Ingredient,
        result: TransmuteResult,
    },
    /// `crafting_special_firework_star`: shapes as `(FireworkExplosion.Shape id, ingredient)`.
    FireworkStar {
        shapes: Vec<(i32, Ingredient)>,
        trail: Ingredient,
        twinkle: Ingredient,
        fuel: Ingredient,
        dye: Ingredient,
        result: ItemStack,
    },
    /// `crafting_special_firework_star_fade`.
    FireworkStarFade {
        target: Ingredient,
        dye: Ingredient,
        result: ItemStack,
    },
    /// `crafting_special_firework_rocket`.
    FireworkRocket {
        shell: Ingredient,
        fuel: Ingredient,
        star: Ingredient,
        result: ItemStack,
    },
}

/// A crafting recipe with its id.
#[derive(Clone, Debug)]
pub struct CraftingRecipe {
    /// Recipe id.
    pub id: String,
    /// The kind.
    pub kind: Crafting,
}

/// Cooking recipe types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookingKind {
    /// `smelting` (furnace).
    Smelting,
    /// `blasting` (blast furnace).
    Blasting,
    /// `smoking` (smoker).
    Smoking,
    /// `campfire_cooking`.
    Campfire,
}

/// A cooking recipe (`AbstractCookingRecipe`).
#[derive(Clone, Debug)]
pub struct Cooking {
    /// Recipe id.
    pub id: String,
    /// Type.
    pub kind: CookingKind,
    /// Input.
    pub ingredient: Ingredient,
    /// Result.
    pub result: ItemStack,
    /// Experience per item.
    pub experience: f32,
    /// Ticks to cook one item.
    pub cooking_time: i32,
}

/// A stonecutter recipe.
#[derive(Clone, Debug)]
pub struct Stonecutting {
    /// Recipe id.
    pub id: String,
    /// Input.
    pub ingredient: Ingredient,
    /// Result.
    pub result: ItemStack,
}

/// A smithing recipe.
#[derive(Clone, Debug)]
pub enum Smithing {
    /// `smithing_transform`: the base becomes the result with its components.
    Transform {
        template: Option<Ingredient>,
        base: Option<Ingredient>,
        addition: Option<Ingredient>,
        result: ItemStack,
    },
    /// `smithing_trim`: the base gets the `trim` of the addition's material and the pattern.
    Trim {
        template: Ingredient,
        base: Ingredient,
        addition: Ingredient,
        /// `minecraft:trim_pattern` id.
        pattern: String,
    },
}

impl Smithing {
    /// `!placementInfo().isImpossibleToPlace()`: no given ingredient is empty.
    fn placeable(&self) -> bool {
        match self {
            Smithing::Transform {
                template,
                base,
                addition,
                ..
            } => [template, base, addition]
                .into_iter()
                .flatten()
                .all(|i| !i.is_empty()),
            Smithing::Trim {
                template,
                base,
                addition,
                ..
            } => [template, base, addition].iter().all(|i| !i.is_empty()),
        }
    }
}

/// A brewing recipe (`brewing`, data driven in 26.3): a reagent turns a bottle of one potion
/// into another.
#[derive(Clone, Debug)]
pub struct Brewing {
    /// Recipe id.
    pub id: String,
    /// The bottle item.
    pub input: Ingredient,
    /// The bottle's `potion_contents` predicate (`PotionIngredient.potions`).
    pub input_potion: PotionMatch,
    /// The reagent.
    pub reagent: Ingredient,
    /// The reagent's `potion_contents` predicate.
    pub reagent_potion: PotionMatch,
    /// The result (with its `potion_contents`).
    pub output: ItemStack,
}

/// `PotionIngredient.potions`: an optional `PotionsPredicate` on the stack's `potion_contents`.
#[derive(Clone, Debug)]
pub enum PotionMatch {
    /// No predicate.
    Any,
    /// `{"potions": "<id>"}`: exactly this potion (the form Vanilla's recipes use).
    One(u16),
    /// Any other form (lists, tags, `effects`).
    Predicate(Box<crate::advancements::predicate::ItemPredicate>),
}

impl PotionMatch {
    fn parse(v: Option<&Value>) -> Result<PotionMatch, String> {
        let Some(v) = v else {
            return Ok(PotionMatch::Any);
        };
        if let Some(obj) = v.as_object()
            && obj.len() == 1
            && let Some(Value::String(p)) = obj.get("potions")
            && !p.starts_with('#')
        {
            return POTION
                .id(p)
                .map(PotionMatch::One)
                .ok_or_else(|| format!("unknown potion {p}"));
        }
        let json =
            serde_json::json!({ "predicates": { names::data_component_type::POTION_CONTENTS: v } });
        crate::advancements::predicate::ItemPredicate::parse(&json)
            .map(|p| PotionMatch::Predicate(Box::new(p)))
            .map_err(|e| format!("bad potion_contents: {e}"))
    }

    fn test(&self, data: Option<&crate::GameData>, stack: &ItemStack) -> bool {
        match self {
            PotionMatch::Any => true,
            PotionMatch::One(p) => potion_of(stack) == Some(*p),
            PotionMatch::Predicate(p) => p.test(
                data,
                stack,
                &crate::advancements::predicate::LockWorld(data),
            ),
        }
    }
}

/// The potion of a stack's `potion_contents` (`PotionContents.potion`).
pub fn potion_of(stack: &ItemStack) -> Option<u16> {
    let data = stack.component(components::POTION_CONTENTS)?;
    let mut r = hybrid_protocol::codec::Reader::new(data);
    if r.take(1).ok()?.first().copied()? == 0 {
        return None;
    }
    u16::try_from(r.varint().ok()?).ok()
}

/// A `potion_contents` value with only a potion.
pub fn potion_contents(potion: u16) -> Box<[u8]> {
    let mut out = vec![1];
    write_varint(&mut out, i32::from(potion));
    // No custom colour, no custom effects, no custom name.
    out.extend_from_slice(&[0, 0, 0]);
    out.into_boxed_slice()
}

/// What a crafting grid holds (`CraftingInput.Positioned`): the trimmed grid and its offset in
/// the full grid.
#[derive(Clone, Debug, Default)]
pub struct CraftingInput {
    /// Width of the trimmed grid.
    pub width: usize,
    /// Height of the trimmed grid.
    pub height: usize,
    /// Stacks, row by row.
    pub items: Vec<ItemStack>,
    /// Column of the trimmed grid in the full grid.
    pub left: usize,
    /// Row of the trimmed grid in the full grid.
    pub top: usize,
    ingredient_count: usize,
}

impl CraftingInput {
    /// `CraftingInput.ofPositioned(width, height, items)`.
    pub fn of(width: usize, height: usize, grid: &[ItemStack]) -> CraftingInput {
        let mut left = width;
        let mut right = 0;
        let mut top = height;
        let mut bottom = 0;
        let mut any = false;
        for y in 0..height {
            for x in 0..width {
                if grid.get(x + y * width).is_some_and(|s| !s.is_empty()) {
                    any = true;
                    left = left.min(x);
                    right = right.max(x);
                    top = top.min(y);
                    bottom = bottom.max(y);
                }
            }
        }
        if !any {
            return CraftingInput::default();
        }
        let w = right - left + 1;
        let h = bottom - top + 1;
        let mut items = Vec::with_capacity(w * h);
        for y in top..=bottom {
            for x in left..=right {
                items.push(grid.get(x + y * width).cloned().unwrap_or_default());
            }
        }
        let ingredient_count = items.iter().filter(|s| !s.is_empty()).count();
        CraftingInput {
            width: w,
            height: h,
            items,
            left,
            top,
            ingredient_count,
        }
    }

    /// `getItem(x, y)`.
    #[inline]
    pub fn get(&self, x: usize, y: usize) -> &ItemStack {
        self.items
            .get(x + y * self.width)
            .unwrap_or(&ItemStack::EMPTY)
    }

    /// Number of non-empty stacks.
    #[inline]
    pub fn ingredient_count(&self) -> usize {
        self.ingredient_count
    }

    fn non_empty(&self) -> impl Iterator<Item = &ItemStack> {
        self.items.iter().filter(|s| !s.is_empty())
    }
}

/// Burn time and speed of a fuel in one furnace kind.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fuel {
    /// Burn time in ticks.
    pub burn_time: i32,
    /// `speed_multiplier`.
    pub speed: f32,
}

/// All recipes of the loaded data packs.
#[derive(Debug, Default)]
pub struct Recipes {
    /// Crafting recipes in id order.
    pub crafting: Vec<CraftingRecipe>,
    /// Cooking recipes in id order.
    pub cooking: Vec<Cooking>,
    /// Stonecutter recipes in id order.
    pub stonecutting: Vec<Stonecutting>,
    /// Smithing recipes in id order.
    pub smithing: Vec<(String, Smithing)>,
    /// Brewing recipes in id order.
    pub brewing: Vec<Brewing>,
    /// Data pack recipes that could not be loaded, with the reason (registry loading errors:
    /// the caller fails the load). Plugin recipes that fail are only logged.
    pub broken: Vec<crate::registry_errors::ElementError>,
    /// The recipe book displays.
    pub book: book::Book,
    /// Group, category and notification of every loaded recipe, by id.
    pub info: HashMap<String, book::RecipeInfo>,
    /// The `smithing_template`, `smithing_base` and `smithing_addition` property sets.
    smithing_sets: (Vec<u16>, Vec<u16>, Vec<u16>),
    /// Fuels of normal furnaces by item id.
    fuel_normal: HashMap<u16, Fuel>,
    /// Fuels of blast furnaces and smokers (`fast_cooking`) by item id.
    fuel_fast: HashMap<u16, Fuel>,
    /// The `context_int_provider` and `context_float_provider` entries (patched
    /// `cooking_fuel` values refer to them).
    providers: (HashMap<String, Value>, HashMap<String, Value>),
}

/// A `ResolvableInt` / `ResolvableFloat` from the wire (`either(INT or FLOAT, ResourceKey)`)
/// as the provider JSON it stands for: the number or the provider id.
pub fn read_resolvable(
    r: &mut hybrid_protocol::codec::Reader<'_>,
    float: bool,
) -> Option<Value> {
    if r.u8().ok()? != 0 {
        if float {
            serde_json::Number::from_f64(f64::from(r.f32().ok()?)).map(Value::Number)
        } else {
            Some(Value::from(r.i32().ok()?))
        }
    } else {
        Some(Value::String(r.string(32767).ok()?.to_owned()))
    }
}

impl Recipes {
    /// [`Recipes::load`] with plugin recipes (id and recipe file JSON) after the packs'.
    pub fn load_with(
        roots: &[PathBuf],
        tag: &dyn Fn(&str) -> Option<Vec<u16>>,
        extra: &[(String, Value)],
    ) -> Recipes {
        let mut recipe_files = BTreeMap::new();
        let mut int_files = BTreeMap::new();
        let mut float_files = BTreeMap::new();
        for root in roots {
            // `pack.mcmeta`'s filter hides what the packs below have.
            if let Some(filter) = hybrid_datapack::filter::PackFilter::of(root) {
                filter.retain(&mut recipe_files, "recipe", ".json");
                filter.retain(&mut int_files, "context_int_provider", ".json");
                filter.retain(&mut float_files, "context_float_provider", ".json");
            }
            let Ok(dir) = hybrid_datapack::files::read_dir(&root.join("data")) else {
                continue;
            };
            let mut namespaces: Vec<(String, PathBuf)> = dir
                .filter_map(Result::ok)
                .filter(hybrid_datapack::files::DirEntry::is_dir)
                .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
                .collect();
            namespaces.sort();
            for (ns, path) in namespaces {
                crate::loot::collect_json(
                    &path.join("recipe"),
                    &format!("{ns}:"),
                    &mut recipe_files,
                );
                crate::loot::collect_json(
                    &path.join("context_int_provider"),
                    &format!("{ns}:"),
                    &mut int_files,
                );
                crate::loot::collect_json(
                    &path.join("context_float_provider"),
                    &format!("{ns}:"),
                    &mut float_files,
                );
            }
        }
        let mut broken = Vec::new();
        let mut parsed: Vec<(String, Value)> = crate::loot::read_files(&recipe_files)
            .into_iter()
            .filter_map(|(id, r)| match r {
                Ok(v) => Some((id, v)),
                Err(e) => {
                    broken.push(crate::registry_errors::ElementError::new(
                        names::registry::RECIPE,
                        &id,
                        e,
                    ));
                    None
                }
            })
            .collect();
        runtime::add_extra(&mut parsed, extra);
        // `Identifier.compareTo`: path first, then namespace.
        parsed.sort_by(|(a, _), (b, _)| {
            let (ns_a, path_a) = hybrid_data::registry::split_identifier(a);
            let (ns_b, path_b) = hybrid_data::registry::split_identifier(b);
            (path_a, ns_a).cmp(&(path_b, ns_b))
        });
        let mut recipes = Recipes {
            broken,
            ..Recipes::default()
        };
        let mut info = HashMap::new();
        for (id, json) in parsed {
            if let Err(e) = recipes.add(&id, &json, tag) {
                if recipe_files.contains_key(&id) {
                    recipes
                        .broken
                        .push(crate::registry_errors::ElementError::new(
                            names::registry::RECIPE,
                            &id,
                            e,
                        ));
                } else {
                    log::warn!("plugin recipe {id}: {e}");
                }
            } else {
                info.insert(id, book::RecipeInfo::of(&json));
            }
        }
        // A plugin mix can specialize a built-in mix, for example with an exact bottle.
        if !extra.is_empty() {
            recipes
                .brewing
                .sort_by_key(|r| recipe_files.contains_key(&r.id));
        }
        recipes.crafting.shrink_to_fit();
        recipes.book = book::Book::build(&recipes, &info);
        recipes.info = info;
        let ints: HashMap<String, Value> = crate::loot::read_files(&int_files)
            .into_iter()
            .filter_map(|(id, r)| Some((id, r.ok()?)))
            .collect();
        let floats: HashMap<String, Value> = crate::loot::read_files(&float_files)
            .into_iter()
            .filter_map(|(id, r)| Some((id, r.ok()?)))
            .collect();
        let mut sets = (Vec::new(), Vec::new(), Vec::new());
        // `finalizeRecipeLoading` leaves recipes that can't be placed out of the property sets.
        for (_, r) in recipes.smithing.iter().filter(|(_, r)| r.placeable()) {
            let (t, b, a) = match r {
                Smithing::Transform {
                    template,
                    base,
                    addition,
                    ..
                } => (template.as_ref(), base.as_ref(), addition.as_ref()),
                Smithing::Trim {
                    template,
                    base,
                    addition,
                    ..
                } => (Some(template), Some(base), Some(addition)),
            };
            sets.0
                .extend(t.map(|i| i.items().to_vec()).unwrap_or_default());
            sets.1
                .extend(b.map(|i| i.items().to_vec()).unwrap_or_default());
            sets.2
                .extend(a.map(|i| i.items().to_vec()).unwrap_or_default());
        }
        for set in [&mut sets.0, &mut sets.1, &mut sets.2] {
            set.sort_unstable();
            set.dedup();
        }
        recipes.smithing_sets = sets;
        for (provider, items) in fuel::FUELS {
            for fast in [false, true] {
                let ctx = ProviderContext {
                    ints: &ints,
                    floats: &floats,
                    fast,
                };
                let burn_time = ctx.int(&Value::String((*provider).to_owned()), 0);
                let speed = ctx.float(
                    &Value::String(names::context_float_provider::COOKING_SPEED_DEFAULT.to_owned()),
                    0,
                );
                for name in *items {
                    if let Some(item) = ITEM.id(name) {
                        let table = if fast {
                            &mut recipes.fuel_fast
                        } else {
                            &mut recipes.fuel_normal
                        };
                        table.insert(item, Fuel { burn_time, speed });
                    }
                }
            }
        }
        recipes.providers = (ints, floats);
        recipes
    }

    fn add(
        &mut self,
        id: &str,
        json: &Value,
        tag: &dyn Fn(&str) -> Option<Vec<u16>>,
    ) -> Result<(), String> {
        let kind = json
            .get("type")
            .and_then(Value::as_str)
            .ok_or("no type")?
            .trim_start_matches("minecraft:");
        let ing = |key: &str| -> Result<Ingredient, String> {
            ingredient(json.get(key).ok_or_else(|| format!("no {key}"))?, tag)
        };
        let opt_ing = |key: &str| -> Result<Option<Ingredient>, String> {
            json.get(key).map(|v| ingredient(v, tag)).transpose()
        };
        let res = || result(json.get("result").ok_or("no result")?);
        match kind {
            "smelting" | "blasting" | "smoking" | "campfire_cooking" => {
                let kind = match kind {
                    "smelting" => CookingKind::Smelting,
                    "blasting" => CookingKind::Blasting,
                    "smoking" => CookingKind::Smoking,
                    _ => CookingKind::Campfire,
                };
                let default_time = match kind {
                    CookingKind::Smelting => 200,
                    CookingKind::Blasting | CookingKind::Smoking => 100,
                    CookingKind::Campfire => 100,
                };
                #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
                let experience = json
                    .get("experience")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32;
                self.cooking.push(Cooking {
                    id: id.to_owned(),
                    kind,
                    ingredient: ing("ingredient")?,
                    result: res()?,
                    experience,
                    cooking_time: json
                        .get("cookingtime")
                        .and_then(Value::as_i64)
                        .and_then(|n| i32::try_from(n).ok())
                        .unwrap_or(default_time),
                });
            }
            "stonecutting" => self.stonecutting.push(Stonecutting {
                id: id.to_owned(),
                ingredient: ing("ingredient")?,
                result: res()?,
            }),
            "smithing_transform" => self.smithing.push((
                id.to_owned(),
                Smithing::Transform {
                    template: opt_ing("template")?,
                    base: opt_ing("base")?,
                    addition: opt_ing("addition")?,
                    result: res()?,
                },
            )),
            "smithing_trim" => self.smithing.push((
                id.to_owned(),
                Smithing::Trim {
                    template: ing("template")?,
                    base: ing("base")?,
                    addition: ing("addition")?,
                    pattern: json
                        .get("pattern")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                },
            )),
            "brewing" => {
                let input = json.get("input").ok_or("no input")?;
                let reagent = json.get("reagent").ok_or("no reagent")?;
                self.brewing.push(Brewing {
                    id: id.to_owned(),
                    input: ingredient(input.get("item").ok_or("no input item")?, tag)?,
                    input_potion: PotionMatch::parse(input.get("potion_contents"))?,
                    reagent: ingredient(reagent.get("item").ok_or("no reagent item")?, tag)?,
                    reagent_potion: PotionMatch::parse(reagent.get("potion_contents"))?,
                    // `ItemStackTemplate.create()`.
                    output: result(json.get("output").ok_or("no output")?)?,
                });
            }
            _ => return self.add_crafting(id, kind, json, tag),
        }
        Ok(())
    }

    /// The `crafting_*` recipe types of `Self::add`.
    fn add_crafting(
        &mut self,
        id: &str,
        kind: &str,
        json: &Value,
        tag: &dyn Fn(&str) -> Option<Vec<u16>>,
    ) -> Result<(), String> {
        let ing = |key: &str| -> Result<Ingredient, String> {
            ingredient(json.get(key).ok_or_else(|| format!("no {key}"))?, tag)
        };
        let res = || result(json.get("result").ok_or("no result")?);
        let crafting = |kind: Crafting| CraftingRecipe {
            id: id.to_owned(),
            kind,
        };
        match kind {
            "crafting_shaped" => {
                let recipe = shaped(json, tag)?;
                self.crafting.push(crafting(recipe));
            }
            "crafting_shapeless" => {
                let ingredients = json
                    .get("ingredients")
                    .and_then(Value::as_array)
                    .ok_or("no ingredients")?
                    .iter()
                    .map(|v| ingredient(v, tag))
                    .collect::<Result<Vec<_>, _>>()?;
                self.crafting.push(crafting(Crafting::Shapeless {
                    ingredients,
                    result: res()?,
                }));
            }
            "crafting_transmute" => {
                self.crafting.push(crafting(transmute_recipe(json, tag)?));
            }
            "crafting_imbue" => self.crafting.push(crafting(Crafting::Imbue {
                source: ing("source")?,
                material: ing("material")?,
                result: res()?,
            })),
            "crafting_decorated_pot" => self.crafting.push(crafting(Crafting::DecoratedPot {
                back: ing("back")?,
                left: ing("left")?,
                right: ing("right")?,
                front: ing("front")?,
                result: res()?,
            })),
            "crafting_special_repairitem" => self.crafting.push(crafting(Crafting::RepairItem)),
            "crafting_special_bookcloning" => self.crafting.push(crafting(Crafting::BookCloning {
                source: ing("source")?,
                material: ing("material")?,
                result: res()?,
            })),
            "crafting_dye" => self.crafting.push(crafting(Crafting::Dye {
                target: ing("target")?,
                dye: ing("dye")?,
                result: transmute_result(json)?,
            })),
            "crafting_special_bannerduplicate" => {
                self.crafting.push(crafting(Crafting::BannerDuplicate {
                    banner: ing("banner")?,
                    result: transmute_result(json)?,
                }));
            }
            "crafting_special_shielddecoration" => {
                self.crafting.push(crafting(Crafting::ShieldDecoration {
                    banner: ing("banner")?,
                    target: ing("target")?,
                    result: transmute_result(json)?,
                }));
            }
            "crafting_special_mapextending" => {
                self.crafting.push(crafting(Crafting::MapExtending {
                    map: ing("map")?,
                    material: ing("material")?,
                    result: transmute_result(json)?,
                }));
            }
            "crafting_special_firework_star" => {
                self.crafting
                    .push(crafting(firework_star_recipe(json, tag)?));
            }
            "crafting_special_firework_star_fade" => {
                self.crafting.push(crafting(Crafting::FireworkStarFade {
                    target: ing("target")?,
                    dye: ing("dye")?,
                    result: res()?,
                }));
            }
            "crafting_special_firework_rocket" => {
                self.crafting.push(crafting(Crafting::FireworkRocket {
                    shell: ing("shell")?,
                    fuel: ing("fuel")?,
                    star: ing("star")?,
                    result: res()?,
                }));
            }
            other => return Err(format!("unknown recipe type {other}")),
        }
        Ok(())
    }

    /// `Recipe.placementInfo()` with the shape (`None` for `NOT_PLACEABLE`).
    pub fn placement(&self, r: book::RecipeRef) -> Option<Placement> {
        let seq = |ingredients: Vec<Ingredient>| Placement {
            slots: (0..ingredients.len()).map(Some).collect(),
            ingredients,
            shaped: None,
        };
        let placement = match r {
            book::RecipeRef::Crafting(i) => match &self.crafting.get(i)?.kind {
                Crafting::Shaped {
                    width,
                    height,
                    cells,
                    ingredients,
                    ..
                } => {
                    let mut out = Vec::new();
                    let mut slots = Vec::with_capacity(cells.len());
                    for cell in cells {
                        match cell.and_then(|c| ingredients.get(c)) {
                            Some(ing) => {
                                slots.push(Some(out.len()));
                                out.push(ing.clone());
                            }
                            None => slots.push(None),
                        }
                    }
                    Some(Placement {
                        ingredients: out,
                        slots,
                        shaped: Some((*width, *height)),
                    })
                }
                Crafting::Shapeless { ingredients, .. } => Some(seq(ingredients.clone())),
                Crafting::Transmute {
                    input,
                    material,
                    max,
                    ..
                } => {
                    let mut list = vec![input.clone()];
                    for _ in 0..*max {
                        list.push(material.clone());
                    }
                    Some(seq(list))
                }
                Crafting::Imbue {
                    source, material, ..
                } => {
                    let mut list = vec![material.clone(); 9];
                    if let Some(c) = list.get_mut(4) {
                        *c = source.clone();
                    }
                    Some(seq(list))
                }
                Crafting::Dye { target, dye, .. } => Some(seq(vec![target.clone(), dye.clone()])),
                _ => None,
            },
            book::RecipeRef::Cooking(i) => Some(seq(vec![self.cooking.get(i)?.ingredient.clone()])),
            // Stonecutter and smithing recipes have no recipe book menu.
            book::RecipeRef::Stonecutting(_) | book::RecipeRef::Smithing(_) => None,
        };
        // An empty ingredient (an empty tag) makes the recipe `NOT_PLACEABLE`.
        placement.filter(|p| !p.ingredients.iter().any(Ingredient::is_empty))
    }

    /// `recipeMatches` of a crafting recipe on a grid.
    pub fn crafting_matches(&self, index: usize, input: &CraftingInput) -> bool {
        input.ingredient_count > 0
            && self
                .crafting
                .get(index)
                .is_some_and(|r| r.kind.matches(input))
    }

    /// `getRecipeFor(CRAFTING, input)`: the first crafting recipe that matches, with its
    /// index.
    #[inline]
    pub fn crafting_for(&self, input: &CraftingInput) -> Option<usize> {
        self.crafting_for_in(input, &|_| None)
    }

    /// [`Self::crafting_for`] with the level's map data: `map_scale` is the scale of a filled
    /// map's data (`MapItem.getSavedData(map, level).scale`), which `MapExtendingRecipe`
    /// needs to be below [`hybrid_item::components::MAX_SCALE`].
    pub fn crafting_for_in(
        &self,
        input: &CraftingInput,
        map_scale: &dyn Fn(&ItemStack) -> Option<i8>,
    ) -> Option<usize> {
        if input.ingredient_count == 0 {
            return None;
        }
        self.crafting.iter().position(|r| {
            r.kind.matches(input)
                && match r.kind {
                    Crafting::MapExtending { .. } => filled_map(input)
                        .and_then(map_scale)
                        .is_some_and(|scale| scale < hybrid_item::components::MAX_SCALE),
                    _ => true,
                }
        })
    }

    /// `assemble` of the crafting recipe `index`.
    #[inline]
    pub fn assemble(
        &self,
        data: Option<&crate::GameData>,
        index: usize,
        input: &CraftingInput,
    ) -> ItemStack {
        self.crafting
            .get(index)
            .map(|r| r.kind.assemble(data, input))
            .unwrap_or_default()
    }

    /// `getRemainingItems` of the crafting recipe `index` (or the defaults without one).
    pub fn remainders(&self, index: Option<usize>, input: &CraftingInput) -> Vec<ItemStack> {
        match index.and_then(|i| self.crafting.get(i)) {
            Some(CraftingRecipe {
                kind: Crafting::BookCloning { .. },
                ..
            }) => {
                // The original book stays.
                let mut out = default_remainders(input);
                for (slot, stack) in out.iter_mut().zip(&input.items) {
                    if stack.is_empty() && !slot.is_empty() {
                        continue;
                    }
                    if !slot.is_empty() {
                        continue;
                    }
                    if item::item_id(stack) == hybrid_data::item::ids::WRITTEN_BOOK {
                        *slot = stack.with_count(1);
                    }
                }
                out
            }
            Some(CraftingRecipe {
                kind: Crafting::BannerDuplicate { .. },
                ..
            }) => {
                // `BannerDuplicateRecipe.getRemainingItems`: the banner with patterns stays.
                let mut out = default_remainders(input);
                for (slot, stack) in out.iter_mut().zip(&input.items) {
                    if slot.is_empty() && banner_layers(stack) != 0 {
                        *slot = stack.with_count(1);
                    }
                }
                out
            }
            _ => default_remainders(input),
        }
    }

    /// The first cooking recipe of `kind` for `input`.
    pub fn cooking_for(&self, kind: CookingKind, input: &ItemStack) -> Option<&Cooking> {
        if input.is_empty() {
            return None;
        }
        self.cooking
            .iter()
            .find(|r| r.kind == kind && r.ingredient.test(input))
    }

    /// Whether any cooking recipe of `kind` takes `input` (`isValidInput`).
    #[inline]
    pub fn is_cooking_input(&self, kind: CookingKind, input: &ItemStack) -> bool {
        self.cooking_for(kind, input).is_some()
    }

    /// The fuel value of `stack` in a furnace; `fast` for blast furnaces and smokers.
    pub fn fuel(&self, stack: &ItemStack, fast: bool) -> Option<Fuel> {
        // `FuelValues.burnDuration`: the stack's own `cooking_fuel` (patched or removed).
        use hybrid_protocol::components::ids::COOKING_FUEL;
        if stack.is_empty() {
            return None;
        }
        if let Some(p) = stack.patch() {
            if let Some(v) = p.get(COOKING_FUEL) {
                let mut r = hybrid_protocol::codec::Reader::new(v);
                let burn = read_resolvable(&mut r, false)?;
                let speed = read_resolvable(&mut r, true)?;
                let ctx = ProviderContext {
                    ints: &self.providers.0,
                    floats: &self.providers.1,
                    fast,
                };
                return Some(Fuel {
                    burn_time: ctx.int(&burn, 0),
                    speed: ctx.float(&speed, 0),
                })
                .filter(|f| f.burn_time > 0);
            }
            if p.is_removed(COOKING_FUEL) {
                return None;
            }
        }
        let table = if fast {
            &self.fuel_fast
        } else {
            &self.fuel_normal
        };
        table.get(&stack.item).copied()
    }

    /// `ResolvableFloat.get` of a `brewing_fuel` speed multiplier (a number or a
    /// `context_float_provider` id).
    pub fn resolve_float(&self, v: &Value) -> f32 {
        ProviderContext {
            ints: &self.providers.0,
            floats: &self.providers.1,
            fast: false,
        }
        .float(v, 0)
    }

    /// `stack.has(DataComponents.COOKING_FUEL)`: the stack's own or its item's fuel component,
    /// whatever burn time it gives.
    pub fn has_cooking_fuel(&self, stack: &ItemStack) -> bool {
        use hybrid_protocol::components::ids::COOKING_FUEL;
        if stack.is_empty() {
            return false;
        }
        if let Some(p) = stack.patch() {
            if p.get(COOKING_FUEL).is_some() {
                return true;
            }
            if p.is_removed(COOKING_FUEL) {
                return false;
            }
        }
        self.fuel_normal.contains_key(&stack.item)
    }

    /// The smithing property sets: template, base and addition items, sorted.
    pub fn smithing_sets(&self) -> (&[u16], &[u16], &[u16]) {
        (
            &self.smithing_sets.0,
            &self.smithing_sets.1,
            &self.smithing_sets.2,
        )
    }

    /// `PotionBrewing.mix`: the brewing recipe for a bottle and a reagent.
    pub fn brewing_for(
        &self,
        data: Option<&crate::GameData>,
        bottle: &ItemStack,
        reagent: &ItemStack,
    ) -> Option<&Brewing> {
        if bottle.is_empty() || reagent.is_empty() {
            return None;
        }
        self.brewing.iter().find(|r| {
            r.input.test(bottle)
                && r.input_potion.test(data, bottle)
                && r.reagent.test(reagent)
                && r.reagent_potion.test(data, reagent)
        })
    }

    /// `PotionBrewing.isIngredient`: whether any recipe takes `stack` as its reagent.
    #[inline]
    pub fn is_brewing_reagent(&self, stack: &ItemStack) -> bool {
        // The `brewing_reagent` property set: the reagent items only.
        self.brewing.iter().any(|r| r.reagent.test(stack))
    }

    /// `ClientboundUpdateRecipesPacket`: the property sets and the stonecutter recipes.
    pub fn update_packet(&self) -> hybrid_protocol::packets::play::clientbound::UpdateRecipes {
        use hybrid_protocol::packets::play::clientbound::{StonecutterEntry, UpdateRecipes};
        let set = |items: &mut Vec<i32>, ingredient: &Ingredient| {
            items.extend(ingredient.items().iter().map(|&i| i32::from(i)));
        };
        let mut sets: Vec<(String, Vec<i32>)> = Vec::new();
        let mut add = |key: &str, items: Vec<i32>| {
            let mut items = items;
            items.sort_unstable();
            items.dedup();
            sets.push((qualify(key).into_owned(), items));
        };
        for (key, kind) in [
            ("furnace_input", CookingKind::Smelting),
            ("blast_furnace_input", CookingKind::Blasting),
            ("smoker_input", CookingKind::Smoking),
            ("campfire_input", CookingKind::Campfire),
        ] {
            let mut items = Vec::new();
            for r in self.cooking.iter().filter(|r| r.kind == kind) {
                set(&mut items, &r.ingredient);
            }
            add(key, items);
        }
        let (mut base, mut template, mut addition) = (Vec::new(), Vec::new(), Vec::new());
        for (_, r) in self.smithing.iter().filter(|(_, r)| r.placeable()) {
            match r {
                Smithing::Transform {
                    template: t,
                    base: b,
                    addition: a,
                    ..
                } => {
                    if let Some(b) = b {
                        set(&mut base, b);
                    }
                    if let Some(t) = t {
                        set(&mut template, t);
                    }
                    if let Some(a) = a {
                        set(&mut addition, a);
                    }
                }
                Smithing::Trim {
                    template: t,
                    base: b,
                    addition: a,
                    ..
                } => {
                    set(&mut base, b);
                    set(&mut template, t);
                    set(&mut addition, a);
                }
            }
        }
        add("smithing_base", base);
        add("smithing_template", template);
        add("smithing_addition", addition);
        let (mut inputs, mut reagents) = (Vec::new(), Vec::new());
        for r in &self.brewing {
            set(&mut inputs, &r.input);
            set(&mut reagents, &r.reagent);
        }
        add("brewing_input", inputs);
        add("brewing_reagent", reagents);
        UpdateRecipes {
            item_sets: sets,
            stonecutter: self
                .stonecutting
                .iter()
                .filter(|r| !r.ingredient.is_empty())
                .map(|r| StonecutterEntry {
                    input: r.ingredient.wire(),
                    result: r.result.clone(),
                })
                .collect(),
        }
    }

    /// The stonecutter recipes for `input`, in id order.
    #[inline]
    pub fn stonecutting_for<'a>(
        &'a self,
        input: &'a ItemStack,
    ) -> impl Iterator<Item = &'a Stonecutting> + 'a {
        self.stonecutting
            .iter()
            .filter(move |r| r.ingredient.test(input))
    }
}

/// The `crafting_transmute` arm of `Recipes::add`.
fn transmute_recipe(
    json: &Value,
    tag: &dyn Fn(&str) -> Option<Vec<u16>>,
) -> Result<Crafting, String> {
    let ing = |key: &str| -> Result<Ingredient, String> {
        ingredient(json.get(key).ok_or_else(|| format!("no {key}"))?, tag)
    };
    let (min, max) = match json.get("material_count") {
        None => (1, 1),
        Some(Value::Number(n)) => {
            let n = n.as_i64().and_then(|n| i32::try_from(n).ok()).unwrap_or(1);
            (n, n)
        }
        Some(v) => (
            v.get("min")
                .and_then(Value::as_i64)
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or(1),
            v.get("max")
                .and_then(Value::as_i64)
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or(8),
        ),
    };
    let result = json.get("result").ok_or("no result")?;
    let result = match result {
        Value::String(s) => TransmuteResult {
            item: Some(item_id(s)?),
            count: 1,
            components: None,
        },
        v => TransmuteResult {
            item: v
                .get("id")
                .and_then(Value::as_str)
                .map(item_id)
                .transpose()?,
            count: count_of(v),
            components: transmute_components(v)?,
        },
    };
    Ok(Crafting::Transmute {
        input: ing("input")?,
        material: ing("material")?,
        min,
        max,
        add_material_count: json
            .get("add_material_count_to_result")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        result,
    })
}

/// The `crafting_special_firework_star` arm of `Recipes::add`.
fn firework_star_recipe(
    json: &Value,
    tag: &dyn Fn(&str) -> Option<Vec<u16>>,
) -> Result<Crafting, String> {
    let ing = |key: &str| -> Result<Ingredient, String> {
        ingredient(json.get(key).ok_or_else(|| format!("no {key}"))?, tag)
    };
    let res = || result(json.get("result").ok_or("no result")?);
    let mut shapes = Vec::new();
    let map = json
        .get("shapes")
        .and_then(Value::as_object)
        .ok_or("no shapes")?;
    for (name, value) in map {
        let shape = FIREWORK_SHAPES
            .iter()
            .position(|s| s == name)
            .and_then(|i| i32::try_from(i).ok())
            .ok_or_else(|| format!("unknown firework shape {name}"))?;
        shapes.push((shape, ingredient(value, tag)?));
    }
    Ok(Crafting::FireworkStar {
        shapes,
        trail: ing("trail")?,
        twinkle: ing("twinkle")?,
        fuel: ing("fuel")?,
        dye: ing("dye")?,
        result: res()?,
    })
}

/// `PlacementInfo` of a recipe and its shape.
#[derive(Clone, Debug)]
pub struct Placement {
    /// `ingredients`.
    pub ingredients: Vec<Ingredient>,
    /// `slotsToIngredientIndex` (`None` = -1).
    pub slots: Vec<Option<usize>>,
    /// Width and height of a shaped recipe.
    pub shaped: Option<(usize, usize)>,
}

#[cfg(test)]
mod fuel_component_tests {
    use super::*;

    /// `FuelValues.burnDuration` reads the stack's `cooking_fuel` (I6-35 of #272): a patched
    /// value (number or provider id) replaces the item's, a removed one makes it no fuel.
    #[test]
    fn patched_and_removed_cooking_fuel() {
        use hybrid_protocol::components::ids::COOKING_FUEL;
        let mut recipes = Recipes::default();
        recipes
            .providers
            .0
            .insert("minecraft:test/burn".into(), Value::from(250));
        let coal = ITEM.id("minecraft:coal").unwrap();
        recipes.fuel_normal.insert(
            coal,
            Fuel {
                burn_time: 1600,
                speed: 1.0,
            },
        );
        let plain = ItemStack::new(coal, 1);
        assert_eq!(recipes.fuel(&plain, false).unwrap().burn_time, 1600);
        // Burn time: the provider `minecraft:test/burn`; speed: the number 2.0.
        let mut wire = vec![0u8];
        hybrid_protocol::codec::write_str(&mut wire, "minecraft:test/burn");
        wire.push(1);
        wire.extend_from_slice(&2.0f32.to_be_bytes());
        let mut patched = plain.clone();
        patched.patch_mut().set(COOKING_FUEL, wire.into());
        let fuel = recipes.fuel(&patched, false).unwrap();
        assert_eq!((fuel.burn_time, fuel.speed), (250, 2.0));
        let mut stick = ItemStack::new(ITEM.id("minecraft:stick").unwrap(), 1);
        let mut constant = vec![1u8];
        constant.extend_from_slice(&40i32.to_be_bytes());
        constant.push(1);
        constant.extend_from_slice(&1.0f32.to_be_bytes());
        stick.patch_mut().set(COOKING_FUEL, constant.into());
        assert_eq!(recipes.fuel(&stick, true).unwrap().burn_time, 40);
        let mut removed = plain;
        removed.remove_component(COOKING_FUEL);
        assert!(recipes.fuel(&removed, false).is_none());
    }
}
