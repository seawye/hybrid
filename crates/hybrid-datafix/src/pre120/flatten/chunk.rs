//! `ChunkPalettedStorageFix` (`1451_1`): the numeric block ids and metadata of the sections of a
//! 1.12 chunk become palettes of block states with Vanilla's packing of 1.13, the states that
//! 1.12 kept in block entities or derived from neighbours are looked up, and the positions the
//! game has to update when it loads the chunk are recorded in `UpgradeData`.

use std::borrow::Cow;
use std::collections::HashMap;

use hybrid_nbt::{Compound, List, Tag};

use super::super::block::ensure_namespaced;
use super::super::{Fix, Refusal, tables};
use super::states::{self, State, UPPER_PLANTS};
use super::{pack, side_mask};
use crate::{bool_or, get_str, int_or};

/// `MappingConstants.FIX`: block ids whose states the fix looks at again after reading all
/// sections.
const FIX: &[u8] = &[
    2, 3, 110, 140, 144, 25, 86, 26, 176, 177, 175, 64, 71, 193, 194, 195, 196, 197,
];

/// `MappingConstants.VIRTUAL`: block ids whose states depend on neighbours; the game updates
/// them when it loads the chunk.
const VIRTUAL: &[u8] = &[
    54, 146, 25, 26, 51, 53, 67, 108, 109, 114, 128, 134, 135, 136, 156, 163, 164, 180, 203, 55,
    85, 113, 188, 189, 190, 191, 192, 93, 94, 101, 102, 160, 106, 107, 183, 184, 185, 186, 187,
    132, 139, 199,
];

/// `ChunkPalettedStorageFix.Section`.
struct Section {
    /// The section's tag as read.
    tag: Compound,
    y: i32,
    /// The palette by id, also the order of `seen` and of the written `Palette`.
    palette: Vec<State>,
    ids: HashMap<State, u32>,
    buffer: Vec<u32>,
    /// Positions by block id, block ids in the order they first occur.
    to_fix: Vec<(u8, Vec<u16>)>,
    update: Vec<i32>,
}

impl Section {
    /// `Section.getBlock`.
    fn block(&self, pos: usize) -> State {
        self.buffer
            .get(pos)
            .and_then(|&id| self.palette.get(id as usize))
            .copied()
            .unwrap_or(State::Air)
    }

    /// `Section.setBlock`.
    fn set_block(&mut self, pos: usize, state: State) {
        let next = u32::try_from(self.palette.len()).unwrap_or(u32::MAX);
        let id = *self.ids.entry(state).or_insert_with(|| {
            self.palette.push(state);
            next
        });
        if let Some(slot) = self.buffer.get_mut(pos) {
            *slot = id;
        }
    }
}

/// Where a refusal is: the chunk position.
#[derive(Clone, Copy)]
struct At {
    x: i32,
    z: i32,
}

impl At {
    /// The block position of the chunk position key `pos` (`y << 8 | z << 4 | x`).
    fn position(self, pos: i32) -> String {
        format!(
            "({}, {}, {})",
            self.x.wrapping_mul(16).wrapping_add(pos & 15),
            pos >> 8,
            self.z.wrapping_mul(16).wrapping_add(pos >> 4 & 15)
        )
    }

    fn refuse(self, what: &str) -> Refusal {
        Refusal(format!(
            "chunk [{}, {}] of Minecraft 1.12: {what}",
            self.x, self.z
        ))
    }
}

/// A nibble array (`DataLayer`) of a section: missing for `Add` is zeros.
fn nibbles(section: &Compound, key: &str, y: i32, at: At) -> Result<Option<Vec<i8>>, Refusal> {
    match section.get(key) {
        None => Ok(None),
        Some(Tag::ByteArray(data)) if data.len() == 2048 => Ok(Some(data.clone())),
        Some(_) => Err(at.refuse(&format!(
            "section {y}: `{key}` is not an array of 2048 bytes"
        ))),
    }
}

fn nibble(data: &[i8], pos: usize) -> i32 {
    let byte = data.get(pos >> 1).map_or(0, |&b| i32::from(b));
    if pos & 1 == 0 {
        byte & 15
    } else {
        byte >> 4 & 15
    }
}

