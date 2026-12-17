//! Entities and player data of 1.12 to 1.19 and their nested items, passengers and block states.

mod early;
mod uuid;
mod villager;

use hybrid_nbt::{Compound, Tag};

use super::{block, block_entity, item, steps};
use crate::{Ctx, compound_mut, get_str, id_of, list_mut};

pub(super) use early::legacy_state;
pub(super) use uuid::{replace_ml, replace_string};

/// An entity with its passengers (`ENTITY_TREE`). The root's own fixes up to `cx.own_done` are
/// skipped (an item's `EntityTag` runs them with its item), nested objects start at `cx.from`.
pub(super) fn entity_tree(tag: &mut Tag, cx: Ctx) {
    let Tag::Compound(c) = tag else { return };
    entity(c, cx);
    for passenger in list_mut(c, "Passengers").into_iter().flatten() {
        entity_tree(passenger, cx.child());
    }
}

/// One entity (`ENTITY`). Vanilla's typed fixers do not see entities without an id.
fn entity(c: &mut Compound, cx: Ctx) {
    if get_str(c, "id").is_none() {
        return;
    }
    namespace_id(c);
    for key in steps(cx) {
        step(c, key);
    }
    children(c, cx.child());
}

/// [`ensure_namespaced`](crate::ensure_namespaced) as an owned string.
pub(super) fn namespaced(id: &str) -> String {
    crate::ensure_namespaced(id).into_owned()
}

/// The `id` of a typed entity or block entity as Vanilla's fixers write it back.
pub(super) fn namespace_id(c: &mut Compound) {
    if let Some(Tag::String(id)) = c.get_mut("id") {
        let full = namespaced(id);
        if full != *id {
            *id = full;
        }
    }
}

/// The fixes of one version step of an entity's own fields (for an item's `EntityTag` too).
pub(super) fn step(c: &mut Compound, key: i32) {
    if get_str(c, "id").is_none() {
        return;
    }
    namespace_id(c);
    let id = id_of(c, "id");
    match key {
        1451_3 => early::block_states(c, &id),
        1451_5 => early::step_1451_5(c, &id),
        1456_0 if id == "minecraft:item_frame" => early::item_frame_facing(c),
        1458_0 => early::custom_name(c, &id),
        1460_0 if id == "minecraft:painting" => early::painting_motive(c),
        // `ColorlessShulkerEntityFix`.
        1474_0 if id == "minecraft:shulker" => {
            if crate::int_or(c.get("Color"), 0) == 10 {
                c.insert("Color", 16i8);
            }
        }
        1483_0 | 1486_0 | 1510_0 | 1928_0 | 2509_0 => early::rename(c, key, &id),
        // `CommandBlockMinecartCustomNameFix`.
        1488_0 if id == "minecraft:commandblock_minecart" => {
            if let Some(Tag::String(name)) = c.get_mut("CustomName") {
                *name = super::text::plain_json(name);
            }
        }
        1904_0 if id == "minecraft:ocelot" => early::cat_split(c),
        // `CatTypeFix`.
        1917_0 if id == "minecraft:cat" => {
            if crate::int_or(c.get("CatType"), 0) == 9 {
                c.insert("CatType", 10);
            }
        }
        1918_0 | 1955_0 | 1963_0 | 2505_0 | 2516_0 | 2533_0 => villager::step(c, key, &id),
        2511_0 => uuid::projectile_owner(c, &id),
        // `SplashPotionItemFieldRenameFix` casts the typed `Potion` to `Item`; `Potion` stays
        // as the fixes before made it.
        2511_1 if id == "minecraft:potion" => {
            if let Some(potion) = c.get("Potion").cloned() {
                c.insert("Item", potion);
            }
        }
        2514_0 => uuid::entity(c, &id),
        2523_0 => legacy_attribute_names(c),
        // `StriderGravityFix`.
        2529_0 if id == "minecraft:strider" => {
            if crate::bool_or(c.get("NoGravity"), false) {
                c.insert("NoGravity", false);
            }
        }
        2535_0 if id == "minecraft:shulker" => early::shulker_rotation(c),
        3084_0 if id == "minecraft:warden" || id == "minecraft:allay" => game_event(c),
        _ => crate::legacy::entity(c, key),
    }
}

