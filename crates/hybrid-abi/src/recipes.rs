//! `hybrid.recipes`: the recipes of the data packs and the recipes plugins add at runtime,
//! and which recipes players have discovered (their recipe book).

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Recipe types, as the recipe files name them.
        pub mod recipe_type: u32 {
            /// Another type (special recipes such as banner duplication).
            UNKNOWN = 0,
            /// `crafting_shaped`: `pattern` with `keys`.
            SHAPED = 1,
            /// `crafting_shapeless`: `ingredients`.
            SHAPELESS = 2,
            /// `crafting_transmute`: `ingredients` are the input and the material.
            TRANSMUTE = 3,
            /// `smelting`: one ingredient.
            SMELTING = 4,
            /// `blasting`: one ingredient.
            BLASTING = 5,
            /// `smoking`: one ingredient.
            SMOKING = 6,
            /// `campfire_cooking`: one ingredient.
            CAMPFIRE_COOKING = 7,
            /// `stonecutting`: one ingredient.
            STONECUTTING = 8,
            /// `smithing_transform`: `ingredients` are template, base and addition.
            SMITHING_TRANSFORM = 9,
            /// `smithing_trim`: `ingredients` are template, base and addition; `trim_pattern`.
            SMITHING_TRIM = 10,
            /// Since 1.4. `brewing`: the two ingredients are the input and the reagent.
            BREWING = 11,
        }
        /// Recipe book categories, as the recipe files name them.
        pub mod recipe_category: u32 {
            /// None or another.
            UNKNOWN = 0,
            /// `building` (crafting).
            BUILDING = 1,
            /// `redstone` (crafting).
            REDSTONE = 2,
            /// `equipment` (crafting).
            EQUIPMENT = 3,
            /// `misc` (crafting and cooking).
            MISC = 4,
            /// `food` (cooking).
            FOOD = 5,
            /// `blocks` (cooking).
            BLOCKS = 6,
        }
        /// What a [`RecipeChoice`] names.
        pub mod choice_kind: u32 {
            /// Not known.
            UNKNOWN = 0,
            /// An item, e.g. `minecraft:oak_planks`.
            ITEM = 1,
            /// An item tag without `#`, e.g. `minecraft:planks`.
            TAG = 2,
            /// Since 1.3. An exact item stack (Bukkit's `ExactChoice`), its SNBT as
            /// `items.from_snbt` reads it: a stack matches with the same item and the same
            /// components, its count aside. An ingredient's choices are all stacks or none.
            STACK = 3,
        }
    }
    structs {
        /// One item or item tag an ingredient accepts.
        pub struct RecipeChoice {
            /// One of [`choice_kind`].
            pub kind: u32,
            /// The item or tag id; the stack's SNBT for [`choice_kind::STACK`].
            pub key: Str,
        }
        /// An ingredient: any of its choices (one tag, or items).
        pub struct RecipeIngredient {
            /// The choices.
            pub choices: Items<RecipeChoice>,
        }
        /// A symbol of a shaped recipe's pattern with its ingredient.
        pub struct PatternKey {
            /// The symbol, a Unicode code point.
            pub symbol: u32,
            /// The ingredient.
            pub ingredient: RecipeIngredient,
        }
        /// A recipe (`add`, `info`). The fields a type does not use are empty or zero.
        pub struct Recipe {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its id, `namespace:path`; a plugin's recipes have its id as namespace.
            pub key: Str,
            /// One of [`recipe_type`].
            pub recipe_type: u32,
            /// One of [`recipe_category`].
            pub category: u32,
            /// The recipe book group; empty for none.
            pub group: Str,
            /// The result (the host copies it).
            pub result: ItemStack,
            /// The rows of a shaped recipe, at most 3 of at most 3 symbols (space: empty).
            pub pattern: Items<Str>,
            /// The symbols of a shaped recipe's pattern.
            pub keys: Items<PatternKey>,
            /// The ingredients of the other types, in the order [`recipe_type`] gives.
            pub ingredients: Items<RecipeIngredient>,
            /// Experience of a cooking recipe.
            pub experience: f32,
            /// Ticks of a cooking recipe.
            pub cooking_time: i32,
            /// The toast when a player discovers it.
            pub show_notification: Bool,
            /// The trim pattern of a smithing trim recipe, e.g. `minecraft:coast`.
            pub trim_pattern: Str,
        }
    }
}

interface! {
    /// Recipes of the data packs and of plugins. Plugin recipes go through the same recipe
    /// manager; after a change every player gets the recipes and the recipe book again
    /// (changes are applied together at the next tick). A plugin's recipes go when it is
    /// disabled. From any thread.
    pub interface Recipes = "hybrid.recipes" (1, 4), export hybrid_recipes {
        /// The ids of all loaded recipes.
        fn list(plugin: PluginId) -> Each<Str> [global];
        /// A recipe (one element); [`status::NOT_FOUND`] for an unknown id. Special recipes
        /// report [`recipe_type::UNKNOWN`] with their result only.
        fn info(plugin: PluginId, key: Str) -> Each<Recipe> [global];
        /// Adds a recipe of the plugin (a key without a namespace gets the plugin's id); false
        /// when a recipe of that id exists. [`status::INVALID_ARGUMENT`] for a recipe the
        /// recipe manager rejects.
        fn add(plugin: PluginId, recipe: In<Recipe>) -> Bool [global];
        /// Removes a recipe a plugin added; false when there is none of that id. Since 1.1 also
        /// a data pack's recipe (Bukkit's `removeRecipe`), until the server stops; a key
        /// without a namespace names the plugin's recipe first, then the `minecraft` one.
        fn remove(plugin: PluginId, key: Str) -> Bool [global];
        /// Discovers (non-zero) or forgets a recipe for a player, as `/recipe give` and
        /// `/recipe take`; false when it changed nothing.
        fn discover(ctx: Ctx, player: Uuid, key: Str, discovered: Bool) -> Bool [write(player)];
        /// The ids of the recipes a player has discovered.
        fn discovered(ctx: Ctx, player: Uuid) -> Each<Str> [read(player)];
        /// Since 1.1. Removes every recipe, the data packs' and the plugins' (Bukkit's
        /// `clearRecipes`), until the server stops; recipes added after it stay.
        fn clear(plugin: PluginId) [global];
        /// Since 1.2. Crafts the items of a crafting grid (3 by 3 for 9 items, 2 by 2 for 4, row
        /// by row; empty slots as [`item_stack::EMPTY`]) as a crafting table would in the world
        /// (Bukkit's `craftItemResult`): nothing when no recipe matches, else first the result
        /// (`assemble`), then for each slot of the grid what stays there after the craft
        /// (`getRemainingItems`, e.g. empty buckets). [`status::INVALID_ARGUMENT`] for a grid of
        /// another size. The grid's stacks stay the caller's.
        fn craft(ctx: Ctx, world: WorldHandle, grid: Items<ItemStack>) -> Each<ItemStack> [read(world)];
        /// Since 1.2. The id of the recipe [`Recipes::craft`] would use for the grid;
        /// [`status::NOT_FOUND`] when none matches.
        fn craft_recipe(ctx: Ctx, world: WorldHandle, grid: Items<ItemStack>) -> Str [read(world)];
    }
}

unit!(Recipes);
