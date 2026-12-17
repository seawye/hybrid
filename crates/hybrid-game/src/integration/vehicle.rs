use crate::actions::{Game, VehicleActions};
use crate::item::ItemStack;
use crate::state::Entities;
use crate::state::context::{Env, MobContext};
use crate::state::damage::DamageSource;
use crate::state::vehicle::BoatData;
use hybrid_base::{Aabb, Vec3};
use hybrid_world::chunks::Chunks;
use hybrid_world::entity::{EntityId, NetworkIds};

impl VehicleActions for Game {
    #[inline(always)]
    fn blocks_boat(chunks: &Chunks, ents: &Entities, id: EntityId) -> bool {
        crate::vehicle::blocks_boat(chunks, ents, id)
    }
    #[inline(always)]
    fn fluid_interaction_box(ents: &Entities, id: EntityId, aabb: Aabb) -> Option<Aabb> {
        crate::vehicle::fluid_interaction_box(ents, id, aabb)
    }
    #[inline(always)]
    fn hurt_boat(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: DamageSource,
        amount: f32,
    ) -> bool {
        crate::vehicle::hurt_boat(ents, env, cx, id, source, amount)
    }
    #[inline(always)]
    fn apply_stack_entity_data(ents: &mut Entities, id: EntityId, stack: &ItemStack, op: bool) {
        crate::vehicle::apply_stack_entity_data(ents, id, stack, op);
    }
    #[inline(always)]
    fn passenger_offset(
        b: &BoatData,
        y_rot: f32,
        count: usize,
        index: usize,
        animal: bool,
    ) -> Vec3 {
        crate::vehicle::passenger_offset(b, y_rot, count, index, animal)
    }
    #[inline(always)]
    fn player_controlled(ents: &Entities, id: EntityId) -> bool {
        crate::vehicle::player_controlled(ents, id)
    }
    #[inline(always)]
    fn push_apart(ents: &mut Entities, boat: EntityId, other: EntityId) {
        crate::vehicle::push_apart(ents, boat, other);
    }
    #[inline(always)]
    fn spawn_boat(
        ents: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        y_rot: f32,
        data: BoatData,
    ) -> EntityId {
        crate::vehicle::spawn_boat(ents, network_ids, uuid, pos, y_rot, data)
    }
}