/// The nested objects of an entity, at their 1.20 places. Objects a fix created start at that
/// fix's version.
fn children(c: &mut Compound, cx: Ctx) {
    let id = id_of(c, "id");
    items(c, "ArmorItems", cx);
    items(c, "HandItems", cx);
    let states = cx.at_least(1451_3);
    match id.as_str() {
        "minecraft:villager" | "minecraft:wandering_trader" => {
            items(c, "Inventory", cx);
            villager::trades(c, cx);
        }
        "minecraft:zombie_villager" => villager::trades(c, cx),
        "minecraft:pillager" | "minecraft:piglin" | "minecraft:allay" => {
            items(c, "Inventory", cx);
        }
        "minecraft:horse" => {
            item_field(c, "ArmorItem", cx);
            item_field(c, "SaddleItem", cx);
        }
        "minecraft:donkey" | "minecraft:mule" => {
            items(c, "Items", cx);
            item_field(c, "SaddleItem", cx);
        }
        "minecraft:llama" | "minecraft:trader_llama" => {
            items(c, "Items", cx);
            item_field(c, "SaddleItem", cx);
            item_field(c, "DecorItem", cx);
        }
        "minecraft:skeleton_horse" | "minecraft:zombie_horse" => item_field(c, "SaddleItem", cx),
        "minecraft:chest_boat" => items(c, "Items", cx),
        "minecraft:item" | "minecraft:item_frame" | "minecraft:glow_item_frame" => {
            item_field(c, "Item", cx);
        }
        "minecraft:firework_rocket" => item_field(c, "FireworksItem", cx),
        "minecraft:item_display" => item_field(c, "item", cx),
        "minecraft:block_display" => block_state_field(c, "block_state", cx),
        "minecraft:trident" => {
            item_field(c, "Trident", cx);
            block_state_field(c, "inBlockState", states);
        }
        "minecraft:arrow" | "minecraft:spectral_arrow" => {
            block_state_field(c, "inBlockState", states);
        }
        // The thrown potion's item was the typed `Potion` until `2511_1` copied it to `Item`;
        // the old `Potion` keeps only the fixes before.
        "minecraft:potion" => {
            item_field(c, "Potion", cx.until(2511_1));
            item_field(c, "Item", cx);
        }
        "minecraft:enderman" => block_state_field(c, "carriedBlockState", states),
        "minecraft:falling_block" => {
            block_state_field(c, "BlockState", states);
            if let Some(Tag::Compound(data)) = c.get_mut("TileEntityData") {
                block_entity::block_entity(data, cx);
            }
        }
        "minecraft:minecart"
        | "minecraft:command_block_minecart"
        | "minecraft:furnace_minecart"
        | "minecraft:tnt_minecart" => block_state_field(c, "DisplayState", states),
        "minecraft:chest_minecart" | "minecraft:hopper_minecart" => {
            block_state_field(c, "DisplayState", states);
            items(c, "Items", cx);
        }
        "minecraft:spawner_minecart" => {
            block_state_field(c, "DisplayState", states);
            block_entity::spawner(c, cx);
        }
        _ => {}
    }
}

/// A player (`PLAYER`): its own fields (Vanilla's entity fixes do not reach players), the
/// recipe book, inventories, the root vehicle and the shoulder entities.
pub(super) fn player(root: &mut Compound, cx: Ctx) {
    if let Some(book) = compound_mut(root, "recipeBook") {
        for field in ["recipes", "toBeDisplayed"] {
            for recipe in list_mut(book, field).into_iter().flatten() {
                if let Tag::String(name) = recipe {
                    *name = namespaced(name);
                }
            }
        }
    }
    for key in steps(cx) {
        match key {
            1502_0 | 1510_0 | 2100_0 => recipe_book(root, key),
            2514_0 => uuid::player(root),
            2523_0 => legacy_attribute_names(root),
            // `LegacyDimensionIdFix`.
            2537_0 => {
                if let Some(dimension) = root.get_mut("Dimension")
                    && crate::number(dimension).is_some()
                {
                    let name = match crate::int_or(Some(dimension), 0) {
                        -1 => "minecraft:the_nether",
                        1 => "minecraft:the_end",
                        _ => "minecraft:overworld",
                    };
                    *dimension = Tag::String(name.to_owned());
                }
            }
            // `EffectDurationFix`; the player has no id, so only this fix of the step applies.
            3322_0 => crate::legacy::entity(root, key),
            _ => {}
        }
    }
    items(root, "Inventory", cx);
    items(root, "EnderItems", cx);
    if let Some(vehicle) = compound_mut(root, "RootVehicle")
        && let Some(entity) = vehicle.get_mut("Entity")
    {
        entity_tree(entity, cx);
    }
    for field in ["ShoulderEntityLeft", "ShoulderEntityRight"] {
        if let Some(entity) = root.get_mut(field) {
            entity_tree(entity, cx);
        }
    }
}

/// `NamespacedTypeRenameFix` of `RECIPE` (1502 `RecipesFix`, 1510 `RecipesRenameningFix`, 2100
/// sugar) on the recipe book.
fn recipe_book(root: &mut Compound, key: i32) {
    let renames: &[(&str, &str)] = match key {
        1502_0 => early::RECIPES_1502,
        1510_0 => early::RECIPES_1510,
        _ => &[("minecraft:sugar", "minecraft:sugar_from_sugar_cane")],
    };
    let Some(book) = compound_mut(root, "recipeBook") else {
        return;
    };
    for field in ["recipes", "toBeDisplayed"] {
        for recipe in list_mut(book, field).into_iter().flatten() {
            if let Tag::String(name) = recipe
                && let Some((_, new)) = renames.iter().find(|(old, _)| namespaced(name) == *old)
            {
                (*new).clone_into(name);
            }
        }
    }
}

