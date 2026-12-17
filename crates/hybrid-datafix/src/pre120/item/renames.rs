//! The `ItemRenameFix` tables of the steps before 2679 (the later ones are in `legacy`).

use super::ensure_namespaced;

/// The renamed id of `id` (`createRenamer`: looked up namespaced).
pub(super) fn renamed(id: &str, renames: &[(&str, &'static str)]) -> Option<&'static str> {
    let id = ensure_namespaced(id);
    renames
        .iter()
        .find(|(old, _)| id == *old)
        .map(|(_, new)| *new)
}

/// The `ItemRenameFix` table of a version step before 2679.
pub(super) fn renames(key: i32) -> &'static [(&'static str, &'static str)] {
    match key {
        1474_0 => &[("minecraft:purple_shulker_box", "minecraft:shulker_box")],
        // `RenamedCoralFix.RENAMED_IDS`.
        1480_0 => CORALS,
        // `EntityPufferfishRenameFix.RENAMED_IDS`.
        1483_0 => &[(
            "minecraft:puffer_fish_spawn_egg",
            "minecraft:pufferfish_spawn_egg",
        )],
        1484_0 => &[
            ("minecraft:sea_grass", "minecraft:seagrass"),
            ("minecraft:tall_sea_grass", "minecraft:tall_seagrass"),
        ],
        // `EntityCodSalmonFix.RENAMED_EGG_IDS`.
        1486_0 => &[
            (
                "minecraft:salmon_mob_spawn_egg",
                "minecraft:salmon_spawn_egg",
            ),
            ("minecraft:cod_mob_spawn_egg", "minecraft:cod_spawn_egg"),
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
        1488_0 => &[("minecraft:kelp_top", "minecraft:kelp")],
        1490_0 => &[
            ("minecraft:melon_block", "minecraft:melon"),
            ("minecraft:melon", "minecraft:melon_slice"),
            (
                "minecraft:speckled_melon",
                "minecraft:glistering_melon_slice",
            ),
        ],
        // `EntityTheRenameningFix.RENAMED_ITEMS`.
        1510_0 => RENAMENING,
        // `DyeItemRenameFix.RENAMED_IDS`.
        1800_0 => &[
            ("minecraft:cactus_green", "minecraft:green_dye"),
            ("minecraft:rose_red", "minecraft:red_dye"),
            ("minecraft:dandelion_yellow", "minecraft:yellow_dye"),
        ],
        1802_0 => &[
            ("minecraft:stone_slab", "minecraft:smooth_stone_slab"),
            ("minecraft:sign", "minecraft:oak_sign"),
        ],
        // `EntityRavagerRenameFix.RENAMED_IDS`.
        1928_0 => &[(
            "minecraft:illager_beast_spawn_egg",
            "minecraft:ravager_spawn_egg",
        )],
        2209_0 => &[("minecraft:bee_hive", "minecraft:beehive")],
        2508_0 => &[
            ("minecraft:warped_fungi", "minecraft:warped_fungus"),
            ("minecraft:crimson_fungi", "minecraft:crimson_fungus"),
        ],
        // `EntityZombifiedPiglinRenameFix.RENAMED_IDS`.
        2509_0 => &[(
            "minecraft:zombie_pigman_spawn_egg",
            "minecraft:zombified_piglin_spawn_egg",
        )],
        2528_0 => &[
            ("minecraft:soul_fire_torch", "minecraft:soul_torch"),
            ("minecraft:soul_fire_lantern", "minecraft:soul_lantern"),
        ],
        _ => &[],
    }
}

const CORALS: &[(&str, &str)] = &[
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
    ("minecraft:clownfish", "minecraft:tropical_fish"),
    (
        "minecraft:chorus_fruit_popped",
        "minecraft:popped_chorus_fruit",
    ),
    (
        "minecraft:evocation_illager_spawn_egg",
        "minecraft:evoker_spawn_egg",
    ),
    (
        "minecraft:vindication_illager_spawn_egg",
        "minecraft:vindicator_spawn_egg",
    ),
];
