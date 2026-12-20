use crate::actions::{Game, PortalActions};
use crate::contact_blocks::InsidePortals;
use crate::state::hooks::{GameHooks, HookWorld};
use crate::state::portal::{PortalKind, TravelRequest};
use crate::state::{Entities, Level};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_chunk::HeightmapKind;
use hybrid_world::entity::EntityId;

impl PortalActions for Game {
    #[inline(always)]
    fn enter_portals(level: &Level, ents: &mut Entities, id: EntityId, taken: &mut Vec<BlockPos>) {
        crate::portal::enter_portals(level, ents, id, taken);
    }
    #[inline(always)]
    fn enter_pushed(level: &mut Level, id: EntityId, swept: Aabb) {
        crate::portal::enter_pushed(level, id, swept);
    }
    #[inline(always)]
    fn entered(
        hooks: &dyn GameHooks,
        world: HookWorld<'_>,
        entity: u128,
        at: Vec3,
        portals: &mut InsidePortals,
        each: &[Vec<BlockPos>; 3],
    ) {
        crate::portal::entered(hooks, world, entity, at, portals, each);
    }
    #[inline(always)]
    fn height_at(level: &Level, kind: HeightmapKind, x: i32, z: i32) -> i32 {
        crate::portal::height_at(level, kind, x, z)
    }
    #[inline(always)]
    fn portal_ready(
        hooks: &dyn GameHooks,
        world: HookWorld<'_>,
        entity: u128,
        kind: PortalKind,
        entry: BlockPos,
        at: Vec3,
    ) -> bool {
        crate::portal::ready(hooks, world, entity, kind, entry, at)
    }
    #[inline(always)]
    fn tick_portal(
        level: &Level,
        ents: &mut Entities,
        id: EntityId,
        in_end: bool,
        travel: &mut Vec<TravelRequest>,
    ) -> bool {
        crate::portal::tick_portal(level, ents, id, in_end, travel)
    }
}
