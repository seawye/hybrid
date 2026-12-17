//! The entity fixes of 1.13 (1451 to 1510), the renames of later entity types and the shulker
//! rotation (2535).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates like Java's `byteValue` and `(byte)`"
)]

use hybrid_data::registry::qualify;
use hybrid_nbt::{Compound, List, Tag};

use super::namespaced;
use crate::pre120::{tables, text};
use crate::{get_str, int_or, number};

/// `RecipesFix.RECIPES` (1502).
pub(super) const RECIPES_1502: &[(&str, &str)] = &[
    ("minecraft:acacia_wooden_slab", "minecraft:acacia_slab"),
    ("minecraft:birch_wooden_slab", "minecraft:birch_slab"),
    (
        "minecraft:black_stained_hardened_clay",
        "minecraft:black_terracotta",
    ),
    (
        "minecraft:blue_stained_hardened_clay",
        "minecraft:blue_terracotta",
    ),
    ("minecraft:boat", "minecraft:oak_boat"),
    (
        "minecraft:bone_meal_from_block",
        "minecraft:bone_meal_from_bone_block",
    ),
    ("minecraft:bone_meal_from_bone", "minecraft:bone_meal"),
    ("minecraft:brick_block", "minecraft:bricks"),
    (
        "minecraft:brown_stained_hardened_clay",
        "minecraft:brown_terracotta",
    ),
    (
        "minecraft:chiseled_stonebrick",
        "minecraft:chiseled_stone_bricks",
    ),
    (
        "minecraft:cyan_stained_hardened_clay",
        "minecraft:cyan_terracotta",
    ),
    ("minecraft:dark_oak_wooden_slab", "minecraft:dark_oak_slab"),
    ("minecraft:end_bricks", "minecraft:end_stone_bricks"),
    ("minecraft:fence_gate", "minecraft:oak_fence_gate"),
    ("minecraft:fence", "minecraft:oak_fence"),
    ("minecraft:golden_rail", "minecraft:powered_rail"),
    (
        "minecraft:gold_ingot_from_block",
        "minecraft:gold_ingot_from_gold_block",
    ),
    (
        "minecraft:gray_stained_hardened_clay",
        "minecraft:gray_terracotta",
    ),
    (
        "minecraft:green_stained_hardened_clay",
        "minecraft:green_terracotta",
    ),
    (
        "minecraft:iron_ingot_from_block",
        "minecraft:iron_ingot_from_iron_block",
    ),
    ("minecraft:jungle_wooden_slab", "minecraft:jungle_slab"),
    (
        "minecraft:light_blue_stained_hardened_clay",
        "minecraft:light_blue_terracotta",
    ),
    (
        "minecraft:light_gray_stained_hardened_clay",
        "minecraft:light_gray_terracotta",
    ),
    (
        "minecraft:lime_stained_hardened_clay",
        "minecraft:lime_terracotta",
    ),
    ("minecraft:lit_pumpkin", "minecraft:jack_o_lantern"),
    (
        "minecraft:magenta_stained_hardened_clay",
        "minecraft:magenta_terracotta",
    ),
    ("minecraft:magma", "minecraft:magma_block"),
    ("minecraft:melon_block", "minecraft:melon"),
    ("minecraft:mossy_stonebrick", "minecraft:mossy_stone_bricks"),
    ("minecraft:noteblock", "minecraft:note_block"),
    ("minecraft:oak_wooden_slab", "minecraft:oak_slab"),
    (
        "minecraft:orange_stained_hardened_clay",
        "minecraft:orange_terracotta",
    ),
    ("minecraft:pillar_quartz_block", "minecraft:quartz_pillar"),
    (
        "minecraft:pink_stained_hardened_clay",
        "minecraft:pink_terracotta",
    ),
    ("minecraft:purple_shulker_box", "minecraft:shulker_box"),
    (
        "minecraft:purple_stained_hardened_clay",
        "minecraft:purple_terracotta",
    ),
    ("minecraft:red_nether_brick", "minecraft:red_nether_bricks"),
    (
        "minecraft:red_stained_hardened_clay",
        "minecraft:red_terracotta",
    ),
    ("minecraft:slime", "minecraft:slime_block"),
    (
        "minecraft:smooth_red_sandstone",
        "minecraft:cut_red_sandstone",
    ),
    ("minecraft:smooth_sandstone", "minecraft:cut_sandstone"),
    ("minecraft:snow_layer", "minecraft:snow"),
    ("minecraft:snow", "minecraft:snow_block"),
    (
        "minecraft:speckled_melon",
        "minecraft:glistering_melon_slice",
    ),
    ("minecraft:spruce_wooden_slab", "minecraft:spruce_slab"),
    ("minecraft:stonebrick", "minecraft:stone_bricks"),
    ("minecraft:stone_stairs", "minecraft:cobblestone_stairs"),
    (
        "minecraft:string_to_wool",
        "minecraft:white_wool_from_string",
    ),
    ("minecraft:trapdoor", "minecraft:oak_trapdoor"),
    (
        "minecraft:white_stained_hardened_clay",
        "minecraft:white_terracotta",
    ),
    ("minecraft:wooden_button", "minecraft:oak_button"),
    ("minecraft:wooden_door", "minecraft:oak_door"),
    (
        "minecraft:wooden_pressure_plate",
        "minecraft:oak_pressure_plate",
    ),
    (
        "minecraft:yellow_stained_hardened_clay",
        "minecraft:yellow_terracotta",
    ),
];

