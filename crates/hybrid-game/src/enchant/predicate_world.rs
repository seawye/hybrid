//! The level as the predicates of enchantment requirements read them.

use crate::mob::StructureIndex;
use crate::state::Level;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::names;
use hybrid_gamedata::advancements::predicate::{
    IdSet, LocationPredicate, LockWorld, World, on_pos,
};
use hybrid_gamedata::enchant::LocationWorld;

impl LocationWorld for Level {
    fn location_matches(&self, predicate: &LocationPredicate, at: Vec3) -> bool {
        predicate.matches(self.game_data(), &PredicateWorld(self), at)
    }

    fn on_pos(&self, pos: Vec3, supporting: Option<BlockPos>, offset: f32) -> BlockPos {
        on_pos(&PredicateWorld(self), pos, supporting, offset)
    }
}

struct PredicateWorld<'a>(&'a Level);

impl World for PredicateWorld<'_> {
    fn dimension(&self) -> &str {
        &self.0.settings.dimension
    }

    fn block(&self, pos: BlockPos) -> Option<BlockState> {
        self.0.chunks.block(pos).map(BlockState)
    }

    fn biome(&self, pos: BlockPos) -> Option<String> {
        let climate = self.0.climate()?;
        Some(climate.biomes.get(self.0.biome(pos)).name.clone())
    }

    fn in_tag(&self, registry: &str, tag: &str, id: &str) -> bool {
        LockWorld(self.0.game_data()).in_tag(registry, tag, id)
    }

    fn structure_at(&self, pos: BlockPos, structures: &IdSet) -> bool {
        let mut found = false;
        StructureIndex::default().structures_at_of(
            self.0,
            pos,
            None,
            |name| structures.contains(names::registry::WORLDGEN_STRUCTURE, name, self),
            |_, in_piece, _| found |= in_piece,
        );
        found
    }

    fn smokey(&self, pos: BlockPos) -> bool {
        crate::block::is_smokey_pos(self.0, pos)
    }

    fn light(&self, pos: BlockPos) -> i32 {
        self.0.max_local_raw_brightness(pos)
    }

    fn can_see_sky(&self, pos: BlockPos) -> bool {
        crate::mob::can_see_sky(self.0, pos)
    }

    fn block_entity_nbt(&self, pos: BlockPos) -> Option<hybrid_nbt::Compound> {
        self.0.chunks.block(pos)?;
        self.0.block_entity_nbt(pos)
    }

    fn block_components(&self, pos: BlockPos) -> Option<Vec<(u16, Box<[u8]>)>> {
        block_components(self.0, pos)
    }
}

/// `BlockEntity.collectComponents` of the block entity at a loaded `pos` (wire values by
/// component type); `None` without a block entity.
pub fn block_components(level: &Level, pos: BlockPos) -> Option<Vec<(u16, Box<[u8]>)>> {
    level.chunks.block(pos)?;
    let entity = level.block_entities.get(pos)?;
    let kept = level.block_entities.kept_components(pos);
    let types = u16::try_from(hybrid_data::registry::DATA_COMPONENT_TYPE.len()).unwrap_or(u16::MAX);
    Some(
        (0..types)
            .filter_map(|t| crate::level::collect_component_with(entity, kept, t).map(|v| (t, v)))
            .collect(),
    )
}
