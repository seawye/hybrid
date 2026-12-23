//! The survival commands: `time` on the world clocks, `weather`, `gamerule` and `kill`.

use hybrid_command::error::{Arg as ErrArg, CommandError};
use hybrid_data::names;
use hybrid_data::registry::qualify;
use hybrid_game::level::{Level, WorldValues};
use hybrid_game::survival::{
    MoveResult, RAIN_DELAY, RAIN_DURATION, Rule, RuleType, THUNDER_DURATION,
    weather_sample as sample,
};
use hybrid_protocol::text::{Arg, Component};

use super::Env;
use super::select::Target;
use super::source::CommandSource;
use crate::Parts;
use crate::world_sync::{clock_update, full_time_sync};

fn error(key: &'static str, args: Vec<ErrArg>) -> CommandError {
    CommandError::new(key, args)
}

/// `TimeCommand.wrapTime`.
fn wrap_time(ticks: i64) -> i32 {
    i32::try_from(ticks % i64::from(i32::MAX)).unwrap_or(0)
}

/// The clock a `time` command works on: `of <clock>` or the default clock of the source's
/// dimension (`getDefaultClock`).
pub fn clock(
    source: &CommandSource,
    global: &Parts<'_>,
    named: Option<&str>,
) -> Result<(usize, String), CommandError> {
    let values = global.world.values(source.world);
    if let Some(name) = named {
        let id = qualify(name).into_owned();
        values
            .clocks()
            .index(&id)
            .map(|i| (i, id.clone()))
            .ok_or_else(|| {
                error(
                    "argument.resource.not_found",
                    vec![
                        ErrArg::Str(id),
                        ErrArg::Str(names::registry::WORLD_CLOCK.to_owned()),
                    ],
                )
            })
    } else {
        let dimension = global.world.dimensions.name_or_overworld(source.world);
        let clock = global.world.dimensions.default_clock(source.world);
        match clock {
            Some(i) => {
                let id = values
                    .clocks()
                    .clocks
                    .get(i)
                    .map(|c| c.id.clone())
                    .unwrap_or_default();
                Ok((i, id))
            }
            None => Err(error(
                "commands.time.no_default_clock",
                vec![ErrArg::Str(dimension.to_owned())],
            )),
        }
    }
}

/// Sends the changed clock of `world` to the players on it (`modifyClock`).
pub fn clock_changed(global: &Parts<'_>, world: crate::WorldId, clock: usize) {
    crate::world_sync::broadcast_time(global, world, &clock_update(global.world, world, clock));
}

/// `TIME_SKIP` (Bukkit's `TimeSkipEvent`, reason `COMMAND`) of `ticks`: the ticks to skip
/// (`None` when a plugin cancelled it).
fn time_skip_event(source: &CommandSource, level: Option<&Level>, ticks: i64) -> Option<i64> {
    if !source
        .frame
        .wants_event(hybrid_abi::events::event::TIME_SKIP)
    {
        return Some(ticks);
    }
    let mut ev = hybrid_game::hooks::Event {
        value: ticks,
        cause: hybrid_abi::events::time_skip_reason::COMMAND,
        ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::TimeSkip)
    };
    source.frame.fire_event(source.world, level, &mut ev);
    (!ev.cancelled).then_some(ev.value)
}

