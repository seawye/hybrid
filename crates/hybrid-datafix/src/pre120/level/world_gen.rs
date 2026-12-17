//! The world generation settings of `level.dat` (`WORLD_GEN_SETTINGS`): the dimensions of the
//! old generator fields (2550), their fixes up to 1.20 and the biome and block names in them.

use hybrid_nbt::{Compound, List, Tag};

use super::super::{Fix, Refusal, block, steps};
use super::{as_stream, bool_or, ensure_namespaced, long_or, to_int};
use crate::{Ctx, compound_mut, get_str, int_or};

/// The flag the 1.17 snapshots and releases left about the raised world height.
const INCREASED_HEIGHT: &str = "has_increased_height_already";

/// The world generation settings (`WORLD_GEN_SETTINGS`) of a `level.dat` of `cx`, in place.
pub(super) fn world_gen_settings(settings: &mut Compound, cx: Ctx) -> Fix {
    if !cx.runs(2551_0) {
        readable(settings)?;
    }
    for key in steps(cx) {
        match key {
            2550_0 => *settings = world_gen_settings_fix(settings),
            2558_0 => missing_dimensions(settings),
            2693_0 | 2825_0 => add_flag(settings, false),
            2707_0 => add_flag(settings, true),
            2832_0 => height_and_biome(settings),
            2833_0 | 2852_0 => disallow_old_custom_worlds(settings)?,
            2967_0 => flatten_structure_settings(settings),
            _ => {}
        }
    }
    typed_names(settings, cx);
    Ok(())
}

/// Refuses settings Vanilla's typed reading fails on (from 2551 on): it then leaves them
/// unfixed or drops dimensions, and the world does not load.
fn readable(settings: &Compound) -> Fix {
    let refuse = |what: String| {
        Err(Refusal(format!(
            "level.dat: the world generation settings {what}, which Minecraft cannot upgrade"
        )))
    };
    let Some(Tag::Compound(dimensions)) = settings.get("dimensions") else {
        return refuse("have no dimensions".to_owned());
    };
    for (key, dimension) in dimensions.iter() {
        let generator = match dimension {
            Tag::Compound(dimension) => dimension.get("generator"),
            _ => None,
        };
        let kind = match generator {
            Some(Tag::Compound(generator)) => get_str(generator, "type"),
            _ => return refuse(format!("of dimension {key} have no generator")),
        };
        if !matches!(
            kind,
            Some("minecraft:debug" | "minecraft:flat" | "minecraft:noise")
        ) {
            return refuse(format!(
                "of dimension {key} name a generator type of a mod or data pack ({})",
                kind.unwrap_or("none")
            ));
        }
    }
    Ok(())
}

/// `WorldGenSettingsFix` (2550): the generator fields of `level.dat` become the dimensions of
/// the overworld, the nether and the end.
fn world_gen_settings_fix(old: &Compound) -> Compound {
    let seed = long_or(old.get("RandomSeed"), 0);
    let name = get_str(old, "generatorName").map(str::to_lowercase);
    let legacy_custom_options = get_str(old, "legacy_custom_options")
        .or_else(|| {
            (name.as_deref() == Some("customized"))
                .then(|| get_str(old, "generatorOptions"))
                .flatten()
        })
        .map(str::to_owned);
    let mut caves = false;
    let generator = match name.as_deref() {
        None | Some("customized") => default_overworld(seed),
        Some("flat") => flat_generator(old.get("generatorOptions")),
        Some("debug_all_block_states") => {
            Tag::Compound(Compound::new().with("type", "minecraft:debug"))
        }
        Some("buffet") => buffet_generator(seed, old.get("generatorOptions"), &mut caves),
        Some(name) => {
            let normal = name == "default";
            let legacy_init =
                name == "default_1_1" || normal && int_or(old.get("generatorVersion"), 0) == 0;
            let settings = if name == "amplified" {
                "minecraft:amplified"
            } else {
                "minecraft:overworld"
            };
            noise(
                seed,
                Tag::from(settings),
                vanilla_biome_source(seed, legacy_init, name == "largebiomes"),
            )
        }
    };
    let mut fixed = Compound::with_capacity(5)
        .with("seed", seed)
        .with("generate_features", bool_or(old.get("MapFeatures"), true))
        .with("bonus_chest", bool_or(old.get("BonusChest"), false))
        .with("dimensions", vanilla_levels(seed, generator, caves));
    if let Some(options) = legacy_custom_options {
        fixed.insert("legacy_custom_options", options);
    }
    fixed
}

