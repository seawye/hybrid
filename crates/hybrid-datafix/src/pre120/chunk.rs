//! Chunk records of 1.12 to 1.19: the steps of the chunk itself (format, heights, biomes,
//! statuses, ticks, structures, light, blending), then its sections, block entities, entities
//! and ticks at their 1.20 places.
//!
//! The chunk's own nested types without a walker of their own (`STRUCTURE_FEATURE` of the
//! structure starts, `BIOME` of the section biome palettes) are fixed inside the steps, in
//! Vanilla's order. Block states and block tick names are fixed by their walkers, but earlier
//! than the end where a chunk step reads them: the palettes right before
//! `ChunkHeightAndBiomeFix` (2832) and the block ticks right before `ChunkProtoTickListFix`
//! (2841). No fix of `BLOCK_STATE` or `BLOCK_NAME` lies between those steps and 1.20, so the
//! steps read the names Vanilla reads.

mod height;
mod proto;
mod structures;
mod ticks;

use hybrid_nbt::{Compound, Tag};

use super::{ChunkContext, Fix, Refusal, Room, block, block_entity, entity, flatten, steps};
use crate::{Ctx, bool_or, compound_mut, list_mut, rename};

/// Which nested objects a step needed fixed before the end of the walk.
#[derive(Default)]
struct Walked {
    palettes: bool,
    ticks: bool,
}

/// A chunk record (`CHUNK`).
pub(super) fn chunk(root: &mut Compound, context: ChunkContext<'_>, cx: Ctx) -> Fix {
    if cx.runs(2842_0) && !matches!(root.get("Level"), Some(Tag::Compound(_))) {
        return Err(refuse("the chunk has no Level compound"));
    }
    // Palettes made by the flattening are 1.13 states: the block state fixes of 1.12 must not
    // run on them.
    let palette_cx = if cx.runs(1451_1) {
        cx.at_least(1451_1)
    } else {
        cx.child()
    };
    let mut walked = Walked::default();
    let mut room = Room(context.room);
    for key in steps(cx) {
        if key < 2842_0 {
            if let Some(level) = compound_mut(root, "Level") {
                level_step(
                    level,
                    key,
                    context,
                    (cx, palette_cx),
                    &mut walked,
                    &mut room,
                )?;
            }
        } else {
            root_step(root, key, context, &mut room)?;
        }
    }
    for section in list_mut(root, "sections").into_iter().flatten() {
        if !walked.palettes
            && let Tag::Compound(section) = section
            && let Some(states) = compound_mut(section, "block_states")
        {
            block_states(states, "palette", palette_cx);
        }
    }
    if !walked.ticks {
        block_ticks(root, "block_ticks", cx.child());
    }
    for be in list_mut(root, "block_entities").into_iter().flatten() {
        if let Tag::Compound(be) = be {
            block_entity::block_entity(be, cx.child());
        }
    }
    for e in list_mut(root, "entities").into_iter().flatten() {
        entity::entity_tree(e, cx.child());
    }
    Ok(())
}

/// The steps before `ChunkRenamesFix` (2842), on the `Level` compound.
fn level_step(
    level: &mut Compound,
    key: i32,
    context: ChunkContext<'_>,
    (cx, palette_cx): (Ctx, Ctx),
    walked: &mut Walked,
    room: &mut Room,
) -> Fix {
    match key {
        1451_1 => flatten::level(level)?,
        1466_0 => proto::to_proto_chunk(level)?,
        1484_0 => proto::heightmap_renames(level, room)?,
        1488_0 | 1492_0 | 2211_0 | 2701_0 => structures::starts(level, key)?,
        1496_0 => flatten::leaves(level)?,
        1624_0 => flatten::trapped_chests(level)?,
        1905_0 => proto::status_postprocessed(level),
        1911_0 => proto::status_renames(level),
        1920_0 => structures::new_village(level),
        // `ChunkLightRemoveFix`.
        1961_0 => {
            level.remove("isLightOn");
        }
        2202_0 => proto::biomes_3d(level),
        2527_0 => proto::bit_storage_align(level, room)?,
        2832_0 => {
            for section in list_mut(level, "Sections").into_iter().flatten() {
                if let Tag::Compound(section) = section {
                    block_states(section, "Palette", palette_cx);
                }
            }
            walked.palettes = true;
            height::chunk_height_and_biome(level, context, room)?;
        }
        2838_0 => biome_renames(level, "Sections", caves_and_cliffs),
        2841_0 => {
            block_ticks(level, "TileTicks", cx.child());
            walked.ticks = true;
            ticks::proto_tick_lists(level, room)?;
        }
        _ => {}
    }
    Ok(())
}

