//! Block entities of 1.12 to 1.19 and their nested items and entities.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates like Java's primitive conversions"
)]

use hybrid_nbt::{Compound, Tag};

use super::entity::{self, namespace_id, namespaced};
use super::{block, item, steps, text};
use crate::{Ctx, compound_mut, get_str, id_of, int_or, list_mut};

/// The block entities whose `Items` are typed in 1.20 (`registerInventory` of the schemas).
const INVENTORIES: &[&str] = &[
    "minecraft:furnace",
    "minecraft:chest",
    "minecraft:trapped_chest",
    "minecraft:dispenser",
    "minecraft:dropper",
    "minecraft:brewing_stand",
    "minecraft:hopper",
    "minecraft:shulker_box",
    "minecraft:barrel",
    "minecraft:smoker",
    "minecraft:blast_furnace",
    "minecraft:campfire",
    "minecraft:chiseled_bookshelf",
];

/// `BlockEntityCustomNameToComponentFix.NAMEABLE_BLOCK_ENTITIES`.
const NAMEABLE: &[&str] = &[
    "minecraft:beacon",
    "minecraft:banner",
    "minecraft:brewing_stand",
    "minecraft:chest",
    "minecraft:trapped_chest",
    "minecraft:dispenser",
    "minecraft:dropper",
    "minecraft:enchanting_table",
    "minecraft:furnace",
    "minecraft:hopper",
    "minecraft:shulker_box",
];

/// One block entity (`BLOCK_ENTITY`). The own fixes up to `cx.own_done` are skipped (an item's
/// `BlockEntityTag` runs them with its item), nested objects start at `cx.from`. Vanilla's typed
/// fixers do not see block entities without an id.
pub(super) fn block_entity(c: &mut Compound, cx: Ctx) {
    if get_str(c, "id").is_none() {
        return;
    }
    namespace_id(c);
    // `BlockEntityJukeboxFix` replaces `RecordItem` by a new stack made of `Record`.
    let new_record = cx.runs(1451_6)
        && id_of(c, "id") == "minecraft:jukebox"
        && record_disc(int_or(c.get("Record"), 0)).is_some();
    for key in steps(cx) {
        step(c, key);
    }
    let cx = cx.child();
    let record_cx = if new_record { cx.at_least(1451_6) } else { cx };
    children(c, cx, record_cx);
}

