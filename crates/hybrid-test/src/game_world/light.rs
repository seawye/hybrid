//! The light a client sees in a scenario world, as the light observation records it.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::light::LightNibbles;
use hybrid_world::chunks::Chunks;

use super::MIN_Y;

/// Whether Vanilla keeps light data for each light section of a chunk (index 0 is the layer
/// below the world): those within one section in every direction of a non-air section
/// (`LayerLightSectionStorage.updateSectionStatus`).
pub(super) fn storing_sections(chunks: &Chunks, pos: ChunkPos, layers: usize) -> Vec<bool> {
    let mut storing = vec![false; layers];
    for dz in -1..=1 {
        for dx in -1..=1 {
            let Some(chunk) = chunks.chunk(ChunkPos::new(pos.x + dx, pos.z + dz)) else {
                continue;
            };
            for (section, s) in chunk.chunk.sections().iter().enumerate() {
                if !s.summary().is_empty() {
                    // Section `section` is light layer `section + 1`.
                    let end = (section + 3).min(layers);
                    storing[section..end].fill(true);
                }
            }
        }
    }
    storing
}

/// The light a client sees at `pos` as `sky << 4 | block`: the stored levels in sections with
/// light data; elsewhere no block light and the sky light of the bottom row of the next section
/// with data above, or full sky light (`SkyLightSectionStorage.getLightValue`).
pub(super) fn visible_light(chunks: &Chunks, storing: &[bool], pos: BlockPos) -> u8 {
    let Some(chunk) = chunks.chunk(pos.chunk()) else {
        return 0;
    };
    let light = chunk.chunk.light();
    let (x, y, z) = (
        (pos.x & 15) as u32,
        (pos.y & 15) as u32,
        (pos.z & 15) as u32,
    );
    let sky_at = |layer: usize, y: u32| match &light.sky()[layer] {
        LightNibbles::Absent => 15,
        data => data.get(x, y, z),
    };
    let layer = ((pos.y - MIN_Y) >> 4) as usize + 1;
    if storing[layer] {
        return (sky_at(layer, y) << 4) | light.block()[layer].get(x, y, z);
    }
    let sky = (layer + 1..storing.len())
        .find(|&l| storing[l])
        .map_or(15, |l| sky_at(l, 0));
    sky << 4
}
