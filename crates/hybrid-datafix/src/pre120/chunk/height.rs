//! `ChunkHeightAndBiomeFix` (2832, 1.18): sections get paletted `block_states` and `biomes`,
//! the overworld grows to 24 sections (padded below and above), heightmaps, tick lists,
//! carving masks and upgrade data move up by 64 blocks, and old noise chunks get blending data
//! and below-zero retrogeneration. Uses the chunk's dimension and generator like Vanilla's
//! `__context`.

use std::collections::HashSet;

use hybrid_nbt::{Compound, List, Tag};

use super::{Container, ceil_log2, refuse};
use crate::pre120::{ChunkContext, Fix, Room, memory};
use crate::{get_str, int_or, list_of};

/// The heightmaps moved up by 64 blocks.
const HEIGHTMAP_TYPES: [&str; 7] = [
    "WORLD_SURFACE_WG",
    "WORLD_SURFACE",
    "WORLD_SURFACE_IGNORE_SNOW",
    "OCEAN_FLOOR_WG",
    "OCEAN_FLOOR",
    "MOTION_BLOCKING",
    "MOTION_BLOCKING_NO_LEAVES",
];

const STATUS_IS_OR_AFTER_SURFACE: [&str; 8] = [
    "surface",
    "carvers",
    "liquid_carvers",
    "features",
    "light",
    "spawn",
    "heightmaps",
    "full",
];

const STATUS_IS_OR_AFTER_NOISE: [&str; 9] = [
    "noise",
    "surface",
    "carvers",
    "liquid_carvers",
    "features",
    "light",
    "spawn",
    "heightmaps",
    "full",
];

const BLOCKS_BEFORE_FEATURE_STATUS: [&str; 34] = [
    "minecraft:air",
    "minecraft:basalt",
    "minecraft:bedrock",
    "minecraft:blackstone",
    "minecraft:calcite",
    "minecraft:cave_air",
    "minecraft:coarse_dirt",
    "minecraft:crimson_nylium",
    "minecraft:dirt",
    "minecraft:end_stone",
    "minecraft:grass_block",
    "minecraft:gravel",
    "minecraft:ice",
    "minecraft:lava",
    "minecraft:mycelium",
    "minecraft:nether_wart_block",
    "minecraft:netherrack",
    "minecraft:orange_terracotta",
    "minecraft:packed_ice",
    "minecraft:podzol",
    "minecraft:powder_snow",
    "minecraft:red_sand",
    "minecraft:red_sandstone",
    "minecraft:sand",
    "minecraft:sandstone",
    "minecraft:snow_block",
    "minecraft:soul_sand",
    "minecraft:soul_soil",
    "minecraft:stone",
    "minecraft:terracotta",
    "minecraft:warped_nylium",
    "minecraft:warped_wart_block",
    "minecraft:water",
    "minecraft:white_terracotta",
];

