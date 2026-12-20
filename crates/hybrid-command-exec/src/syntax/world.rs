//! Syntax of the world commands: gamerule, kill, seed, time, weather.

use hybrid_command::{ArgumentType, Builder, Dispatcher, argument, literal};
use hybrid_data::names;

use super::{CommandId, level, suggest};

/// `SeedCommand` on a dedicated server.
pub(super) fn register_seed(d: &mut Dispatcher<CommandId>) {
    d.register(
        literal("seed")
            .requires(level::GAMEMASTERS)
            .executes(CommandId::Seed),
    );
}

/// `TimeCommand.addClockNodes`: the actions on a clock (the default clock or `of <clock>`).
fn clock_nodes(node: Builder<CommandId>) -> Builder<CommandId> {
    node.then(
        literal("set")
            .then(argument("time", ArgumentType::Time { min: 0 }).executes(CommandId::TimeSet))
            .then(
                argument("timemarker", ArgumentType::Identifier)
                    .suggests(suggest::TIME_MARKERS)
                    .executes(CommandId::TimeSetMarker),
            ),
    )
    .then(
        literal("add").then(
            argument("time", ArgumentType::Time { min: i32::MIN }).executes(CommandId::TimeAdd),
        ),
    )
    .then(literal("pause").executes(CommandId::TimePause))
    .then(literal("resume").executes(CommandId::TimeResume))
    .then(
        literal("rate").then(
            argument(
                "rate",
                ArgumentType::Float {
                    min: Some(1.0e-5),
                    max: Some(1000.0),
                },
            )
            .executes(CommandId::TimeRate),
        ),
    )
    .then(
        literal("query")
            .then(literal("time").executes(CommandId::TimeQueryTime))
            .then(
                argument(
                    "timeline",
                    ArgumentType::Resource {
                        registry: names::registry::TIMELINE,
                    },
                )
                .suggests(suggest::TIMELINES)
                .executes(CommandId::TimeQueryTimeline)
                .then(literal("repetition").executes(CommandId::TimeQueryRepetition)),
            ),
    )
}

/// `TimeCommand`: Vanilla registers `time` twice; the second registration adds
/// `query gametime` and `of <clock>`, merged into the first.
pub(super) fn register_time(d: &mut Dispatcher<CommandId>) {
    d.register(clock_nodes(literal("time").requires(level::GAMEMASTERS)));
    d.register(
        literal("time")
            .requires(level::GAMEMASTERS)
            .then(literal("query").then(literal("gametime").executes(CommandId::TimeQueryGameTime)))
            .then(literal("of").then(clock_nodes(argument(
                "clock",
                ArgumentType::Resource {
                    registry: names::registry::WORLD_CLOCK,
                },
            )))),
    );
}

/// The order `GameRules.visitGameRuleTypes` visits the rules in (the rules of disabled
/// features, `max_minecart_speed`, are left out).
const GAME_RULE_ORDER: [&str; 58] = [
    "mob_griefing",
    "tnt_explosion_drop_decay",
    "fire_damage",
    "immediate_respawn",
    "fall_damage",
    "limited_crafting",
    "respawn_radius",
    "mob_drops",
    "spawn_mobs",
    "locator_bar",
    "spawn_patrols",
    "tnt_explodes",
    "fire_spread_radius_around_player",
    "advance_time",
    "max_block_modifications",
    "pvp",
    "mob_explosion_drop_decay",
    "block_explosion_drop_decay",
    "block_drops",
    "max_command_forks",
    "freeze_damage",
    "player_movement_check",
    "universal_anger",
    "advance_weather",
    "drowning_damage",
    "spread_vines",
    "spectators_generate_chunks",
    "spawn_wardens",
    "projectiles_can_break_blocks",
    "show_death_messages",
    "raids",
    "max_entity_cramming",
    "ender_pearls_vanish_on_death",
    "water_source_conversion",
    "command_block_output",
    "reduced_debug_info",
    "entity_drops",
    "natural_health_regeneration",
    "max_command_sequence_length",
    "spawn_phantoms",
    "max_snow_accumulation_height",
    "spawner_blocks_work",
    "elytra_movement_check",
    "log_admin_commands",
    "command_blocks_work",
    "players_nether_portal_default_delay",
    "lava_source_conversion",
    "forgive_dead_players",
    "players_nether_portal_creative_delay",
    "random_tick_speed",
    "spawn_wandering_traders",
    "show_advancement_messages",
    "players_sleeping_percentage",
    "allow_entering_nether_using_portals",
    "global_sound_events",
    "send_command_feedback",
    "keep_inventory",
    "spawn_monsters",
];

/// `GameRuleCommand`: every rule by its plain and its qualified name, queried without and set
/// with a value.
pub(super) fn register_game_rule(d: &mut Dispatcher<CommandId>) {
    use hybrid_game::survival::{RULES, Rule, RuleType};
    let mut base = literal("gamerule").requires(level::GAMEMASTERS);
    for name in GAME_RULE_ORDER {
        let Some(rule) = Rule::by_name(name) else {
            continue;
        };
        let Some(info) = RULES.get(rule.0) else {
            continue;
        };
        let Ok(index) = u16::try_from(rule.0) else {
            continue;
        };
        let value = || match info.kind {
            RuleType::Bool => ArgumentType::Bool,
            RuleType::Int { min, max } => ArgumentType::Integer {
                min: Some(min),
                max: (max != i32::MAX).then_some(max),
            },
        };
        for label in [
            name.to_owned(),
            hybrid_data::registry::qualify(name).into_owned(),
        ] {
            base = base.then(
                literal(&label)
                    .executes(CommandId::GameRuleQuery(index))
                    .then(argument("value", value()).executes(CommandId::GameRuleSet(index))),
            );
        }
    }
    d.register(base);
}

/// `KillCommand`.
pub(super) fn register_kill(d: &mut Dispatcher<CommandId>) {
    d.register(
        literal("kill")
            .requires(level::GAMEMASTERS)
            .executes(CommandId::KillSelf)
            .then(
                argument(
                    "targets",
                    ArgumentType::Entity {
                        single: false,
                        players_only: false,
                    },
                )
                .executes(CommandId::KillTargets),
            ),
    );
}

/// `WeatherCommand`.
pub(super) fn register_weather(d: &mut Dispatcher<CommandId>) {
    let kind = |name: &str, id: CommandId| {
        literal(name)
            .executes(id)
            .then(argument("duration", ArgumentType::Time { min: 1 }).executes(id))
    };
    d.register(
        literal("weather")
            .requires(level::GAMEMASTERS)
            .then(kind("clear", CommandId::WeatherClear))
            .then(kind("rain", CommandId::WeatherRain))
            .then(kind("thunder", CommandId::WeatherThunder)),
    );
}