/// `AttributesRenameLegacy` (2523) of an entity's or player's `Attributes`.
fn legacy_attribute_names(c: &mut Compound) {
    const RENAMES: &[(&str, &str)] = &[
        ("generic.maxHealth", "minecraft:generic.max_health"),
        ("Max Health", "minecraft:generic.max_health"),
        (
            "zombie.spawnReinforcements",
            "minecraft:zombie.spawn_reinforcements",
        ),
        (
            "Spawn Reinforcements Chance",
            "minecraft:zombie.spawn_reinforcements",
        ),
        ("horse.jumpStrength", "minecraft:horse.jump_strength"),
        ("Jump Strength", "minecraft:horse.jump_strength"),
        ("generic.followRange", "minecraft:generic.follow_range"),
        ("Follow Range", "minecraft:generic.follow_range"),
        (
            "generic.knockbackResistance",
            "minecraft:generic.knockback_resistance",
        ),
        (
            "Knockback Resistance",
            "minecraft:generic.knockback_resistance",
        ),
        ("generic.movementSpeed", "minecraft:generic.movement_speed"),
        ("Movement Speed", "minecraft:generic.movement_speed"),
        ("generic.flyingSpeed", "minecraft:generic.flying_speed"),
        ("Flying Speed", "minecraft:generic.flying_speed"),
        ("generic.attackDamage", "minecraft:generic.attack_damage"),
        (
            "generic.attackKnockback",
            "minecraft:generic.attack_knockback",
        ),
        ("generic.attackSpeed", "minecraft:generic.attack_speed"),
        (
            "generic.armorToughness",
            "minecraft:generic.armor_toughness",
        ),
    ];
    for attribute in list_mut(c, "Attributes").into_iter().flatten() {
        if let Tag::Compound(attribute) = attribute
            && let Some(Tag::String(name)) = attribute.get_mut("Name")
            && let Some((_, new)) = RENAMES.iter().find(|(old, _)| name == old)
        {
            (*new).clone_into(name);
        }
    }
}

/// `NamespacedTypeRenameFix` of `GAME_EVENT_NAME` (3084) at `listener.event.game_event`
/// (sculk sensors and shriekers, wardens, allays).
pub(super) fn game_event(c: &mut Compound) {
    const RENAMES: &[(&str, &str)] = &[
        ("minecraft:block_press", "minecraft:block_activate"),
        ("minecraft:block_switch", "minecraft:block_activate"),
        ("minecraft:block_unpress", "minecraft:block_deactivate"),
        ("minecraft:block_unswitch", "minecraft:block_deactivate"),
        ("minecraft:drinking_finish", "minecraft:drink"),
        ("minecraft:elytra_free_fall", "minecraft:elytra_glide"),
        ("minecraft:entity_damaged", "minecraft:entity_damage"),
        ("minecraft:entity_dying", "minecraft:entity_die"),
        ("minecraft:entity_killed", "minecraft:entity_die"),
        ("minecraft:mob_interact", "minecraft:entity_interact"),
        ("minecraft:ravager_roar", "minecraft:entity_roar"),
        ("minecraft:ring_bell", "minecraft:block_change"),
        ("minecraft:shulker_close", "minecraft:container_close"),
        ("minecraft:shulker_open", "minecraft:container_open"),
        ("minecraft:wolf_shaking", "minecraft:entity_shake"),
    ];
    if let Some(listener) = compound_mut(c, "listener")
        && let Some(event) = compound_mut(listener, "event")
        && let Some(Tag::String(name)) = event.get_mut("game_event")
    {
        let full = namespaced(name);
        *name = RENAMES
            .iter()
            .find(|(old, _)| full == *old)
            .map_or(full, |(_, new)| (*new).to_owned());
    }
}

/// The item stacks of a list field.
fn items(c: &mut Compound, field: &str, cx: Ctx) {
    for stack in list_mut(c, field).into_iter().flatten() {
        item::item(stack, cx);
    }
}

/// The item stack of an optional field.
fn item_field(c: &mut Compound, field: &str, cx: Ctx) {
    if let Some(stack) = c.get_mut(field) {
        item::item(stack, cx);
    }
}

/// The block state of an optional field.
fn block_state_field(c: &mut Compound, field: &str, cx: Ctx) {
    if let Some(Tag::Compound(state)) = c.get_mut(field) {
        block::block_state(state, cx);
    }
}