/// The steps from `ChunkRenamesFix` (2842) on, on the record's root.
fn root_step(root: &mut Compound, key: i32, context: ChunkContext<'_>, room: &mut Room) -> Fix {
    match key {
        2842_0 => chunk_renames(root),
        2843_0 => {
            ticks::overreaching_ticks(root, room)?;
            biome_renames(root, "sections", |id| {
                (id == "minecraft:deep_warm_ocean").then_some("minecraft:warm_ocean")
            });
        }
        2970_0 => structures::become_configured(root)?,
        // `ChunkDeleteIgnoredLightDataFix`.
        3077_0 => {
            if !bool_or(root.get("isLightOn"), false) {
                delete_light(root);
            }
        }
        // `BlendingDataRemoveFromNetherEndFix`.
        3108_0 => {
            if context.dimension != "minecraft:overworld" {
                root.remove("blending_data");
            }
        }
        3450_0 => remap_status(root),
        // `ChunkDeleteLightFix`.
        3451_0 => {
            root.remove("isLightOn");
            delete_light(root);
        }
        _ => {}
    }
    Ok(())
}

/// Walks the block states of the palette list `key` of `c`.
fn block_states(c: &mut Compound, key: &str, cx: Ctx) {
    for state in list_mut(c, key).into_iter().flatten() {
        if let Tag::Compound(state) = state {
            block::block_state(state, cx);
        }
    }
}

/// Walks the block names (`i`) of the block tick list `key` of `c`.
fn block_ticks(c: &mut Compound, key: &str, cx: Ctx) {
    for tick in list_mut(c, key).into_iter().flatten() {
        if let Tag::Compound(tick) = tick
            && let Some(Tag::String(name)) = tick.get_mut("i")
        {
            block::block_name(name, cx);
        }
    }
}

/// `NamespacedTypeRenameFix` of `BIOME` on the biome palettes of the sections list `key`. The
/// typed read of `BIOME` namespaces the name before the renamer sees it.
fn biome_renames(c: &mut Compound, key: &str, renames: impl Fn(&str) -> Option<&'static str>) {
    for section in list_mut(c, key).into_iter().flatten() {
        if let Tag::Compound(section) = section
            && let Some(biomes) = compound_mut(section, "biomes")
        {
            for biome in list_mut(biomes, "palette").into_iter().flatten() {
                if let Tag::String(name) = biome {
                    let id = ensure_namespaced(name).into_owned();
                    *name = renames(&id).map_or(id, str::to_owned);
                }
            }
        }
    }
}

/// `CavesAndCliffsRenames` (2838).
fn caves_and_cliffs(id: &str) -> Option<&'static str> {
    Some(match id {
        "minecraft:badlands_plateau" | "minecraft:modified_badlands_plateau" => {
            "minecraft:badlands"
        }
        "minecraft:bamboo_jungle_hills" => "minecraft:bamboo_jungle",
        "minecraft:birch_forest_hills" => "minecraft:birch_forest",
        "minecraft:dark_forest_hills" => "minecraft:dark_forest",
        "minecraft:desert_hills" | "minecraft:desert_lakes" => "minecraft:desert",
        "minecraft:giant_spruce_taiga_hills" | "minecraft:giant_spruce_taiga" => {
            "minecraft:old_growth_spruce_taiga"
        }
        "minecraft:giant_tree_taiga_hills" | "minecraft:giant_tree_taiga" => {
            "minecraft:old_growth_pine_taiga"
        }
        "minecraft:gravelly_mountains" | "minecraft:modified_gravelly_mountains" => {
            "minecraft:windswept_gravelly_hills"
        }
        "minecraft:jungle_edge" | "minecraft:modified_jungle_edge" => "minecraft:sparse_jungle",
        "minecraft:jungle_hills" | "minecraft:modified_jungle" => "minecraft:jungle",
        "minecraft:modified_wooded_badlands_plateau" | "minecraft:wooded_badlands_plateau" => {
            "minecraft:wooded_badlands"
        }
        "minecraft:mountain_edge" | "minecraft:mountains" => "minecraft:windswept_hills",
        "minecraft:mushroom_field_shore" => "minecraft:mushroom_fields",
        "minecraft:shattered_savanna" | "minecraft:shattered_savanna_plateau" => {
            "minecraft:windswept_savanna"
        }
        "minecraft:snowy_mountains" | "minecraft:snowy_tundra" => "minecraft:snowy_plains",
        "minecraft:snowy_taiga_hills" | "minecraft:snowy_taiga_mountains" => {
            "minecraft:snowy_taiga"
        }
        "minecraft:stone_shore" => "minecraft:stony_shore",
        "minecraft:swamp_hills" => "minecraft:swamp",
        "minecraft:taiga_hills" | "minecraft:taiga_mountains" => "minecraft:taiga",
        "minecraft:tall_birch_forest" | "minecraft:tall_birch_hills" => {
            "minecraft:old_growth_birch_forest"
        }
        "minecraft:wooded_hills" => "minecraft:forest",
        "minecraft:wooded_mountains" => "minecraft:windswept_forest",
        "minecraft:lofty_peaks" => "minecraft:jagged_peaks",
        "minecraft:snowcapped_peaks" => "minecraft:frozen_peaks",
        _ => return None,
    })
}