/// `Section.<init>` and `Section.upgrade`: the section's blocks into the palette, the block ids
/// to look at again, the positions to update and the sides of the chunk to update.
fn read_section(section: &Compound, sides: &mut i32, at: At) -> Result<Section, Refusal> {
    let y = match section.get("Y") {
        Some(tag @ (Tag::Byte(_) | Tag::Short(_) | Tag::Int(_) | Tag::Long(_))) => {
            int_or(Some(tag), 0)
        }
        _ => return Err(at.refuse("a section without `Y`")),
    };
    if !(0..16).contains(&y) {
        return Err(at.refuse(&format!("section {y} is not between 0 and 15")));
    }
    let blocks = match section.get("Blocks") {
        Some(Tag::ByteArray(blocks)) if blocks.len() == 4096 => blocks,
        _ => {
            return Err(at.refuse(&format!(
                "section {y}: `Blocks` is not an array of 4096 bytes"
            )));
        }
    };
    let data = nibbles(section, "Data", y, at)?
        .ok_or_else(|| at.refuse(&format!("section {y} has no `Data`")))?;
    let add = nibbles(section, "Add", y, at)?;
    let mut s = Section {
        tag: section.clone(),
        y,
        palette: vec![State::Air],
        ids: HashMap::from([(State::Air, 0)]),
        buffer: vec![0; 4096],
        to_fix: Vec::new(),
        update: Vec::new(),
    };
    for (idx, &block) in blocks.iter().enumerate() {
        let (xx, zz) = (idx & 15, idx >> 4 & 15);
        let position = || at.position(y << 12 | idx as i32);
        let high = add.as_deref().map_or(0, |a| nibble(a, idx));
        let block_id = i32::from(block) & 255;
        if high != 0 {
            return Err(at.refuse(&format!(
                "block id {} at {}: `Add` gives ids Minecraft 1.12 does not have (a modded world?)",
                high << 8 | block_id,
                position()
            )));
        }
        let id = u16::try_from(block_id << 4 | nibble(&data, idx)).unwrap_or(0);
        let Some(state) = tables::legacy_state_index(id) else {
            return Err(at.refuse(&format!(
                "block id {block_id} at {} is not a block of Minecraft 1.12 (a modded world?)",
                position()
            )));
        };
        let block_id = u8::try_from(block_id).unwrap_or(0);
        if FIX.contains(&block_id) {
            let pos = u16::try_from(idx).unwrap_or(0);
            match s.to_fix.iter_mut().find(|(b, _)| *b == block_id) {
                Some((_, list)) => list.push(pos),
                None => s.to_fix.push((block_id, vec![pos])),
            }
        }
        if VIRTUAL.contains(&block_id) {
            let side = side_mask(xx, zz);
            if side == 0 {
                s.update.push(idx as i32);
            } else {
                *sides |= side;
            }
        }
        s.set_block(idx, State::Table(state));
    }
    Ok(s)
}

/// `UpgradeChunk`: the sections by `Y` and the block entities by position.
struct Chunk {
    sections: [Option<Section>; 16],
    /// Block entities by position key, in the order of the list; `None` once removed.
    block_entities: Vec<(i32, Option<Tag>)>,
    by_pos: HashMap<i32, usize>,
}

impl Chunk {
    fn section(&self, pos: i32) -> Option<&Section> {
        usize::try_from(pos >> 12)
            .ok()
            .and_then(|y| self.sections.get(y))
            .and_then(Option::as_ref)
    }

    /// `UpgradeChunk.getBlock`.
    fn block(&self, pos: i32) -> State {
        if !(0..=65535).contains(&pos) {
            return State::Air;
        }
        self.section(pos)
            .map_or(State::Air, |s| s.block((pos & 4095) as usize))
    }

    /// `UpgradeChunk.setBlock`.
    fn set_block(&mut self, pos: i32, state: State) {
        if !(0..=65535).contains(&pos) {
            return;
        }
        if let Some(Some(section)) = usize::try_from(pos >> 12)
            .ok()
            .and_then(|y| self.sections.get_mut(y))
        {
            section.set_block((pos & 4095) as usize, state);
        }
    }

    fn block_entity(&self, pos: i32) -> Option<&Compound> {
        let i = *self.by_pos.get(&pos)?;
        match self.block_entities.get(i)? {
            (_, Some(Tag::Compound(c))) => Some(c),
            // Vanilla reads the fields of anything else as missing.
            (_, Some(_)) => Some(EMPTY),
            (_, None) => None,
        }
    }

    fn remove_block_entity(&mut self, pos: i32) -> Option<Compound> {
        let i = self.by_pos.remove(&pos)?;
        match self.block_entities.get_mut(i)?.1.take()? {
            Tag::Compound(c) => Some(c),
            _ => Some(Compound::new()),
        }
    }
}

static EMPTY: &Compound = &Compound::new();

