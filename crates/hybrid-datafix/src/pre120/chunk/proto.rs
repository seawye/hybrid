//! The chunk steps of 1.13 to 1.16 on the `Level` compound: proto chunks (1466), heightmap
//! names (1484), statuses (1905, 1911), 3D biomes (2202) and the aligned bit storage (2527).

use hybrid_nbt::{Compound, List, Tag};

use super::{Refusal, ceil_log2, refuse};
use crate::pre120::{Fix, Room};
use crate::{bool_or, compound_mut, get_str, int_or, list_mut, number};

/// `ChunkToProtochunkFix` (1466): the status from the population flags, biomes as ints, block
/// ticks as packed positions per section.
pub(super) fn to_proto_chunk(level: &mut Compound) -> Fix {
    let terrain_populated = bool_or(level.get("TerrainPopulated"), false);
    let light_populated = level.get("LightPopulated").and_then(number).is_none()
        || bool_or(level.get("LightPopulated"), false);
    let status = match (terrain_populated, light_populated) {
        (true, true) => "mobs_spawned",
        (true, false) => "decorated",
        (false, _) => "carved",
    };
    repack_biomes(level)?;
    repack_ticks(level)?;
    level.insert("Status", status);
    level.insert("hasLegacyStructureData", true);
    Ok(())
}

/// `ChunkToProtochunkFix.repackBiomes`: 256 unsigned bytes as ints (missing ones 0).
fn repack_biomes(level: &mut Compound) -> Fix {
    let bytes: Vec<u8> = match level.get("Biomes") {
        None => return Ok(()),
        Some(Tag::ByteArray(bytes)) => bytes.iter().map(|b| b.cast_unsigned()).collect(),
        Some(Tag::IntArray(ints)) => ints.iter().map(|&v| v.to_le_bytes()[0]).collect(),
        Some(_) => return Err(refuse("the chunk's Biomes are not a byte array")),
    };
    let biomes = (0..256)
        .map(|i| bytes.get(i).map_or(0, |&b| i32::from(b)))
        .collect::<Vec<i32>>();
    level.insert("Biomes", biomes);
    Ok(())
}

/// `ChunkToProtochunkFix.repackTicks`: `TileTicks` become `ToBeTicked`, 16 lists of positions
/// packed into shorts.
fn repack_ticks(level: &mut Compound) -> Fix {
    let ticks = match level.get("TileTicks") {
        None => return Ok(()),
        Some(Tag::List(ticks)) => &ticks.0,
        Some(_) => return Err(refuse("the chunk's TileTicks are not a list")),
    };
    let mut sections: Vec<Vec<Tag>> = vec![Vec::new(); 16];
    for tick in ticks {
        let Tag::Compound(tick) = tick else {
            return Err(refuse("a block tick of the chunk is not a compound"));
        };
        let x = int_or(tick.get("x"), 0);
        let y = int_or(tick.get("y"), 0);
        let z = int_or(tick.get("z"), 0);
        let section = usize::try_from(y >> 4)
            .ok()
            .and_then(|i| sections.get_mut(i))
            .ok_or_else(|| refuse(format!("a block tick of the chunk is at y {y}")))?;
        #[allow(clippy::cast_possible_truncation, reason = "Java's `(short)` cast")]
        let packed = (x & 15 | (y & 15) << 4 | (z & 15) << 8) as i16;
        section.push(Tag::Short(packed));
    }
    level.remove("TileTicks");
    let lists = sections
        .into_iter()
        .map(|s| Tag::List(List(s)))
        .collect::<Vec<_>>();
    level.insert("ToBeTicked", List(lists));
    Ok(())
}

/// `HeightmapRenamingFix` (1484).
pub(super) fn heightmap_renames(level: &mut Compound, room: &mut Room) -> Fix {
    let Some(heightmaps) = compound_mut(level, "Heightmaps") else {
        return Ok(());
    };
    for (from, to) in [
        ("LIQUID", &["WORLD_SURFACE_WG"][..]),
        ("SOLID", &["OCEAN_FLOOR_WG", "OCEAN_FLOOR"][..]),
        ("LIGHT", &["LIGHT_BLOCKING"][..]),
        (
            "RAIN",
            &["MOTION_BLOCKING", "MOTION_BLOCKING_NO_LEAVES"][..],
        ),
    ] {
        if let Some(value) = heightmaps.remove(from) {
            for name in to {
                room.take_copy(&value)?;
                heightmaps.insert(*name, value.clone());
            }
        }
    }
    Ok(())
}

/// `ChunkStatusFix` (1905).
pub(super) fn status_postprocessed(level: &mut Compound) {
    if get_str(level, "Status") == Some("postprocessed") {
        level.insert("Status", "fullchunk");
    }
}

