//! `LivingEntity.die` and `ServerPlayer.die` with a player's kill credit: the killer's
//! `awardKillScore` (kill counts, `MOB_KILLS` or `PLAYER_KILLS`, `PLAYER_KILLED_ENTITY`) and a
//! mob's `killedEntity` (`ENTITY_KILLED`) run inside the death, as in Vanilla: a mob's before
//! the drops' spawn events, a player's after them, behind its death message and before its
//! death count.

use std::sync::Arc;

use hybrid_game::hooks::StatEventsExt as _;
use hybrid_game::level::Level;
use hybrid_game::survival::{Effect, Rule};
use hybrid_world::entity::EntityId;

use crate::global::Global;

/// Awards the kills among `effects` at once, before their drops enter the world, in
/// `LivingEntity.die`'s order. A mob's death leaves `effects`: the kill counts and `MOB_KILLS`,
/// the statistic events, the killer's advancement triggers with their events and rewards,
/// then `ENTITY_KILLED`. A player's death sends its death message to the others and, with
/// `forgive_dead_players`, calms the neutral mobs (`tellNeutralMobsThatIDied`); the rest of it
/// follows its drops ([`spawn_with_deaths`]). Each kill is awarded once.
pub(super) fn award_now(
    level: &mut Level,
    global: &Global,
    frame: &Arc<crate::frame::Frame>,
    dimension: &str,
    effects: &mut Vec<Effect>,
) {
    // Read at the first death of a player only: most calls have none, and the rules sit
    // behind a lock.
    let mut forgive = None;
    let mut i = 0;
    while i < effects.len() {
        let Effect::Died {
            victim,
            removed_victim,
            message,
            ..
        } = &mut effects[i]
        else {
            i += 1;
            continue;
        };
        if removed_victim.is_none() && level.entities.player(*victim).is_some() {
            let victim = *victim;
            if let Some(message) = message.take() {
                crate::scoreboard::death_message(
                    &global.parts(),
                    &|m| log::info!("System chat: {}", global.edge.english(m)),
                    &level.entities,
                    victim,
                    &message,
                );
            }
            if *forgive
                .get_or_insert_with(|| global.world.level.rules().bool(Rule::FORGIVE_DEAD_PLAYERS))
            {
                hybrid_game::mob::tell_neutral_mobs_player_died(&mut level.entities, victim);
            }
            i += 1;
            continue;
        }
        let death = effects.remove(i);
        award_mob_kill(level, global, frame, dimension, death);
    }
}

/// Whether `effect` is the death of a player of this world.
fn player_death(level: &Level, effect: &Effect) -> bool {
    matches!(effect, Effect::Died { victim, removed_victim: None, .. }
        if level.entities.player(*victim).is_some())
}

/// `spawn` of the effects after [`award_now`], in parts: each player's death takes its place
/// after its drops, as `ServerPlayer.die` counts the death (`DEATH_COUNT`), awards
/// `ENTITY_KILLED_BY` and the killer's `awardKillScore` after `dropAllDeathLoot`. The deaths
/// leave `effects`, so the delivery does not count them again.
pub(super) fn spawn_with_deaths(
    level: &mut Level,
    global: &Global,
    frame: &Arc<crate::frame::Frame>,
    dimension: &str,
    effects: &mut Vec<Effect>,
    mut spawn: impl FnMut(&mut Level, &[Effect]),
) {
    let deaths: Vec<usize> = (0..effects.len())
        .filter(|&i| player_death(level, &effects[i]))
        .collect();
    if deaths.is_empty() {
        spawn(level, effects);
        return;
    }
    let mut start = 0;
    for &i in &deaths {
        if start < i {
            spawn(level, &effects[start..i]);
        }
        player_died(level, global, frame, dimension, &effects[i]);
        start = i + 1;
    }
    if start < effects.len() {
        spawn(level, &effects[start..]);
    }
    for &i in deaths.iter().rev() {
        effects.remove(i);
    }
}

