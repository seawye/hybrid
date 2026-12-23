//! The statistic changes of the players' ticks: Bukkit's `PlayerStatisticIncrementEvent`s and
//! the scores of the stat criteria (`Scoreboard.forAllObjectives`).

use hybrid_game::hooks::GameHooks as _;
use hybrid_game::level::Level;
use hybrid_game::player::{PlayerData, display_name};
use hybrid_game::scoreboard::CriteriaKind;
use hybrid_game::stats::{ScoreChange, Stat, StatEvents};
use hybrid_world::entity::EntityId;

use crate::global::Global;
use hybrid_game::hooks::StatEventsExt as _;

/// A player's name, UUID and statistic changes.
pub(crate) type PlayerScores = (String, u128, Vec<(Stat, ScoreChange)>);

/// The `PlayerStatisticIncrementEvent`s [`take_scores`] prepared: the player, the index of
/// its entry in the scores and the events.
pub(super) type PendingStats = Vec<(EntityId, usize, StatEvents)>;

/// The statistic changes of `player` since the last call into `scores`; the Bukkit
/// `PlayerStatisticIncrementEvent`s of its increases go into `fire`, for [`fire_scores`]
/// once the players are back in the world.
pub(super) fn take_scores(
    hooks: &crate::plugins::Hooks<'_>,
    id: EntityId,
    uuid: u128,
    player: &mut PlayerData,
    scores: &mut Vec<PlayerScores>,
    fire: &mut PendingStats,
) {
    let mut changes = player.stats.take_score_changes();
    if changes.is_empty() {
        return;
    }
    if let Some(events) = player
        .stats
        .prepare_increases(&mut changes, hybrid_game::hooks::listened(hooks))
    {
        fire.push((id, scores.len(), events));
    }
    scores.push((player.profile.name.clone(), uuid, changes));
}

/// Fires the events [`take_scores`] prepared with every player back in the world and gives
/// the kept increases back to their scores.
pub(super) fn fire_scores(
    level: &mut Level,
    hooks: &crate::plugins::Hooks<'_>,
    scores: &mut Vec<PlayerScores>,
    fire: PendingStats,
) {
    for (id, score, mut events) in fire {
        let Some((_, uuid, changes)) = scores.get_mut(score) else {
            continue;
        };
        events.fire(hooks, hybrid_game::hooks::HookWorld::of(level), *uuid);
        if let Some(p) = level.entities.player_mut(id) {
            changes.append(&mut p.stats.apply(events));
        }
    }
    scores.retain(|(_, _, changes)| !changes.is_empty());
}

/// `updateScoreForCriteria` of the statistics the players' `doTick` awarded (the time
/// statistics of every tick): Vanilla changes the scores at once, so they are in place before
/// the next tick's commands and functions read them.
pub(super) fn apply_tick_scores(level: &mut Level, global: &Global, dimension: &str) {
    let hooks = crate::plugins::hooks(global, dimension);
    // Without a statistic objective and a plugin listening for the increases, the changes
    // change nothing: dropped in place, without taking and handing them on.
    if !hooks.wants(hybrid_game::hooks::EventKind::PlayerStatistic) && !has_stat_objectives(global)
    {
        let ids: Vec<EntityId> = level.entities.all_players().map(|(id, _)| id).collect();
        for id in ids {
            if level.entities.store.get(id).is_some()
                && let Some(player) = level.entities.player_mut(id)
            {
                player.stats.discard_score_changes();
            }
        }
        return;
    }
    let mut players = level.entities.lend_players();
    let mut scores = Vec::new();
    let mut fire = Vec::new();
    for (id, player) in players.iter_mut() {
        if let Some(entity) = level.entities.store.get(id) {
            take_scores(&hooks, id, entity.uuid(), player, &mut scores, &mut fire);
        }
    }
    level.entities.restore_players(players);
    fire_scores(level, &hooks, &mut scores, fire);
    apply_scores(global, scores);
}

/// Whether an objective counts a statistic ([`apply_scores`] changes nothing without one).
pub(super) fn has_stat_objectives(global: &Global) -> bool {
    global
        .systems
        .game
        .scoreboard()
        .objectives()
        .any(|o| matches!(o.criteria, CriteriaKind::Stat(_)))
}

/// `forAllObjectives(stat, player, ...)` for the statistic changes of the tick.
pub(crate) fn apply_scores(global: &Global, scores: Vec<PlayerScores>) {
    if scores.is_empty() {
        return;
    }
    let mut board = global.systems.game.scoreboard();
    let objectives: Vec<(String, String)> = board
        .objectives()
        .filter_map(|o| match &o.criteria {
            CriteriaKind::Stat(name) => Some((name.clone(), o.name.clone())),
            _ => None,
        })
        .collect();
    if objectives.is_empty() {
        return;
    }
    for (holder, uuid, changes) in scores {
        let display = display_name(&holder, uuid);
        for (stat, change) in changes {
            let criteria = stat.name();
            for (_, objective) in objectives.iter().filter(|(c, _)| *c == criteria) {
                match change {
                    ScoreChange::Add(n) => {
                        let value = board.score(&holder, objective).map_or(0, |s| s.value);
                        board.set_score(&holder, objective, value.wrapping_add(n), Some(&display));
                    }
                    // `ScoreAccess.reset` sets the score to 0; it does not remove it.
                    ScoreChange::Reset => {
                        board.set_score(&holder, objective, 0, Some(&display));
                    }
                    ScoreChange::Set(n) => {
                        board.set_score(&holder, objective, n, Some(&display));
                    }
                }
            }
        }
    }
}
