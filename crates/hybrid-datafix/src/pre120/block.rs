//! Block states and block names of 1.12 to 1.19: the state flattening of named states (1450),
//! the name flattening (`1451_4`), every `LegacyBlockRenameFix` up to 1.20, walls (2503), the
//! jigsaw orientation (2518), redstone wire connections (2531) and the cauldrons (2679).
//!
//! `BLOCK_STATE` is an untyped compound in every schema: nothing reads it but these fixes.
//! `BLOCK_NAME` is a namespaced string (before `1451_4` also a number, which only the fixes of
//! `1451_3` meet, see [`super::tables::upgrade_block_id`]); the read of a record of an older
//! version namespaces it before any fix runs.

use std::borrow::Cow;

use hybrid_nbt::{Compound, Tag};

use super::{steps, tables};
use crate::{Ctx, get_str};

pub(super) use crate::ensure_namespaced;

/// The `LegacyBlockRenameFix` table of a step before 2567 (the later ones are shared with
/// `legacy`).
fn renames(key: i32) -> &'static [(&'static str, &'static str)] {
    match key {
        1474_0 => &[("minecraft:purple_shulker_box", "minecraft:shulker_box")],
        1475_0 => &[
            ("minecraft:flowing_water", "minecraft:water"),
            ("minecraft:flowing_lava", "minecraft:lava"),
        ],
        1480_0 => CORAL,
        1484_0 => &[
            ("minecraft:sea_grass", "minecraft:seagrass"),
            ("minecraft:tall_sea_grass", "minecraft:tall_seagrass"),
        ],
        1487_0 => &[
            (
                "minecraft:prismarine_bricks_slab",
                "minecraft:prismarine_brick_slab",
            ),
            (
                "minecraft:prismarine_bricks_stairs",
                "minecraft:prismarine_brick_stairs",
            ),
        ],
        1488_0 => &[
            ("minecraft:kelp_top", "minecraft:kelp"),
            ("minecraft:kelp", "minecraft:kelp_plant"),
        ],
        1490_0 => &[("minecraft:melon_block", "minecraft:melon")],
        1510_0 => RENAMENING,
        1515_0 => CORAL_FANS,
        1802_0 => &[
            ("minecraft:stone_slab", "minecraft:smooth_stone_slab"),
            ("minecraft:sign", "minecraft:oak_sign"),
            ("minecraft:wall_sign", "minecraft:oak_wall_sign"),
        ],
        2209_0 => &[("minecraft:bee_hive", "minecraft:beehive")],
        2508_0 => &[
            ("minecraft:warped_fungi", "minecraft:warped_fungus"),
            ("minecraft:crimson_fungi", "minecraft:crimson_fungus"),
        ],
        2528_0 => &[
            ("minecraft:soul_fire_torch", "minecraft:soul_torch"),
            (
                "minecraft:soul_fire_wall_torch",
                "minecraft:soul_wall_torch",
            ),
            ("minecraft:soul_fire_lantern", "minecraft:soul_lantern"),
        ],
        _ => &[],
    }
}

/// `RenamedCoralFix.RENAMED_IDS` (1480).
const CORAL: &[(&str, &str)] = &[
    ("minecraft:blue_coral", "minecraft:tube_coral_block"),
    ("minecraft:pink_coral", "minecraft:brain_coral_block"),
    ("minecraft:purple_coral", "minecraft:bubble_coral_block"),
    ("minecraft:red_coral", "minecraft:fire_coral_block"),
    ("minecraft:yellow_coral", "minecraft:horn_coral_block"),
    ("minecraft:blue_coral_plant", "minecraft:tube_coral"),
    ("minecraft:pink_coral_plant", "minecraft:brain_coral"),
    ("minecraft:purple_coral_plant", "minecraft:bubble_coral"),
    ("minecraft:red_coral_plant", "minecraft:fire_coral"),
    ("minecraft:yellow_coral_plant", "minecraft:horn_coral"),
    ("minecraft:blue_coral_fan", "minecraft:tube_coral_fan"),
    ("minecraft:pink_coral_fan", "minecraft:brain_coral_fan"),
    ("minecraft:purple_coral_fan", "minecraft:bubble_coral_fan"),
    ("minecraft:red_coral_fan", "minecraft:fire_coral_fan"),
    ("minecraft:yellow_coral_fan", "minecraft:horn_coral_fan"),
    ("minecraft:blue_dead_coral", "minecraft:dead_tube_coral"),
    ("minecraft:pink_dead_coral", "minecraft:dead_brain_coral"),
    ("minecraft:purple_dead_coral", "minecraft:dead_bubble_coral"),
    ("minecraft:red_dead_coral", "minecraft:dead_fire_coral"),
    ("minecraft:yellow_dead_coral", "minecraft:dead_horn_coral"),
];

