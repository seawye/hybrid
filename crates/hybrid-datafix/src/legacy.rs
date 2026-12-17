//! The fixes of 1.16.1 (2567) up to 1.20 that structure templates still need: data packs ship
//! templates saved by those versions, and Vanilla upgrades them when it loads them
//! (`StructureTemplateManager.readStructure`). Chunks of these versions are refused, so only
//! templates reach these steps. Fixes of versions before 2567 are not ported.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_nbt::{Compound, List, Tag};

use super::{bool_or, compound_mut, get_str, id_of, int_or, list_mut, list_of, ns, rename};

/// `LegacyBlockRenameFix` of 2680 (grass path).
const GRASS_PATH: &[(&str, &str)] = &[("minecraft:grass_path", "minecraft:dirt_path")];

/// `LegacyBlockRenameFix` and `ItemRenameFix` of 2690 (copper oxidation terms).
const COPPER_2690: &[(&str, &str)] = &[
    (
        "minecraft:weathered_copper_block",
        "minecraft:oxidized_copper_block",
    ),
    (
        "minecraft:semi_weathered_copper_block",
        "minecraft:weathered_copper_block",
    ),
    (
        "minecraft:lightly_weathered_copper_block",
        "minecraft:exposed_copper_block",
    ),
    (
        "minecraft:weathered_cut_copper",
        "minecraft:oxidized_cut_copper",
    ),
    (
        "minecraft:semi_weathered_cut_copper",
        "minecraft:weathered_cut_copper",
    ),
    (
        "minecraft:lightly_weathered_cut_copper",
        "minecraft:exposed_cut_copper",
    ),
    (
        "minecraft:weathered_cut_copper_stairs",
        "minecraft:oxidized_cut_copper_stairs",
    ),
    (
        "minecraft:semi_weathered_cut_copper_stairs",
        "minecraft:weathered_cut_copper_stairs",
    ),
    (
        "minecraft:lightly_weathered_cut_copper_stairs",
        "minecraft:exposed_cut_copper_stairs",
    ),
    (
        "minecraft:weathered_cut_copper_slab",
        "minecraft:oxidized_cut_copper_slab",
    ),
    (
        "minecraft:semi_weathered_cut_copper_slab",
        "minecraft:weathered_cut_copper_slab",
    ),
    (
        "minecraft:lightly_weathered_cut_copper_slab",
        "minecraft:exposed_cut_copper_slab",
    ),
    (
        "minecraft:waxed_semi_weathered_copper",
        "minecraft:waxed_weathered_copper",
    ),
    (
        "minecraft:waxed_lightly_weathered_copper",
        "minecraft:waxed_exposed_copper",
    ),
    (
        "minecraft:waxed_semi_weathered_cut_copper",
        "minecraft:waxed_weathered_cut_copper",
    ),
    (
        "minecraft:waxed_lightly_weathered_cut_copper",
        "minecraft:waxed_exposed_cut_copper",
    ),
    (
        "minecraft:waxed_semi_weathered_cut_copper_stairs",
        "minecraft:waxed_weathered_cut_copper_stairs",
    ),
    (
        "minecraft:waxed_lightly_weathered_cut_copper_stairs",
        "minecraft:waxed_exposed_cut_copper_stairs",
    ),
    (
        "minecraft:waxed_semi_weathered_cut_copper_slab",
        "minecraft:waxed_weathered_cut_copper_slab",
    ),
    (
        "minecraft:waxed_lightly_weathered_cut_copper_slab",
        "minecraft:waxed_exposed_cut_copper_slab",
    ),
];

/// 2691: copper suffixes.
const COPPER_2691: &[(&str, &str)] = &[
    ("minecraft:waxed_copper", "minecraft:waxed_copper_block"),
    (
        "minecraft:oxidized_copper_block",
        "minecraft:oxidized_copper",
    ),
    (
        "minecraft:weathered_copper_block",
        "minecraft:weathered_copper",
    ),
    ("minecraft:exposed_copper_block", "minecraft:exposed_copper"),
];