/// `WorldGenSettingsFix.noise`.
fn noise(seed: i64, settings: Tag, biome_source: Tag) -> Tag {
    Tag::Compound(
        Compound::with_capacity(4)
            .with("type", "minecraft:noise")
            .with("biome_source", biome_source)
            .with("seed", seed)
            .with("settings", settings),
    )
}

/// `WorldGenSettingsFix.vanillaBiomeSource`.
fn vanilla_biome_source(seed: i64, legacy_init: bool, large_biomes: bool) -> Tag {
    let mut source = Compound::with_capacity(4)
        .with("type", "minecraft:vanilla_layered")
        .with("seed", seed)
        .with("large_biomes", large_biomes);
    if legacy_init {
        source.insert("legacy_biome_init_layer", true);
    }
    Tag::Compound(source)
}

/// `WorldGenSettingsFix.defaultOverworld`.
fn default_overworld(seed: i64) -> Tag {
    noise(
        seed,
        Tag::from("minecraft:overworld"),
        vanilla_biome_source(seed, false, false),
    )
}

/// `WorldGenSettingsFix.vanillaLevels`: the overworld with `overworld`, the nether and the end.
fn vanilla_levels(seed: i64, overworld: Tag, caves: bool) -> Compound {
    let dimension = |kind: &str, generator: Tag| {
        Compound::with_capacity(2)
            .with("type", kind)
            .with("generator", generator)
    };
    let nether_source = Compound::with_capacity(3)
        .with("type", "minecraft:multi_noise")
        .with("seed", seed)
        .with("preset", "minecraft:nether");
    let end_source = Compound::with_capacity(2)
        .with("type", "minecraft:the_end")
        .with("seed", seed);
    let overworld_type = if caves {
        "minecraft:overworld_caves"
    } else {
        "minecraft:overworld"
    };
    Compound::with_capacity(3)
        .with("minecraft:overworld", dimension(overworld_type, overworld))
        .with(
            "minecraft:the_nether",
            dimension(
                "minecraft:the_nether",
                noise(
                    seed,
                    Tag::from("minecraft:nether"),
                    Tag::Compound(nether_source),
                ),
            ),
        )
        .with(
            "minecraft:the_end",
            dimension(
                "minecraft:the_end",
                noise(seed, Tag::from("minecraft:end"), Tag::Compound(end_source)),
            ),
        )
}

/// The flat generator of `WorldGenSettingsFix` from the options compound of 1506.
fn flat_generator(options: Option<&Tag>) -> Tag {
    let options_map = options.and_then(Tag::as_compound);
    let layers = options_map
        .and_then(|o| o.get("layers"))
        .cloned()
        .unwrap_or_else(|| {
            let layer = |height: i32, block: &str| {
                Tag::Compound(
                    Compound::with_capacity(2)
                        .with("height", height)
                        .with("block", block),
                )
            };
            Tag::List(List(vec![
                layer(1, "minecraft:bedrock"),
                layer(2, "minecraft:dirt"),
                layer(1, "minecraft:grass_block"),
            ]))
        });
    let biome = options_map
        .and_then(|o| get_str(o, "biome"))
        .unwrap_or("minecraft:plains");
    let settings = Compound::with_capacity(3)
        .with("structures", flat_structures(options))
        .with("layers", layers)
        .with("biome", biome);
    Tag::Compound(
        Compound::with_capacity(2)
            .with("type", "minecraft:flat")
            .with("settings", settings),
    )
}

