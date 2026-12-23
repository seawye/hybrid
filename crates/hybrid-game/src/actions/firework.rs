use crate::entity_data::DataWriter;
use crate::item::ItemStack;
use crate::seeds::Seeds;
use crate::state::Entities;
use crate::state::context::MissileTick;
use crate::state::mob::missile::MissileData;
use hybrid_base::Vec3;
use hybrid_nbt::Compound;
use hybrid_world::entity::{EntityId, NetworkIds};

pub(crate) trait FireworkActions {
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
    fn crossbow_rocket(
        seeds: &Seeds,
        ents: &mut Entities,
        level: Option<&crate::state::Level>,
        network_ids: &NetworkIds,
        owner: EntityId,
        pos: Vec3,
        weapon: &ItemStack,
        stack: &ItemStack,
        dir: Vec3,
        power: f32,
        uncertainty: f32,
    ) -> crate::hook_events::Shot;
    fn firework_encode(w: &mut DataWriter<'_>, d: &MissileData);
    fn firework_forced_hit(t: &mut MissileTick<'_, '_>, target: EntityId, at: Vec3) -> bool;
    fn firework_load(d: &mut MissileData, tag: &Compound);
    fn firework_save(d: &MissileData, out: &mut Compound);
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
    fn spawn_rocket(
        seeds: &Seeds,
        ents: &mut Entities,
        network_ids: &NetworkIds,
        owner: Option<EntityId>,
        pos: Vec3,
        stack: &ItemStack,
        attached: Option<EntityId>,
        shot: Option<Vec3>,
    ) -> EntityId;
    fn firework_tick(t: &mut MissileTick<'_, '_>);
    fn firework_view_vector(x_rot: f32, y_rot: f32) -> Vec3;
}
