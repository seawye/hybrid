use crate::actions::{FireworkActions, Game};
use crate::entity_data::DataWriter;
use crate::item::ItemStack;
use crate::seeds::Seeds;
use crate::state::Entities;
use crate::state::context::MissileTick;
use crate::state::mob::missile::MissileData;
use hybrid_base::Vec3;
use hybrid_nbt::Compound;
use hybrid_world::entity::{EntityId, NetworkIds};

impl FireworkActions for Game {
    #[inline(always)]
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
    ) -> crate::hook_events::Shot {
        crate::firework::crossbow_rocket(
            seeds,
            ents,
            level,
            network_ids,
            owner,
            pos,
            weapon,
            stack,
            dir,
            power,
            uncertainty,
        )
    }
    #[inline(always)]
    fn firework_encode(w: &mut DataWriter<'_>, d: &MissileData) {
        crate::firework::encode(w, d);
    }
    #[inline(always)]
    fn firework_forced_hit(t: &mut MissileTick<'_, '_>, target: EntityId, at: Vec3) -> bool {
        crate::firework::forced_hit(t, target, at)
    }
    #[inline(always)]
    fn firework_load(d: &mut MissileData, tag: &Compound) {
        crate::firework::load(d, tag);
    }
    #[inline(always)]
    fn firework_save(d: &MissileData, out: &mut Compound) {
        crate::firework::save(d, out);
    }
    #[inline(always)]
    fn spawn_rocket(
        seeds: &Seeds,
        ents: &mut Entities,
        network_ids: &NetworkIds,
        owner: Option<EntityId>,
        pos: Vec3,
        stack: &ItemStack,
        attached: Option<EntityId>,
        shot: Option<Vec3>,
    ) -> EntityId {
        crate::firework::spawn_rocket(seeds, ents, network_ids, owner, pos, stack, attached, shot)
    }
    #[inline(always)]
    fn firework_tick(t: &mut MissileTick<'_, '_>) {
        crate::firework::tick(t);
    }
    #[inline(always)]
    fn firework_view_vector(x_rot: f32, y_rot: f32) -> Vec3 {
        crate::firework::view_vector(x_rot, y_rot)
    }
}