/// `ChunkHeightAndBiomeFix` on the `Level` compound.
pub(super) fn chunk_height_and_biome(
    level: &mut Compound,
    context: ChunkContext<'_>,
    room: &mut Room,
) -> Fix {
    let overworld = context.dimension == "minecraft:overworld";
    let min_section = if overworld { -4 } else { 0 };
    let (biomes, increased_height) = biome_containers(level, overworld, min_section)?;
    let mut blocks_in_chunk = HashSet::new();
    let mut bedrock_section = None;
    match level.get_mut("Sections") {
        None => {}
        Some(Tag::List(List(sections))) => {
            let mut done = HashSet::new();
            for section in sections.iter_mut() {
                let Tag::Compound(section) = section else {
                    return Err(refuse("a section of the chunk is not a compound"));
                };
                let y = int_or(section.get("Y"), 0);
                let states = block_states(section, &mut blocks_in_chunk, room)?;
                if let Some(container) = biome_index(y, min_section).and_then(|i| biomes.get(i)) {
                    room.take_copy(container)?;
                    section.insert("biomes", container.clone());
                }
                done.insert(y);
                if section
                    .get("Y")
                    .is_some_and(|t| int_or(Some(t), i32::MAX) == 0)
                {
                    bedrock_section = Some(states.clone());
                }
                section.insert("block_states", states);
                section.remove("Palette");
                section.remove("BlockStates");
            }
            for (index, container) in (0i32..).zip(&biomes) {
                let y = index.wrapping_add(min_section);
                if done.insert(y) {
                    let mut section = Compound::new();
                    section.insert("Y", y);
                    section.insert("block_states", air_container());
                    section.insert("biomes", container.clone());
                    sections.push(Tag::Compound(section));
                }
            }
        }
        Some(_) => return Err(refuse("the chunk's Sections are not a list")),
    }
    if overworld {
        predict_status_before_surface(level, blocks_in_chunk);
    }
    level.remove("Biomes");
    if !overworld {
        return carving_masks(level, 16, 0, room);
    }
    if increased_height {
        return carving_masks(level, 24, 0, room);
    }
    move_heightmaps(level)?;
    for key in ["LiquidsToBeTicked", "PostProcessing", "ToBeTicked"] {
        pad_entries(level, key)?;
    }
    carving_masks(level, 24, 4, room)?;
    shift_upgrade_data(level)?;
    if context.generator == "minecraft:noise" {
        blending(level, bedrock_section.as_ref());
    }
    Ok(())
}

/// The index of section `y` in the biome containers.
fn biome_index(y: i32, min_section: i32) -> Option<usize> {
    usize::try_from(i64::from(y).saturating_sub(i64::from(min_section))).ok()
}

/// The `block_states` of a section of `Palette` and `BlockStates`; the palette's names go into
/// `blocks`.
fn block_states(
    section: &Compound,
    blocks: &mut HashSet<String>,
    room: &mut Room,
) -> Result<Tag, super::Refusal> {
    let air_only = |room: &mut Room| {
        let container = air_container();
        room.take_copy(&container).map(|()| container)
    };
    let palette = match section.get("Palette") {
        None => return air_only(room),
        Some(Tag::List(palette)) => &palette.0,
        Some(_) => return Err(refuse("the Palette of a chunk section is not a list")),
    };
    for state in palette {
        let name = state
            .as_compound()
            .and_then(|s| get_str(s, "Name"))
            .unwrap_or("minecraft:air");
        blocks.insert(name.to_owned());
    }
    match section.get("BlockStates") {
        None => air_only(room),
        Some(Tag::LongArray(data)) => optimized_container(palette, data, room),
        Some(_) => Err(refuse(
            "the BlockStates of a chunk section are not a long array",
        )),
    }
}

/// `makeOptimizedPalettedContainer`: a single state without data; otherwise the palette padded
/// with air up to the size the data's bits per block need.
fn optimized_container(
    palette: &[Tag],
    data: &[i64],
    room: &mut Room,
) -> Result<Tag, super::Refusal> {
    if palette.len() == 1 {
        return Ok(container(palette.to_vec(), None));
    }
    let mut palette = palette.to_vec();
    let estimated_bits = i64::try_from(data.len() / 64).unwrap_or(i64::MAX);
    let expected_bits = i64::from(ceil_log2(palette.len()));
    if estimated_bits > expected_bits {
        // Java's int shift (the distance taken modulo 32) and wrapping arithmetic.
        let shift = u32::try_from(estimated_bits.wrapping_sub(1) & 31).unwrap_or(0);
        let minimum = 1i32.wrapping_shl(shift).wrapping_add(1);
        let size = i32::try_from(palette.len()).unwrap_or(i32::MAX);
        let missing = usize::try_from(minimum.wrapping_sub(size)).unwrap_or(0);
        let air = Tag::Compound(air());
        room.take(missing, memory(&air))?;
        palette.resize(palette.len().saturating_add(missing), air);
    }
    Ok(container(palette, Some(Tag::LongArray(data.to_vec()))))
}