/// 2696: grimstone to deepslate.
const GRIMSTONE: &[(&str, &str)] = &[
    ("minecraft:grimstone", "minecraft:deepslate"),
    (
        "minecraft:grimstone_slab",
        "minecraft:cobbled_deepslate_slab",
    ),
    (
        "minecraft:grimstone_stairs",
        "minecraft:cobbled_deepslate_stairs",
    ),
    (
        "minecraft:grimstone_wall",
        "minecraft:cobbled_deepslate_wall",
    ),
    (
        "minecraft:polished_grimstone",
        "minecraft:polished_deepslate",
    ),
    (
        "minecraft:polished_grimstone_slab",
        "minecraft:polished_deepslate_slab",
    ),
    (
        "minecraft:polished_grimstone_stairs",
        "minecraft:polished_deepslate_stairs",
    ),
    (
        "minecraft:polished_grimstone_wall",
        "minecraft:polished_deepslate_wall",
    ),
    ("minecraft:grimstone_tiles", "minecraft:deepslate_tiles"),
    (
        "minecraft:grimstone_tile_slab",
        "minecraft:deepslate_tile_slab",
    ),
    (
        "minecraft:grimstone_tile_stairs",
        "minecraft:deepslate_tile_stairs",
    ),
    (
        "minecraft:grimstone_tile_wall",
        "minecraft:deepslate_tile_wall",
    ),
    ("minecraft:grimstone_bricks", "minecraft:deepslate_bricks"),
    (
        "minecraft:grimstone_brick_slab",
        "minecraft:deepslate_brick_slab",
    ),
    (
        "minecraft:grimstone_brick_stairs",
        "minecraft:deepslate_brick_stairs",
    ),
    (
        "minecraft:grimstone_brick_wall",
        "minecraft:deepslate_brick_wall",
    ),
    (
        "minecraft:chiseled_grimstone",
        "minecraft:chiseled_deepslate",
    ),
];

/// 2700: cave vines blocks.
const CAVE_VINES: &[(&str, &str)] = &[
    ("minecraft:cave_vines_head", "minecraft:cave_vines"),
    ("minecraft:cave_vines_body", "minecraft:cave_vines_plant"),
];

/// 2717: flowering azalea leaves.
const AZALEA: &[(&str, &str)] = &[(
    "minecraft:azalea_leaves_flowers",
    "minecraft:flowering_azalea_leaves",
)];

/// 3438: the first pottery shard names.
const SHARDS_3438: &[(&str, &str)] = &[
    (
        "minecraft:pottery_shard_archer",
        "minecraft:archer_pottery_shard",
    ),
    (
        "minecraft:pottery_shard_prize",
        "minecraft:prize_pottery_shard",
    ),
    (
        "minecraft:pottery_shard_arms_up",
        "minecraft:arms_up_pottery_shard",
    ),
    (
        "minecraft:pottery_shard_skull",
        "minecraft:skull_pottery_shard",
    ),
];

/// 3447: pottery shards became sherds.
const SHARDS_3447: &[(&str, &str)] = &[
    (
        "minecraft:angler_pottery_shard",
        "minecraft:angler_pottery_sherd",
    ),
    (
        "minecraft:archer_pottery_shard",
        "minecraft:archer_pottery_sherd",
    ),
    (
        "minecraft:arms_up_pottery_shard",
        "minecraft:arms_up_pottery_sherd",
    ),
    (
        "minecraft:blade_pottery_shard",
        "minecraft:blade_pottery_sherd",
    ),
    (
        "minecraft:brewer_pottery_shard",
        "minecraft:brewer_pottery_sherd",
    ),
    (
        "minecraft:burn_pottery_shard",
        "minecraft:burn_pottery_sherd",
    ),
    (
        "minecraft:danger_pottery_shard",
        "minecraft:danger_pottery_sherd",
    ),
    (
        "minecraft:explorer_pottery_shard",
        "minecraft:explorer_pottery_sherd",
    ),
    (
        "minecraft:friend_pottery_shard",
        "minecraft:friend_pottery_sherd",
    ),
    (
        "minecraft:heart_pottery_shard",
        "minecraft:heart_pottery_sherd",
    ),
    (
        "minecraft:heartbreak_pottery_shard",
        "minecraft:heartbreak_pottery_sherd",
    ),
    (
        "minecraft:howl_pottery_shard",
        "minecraft:howl_pottery_sherd",
    ),
    (
        "minecraft:miner_pottery_shard",
        "minecraft:miner_pottery_sherd",
    ),
    (
        "minecraft:mourner_pottery_shard",
        "minecraft:mourner_pottery_sherd",
    ),
    (
        "minecraft:plenty_pottery_shard",
        "minecraft:plenty_pottery_sherd",
    ),
    (
        "minecraft:prize_pottery_shard",
        "minecraft:prize_pottery_sherd",
    ),
    (
        "minecraft:sheaf_pottery_shard",
        "minecraft:sheaf_pottery_sherd",
    ),
    (
        "minecraft:shelter_pottery_shard",
        "minecraft:shelter_pottery_sherd",
    ),
    (
        "minecraft:skull_pottery_shard",
        "minecraft:skull_pottery_sherd",
    ),
    (
        "minecraft:snort_pottery_shard",
        "minecraft:snort_pottery_sherd",
    ),
];

