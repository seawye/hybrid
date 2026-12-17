use crate::item::ItemStack;
use crate::state::Entities;
use crate::state::context::{Env, MobContext};
use crate::state::damage::DamageSource;
use crate::state::vehicle::BoatData;
use hybrid_base::{Aabb, Vec3};
use hybrid_world::chunks::Chunks;
use hybrid_world::entity::{EntityId, NetworkIds};

pub(crate) trait VehicleActions {
    fn blocks_boat(chunks: &Chunks, ents: &Entities, id: EntityId) -> bool;
    fn fluid_interaction_box(ents: &Entities, id: EntityId, aabb: Aabb) -> Option<Aabb>;
    fn hurt_boat(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: DamageSource,
        amount: f32,
    ) -> bool;
    fn apply_stack_entity_data(ents: &mut Entities, id: EntityId, stack: &ItemStack, op: bool);
    fn passenger_offset(b: &BoatData, y_rot: f32, count: usize, index: usize, animal: bool)
    -> Vec3;
    fn player_controlled(ents: &Entities, id: EntityId) -> bool;
    fn push_apart(ents: &mut Entities, boat: EntityId, other: EntityId);
    fn spawn_boat(
        ents: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        y_rot: f32,
        data: BoatData,
    ) -> EntityId;
}
