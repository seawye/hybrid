use crate::state::entities::FallingBlockData;
use crate::state::level::block_entity::BlockEntities;
use hybrid_base::BlockPos;
use hybrid_data::block::{BlockState, CollisionGrid};
use hybrid_nbt::Compound;

pub(crate) trait BlockActions {
    fn save_data(d: &FallingBlockData, out: &mut Compound);
    fn collision_boxes_at(
        block_entities: &BlockEntities,
        pos: BlockPos,
        state: impl FnOnce() -> BlockState,
        out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static CollisionGrid>;
}