/// `ItemStackSpawnEggFix` (3209): the egg of a pig spawn egg's entity.
pub(super) const SPAWN_EGGS: &[&str] = &[
    "bat",
    "blaze",
    "cave_spider",
    "chicken",
    "cow",
    "creeper",
    "donkey",
    "elder_guardian",
    "ender_dragon",
    "enderman",
    "endermite",
    "evocation_illager",
    "ghast",
    "guardian",
    "horse",
    "husk",
    "iron_golem",
    "llama",
    "magma_cube",
    "mooshroom",
    "mule",
    "ocelot",
    "pufferfish",
    "parrot",
    "pig",
    "polar_bear",
    "rabbit",
    "sheep",
    "shulker",
    "silverfish",
    "skeleton",
    "skeleton_horse",
    "slime",
    "snow_golem",
    "spider",
    "squid",
    "stray",
    "turtle",
    "vex",
    "villager",
    "vindication_illager",
    "witch",
    "wither",
    "wither_skeleton",
    "wolf",
    "zombie",
    "zombie_horse",
    "zombie_pigman",
    "zombie_villager",
];

/// `GoatHornIdFix` (3094): the instruments by sound variant.
const GOAT_HORNS: [&str; 8] = [
    "minecraft:ponder_goat_horn",
    "minecraft:sing_goat_horn",
    "minecraft:seek_goat_horn",
    "minecraft:feel_goat_horn",
    "minecraft:admire_goat_horn",
    "minecraft:call_goat_horn",
    "minecraft:yearn_goat_horn",
    "minecraft:dream_goat_horn",
];

/// `EntityVariantFix` of cats (3086): `CatType` ids.
const CAT_TYPES: [&str; 11] = [
    "minecraft:tabby",
    "minecraft:black",
    "minecraft:red",
    "minecraft:siamese",
    "minecraft:british",
    "minecraft:calico",
    "minecraft:persian",
    "minecraft:ragdoll",
    "minecraft:white",
    "minecraft:jellie",
    "minecraft:all_black",
];

/// The `LegacyBlockRenameFix` table of a version step.
pub(super) fn block_renames(key: i32) -> &'static [(&'static str, &'static str)] {
    match key {
        2680_0 => GRASS_PATH,
        2690_0 => COPPER_2690,
        2691_0 => COPPER_2691,
        2696_0 => GRIMSTONE,
        2700_0 => CAVE_VINES,
        2717_0 => AZALEA,
        _ => &[],
    }
}

/// The `ItemRenameFix` table of a version step.
pub(super) fn item_renames(key: i32) -> &'static [(&'static str, &'static str)] {
    match key {
        2680_0 => GRASS_PATH,
        2690_0 => COPPER_2690,
        2691_0 => COPPER_2691,
        2696_0 => GRIMSTONE,
        2717_0 => AZALEA,
        3438_0 => SHARDS_3438,
        3447_0 => SHARDS_3447,
        _ => &[],
    }
}

