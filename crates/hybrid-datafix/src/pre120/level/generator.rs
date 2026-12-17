//! The generator options of `level.dat` before 1.13: the flat world string of numeric block ids
//! to 1.13 names (1451.5) and to a compound (1506).

use hybrid_data::registry::qualify;
use hybrid_nbt::{Compound, List, Tag};

use super::super::{Fix, Refusal, tables};
use super::{java_split, to_int};
use crate::get_str;

/// The flat world Vanilla uses for missing or unknown options.
const DEFAULT_FLAT: &str = "minecraft:bedrock,2*minecraft:dirt,minecraft:grass_block;1;village";

/// Whether the world is a flat world (`equalsIgnoreCase("flat")` of `generatorName`).
fn is_named(data: &Compound, name: &str) -> bool {
    get_str(data, "generatorName").is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// `LevelFlatGeneratorInfoFix` (1451.5): the layers of a flat world's options string name
/// their blocks like 1.13. Layers of a block Vanilla has no state for are refused (Vanilla
/// would make them air).
pub(super) fn flat_generator_info(data: &mut Compound) -> Fix {
    if !is_named(data, "flat") {
        return Ok(());
    }
    if let Some(Tag::String(options)) = data.get_mut("generatorOptions") {
        *options = flat_info_string(options)?;
    }
    Ok(())
}

/// `LevelFlatGeneratorInfoFix.fixString`.
fn flat_info_string(options: &str) -> Result<String, Refusal> {
    if options.is_empty() {
        return Ok(DEFAULT_FLAT.to_owned());
    }
    // Guava's `Splitter.on(';').limit(5)` joined again by `;` after the layers: the rest.
    let mut parts = options.splitn(3, ';');
    let first = parts.next().unwrap_or("");
    let (version, layers, rest) = match parts.next() {
        Some(layers) => (to_int(first, 0), layers, parts.next()),
        None => (0, first, None),
    };
    if !(0..=3).contains(&version) {
        return Ok(DEFAULT_FLAT.to_owned());
    }
    let mut result = layers
        .split(',')
        .map(|layer| flat_layer(layer, version))
        .collect::<Result<Vec<_>, _>>()?
        .join(",");
    if let Some(rest) = rest {
        result.push(';');
        result.push_str(rest);
    }
    Ok(result)
}

/// One layer of [`flat_info_string`]: `[height*]name`.
fn flat_layer(layer: &str, version: i32) -> Result<String, Refusal> {
    let amount = if version < 3 { 'x' } else { '*' };
    let (height, block) = match layer.split_once(amount) {
        Some((height, block)) => (to_int(height, 0), block),
        None => (1, layer),
    };
    let parts: Vec<&str> = block.splitn(3, ':').collect();
    let name_index = usize::from(parts.first() == Some(&"minecraft"));
    let name = parts.get(name_index).copied().unwrap_or("");
    let refuse = || {
        Refusal(format!(
            "level.dat: the flat world layer \"{layer}\" names a block Minecraft 1.12 does not \
             know"
        ))
    };
    let id = if version == 3 {
        i32::from(tables::legacy_block_id(&qualify(name)).ok_or_else(refuse)?)
    } else {
        name.parse::<i32>().map_err(|_| refuse())?
    };
    let meta = parts.get(name_index + 1).map_or(0, |m| to_int(m, 0));
    let state = u16::try_from((id << 4) | meta)
        .ok()
        .filter(|&id| id < 4096)
        .and_then(tables::legacy_block_state)
        .ok_or_else(refuse)?;
    Ok(if height == 1 {
        state.0.to_owned()
    } else {
        format!("{height}*{}", state.0)
    })
}

/// `LevelDataGeneratorOptionsFix` (1506): the options string of a flat world becomes a
/// compound. A buffet world's JSON options (1.13 snapshots only) are refused.
pub(super) fn generator_options(data: &mut Compound) -> Fix {
    if is_named(data, "flat") {
        let options = get_str(data, "generatorOptions").unwrap_or("");
        let converted = flat_options(options);
        data.insert("generatorOptions", converted);
    } else if is_named(data, "buffet") && get_str(data, "generatorOptions").is_some() {
        return Err(Refusal(
            "level.dat: the world is a buffet world of a Minecraft 1.13 snapshot, whose \
             generator options are not upgraded"
                .to_owned(),
        ));
    }
    Ok(())
}

/// `LevelDataGeneratorOptionsFix.MAP`: the biome of a numeric id of 1.12.
fn biome(id: &str) -> &'static str {
    match id {
        "0" => "minecraft:ocean",
        "1" => "minecraft:plains",
        "2" => "minecraft:desert",
        "3" => "minecraft:mountains",
        "4" => "minecraft:forest",
        "5" => "minecraft:taiga",
        "6" => "minecraft:swamp",
        "7" => "minecraft:river",
        "8" => "minecraft:nether",
        "9" => "minecraft:the_end",
        "10" => "minecraft:frozen_ocean",
        "11" => "minecraft:frozen_river",
        "12" => "minecraft:snowy_tundra",
        "13" => "minecraft:snowy_mountains",
        "14" => "minecraft:mushroom_fields",
        "15" => "minecraft:mushroom_field_shore",
        "16" => "minecraft:beach",
        "17" => "minecraft:desert_hills",
        "18" => "minecraft:wooded_hills",
        "19" => "minecraft:taiga_hills",
        "20" => "minecraft:mountain_edge",
        "21" => "minecraft:jungle",
        "22" => "minecraft:jungle_hills",
        "23" => "minecraft:jungle_edge",
        "24" => "minecraft:deep_ocean",
        "25" => "minecraft:stone_shore",
        "26" => "minecraft:snowy_beach",
        "27" => "minecraft:birch_forest",
        "28" => "minecraft:birch_forest_hills",
        "29" => "minecraft:dark_forest",
        "30" => "minecraft:snowy_taiga",
        "31" => "minecraft:snowy_taiga_hills",
        "32" => "minecraft:giant_tree_taiga",
        "33" => "minecraft:giant_tree_taiga_hills",
        "34" => "minecraft:wooded_mountains",
        "35" => "minecraft:savanna",
        "36" => "minecraft:savanna_plateau",
        "37" => "minecraft:badlands",
        "38" => "minecraft:wooded_badlands_plateau",
        "39" => "minecraft:badlands_plateau",
        "40" => "minecraft:small_end_islands",
        "41" => "minecraft:end_midlands",
        "42" => "minecraft:end_highlands",
        "43" => "minecraft:end_barrens",
        "44" => "minecraft:warm_ocean",
        "45" => "minecraft:lukewarm_ocean",
        "46" => "minecraft:cold_ocean",
        "47" => "minecraft:deep_warm_ocean",
        "48" => "minecraft:deep_lukewarm_ocean",
        "49" => "minecraft:deep_cold_ocean",
        "50" => "minecraft:deep_frozen_ocean",
        "127" => "minecraft:the_void",
        "129" => "minecraft:sunflower_plains",
        "130" => "minecraft:desert_lakes",
        "131" => "minecraft:gravelly_mountains",
        "132" => "minecraft:flower_forest",
        "133" => "minecraft:taiga_mountains",
        "134" => "minecraft:swamp_hills",
        "140" => "minecraft:ice_spikes",
        "149" => "minecraft:modified_jungle",
        "151" => "minecraft:modified_jungle_edge",
        "155" => "minecraft:tall_birch_forest",
        "156" => "minecraft:tall_birch_hills",
        "157" => "minecraft:dark_forest_hills",
        "158" => "minecraft:snowy_taiga_mountains",
        "160" => "minecraft:giant_spruce_taiga",
        "161" => "minecraft:giant_spruce_taiga_hills",
        "162" => "minecraft:modified_gravelly_mountains",
        "163" => "minecraft:shattered_savanna",
        "164" => "minecraft:shattered_savanna_plateau",
        "165" => "minecraft:eroded_badlands",
        "166" => "minecraft:modified_wooded_badlands_plateau",
        "167" => "minecraft:modified_badlands_plateau",
        _ => "minecraft:plains",
    }
}