/// `{Name: "minecraft:air"}`.
fn air() -> Compound {
    let mut air = Compound::new();
    air.insert("Name", "minecraft:air");
    air
}

/// A section of nothing but air.
fn air_container() -> Tag {
    container(vec![Tag::Compound(air())], None)
}

/// `makePalettedContainer`.
fn container(palette: Vec<Tag>, data: Option<Tag>) -> Tag {
    let mut c = Compound::new();
    c.insert("palette", List(palette));
    if let Some(data) = data {
        c.insert("data", data);
    }
    Tag::Compound(c)
}

/// `getBiomeContainers`: the paletted biomes of every section, and whether the chunk already
/// had the increased height (1536 biomes).
fn biome_containers(
    level: &Compound,
    overworld: bool,
    min_section: i32,
) -> Result<(Vec<Tag>, bool), super::Refusal> {
    let count = if overworld { 24 } else { 16 };
    let old = match level.get("Biomes") {
        None => return Ok((vec![plains_container(); count], false)),
        // A proto chunk before its biomes were made writes an empty array.
        Some(Tag::IntArray(old)) if old.is_empty() => {
            return Ok((vec![plains_container(); count], false));
        }
        Some(Tag::IntArray(old)) => old,
        Some(_) => return Err(refuse("the chunk's Biomes are not an int array")),
    };
    let at = |i: usize| old.get(i).copied().unwrap_or(0);
    match old.len() {
        1536 if overworld => {
            let containers = (0..24)
                .map(|s| biome_container(|i| at(s * 64 + i)))
                .collect::<Result<_, _>>()?;
            Ok((containers, true))
        }
        1024 => {
            let mut containers = vec![plains_container(); count];
            let first = biome_index(0, min_section).unwrap_or(0);
            for (y, slot) in (0..16).zip(containers.iter_mut().skip(first)) {
                *slot = biome_container(|i| at(y * 64 + i))?;
            }
            if overworld {
                let below = biome_container(|i| at(i % 16))?;
                let above = biome_container(|i| at(i % 16 + 1008))?;
                for slot in containers.iter_mut().take(4) {
                    *slot = below.clone();
                }
                for slot in containers.iter_mut().skip(20) {
                    *slot = above.clone();
                }
            }
            Ok((containers, false))
        }
        len => Err(refuse(format!(
            "the chunk has {len} biomes, not the 1024 of its version"
        ))),
    }
}

/// A container of plains only.
fn plains_container() -> Tag {
    container(vec![Tag::String("minecraft:plains".to_owned())], None)
}