/// The fixes of one version step of a block entity's own fields (for an item's
/// `BlockEntityTag` too).
pub(super) fn step(c: &mut Compound, key: i32) {
    if get_str(c, "id").is_none() {
        return;
    }
    namespace_id(c);
    let id = id_of(c, "id");
    match key {
        1451_2 if id == "minecraft:piston" => piston(c),
        // `BlockEntityBannerColorFix`.
        1451_5 if id == "minecraft:banner" => {
            if let Some(base) = c.get_mut("Base") {
                *base = Tag::Int(15i32.wrapping_sub(int_or(Some(base), 0)));
            }
            for pattern in list_mut(c, "Patterns").into_iter().flatten() {
                if let Tag::Compound(pattern) = pattern
                    && let Some(color) = pattern.get_mut("Color")
                {
                    *color = Tag::Int(15i32.wrapping_sub(int_or(Some(color), 0)));
                }
            }
        }
        // `BlockEntityJukeboxFix`.
        1451_6 if id == "minecraft:jukebox" => {
            if let Some(disc) = record_disc(int_or(c.get("Record"), 0)) {
                c.remove("Record");
                let stack = Compound::new().with("id", disc).with("Count", 1i8);
                c.insert("RecordItem", stack);
            }
        }
        1458_0 if NAMEABLE.contains(&id.as_str()) => custom_name(c),
        1488_0 if id == "minecraft:command_block" => custom_name(c),
        // `BlockEntityKeepPacked`.
        1500_0 if id == "DUMMY" => c.insert("keepPacked", true),
        // `WeaponSmithChestLootTableFix`.
        1914_0 if id == "minecraft:chest" => {
            if get_str(c, "LootTable") == Some("minecraft:chests/village_blacksmith") {
                c.insert("LootTable", "minecraft:chests/village/village_weaponsmith");
            }
        }
        // `OminousBannerBlockEntityRenameFix`.
        1953_0 if id == "minecraft:banner" => {
            if let Some(Tag::String(name)) = c.get_mut("CustomName") {
                *name = name.replace(
                    "\"translate\":\"block.minecraft.illager_banner\"",
                    "\"translate\":\"block.minecraft.ominous_banner\"",
                );
            }
        }
        2209_0 | 2508_0 | 2528_0 | 2680_0 | 2690_0 | 2691_0 | 2696_0 | 2700_0 | 2717_0
            if id == "minecraft:jigsaw" =>
        {
            if let Some(Tag::String(state)) = c.get_mut("final_state") {
                block::flat_block_state(state, key);
            }
        }
        2501_0
            if matches!(
                id.as_str(),
                "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker"
            ) =>
        {
            furnace_recipes(c);
        }
        // `BlockEntityUUIDFix`.
        2514_0 if id == "minecraft:conduit" => entity::replace_ml(c, "target_uuid", "Target"),
        2514_0 if id == "minecraft:skull" => {
            if let Some(mut owner) = c.remove("Owner") {
                if let Tag::Compound(owner) = &mut owner {
                    entity::replace_string(owner, "Id", "Id");
                }
                c.insert("SkullOwner", owner);
            }
        }
        // `JigsawPropertiesFix`.
        2518_0 if id == "minecraft:jigsaw" => {
            let name = get_str(c, "attachement_type")
                .unwrap_or("minecraft:empty")
                .to_owned();
            let pool = get_str(c, "target_pool")
                .unwrap_or("minecraft:empty")
                .to_owned();
            c.insert("name", name.clone());
            c.insert("target", name);
            c.remove("attachement_type");
            c.insert("pool", pool);
            c.remove("target_pool");
        }
        3084_0 if id == "minecraft:sculk_sensor" || id == "minecraft:sculk_shrieker" => {
            entity::game_event(c);
        }
        // `ItemRenameFix` of the pot's `shards` (`ITEM_NAME`); `DecoratedPotFieldRenameFix`
        // (3448) moves no data, so `shards` stays as these fixes left it.
        3438_0 | 3447_0 if id == "minecraft:decorated_pot" => {
            for shard in list_mut(c, "shards").into_iter().flatten() {
                if let Tag::String(name) = shard {
                    let full = namespaced(name);
                    *name = crate::legacy::item_renames(key)
                        .iter()
                        .find(|(old, _)| full == *old)
                        .map_or(full, |(_, new)| (*new).to_owned());
                }
            }
            crate::legacy::block_entity(c, key);
        }
        _ => crate::legacy::block_entity(c, key),
    }
}

/// The nested objects of a block entity, at their 1.20 places.
fn children(c: &mut Compound, cx: Ctx, record_cx: Ctx) {
    let id = id_of(c, "id");
    if INVENTORIES.contains(&id.as_str()) {
        for stack in list_mut(c, "Items").into_iter().flatten() {
            item::item(stack, cx);
        }
    }
    match id.as_str() {
        "minecraft:jukebox" => item_field(c, "RecordItem", record_cx),
        "minecraft:lectern" => item_field(c, "Book", cx),
        "minecraft:brushable_block" | "minecraft:decorated_pot" => item_field(c, "item", cx),
        "minecraft:mob_spawner" => spawner(c, cx),
        "minecraft:piston" => {
            if let Some(Tag::Compound(state)) = c.get_mut("blockState") {
                block::block_state(state, cx.at_least(1451_2));
            }
        }
        "minecraft:beehive" => {
            for bee in list_mut(c, "Bees").into_iter().flatten() {
                if let Tag::Compound(bee) = bee
                    && let Some(data) = bee.get_mut("EntityData")
                {
                    entity::entity_tree(data, cx);
                }
            }
        }
        _ => {}
    }
}

