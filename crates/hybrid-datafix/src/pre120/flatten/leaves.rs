//! `LeavesFix` (1496) and `TrappedChestBlockEntityFix` (1624): fixes that read the paletted
//! sections of 1.13 and 1.14 (`LeavesFix.Section`: `Palette` and `BlockStates` in the packing
//! before 1.16).

use std::collections::{HashMap, HashSet};

use hybrid_nbt::{Compound, List, Tag};

use super::super::{Fix, Refusal};
use super::chunk::ceil_log2;
use super::fastutil::IntSet;
use super::{Storage, side_mask};
use crate::{get_str, int_or};

/// `LeavesFix.LEAVES`: the leaves and their number in the state ids of the fix.
const LEAVES: [(&str, i32); 6] = [
    ("minecraft:acacia_leaves", 0),
    ("minecraft:birch_leaves", 1),
    ("minecraft:dark_oak_leaves", 2),
    ("minecraft:jungle_leaves", 3),
    ("minecraft:oak_leaves", 4),
    ("minecraft:spruce_leaves", 5),
];

/// `LeavesFix.LOGS`.
const LOGS: [&str; 18] = [
    "minecraft:acacia_bark",
    "minecraft:birch_bark",
    "minecraft:dark_oak_bark",
    "minecraft:jungle_bark",
    "minecraft:oak_bark",
    "minecraft:spruce_bark",
    "minecraft:acacia_log",
    "minecraft:birch_log",
    "minecraft:dark_oak_log",
    "minecraft:jungle_log",
    "minecraft:oak_log",
    "minecraft:spruce_log",
    "minecraft:stripped_acacia_log",
    "minecraft:stripped_birch_log",
    "minecraft:stripped_dark_oak_log",
    "minecraft:stripped_jungle_log",
    "minecraft:stripped_oak_log",
    "minecraft:stripped_spruce_log",
];

/// `LeavesFix.DIRECTIONS`.
const DIRECTIONS: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

/// `LeavesFix.Section`: the palette and, unless the section is skippable, its storage.
struct Section {
    index: i32,
    palette: Vec<Tag>,
    storage: Option<Storage>,
}

fn name_of(state: &Tag) -> &str {
    state
        .as_compound()
        .and_then(|c| get_str(c, "Name"))
        .unwrap_or("")
}

/// `state.get("Properties").get(key).asString("")`.
fn property_of<'a>(state: &'a Tag, key: &str) -> &'a str {
    state
        .as_compound()
        .and_then(|c| c.get("Properties"))
        .and_then(Tag::as_compound)
        .and_then(|p| get_str(p, key))
        .unwrap_or("")
}

impl Section {
    /// `Section.<init>` with `skippable` deciding whether the storage is read.
    fn read(
        section: &Compound,
        skippable: impl FnOnce(&mut Vec<Tag>) -> bool,
    ) -> Result<Section, Refusal> {
        let mut palette = match section.get("Palette") {
            Some(Tag::List(List(palette))) => palette.clone(),
            _ => Vec::new(),
        };
        let index = int_or(section.get("Y"), 0);
        let storage = if skippable(&mut palette) {
            None
        } else {
            let bits = ceil_log2(palette.len()).max(4);
            let data = match section.get("BlockStates") {
                Some(Tag::LongArray(data)) => data.clone(),
                _ => Vec::new(),
            };
            Some(Storage::of(data, bits).ok_or_else(|| {
                Refusal(format!(
                    "section {index}: `BlockStates` does not fit a palette of {} states",
                    palette.len()
                ))
            })?)
        };
        Ok(Section {
            index,
            palette,
            storage,
        })
    }

    fn block(&self, pos: usize) -> u32 {
        self.storage.as_ref().map_or(0, |s| s.get(pos))
    }

    /// `Section.write` into the section's tag.
    fn write(self, tag: &mut Compound) {
        if let Some(storage) = self.storage {
            tag.insert("BlockStates", Tag::LongArray(storage.data));
            tag.insert("Palette", Tag::List(List(self.palette)));
        }
    }
}

/// `LeavesFix.makeLeafTag`.
fn leaf_tag(name: &str, persistent: bool, distance: i32) -> Tag {
    let mut properties = Compound::new();
    properties.insert("persistent", if persistent { "true" } else { "false" });
    properties.insert("distance", distance.to_string());
    let mut tag = Compound::new();
    tag.insert("Properties", properties);
    tag.insert("Name", name);
    Tag::Compound(tag)
}

/// `LeavesFix.getStateId`.
fn state_id(leaf: i32, persistent: bool, distance: i32) -> i32 {
    leaf << 5 | if persistent { 16 } else { 0 } | distance
}

