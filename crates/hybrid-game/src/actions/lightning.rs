use crate::seeds::Seeds;
use crate::state::lightning::StrikeInput;
use crate::state::{Entities, Level};
use hybrid_base::{ChunkPos, Vec3};
use hybrid_world::entity::{EntityId, NetworkIds};

pub(crate) trait LightningActions {
    fn lightning_alive(ents: &Entities, id: EntityId) -> bool;
    fn may_strike(level: &Level, pos: Vec3, visual_only: bool, cause: u32) -> bool;
    fn lightning_spawn(level: &mut Level, pos: Vec3, visual_only: bool) -> EntityId;
    fn spawn_in(
        seeds: &Seeds,
        ents: &mut Entities,
        network_ids: &NetworkIds,
        pos: Vec3,
        visual_only: bool,
    ) -> EntityId;
    fn tick_thunder(level: &mut Level, chunk: ChunkPos, input: StrikeInput) -> Option<EntityId>;
}
