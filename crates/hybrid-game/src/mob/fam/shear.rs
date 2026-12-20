//! `Shearable` mobs: sheep, snow golems, mooshrooms, bogged, copper golems and sulfur cubes,
//! sheared by a dispenser or a plugin.

use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::EntityId;

use super::{mount, undead, wildlife};
use crate::item::ItemStack;
use crate::mob::{Kind, MobContext, MobData};
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;

/// `Shearable.readyForShearing` of a living mob; false for one that is no `Shearable`.
pub fn ready(data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> bool {
    m.is_alive()
        && match m.kind {
            Kind::Sheep => !*m.sheared && !m.baby,
            Kind::SnowGolem => *wildlife::st(m).pumpkin,
            Kind::Mooshroom => !m.baby,
            Kind::Bogged => undead::skeletons::ready_for_shearing(m),
            Kind::CopperGolem => mount::copper_golem::ready_for_shearing(data, m),
            // 26.4: not while primed.
            Kind::SulfurCube => undead::cubes::has_body_item(m) && !undead::cubes::is_primed(m),
            _ => false,
        }
}

/// `Shearable.shear(level, source, tool)` of the mob `id` (check [`ready`] first): its drops
/// and sounds in `source`.
pub fn shear(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    source: SoundSource,
    tool: &ItemStack,
) {
    let Some(kind) = ents.mob(id).map(|m| m.kind) else {
        return;
    };
    match kind {
        Kind::Sheep => crate::mob::animal::shear_sheep(level, ents, env, id, source, tool),
        Kind::SnowGolem => wildlife::golem::snow_shear(level, ents, env, id, source, tool),
        Kind::Mooshroom => wildlife::mooshroom::shear(level, ents, env, cx, id, source, tool),
        Kind::Bogged => undead::skeletons::shear(level, ents, env, id, source, tool),
        Kind::CopperGolem => mount::copper_golem::shear(ents, env, id, source),
        _ => undead::cubes::shear(ents, env, id),
    }
}