/// `LevelDataGeneratorOptionsFix.convert`: `layers;biome;structures(options)` as
/// `{layers, biome, structures}`. The structure maps are Java `HashMap`s, so their entries are
/// in that iteration order (`WorldGenSettingsFix` reads the options in it).
fn flat_options(options: &str) -> Compound {
    let mut parts = options.split(';');
    let mut biome_id = "minecraft:plains";
    let mut structures = Compound::new();
    let layers = if options.is_empty() {
        structures.insert("village", Compound::new());
        vec![
            (1, "minecraft:bedrock"),
            (2, "minecraft:dirt"),
            (1, "minecraft:grass_block"),
        ]
    } else {
        let layers = layers_of(parts.next().unwrap_or(""));
        if !layers.is_empty() {
            if let Some(id) = parts.next() {
                biome_id = biome(id);
            }
            match parts.next() {
                Some(list) => structures = structures_of(&list.to_lowercase()),
                None => structures.insert("village", Compound::new()),
            }
        }
        layers
    };
    let layers = layers
        .into_iter()
        .map(|(height, block)| {
            Tag::Compound(
                Compound::with_capacity(2)
                    .with("height", height)
                    .with("block", block),
            )
        })
        .collect();
    Compound::with_capacity(3)
        .with("layers", List(layers))
        .with("biome", biome_id)
        .with("structures", structures.in_java_hash_order())
}

/// `LevelDataGeneratorOptionsFix.getLayersInfoFromString`: no layers if one has no valid
/// height.
fn layers_of(input: &str) -> Vec<(i32, &str)> {
    let mut layers = Vec::new();
    for depth in java_split(input, ',', 0) {
        let parts = java_split(depth, '*', 2);
        let height = if let [height, _] = parts.as_slice() {
            match height.parse() {
                Ok(height) => height,
                Err(_) => return Vec::new(),
            }
        } else {
            1
        };
        layers.push((height, parts.last().copied().unwrap_or("")));
    }
    layers
}

/// The structures part of [`flat_options`]: `name(key=value key=value),name`.
fn structures_of(list: &str) -> Compound {
    let mut structures = Compound::new();
    for structure in java_split(list, ',', 0) {
        let separated = java_split(structure, '(', 2);
        let name = separated.first().copied().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let mut options = Compound::new();
        if let Some(inner) = separated.get(1)
            && inner.len() > 1
            && let Some(inner) = inner.strip_suffix(')')
        {
            for part in java_split(inner, ' ', 0) {
                if let [key, value] = java_split(part, '=', 2).as_slice() {
                    options.insert(*key, *value);
                }
            }
        }
        // `put` replaces an earlier entry of the same name, which keeps its place.
        structures.insert(name, options.in_java_hash_order());
    }
    structures
}
