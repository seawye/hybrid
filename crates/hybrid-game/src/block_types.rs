//! Block entity type lookup shared by maps and block behaviour.

use hybrid_base::Direction;
use hybrid_block as shared;
use hybrid_data::block::BlockId;
use hybrid_data::block::property::{DOUBLE_BLOCK_HALF, WATERLOGGED};
use hybrid_data::block::values::DoubleBlockHalf;
use hybrid_data::block::{BlockState, flags};
use hybrid_data::names;

/// Whether a block has a `BannerBlockEntity`.
pub fn is_banner(block: BlockId) -> bool {
    block_entity_type(block) == names::block_entity_type::BANNER
}

/// The `minecraft:block_entity_type` name of a block (empty without one).
pub fn block_entity_type(block: BlockId) -> &'static str {
    let id = block.info().block_entity;
    if id == u16::MAX {
        return "";
    }
    hybrid_data::registry::BLOCK_ENTITY_TYPE
        .name(id)
        .unwrap_or_default()
}

/// `state.canBeReplaced()`.
pub fn can_be_replaced(state: BlockState) -> bool {
    state.has(flags::REPLACEABLE)
}

/// `state.isSolid()`.
pub fn is_solid(state: BlockState) -> bool {
    state.has(flags::SOLID)
}

/// `state.isFaceSturdy(level, pos, direction)` (full support).
pub fn is_face_sturdy(state: BlockState, direction: Direction) -> bool {
    shared::is_face_sturdy(state, direction, shared::SupportType::Full)
}

/// `Blocks.VOID_AIR`: what the level reads below and above the build height.
pub const VOID_AIR: BlockState = BlockState(ids_void_air());

const fn ids_void_air() -> u16 {
    // `minecraft:void_air` has a single state.
    hybrid_data::block::BLOCKS[hybrid_data::block::ids::VOID_AIR.0 as usize].first_state
}

/// The tags block behaviour resolved from the data packs.
pub fn block_tags() -> impl std::ops::Deref<Target = shared::BlockTags> {
    struct Blocks(hybrid_block::LoadedTags);
    impl std::ops::Deref for Blocks {
        type Target = shared::BlockTags;
        fn deref(&self) -> &Self::Target {
            &self.0.blocks
        }
    }
    Blocks(shared::tags())
}

/// `Bee.attractsBees(state)`.
pub(crate) fn attracts_bees(state: hybrid_data::block::BlockState) -> bool {
    if !block_tags().bee_attractive.contains(state) {
        return false;
    }
    if state.get(WATERLOGGED) == Some(true) {
        return false;
    }
    state.block() != hybrid_data::block::ids::SUNFLOWER
        || state.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Upper)
}