/// `makeBiomeContainer`: the 64 biomes of a section from their numeric ids.
fn biome_container(source: impl Fn(usize) -> i32) -> Result<Tag, super::Refusal> {
    let mut ids: Vec<i32> = Vec::new();
    for i in 0..64 {
        let id = source(i) & 0xFF;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let palette = ids
        .iter()
        .map(|&id| biome_name(id).map(|name| Tag::String(name.to_owned())))
        .collect::<Result<Vec<_>, _>>()?;
    let bits = ceil_log2(ids.len());
    if bits == 0 {
        return Ok(container(palette, None));
    }
    let per_long = 64 / bits;
    let mut storage = vec![0u64; 64usize.div_ceil(per_long as usize)];
    let mut cell = 0;
    let mut bit = 0;
    for i in 0..64 {
        let id = source(i) & 0xFF;
        let index = ids.iter().position(|&known| known == id).unwrap_or(0) as u64;
        if let Some(word) = storage.get_mut(cell) {
            *word |= index << bit;
        }
        bit += bits;
        if bit + bits > 64 {
            cell += 1;
            bit = 0;
        }
    }
    let storage = storage
        .into_iter()
        .map(u64::cast_signed)
        .collect::<Vec<_>>();
    Ok(container(palette, Some(Tag::LongArray(storage))))
}

/// `ChunkHeightAndBiomeFix.BIOMES_BY_ID`. 255 is the "not computed" marker of 1.12 chunks,
/// which Vanilla turns into plains like every id it does not know; other unknown ids are not
/// Vanilla data and refused.
fn biome_name(id: i32) -> Result<&'static str, super::Refusal> {
    Ok(match id {
        0 => "minecraft:ocean",
        1 | 255 => "minecraft:plains",
        2 => "minecraft:desert",
        3 => "minecraft:mountains",
        4 => "minecraft:forest",
        5 => "minecraft:taiga",
        6 => "minecraft:swamp",
        7 => "minecraft:river",
        8 => "minecraft:nether_wastes",
        9 => "minecraft:the_end",
        10 => "minecraft:frozen_ocean",
        11 => "minecraft:frozen_river",
        12 => "minecraft:snowy_tundra",
        13 => "minecraft:snowy_mountains",
        14 => "minecraft:mushroom_fields",
        15 => "minecraft:mushroom_field_shore",
        16 => "minecraft:beach",
        17 => "minecraft:desert_hills",
        18 => "minecraft:wooded_hills",
        19 => "minecraft:taiga_hills",
        20 => "minecraft:mountain_edge",
        21 => "minecraft:jungle",
        22 => "minecraft:jungle_hills",
        23 => "minecraft:jungle_edge",
        24 => "minecraft:deep_ocean",
        25 => "minecraft:stone_shore",
        26 => "minecraft:snowy_beach",
        27 => "minecraft:birch_forest",
        28 => "minecraft:birch_forest_hills",
        29 => "minecraft:dark_forest",
        30 => "minecraft:snowy_taiga",
        31 => "minecraft:snowy_taiga_hills",
        32 => "minecraft:giant_tree_taiga",
        33 => "minecraft:giant_tree_taiga_hills",
        34 => "minecraft:wooded_mountains",
        35 => "minecraft:savanna",
        36 => "minecraft:savanna_plateau",
        37 => "minecraft:badlands",
        38 => "minecraft:wooded_badlands_plateau",
        39 => "minecraft:badlands_plateau",
        40 => "minecraft:small_end_islands",
        41 => "minecraft:end_midlands",
        42 => "minecraft:end_highlands",
        43 => "minecraft:end_barrens",
        44 => "minecraft:warm_ocean",
        45 => "minecraft:lukewarm_ocean",
        46 => "minecraft:cold_ocean",
        47 => "minecraft:deep_warm_ocean",
        48 => "minecraft:deep_lukewarm_ocean",
        49 => "minecraft:deep_cold_ocean",
        50 => "minecraft:deep_frozen_ocean",
        127 => "minecraft:the_void",
        129 => "minecraft:sunflower_plains",
        130 => "minecraft:desert_lakes",
        131 => "minecraft:gravelly_mountains",
        132 => "minecraft:flower_forest",
        133 => "minecraft:taiga_mountains",
        134 => "minecraft:swamp_hills",
        140 => "minecraft:ice_spikes",
        149 => "minecraft:modified_jungle",
        151 => "minecraft:modified_jungle_edge",
        155 => "minecraft:tall_birch_forest",
        156 => "minecraft:tall_birch_hills",
        157 => "minecraft:dark_forest_hills",
        158 => "minecraft:snowy_taiga_mountains",
        160 => "minecraft:giant_spruce_taiga",
        161 => "minecraft:giant_spruce_taiga_hills",
        162 => "minecraft:modified_gravelly_mountains",
        163 => "minecraft:shattered_savanna",
        164 => "minecraft:shattered_savanna_plateau",
        165 => "minecraft:eroded_badlands",
        166 => "minecraft:modified_wooded_badlands_plateau",
        167 => "minecraft:modified_badlands_plateau",
        168 => "minecraft:bamboo_jungle",
        169 => "minecraft:bamboo_jungle_hills",
        170 => "minecraft:soul_sand_valley",
        171 => "minecraft:crimson_forest",
        172 => "minecraft:warped_forest",
        173 => "minecraft:basalt_deltas",
        174 => "minecraft:dripstone_caves",
        175 => "minecraft:lush_caves",
        177 => "minecraft:meadow",
        178 => "minecraft:grove",
        179 => "minecraft:snowy_slopes",
        180 => "minecraft:snowcapped_peaks",
        181 => "minecraft:lofty_peaks",
        182 => "minecraft:stony_peaks",
        _ => {
            return Err(refuse(format!(
                "the chunk has the biome id {id}, which Vanilla does not know"
            )));
        }
    })
}

