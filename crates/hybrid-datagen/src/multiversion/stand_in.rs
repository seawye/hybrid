//! Stand-ins for the blocks, items and entity types an older version lacks: what its clients
//! are shown instead, chosen for the same shape and a close colour.

/// Stand-ins for entity types an older version lacks and that match none of its types by class
/// and name: the first one the older version has is shown instead, else the entity would stay
/// invisible to the client (its entity data is mapped by field name, unknown fields dropped).
pub(super) const ENTITY_STAND_INS: &[(&str, &[&str])] = &[
    ("minecraft:bamboo_raft", &["minecraft:boat"]),
    ("minecraft:bamboo_chest_raft", &["minecraft:chest_boat"]),
    ("minecraft:creaking", &["minecraft:enderman"]),
    ("minecraft:creaking_transient", &["minecraft:enderman"]),
    ("minecraft:camel_husk", &["minecraft:camel"]),
    ("minecraft:parched", &["minecraft:skeleton"]),
    ("minecraft:nautilus", &["minecraft:turtle"]),
    (
        "minecraft:zombie_nautilus",
        &["minecraft:nautilus", "minecraft:turtle"],
    ),
    ("minecraft:happy_ghast", &["minecraft:ghast"]),
    ("minecraft:copper_golem", &["minecraft:iron_golem"]),
    ("minecraft:mannequin", &["minecraft:armor_stand"]),
    ("minecraft:sulfur_cube", &["minecraft:slime"]),
    (
        "minecraft:frostbite",
        &["minecraft:stray", "minecraft:skeleton"],
    ),
    ("minecraft:ice_ball", &["minecraft:snowball"]),
    ("minecraft:cushion", &["minecraft:interaction"]),
    ("minecraft:bogged", &["minecraft:skeleton"]),
    ("minecraft:armadillo", &["minecraft:pig"]),
    ("minecraft:breeze", &["minecraft:blaze"]),
    (
        "minecraft:breeze_wind_charge",
        &["minecraft:wind_charge", "minecraft:small_fireball"],
    ),
    ("minecraft:wind_charge", &["minecraft:small_fireball"]),
];

