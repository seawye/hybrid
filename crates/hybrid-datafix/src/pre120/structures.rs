//! `LegacyStructureFileFix` (the file fix of 1493): the structures of worlds before 1.13 were
//! kept in `data/<Structure>.dat` files and move into the chunks that hold their starts and the
//! chunks around them.
//!
//! Vanilla fixes the files (`SAVED_DATA_STRUCTURE_FEATURE_INDICES`, from their own version,
//! -1 without one) and the chunk (from its version) to 1493 before it moves the starts in, and
//! upgrades the chunk from 1493 on after. Here the starts are fixed to 1493 when the files are
//! read and moved into the chunk record before the whole chunk upgrade; the chunk's own fixes
//! below 1493 that reach the starts are the structure feature fixes of 1488 and 1492 (no chunk
//! fix of those versions reads `Level.Structures`), and they change nothing on starts that had
//! them already, so the result is Vanilla's.

use std::collections::HashMap;

use hybrid_nbt::{Compound, List, Tag};

use super::level::{as_stream_opt, update_list};
use crate::{Ctx, get_str, int_or};

/// How far around its start chunk a structure is referenced (`STRUCTURE_RANGE`).
const RANGE: i32 = 8;

/// The structures of one dimension's legacy structure files, by chunk.
#[derive(Debug, Default)]
pub struct LegacyStructures {
    chunks: HashMap<(i32, i32), ChunkStructures>,
}

/// What one chunk gets: the starts in it and the starts around it, by structure id.
#[derive(Debug, Default)]
struct ChunkStructures {
    starts: Vec<(String, Compound)>,
    /// `LongLinkedOpenHashSet`s: packed start positions in the order they were added.
    references: Vec<(String, Vec<i64>)>,
}

impl LegacyStructures {
    /// The structure files Vanilla reads for `dimension` (`minecraft:overworld`, …), as
    /// `(folder, structure id)`: `folder` is the dimension folder the `data/<id>.dat` file is
    /// read from (`""` for the world root, `"DIM-1"`, `"DIM1"`), in Vanilla's order.
    pub fn files(dimension: &str) -> &'static [(&'static str, &'static str)] {
        match dimension {
            "minecraft:overworld" => &[
                ("", "Monument"),
                ("", "Stronghold"),
                ("", "Mineshaft"),
                ("", "Temple"),
                ("", "Mansion"),
            ],
            "minecraft:the_nether" => &[("", "Fortress"), ("DIM-1", "Fortress")],
            "minecraft:the_end" => &[("", "EndCity"), ("DIM1", "EndCity")],
            _ => &[],
        }
    }

    /// Reads the roots of the files of [`Self::files`] (in that order; a missing file is
    /// left out).
    pub fn read(files: impl IntoIterator<Item = Compound>) -> Self {
        let mut structures = LegacyStructures::default();
        for root in files {
            structures.read_file(root);
        }
        structures
    }

    /// `LegacyStructureFileFix.extractLegacyStructureData` of one file.
    fn read_file(&mut self, mut root: Compound) {
        let cx = Ctx::new(root.get("DataVersion").and_then(Tag::as_i64).unwrap_or(-1));
        let Some(Tag::Compound(data)) = root.remove("data") else {
            return;
        };
        let Some(Tag::Compound(features)) = data.get("Features") else {
            return;
        };
        // `Features` is a Java `HashMap`, read in its iteration order.
        for (_, start) in features.clone().in_java_hash_order().into_entries() {
            let Tag::Compound(mut start) = start else {
                continue;
            };
            structure_feature(&mut start, cx);
            let x = int_or(start.get("ChunkX"), 0);
            let z = int_or(start.get("ChunkZ"), 0);
            let legacy = start
                .get("Children")
                .and_then(as_stream_opt)
                .and_then(|children| children.into_iter().next())
                .and_then(|first| match first {
                    Tag::Compound(first) => get_str(&first, "id").and_then(current_id),
                    _ => None,
                });
            if let Some(id) = legacy {
                start.insert("id", id);
            }
            let Some(id) = get_str(&start, "id").map(str::to_owned) else {
                continue;
            };
            let pos = pack(x, z);
            let chunk = self.chunks.entry((x, z)).or_default();
            match chunk.starts.iter_mut().find(|(k, _)| *k == id) {
                Some(slot) => slot.1 = start,
                None => chunk.starts.push((id.clone(), start)),
            }
            for nx in x.wrapping_sub(RANGE)..=x.wrapping_add(RANGE) {
                for nz in z.wrapping_sub(RANGE)..=z.wrapping_add(RANGE) {
                    let chunk = self.chunks.entry((nx, nz)).or_default();
                    match chunk.references.iter_mut().find(|(k, _)| *k == id) {
                        Some((_, set)) => {
                            if !set.contains(&pos) {
                                set.push(pos);
                            }
                        }
                        None => chunk.references.push((id.clone(), vec![pos])),
                    }
                }
            }
        }
    }

    /// Whether there is nothing to move into chunks.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Moves the structures of the chunk at `x`, `z` into its record (a record of a version
    /// before 1493, before [`super::upgrade_chunk`]).
    pub fn apply(&self, x: i32, z: i32, root: &mut Compound) {
        let Some(chunk) = self.chunks.get(&(x, z)) else {
            return;
        };
        let mut level = take_compound(root, "Level");
        let mut structures = take_compound(&mut level, "Structures");
        let mut starts = take_compound(&mut structures, "Starts");
        for (id, start) in &chunk.starts {
            starts.insert(id.as_str(), start.clone());
        }
        let mut references = take_compound(&mut structures, "References");
        for (id, set) in &chunk.references {
            references.insert(id.as_str(), Tag::LongArray(set.clone()));
        }
        structures.insert("Starts", starts);
        structures.insert("References", references);
        level.insert("Structures", structures);
        root.insert("Level", level);
    }
}