/// `WorldGenSettingsFix.StructureFeatureConfiguration`: spacing, separation and salt.
type Placement = (i32, i32, i32);

/// `WorldGenSettingsFix.DEFAULTS`.
fn default_placement(structure: &str) -> Placement {
    match structure {
        "minecraft:village" => (32, 8, 10387312),
        "minecraft:desert_pyramid" => (32, 8, 14357617),
        "minecraft:igloo" => (32, 8, 14357618),
        "minecraft:jungle_pyramid" => (32, 8, 14357619),
        "minecraft:swamp_hut" => (32, 8, 14357620),
        "minecraft:pillager_outpost" => (32, 8, 165745296),
        "minecraft:monument" => (32, 5, 10387313),
        "minecraft:endcity" => (20, 11, 10387313),
        _ => (80, 20, 10387319),
    }
}

/// `WorldGenSettingsFix.fixFlatStructures`: the structure options of a flat world (a Java
/// `HashMap`, read in its iteration order) as structure placements.
fn flat_structures(options: Option<&Tag>) -> Compound {
    let mut stronghold = (32, 3, 128);
    let mut has_stronghold = false;
    let mut placements: Vec<(&'static str, Placement)> = Vec::new();
    if options.is_none() {
        has_stronghold = true;
        placements.push(("minecraft:village", default_placement("minecraft:village")));
    }
    let structures = options
        .and_then(Tag::as_compound)
        .and_then(|o| o.get("structures"))
        .and_then(Tag::as_compound)
        .cloned()
        .unwrap_or_default()
        .in_java_hash_order();
    for (structure, options) in structures.iter() {
        let Tag::Compound(options) = options else {
            continue;
        };
        for (option, value) in options.clone().in_java_hash_order().iter() {
            let value = value.as_str().unwrap_or("");
            let spacing = |min: i32| move |p: Placement| ((to_int(value, p.0)).max(min), p.1, p.2);
            if structure == "stronghold" {
                has_stronghold = true;
                match option {
                    "distance" => stronghold.0 = to_int(value, stronghold.0).max(1),
                    "spread" => stronghold.1 = to_int(value, stronghold.1).max(1),
                    "count" => stronghold.2 = to_int(value, stronghold.2).max(1),
                    _ => {}
                }
                continue;
            }
            match (option, structure) {
                ("distance", "village") => {
                    set_placement(&mut placements, "minecraft:village", &spacing(9));
                }
                ("distance", "biome_1") => {
                    for key in [
                        "minecraft:desert_pyramid",
                        "minecraft:igloo",
                        "minecraft:jungle_pyramid",
                        "minecraft:swamp_hut",
                        "minecraft:pillager_outpost",
                    ] {
                        set_placement(&mut placements, key, &spacing(9));
                    }
                }
                ("distance", "endcity") => {
                    set_placement(&mut placements, "minecraft:endcity", &spacing(1));
                }
                ("distance", "mansion") => {
                    set_placement(&mut placements, "minecraft:mansion", &spacing(1));
                }
                // Vanilla takes the separation for the spacing.
                ("separation", "oceanmonument") => {
                    set_placement(&mut placements, "minecraft:monument", &|p| {
                        (to_int(value, p.1).max(1), p.1, p.2)
                    });
                }
                ("spacing", "oceanmonument") => {
                    set_placement(&mut placements, "minecraft:monument", &spacing(1));
                }
                _ => {}
            }
        }
    }
    let mut configs = Compound::with_capacity(placements.len());
    for (key, (spacing, separation, salt)) in placements {
        configs.insert(
            key,
            Compound::with_capacity(3)
                .with("spacing", spacing)
                .with("separation", separation)
                .with("salt", salt),
        );
    }
    let mut result = Compound::with_capacity(2).with("structures", configs);
    if has_stronghold {
        result.insert(
            "stronghold",
            Compound::with_capacity(3)
                .with("distance", stronghold.0)
                .with("spread", stronghold.1)
                .with("count", stronghold.2),
        );
    }
    result
}

/// `WorldGenSettingsFix.setSpacing`: the placement of `key` (its default if it has none yet)
/// changed by `f`.
fn set_placement(
    placements: &mut Vec<(&'static str, Placement)>,
    key: &'static str,
    f: &dyn Fn(Placement) -> Placement,
) {
    match placements.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = f(slot.1),
        None => placements.push((key, f(default_placement(key)))),
    }
}

/// The buffet generator of `WorldGenSettingsFix` (1.13 to 1.15).
fn buffet_generator(seed: i64, options: Option<&Tag>, caves: &mut bool) -> Tag {
    let options = options.and_then(Tag::as_compound);
    let kind = options
        .and_then(|o| o.get("chunk_generator"))
        .and_then(Tag::as_compound)
        .and_then(|g| get_str(g, "type"));
    let settings = match kind {
        Some("minecraft:caves") => {
            *caves = true;
            "minecraft:caves"
        }
        Some("minecraft:floating_islands") => "minecraft:floating_islands",
        _ => "minecraft:overworld",
    };
    let mut source = options
        .and_then(|o| o.get("biome_source"))
        .cloned()
        .unwrap_or_else(|| Tag::Compound(Compound::new().with("type", "minecraft:fixed")));
    if let Tag::Compound(fixed) = &mut source
        && get_str(fixed, "type") == Some("minecraft:fixed")
    {
        let biome = match fixed.get("options") {
            Some(Tag::Compound(o)) => o
                .get("biomes")
                .map(as_stream)
                .and_then(|b| b.into_iter().next())
                .and_then(|b| b.as_str().map(str::to_owned)),
            _ => None,
        }
        .unwrap_or_else(|| "minecraft:ocean".to_owned());
        fixed.remove("options");
        fixed.insert("biome", biome);
    }
    noise(seed, Tag::from(settings), source)
}

/// `MissingDimensionFix` (2558): settings without dimensions get Vanilla's.
fn missing_dimensions(settings: &mut Compound) {
    if matches!(settings.get("dimensions"), Some(Tag::Compound(d)) if d.is_empty()) {
        let seed = long_or(settings.get("seed"), 0);
        settings.insert(
            "dimensions",
            vanilla_levels(seed, default_overworld(seed), false),
        );
    }
}

/// `AddFlagIfNotPresentFix` of `has_increased_height_already` (2693, 2707, 2825).
fn add_flag(settings: &mut Compound, value: bool) {
    if settings.get(INCREASED_HEIGHT).is_none() {
        settings.insert(INCREASED_HEIGHT, value);
    }
}

/// `WorldGenSettingsHeightAndBiomeFix` (2832): the overworld's biomes become the multi noise
/// preset, and flat worlds that did not have the height of 1.17 get 64 layers of air below.
fn height_and_biome(settings: &mut Compound) {
    let flag = settings.remove(INCREASED_HEIGHT);
    let was_snapshot = flag.is_none();
    let was_increased = bool_or(flag.as_ref(), true);
    let Some(generator) = compound_mut(settings, "dimensions")
        .and_then(|d| compound_mut(d, "minecraft:overworld"))
        .and_then(|o| compound_mut(o, "generator"))
    else {
        return;
    };
    match get_str(generator, "type") {
        Some("minecraft:noise") => {
            let mut large_biomes = false;
            if let Some(source) = generator.get_mut("biome_source") {
                let source_map = source.as_compound();
                let kind = source_map.and_then(|s| get_str(s, "type")).unwrap_or("");
                if kind == "minecraft:vanilla_layered"
                    || was_snapshot && kind == "minecraft:multi_noise"
                {
                    large_biomes = bool_or(source_map.and_then(|s| s.get("large_biomes")), false);
                    *source = Tag::Compound(
                        Compound::with_capacity(2)
                            .with("preset", "minecraft:overworld")
                            .with("type", "minecraft:multi_noise"),
                    );
                }
            }
            if large_biomes
                && let Some(settings) = generator.get_mut("settings")
                && settings.as_str() == Some("minecraft:overworld")
            {
                *settings = Tag::from("minecraft:large_biomes");
            }
        }
        Some("minecraft:flat") if !was_increased => {
            if let Some(settings) = compound_mut(generator, "settings")
                && let Some(layers) = settings.get_mut("layers")
            {
                let air = Compound::with_capacity(2)
                    .with("height", 64)
                    .with("block", "minecraft:air");
                let mut new = vec![Tag::Compound(air)];
                new.extend(as_stream(layers));
                *layers = Tag::List(List(new));
            }
        }
        _ => {}
    }
}

/// `WorldGenSettingsDisallowOldCustomWorldsFix` (2833, 2852): Vanilla fails on a dimension
/// without a named dimension type (the custom dimensions of 1.16).
fn disallow_old_custom_worlds(settings: &Compound) -> Fix {
    if let Some(Tag::Compound(dimensions)) = settings.get("dimensions") {
        for (key, dimension) in dimensions.iter() {
            if dimension
                .as_compound()
                .and_then(|d| get_str(d, "type"))
                .is_none()
            {
                return Err(Refusal(format!(
                    "level.dat: dimension {key} is a custom dimension of Minecraft 1.16 without \
                     a named dimension type, which Minecraft cannot open either (\"Unable load \
                     old custom worlds\")"
                )));
            }
        }
    }
    Ok(())
}

/// `StructureSettingsFlattenFix` (2967): the structure placements of a generator's settings
/// get their placement types, the stronghold's among them.
fn flatten_structure_settings(settings: &mut Compound) {
    let Some(dimensions) = compound_mut(settings, "dimensions") else {
        return;
    };
    for (_, dimension) in dimensions.iter_mut() {
        if let Tag::Compound(dimension) = dimension
            && let Some(settings) =
                compound_mut(dimension, "generator").and_then(|g| compound_mut(g, "settings"))
            && let Some(structures) = settings.get_mut("structures")
        {
            *structures = flatten_structures(structures);
        }
    }
}

/// `StructureSettingsFlattenFix.fixStructures`.
fn flatten_structures(old: &Tag) -> Tag {
    let old = old.as_compound();
    let mut structures = old
        .and_then(|o| o.get("structures"))
        .cloned()
        .unwrap_or_else(|| Tag::Compound(Compound::new()));
    if let Tag::Compound(structures) = &mut structures {
        for (_, placement) in structures.iter_mut() {
            if let Tag::Compound(placement) = placement {
                placement.insert("type", "minecraft:random_spread");
            }
        }
        if let Some(mut stronghold) = old.and_then(|o| o.get("stronghold")).cloned() {
            if let Tag::Compound(stronghold) = &mut stronghold {
                stronghold.insert("type", "minecraft:concentric_rings");
            }
            structures.insert("minecraft:stronghold", stronghold);
        }
    }
    structures
}

/// What a name at a typed place of the settings is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    Biome,
    Block,
    /// A multi noise biome source parameter list (typed from 2832 on).
    Preset,
}