/// Stand-ins for blocks and items an older version lacks and that name similarity would map to
/// an unrelated entry or to none: candidates in order, the first the older version has wins.
/// Spears show as the sword of their material, music discs as a music disc, harnesses as a
/// saddle, spawn eggs as the egg of the entity's stand-in, the sulfur and cinnabar stone families
/// as sandstone and red sandstone, plants as plants of the same shape, poplar as oak, wool and
/// concrete slabs and stairs as those of a material of the closest colour, tuff as andesite and
/// stone bricks, copper blocks as copper of the same oxidation, everything else as
/// a block of the same shape and a close colour (spikes as pointed dripstone).
pub(super) fn stand_ins(name: &str) -> Vec<String> {
    const EXACT: &[(&str, &[&str])] = &[
        ("red_shrub", &["dead_bush"]),
        ("open_eyeblossom", &["oxeye_daisy"]),
        ("closed_eyeblossom", &["oxeye_daisy"]),
        ("wildflowers", &["pink_petals"]),
        ("leaf_litter", &["pink_petals"]),
        ("pale_hanging_moss", &["hanging_roots"]),
        ("creaking_heart", &["pale_oak_log", "oak_log"]),
        ("resin_clump", &["glow_lichen"]),
        ("resin_block", &["orange_terracotta"]),
        ("dried_ghast", &["soul_sand"]),
        ("cactus_flower", &["pink_tulip"]),
        ("test_block", &["structure_block"]),
        ("test_instance_block", &["structure_block"]),
        ("short_dry_grass", &["short_grass", "grass"]),
        ("tall_dry_grass", &["short_grass", "grass"]),
        ("straw_bed", &["yellow_bed"]),
        ("copper_nugget", &["iron_nugget"]),
        ("netherite_horse_armor", &["diamond_horse_armor"]),
        ("sulfur_spike", &["pointed_dripstone"]),
        ("sulfur_cube_bucket", &["axolotl_bucket"]),
        ("crafter", &["dropper"]),
        ("icicle", &["pointed_dripstone"]),
        ("ice_crystal", &["amethyst_cluster"]),
        ("ice_ball", &["snowball"]),
        ("brittle_ice", &["frosted_ice", "ice"]),
        ("chiseled_packed_ice", &["packed_ice"]),
        ("packed_ice_bricks", &["packed_ice"]),
        ("snow_bricks", &["snow_block"]),
        ("calcite_pillar", &["quartz_pillar"]),
        ("polished_calcite", &["calcite"]),
        ("polished_calcite_bricks", &["quartz_bricks", "calcite"]),
        ("chiseled_soulshale", &["dark_prismarine"]),
        ("red_poplar_leaves", &["cherry_leaves"]),
        ("orange_poplar_leaves", &["cherry_leaves"]),
        ("yellow_poplar_leaves", &["cherry_leaves"]),
        ("shelf_mushroom", &["cocoa", "brown_mushroom"]),
        ("heavy_core", &["polished_deepslate_slab"]),
        ("vault", &["trial_spawner", "spawner"]),
        ("trial_key", &["tripwire_hook"]),
        ("mace", &["iron_axe"]),
    ];
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    let mc = |p: &str| format!("minecraft:{p}");
    if let Some((_, c)) = EXACT.iter().find(|(n, _)| *n == path) {
        return c.iter().map(|c| mc(c)).collect();
    }
    if let Some(material) = path.strip_suffix("_spear") {
        return vec![mc(&format!("{material}_sword"))];
    }
    if path.starts_with("music_disc_") {
        return vec![mc("music_disc_13")];
    }
    if path.ends_with("_harness") {
        return vec![mc("saddle")];
    }
    if let Some(plant) = path.strip_prefix("potted_") {
        return stand_ins(plant)
            .iter()
            .map(|s| mc(&format!("potted_{}", s.trim_start_matches("minecraft:"))))
            .collect();
    }
    if let Some(entity) = path.strip_suffix("_spawn_egg") {
        let entity = mc(entity);
        return ENTITY_STAND_INS
            .iter()
            .filter(|(n, _)| *n == entity)
            .flat_map(|(_, s)| s.iter())
            .map(|s| format!("{s}_spawn_egg"))
            .collect();
    }
    if let Some(material) = path.strip_suffix("_nautilus_armor") {
        let material = if material == "netherite" {
            "diamond"
        } else {
            material
        };
        return vec![
            mc(&format!("{material}_horse_armor")),
            mc("iron_horse_armor"),
        ];
    }
    if let Some(colour) = path.strip_suffix("_cushion") {
        return vec![mc(&format!("{colour}_carpet"))];
    }
    if let Some(c) = families(path) {
        return c;
    }
    if path.contains("poplar") {
        return vec![mc(&path.replace("poplar", "oak"))];
    }
    if path.ends_with("_shelf") {
        return vec![mc("oak_shelf"), mc("chiseled_bookshelf")];
    }
    copper_and_stones(path).unwrap_or_default()
}