/// `RecipesRenameningFix.RECIPES` (1510).
pub(super) const RECIPES_1510: &[(&str, &str)] = &[
    ("minecraft:acacia_bark", "minecraft:acacia_wood"),
    ("minecraft:birch_bark", "minecraft:birch_wood"),
    ("minecraft:dark_oak_bark", "minecraft:dark_oak_wood"),
    ("minecraft:jungle_bark", "minecraft:jungle_wood"),
    ("minecraft:oak_bark", "minecraft:oak_wood"),
    ("minecraft:spruce_bark", "minecraft:spruce_wood"),
];

/// `EntityTheRenameningFix.RENAMED_IDS` (1510).
const RENAMES_1510: &[(&str, &str)] = &[
    (
        "minecraft:commandblock_minecart",
        "minecraft:command_block_minecart",
    ),
    ("minecraft:ender_crystal", "minecraft:end_crystal"),
    ("minecraft:snowman", "minecraft:snow_golem"),
    ("minecraft:evocation_illager", "minecraft:evoker"),
    ("minecraft:evocation_fangs", "minecraft:evoker_fangs"),
    ("minecraft:illusion_illager", "minecraft:illusioner"),
    ("minecraft:vindication_illager", "minecraft:vindicator"),
    ("minecraft:villager_golem", "minecraft:iron_golem"),
    ("minecraft:xp_orb", "minecraft:experience_orb"),
    ("minecraft:xp_bottle", "minecraft:experience_bottle"),
    ("minecraft:eye_of_ender_signal", "minecraft:eye_of_ender"),
    ("minecraft:fireworks_rocket", "minecraft:firework_rocket"),
];

/// The minecarts whose display block `EntityBlockStateFix` converts (their ids of 1.12).
const MINECARTS: &[&str] = &[
    "minecraft:commandblock_minecart",
    "minecraft:minecart",
    "minecraft:chest_minecart",
    "minecraft:furnace_minecart",
    "minecraft:tnt_minecart",
    "minecraft:hopper_minecart",
    "minecraft:spawner_minecart",
];

/// `EntityBlockStateFix` (`1451_3`): numeric and named blocks of 1.12 get block states. The
/// typed old block field stays as Vanilla writes it back (also the `inTile` of thrown
/// projectiles); the data fields go.
pub(super) fn block_states(c: &mut Compound, id: &str) {
    for field in ["Block", "carried", "inTile", "DisplayTile"] {
        rewrite_block_name(c, field);
    }
    match id {
        "minecraft:falling_block" => falling_block(c),
        "minecraft:enderman" => to_block_state(c, "carried", "carriedData", "carriedBlockState"),
        "minecraft:arrow" | "minecraft:spectral_arrow" => {
            to_block_state(c, "inTile", "inData", "inBlockState");
        }
        _ if MINECARTS.contains(&id) => {
            to_block_state(c, "DisplayTile", "DisplayData", "DisplayState");
        }
        _ => {}
    }
}