/// The entities of a spawner (`UNTAGGED_SPAWNER` in its 1.20 form: spawners and spawner
/// minecarts).
pub(super) fn spawner(c: &mut Compound, cx: Ctx) {
    for potential in list_mut(c, "SpawnPotentials").into_iter().flatten() {
        if let Tag::Compound(potential) = potential
            && let Some(data) = compound_mut(potential, "data")
            && let Some(entity) = data.get_mut("entity")
        {
            entity::entity_tree(entity, cx);
        }
    }
    if let Some(data) = compound_mut(c, "SpawnData")
        && let Some(entity) = data.get_mut("entity")
    {
        entity::entity_tree(entity, cx);
    }
}

/// The item stack of an optional field.
fn item_field(c: &mut Compound, field: &str, cx: Ctx) {
    if let Some(stack) = c.get_mut(field) {
        item::item(stack, cx);
    }
}

/// `BlockEntityBlockStateFix` (`1451_2`): the piston's moving block as a block state.
fn piston(c: &mut Compound) {
    let block = int_or(c.remove("blockId").as_ref(), 0);
    let data = int_or(c.remove("blockData").as_ref(), 0) & 15;
    c.insert(
        "blockState",
        entity::legacy_state(block.wrapping_shl(4) | data),
    );
}

/// `ItemIdFix` and `ItemStackTheFlatteningFix` of a jukebox's numeric `Record`: the music
/// discs (2256 to 2267). Jukeboxes save `RecordItem` since long before 1.12; other numbers are
/// left as they are.
fn record_disc(id: i32) -> Option<&'static str> {
    const DISCS: [&str; 12] = [
        "minecraft:music_disc_13",
        "minecraft:music_disc_cat",
        "minecraft:music_disc_blocks",
        "minecraft:music_disc_chirp",
        "minecraft:music_disc_far",
        "minecraft:music_disc_mall",
        "minecraft:music_disc_mellohi",
        "minecraft:music_disc_stal",
        "minecraft:music_disc_strad",
        "minecraft:music_disc_ward",
        "minecraft:music_disc_11",
        "minecraft:music_disc_wait",
    ];
    let index = usize::try_from(id.checked_sub(2256)?).ok()?;
    DISCS.get(index).copied()
}

/// `BlockEntityCustomNameToComponentFix.fixTagCustomName`: a name as a text component, an empty
/// one dropped.
fn custom_name(c: &mut Compound) {
    let name = get_str(c, "CustomName").unwrap_or("");
    if name.is_empty() {
        c.remove("CustomName");
    } else {
        let json = text::plain_json(name);
        c.insert("CustomName", json);
    }
}

/// `FurnaceRecipeFix` (2501): `RecipeLocation<i>` and `RecipeAmount<i>` become the map
/// `RecipesUsed`, present even when empty.
fn furnace_recipes(c: &mut Compound) {
    let size = int_or(c.remove("RecipesUsedSize").as_ref(), 0);
    let mut indexes: Vec<i32> = c
        .iter()
        .filter_map(|(key, _)| {
            let digits = key
                .strip_prefix("RecipeLocation")
                .or_else(|| key.strip_prefix("RecipeAmount"))?;
            let i = digits.parse::<i32>().ok()?;
            (i.to_string() == digits && (0..size).contains(&i)).then_some(i)
        })
        .collect();
    indexes.sort_unstable();
    indexes.dedup();
    let mut used = Compound::new();
    for i in indexes {
        let location = c.remove(&format!("RecipeLocation{i}"));
        let amount = int_or(c.remove(&format!("RecipeAmount{i}")).as_ref(), 0);
        if amount > 0
            && let Some(Tag::String(location)) = location
        {
            used.insert(namespaced(&location), amount);
        }
    }
    c.insert("RecipesUsed", used);
}