/// [`spawn_with_deaths`] of a player's death: its death count, then the kill by a player of
/// this world, or `ENTITY_KILLED_BY` of a killer in another world (which gets its part
/// there).
fn player_died(
    level: &mut Level,
    global: &Global,
    frame: &Arc<crate::frame::Frame>,
    dimension: &str,
    death: &Effect,
) {
    let Effect::Died {
        victim,
        killer,
        killer_kind,
        ..
    } = *death
    else {
        return;
    };
    let here = killer.filter(|&k| k != victim);
    let elsewhere = if here.is_some() { None } else { killer_kind };
    let none = crate::scoreboard::died(
        &global.parts(),
        &|m| log::info!("System chat: {}", global.edge.english(m)),
        &mut level.entities,
        victim,
        None,
        (None, elsewhere),
        None,
    );
    debug_assert!(none.is_none(), "a death without its killer awards no kill");
    if let Some(killer) = here {
        award_player_kill(level, global, frame, dimension, victim, killer);
    }
}

/// [`award_now`] of a mob's death.
fn award_mob_kill(
    level: &mut Level,
    global: &Global,
    frame: &Arc<crate::frame::Frame>,
    dimension: &str,
    death: Effect,
) {
    let Effect::Died {
        victim,
        removed_victim,
        killer,
        killer_kind,
        message,
    } = death
    else {
        return;
    };
    let killed = crate::scoreboard::died(
        &global.parts(),
        &|m| log::info!("System chat: {}", global.edge.english(m)),
        &mut level.entities,
        victim,
        removed_victim,
        (killer, killer_kind),
        message.as_ref(),
    );
    let Some(killed) = killed else {
        return;
    };
    let hooks = crate::plugins::hooks(global, dimension);
    let player = killed.0;
    fire_stats(level, &hooks, player);
    settle(level, global, frame, dimension, player);
    crate::scoreboard::award_killed(&mut level.entities, killed);
    fire_stats(level, &hooks, player);
}

/// [`award_now`] of a player killed by the player `killer`.
fn award_player_kill(
    level: &mut Level,
    global: &Global,
    frame: &Arc<crate::frame::Frame>,
    dimension: &str,
    victim: EntityId,
    killer: EntityId,
) {
    // The victim's damage and death triggers (`ENTITY_KILLED_PLAYER`, the killer's
    // `PLAYER_KILLED_ENTITY`) with the entities as they are now.
    let data = level.game_data_arc().cloned();
    hybrid_game::advancements::resolve_combat(
        data.as_deref(),
        &mut level.entities,
        &global.world.level.damage_types,
        victim,
    );
    crate::scoreboard::player_killed(&global.parts(), &mut level.entities, victim, killer);
    let hooks = crate::plugins::hooks(global, dimension);
    for player in [victim, killer] {
        fire_stats(level, &hooks, player);
        settle(level, global, frame, dimension, player);
    }
}

/// The advancement triggers of `player` with their events and rewards, at once.
fn settle(
    level: &mut Level,
    global: &Global,
    frame: &Arc<crate::frame::Frame>,
    dimension: &str,
    player: EntityId,
) {
    let Some(world) = global.world.dimensions.world(dimension) else {
        return;
    };
    let mut env = crate::commands::Env {
        frame: &**frame,
        level,
        global: &global.parts(),
        world,
        others: Vec::new(),
    };
    crate::progress::settle_player(global, &mut env, dimension, player);
}

/// Bukkit's `PlayerStatisticIncrementEvent` of the player's statistic increases so far, at
/// once (Paper fires it inside `awardStat`).
fn fire_stats(level: &mut Level, hooks: &crate::plugins::Hooks<'_>, id: EntityId) {
    let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) else {
        return;
    };
    let listened = hybrid_game::hooks::listened(hooks);
    let Some(mut events) = level
        .entities
        .player_mut(id)
        .and_then(|p| p.stats.prepare_new(listened))
    else {
        return;
    };
    events.fire(hooks, hybrid_game::hooks::HookWorld::of(level), uuid);
    if let Some(p) = level.entities.player_mut(id) {
        p.stats.apply_new(events);
    }
}