/// `predictChunkStatusBeforeSurface`: the status of an early proto chunk from its blocks.
fn predict_status_before_surface(level: &mut Compound, mut blocks: HashSet<String>) {
    let Some(tag) = level.get("Status") else {
        return;
    };
    let status = tag.as_str().unwrap_or("empty");
    if STATUS_IS_OR_AFTER_SURFACE.contains(&status) {
        return;
    }
    blocks.remove("minecraft:air");
    let has_non_air_blocks = !blocks.is_empty();
    blocks.retain(|b| !BLOCKS_BEFORE_FEATURE_STATUS.contains(&b.as_str()));
    let new = if !blocks.is_empty() {
        "liquid_carvers"
    } else if status == "noise" || has_non_air_blocks {
        "noise"
    } else if status == "biomes" {
        "structure_references"
    } else {
        return;
    };
    level.insert("Status", new);
}

/// `updateCarvingMasks`: the masks (bit sets as byte arrays) become long arrays of
/// `section_count` sections, `below` sections added at the bottom. The field is always set.
fn carving_masks(level: &mut Compound, section_count: usize, below: usize, room: &mut Room) -> Fix {
    let mut masks = match level.remove("CarvingMasks") {
        None => Compound::new(),
        Some(Tag::Compound(masks)) => masks,
        Some(_) => return Err(refuse("the chunk's CarvingMasks are not a compound")),
    };
    for (name, mask) in masks.iter_mut() {
        let Tag::ByteArray(bytes) = mask else {
            return Err(refuse(format!(
                "the chunk's carving mask {name} is not a byte array"
            )));
        };
        // `BitSet.valueOf(bytes).toLongArray()`: little-endian, trailing zero words dropped.
        let mut words = bytes
            .chunks(8)
            .map(|chunk| {
                let mut word = [0u8; 8];
                for (slot, byte) in word.iter_mut().zip(chunk) {
                    *slot = byte.cast_unsigned();
                }
                i64::from_le_bytes(word)
            })
            .collect::<Vec<_>>();
        while words.last() == Some(&0) {
            words.pop();
        }
        let length = section_count.saturating_mul(64);
        room.take(length, size_of::<i64>())?;
        let mut new = vec![0i64; length];
        let from = below.saturating_mul(64);
        let target = new
            .get_mut(from..from.saturating_add(words.len()))
            .ok_or_else(|| refuse(format!("the chunk's carving mask {name} is too long")))?;
        target.copy_from_slice(&words);
        *mask = Tag::LongArray(new);
    }
    level.insert("CarvingMasks", masks);
    Ok(())
}

/// `updateHeightmaps`: every height of the aligned 9-bit heightmaps 64 higher (0 stays).
fn move_heightmaps(level: &mut Compound) -> Fix {
    let Some(Tag::Compound(heightmaps)) = level.get_mut("Heightmaps") else {
        return Ok(());
    };
    for name in HEIGHTMAP_TYPES {
        let Some(heightmap) = heightmaps.get_mut(name) else {
            continue;
        };
        let Tag::LongArray(values) = heightmap else {
            return Err(refuse(format!(
                "the chunk's heightmap {name} is not a long array"
            )));
        };
        for value in values.iter_mut() {
            let mut new = 0i64;
            for bit in (0..=55).step_by(9) {
                let old = *value >> bit & 511;
                let height = if old == 0 { 0 } else { (old + 64).min(511) };
                new |= height << bit;
            }
            *value = new;
        }
    }
    Ok(())
}