fn renamed(name: &str, renames: &[(&str, &'static str)]) -> Option<&'static str> {
    let name = ns(name);
    renames
        .iter()
        .find(|(old, _)| name == *old)
        .map(|(_, new)| *new)
}

/// A block name of a step before 1.20.
pub(super) fn block_name(key: i32, name: &str) -> Option<&'static str> {
    renamed(name, block_renames(key))
}

/// The fixes of a step before 1.20 of a block state (`{Name, Properties}`).
pub(super) fn block_state(c: &mut Compound, key: i32) {
    // `CauldronRenameFix`.
    if key == 2679_0 {
        // Vanilla compares the name as it is, without a namespace added.
        if get_str(c, "Name") == Some("minecraft:cauldron") {
            let level = compound_mut(c, "Properties")
                .and_then(|p| get_str(p, "level").map(str::to_owned))
                .unwrap_or_else(|| "0".to_owned());
            if level == "0" {
                c.remove("Properties");
            } else {
                c.insert("Name", "minecraft:water_cauldron");
            }
        }
        return;
    }
    if let Some(Tag::String(name)) = c.get_mut("Name")
        && let Some(new) = block_name(key, name)
    {
        new.clone_into(name);
    }
}

/// The fixes of a step before 1.20 of an item stack (`id`, `Count`, `tag`).
pub(super) fn item(c: &mut Compound, key: i32) {
    if let Some(Tag::String(id)) = c.get_mut("id")
        && let Some(new) = renamed(id, item_renames(key))
    {
        new.clone_into(id);
    }
    let id = id_of(c, "id");
    let Some(tag) = compound_mut(c, "tag") else {
        return;
    };
    match key {
        3094_0 if id == "minecraft:goat_horn" => {
            let variant = int_or(tag.remove("SoundVariant").as_ref(), 0);
            let index = usize::try_from(variant)
                .ok()
                .filter(|&i| i < GOAT_HORNS.len());
            tag.insert("instrument", GOAT_HORNS[index.unwrap_or(0)]);
        }
        // `FilteredBooksFix`.
        3097_0 if id == "minecraft:writable_book" || id == "minecraft:written_book" => {
            tag.remove("filtered_title");
            tag.remove("filtered_pages");
        }
        // `ItemStackSpawnEggFix`.
        3209_0 if id == "minecraft:pig_spawn_egg" => {
            let entity = compound_mut(tag, "EntityTag")
                .and_then(|e| get_str(e, "id"))
                .map(|e| ns(e).into_owned());
            if let Some(entity) = entity {
                let egg = entity
                    .strip_prefix("minecraft:")
                    .filter(|name| SPAWN_EGGS.contains(name))
                    .map_or_else(
                        || "minecraft:pig_spawn_egg".to_owned(),
                        |name| format!("minecraft:{name}_spawn_egg"),
                    );
                c.insert("id", egg);
            }
        }
        // `EffectDurationFix` of potion items.
        3322_0
            if matches!(
                id.as_str(),
                "minecraft:potion"
                    | "minecraft:splash_potion"
                    | "minecraft:lingering_potion"
                    | "minecraft:tipped_arrow"
            ) =>
        {
            effect_durations(tag, "CustomPotionEffects");
        }
        _ => {}
    }
}

/// `EffectDurationFix` of an effect list.
fn effect_durations(c: &mut Compound, field: &str) {
    for effect in list_mut(c, field).into_iter().flatten() {
        let Tag::Compound(effect) = effect else {
            continue;
        };
        let duration = int_or(effect.get("Duration"), -1);
        if let Some(data) = compound_mut(effect, "FactorCalculationData") {
            let timestamp = int_or(data.remove("effect_changed_timestamp").as_ref(), -1);
            data.insert("ticks_active", timestamp.wrapping_sub(duration));
        }
    }
}

/// The fixes of a step before 1.20 of an entity.
pub(super) fn entity(c: &mut Compound, key: i32) {
    let id = id_of(c, "id");
    match key {
        // `AbstractArrowPickupFix`.
        2702_0
            if matches!(
                id.as_str(),
                "minecraft:arrow" | "minecraft:spectral_arrow" | "minecraft:trident"
            ) && c.get("pickup").is_none() =>
        {
            let from_player = bool_or(c.remove("player").as_ref(), true);
            c.insert("pickup", i8::from(from_player));
        }
        2831_0 if id == "minecraft:spawner_minecart" => spawner_data(c),
        3086_0 if id == "minecraft:cat" => variant(c, "CatType", |i| {
            CAT_TYPES
                .get(usize::try_from(i).unwrap_or(usize::MAX))
                .copied()
                .unwrap_or("minecraft:tabby")
        }),
        3087_0 if id == "minecraft:frog" => variant(c, "Variant", |i| match i {
            0 => "minecraft:temperate",
            1 => "minecraft:warm",
            2 => "minecraft:cold",
            // An id without a name stays a number: the map has no default.
            _ => "",
        }),
        3090_0 if id == "minecraft:painting" => {
            rename(c, "Motive", "variant");
            rename(c, "Facing", "facing");
        }
        3093_0 if id == "minecraft:goat" => {
            c.insert("HasLeftHorn", true);
            c.insert("HasRightHorn", true);
        }
        3097_0 if id == "minecraft:cat" => {
            if let Some(Tag::String(v)) = c.get_mut("variant")
                && v == "minecraft:british"
            {
                "minecraft:british_shorthair".clone_into(v);
            }
        }
        3322_0 => {
            for field in ["Effects", "ActiveEffects", "CustomPotionEffects"] {
                effect_durations(c, field);
            }
        }
        _ => {}
    }
}

/// `EntityVariantFix`: the number in `from` becomes the named `variant`. Vanilla's fix sets
/// `variant` next to the old field and keeps that one.
fn variant(c: &mut Compound, from: &str, name: fn(i64) -> &'static str) {
    let Some(old) = c.get(from).cloned() else {
        return;
    };
    let value = match old.as_i64().map(name) {
        Some(name) if !name.is_empty() => Tag::String(name.to_owned()),
        _ => old,
    };
    c.insert("variant", value);
}

/// `SpawnerDataFix` (2831) of an `UNTAGGED_SPAWNER`: the entity of `SpawnData` and of each
/// `SpawnPotentials` entry moves into `entity` of a spawn data compound.
fn spawner_data(c: &mut Compound) {
    if let Some(Tag::Compound(entity)) = c.remove("SpawnData") {
        c.insert("SpawnData", Compound::new().with("entity", entity));
    }
    for entry in list_mut(c, "SpawnPotentials").into_iter().flatten() {
        let Tag::Compound(old) = entry else {
            continue;
        };
        let weight = int_or(old.get("Weight"), 1);
        let mut data = old.clone();
        data.remove("Weight");
        let entity = data.remove("Entity");
        if let Some(entity) = entity {
            data.insert("entity", entity);
        }
        *old = Compound::new().with("weight", weight).with("data", data);
    }
}

/// The fixes of a step before 1.20 of a block entity.
pub(super) fn block_entity(c: &mut Compound, key: i32) {
    let id = id_of(c, "id");
    match key {
        2831_0 if id == "minecraft:mob_spawner" => spawner_data(c),
        // `FilteredSignsFix`.
        3097_0 if id == "minecraft:sign" => {
            for field in [
                "FilteredText1",
                "FilteredText2",
                "FilteredText3",
                "FilteredText4",
            ] {
                c.remove(field);
            }
        }
        3438_0 => {
            if id == "minecraft:suspicious_sand" {
                c.insert("id", "minecraft:brushable_block");
            }
            if id_of(c, "id") == "minecraft:brushable_block" {
                rename(c, "loot_table", "LootTable");
                rename(c, "loot_table_seed", "LootTableSeed");
            }
        }
        3439_0 if id == "minecraft:sign" => double_sided_sign(c),
        3439_1 if id == "minecraft:hanging_sign" => double_sided_sign(c),
        _ => {}
    }
}

/// `BlockEntitySignDoubleSidedEditableTextFix`.
fn double_sided_sign(c: &mut Compound) {
    let empty = || Tag::String("{\"text\":\"\"}".to_owned());
    let lines: Vec<Tag> = (1..=4)
        .map(|i| c.get(&format!("Text{i}")).cloned().unwrap_or_else(empty))
        .collect();
    let filtered: Vec<Option<Tag>> = (1..=4)
        .map(|i| c.get(&format!("FilteredText{i}")).cloned())
        .collect();
    let mut front = Compound::new()
        .with("messages", list_of(lines.clone()))
        .with(
            "color",
            c.get("Color")
                .cloned()
                .unwrap_or_else(|| Tag::String("black".to_owned())),
        )
        .with(
            "has_glowing_text",
            c.get("GlowingText").cloned().unwrap_or(Tag::Byte(0)),
        );
    if filtered.iter().any(Option::is_some) {
        let merged = filtered
            .into_iter()
            .zip(lines)
            .map(|(line, fallback)| line.unwrap_or(fallback))
            .collect();
        front.insert("filtered_messages", Tag::List(List(merged)));
    }
    let back = Compound::new()
        .with(
            "messages",
            list_of(vec![empty(), empty(), empty(), empty()]),
        )
        .with("color", "black")
        .with("has_glowing_text", false);
    c.insert("front_text", front);
    c.insert("back_text", back);
    c.insert("is_waxed", false);
    c.insert("_filtered_correct", true);
    for field in [
        "Text1",
        "Text2",
        "Text3",
        "Text4",
        "FilteredText1",
        "FilteredText2",
        "FilteredText3",
        "FilteredText4",
        "Color",
        "GlowingText",
    ] {
        c.remove(field);
    }
}