/// `CompoundTag.getCompoundOrEmpty`, taken out of `c` (to be put back).
fn take_compound(c: &mut Compound, key: &str) -> Compound {
    match c.remove(key) {
        Some(Tag::Compound(inner)) => inner,
        _ => Compound::new(),
    }
}

/// `ChunkPos.pack`.
fn pack(x: i32, z: i32) -> i64 {
    (i64::from(x) & 0xffff_ffff) | ((i64::from(z) & 0xffff_ffff) << 32)
}

/// `LegacyStructureFileFix.LEGACY_TO_CURRENT_MAP`: the structure of a start's first piece.
fn current_id(piece: &str) -> Option<&'static str> {
    match piece {
        "Iglu" => Some("Igloo"),
        "TeDP" => Some("Desert_Pyramid"),
        "TeJP" => Some("Jungle_Pyramid"),
        "TeSH" => Some("Swamp_Hut"),
        _ => None,
    }
}

/// The structure feature (`STRUCTURE_FEATURE`, a structure start) fixes up to 1493:
/// `IglooMetadataRemovalFix` (1488) and `ChunkStructuresTemplateRenameFix` (1492).
pub(super) fn structure_feature(start: &mut Compound, cx: Ctx) {
    if cx.runs(1488_0) {
        igloo_metadata_removal(start);
    }
    if cx.runs(1492_0) {
        template_rename(start);
    }
}

/// `IglooMetadataRemovalFix` (1488): a start of igloo pieces only becomes an igloo without
/// pieces; other starts lose their igloo pieces.
fn igloo_metadata_removal(start: &mut Compound) {
    let is_igloo = |piece: &Tag| match piece {
        Tag::Compound(piece) => get_str(piece, "id") == Some("Iglu"),
        _ => false,
    };
    let igloo_only = start
        .get("Children")
        .and_then(as_stream_opt)
        .is_some_and(|children| children.iter().all(is_igloo));
    if igloo_only {
        start.insert("id", "Igloo");
        start.remove("Children");
    } else if let Some(children) = start.get_mut("Children")
        && let Some(list) = as_stream_opt(children)
    {
        *children = Tag::List(List(list.into_iter().filter(|c| !is_igloo(c)).collect()));
    }
}

/// `ChunkStructuresTemplateRenameFix` (1492): the templates of end city, mansion, igloo and
/// ocean ruin pieces get their 1.13 names.
fn template_rename(start: &mut Compound) {
    let id = get_str(start, "id").unwrap_or("").to_owned();
    update_list(start, "Children", |mut child| {
        if let Some((piece, renames)) = template_renames(&id)
            && let Tag::Compound(c) = &mut child
            && get_str(c, "id").unwrap_or("") == piece
        {
            let template = get_str(c, "Template").unwrap_or("");
            let new = renames
                .iter()
                .find(|(old, _)| *old == template)
                .map_or(template, |(_, new)| new)
                .to_owned();
            c.insert("Template", new);
        }
        child
    });
}

/// `ChunkStructuresTemplateRenameFix.RENAMES`: the piece id and its template renames of a
/// structure.
fn template_renames(
    structure: &str,
) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
    match structure {
        "EndCity" => Some(("ECP", END_CITY)),
        "Mansion" => Some(("WMP", MANSION)),
        "Igloo" => Some(("Iglu", IGLOO)),
        "Ocean_Ruin" => Some(("ORP", OCEAN_RUIN)),
        _ => None,
    }
}