/// `addPaddingEntries`: a list of 16 per-section lists gets 4 empty lists below and above;
/// a missing one becomes 8 empty lists.
fn pad_entries(level: &mut Compound, key: &str) -> Fix {
    let mut entries = match level.remove(key) {
        None => Vec::new(),
        Some(Tag::List(List(entries))) => entries,
        Some(_) => return Err(refuse(format!("the chunk's {key} is not a list"))),
    };
    if entries.len() != 24 {
        let empty = || Tag::List(List::new());
        entries.splice(0..0, (0..4).map(|_| empty()));
        entries.extend((0..4).map(|_| empty()));
    }
    level.insert(key, list_of(entries));
    Ok(())
}

/// `shiftUpgradeData`: the section indices of `UpgradeData.Indices` 4 higher.
fn shift_upgrade_data(level: &mut Compound) -> Fix {
    let Some(Tag::Compound(upgrade)) = level.get_mut("UpgradeData") else {
        return Ok(());
    };
    let Some(indices) = upgrade.remove("Indices") else {
        return Ok(());
    };
    let Tag::Compound(indices) = indices else {
        return Err(refuse("the chunk's UpgradeData.Indices are not a compound"));
    };
    let mut shifted = Compound::new();
    for (index, data) in indices.into_entries() {
        let Ok(i) = index.parse::<i32>() else {
            return Err(refuse(format!(
                "the chunk's UpgradeData has the section index {index:?}"
            )));
        };
        shifted.insert(i.wrapping_add(4).to_string(), data);
    }
    upgrade.insert("Indices", shifted);
    Ok(())
}

/// The blending of old noise chunks with new terrain: `blending_data`, and for chunks with
/// bedrock at y 0 `below_zero_retrogen` (the chunk regenerates below 0).
fn blending(level: &mut Compound, bedrock_section: Option<&Tag>) {
    let Some(status) = level.get("Status").cloned() else {
        return;
    };
    let last_status = status.as_str().unwrap_or("");
    if last_status == "empty" {
        return;
    }
    let mut blending = Compound::new();
    blending.insert("old_noise", STATUS_IS_OR_AFTER_NOISE.contains(&last_status));
    level.insert("blending_data", blending);
    let Some(Tag::Compound(states)) = bedrock_section else {
        return;
    };
    let container = Container::of(states);
    let mut missing_bedrock = [0u64; 4];
    let mut has_any_bedrock = last_status == "noise";
    for z in 0..16 {
        for x in 0..16 {
            let name = container
                .get(x, 0, z)
                .and_then(Tag::as_compound)
                .map(|state| get_str(state, "Name").unwrap_or(""));
            if name == Some("minecraft:air") {
                let bit = z * 16 + x;
                if let Some(word) = missing_bedrock.get_mut(bit / 64) {
                    *word |= 1 << (bit % 64);
                }
            }
            has_any_bedrock |= name == Some("minecraft:bedrock");
        }
    }
    let all_missing = missing_bedrock.iter().all(|&w| w == u64::MAX);
    if has_any_bedrock && !all_missing {
        let target = if last_status == "full" {
            Tag::String("heightmaps".to_owned())
        } else {
            status
        };
        let mut words = missing_bedrock.map(u64::cast_signed).to_vec();
        while words.last() == Some(&0) {
            words.pop();
        }
        let mut retrogen = Compound::new();
        retrogen.insert("target_status", target);
        retrogen.insert("missing_bedrock", words);
        level.insert("below_zero_retrogen", retrogen);
        level.insert("Status", "empty");
    }
    level.insert("isLightOn", false);
}
