//! `EntitySelector.pushableBy(id)`, the parts beyond the pushed entity's own state: the team
//! collision rules and the plugins' collidable state (Paper's `canCollideWithBukkit`).

use hybrid_world::entity::EntityId;

use crate::scoreboard::TeamPush;
use crate::state::Entities;

/// Keeps the entities of `ids` whose and `id`'s team collision rules and collidable state allow
/// a push.
pub(super) fn retain(
    ents: &Entities,
    teams: Option<&TeamPush>,
    id: EntityId,
    ids: &mut Vec<EntityId>,
) {
    if let Some(teams) = teams {
        let team = |e: EntityId| {
            let uuid = ents.store.get(e).map_or(0, |e| e.uuid());
            teams.team(ents.player(e).map(|p| p.profile.name.as_str()), uuid)
        };
        let own = team(id);
        ids.retain(|&o| TeamPush::may_push(own, team(o)));
    }
    ents.retain_collidable(id, ids);
}
