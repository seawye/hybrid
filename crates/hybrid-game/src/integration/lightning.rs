use crate::actions::{Game, LightningActions};
use crate::seeds::Seeds;
use crate::state::lightning::StrikeInput;
use crate::state::{Entities, Level};
use hybrid_base::{ChunkPos, Vec3};
use hybrid_world::entity::{EntityId, NetworkIds};

impl LightningActions for Game {
    #[inline(always)]
    fn lightning_alive(ents: &Entities, id: EntityId) -> bool {
        crate::lightning::alive(ents, id)
    }
    #[inline(always)]
    fn may_strike(level: &Level, pos: Vec3, visual_only: bool, cause: u32) -> bool {
        crate::lightning::may_strike(level, pos, visual_only, cause)
    }
    #[inline(always)]
    fn lightning_spawn(level: &mut Level, pos: Vec3, visual_only: bool) -> EntityId {
        crate::lightning::spawn(level, pos, visual_only)
    }
    #[inline(always)]
    fn spawn_in(
        seeds: &Seeds,
        ents: &mut Entities,
        network_ids: &NetworkIds,
        pos: Vec3,
        visual_only: bool,
    ) -> EntityId {
        crate::lightning::spawn_in(seeds, ents, network_ids, pos, visual_only)
    }
    #[inline(always)]
    fn tick_thunder(level: &mut Level, chunk: ChunkPos, input: StrikeInput) -> Option<EntityId> {
        crate::lightning::tick_thunder(level, chunk, input)
    }
}