/// `LeavesFix.LeavesSection`.
struct LeavesSection {
    section: Section,
    leaves: HashSet<u32>,
    logs: HashSet<u32>,
    state_to_id: HashMap<i32, u32>,
}

impl LeavesSection {
    /// `LeavesSection.skippable` while reading: the leaves of the palette become distance 7.
    fn read(tag: &Compound) -> Result<LeavesSection, Refusal> {
        let mut leaves = HashSet::new();
        let mut logs = HashSet::new();
        let mut state_to_id = HashMap::new();
        let section = Section::read(tag, |palette| {
            for (i, state) in palette.iter_mut().enumerate() {
                let i = i as u32;
                let name = name_of(state).to_owned();
                if let Some(&(_, leaf)) = LEAVES.iter().find(|(n, _)| *n == name) {
                    let persistent = property_of(state, "decayable") == "false";
                    leaves.insert(i);
                    state_to_id.insert(state_id(leaf, persistent, 7), i);
                    *state = leaf_tag(&name, persistent, 7);
                }
                if LOGS.contains(&name.as_str()) {
                    logs.insert(i);
                }
            }
            leaves.is_empty() && logs.is_empty()
        })?;
        Ok(LeavesSection {
            section,
            leaves,
            logs,
            state_to_id,
        })
    }

    fn skippable(&self) -> bool {
        self.section.storage.is_none()
    }

    /// `LeavesSection.getDistance` of a leaf.
    fn distance(&self, block: u32) -> Result<i32, Refusal> {
        let state = self.section.palette.get(block as usize);
        state
            .map(|s| property_of(s, "distance"))
            .and_then(|d| d.parse().ok())
            .ok_or_else(|| Refusal(format!("leaves without a distance: {state:?}")))
    }

    /// `LeavesSection.setDistance`.
    fn set_distance(&mut self, pos: usize, block: u32, distance: i32) {
        let Some(base) = self.section.palette.get(block as usize) else {
            return;
        };
        let name = name_of(base).to_owned();
        let persistent = property_of(base, "persistent") == "true";
        let leaf = LEAVES.iter().find(|(n, _)| *n == name).map_or(0, |l| l.1);
        let id = state_id(leaf, persistent, distance);
        let palette = &mut self.section.palette;
        let leaves = &mut self.leaves;
        let id = *self.state_to_id.entry(id).or_insert_with(|| {
            let id = palette.len() as u32;
            leaves.insert(id);
            palette.push(leaf_tag(&name, persistent, distance));
            id
        });
        let Some(storage) = &mut self.section.storage else {
            return;
        };
        if (1u64 << storage.bits) <= u64::from(id) {
            let mut grown = Storage::new(storage.bits + 1);
            for i in 0..Storage::SIZE {
                grown.set(i, storage.get(i));
            }
            *storage = grown;
        }
        storage.set(pos, id);
    }
}

/// The section tags of `Sections`, `None` without a list.
fn section_tags(level: &Compound) -> Option<Vec<&Compound>> {
    match level.get("Sections") {
        Some(Tag::List(List(sections))) => {
            Some(sections.iter().filter_map(Tag::as_compound).collect())
        }
        _ => None,
    }
}

/// `LeavesFix` on the chunk's `Level` compound. Unchanged when it refuses.
pub(super) fn leaves(level: &mut Compound) -> Fix {
    let Some(tags) = section_tags(level) else {
        return Ok(());
    };
    let mut sections = Vec::with_capacity(tags.len());
    let mut by_index: HashMap<i32, usize> = HashMap::new();
    for tag in tags {
        let section = LeavesSection::read(tag)?;
        let y = section.section.index;
        if by_index.insert(y, sections.len()).is_some() {
            return Err(Refusal(format!("two sections with Y {y}")));
        }
        if !section.skippable() && !(0..16).contains(&y) {
            return Err(Refusal(format!("section {y} is not between 0 and 15")));
        }
        sections.push(section);
    }
    if sections.iter().all(LeavesSection::skippable) {
        return Ok(());
    }
    let sides = distances(&mut sections, &by_index)?;
    let mut sections = sections.into_iter();
    if let Some(Tag::List(List(tags))) = level.get_mut("Sections") {
        for tag in tags.iter_mut().filter_map(|t| match t {
            Tag::Compound(c) => Some(c),
            _ => None,
        }) {
            if let Some(section) = sections.next() {
                section.section.write(tag);
            }
        }
    }
    if sides != 0 {
        match level.get_mut("UpgradeData") {
            Some(Tag::Compound(upgrade)) => {
                let old = int_or(upgrade.get("Sides"), 0) as i8;
                upgrade.insert("Sides", Tag::Byte(old | sides as i8));
            }
            Some(_) => {}
            None => {
                let mut upgrade = Compound::new();
                upgrade.insert("Sides", Tag::Byte(sides as i8));
                level.insert("UpgradeData", upgrade);
            }
        }
    }
    Ok(())
}