/// The names at the places Vanilla's schemas of 2551 and 2832 type: read as namespaced strings
/// and renamed by the biome (2552, 2553, 2838, 2843), block and parameter list (3440) fixes.
/// Every such place is typed from 2551 (the preset from 2832) to 3463, and no fix moves one, so
/// all renames can run after the other fixes.
fn typed_names(settings: &mut Compound, cx: Ctx) {
    let block_cx = cx.at_least(2551_0);
    let mut fix = |kind: Name, name: &mut String| {
        ensure_namespaced(name);
        match kind {
            Name::Biome => {
                for key in [2552_0, 2553_0, 2838_0, 2843_0] {
                    if cx.runs(key)
                        && let Some(new) = biome_rename(key, name)
                    {
                        new.clone_into(name);
                    }
                }
            }
            Name::Block => block::block_name(name, block_cx),
            Name::Preset => {
                if cx.runs(3440_0) && name == "minecraft:overworld_update_1_20" {
                    "minecraft:overworld".clone_into(name);
                }
            }
        }
    };
    let Some(Tag::Compound(dimensions)) = settings.get_mut("dimensions") else {
        return;
    };
    let old = std::mem::take(dimensions);
    for (mut key, mut dimension) in old.into_entries() {
        ensure_namespaced(&mut key);
        if let Tag::Compound(dimension) = &mut dimension
            && let Some(generator) = compound_mut(dimension, "generator")
        {
            generator_names(generator, &mut fix);
        }
        dimensions.insert(key, dimension);
    }
}

