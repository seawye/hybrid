//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `Player.touch` → `AbstractCubeMob.playerTouch` at the end of the player's `aiStep`
/// ([`crate::mob::living::player_ai_step_end`]): the cubes in its touch `area`
/// ([`crate::mob::living::player_touch_area`]) that deal damage hurt it.
pub fn player_touch(
    level: &Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut crate::mob::MobContext,
    player: EntityId,
    area: &hybrid_base::Aabb,
) {
    // Only mobs react: the players of a crowd are skipped without a look at their boxes.
    let mut cubes = Vec::new();
    ents.store.for_each_non_player_in(area, |id| {
        if ents
            .mob(id)
            .is_some_and(|m| matches!(m.kind, Kind::Slime | Kind::MagmaCube | Kind::SulfurCube))
        {
            cubes.push(id);
        }
    });
    for cube in cubes {
        let mut t = Tick {
            level,
            ents: &mut *ents,
            env: &mut *env,
            cx: &mut *cx,
            id: cube,
        };
        if !t.exists() {
            continue;
        }
        if t.mob_ref().kind == Kind::SulfurCube {
            player_push(level, t.ents, t.env, t.cx, cube, player);
        } else if deals_damage(t.mob_ref()) {
            deal_damage(&mut t, player);
        }
    }
}