/// The distances of the leaves up to 6 blocks from logs, breadth first like Vanilla (the order
/// decides the order of the new palette entries); the sides of the chunk with leaves at its
/// border.
fn distances(
    sections: &mut [LeavesSection],
    by_index: &HashMap<i32, usize>,
) -> Result<i32, Refusal> {
    // `sectionMap.values()`: an `Int2ObjectOpenHashMap` filled in ascending order of `Y` (the
    // order of the `HashMap` it is copied from).
    let mut ys: Vec<i32> = by_index.keys().copied().collect();
    ys.sort_unstable();
    let mut order = IntSet::with_expected(ys.len());
    for &y in &ys {
        order.add(y);
    }
    let mut queue: Vec<IntSet> = (0..7).map(|_| IntSet::new()).collect();
    let mut sides = 0;
    for y in order.iter() {
        let Some(section) = by_index.get(&y).and_then(|&i| sections.get(i)) else {
            continue;
        };
        if section.skippable() {
            continue;
        }
        for i in 0..Storage::SIZE {
            let block = section.section.block(i);
            if section.logs.contains(&block) {
                queue[0].add(y << 12 | i as i32);
            } else if section.leaves.contains(&block) {
                let (x, z) = (i & 15, i >> 4 & 15);
                sides |= side_mask(x, z);
            }
        }
    }
    for ix in 1..7 {
        let previous: Vec<i32> = queue[ix - 1].iter().collect();
        for pos in previous {
            let (x, y, z) = (pos & 15, pos >> 8 & 0xFF, pos >> 4 & 15);
            for [dx, dy, dz] in DIRECTIONS {
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                if !(0..=15).contains(&nx) || !(0..=15).contains(&nz) || !(0..=255).contains(&ny) {
                    continue;
                }
                let Some(section) = by_index.get(&(ny >> 4)).and_then(|&i| sections.get_mut(i))
                else {
                    continue;
                };
                if section.skippable() {
                    continue;
                }
                let in_section = ((ny & 15) << 8 | nz << 4 | nx) as usize;
                let block = section.section.block(in_section);
                if section.leaves.contains(&block) && section.distance(block)? > ix as i32 {
                    section.set_distance(in_section, block, ix as i32);
                    queue[ix].add(ny << 8 | nz << 4 | nx);
                }
            }
        }
    }
    Ok(sides)
}

/// `TrappedChestBlockEntityFix` on the chunk's `Level` compound: the block entities at trapped
/// chests become `minecraft:trapped_chest`. Unchanged when it refuses.
pub(super) fn trapped_chests(level: &mut Compound) -> Fix {
    let Some(tags) = section_tags(level) else {
        return Ok(());
    };
    let mut chests = HashSet::new();
    for tag in tags {
        let section = Section::read(tag, |palette| {
            !palette
                .iter()
                .any(|state| name_of(state) == "minecraft:trapped_chest")
        })?;
        if section.storage.is_none() {
            continue;
        }
        let ids: HashSet<u32> = section
            .palette
            .iter()
            .enumerate()
            .filter(|(_, state)| name_of(state) == "minecraft:trapped_chest")
            .map(|(i, _)| i as u32)
            .collect();
        for i in 0..Storage::SIZE {
            if ids.contains(&section.block(i)) {
                chests.insert(section.index.wrapping_shl(12) | i as i32);
            }
        }
    }
    let chunk_x = int_or(level.get("xPos"), 0);
    let chunk_z = int_or(level.get("zPos"), 0);
    let Some(Tag::List(List(entities))) = level.get_mut("TileEntities") else {
        return Ok(());
    };
    for entity in entities {
        let Tag::Compound(entity) = entity else {
            continue;
        };
        if !matches!(entity.get("id"), Some(Tag::String(_))) {
            continue;
        }
        let x = int_or(entity.get("x"), 0).wrapping_sub(chunk_x.wrapping_shl(4));
        let y = int_or(entity.get("y"), 0);
        let z = int_or(entity.get("z"), 0).wrapping_sub(chunk_z.wrapping_shl(4));
        if chests.contains(&(y.wrapping_shl(8) | z.wrapping_shl(4) | x)) {
            entity.insert("id", "minecraft:trapped_chest");
        }
    }
    Ok(())
}
