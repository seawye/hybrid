use crate::actions::{Game, TridentActions};
use crate::state::context::{Env, MobContext};
use crate::state::{Entities, Level};
use hybrid_base::Aabb;
use hybrid_world::entity::EntityId;

impl TridentActions for Game {
    #[inline(always)]
    fn check_spin_attack(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
    ) {
        crate::trident::check_spin_attack(level, ents, env, cx, player);
    }
    #[inline(always)]
    fn minmax(a: Aabb, b: Aabb) -> Aabb {
        crate::trident::minmax(a, b)
    }
}
