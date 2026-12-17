//! The light layers a chunk keeps data for, as Vanilla's `LayerLightSectionStorage`: those of
//! the sections within one section of a section with blocks, in the chunk or one of its eight
//! neighbours (`updateSectionStatus`, `SectionState` neighbour counts). Only these go out with
//! the chunk and light packets; the others are absent. A kept layer starts empty (block light)
//! or as the bottom row of the next sky data above, full sky light above all data
//! (`SkyLightSectionStorage.createDataLayer`).
//!
//! The levels are the same either way: block light never reaches a section without a block
//! within one section of it, and an absent sky layer reads as the bottom row of the data above
//! (see the crate documentation). Layers that become kept by block changes are added before the
//! light of the changes propagates, from the data above as it was (see `crate::update`): the
//! data above may change, the copy does not follow it.

use hybrid_chunk::Chunk;
use hybrid_chunk::light::{ChunkLight, LightNibbles};
use hybrid_chunk::packet::SectionMask;

/// Layers a [`SectionMask`] holds.
const MASK_BITS: usize = 256;

/// The light layers kept around the sections with blocks of `chunks` (a chunk and its
/// neighbours): layer `i + 1` is section `i`.
pub(crate) fn kept_layers<'c>(chunks: impl IntoIterator<Item = &'c Chunk>) -> SectionMask {
    let mut kept = SectionMask::default();
    for chunk in chunks {
        let layers = (chunk.section_count() + 2).min(MASK_BITS);
        for section in 0..chunk.section_count() {
            if !chunk.section_blocks(section).is_empty() {
                for layer in section..(section + 3).min(layers) {
                    kept.set(layer);
                }
            }
        }
    }
    kept
}

/// Whether layer `index` is kept.
fn keeps(kept: &SectionMask, index: usize) -> bool {
    index < MASK_BITS && kept.contains(index)
}

/// Whether [`fit`] would change `light`.
pub(crate) fn misfit(light: &ChunkLight, kept: &SectionMask, has_sky: bool, remove: bool) -> bool {
    let wrong = |index: usize, layer: &LightNibbles| {
        let absent = *layer == LightNibbles::Absent;
        if keeps(kept, index) {
            absent
        } else {
            remove && !absent
        }
    };
    light.block().iter().enumerate().any(|(i, l)| wrong(i, l))
        || (has_sky && light.sky().iter().enumerate().any(|(i, l)| wrong(i, l)))
}

/// Makes the layers of `light` the `kept` ones: kept absent layers are added (see the module
/// documentation), the others go unless `remove` is false (only part of the chunks around is
/// known). Without sky light the sky layers stay absent.
pub(crate) fn fit(light: &mut ChunkLight, kept: &SectionMask, has_sky: bool, remove: bool) {
    for (index, layer) in light.block_mut().iter_mut().enumerate() {
        if keeps(kept, index) {
            if *layer == LightNibbles::Absent {
                *layer = LightNibbles::Uniform(0);
            }
        } else if remove {
            *layer = LightNibbles::Absent;
        }
    }
    if !has_sky {
        return;
    }
    // From the top down: a new layer copies the data above as it is kept.
    let sky = light.sky_mut();
    for index in (0..sky.len()).rev() {
        if keeps(kept, index) {
            if sky[index] == LightNibbles::Absent {
                sky[index] = LightNibbles::sky_below(&sky[index + 1..]);
            }
        } else if remove {
            sky[index] = LightNibbles::Absent;
        }
    }
}
