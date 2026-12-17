use crate::actions::{BlockActions, Game};
use crate::state::entities::FallingBlockData;
use crate::state::level::block_entity::BlockEntities;
use hybrid_base::BlockPos;
use hybrid_data::block::{BlockState, CollisionGrid};
use hybrid_nbt::Compound;

impl BlockActions for Game {
    #[inline(always)]
    fn save_data(d: &FallingBlockData, out: &mut Compound) {
        crate::block::falling::save_data(d, out);
    }
    #[inline(always)]
    fn collision_boxes_at(
        block_entities: &BlockEntities,
        pos: BlockPos,
        state: impl FnOnce() -> BlockState,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static CollisionGrid> {
        crate::block::piston::collision_boxes_at(block_entities, pos, state, out)
    }
}