/// [`typed_names`] of one generator.
fn generator_names(generator: &mut Compound, fix: &mut dyn FnMut(Name, &mut String)) {
    match get_str(generator, "type") {
        Some("minecraft:flat") => {
            let Some(settings) = compound_mut(generator, "settings") else {
                return;
            };
            if let Some(Tag::String(biome)) = settings.get_mut("biome") {
                fix(Name::Biome, biome);
            }
            if let Some(Tag::List(List(layers))) = settings.get_mut("layers")
                && layers.iter().all(|l| matches!(l, Tag::Compound(_)))
            {
                for layer in layers {
                    if let Tag::Compound(layer) = layer
                        && let Some(Tag::String(block)) = layer.get_mut("block")
                    {
                        fix(Name::Block, block);
                    }
                }
            }
        }
        Some("minecraft:noise") => {
            if let Some(source) = compound_mut(generator, "biome_source") {
                match get_str(source, "type") {
                    Some("minecraft:fixed") => {
                        if let Some(Tag::String(biome)) = source.get_mut("biome") {
                            fix(Name::Biome, biome);
                        }
                    }
                    Some("minecraft:multi_noise") => {
                        if let Some(Tag::String(preset)) = source.get_mut("preset") {
                            fix(Name::Preset, preset);
                        }
                    }
                    Some("minecraft:checkerboard") => {
                        if let Some(Tag::List(List(biomes))) = source.get_mut("biomes")
                            && biomes.iter().all(|b| matches!(b, Tag::String(_)))
                        {
                            for biome in biomes {
                                if let Tag::String(biome) = biome {
                                    fix(Name::Biome, biome);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(settings) = compound_mut(generator, "settings") {
                for key in ["default_block", "default_fluid"] {
                    if let Some(Tag::String(block)) = settings.get_mut(key) {
                        fix(Name::Block, block);
                    }
                }
            }
        }
        _ => {}
    }
}

/// The biome renames (`NamespacedTypeRenameFix` of `BIOME`) of the version key `key`: the
/// nether (2552), `BiomeFix` (2553), `CavesAndCliffsRenames` (2838) and the deep warm ocean
/// (2843).
fn biome_rename(key: i32, name: &str) -> Option<&'static str> {
    let renames: &[(&str, &'static str)] = match key {
        2552_0 => &[("minecraft:nether", "minecraft:nether_wastes")],
        2553_0 => BIOME_FIX,
        2838_0 => CAVES_AND_CLIFFS,
        2843_0 => &[("minecraft:deep_warm_ocean", "minecraft:warm_ocean")],
        _ => &[],
    };
    renames
        .iter()
        .find(|(old, _)| *old == name)
        .map(|(_, new)| *new)
}

/// `BiomeFix.BIOMES` (2553).
const BIOME_FIX: &[(&str, &str)] = &[
    ("minecraft:extreme_hills", "minecraft:mountains"),
    ("minecraft:swampland", "minecraft:swamp"),
    ("minecraft:hell", "minecraft:nether_wastes"),
    ("minecraft:sky", "minecraft:the_end"),
    ("minecraft:ice_flats", "minecraft:snowy_tundra"),
    ("minecraft:ice_mountains", "minecraft:snowy_mountains"),
    ("minecraft:mushroom_island", "minecraft:mushroom_fields"),
    (
        "minecraft:mushroom_island_shore",
        "minecraft:mushroom_field_shore",
    ),
    ("minecraft:beaches", "minecraft:beach"),
    ("minecraft:forest_hills", "minecraft:wooded_hills"),
    ("minecraft:smaller_extreme_hills", "minecraft:mountain_edge"),
    ("minecraft:stone_beach", "minecraft:stone_shore"),
    ("minecraft:cold_beach", "minecraft:snowy_beach"),
    ("minecraft:roofed_forest", "minecraft:dark_forest"),
    ("minecraft:taiga_cold", "minecraft:snowy_taiga"),
    ("minecraft:taiga_cold_hills", "minecraft:snowy_taiga_hills"),
    ("minecraft:redwood_taiga", "minecraft:giant_tree_taiga"),
    (
        "minecraft:redwood_taiga_hills",
        "minecraft:giant_tree_taiga_hills",
    ),
    (
        "minecraft:extreme_hills_with_trees",
        "minecraft:wooded_mountains",
    ),
    ("minecraft:savanna_rock", "minecraft:savanna_plateau"),
    ("minecraft:mesa", "minecraft:badlands"),
    ("minecraft:mesa_rock", "minecraft:wooded_badlands_plateau"),
    ("minecraft:mesa_clear_rock", "minecraft:badlands_plateau"),
    ("minecraft:sky_island_low", "minecraft:small_end_islands"),
    ("minecraft:sky_island_medium", "minecraft:end_midlands"),
    ("minecraft:sky_island_high", "minecraft:end_highlands"),
    ("minecraft:sky_island_barren", "minecraft:end_barrens"),
    ("minecraft:void", "minecraft:the_void"),
    ("minecraft:mutated_plains", "minecraft:sunflower_plains"),
    ("minecraft:mutated_desert", "minecraft:desert_lakes"),
    (
        "minecraft:mutated_extreme_hills",
        "minecraft:gravelly_mountains",
    ),
    ("minecraft:mutated_forest", "minecraft:flower_forest"),
    ("minecraft:mutated_taiga", "minecraft:taiga_mountains"),
    ("minecraft:mutated_swampland", "minecraft:swamp_hills"),
    ("minecraft:mutated_ice_flats", "minecraft:ice_spikes"),
    ("minecraft:mutated_jungle", "minecraft:modified_jungle"),
    (
        "minecraft:mutated_jungle_edge",
        "minecraft:modified_jungle_edge",
    ),
    (
        "minecraft:mutated_birch_forest",
        "minecraft:tall_birch_forest",
    ),
    (
        "minecraft:mutated_birch_forest_hills",
        "minecraft:tall_birch_hills",
    ),
    (
        "minecraft:mutated_roofed_forest",
        "minecraft:dark_forest_hills",
    ),
    (
        "minecraft:mutated_taiga_cold",
        "minecraft:snowy_taiga_mountains",
    ),
    (
        "minecraft:mutated_redwood_taiga",
        "minecraft:giant_spruce_taiga",
    ),
    (
        "minecraft:mutated_redwood_taiga_hills",
        "minecraft:giant_spruce_taiga_hills",
    ),
    (
        "minecraft:mutated_extreme_hills_with_trees",
        "minecraft:modified_gravelly_mountains",
    ),
    ("minecraft:mutated_savanna", "minecraft:shattered_savanna"),
    (
        "minecraft:mutated_savanna_rock",
        "minecraft:shattered_savanna_plateau",
    ),
    ("minecraft:mutated_mesa", "minecraft:eroded_badlands"),
    (
        "minecraft:mutated_mesa_rock",
        "minecraft:modified_wooded_badlands_plateau",
    ),
    (
        "minecraft:mutated_mesa_clear_rock",
        "minecraft:modified_badlands_plateau",
    ),
    ("minecraft:warm_deep_ocean", "minecraft:deep_warm_ocean"),
    (
        "minecraft:lukewarm_deep_ocean",
        "minecraft:deep_lukewarm_ocean",
    ),
    ("minecraft:cold_deep_ocean", "minecraft:deep_cold_ocean"),
    ("minecraft:frozen_deep_ocean", "minecraft:deep_frozen_ocean"),
];

/// `CavesAndCliffsRenames.RENAMES` (2838).
const CAVES_AND_CLIFFS: &[(&str, &str)] = &[
    ("minecraft:badlands_plateau", "minecraft:badlands"),
    ("minecraft:bamboo_jungle_hills", "minecraft:bamboo_jungle"),
    ("minecraft:birch_forest_hills", "minecraft:birch_forest"),
    ("minecraft:dark_forest_hills", "minecraft:dark_forest"),
    ("minecraft:desert_hills", "minecraft:desert"),
    ("minecraft:desert_lakes", "minecraft:desert"),
    (
        "minecraft:giant_spruce_taiga_hills",
        "minecraft:old_growth_spruce_taiga",
    ),
    (
        "minecraft:giant_spruce_taiga",
        "minecraft:old_growth_spruce_taiga",
    ),
    (
        "minecraft:giant_tree_taiga_hills",
        "minecraft:old_growth_pine_taiga",
    ),
    (
        "minecraft:giant_tree_taiga",
        "minecraft:old_growth_pine_taiga",
    ),
    (
        "minecraft:gravelly_mountains",
        "minecraft:windswept_gravelly_hills",
    ),
    ("minecraft:jungle_edge", "minecraft:sparse_jungle"),
    ("minecraft:jungle_hills", "minecraft:jungle"),
    ("minecraft:modified_badlands_plateau", "minecraft:badlands"),
    (
        "minecraft:modified_gravelly_mountains",
        "minecraft:windswept_gravelly_hills",
    ),
    ("minecraft:modified_jungle_edge", "minecraft:sparse_jungle"),
    ("minecraft:modified_jungle", "minecraft:jungle"),
    (
        "minecraft:modified_wooded_badlands_plateau",
        "minecraft:wooded_badlands",
    ),
    ("minecraft:mountain_edge", "minecraft:windswept_hills"),
    ("minecraft:mountains", "minecraft:windswept_hills"),
    (
        "minecraft:mushroom_field_shore",
        "minecraft:mushroom_fields",
    ),
    ("minecraft:shattered_savanna", "minecraft:windswept_savanna"),
    (
        "minecraft:shattered_savanna_plateau",
        "minecraft:windswept_savanna",
    ),
    ("minecraft:snowy_mountains", "minecraft:snowy_plains"),
    ("minecraft:snowy_taiga_hills", "minecraft:snowy_taiga"),
    ("minecraft:snowy_taiga_mountains", "minecraft:snowy_taiga"),
    ("minecraft:snowy_tundra", "minecraft:snowy_plains"),
    ("minecraft:stone_shore", "minecraft:stony_shore"),
    ("minecraft:swamp_hills", "minecraft:swamp"),
    ("minecraft:taiga_hills", "minecraft:taiga"),
    ("minecraft:taiga_mountains", "minecraft:taiga"),
    (
        "minecraft:tall_birch_forest",
        "minecraft:old_growth_birch_forest",
    ),
    (
        "minecraft:tall_birch_hills",
        "minecraft:old_growth_birch_forest",
    ),
    (
        "minecraft:wooded_badlands_plateau",
        "minecraft:wooded_badlands",
    ),
    ("minecraft:wooded_hills", "minecraft:forest"),
    ("minecraft:wooded_mountains", "minecraft:windswept_forest"),
    ("minecraft:lofty_peaks", "minecraft:jagged_peaks"),
    ("minecraft:snowcapped_peaks", "minecraft:frozen_peaks"),
];