/// `ChunkPalettedStorageFix` on the chunk's `Level` compound.
pub(super) fn level(level: &mut Compound) -> Fix {
    let at = At {
        x: int_or(level.get("xPos"), 0),
        z: int_or(level.get("zPos"), 0),
    };
    let Some(Tag::List(List(sections))) = level.get("Sections") else {
        return Err(at.refuse("the chunk has no list of sections"));
    };
    let mut chunk = Chunk {
        sections: Default::default(),
        block_entities: Vec::new(),
        by_pos: HashMap::new(),
    };
    match level.get("TileEntities") {
        None => {}
        Some(Tag::List(List(entities))) => {
            for entity in entities {
                let c = entity.as_compound().unwrap_or(EMPTY);
                let x = int_or(c.get("x"), 0).wrapping_sub(at.x.wrapping_shl(4)) & 15;
                let y = int_or(c.get("y"), 0);
                let z = int_or(c.get("z"), 0).wrapping_sub(at.z.wrapping_shl(4)) & 15;
                let key = y.wrapping_shl(8) | z << 4 | x;
                // A second block entity at a position replaces the first in its place.
                if let Some(&i) = chunk.by_pos.get(&key) {
                    chunk.block_entities[i].1 = Some(entity.clone());
                } else {
                    chunk.by_pos.insert(key, chunk.block_entities.len());
                    chunk.block_entities.push((key, Some(entity.clone())));
                }
            }
        }
        Some(_) => return Err(at.refuse("`TileEntities` is not a list")),
    }
    let converted_from_alpha = bool_or(level.get("convertedFromAlphaFormat"), false);
    let mut sides = 0;
    for section in sections {
        let Tag::Compound(section) = section else {
            return Err(at.refuse("a section is not a compound"));
        };
        let s = read_section(section, &mut sides, at)?;
        let slot = &mut chunk.sections[s.y as usize];
        if slot.is_some() {
            return Err(at.refuse(&format!("two sections with Y {}", s.y)));
        }
        *slot = Some(s);
    }
    for y in 0..16 {
        let to_fix = match &mut chunk.sections[y] {
            Some(s) => std::mem::take(&mut s.to_fix),
            None => continue,
        };
        let dy = (y as i32) << 12;
        for (block, positions) in to_fix {
            for pos in positions {
                fix_block(
                    &mut chunk,
                    block,
                    dy | i32::from(pos),
                    converted_from_alpha,
                    at,
                )?;
            }
        }
    }
    orphans(&chunk, at)?;
    write(level, chunk, sides);
    Ok(())
}

/// Refuses block entities of flower pots and note blocks that stay because their block is
/// something else: the schema of `1451_5` has no such block entities, and Vanilla fails on the
/// whole chunk.
fn orphans(chunk: &Chunk, at: At) -> Fix {
    for (pos, entity) in &chunk.block_entities {
        let id = entity
            .as_ref()
            .and_then(Tag::as_compound)
            .and_then(|c| get_str(c, "id"))
            .map(ensure_namespaced);
        if let Some(id) = id
            && (id == "minecraft:flower_pot" || id == "minecraft:noteblock")
        {
            return Err(at.refuse(&format!(
                "block entity {id} at {} without its block",
                at.position(*pos)
            )));
        }
    }
    Ok(())
}

/// The position one block up or down (`UpgradeChunk.relative` on the Y axis), -1 outside.
fn vertical(pos: i32, step: i32) -> i32 {
    let y = (pos >> 8) + step;
    if (0..=255).contains(&y) {
        pos & 0xFF | y << 8
    } else {
        -1
    }
}