/// `time set <time>`.
pub fn time_set(
    source: &CommandSource,
    (global, level): (&Parts<'_>, Option<&Level>),
    (clock, name): (usize, String),
    ticks: i32,
) -> Result<i32, CommandError> {
    {
        let clocks = global.world.values(source.world).clocks();
        let current = clocks.total_ticks(clock);
        if current == i64::from(ticks) {
            return Err(error(
                "commands.time.set.already_at_time",
                vec![ErrArg::Str(name), ErrArg::Int(ticks)],
            ));
        }
        drop(clocks);
        let Some(skip) = time_skip_event(source, level, i64::from(ticks) - current) else {
            return Ok(0);
        };
        global
            .world
            .values(source.world)
            .clocks()
            .set_total_ticks(clock, current.saturating_add(skip));
    }
    clock_changed(global, source.world, clock);
    source.send_success(
        global,
        Component::translatable_args(
            "commands.time.set.absolute",
            vec![Arg::String(name), Arg::Long(i64::from(ticks))],
        ),
        true,
    );
    Ok(ticks)
}

/// `time add <time>`.
pub fn time_add(
    source: &CommandSource,
    (global, level): (&Parts<'_>, Option<&Level>),
    (clock, name): (usize, String),
    ticks: i32,
) -> i32 {
    let Some(skip) = time_skip_event(source, level, i64::from(ticks)) else {
        return 0;
    };
    let ticks = i32::try_from(skip).unwrap_or(ticks);
    let total = {
        let mut clocks = global.world.values(source.world).clocks();
        clocks.add_ticks(clock, ticks);
        clocks.total_ticks(clock)
    };
    clock_changed(global, source.world, clock);
    source.send_success(
        global,
        Component::translatable_args(
            "commands.time.set.absolute",
            vec![Arg::String(name), Arg::Long(total)],
        ),
        true,
    );
    wrap_time(total)
}

/// `time set <timemarker>`.
pub fn time_set_marker(
    source: &CommandSource,
    (global, level): (&Parts<'_>, Option<&Level>),
    (clock, name): (usize, String),
    marker: &str,
) -> Result<i32, CommandError> {
    let marker = qualify(marker).into_owned();
    let (result, before, mut total) = {
        let mut clocks = global.world.values(source.world).clocks();
        let before = clocks.total_ticks(clock);
        let result = clocks.move_to_marker(clock, &marker);
        (result, before, clocks.total_ticks(clock))
    };
    // Paper's `TimeSkipEvent` of the move: cancelled, the clock stays; changed, it moves by the
    // plugin's amount.
    if matches!(result, MoveResult::Moved) {
        let moved = total.saturating_sub(before);
        let skip = time_skip_event(source, level, moved).unwrap_or(0);
        if skip != moved {
            total = before.saturating_add(skip);
            global
                .world
                .values(source.world)
                .clocks()
                .set_total_ticks(clock, total);
        }
    }
    // `ServerClockManager.modifyClock` sends the clock whatever the marker did.
    clock_changed(global, source.world, clock);
    match result {
        MoveResult::NoTimeMarkerFound => Err(error(
            "commands.time.no_time_marker_found",
            vec![ErrArg::Str(marker), ErrArg::Str(name)],
        )),
        MoveResult::NotMoved => Err(error(
            "commands.time.set.already_at_time_marker",
            vec![ErrArg::Str(name), ErrArg::Str(marker)],
        )),
        MoveResult::Moved => {
            source.send_success(
                global,
                Component::translatable_args(
                    "commands.time.set.time_marker",
                    vec![Arg::String(name), Arg::String(marker)],
                ),
                true,
            );
            Ok(wrap_time(total))
        }
    }
}

/// `time pause` and `time resume`.
pub fn time_pause(
    source: &CommandSource,
    global: &Parts<'_>,
    (clock, name): (usize, String),
    paused: bool,
) -> Result<i32, CommandError> {
    {
        let mut clocks = global.world.values(source.world).clocks();
        let Some(c) = clocks.clocks.get_mut(clock) else {
            return Ok(0);
        };
        if c.paused == paused {
            let key = if paused {
                "commands.time.pause.already_paused"
            } else {
                "commands.time.pause.already_running"
            };
            return Err(error(key, vec![ErrArg::Str(name)]));
        }
        c.paused = paused;
    }
    clock_changed(global, source.world, clock);
    let key = if paused {
        "commands.time.pause"
    } else {
        "commands.time.resume"
    };
    source.send_success(
        global,
        Component::translatable_args(key, vec![Arg::String(name)]),
        true,
    );
    Ok(1)
}

/// `time rate <rate>`.
pub fn time_rate(
    source: &CommandSource,
    global: &Parts<'_>,
    (clock, name): (usize, String),
    rate: f32,
) -> Result<i32, CommandError> {
    {
        let mut clocks = global.world.values(source.world).clocks();
        let Some(c) = clocks.clocks.get_mut(clock) else {
            return Ok(0);
        };
        if c.rate == rate {
            return Err(error(
                "commands.time.rate.already_same",
                vec![ErrArg::Str(name), ErrArg::Float(rate)],
            ));
        }
        c.rate = rate;
    }
    clock_changed(global, source.world, clock);
    source.send_success(
        global,
        Component::translatable_args(
            "commands.time.rate",
            vec![Arg::String(name), Arg::Float(rate)],
        ),
        true,
    );
    Ok(1)
}

/// `time query time`.
pub fn time_query(
    source: &CommandSource,
    global: &Parts<'_>,
    (clock, name): (usize, String),
) -> i32 {
    let total = global
        .world
        .values(source.world)
        .clocks()
        .total_ticks(clock);
    source.send_success(
        global,
        Component::translatable_args(
            "commands.time.query.absolute",
            vec![Arg::String(name), Arg::Long(total)],
        ),
        false,
    );
    wrap_time(total)
}

/// `time query <timeline> [repetition]`.
pub fn time_timeline(
    source: &CommandSource,
    global: &Parts<'_>,
    (clock, name): (usize, String),
    timeline: &str,
    repetition: bool,
) -> Result<i32, CommandError> {
    let timeline = qualify(timeline).into_owned();
    let value = {
        let clocks = global.world.values(source.world).clocks();
        let Some(info) = clocks.timeline(&timeline) else {
            return Err(error(
                "argument.resource.not_found",
                vec![
                    ErrArg::Str(timeline),
                    ErrArg::Str(names::registry::TIMELINE.to_owned()),
                ],
            ));
        };
        if info.clock != clock {
            return Err(error(
                "commands.time.wrong_timeline_for_clock",
                vec![ErrArg::Str(timeline), ErrArg::Str(name)],
            ));
        }
        let total = clocks.total_ticks(clock);
        if repetition {
            info.period_count(total)
        } else {
            info.current_ticks(total)
        }
    };
    let key = if repetition {
        "commands.time.query.timeline.repetitions"
    } else {
        "commands.time.query.timeline"
    };
    source.send_success(
        global,
        Component::translatable_args(key, vec![Arg::String(timeline), Arg::Long(value)]),
        false,
    );
    Ok(wrap_time(value))
}

/// The kinds of `weather`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    Clear,
    Rain,
    Thunder,
}

/// `weather clear|rain|thunder [<duration>]` (`setWeatherParameters`).
pub fn weather(
    source: &CommandSource,
    env: &mut super::Env<'_>,
    kind: Weather,
    duration: Option<i32>,
) -> i32 {
    let global = env.global;
    let key = match kind {
        Weather::Clear => "commands.weather.set.clear",
        Weather::Rain => "commands.weather.set.rain",
        Weather::Thunder => "commands.weather.set.thunder",
    };
    // `getDuration`: the default distribution draws from the source level's random.
    let range = match kind {
        Weather::Clear => RAIN_DELAY,
        Weather::Rain => RAIN_DURATION,
        Weather::Thunder => THUNDER_DURATION,
    };
    let ticks =
        duration.or_else(|| (source.world == env.world).then(|| sample(range, env.level.random())));
    let before = global.world.values(source.world).weather().clone();
    set_weather(global, source.world, kind, ticks);
    weather_command_event(
        source,
        (global, env.level_ref(source.world).as_deref()),
        &before,
    );
    source.send_success(global, Component::translatable(key, vec![]), true);
    duration.unwrap_or(-1)
}

/// Bukkit's `WeatherChangeEvent` and `ThunderChangeEvent` (cause `COMMAND`) of `weather`,
/// fired after the change as Paper's `setRaining` and `setThundering` do: cancelled, the old
/// weather comes back.
fn weather_command_event(
    source: &CommandSource,
    (global, level): (&Parts<'_>, Option<&Level>),
    before: &hybrid_game::survival::WeatherData,
) {
    if !source
        .frame
        .wants_event(hybrid_abi::events::event::WEATHER_CHANGE)
    {
        return;
    }
    let (raining, thundering) = {
        let now = global.world.values(source.world).weather();
        (now.raining, now.thundering)
    };
    if (raining, thundering) == (before.raining, before.thundering) {
        return;
    }
    let mut ev = hybrid_game::hooks::Event {
        cause: crate::world_sync::weather_code(raining, thundering),
        extra: i64::from(crate::world_sync::weather_code(
            before.raining,
            before.thundering,
        )),
        value: i64::from(hybrid_abi::events::weather_cause::COMMAND),
        flags: crate::world_sync::thunder_bits(before.thundering, thundering),
        ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::WeatherChange)
    };
    source.frame.fire_event(source.world, level, &mut ev);
    if ev.cancelled {
        *global.world.values(source.world).weather() = before.clone();
    }
}

/// `setWeatherParameters` of `world` as `/weather` sets them: `None` samples Vanilla's duration.
pub fn set_weather(
    global: &Parts<'_>,
    world: crate::WorldId,
    kind: Weather,
    duration: Option<i32>,
) {
    let mut random =
        hybrid_base::random::LegacyRandom::new(global.world.level.game_time() ^ 0x5DEE_CE66);
    let mut sampled = |range| duration.unwrap_or_else(|| sample(range, &mut random));
    let mut data = global.world.values(world).weather();
    match kind {
        Weather::Clear => data.set(sampled(RAIN_DELAY), 0, false, false),
        Weather::Rain => data.set(0, sampled(RAIN_DURATION), true, false),
        Weather::Thunder => data.set(0, sampled(THUNDER_DURATION), true, true),
    }
}

/// `gamerule <rule>`.
pub fn game_rule_query(source: &CommandSource, global: &Parts<'_>, rule: Rule) -> i32 {
    let value = global.world.values(source.world).rules.get(rule);
    let info = rule.info();
    source.send_success(
        global,
        Component::translatable_args(
            "commands.gamerule.query",
            vec![
                Arg::String(info.name.to_owned()),
                Arg::String(rule.serialize(value)),
            ],
        ),
        false,
    );
    value
}

/// `gamerule <rule> <value>` and the rule's side effects (`onGameRuleChanged`).
pub fn game_rule_set(
    source: &CommandSource,
    (global, level): (&Parts<'_>, Option<&Level>),
    frame: &dyn crate::CommandFrame,
    rule: Rule,
    value: i32,
) -> Result<i32, CommandError> {
    let info = rule.info();
    let mut value = match info.kind {
        RuleType::Bool => i32::from(value != 0),
        RuleType::Int { .. } => value,
    };
    // `GAME_RULE_CHANGE` (Paper's `WorldGameRuleChangeEvent`): cancelled, nothing changes; a
    // plugin may set another value.
    if source
        .frame
        .wants_event(hybrid_abi::events::event::GAME_RULE_CHANGE)
    {
        let player = match &source.kind {
            crate::source::SourceKind::Player { uuid, .. } => *uuid,
            _ => 0,
        };
        let key = qualify(info.name).into_owned();
        let mut ev = hybrid_game::hooks::Event {
            player,
            key,
            text: rule.serialize(value),
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::GameRuleChange)
        };
        source.frame.fire_event(source.world, level, &mut ev);
        if ev.cancelled {
            return Ok(0);
        }
        if let Some(text) = &ev.text_out {
            let text = text.as_str().trim();
            value = match info.kind {
                RuleType::Bool => i32::from(text.eq_ignore_ascii_case("true")),
                RuleType::Int { .. } => text.parse().unwrap_or(value),
            };
        }
    }
    {
        let rules = &global.world.values(source.world).rules;
        if rules.get(rule) == value {
            return Err(error(
                "commands.gamerule.not_set",
                vec![
                    ErrArg::Str(info.name.to_owned()),
                    ErrArg::Str(rule.serialize(value)),
                ],
            ));
        }
        rules.set(rule, value);
    }
    on_game_rule_changed(global, frame, source.world, rule, value);
    source.send_success(
        global,
        Component::translatable_args(
            "commands.gamerule.set",
            vec![
                Arg::String(info.name.to_owned()),
                Arg::String(rule.serialize(value)),
            ],
        ),
        true,
    );
    Ok(value)
}

/// `MinecraftServer.onGameRuleChanged`: what the clients in the worlds with `world`'s rules
/// learn of a changed rule.
pub fn on_game_rule_changed(
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    world: crate::WorldId,
    rule: Rule,
    value: i32,
) {
    let reached = crate::world_sync::sharing(global.world, world, WorldValues::same_rules);
    if rule == Rule::REDUCED_DEBUG_INFO {
        // Entity event 22 or 23 to every player about itself.
        let event: i8 = if value != 0 { 22 } else { 23 };
        for world in global.world.dimensions.worlds().filter(|w| reached(*w)) {
            frame.run_in_world(world, move |w| {
                let entities = w.entities();
                for (id, player) in entities.all_players() {
                    if let Some(e) = entities.store.get(id) {
                        player.connection.sink.send(
                            &hybrid_protocol::packets::play::clientbound::EntityEvent {
                                entity_id: e.network_id().0,
                                event,
                            },
                        );
                    }
                }
            });
        }
    } else if rule == Rule::LIMITED_CRAFTING || rule == Rule::IMMEDIATE_RESPAWN {
        let event = if rule == Rule::LIMITED_CRAFTING {
            hybrid_game::survival::LIMITED_CRAFTING
        } else {
            hybrid_game::survival::IMMEDIATE_RESPAWN
        };
        global.roster.players.broadcast_in(
            &hybrid_protocol::packets::play::clientbound::GameEvent {
                event,
                param: if value != 0 { 1.0 } else { 0.0 },
            },
            reached,
        );
    } else if rule == Rule::ADVANCE_TIME {
        crate::world_sync::broadcast_time(global, world, &full_time_sync(global.world, world));
    }
}

/// `kill [<targets>]`: `kill` on every victim; players of other worlds die between ticks.
pub fn kill(source: &CommandSource, env: &mut Env<'_>, victims: &[Target]) -> i32 {
    let global = env.global;
    for victim in victims {
        match victim.entity {
            Some(id) if victim.world == env.world => {
                let dimension = global.world.dimensions.name_or_overworld(victim.world);
                super::entities_cmd::kill_any(env.level, global, env.frame, dimension, id);
            }
            _ => {
                let uuid = victim.uuid;
                super::entities_cmd::on_level(
                    env,
                    victim.world,
                    move |level, global, frame, dimension| {
                        if let Some(id) = super::select::find_uuid(&level.entities, uuid) {
                            super::entities_cmd::kill_any(level, global, frame, dimension, id);
                        }
                    },
                );
            }
        }
    }
    if !source.silent {
        let message = match victims {
            [one] => Component::translatable_args(
                "commands.kill.success.single",
                vec![Arg::Component(Box::new(one.display(global)))],
            ),
            _ => Component::translatable_args(
                "commands.kill.success.multiple",
                vec![Arg::Int(i32::try_from(victims.len()).unwrap_or(i32::MAX))],
            ),
        };
        source.send_success(global, message, true);
    }
    i32::try_from(victims.len()).unwrap_or(i32::MAX)
}
