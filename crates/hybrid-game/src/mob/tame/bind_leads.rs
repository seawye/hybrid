//! Tying the player's leashed mobs to a fence (`LeadItem.bindPlayerMobs`). Moved out of the
//! parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::names;

/// `LeadItem.useOn` on a fence and `FenceBlock.useWithoutItem` (`LeadItem.bindPlayerMobs`): the
/// player's leashed mobs around the fence get tied to its knot.
pub fn use_lead_on_fence(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    pos: BlockPos,
) -> bool {
    if !is_knot_block(env.data, level.block(pos)) {
        return false;
    }
    bind_player_mobs(ents, Some(level), env, level.network_ids(), player, pos)
}

/// The mobs `LeadItem.bindPlayerMobs` ties to the knot at `pos`: the player's leashed mobs in
/// `Leashable.leashableInArea` (a 32 block cube around the block centre) that
/// `canHaveALeashAttachedTo` the knot.
fn mobs_to_bind(ents: &Entities, player: EntityId, pos: BlockPos) -> Vec<EntityId> {
    let center = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    );
    let area = Aabb::new(
        center.x - 16.0,
        center.y - 16.0,
        center.z - 16.0,
        center.x + 16.0,
        center.y + 16.0,
        center.z + 16.0,
    );
    let mut mine = Vec::new();
    ents.store.for_each_in(&area, false, |id| {
        if ents.leash_holder(id) == Some(player) {
            mine.push(id);
        }
    });
    if mine.is_empty() {
        return mine;
    }
    // `canHaveALeashAttachedTo(knot)`: the knot's box centre within `leashSnapDistance`.
    let knot_center = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.625,
        f64::from(pos.z) + 0.5,
    );
    mine.retain(|&m| {
        let Some(e) = ents.store.get(m) else {
            return false;
        };
        let snap = if e.kind() == hybrid_data::entity::ids::GHAST
            || e.kind() == hybrid_data::entity::ids::HAPPY_GHAST
        {
            16.0
        } else {
            12.0
        };
        let b = e.aabb();
        #[allow(
            clippy::manual_midpoint,
            reason = "Vanilla's `AABB.getCenter` arithmetic, kept bit-exact"
        )]
        let c = Vec3::new(
            (b.min_x + b.max_x) / 2.0,
            (b.min_y + b.max_y) / 2.0,
            (b.min_z + b.max_z) / 2.0,
        );
        c.distance_to_sqr(knot_center).sqrt() <= snap
            && ents.mob(m).is_none_or(|mob| can_be_leashed(ents, m, mob))
    });
    mine
}

/// Whether `FenceBlock.useWithoutItem` (`LeadItem.bindPlayerMobs`) ties any of the player's mobs
/// to the fence at `pos` (`SUCCESS_SERVER`), decided while the player's packet is handled; the
/// tying itself runs with the entities next ([`bind_player_mobs`]). Otherwise it is `PASS` and
/// the held item is used.
#[must_use]
pub fn binds_player_mobs(ents: &Entities, player: EntityId, pos: BlockPos) -> bool {
    !mobs_to_bind(ents, player, pos).is_empty()
}

/// `LeadItem.bindPlayerMobs`: whether any mob got tied (`SUCCESS_SERVER`, else `PASS`).
pub fn bind_player_mobs(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    player: EntityId,
    pos: BlockPos,
) -> bool {
    let center = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    );
    let mine = mobs_to_bind(ents, player, pos);
    // Without a mob to tie, Vanilla discards the knot it just created.
    if mine.is_empty() {
        return false;
    }
    let uuid = crate::seeds::new_entity_uuid(env.seeds);
    let knots = ents.knot_count();
    let knot = knot_at(ents, network_ids, pos, uuid);
    if ents.knot_count() > knots
        && (!crate::gameplay_actions::knot_placed(ents, knot, player, pos)
            || !ents.spawned(level, knot, crate::hooks::codes::spawn_reason::DEFAULT, 0))
    {
        return false;
    }
    for m in mine {
        if crate::gameplay_actions::leash(ents, m, knot, player, 0) {
            set_leashed_to(ents, env, m, knot);
        }
    }
    entity_sound(ents, env, knot, names::sound_event::ITEM_LEAD_TIED);
    crate::output::game_event(
        env.out,
        crate::game_events::events().block_attach,
        center,
        Some(player),
    );
    true
}