const END_CITY: &[(&str, &str)] = &[
    ("second_floor", "second_floor_1"),
    ("third_floor", "third_floor_1"),
    ("third_floor_c", "third_floor_2"),
];

const MANSION: &[(&str, &str)] = &[
    ("carpet_south", "carpet_south_1"),
    ("carpet_west", "carpet_west_1"),
    ("indoors_door", "indoors_door_1"),
    ("indoors_wall", "indoors_wall_1"),
];

const IGLOO: &[(&str, &str)] = &[
    ("minecraft:igloo/igloo_bottom", "minecraft:igloo/bottom"),
    ("minecraft:igloo/igloo_middle", "minecraft:igloo/middle"),
    ("minecraft:igloo/igloo_top", "minecraft:igloo/top"),
];

const OCEAN_RUIN: &[(&str, &str)] = &[
    (
        "minecraft:ruin/big_ruin1_brick",
        "minecraft:underwater_ruin/big_brick_1",
    ),
    (
        "minecraft:ruin/big_ruin2_brick",
        "minecraft:underwater_ruin/big_brick_2",
    ),
    (
        "minecraft:ruin/big_ruin3_brick",
        "minecraft:underwater_ruin/big_brick_3",
    ),
    (
        "minecraft:ruin/big_ruin8_brick",
        "minecraft:underwater_ruin/big_brick_8",
    ),
    (
        "minecraft:ruin/big_ruin1_cracked",
        "minecraft:underwater_ruin/big_cracked_1",
    ),
    (
        "minecraft:ruin/big_ruin2_cracked",
        "minecraft:underwater_ruin/big_cracked_2",
    ),
    (
        "minecraft:ruin/big_ruin3_cracked",
        "minecraft:underwater_ruin/big_cracked_3",
    ),
    (
        "minecraft:ruin/big_ruin8_cracked",
        "minecraft:underwater_ruin/big_cracked_8",
    ),
    (
        "minecraft:ruin/big_ruin1_mossy",
        "minecraft:underwater_ruin/big_mossy_1",
    ),
    (
        "minecraft:ruin/big_ruin2_mossy",
        "minecraft:underwater_ruin/big_mossy_2",
    ),
    (
        "minecraft:ruin/big_ruin3_mossy",
        "minecraft:underwater_ruin/big_mossy_3",
    ),
    (
        "minecraft:ruin/big_ruin8_mossy",
        "minecraft:underwater_ruin/big_mossy_8",
    ),
    (
        "minecraft:ruin/big_ruin_warm4",
        "minecraft:underwater_ruin/big_warm_4",
    ),
    (
        "minecraft:ruin/big_ruin_warm5",
        "minecraft:underwater_ruin/big_warm_5",
    ),
    (
        "minecraft:ruin/big_ruin_warm6",
        "minecraft:underwater_ruin/big_warm_6",
    ),
    (
        "minecraft:ruin/big_ruin_warm7",
        "minecraft:underwater_ruin/big_warm_7",
    ),
    (
        "minecraft:ruin/ruin1_brick",
        "minecraft:underwater_ruin/brick_1",
    ),
    (
        "minecraft:ruin/ruin2_brick",
        "minecraft:underwater_ruin/brick_2",
    ),
    (
        "minecraft:ruin/ruin3_brick",
        "minecraft:underwater_ruin/brick_3",
    ),
    (
        "minecraft:ruin/ruin4_brick",
        "minecraft:underwater_ruin/brick_4",
    ),
    (
        "minecraft:ruin/ruin5_brick",
        "minecraft:underwater_ruin/brick_5",
    ),
    (
        "minecraft:ruin/ruin6_brick",
        "minecraft:underwater_ruin/brick_6",
    ),
    (
        "minecraft:ruin/ruin7_brick",
        "minecraft:underwater_ruin/brick_7",
    ),
    (
        "minecraft:ruin/ruin8_brick",
        "minecraft:underwater_ruin/brick_8",
    ),
    (
        "minecraft:ruin/ruin1_cracked",
        "minecraft:underwater_ruin/cracked_1",
    ),
    (
        "minecraft:ruin/ruin2_cracked",
        "minecraft:underwater_ruin/cracked_2",
    ),
    (
        "minecraft:ruin/ruin3_cracked",
        "minecraft:underwater_ruin/cracked_3",
    ),
    (
        "minecraft:ruin/ruin4_cracked",
        "minecraft:underwater_ruin/cracked_4",
    ),
    (
        "minecraft:ruin/ruin5_cracked",
        "minecraft:underwater_ruin/cracked_5",
    ),
    (
        "minecraft:ruin/ruin6_cracked",
        "minecraft:underwater_ruin/cracked_6",
    ),
    (
        "minecraft:ruin/ruin7_cracked",
        "minecraft:underwater_ruin/cracked_7",
    ),
    (
        "minecraft:ruin/ruin8_cracked",
        "minecraft:underwater_ruin/cracked_8",
    ),
    (
        "minecraft:ruin/ruin1_mossy",
        "minecraft:underwater_ruin/mossy_1",
    ),
    (
        "minecraft:ruin/ruin2_mossy",
        "minecraft:underwater_ruin/mossy_2",
    ),
    (
        "minecraft:ruin/ruin3_mossy",
        "minecraft:underwater_ruin/mossy_3",
    ),
    (
        "minecraft:ruin/ruin4_mossy",
        "minecraft:underwater_ruin/mossy_4",
    ),
    (
        "minecraft:ruin/ruin5_mossy",
        "minecraft:underwater_ruin/mossy_5",
    ),
    (
        "minecraft:ruin/ruin6_mossy",
        "minecraft:underwater_ruin/mossy_6",
    ),
    (
        "minecraft:ruin/ruin7_mossy",
        "minecraft:underwater_ruin/mossy_7",
    ),
    (
        "minecraft:ruin/ruin8_mossy",
        "minecraft:underwater_ruin/mossy_8",
    ),
    (
        "minecraft:ruin/ruin_warm1",
        "minecraft:underwater_ruin/warm_1",
    ),
    (
        "minecraft:ruin/ruin_warm2",
        "minecraft:underwater_ruin/warm_2",
    ),
    (
        "minecraft:ruin/ruin_warm3",
        "minecraft:underwater_ruin/warm_3",
    ),
    (
        "minecraft:ruin/ruin_warm4",
        "minecraft:underwater_ruin/warm_4",
    ),
    (
        "minecraft:ruin/ruin_warm5",
        "minecraft:underwater_ruin/warm_5",
    ),
    (
        "minecraft:ruin/ruin_warm6",
        "minecraft:underwater_ruin/warm_6",
    ),
    (
        "minecraft:ruin/ruin_warm7",
        "minecraft:underwater_ruin/warm_7",
    ),
    (
        "minecraft:ruin/ruin_warm8",
        "minecraft:underwater_ruin/warm_8",
    ),
    (
        "minecraft:ruin/big_brick_1",
        "minecraft:underwater_ruin/big_brick_1",
    ),
    (
        "minecraft:ruin/big_brick_2",
        "minecraft:underwater_ruin/big_brick_2",
    ),
    (
        "minecraft:ruin/big_brick_3",
        "minecraft:underwater_ruin/big_brick_3",
    ),
    (
        "minecraft:ruin/big_brick_8",
        "minecraft:underwater_ruin/big_brick_8",
    ),
    (
        "minecraft:ruin/big_mossy_1",
        "minecraft:underwater_ruin/big_mossy_1",
    ),
    (
        "minecraft:ruin/big_mossy_2",
        "minecraft:underwater_ruin/big_mossy_2",
    ),
    (
        "minecraft:ruin/big_mossy_3",
        "minecraft:underwater_ruin/big_mossy_3",
    ),
    (
        "minecraft:ruin/big_mossy_8",
        "minecraft:underwater_ruin/big_mossy_8",
    ),
    (
        "minecraft:ruin/big_cracked_1",
        "minecraft:underwater_ruin/big_cracked_1",
    ),
    (
        "minecraft:ruin/big_cracked_2",
        "minecraft:underwater_ruin/big_cracked_2",
    ),
    (
        "minecraft:ruin/big_cracked_3",
        "minecraft:underwater_ruin/big_cracked_3",
    ),
    (
        "minecraft:ruin/big_cracked_8",
        "minecraft:underwater_ruin/big_cracked_8",
    ),
    (
        "minecraft:ruin/big_warm_4",
        "minecraft:underwater_ruin/big_warm_4",
    ),
    (
        "minecraft:ruin/big_warm_5",
        "minecraft:underwater_ruin/big_warm_5",
    ),
    (
        "minecraft:ruin/big_warm_6",
        "minecraft:underwater_ruin/big_warm_6",
    ),
    (
        "minecraft:ruin/big_warm_7",
        "minecraft:underwater_ruin/big_warm_7",
    ),
];
