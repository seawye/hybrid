use crate::state::context::{Env, MobContext};
use crate::state::{Entities, Level};
use hybrid_base::Aabb;
use hybrid_world::entity::EntityId;

pub(crate) trait TridentActions {
    fn check_spin_attack(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
    );
    fn minmax(a: Aabb, b: Aabb) -> Aabb;
}