/// The cases of `UpgradeChunk.<init>` for a position of a block id of [`FIX`].
fn fix_block(chunk: &mut Chunk, block: u8, pos: i32, alpha: bool, at: At) -> Fix {
    let state = chunk.block(pos);
    let snowy_above = |chunk: &Chunk| {
        let above = chunk.block(vertical(pos, 1)).name();
        above == "minecraft:snow" || above == "minecraft:snow_layer"
    };
    match block {
        2 if state.name() == "minecraft:grass_block" && snowy_above(chunk) => {
            chunk.set_block(pos, State::SnowyGrass);
        }
        3 if state.name() == "minecraft:podzol" && snowy_above(chunk) => {
            chunk.set_block(pos, State::SnowyPodzol);
        }
        110 if state.name() == "minecraft:mycelium" && snowy_above(chunk) => {
            chunk.set_block(pos, State::SnowyMycelium);
        }
        25 => {
            if let Some(entity) = chunk.remove_block_entity(pos) {
                let powered = bool_or(entity.get("powered"), false);
                let note = int_or(entity.get("note"), 0);
                chunk.set_block(pos, states::note_block(powered, note));
            }
        }
        26 => {
            if let Some(entity) = chunk.block_entity(pos) {
                let color = int_or(entity.get("color"), 0);
                let bed = states::bed(
                    &state.property("facing"),
                    &state.property("occupied"),
                    &state.property("part"),
                    color,
                );
                if let Some(bed) = bed {
                    chunk.set_block(pos, bed);
                }
            }
        }
        64 | 71 | 193..=197 => door(chunk, pos, state, alpha, at)?,
        86 if state.name() == "minecraft:carved_pumpkin" => {
            let below = chunk.block(vertical(pos, -1)).name();
            if below == "minecraft:grass_block" || below == "minecraft:dirt" {
                chunk.set_block(pos, State::Pumpkin);
            }
        }
        140 => {
            if let Some(entity) = chunk.remove_block_entity(pos) {
                // `Item` is an `ITEM_NAME` (or a number): namespaced when the record is read.
                let item = get_str(&entity, "Item").map_or(Cow::Borrowed(""), ensure_namespaced);
                let key = format!("{item}{}", int_or(entity.get("Data"), 0));
                chunk.set_block(pos, states::flower_pot(&key));
            }
        }
        144 => {
            if let Some(entity) = chunk.block_entity(pos) {
                let kind = int_or(entity.get("SkullType"), 0);
                let facing = state.property("facing");
                let key = if facing == "up" || facing == "down" {
                    format!("{kind}{}", int_or(entity.get("Rot"), 0))
                } else {
                    format!("{kind}{facing}")
                };
                chunk.set_block(pos, states::skull(&key));
            }
        }
        175 if state.property("half") == "upper" => {
            let below = chunk.block(vertical(pos, -1)).name();
            if let Some(i) = UPPER_PLANTS.iter().position(|p| *p == below) {
                chunk.set_block(pos, State::UpperPlant(u8::try_from(i).unwrap_or(0)));
            }
        }
        176 | 177 => {
            if let Some(entity) = chunk.block_entity(pos) {
                let base = int_or(entity.get("Base"), 0);
                let key = state.property(if block == 176 { "rotation" } else { "facing" });
                if let Some(banner) = states::banner(&key, base) {
                    chunk.set_block(pos, banner);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// The doors: both halves from the facing and opening of the lower and the hinge and power of
/// the upper half (from a chunk converted from the alpha format: left, unpowered).
fn door(chunk: &mut Chunk, pos: i32, lower: State, alpha: bool, at: At) -> Fix {
    let name = lower.name();
    if !name.ends_with("_door") || lower.property("half") != "lower" {
        return Ok(());
    }
    let above = vertical(pos, 1);
    let upper = chunk.block(above);
    if name != upper.name() {
        return Ok(());
    }
    let facing = lower.property("facing");
    let open = lower.property("open");
    let (hinge, powered) = if alpha {
        ("left".into(), "false".into())
    } else {
        (upper.property("hinge"), upper.property("powered"))
    };
    let state = |upper| states::door(&name, &facing, upper, &hinge, &open, &powered);
    let (Some(lower_state), Some(upper_state)) = (state(false), state(true)) else {
        // Vanilla fails on the missing entry.
        return Err(at.refuse(&format!("door {name} at {} has no state", at.position(pos))));
    };
    chunk.set_block(pos, lower_state);
    chunk.set_block(above, upper_state);
    Ok(())
}

/// `UpgradeChunk.write` and `Section.write`.
fn write(level: &mut Compound, chunk: Chunk, sides: i32) {
    let entities: Vec<Tag> = chunk
        .block_entities
        .into_iter()
        .filter_map(|(_, e)| e)
        .collect();
    if entities.is_empty() {
        level.remove("TileEntities");
    } else {
        level.insert("TileEntities", Tag::List(List(entities)));
    }
    let mut indices = Compound::new();
    let mut written = Vec::new();
    for section in chunk.sections.into_iter().flatten() {
        let mut tag = section.tag;
        let palette: Vec<Tag> = section
            .palette
            .iter()
            .map(|&state| {
                if state.name() == "%%FILTER_ME%%" {
                    Tag::Compound(State::Air.tag())
                } else {
                    Tag::Compound(state.tag())
                }
            })
            .collect();
        let bits = ceil_log2(section.palette.len()).max(4);
        tag.insert("Palette", Tag::List(List(palette)));
        tag.insert("BlockStates", Tag::LongArray(pack(&section.buffer, bits)));
        tag.remove("Blocks");
        tag.remove("Data");
        tag.remove("Add");
        written.push(Tag::Compound(tag));
        indices.insert(section.y.to_string(), Tag::IntArray(section.update));
    }
    let mut upgrade = Compound::new();
    upgrade.insert("Sides", Tag::Byte(sides as i8));
    upgrade.insert("Indices", indices);
    level.insert("UpgradeData", upgrade);
    level.insert("Sections", Tag::List(List(written)));
}

/// `DataFixUtils.ceillog2`.
pub(super) fn ceil_log2(n: usize) -> u32 {
    n.max(1).next_power_of_two().trailing_zeros()
}