/// The tuff, 26.4 ice and calcite families and the wool and concrete slabs and stairs.
fn families(path: &str) -> Option<Vec<String>> {
    let mc = |p: &str| format!("minecraft:{p}");
    // Tuff slabs, stairs and walls as andesite ones, tuff bricks as stone bricks.
    if path.contains("tuff") {
        if let Some(shape) = ["_slab", "_stairs", "_wall"]
            .into_iter()
            .find(|s| path.ends_with(s))
        {
            return Some(vec![mc(&format!("andesite{shape}"))]);
        }
        if path.ends_with("tuff_bricks") {
            return Some(vec![mc(&path.replace("tuff", "stone"))]);
        }
    }
    // The 26.4 ice and calcite families by shape: white and light blue where the older version
    // has such slabs and stairs.
    for (family, like, wall) in [
        ("snow_brick", "white_wool", "diorite"),
        ("packed_ice_brick", "light_blue_wool", "diorite"),
        ("polished_calcite_brick", "white_concrete", "diorite"),
        ("polished_calcite", "white_concrete", "diorite"),
        ("calcite", "white_concrete", "diorite"),
    ] {
        let Some(shape) = path.strip_prefix(family) else {
            continue;
        };
        return Some(match shape {
            "_slab" | "_stairs" => vec![
                mc(&format!("{like}{shape}")),
                mc(&format!("polished_diorite{shape}")),
            ],
            "_wall" => vec![mc(&format!("{wall}_wall"))],
            _ => continue,
        });
    }
    for material in ["_wool", "_concrete"] {
        let Some((colour, shape)) = path.split_once(material) else {
            continue;
        };
        if !matches!(shape, "_slab" | "_stairs") {
            continue;
        }
        let like = match colour {
            "white" => "smooth_quartz",
            "light_gray" => "polished_andesite",
            "gray" => "polished_deepslate",
            "black" => "blackstone",
            "brown" => "spruce",
            "red" => "polished_cinnabar",
            "orange" => "resin_brick",
            "yellow" => "bamboo",
            "lime" => "waxed_weathered_cut_copper",
            "green" => "dark_prismarine",
            "cyan" | "blue" => "warped",
            "light_blue" => "prismarine_brick",
            "purple" | "magenta" => "purpur",
            "pink" => "cherry",
            _ => continue,
        };
        return Some(vec![
            mc(&format!("{like}{shape}")),
            mc(&format!("stone{shape}")),
        ]);
    }
    None
}

/// Copper blocks as copper of the same oxidation, the sulfur and cinnabar stone
/// families as sandstone and red sandstone.
fn copper_and_stones(path: &str) -> Option<Vec<String>> {
    let mc = |p: &str| format!("minecraft:{p}");
    if path.ends_with("chiseled_copper") {
        // The cut copper of the same oxidation.
        return Some(vec![mc(&path.replace("chiseled", "cut")), mc("cut_copper")]);
    }
    if let Some(prefix) = path.strip_suffix("copper_golem_statue") {
        // The copper block of the same oxidation.
        let block = match prefix {
            "" => "copper_block".to_owned(),
            "waxed_" => "waxed_copper_block".to_owned(),
            p => format!("{p}copper"),
        };
        return Some(vec![mc(&block), mc("copper_block")]);
    }
    for kind in [
        "_copper_bulb",
        "_copper_grate",
        "copper_bulb",
        "copper_grate",
    ] {
        let Some(prefix) = path.strip_suffix(kind) else {
            continue;
        };
        // The copper block of the same oxidation.
        let block = match prefix {
            "" => "copper_block".to_owned(),
            "waxed" => "waxed_copper_block".to_owned(),
            p => format!("{p}_copper"),
        };
        return Some(vec![mc(&block), mc("copper_block")]);
    }
    for (stone, like) in [("sulfur", "sandstone"), ("cinnabar", "red_sandstone")] {
        let Some(at) = path.find(stone) else {
            continue;
        };
        let (prefix, rest) = (&path[..at], &path[at + stone.len()..]);
        let shape = ["_slab", "_stairs", "_wall"]
            .into_iter()
            .find(|s| rest.ends_with(s))
            .unwrap_or("");
        let bricks = rest.starts_with("_brick");
        if !(matches!(rest, "" | "_slab" | "_stairs" | "_wall" | "_bricks")
            || (bricks && !shape.is_empty()))
        {
            continue;
        }
        let style = match prefix {
            "polished_" => "smooth_",
            "chiseled_" => "chiseled_",
            _ if bricks => "cut_",
            _ => "",
        };
        return Some(vec![
            mc(&format!("{style}{like}{shape}")),
            mc(&format!("{like}{shape}")),
        ]);
    }
    None
}
