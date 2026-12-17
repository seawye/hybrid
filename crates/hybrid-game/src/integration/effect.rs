use crate::actions::{EffectActions, Game, ThrownEffects};
use crate::item::ItemStack;
use crate::output::Effect;
use crate::seeds::Seeds;
use crate::state::context::Env;
use crate::state::effect::active::ActiveEffects;
use crate::state::{Entities, Level, PlayerData};
use crate::status::EffectInstance;
use hybrid_base::Vec3;
use hybrid_base::random::LegacyRandom;
use hybrid_gamedata::GameData;
use hybrid_world::entity::{EntityId, EntityMut, NetworkIds};

impl EffectActions for Game {
    #[inline(always)]
    fn add_detached(
        data: Option<&GameData>,
        ents: &mut Entities,
        id: EntityId,
        new: EffectInstance,
    ) -> bool {
        crate::effect::living::add_detached(data, ents, id, new)
    }
    #[inline(always)]
    fn add_to_player(
        data: Option<&GameData>,
        ents: &mut Entities,
        player: EntityId,
        new: EffectInstance,
    ) -> bool {
        crate::effect::living::add_to_player(data, ents, player, new)
    }
    #[inline(always)]
    fn on_hurt(
        seeds: &Seeds,
        fx: &ActiveEffects,
        random: &mut LegacyRandom,
        level_random: &mut LegacyRandom,
        pos: Vec3,
        height: f32,
        look: Vec3,
        out: &mut Vec<Effect>,
    ) {
        crate::effect::living::on_hurt(seeds, fx, random, level_random, pos, height, look, out);
    }
    #[inline(always)]
    fn sync_player(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
        crate::effect::living::sync_player(entity, player, env);
    }
    #[inline(always)]
    fn tick_player(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
        crate::effect::living::tick_player(entity, player, env);
    }
    #[inline(always)]
    fn update_dirty_flags(ents: &mut Entities) {
        crate::effect::living::update_dirty_flags(ents);
    }
    #[inline(always)]
    fn effect_view_vector(x_rot: f32, y_rot: f32) -> Vec3 {
        crate::effect::living::view_vector(x_rot, y_rot)
    }
}

impl ThrownEffects for Game {
    #[inline(always)]
    fn spawn_shot(
        seeds: &Seeds,
        ents: &mut Entities,
        level: Option<&Level>,
        network_ids: &NetworkIds,
        at: Vec3,
        stack: &ItemStack,
        dir: Vec3,
        power: f32,
        uncertainty: f32,
    ) -> Option<EntityId> {
        crate::effect::thrown::spawn_shot(
            seeds,
            ents,
            level,
            network_ids,
            at,
            stack,
            dir,
            power,
            uncertainty,
        )
    }
}
