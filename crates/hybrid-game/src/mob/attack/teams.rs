//! Teams and allies (`Entity.isAlliedTo`, `Player.canHarmPlayer`): who may hurt whom.

use hybrid_world::entity::EntityId;

use crate::state::Entities;
use crate::state::context::Env;

/// `Entity.getTeam`: the scoreboard team of a player (its name holds the score) or of another
/// entity (its UUID).
pub fn team_of(
    ents: &Entities,
    env: &Env<'_>,
    id: EntityId,
) -> Option<crate::scoreboard::TeamFacts> {
    let holder = match ents.player(id) {
        Some(p) => p.profile.name.clone(),
        None => hybrid_protocol::types::Uuid(ents.store.get(id)?.uuid()).to_string(),
    };
    (env.entity_team)(&holder)
}

/// `Entity.considersEntityAsAlly(other)`: the same team; a tamed wolf, cat, parrot or
/// nautilus stands by its owner and the owner's allies (`TamableAnimal`), an allay by the
/// player it likes.
fn considers_ally(ents: &Entities, env: &Env<'_>, id: EntityId, other: EntityId) -> bool {
    use crate::mob::Kind;
    if let Some(m) = ents.mob(id) {
        let tamable = matches!(
            m.kind,
            Kind::Wolf | Kind::Cat | Kind::Parrot | Kind::Nautilus | Kind::ZombieNautilus
        );
        if tamable
            && m.tame
            && let Some(owner) = crate::mob::tame::owner_of(ents, m)
        {
            return other == owner || considers_ally(ents, env, owner, other);
        }
        if m.kind == Kind::Allay
            && ents.player(other).is_some()
            && crate::mob::fam::mount::ai::liked_player(m)
                .is_some_and(|u| ents.store.get(other).is_some_and(|e| e.uuid() == u))
        {
            return true;
        }
        if crate::mob::fam::illager::is_illager(m.kind) {
            if m.kind == Kind::Evoker && other == id {
                return true;
            }
            if illager_considers_ally(ents, env, id, other) {
                return true;
            }
            // `Evoker.considersEntityAsAlly`: the vexes of this evoker or of an ally.
            if m.kind == Kind::Evoker
                && let Some(v) = ents.mob(other)
                && v.kind == Kind::Vex
                && let Some(root) = crate::mob::fam::illager::st(v)
                    .owner
                    .and_then(|u| ents.store.by_uuid(u))
            {
                return root == id || illager_considers_ally(ents, env, id, root);
            }
            return false;
        }
    }
    same_team(ents, env, id, other)
}

/// `AbstractIllager.considersEntityAsAlly`: the same team, or `#illager_friends` when neither
/// has a team.
fn illager_considers_ally(ents: &Entities, env: &Env<'_>, id: EntityId, other: EntityId) -> bool {
    if same_team(ents, env, id, other) {
        return true;
    }
    let friend = ents.mob(other).is_some_and(|o| {
        crate::tags::entity_known(
            env.data,
            o.kind.type_id(),
            hybrid_data::tags::entity_type::ILLAGER_FRIENDS,
        )
        .unwrap_or_else(|| crate::mob::fam::illager::is_illager(o.kind))
    });
    friend && team_of(ents, env, id).is_none() && team_of(ents, env, other).is_none()
}

/// `isAlliedTo(other.getTeam())`: both in the same team.
fn same_team(ents: &Entities, env: &Env<'_>, id: EntityId, other: EntityId) -> bool {
    team_of(ents, env, id)
        .is_some_and(|t| team_of(ents, env, other).is_some_and(|o| o.name == t.name))
}

/// `Entity.isAlliedTo(other)`.
pub fn is_allied(ents: &Entities, env: &Env<'_>, a: EntityId, b: EntityId) -> bool {
    a == b || considers_ally(ents, env, a, b) || considers_ally(ents, env, b, a)
}

/// `Entity.doTeamsAllowDamage(other)` of an entity in `team` (its [`team_of`]): without a
/// team, or towards other teams, always; within its team only with friendly fire.
pub fn teams_allow_damage(
    ents: &Entities,
    env: &Env<'_>,
    team: Option<&crate::scoreboard::TeamFacts>,
    other: EntityId,
) -> bool {
    let Some(team) = team else {
        return true;
    };
    team.friendly_fire || team_of(ents, env, other).is_none_or(|t| t.name != team.name)
}

/// [`can_harm_player`] of `player` by the player `other` in another world, by the team of
/// its name.
pub fn can_harm_player_elsewhere(
    ents: &Entities,
    env: &Env<'_>,
    player: EntityId,
    other: u128,
) -> bool {
    if !env.rules.bool(crate::rules::Rule::PVP) {
        return false;
    }
    let Some(team) = team_of(ents, env, player) else {
        return true;
    };
    team.friendly_fire
        || ents
            .elsewhere
            .name(other)
            .and_then(|n| (env.entity_team)(&n))
            .is_none_or(|t| t.name != team.name)
}

/// `ServerPlayer.canHarmPlayer(target)`: the pvp rule, then `doTeamsAllowDamage` (members of
/// one team hurt each other only with friendly fire).
pub fn can_harm_player(
    ents: &Entities,
    env: &Env<'_>,
    attacker: EntityId,
    target: EntityId,
) -> bool {
    if !env.rules.bool(crate::rules::Rule::PVP) {
        return false;
    }
    let Some(team) = team_of(ents, env, attacker) else {
        return true;
    };
    team.friendly_fire || team_of(ents, env, target).is_none_or(|t| t.name != team.name)
}