/// A `BLOCK_NAME` of 1.12 (a number, or a name looked up in `EntityBlockStateFix.MAP`, unknown
/// names are air) as a block id; `None` for values of neither form.
fn block_number(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::String(name) => Some(tables::legacy_block_id(&namespaced(name)).map_or(0, i32::from)),
        _ => number(tag).map(|_| int_or(Some(tag), 0)),
    }
}

/// A typed `BLOCK_NAME` of 1.12 (an int or a namespaced string) as Vanilla writes it back: a
/// number as an int, a name namespaced.
fn rewrite_block_name(c: &mut Compound, field: &str) {
    let new = match c.get(field) {
        Some(Tag::String(name)) => Tag::String(namespaced(name)),
        Some(tag) if number(tag).is_some() => Tag::Int(int_or(Some(tag), 0)),
        _ => return,
    };
    c.insert(field, new);
}

/// `BlockStateData.getTag`: the state of `block << 4 | data`, air for unknown ids.
pub(in crate::pre120) fn legacy_state(id: i32) -> Compound {
    let state = u16::try_from(id)
        .ok()
        .filter(|&id| id < 4096)
        .and_then(tables::legacy_block_state)
        .or_else(|| tables::legacy_block_state(0));
    let mut c = Compound::new();
    match state {
        Some((name, properties)) => {
            c.insert("Name", name);
            if !properties.is_empty() {
                let mut map = Compound::new();
                for (key, value) in properties {
                    map.insert(*key, *value);
                }
                c.insert("Properties", map);
            }
        }
        None => c.insert("Name", "minecraft:air"),
    }
    c
}

/// `EntityBlockStateFix.updateFallingBlock`: always a `BlockState`, from `Block` or the older
/// `TileID` and `Tile`; `Block` stays.
fn falling_block(c: &mut Compound) {
    let block = match c.get("Block").and_then(block_number) {
        Some(block) => block,
        None => match c.get("TileID").filter(|t| number(t).is_some()) {
            Some(tile) => int_or(Some(tile), 0),
            None => i32::from(int_or(c.get("Tile"), 0) as i8 as u8),
        },
    };
    let data = int_or(c.get("Data"), 0) & 15;
    for key in ["Data", "TileID", "Tile"] {
        c.remove(key);
    }
    c.insert("BlockState", legacy_state(block.wrapping_shl(4) | data));
}

/// `EntityBlockStateFix.updateBlockToBlockState`; the old block field stays.
fn to_block_state(c: &mut Compound, block: &str, data: &str, state: &str) {
    let data_value = int_or(c.get(data), 0) & 15;
    if let Some(id) = c.get(block).and_then(block_number) {
        c.insert(state, legacy_state(id.wrapping_shl(4) | data_value));
    }
    c.remove(data);
}

/// The fixes of `1451_5`: `EntityWolfColorFix`, and `RemoveBlockEntityTagFix` of falling blocks
/// (note blocks and flower pots keep no block entity).
pub(super) fn step_1451_5(c: &mut Compound, id: &str) {
    match id {
        "minecraft:wolf" => {
            if let Some(color) = c.get_mut("CollarColor") {
                *color = Tag::Byte(15i32.wrapping_sub(int_or(Some(color), 0)) as i8);
            }
        }
        "minecraft:falling_block" => {
            let dropped = match c.get("TileEntityData") {
                Some(Tag::Compound(data)) => get_str(data, "id").is_some_and(|id| {
                    matches!(
                        namespaced(id).as_str(),
                        "minecraft:noteblock" | "minecraft:flower_pot"
                    )
                }),
                _ => false,
            };
            if dropped {
                c.remove("TileEntityData");
            }
        }
        _ => {}
    }
}

