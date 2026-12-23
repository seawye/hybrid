//! `/advancement (grant|revoke)` (Vanilla's `AdvancementCommands`). Players in other worlds
//! are changed there and count as changed for every advancement.

use std::sync::Arc;

use crate::syntax::AdvancementMode;
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Args};
use hybrid_game::advancements::{Advancement, Advancements, Grant};
use hybrid_game::level::Level;
use hybrid_protocol::text::{Arg, Component};
use hybrid_world::entity::EntityId;

use super::Env;
use super::select;
use super::source::CommandSource;
use super::tracker::Tracker;

fn missing(name: &str) -> CommandError {
    CommandError::new(
        "command.exception",
        vec![ErrArg::Str(format!("missing argument {name}"))],
    )
}

/// `AdvancementCommands.getAdvancements`: the advancement with its parents and/or descendants.
fn advancements(set: &Advancements, index: u32, mode: AdvancementMode) -> Vec<u32> {
    let in_tree = set.get(index).is_some_and(|a| a.in_tree);
    let (parents, children) = match mode {
        AdvancementMode::From => (false, true),
        AdvancementMode::Until => (true, false),
        AdvancementMode::Through => (true, true),
        _ => (false, false),
    };
    let mut out = Vec::new();
    if in_tree && parents {
        out.extend(set.parents(index));
    }
    out.push(index);
    if in_tree && children {
        set.descendants(index, &mut out);
    }
    out
}

/// `Action.perform`/`performCriterion` on one player of `env`'s level: the advancements (or
/// the one criterion) that changed, each completed one rewarded right after it, as Vanilla's
/// `award` does. `show` is false for `grant everything`, which sends its changes without
/// toasts.
pub fn perform_on(
    env: &mut Env<'_>,
    id: EntityId,
    action: Grant,
    list: &[u32],
    criterion: Option<u16>,
    show: bool,
) -> i32 {
    // Grants ask the plugins in `award` (the progress's grant gate).
    let watch = matches!(action, Grant::Revoke)
        && [
            hybrid_game::hooks::EventKind::PlayerAdvancementCriterionRevoke,
            hybrid_game::hooks::EventKind::PlayerAdvancementRevoke,
        ]
        .iter()
        .any(|&k| env.level.hooks_for(k).is_some());
    if watch {
        return revoke_with_events(env.level, id, list, criterion, show);
    }
    if !show {
        flush(env.level, id, true);
    }
    let mut count = 0i32;
    let hooks = env.level.hooks().cloned();
    for &index in list {
        if let (Some(hooks), Grant::Grant) = (hooks.as_deref(), action) {
            let Some(changed) = grant_in(env.level, id, index, criterion, hooks) else {
                break;
            };
            count = count.saturating_add(i32::from(changed));
            if env
                .level
                .entities
                .player(id)
                .is_some_and(|p| p.advancements.has_completed())
            {
                env.frame.grant_rewards(env, id);
            }
            continue;
        }
        let Some(player) = env.level.entities.player_mut(id) else {
            break;
        };
        let advancements = &mut player.advancements;
        let changed = match (criterion, action) {
            (Some(c), Grant::Grant) => advancements.award(index, c),
            (Some(c), Grant::Revoke) => advancements.revoke(index, c),
            (None, action) => advancements.perform(action, index),
        };
        count = count.saturating_add(i32::from(changed));
        if advancements.has_completed() {
            env.frame.grant_rewards(env, id);
        }
    }
    if !show {
        flush(env.level, id, false);
    }
    count
}

/// The grant of `criterion` (all criteria for `None`) of the advancement `index` to the player
/// `id` with plugins loaded: their award events see the world with the player in it. `None`
/// when the player is gone.
fn grant_in(
    level: &mut Level,
    id: EntityId,
    index: u32,
    criterion: Option<u16>,
    hooks: &(dyn hybrid_game::hooks::GameHooks + Send),
) -> Option<bool> {
    let uuid = level.entities.store.get(id)?.uuid();
    let row = level.entities.player_row(id)?;
    let mut players = level.entities.lend_players();
    let changed = players.get_mut(row).map(|player| {
        let hybrid_game::player::PlayerData {
            advancements,
            inventory,
            survival,
            connection,
            game_mode,
            ..
        } = player;
        let attributes =
            hybrid_game::player::lent_attributes(uuid, *game_mode, survival, inventory, connection);
        let world = hybrid_game::hooks::HookWorld::of(level)
            .with_player(uuid, inventory)
            .with_attributes(Some(attributes));
        let site = hybrid_game::hooks::AwardIn(hooks, world);
        let events = Some(&site as &dyn hybrid_game::advancements::AwardWorld);
        match criterion {
            Some(c) => advancements.award_in(index, c, events),
            None => advancements.perform_in(Grant::Grant, index, events),
        }
    });
    level.entities.restore_players(players);
    changed
}