/// `EntityTheRenameningFix.RENAMED_BLOCKS` (1510).
const RENAMENING: &[(&str, &str)] = &[
    ("minecraft:portal", "minecraft:nether_portal"),
    ("minecraft:oak_bark", "minecraft:oak_wood"),
    ("minecraft:spruce_bark", "minecraft:spruce_wood"),
    ("minecraft:birch_bark", "minecraft:birch_wood"),
    ("minecraft:jungle_bark", "minecraft:jungle_wood"),
    ("minecraft:acacia_bark", "minecraft:acacia_wood"),
    ("minecraft:dark_oak_bark", "minecraft:dark_oak_wood"),
    ("minecraft:stripped_oak_bark", "minecraft:stripped_oak_wood"),
    (
        "minecraft:stripped_spruce_bark",
        "minecraft:stripped_spruce_wood",
    ),
    (
        "minecraft:stripped_birch_bark",
        "minecraft:stripped_birch_wood",
    ),
    (
        "minecraft:stripped_jungle_bark",
        "minecraft:stripped_jungle_wood",
    ),
    (
        "minecraft:stripped_acacia_bark",
        "minecraft:stripped_acacia_wood",
    ),
    (
        "minecraft:stripped_dark_oak_bark",
        "minecraft:stripped_dark_oak_wood",
    ),
    ("minecraft:mob_spawner", "minecraft:spawner"),
];

/// `RenamedCoralFansFix.RENAMED_IDS` (1515).
const CORAL_FANS: &[(&str, &str)] = &[
    ("minecraft:tube_coral_fan", "minecraft:tube_coral_wall_fan"),
    (
        "minecraft:brain_coral_fan",
        "minecraft:brain_coral_wall_fan",
    ),
    (
        "minecraft:bubble_coral_fan",
        "minecraft:bubble_coral_wall_fan",
    ),
    ("minecraft:fire_coral_fan", "minecraft:fire_coral_wall_fan"),
    ("minecraft:horn_coral_fan", "minecraft:horn_coral_wall_fan"),
];

/// `LegacyBlockRenameFix` of the step `key` (`DataFixers.createRenamer`: the namespaced name
/// is looked up, the name is kept otherwise): the new name, `None` when it stays. The tables
/// from 2567 on are `legacy`'s.
fn renamed(key: i32, name: &str) -> Option<&'static str> {
    let table = match renames(key) {
        [] => crate::legacy::block_renames(key),
        table => table,
    };
    let name = ensure_namespaced(name);
    table
        .iter()
        .find(|(old, _)| name == *old)
        .map(|(_, new)| *new)
}

/// A block state (`BLOCK_STATE`, `{Name, Properties}`).
pub(super) fn block_state(c: &mut Compound, cx: Ctx) {
    for key in steps(cx) {
        match key {
            1450_0 => upgrade_state_tag(c),
            2503_0 => wall_properties(c),
            2518_0 => jigsaw_orientation(c),
            2531_0 => redstone_connections(c),
            // `CauldronRenameFix`.
            2679_0 => crate::legacy::block_state(c, key),
            _ => {
                if let Some(Tag::String(name)) = c.get_mut("Name")
                    && let Some(new) = renamed(key, name)
                {
                    new.clone_into(name);
                }
            }
        }
    }
}

/// A block name (`BLOCK_NAME`, e.g. of a block tick or a `FallingBlock` name).
pub(super) fn block_name(name: &mut String, cx: Ctx) {
    let mut steps = steps(cx).peekable();
    if steps.peek().is_none() {
        return;
    }
    if let Cow::Owned(namespaced) = ensure_namespaced(name) {
        *name = namespaced;
    }
    for key in steps {
        let new = if key == 1451_4 {
            // `BlockNameFlatteningFix`.
            tables::upgrade_block_name(name)
        } else {
            renamed(key, name)
        };
        if let Some(new) = new {
            new.clone_into(name);
        }
    }
}

/// A flat block state (`FLAT_BLOCK_STATE`, a jigsaw's `final_state` like
/// `minecraft:chest[facing=east]{…}`) at step `key`: `LegacyBlockRenameFix` renames the name
/// before the first `[` or `{` (not at the start). The type is in the schemas from 1909 on.
pub(super) fn flat_block_state(state: &mut String, key: i32) {
    if key <= 1909_0 {
        return;
    }
    let end = [state.find('['), state.find('{')]
        .into_iter()
        .flatten()
        .filter(|&i| i > 0)
        .min()
        .unwrap_or(state.len());
    if let Some(new) = state.get(..end).and_then(|name| renamed(key, name)) {
        state.replace_range(..end, new);
    }
}

