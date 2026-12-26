//! The tick lists of 1.18: proto chunk positions become ticks with names (2841), ticks saved in
//! the wrong chunk are handed to the neighbours (2843).

use std::collections::HashMap;

use hybrid_nbt::{Compound, List, Tag};

use super::{Container, refuse};
use crate::pre120::{Fix, Refusal, Room};
use crate::{bool_or, compound_mut, get_str, int_or, list, list_of, rename};

/// Blocks that hold water whatever their properties say.
const ALWAYS_WATERLOGGED: [&str; 5] = [
    "minecraft:bubble_column",
    "minecraft:kelp",
    "minecraft:kelp_plant",
    "minecraft:seagrass",
    "minecraft:tall_seagrass",
];

/// `ChunkProtoTickListFix` (2841) on the `Level` compound: `LiquidTicks` renamed, `yPos` set to
/// the lowest section with biomes, and the packed positions of proto chunks (`ToBeTicked`,
/// `LiquidsToBeTicked`) turned into ticks named after the block at the position.
pub(super) fn proto_tick_lists(level: &mut Compound, room: &mut Room) -> Fix {
    rename(level, "LiquidTicks", "fluid_ticks");
    let mut lowest_y = 0;
    let mut containers = HashMap::new();
    for section in list(level, "Sections") {
        let Tag::Compound(section) = section else {
            continue;
        };
        let y = int_or(section.get("Y"), i32::MAX);
        if y == i32::MAX {
            continue;
        }
        if section.get("biomes").is_some() {
            lowest_y = lowest_y.min(y);
        }
        if let Some(Tag::Compound(states)) = section.get("block_states") {
            containers.insert(y, Container::of(states));
        }
    }
    #[allow(clippy::cast_possible_truncation, reason = "Java's `byteValue`")]
    let min_y = lowest_y as i8;
    if level.get("yPos").is_some() {
        level.insert("yPos", min_y);
    }
    if level.get("TileTicks").is_some() || level.get("fluid_ticks").is_some() {
        return Ok(());
    }
    let chunk_x = int_or(level.get("xPos"), 0);
    let chunk_z = int_or(level.get("zPos"), 0);
    let at = (i32::from(min_y), chunk_x, chunk_z);
    let fluid_ticks = tick_list(level, &containers, at, "LiquidsToBeTicked", room, liquid)?;
    let block_ticks = tick_list(level, &containers, at, "ToBeTicked", room, |state| {
        state
            .and_then(Tag::as_compound)
            .map_or("minecraft:air", |s| {
                get_str(s, "Name").unwrap_or("minecraft:air")
            })
            .to_owned()
    })?;
    level.insert("TileTicks", list_of(block_ticks));
    level.remove("ToBeTicked");
    level.remove("LiquidsToBeTicked");
    level.insert("fluid_ticks", list_of(fluid_ticks));
    Ok(())
}

/// `makeTickList`: the ticks of the per-section position lists `key` (positions `<= 0` are
/// skipped like Vanilla skips them).
fn tick_list(
    level: &Compound,
    containers: &HashMap<i32, Container>,
    (min_y, chunk_x, chunk_z): (i32, i32, i32),
    key: &str,
    room: &mut Room,
    name: impl Fn(Option<&Tag>) -> String,
) -> Result<Vec<Tag>, Refusal> {
    let mut ticks = Vec::new();
    for (section_y, positions) in (min_y..).zip(list(level, key)) {
        let Tag::List(positions) = positions else {
            continue;
        };
        let container = containers.get(&section_y);
        for position in &positions.0 {
            #[allow(clippy::cast_possible_truncation, reason = "Java's `shortValue`")]
            let pos = if crate::number(position).is_some() {
                i32::from(int_or(Some(position), -1) as i16)
            } else {
                -1
            };
            if pos <= 0 {
                continue;
            }
            let x = pos & 15;
            let y = pos >> 4 & 15;
            let z = pos >> 8 & 15;
            let state = container.and_then(|c| c.get(index(x), index(y), index(z)));
            let mut tick = Compound::new();
            tick.insert("i", name(state));
            tick.insert("x", chunk_x.wrapping_mul(16).wrapping_add(x));
            tick.insert("y", section_y.wrapping_mul(16).wrapping_add(y));
            tick.insert("z", chunk_z.wrapping_mul(16).wrapping_add(z));
            tick.insert("t", 0);
            tick.insert("p", 0);
            let tick = Tag::Compound(tick);
            room.take_copy(&tick)?;
            ticks.push(tick);
        }
    }
    Ok(ticks)
}

/// A coordinate of 0 to 15 as an index.
fn index(v: i32) -> usize {
    usize::try_from(v).unwrap_or(0)
}

/// `getLiquid`: the fluid of a block state. The properties are strings, which `asInt` and
/// `asBoolean` do not read: every water is a source and only the always waterlogged blocks
/// count as waterlogged, as in Vanilla.
fn liquid(state: Option<&Tag>) -> String {
    let Some(state) = state else {
        return "minecraft:empty".to_owned();
    };
    let state = state.as_compound();
    let block = state.and_then(|s| get_str(s, "Name")).unwrap_or("");
    let property = |name: &str| {
        state
            .and_then(|s| s.get("Properties"))
            .and_then(Tag::as_compound)
            .and_then(|p| p.get(name))
    };
    let fluid = match block {
        "minecraft:water" if int_or(property("level"), 0) == 0 => "minecraft:water",
        "minecraft:water" => "minecraft:flowing_water",
        "minecraft:lava" if int_or(property("level"), 0) == 0 => "minecraft:lava",
        "minecraft:lava" => "minecraft:flowing_lava",
        _ if ALWAYS_WATERLOGGED.contains(&block) || bool_or(property("waterlogged"), false) => {
            "minecraft:water"
        }
        _ => "minecraft:empty",
    };
    fluid.to_owned()
}

/// `OverreachingTickFix` (2843): copies of the block and fluid ticks that lie in a neighbouring
/// chunk go into `UpgradeData` (`neighbor_block_ticks`, `neighbor_fluid_ticks`).
pub(super) fn overreaching_ticks(root: &mut Compound, room: &mut Room) -> Fix {
    let chunk_x = int_or(root.get("xPos"), 0);
    let chunk_z = int_or(root.get("zPos"), 0);
    for (key, name) in [
        ("block_ticks", "neighbor_block_ticks"),
        ("fluid_ticks", "neighbor_fluid_ticks"),
    ] {
        let overreaching = list(root, key)
            .iter()
            .filter(|tick| {
                let tick = tick.as_compound();
                let x = int_or(tick.and_then(|t| t.get("x")), 0);
                let z = int_or(tick.and_then(|t| t.get("z")), 0);
                let dist_x = chunk_x.wrapping_sub(x >> 4).wrapping_abs();
                let dist_z = chunk_z.wrapping_sub(z >> 4).wrapping_abs();
                (dist_x != 0 || dist_z != 0) && dist_x <= 1 && dist_z <= 1
            })
            .map(|tick| room.take_copy(tick).map(|()| tick.clone()))
            .collect::<Result<Vec<_>, _>>()?;
        if overreaching.is_empty() {
            continue;
        }
        if root.get("UpgradeData").is_none() {
            root.insert("UpgradeData", Compound::new());
        }
        let upgrade = compound_mut(root, "UpgradeData")
            .ok_or_else(|| refuse("the chunk's UpgradeData is not a compound"))?;
        upgrade.insert(name, List(overreaching));
    }
    Ok(())
}