/// `flushDirty` of the player `id`'s progress (`show`: with toasts).
fn flush(level: &mut Level, id: EntityId, show: bool) {
    if let Some(player) = level.entities.player_mut(id)
        && let Some(packet) = player.advancements.flush(show)
    {
        player.connection.sink.send(&packet);
    }
}

/// Per advancement before a revoke: its index, id, whether it is done, and its criteria with
/// index, name and whether done.
type Before = (u32, String, bool, Vec<(u16, String, bool)>);

/// [`perform_on`] of a revoke with the advancement events of plugins: revoked criteria and
/// advancements are told after (`PLAYER_ADVANCEMENT_CRITERION_REVOKE`,
/// `PLAYER_ADVANCEMENT_REVOKE`).
fn revoke_with_events(
    level: &mut Level,
    id: EntityId,
    list: &[u32],
    criterion: Option<u16>,
    show: bool,
) -> i32 {
    use hybrid_game::hooks::Event;
    let Some(player) = level.entities.player(id) else {
        return 0;
    };
    let uuid = level.entities.store.get(id).map_or(0, |e| e.uuid());
    let progress = &player.advancements;
    let set = Arc::clone(progress.advancements());
    // Per advancement: its id, whether it is done, its criteria with names and whether done.
    let before: Vec<Before> = list
        .iter()
        .filter_map(|&index| {
            let a = set.get(index)?;
            let criteria = a
                .criteria
                .iter()
                .enumerate()
                .filter_map(|(c, cr)| {
                    let c = u16::try_from(c).ok()?;
                    criterion
                        .is_none_or(|only| only == c)
                        .then(|| (c, cr.name.clone(), progress.criterion_done(index, c)))
                })
                .collect();
            Some((index, a.id.clone(), progress.is_done(index), criteria))
        })
        .collect();
    let Some(player) = level.entities.player_mut(id) else {
        return 0;
    };
    let sink = Arc::clone(&player.connection.sink);
    let advancements = &mut player.advancements;
    if !show && let Some(packet) = advancements.flush(true) {
        sink.send(&packet);
    }
    let mut count = 0i32;
    let mut revoked: Vec<Event> = Vec::new();
    for (index, adv, done, criteria) in &before {
        let changed = match criterion {
            Some(c) => advancements.revoke(*index, c),
            None => advancements.perform(Grant::Revoke, *index),
        };
        for (c, name, c_done) in criteria {
            if *c_done && !advancements.criterion_done(*index, *c) {
                revoked.push(Event {
                    entity: uuid,
                    key: adv.clone(),
                    text: name.clone(),
                    ..Event::new(hybrid_game::hooks::EventKind::PlayerAdvancementCriterionRevoke)
                });
            }
        }
        if *done && !advancements.is_done(*index) {
            revoked.push(Event {
                entity: uuid,
                key: adv.clone(),
                ..Event::new(hybrid_game::hooks::EventKind::PlayerAdvancementRevoke)
            });
        }
        count = count.saturating_add(i32::from(changed));
    }
    if !show && let Some(packet) = advancements.flush(false) {
        sink.send(&packet);
    }
    for ev in revoked {
        let kind = ev.kind;
        hybrid_game::block::hook_events_fire(level, kind, |_| ev);
    }
    count
}