/// `BlockStateStructureTemplateFix` (`BlockStateData.upgradeBlockStateTag`): a named state of
/// 1.12 becomes the state of 1.13 Vanilla's table registers it for. Vanilla looks the whole tag
/// up, so only a tag of exactly a string `Name` and string `Properties` matches.
fn upgrade_state_tag(c: &mut Compound) {
    let mut names: Vec<&str> = c.iter().map(|(n, _)| n).collect();
    names.sort_unstable();
    names.dedup();
    if !matches!(names.as_slice(), ["Name"] | ["Name", "Properties"]) {
        return;
    }
    let Some(name) = get_str(c, "Name") else {
        return;
    };
    let mut properties = Vec::new();
    match c.get("Properties") {
        None => {}
        Some(Tag::Compound(p)) if !p.is_empty() => {
            let mut keys: Vec<&str> = p.iter().map(|(k, _)| k).collect();
            keys.sort_unstable();
            keys.dedup();
            for key in keys {
                let Some(value) = get_str(p, key) else {
                    return;
                };
                properties.push((key, value));
            }
        }
        Some(_) => return,
    }
    let Some((new_name, new_properties)) = tables::upgrade_block_state(name, &properties) else {
        return;
    };
    let mut state = Compound::new();
    state.insert("Name", new_name);
    if !new_properties.is_empty() {
        let mut p = Compound::new();
        for (key, value) in new_properties {
            p.insert(*key, *value);
        }
        state.insert("Properties", p);
    }
    *c = state;
}

/// `WallPropertyFix`: the sides of the walls of 1.16 are `low` or `none` instead of booleans.
fn wall_properties(c: &mut Compound) {
    const WALLS: &[&str] = &[
        "minecraft:andesite_wall",
        "minecraft:brick_wall",
        "minecraft:cobblestone_wall",
        "minecraft:diorite_wall",
        "minecraft:end_stone_brick_wall",
        "minecraft:granite_wall",
        "minecraft:mossy_cobblestone_wall",
        "minecraft:mossy_stone_brick_wall",
        "minecraft:nether_brick_wall",
        "minecraft:prismarine_wall",
        "minecraft:red_nether_brick_wall",
        "minecraft:red_sandstone_wall",
        "minecraft:sandstone_wall",
        "minecraft:stone_brick_wall",
    ];
    if !get_str(c, "Name").is_some_and(|name| WALLS.contains(&name)) {
        return;
    }
    let Some(Tag::Compound(properties)) = c.get_mut("Properties") else {
        return;
    };
    for side in ["east", "west", "north", "south"] {
        if let Some(Tag::String(value)) = properties.get_mut(side) {
            if value == "true" { "low" } else { "none" }.clone_into(value);
        }
    }
}

/// `LegacyJigsawRotationFix`: a jigsaw's `facing` becomes its `orientation`.
fn jigsaw_orientation(c: &mut Compound) {
    if !get_str(c, "Name").is_some_and(|name| ensure_namespaced(name) == "minecraft:jigsaw") {
        return;
    }
    let Some(Tag::Compound(properties)) = c.get_mut("Properties") else {
        return;
    };
    let facing = get_str(properties, "facing").unwrap_or("north").to_owned();
    let orientation = match facing.as_str() {
        "down" => "down_south",
        "up" => "up_north",
        "north" => "north_up",
        "south" => "south_up",
        "west" => "west_up",
        "east" => "east_up",
        other => other,
    }
    .to_owned();
    properties.remove("facing");
    properties.insert("orientation", orientation);
}

/// `RedstoneWireConnectionsFix`: an unconnected side of a wire without connections across it
/// becomes `side` (the dot of 1.16 is a wire without any).
fn redstone_connections(c: &mut Compound) {
    if get_str(c, "Name") != Some("minecraft:redstone_wire") {
        return;
    }
    let Some(Tag::Compound(properties)) = c.get_mut("Properties") else {
        return;
    };
    let side = |key: &str| get_str(properties, key).unwrap_or("none").to_owned();
    let [east, west, north, south] = ["east", "west", "north", "south"].map(side);
    let connected = |side: &str| side != "none";
    let east_west = connected(&east) || connected(&west);
    let north_south = connected(&north) || connected(&south);
    for (key, value, across) in [
        ("east", east, north_south),
        ("west", west, north_south),
        ("north", north, east_west),
        ("south", south, east_west),
    ] {
        let new = if !connected(&value) && !across {
            "side".to_owned()
        } else {
            value
        };
        if let Some(slot) = properties.get_mut(key) {
            *slot = Tag::String(new);
        }
    }
}
