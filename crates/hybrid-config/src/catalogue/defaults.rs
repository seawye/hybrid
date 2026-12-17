//! Defaults of catalogue rules that are too long to write inline.

/// Default of `anticheat.anti-xray.hidden-blocks`: ores, raw ore blocks and blocks that mark
/// dungeons, mineshafts and strongholds, in all three dimensions.
pub(super) fn anti_xray_hidden_blocks() -> Vec<String> {
    [
        "coal_ore",
        "deepslate_coal_ore",
        "copper_ore",
        "deepslate_copper_ore",
        "raw_copper_block",
        "iron_ore",
        "deepslate_iron_ore",
        "raw_iron_block",
        "gold_ore",
        "deepslate_gold_ore",
        "redstone_ore",
        "deepslate_redstone_ore",
        "lapis_ore",
        "deepslate_lapis_ore",
        "diamond_ore",
        "deepslate_diamond_ore",
        "emerald_ore",
        "deepslate_emerald_ore",
        "nether_gold_ore",
        "nether_quartz_ore",
        "ancient_debris",
        "mossy_cobblestone",
        "obsidian",
        "clay",
        "chest",
        "ender_chest",
    ]
    .map(|id| hybrid_data::ident::qualify(id).into_owned())
    .to_vec()
}

/// Default of `anticheat.anti-xray.replacement-blocks`: the common blocks around hidden ones.
pub(super) fn anti_xray_replacement_blocks() -> Vec<String> {
    [
        "stone",
        "deepslate",
        "oak_planks",
        "netherrack",
        "end_stone",
    ]
    .map(|id| hybrid_data::ident::qualify(id).into_owned())
    .to_vec()
}