/// `ChunkRenamesFix` (2842): the fields of `Level` move to the root (they win over fields of
/// the same name there), the typed ones renamed.
fn chunk_renames(root: &mut Compound) {
    let Some(Tag::Compound(level)) = root.remove("Level") else {
        return;
    };
    for (name, mut value) in level.into_entries() {
        let name = match name.as_str() {
            "TileEntities" => "block_entities".to_owned(),
            "TileTicks" => "block_ticks".to_owned(),
            "Entities" => "entities".to_owned(),
            "Sections" => "sections".to_owned(),
            "Structures" => {
                if let Tag::Compound(structures) = &mut value {
                    rename(structures, "Starts", "starts");
                }
                "structures".to_owned()
            }
            _ => name,
        };
        root.insert(name, value);
    }
}

/// Removes the light arrays of every section.
fn delete_light(root: &mut Compound) {
    for section in list_mut(root, "sections").into_iter().flatten() {
        if let Tag::Compound(section) = section {
            section.remove("BlockLight");
            section.remove("SkyLight");
        }
    }
}

/// `RemapChunkStatusFix` (3450): statuses namespaced, `liquid_carvers` and `heightmaps` gone.
fn remap_status(root: &mut Compound) {
    fn fix(tag: &mut Tag) {
        if let Tag::String(status) = tag {
            let id = ensure_namespaced(status).into_owned();
            *status = match id.as_str() {
                "minecraft:liquid_carvers" => "minecraft:carvers".to_owned(),
                "minecraft:heightmaps" => "minecraft:spawn".to_owned(),
                _ => id,
            };
        }
    }
    if let Some(status) = root.get_mut("Status") {
        fix(status);
    }
    if let Some(retrogen) = compound_mut(root, "below_zero_retrogen")
        && let Some(status) = retrogen.get_mut("target_status")
    {
        fix(status);
    }
}

pub(super) use crate::ensure_namespaced;

/// A refusal of the chunk.
fn refuse(what: impl Into<String>) -> Refusal {
    Refusal(what.into())
}

/// `ChunkHeightAndBiomeFix.ceillog2` and `DataFixUtils.ceillog2` (the same for every size that
/// can occur): the bits to tell `n` values apart.
fn ceil_log2(n: usize) -> u32 {
    n.saturating_sub(1).bit_width()
}

/// `ChunkProtoTickListFix.PoorMansPalettedContainer`: reads one block of a 1.18 section
/// (`block_states` with `palette` and aligned `data`).
struct Container {
    palette: Vec<Tag>,
    data: Vec<i64>,
    bits: u32,
    per_long: usize,
}

impl Container {
    /// The container of a `block_states` compound (a missing palette or data is empty).
    fn of(states: &Compound) -> Container {
        let palette = match states.get("palette") {
            Some(Tag::List(list)) => list.0.clone(),
            _ => Vec::new(),
        };
        let data = match states.get("data") {
            Some(Tag::LongArray(data)) => data.clone(),
            _ => Vec::new(),
        };
        let bits = ceil_log2(palette.len()).max(4);
        Container {
            palette,
            data,
            bits,
            per_long: usize::try_from(64u32.checked_div(bits).unwrap_or(1)).unwrap_or(1),
        }
    }

    /// The block state at the section-relative position, `None` where Vanilla gets `null`.
    fn get(&self, x: usize, y: usize, z: usize) -> Option<&Tag> {
        match self.palette.len() {
            0 => None,
            1 => self.palette.first(),
            _ => {
                let index = ((y << 4 | z) << 4) | x;
                let cell = index.checked_div(self.per_long)?;
                let value = self.data.get(cell)?.cast_unsigned();
                let shift = u32::try_from(index.checked_rem(self.per_long)?)
                    .unwrap_or(0)
                    .saturating_mul(self.bits);
                let mask = 1u64.checked_shl(self.bits).unwrap_or(0).wrapping_sub(1);
                let entry = value.checked_shr(shift).unwrap_or(0) & mask;
                self.palette.get(usize::try_from(entry).ok()?)
            }
        }
    }
}

#[cfg(test)]
mod tests;
