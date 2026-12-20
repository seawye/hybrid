//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::names;

/// `Entity.shearOffAllLeashConnections(player)` (a player's or, with `None`, a dispenser's
/// shears): the entity's own lead and the leads tied to it drop, `SHEAR` at the entity, the
/// snip sound at its block in the player's (else the entity's) sound source; `true` when there
/// was a lead.
pub fn shear_off_all_leash_connections(
    ents: &mut Entities,
    env: &mut Env<'_>,
    id: EntityId,
    player: Option<EntityId>,
) -> bool {
    let mut tied: Vec<EntityId> = ents
        .all_leashes()
        .filter(|&(_, h)| h == id)
        .map(|(m, _)| m)
        .collect();
    tied.sort_unstable();
    let own = leash_holder(ents, id).is_some();
    if !own && tied.is_empty() {
        return false;
    }
    if own {
        drop_leash(ents, env, id, true);
    }
    for m in tied {
        drop_leash(ents, env, m, true);
    }
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return true;
    };
    let event = crate::game_events::events().shear;
    super::super::animal::entity_game_event(ents, env, id, event, player);
    let source = if player.is_some() {
        SoundSource::Players
    } else {
        ents.mob(id)
            .map_or(SoundSource::Neutral, super::super::MobData::sound_source)
    };
    let block = BlockPos::containing(pos.x, pos.y, pos.z);
    let at = Vec3::new(
        f64::from(block.x) + 0.5,
        f64::from(block.y) + 0.5,
        f64::from(block.z) + 0.5,
    );
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(
        env.out,
        None,
        at,
        names::sound_event::ITEM_SHEARS_SNIP,
        source,
        1.0,
        1.0,
        seed,
    );
    true
}