/// `/advancement (grant|revoke) <targets> (only|from|until|through|everything) ...`.
pub fn advancement(
    grant: bool,
    mode: AdvancementMode,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let set = env.global.systems.game.advancements();
    let selector = args.selector("targets").ok_or_else(|| missing("targets"))?;
    let players = select::many(env, source, selector)?;
    let action = if grant { Grant::Grant } else { Grant::Revoke };
    let (list, criterion) = if mode == AdvancementMode::Everything {
        (set.iter().map(|(i, _)| i).collect(), None)
    } else {
        let id = args
            .identifier("advancement")
            .ok_or_else(|| missing("advancement"))?;
        let index = set.index(id).ok_or_else(|| {
            CommandError::new(
                "advancement.advancementNotFound",
                vec![ErrArg::Str(id.clone())],
            )
        })?;
        let a = set.get(index).ok_or_else(|| missing("advancement"))?;
        let criterion = if mode == AdvancementMode::Criterion {
            let name = args
                .string("criterion")
                .ok_or_else(|| missing("criterion"))?;
            let c = a.criterion(name).ok_or_else(|| {
                CommandError::new(
                    "commands.advancement.criterionNotFound",
                    vec![
                        ErrArg::Component(Box::new(a.name())),
                        ErrArg::Str(name.clone()),
                    ],
                )
            })?;
            Some((c, name.clone()))
        } else {
            None
        };
        (advancements(&set, index, mode), criterion)
    };
    let show = !(grant && mode == AdvancementMode::Everything);
    let criterion_index = criterion.as_ref().map(|(c, _)| *c);
    let mut tracker = Tracker::<Component>::default();
    for player in &players {
        let here = env.at_target(player, |env, player| {
            let id = player.entity?;
            Some(perform_on(env, id, action, &list, criterion_index, show))
        });
        let count = if let Some(count) = here {
            count
        } else {
            let (uuid, targets) = (player.uuid, list.clone());
            env.frame.run_in_world(player.world, move |w| {
                let world = w.id();
                let (level, frame) = w.level_and_frame();
                let global = frame.parts();
                let Some(id) = select::find_uuid(&level.entities, uuid) else {
                    return;
                };
                let mut env = Env {
                    frame,
                    level,
                    global: &global,
                    world,
                    others: crate::OtherLevels::none(),
                };
                perform_on(&mut env, id, action, &targets, criterion_index, show);
            });
            if criterion_index.is_some() {
                1
            } else {
                i32::try_from(list.len()).unwrap_or(i32::MAX)
            }
        };
        tracker.track(&player.display(env.global), count);
    }
    // The triggers the rewards fired (unlocked recipes) run at once, like Vanilla's.
    let global = env.global;
    env.frame
        .settle_advancements(env, super::entities_cmd::dimension_of(global, env.world));
    // The messages name the criterion and/or the advancement (one) or count them (many).
    let only = (list.len() == 1)
        .then(|| list.first().and_then(|&i| set.get(i)))
        .flatten()
        .map(Advancement::name);
    let (what, mut err_args, mut args) = match (criterion, only) {
        (Some((_, name)), Some(a)) => (
            "criterion",
            vec![
                ErrArg::Str(name.clone()),
                ErrArg::Component(Box::new(a.clone())),
            ],
            vec![Arg::String(name), Arg::from(a)],
        ),
        (_, Some(a)) => (
            "one",
            vec![ErrArg::Component(Box::new(a.clone()))],
            vec![Arg::from(a)],
        ),
        _ => {
            let count = i32::try_from(list.len()).unwrap_or(i32::MAX);
            ("many", vec![ErrArg::Int(count)], vec![Arg::Int(count)])
        }
    };
    if tracker.total() == 0 {
        let (one, n) = tracker.pick(true);
        err_args.push(match one {
            Some(player) => ErrArg::Component(Box::new(player.clone())),
            None => ErrArg::Int(n),
        });
        return Err(CommandError::new(
            feedback_key(grant, what, one.is_some(), false),
            err_args,
        ));
    }
    tracker.feedback(source, env, true, false, None, |one, n, _| {
        args.push(match one {
            Some(player) => Arg::from(player.clone()),
            None => Arg::Int(n),
        });
        Component::translatable_args(feedback_key(grant, what, one.is_some(), true), args)
    })
}

/// `commands.advancement.<grant|revoke>.<one|many|criterion>.to.<one|many>.<success|failure>`.
fn feedback_key(grant: bool, what: &str, one_player: bool, success: bool) -> &'static str {
    macro_rules! keys {
        ($action:literal) => {
            match (what, one_player, success) {
                ("criterion", true, true) => concat!(
                    "commands.advancement.",
                    $action,
                    ".criterion.to.one.success"
                ),
                ("criterion", true, false) => concat!(
                    "commands.advancement.",
                    $action,
                    ".criterion.to.one.failure"
                ),
                ("criterion", false, true) => concat!(
                    "commands.advancement.",
                    $action,
                    ".criterion.to.many.success"
                ),
                ("criterion", false, false) => concat!(
                    "commands.advancement.",
                    $action,
                    ".criterion.to.many.failure"
                ),
                ("one", true, true) => {
                    concat!("commands.advancement.", $action, ".one.to.one.success")
                }
                ("one", true, false) => {
                    concat!("commands.advancement.", $action, ".one.to.one.failure")
                }
                ("one", false, true) => {
                    concat!("commands.advancement.", $action, ".one.to.many.success")
                }
                ("one", false, false) => {
                    concat!("commands.advancement.", $action, ".one.to.many.failure")
                }
                (_, true, true) => {
                    concat!("commands.advancement.", $action, ".many.to.one.success")
                }
                (_, true, false) => {
                    concat!("commands.advancement.", $action, ".many.to.one.failure")
                }
                (_, false, true) => {
                    concat!("commands.advancement.", $action, ".many.to.many.success")
                }
                (_, false, false) => {
                    concat!("commands.advancement.", $action, ".many.to.many.failure")
                }
            }
        };
    }
    if grant {
        keys!("grant")
    } else {
        keys!("revoke")
    }
}
