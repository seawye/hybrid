//! Parts of [`super::Codec`]'s streaming chunk read: heightmaps, post-processing marks and the
//! `extra` compound.

use std::sync::Arc;

use hybrid_base::{BlockPos, ChunkPos, jcast};
use hybrid_chunk::HeightmapKind;
use hybrid_nbt::read::Cursor;
use hybrid_nbt::{Tag, TagType};

use super::{ReadError, SECTION_TAGS, push_name};

/// The unknown section tags of a chunk read so far, as entries of compounds.
pub(super) struct SectionTags {
    pub(super) bytes: Vec<u8>,
    pub(super) count: i32,
}

/// The `Heightmaps` compound of a chunk: the raw long arrays by kind.
#[inline]
pub(super) fn read_heightmaps<'b>(
    c: &mut Cursor<'_, 'b>,
    heightmaps: &mut [Option<&'b [u8]>; 6],
) -> Result<(), ReadError> {
    c.enter_compound()?;
    while let Some((ty, name)) = c.entry()? {
        let kind = match name {
            b"WORLD_SURFACE_WG" => HeightmapKind::WorldSurfaceWg,
            b"WORLD_SURFACE" => HeightmapKind::WorldSurface,
            b"OCEAN_FLOOR_WG" => HeightmapKind::OceanFloorWg,
            b"OCEAN_FLOOR" => HeightmapKind::OceanFloor,
            b"MOTION_BLOCKING" => HeightmapKind::MotionBlocking,
            b"MOTION_BLOCKING_NO_LEAVES" => HeightmapKind::MotionBlockingNoLeaves,
            _ => {
                c.skip(ty)?;
                continue;
            }
        };
        if ty == TagType::LongArray {
            heightmaps[usize::from(kind.id())] = c.array(ty)?;
        } else {
            c.skip(ty)?;
        }
    }
    Ok(())
}

/// The block positions of a chunk's `PostProcessing` list.
#[inline]
pub(super) fn unpack_post_processing(
    post_processing_tag: Option<&Tag>,
    pos: ChunkPos,
    min_section: i32,
) -> Vec<BlockPos> {
    let mut post_processing = Vec::new();
    if let Some(Tag::List(list)) = post_processing_tag {
        for (index, section) in list.0.iter().enumerate() {
            let Tag::List(offsets) = section else {
                continue;
            };
            let section_y = min_section + jcast::len(index);
            for packed in offsets.0.iter().filter_map(Tag::as_i64) {
                // `ProtoChunk.unpackOffsetCoordinates`.
                let packed = jcast::l2i(packed);
                post_processing.push(BlockPos::new(
                    pos.x * 16 + (packed & 15),
                    section_y * 16 + (packed >> 4 & 15),
                    pos.z * 16 + (packed >> 8 & 15),
                ));
            }
        }
    }
    post_processing
}

/// The `extra` compound of a chunk from its entries and the unknown section tags.
#[inline]
pub(super) fn extra_bytes(mut extra: Vec<u8>, section_tags: &SectionTags) -> Option<Arc<[u8]>> {
    if section_tags.count > 0 {
        extra.push(TagType::List.id());
        push_name(&mut extra, SECTION_TAGS);
        extra.push(TagType::Compound.id());
        extra.extend_from_slice(&section_tags.count.to_be_bytes());
        extra.extend_from_slice(&section_tags.bytes);
    }
    (!extra.is_empty()).then(|| {
        let mut bytes = Vec::with_capacity(extra.len() + 2);
        bytes.push(TagType::Compound.id());
        bytes.extend_from_slice(&extra);
        bytes.push(0);
        Arc::from(bytes)
    })
}
