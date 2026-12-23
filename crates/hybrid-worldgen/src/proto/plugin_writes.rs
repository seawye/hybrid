//! A proto chunk follows what plugins wrote into its chunk between two steps.

use hybrid_base::BlockPos;
use hybrid_chunk::Heightmaps;
use hybrid_nbt::{Compound, Tag};
use rustc_hash::FxHashMap;

use super::{FINAL, HeightmapKind, ProtoChunk};

impl ProtoChunk {
    /// Takes the final heightmaps of the runtime's chunk, which followed a plugin's block
    /// writes, for the ones kept here. With `terrain` the writes belong to the terrain step:
    /// it ends here as in [`Self::finish_terrain`], the world generation heightmaps are copies
    /// of the final ones. Later writes leave those alone, as Vanilla's do.
    pub fn follow_heightmaps(&mut self, maps: &Heightmaps, terrain: bool) {
        let mut complete = true;
        for kind in FINAL {
            let Some(map) = maps.get(kind) else {
                complete = false;
                continue;
            };
            let heights = &mut self.heightmaps[usize::from(kind.id())];
            for (height, column) in heights.iter_mut().zip(0u32..) {
                *height = self.min_y + map.get(column & 15, column >> 4).cast_signed();
            }
        }
        self.final_heightmaps_exact = complete;
        if terrain {
            self.terrain_done = true;
            self.lazy_wg = None;
            self.copy_wg_heightmaps();
        }
    }

    /// `Heightmap.copyHeightmap` of the final heightmaps into the world generation ones.
    pub(super) fn copy_wg_heightmaps(&mut self) {
        for (from, to) in [
            (HeightmapKind::WorldSurface, HeightmapKind::WorldSurfaceWg),
            (HeightmapKind::OceanFloor, HeightmapKind::OceanFloorWg),
        ] {
            self.heightmaps[usize::from(to.id())] = self.heightmaps[usize::from(from.id())];
        }
    }

    /// Takes the runtime's block entities for the ones kept here. A placeholder nothing changed
    /// stays one: it still becomes a new block entity when the chunk is finished.
    pub fn follow_block_entities(&mut self, stored: impl Iterator<Item = (BlockPos, Compound)>) {
        let mut old = std::mem::take(&mut self.block_entities);
        let kept: FxHashMap<BlockPos, Compound> = stored
            .map(|(pos, data)| match old.remove(&pos) {
                // The runtime's form of a placeholder is its type and position.
                Some(tag) if data.len() == 4 && is_placeholder(&tag) => (pos, tag),
                _ => (pos, data),
            })
            .collect();
        self.block_entities = kept;
    }

    /// Takes the runtime's list of entities added during generation for the one kept here.
    pub fn set_entities(&mut self, entities: Vec<Compound>) {
        self.entities = entities;
    }
}

fn is_placeholder(tag: &Compound) -> bool {
    tag.get("id").and_then(Tag::as_str) == Some("DUMMY")
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_base::ChunkPos;

    #[test]
    fn block_entities_follow_a_plugin_but_untouched_placeholders_stay() {
        crate::test_support::packs();
        let mut chunk = ProtoChunk::new(ChunkPos::new(0, 0), 0, 16, 0);
        let tag = |id: &str| {
            Compound::new()
                .with("id", id)
                .with("x", 0)
                .with("y", 0)
                .with("z", 0)
        };
        let [placeholder, changed, removed] = [1, 2, 3].map(|x| BlockPos::new(x, 0, 0));
        for pos in [placeholder, changed, removed] {
            chunk.set_block_entity(pos, tag("DUMMY"));
        }
        let looted = tag("minecraft:chest").with("LootTable", "minecraft:chests/igloo_chest");
        chunk.follow_block_entities(
            [
                (placeholder, tag("minecraft:chest")),
                (changed, looted.clone()),
            ]
            .into_iter(),
        );
        assert_eq!(chunk.block_entity(placeholder), Some(&tag("DUMMY")));
        assert_eq!(chunk.block_entity(changed), Some(&looted));
        assert_eq!(chunk.block_entity(removed), None);
    }
}