/// `ChunkStatusFix2` (1911): the statuses of 1.14; unknown ones become `empty`.
pub(super) fn status_renames(level: &mut Compound) {
    let status = get_str(level, "Status").unwrap_or("empty");
    let new = match status {
        "structure_references" | "biomes" => "empty",
        "base" => "surface",
        "carved" => "carvers",
        "liquid_carved" => "liquid_carvers",
        "decorated" => "features",
        "lighted" => "light",
        "mobs_spawned" => "spawn",
        "finalized" => "heightmaps",
        "fullchunk" => "full",
        _ => "empty",
    };
    if status != new {
        level.insert("Status", new);
    }
}

/// `ChunkBiomeFix` (2202): 256 column biomes to 1024 biomes of 4×4×4 cells, every layer the
/// same.
pub(super) fn biomes_3d(level: &mut Compound) {
    let Some(Tag::IntArray(old)) = level.get("Biomes") else {
        return;
    };
    if old.len() != 256 {
        return;
    }
    let mut layer = [0i32; 16];
    for z in 0..4 {
        for x in 0..4 {
            let index = (((z << 2) + 2) << 4) | ((x << 2) + 2);
            layer[(z << 2) | x] = old.get(index).copied().unwrap_or(0);
        }
    }
    let biomes = layer.repeat(64);
    level.insert("Biomes", biomes);
}

/// `BitStorageAlignFix` (2527): block states whose bits do not divide 64 and the heightmaps
/// (9 bits) no longer span two longs.
pub(super) fn bit_storage_align(level: &mut Compound, room: &mut Room) -> Fix {
    for section in list_mut(level, "Sections").into_iter().flatten() {
        let Tag::Compound(section) = section else {
            continue;
        };
        let bits = match section.get("Palette") {
            Some(Tag::List(palette)) => ceil_log2(palette.0.len()).max(4),
            _ => continue,
        };
        if bits.is_power_of_two() {
            continue;
        }
        match section.get_mut("BlockStates") {
            None => {}
            Some(Tag::LongArray(states)) => *states = add_padding(4096, bits, states, room)?,
            Some(_) => {
                return Err(refuse(
                    "the BlockStates of a chunk section are not a long array",
                ));
            }
        }
    }
    if let Some(heightmaps) = compound_mut(level, "Heightmaps") {
        for (name, heightmap) in heightmaps.iter_mut() {
            let Tag::LongArray(values) = heightmap else {
                return Err(refuse(format!(
                    "the chunk's heightmap {name} is not a long array"
                )));
            };
            *values = add_padding(256, 9, values, room)?;
        }
    }
    Ok(())
}

/// `BitStorageAlignFix.addPadding`: `size` values of `bits` packed across longs, repacked so
/// that no value spans two longs.
fn add_padding(size: usize, bits: u32, data: &[i64], room: &mut Room) -> Result<Vec<i64>, Refusal> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    let bits_n = bits as usize;
    let word = |i: usize| data.get(i).map_or(0, |v| v.cast_unsigned());
    let mask = 1u64.checked_shl(bits).unwrap_or(0).wrapping_sub(1);
    let per_long = 64usize.checked_div(bits_n).unwrap_or(1).max(1);
    let length = size.div_ceil(per_long);
    room.take(length.saturating_sub(data.len()), size_of::<i64>())?;
    let mut result = vec![0i64; length];
    let mut output_index = 0usize;
    let mut output_start = 0u32;
    let mut output = 0u64;
    let mut current_index = 0;
    let mut current = word(0);
    let mut next = word(1);
    for index in 0..size {
        let position = index.saturating_mul(bits_n);
        let start_data = position >> 6;
        let end_data = position.saturating_add(bits_n).saturating_sub(1) >> 6;
        let start_bit = u32::try_from(position & 63).unwrap_or(0);
        if start_data != current_index {
            current = next;
            next = word(start_data.saturating_add(1));
            current_index = start_data;
        }
        let value = if start_data == end_data {
            current >> start_bit & mask
        } else {
            (current >> start_bit | next << 64u32.saturating_sub(start_bit)) & mask
        };
        let output_end = output_start.saturating_add(bits);
        if output_end >= 64 {
            if let Some(slot) = result.get_mut(output_index) {
                *slot = output.cast_signed();
            }
            output_index = output_index.saturating_add(1);
            output = value;
            output_start = bits;
        } else {
            output |= value << output_start;
            output_start = output_end;
        }
    }
    if output != 0
        && let Some(slot) = result.get_mut(output_index)
    {
        *slot = output.cast_signed();
    }
    Ok(result)
}