/// `EntityItemFrameDirectionFix` (1456): 2D directions to 3D, set even without one.
pub(super) fn item_frame_facing(c: &mut Compound) {
    let facing: i8 = match int_or(c.get("Facing"), 0) as i8 {
        0 => 3,
        1 => 4,
        3 => 5,
        _ => 2,
    };
    c.insert("Facing", facing);
}

/// `EntityCustomNameToComponentFix` (1458): names as text components (command block minecarts
/// keep theirs until 1488), empty names dropped.
pub(super) fn custom_name(c: &mut Compound, id: &str) {
    let Some(Tag::String(name)) = c.get("CustomName") else {
        return;
    };
    if name.is_empty() {
        c.remove("CustomName");
    } else if id != "minecraft:commandblock_minecart" {
        let json = text::plain_json(name);
        c.insert("CustomName", json);
    }
}

/// `EntityPaintingMotiveFix` (1460).
pub(super) fn painting_motive(c: &mut Compound) {
    if let Some(Tag::String(motive)) = c.get_mut("Motive") {
        let lower = motive.to_lowercase();
        let name = match lower.as_str() {
            "donkeykong" => "donkey_kong",
            "burningskull" => "burning_skull",
            "skullandroses" => "skull_and_roses",
            other => other,
        };
        *motive = namespaced(name);
    }
}

/// The entity renames: `EntityPufferfishRenameFix` (1483), `EntityCodSalmonFix` (1486),
/// `EntityTheRenameningFix` (1510), `EntityRavagerRenameFix` (1928) and
/// `EntityZombifiedPiglinRenameFix` (2509).
pub(super) fn rename(c: &mut Compound, key: i32, id: &str) {
    let new = match key {
        1483_0 => (id == "minecraft:puffer_fish").then_some("minecraft:pufferfish"),
        1486_0 => match id {
            "minecraft:salmon_mob" => Some("minecraft:salmon"),
            "minecraft:cod_mob" => Some("minecraft:cod"),
            _ => None,
        },
        1510_0 => {
            let id = id
                .strip_prefix("minecraft:bred_")
                .map_or_else(|| id.to_owned(), |rest| qualify(rest).into_owned());
            let new = RENAMES_1510
                .iter()
                .find(|(old, _)| id == *old)
                .map_or(id, |(_, new)| (*new).to_owned());
            c.insert("id", new);
            return;
        }
        1928_0 => (id == "minecraft:illager_beast").then_some("minecraft:ravager"),
        _ => (id == "minecraft:zombie_pigman").then_some("minecraft:zombified_piglin"),
    };
    if let Some(new) = new {
        c.insert("id", new);
    }
}

/// `EntityCatSplitFix` (1904): ocelots of a cat type become cats.
pub(super) fn cat_split(c: &mut Compound) {
    let kind = int_or(c.get("CatType"), 0);
    if kind == 0 {
        let owner = get_str(c, "Owner").unwrap_or("");
        let owner_uuid = get_str(c, "OwnerUUID").unwrap_or("");
        if !owner.is_empty() || !owner_uuid.is_empty() {
            c.insert("Trusting", true);
        }
    } else if kind > 0 && kind < 4 {
        c.insert("CatType", kind);
        let owner_uuid = get_str(c, "OwnerUUID").unwrap_or("").to_owned();
        c.insert("OwnerUUID", owner_uuid);
        c.insert("id", "minecraft:cat");
    }
}

/// `EntityShulkerRotationFix` (2535): the yaw turned by 180 degrees, the list as doubles.
pub(super) fn shulker_rotation(c: &mut Compound) {
    let Some(Tag::List(rotation)) = c.get("Rotation") else {
        return;
    };
    if rotation.0.is_empty() {
        return;
    }
    let values: Vec<Tag> = rotation
        .0
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let value = number(v).unwrap_or(180.0);
            Tag::Double(if i == 0 { value - 180.0 } else { value })
        })
        .collect();
    c.insert("Rotation", List(values));
}
