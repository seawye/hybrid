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

pub(crate) trait EffectActions {
    fn add_detached(
        data: Option<&GameData>,
        ents: &mut Entities,
        id: EntityId,
        new: EffectInstance,
    ) -> bool;
    fn add_to_player(
        data: Option<&GameData>,
        ents: &mut Entities,
        player: EntityId,
        new: EffectInstance,
    ) -> bool;
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
    fn on_hurt(
        seeds: &Seeds,
        fx: &ActiveEffects,
        random: &mut LegacyRandom,
        level_random: &mut LegacyRandom,
        pos: Vec3,
        height: f32,
        look: Vec3,
        out: &mut Vec<Effect>,
    );
    fn sync_player(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>);
    fn tick_player(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>);
    fn update_dirty_flags(ents: &mut Entities);
    fn effect_view_vector(x_rot: f32, y_rot: f32) -> Vec3;
}

pub(crate) trait ThrownEffects {
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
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
    ) -> Option<EntityId>;
}
