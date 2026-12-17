//! Parsing of our commands: Vanilla's results and errors (from captures of a 26.3 server),
//! `/help` output and abuse cases (SEC-04, SEC-11).

use hybrid_command::{CommandError, Dispatcher, Parsed, Source};
use hybrid_command_exec::syntax::{self, CommandId};

struct Level(u8);

impl Source for Level {
    fn permission_level(&self) -> u8 {
        self.0
    }

    fn online_player_names(&self) -> Vec<String> {
        vec!["Alice".into(), "Bob".into()]
    }

    fn resource_exists(&self, registry: &str, id: &str) -> bool {
        registry != "minecraft:timeline" || id == "minecraft:day"
    }
}

fn parse(
    d: &Dispatcher<CommandId>,
    input: &str,
    level: u8,
) -> Result<Parsed<CommandId>, CommandError> {
    d.parse_command(input, &Level(level))
}

fn command(input: &str) -> Option<CommandId> {
    parse(&syntax::dispatcher(), input, 4)
        .ok()
        .map(|p| p.command)
}

fn error(input: &str, level: u8) -> Option<(&'static str, Option<usize>)> {
    parse(&syntax::dispatcher(), input, level)
        .err()
        .map(|e| (e.key, e.cursor))
}

#[test]
fn commands_resolve_like_vanilla() {
    use hybrid_command_exec::syntax::{DataPackOp, PackPosition};
    assert_eq!(command("gamemode creative"), Some(CommandId::GameModeSelf));
    assert_eq!(
        command("gamemode survival Bob"),
        Some(CommandId::GameModeTargets)
    );
    assert_eq!(
        command("tp Bob Alice"),
        Some(CommandId::TeleportTargetsToEntity)
    );
    assert_eq!(command("tp 1 2 3"), Some(CommandId::TeleportToLocation));
    assert_eq!(command("tp nobody"), Some(CommandId::TeleportToEntity));
    assert_eq!(
        command("teleport @s ~ ~1 ~ 90 0"),
        Some(CommandId::TeleportTargetsToLocation)
    );
    assert_eq!(
        command("tp @p ~ ~ ~ facing 0 0 0"),
        Some(CommandId::TeleportTargetsToLocation)
    );
    assert_eq!(
        command("tp @e[limit=1,sort=nearest] 0 5 0"),
        Some(CommandId::TeleportTargetsToLocation)
    );
    assert_eq!(
        command("time query gametime"),
        Some(CommandId::TimeQueryGameTime)
    );
    assert_eq!(
        command("time query day"),
        Some(CommandId::TimeQueryTimeline)
    );
    assert_eq!(command("time set 1d"), Some(CommandId::TimeSet));
    assert_eq!(command("whitelist add Bob"), Some(CommandId::WhitelistAdd));
    assert_eq!(command("kick Bob Bye bye"), Some(CommandId::Kick));
    assert_eq!(command("list uuids"), Some(CommandId::ListUuids));
    assert_eq!(command("help gamemode"), Some(CommandId::HelpCommand));
    assert_eq!(
        command("datapack enable \"file/a b\" before vanilla"),
        Some(CommandId::DataPack(DataPackOp::Enable(
            PackPosition::Before
        )))
    );
    assert_eq!(
        command("datapack list available"),
        Some(CommandId::DataPack(DataPackOp::ListAvailable))
    );
    assert_eq!(
        command("datapack create x \"Hi\""),
        Some(CommandId::DataPack(DataPackOp::Create))
    );
    assert_eq!(command("reload"), Some(CommandId::Reload));
    assert_eq!(
        error("datapack create x \"Hi\"", 3).map(|e| e.0),
        Some("command.unknown.argument")
    );
    assert_eq!(command("stop"), Some(CommandId::Stop));
    assert_eq!(command("save-all"), Some(CommandId::SaveAll));
    assert_eq!(command("save-all flush"), Some(CommandId::SaveAllFlush));
    assert_eq!(command("save-off"), Some(CommandId::SaveOff));
    assert_eq!(command("save-on"), Some(CommandId::SaveOn));
}

#[test]
fn redirects_carry_arguments_and_signable_messages() {
    let d = syntax::dispatcher();
    let p = parse(&d, "tell Bob psst now", 0).expect("tell");
    assert_eq!(p.command, CommandId::Msg);
    assert!(p.args.selector("targets").is_some());
    assert_eq!(
        p.args.message("message").map(|m| m.text.as_str()),
        Some("psst now")
    );
    assert_eq!(p.signable, [("message".to_owned(), "psst now".to_owned())]);
    let p = parse(&d, "time set 1d", 4).expect("time");
    assert_eq!(p.args.time("time"), Some(&24000));
    assert_eq!(
        p.signable,
        [] as [(std::string::String, std::string::String); 0]
    );
}

#[test]
fn errors_like_vanilla() {
    assert_eq!(error("foo", 4), Some(("command.unknown.command", Some(0))));
    assert_eq!(
        error("gamemode", 4),
        Some(("command.unknown.command", Some(8)))
    );
    assert_eq!(
        error("time query", 4),
        Some(("command.unknown.command", Some(10)))
    );
    assert_eq!(error("say", 4), Some(("command.unknown.command", Some(3))));
    assert_eq!(
        error("say no", 0),
        Some(("command.unknown.command", Some(0)))
    );
    assert_eq!(
        error("gamemode creative", 0),
        Some(("command.unknown.command", Some(0)))
    );
    assert_eq!(
        error("time query daytime", 4),
        Some(("argument.resource.not_found", Some(18)))
    );
    assert_eq!(
        error("gamemode nope", 4),
        Some(("argument.gamemode.invalid", Some(13)))
    );
    assert_eq!(
        error("msg @a hi", 0),
        Some(("argument.entity.selector.not_allowed", Some(4)))
    );
    assert_eq!(
        error("tp @e[limit=0] 1 2 3", 4),
        Some(("command.unknown.argument", Some(3)))
    );
    assert_eq!(
        error("gamemode creative @e[limit=0]", 4),
        Some(("argument.entity.options.limit.toosmall", Some(27)))
    );
    assert_eq!(
        error("gamemode creative @e", 4),
        Some(("argument.player.entities", Some(0)))
    );
}

/// The `/gamerule` line of the operator help: every rule, short and namespaced.
const GAMERULE_HELP: &str = concat!(
    "/gamerule (mob_griefing|minecraft:mob_griefing|tnt_explosion_drop_decay|",
    "minecraft:tnt_explosion_drop_decay|fire_damage|minecraft:fire_damage|",
    "immediate_respawn|minecraft:immediate_respawn|fall_damage|minecraft:fall_damage|",
    "limited_crafting|minecraft:limited_crafting|respawn_radius|",
    "minecraft:respawn_radius|mob_drops|minecraft:mob_drops|spawn_mobs|",
    "minecraft:spawn_mobs|locator_bar|minecraft:locator_bar|spawn_patrols|",
    "minecraft:spawn_patrols|tnt_explodes|minecraft:tnt_explodes|",
    "fire_spread_radius_around_player|minecraft:fire_spread_radius_around_player|",
    "advance_time|minecraft:advance_time|max_block_modifications|",
    "minecraft:max_block_modifications|pvp|minecraft:pvp|mob_explosion_drop_decay|",
    "minecraft:mob_explosion_drop_decay|block_explosion_drop_decay|",
    "minecraft:block_explosion_drop_decay|block_drops|minecraft:block_drops|",
    "max_command_forks|minecraft:max_command_forks|freeze_damage|",
    "minecraft:freeze_damage|player_movement_check|minecraft:player_movement_check|",
    "universal_anger|minecraft:universal_anger|advance_weather|",
    "minecraft:advance_weather|drowning_damage|minecraft:drowning_damage|",
    "spread_vines|minecraft:spread_vines|spectators_generate_chunks|",
    "minecraft:spectators_generate_chunks|spawn_wardens|minecraft:spawn_wardens|",
    "projectiles_can_break_blocks|minecraft:projectiles_can_break_blocks|",
    "show_death_messages|minecraft:show_death_messages|raids|minecraft:raids|",
    "max_entity_cramming|minecraft:max_entity_cramming|ender_pearls_vanish_on_death|",
    "minecraft:ender_pearls_vanish_on_death|water_source_conversion|",
    "minecraft:water_source_conversion|command_block_output|",
    "minecraft:command_block_output|reduced_debug_info|minecraft:reduced_debug_info|",
    "entity_drops|minecraft:entity_drops|natural_health_regeneration|",
    "minecraft:natural_health_regeneration|max_command_sequence_length|",
    "minecraft:max_command_sequence_length|spawn_phantoms|minecraft:spawn_phantoms|",
    "max_snow_accumulation_height|minecraft:max_snow_accumulation_height|",
    "spawner_blocks_work|minecraft:spawner_blocks_work|elytra_movement_check|",
    "minecraft:elytra_movement_check|log_admin_commands|minecraft:log_admin_commands|",
    "command_blocks_work|minecraft:command_blocks_work|",
    "players_nether_portal_default_delay|",
    "minecraft:players_nether_portal_default_delay|lava_source_conversion|",
    "minecraft:lava_source_conversion|forgive_dead_players|",
    "minecraft:forgive_dead_players|players_nether_portal_creative_delay|",
    "minecraft:players_nether_portal_creative_delay|random_tick_speed|",
    "minecraft:random_tick_speed|spawn_wandering_traders|",
    "minecraft:spawn_wandering_traders|show_advancement_messages|",
    "minecraft:show_advancement_messages|players_sleeping_percentage|",
    "minecraft:players_sleeping_percentage|allow_entering_nether_using_portals|",
    "minecraft:allow_entering_nether_using_portals|global_sound_events|",
    "minecraft:global_sound_events|send_command_feedback|",
    "minecraft:send_command_feedback|keep_inventory|minecraft:keep_inventory|",
    "spawn_monsters|minecraft:spawn_monsters)",
);

#[test]
fn help_lines_like_vanilla() {
    let d = syntax::dispatcher();
    let op = d.help_lines(None, &Level(4)).expect("help");
    assert_eq!(
        op,
        [
            "/advancement (grant|revoke)",
            "/attribute <target> <attribute> (get|base|modifier)",
            "/execute (run|if|unless|as|at|store|positioned|rotated|facing|align|anchored|in|summon|on)",
            "/bossbar (add|remove|list|set|get)",
            "/clear [<targets>]",
            "/clone (<begin>|from)",
            "/compute (default|block|entity)",
            "/damage <target> <amount> [<damageType>]",
            "/data (merge|get|remove|modify)",
            "/datapack (enable|disable|list|create)",
            "/debug (start|stop|function)",
            "/defaultgamemode <gamemode>",
            "/dialog (show|clear)",
            "/difficulty [peaceful|easy|normal|hard]",
            "/effect (clear|give)",
            "/me <action>",
            "/enchant <targets> <enchantment> [<level>]",
            "/experience (add|set|query)",
            "/xp -> experience",
            "/fill <from> <to> <block> [outline|hollow|destroy|strict|replace|keep]",
            "/fillbiome <from> <to> <biome> [replace]",
            "/forceload (add|remove|query)",
            "/function <name> [<arguments>|with]",
            "/gamemode <gamemode> [<target>]",
            GAMERULE_HELP,
            "/give <targets> <item> [<count>]",
            "/help [<command>]",
            "/item (replace|fill|override|modify)",
            "/kick <targets> [<reason>]",
            "/kill [<targets>]",
            "/list [uuids]",
            "/locate (structure|biome|poi)",
            "/loot (replace|insert|give|spawn)",
            "/msg <targets> <message>",
            "/tell -> msg",
            "/w -> msg",
            "/swing [<targets>]",
            "/particle <name> [<pos>]",
            "/place (feature|jigsaw|structure|template)",
            "/playsound <sound> [master|music|record|weather|block|hostile|neutral|player|ambient|voice|ui]",
            "/posteffect (add|clear|list|remove)",
            "/random (value|roll|reset)",
            "/reload",
            "/recipe (give|take)",
            "/fetchprofile (name|id|entity)",
            "/return (<value>|fail|run)",
            "/ride <target> (mount|dismount)",
            "/rotate <target> (<rotation>|facing)",
            "/say <message>",
            "/schedule (function|clear)",
            "/scoreboard (objectives|players)",
            "/seed",
            "/version",
            "/setblock <pos> <block> [destroy|keep|replace|strict]",
            "/spawnpoint [<targets>]",
            "/setworldspawn [<pos>]",
            "/spectate [<target>]",
            "/spreadplayers <center> <spreadDistance> <maxRange> (<respectTeams>|under)",
            "/stopsound <targets> [*|master|music|record|weather|block|hostile|neutral|player|ambient|voice|ui]",
            "/stopwatch (create|query|restart|remove)",
            "/summon <entity> [<pos>]",
            "/tag <targets> (add|remove|list)",
            "/team (list|add|remove|empty|join|leave|modify)",
            "/teammsg <message>",
            "/tm -> teammsg",
            "/teleport (<location>|<destination>|<targets>)",
            "/tp -> teleport",
            "/tellraw <targets> <message>",
            concat!(
                "/test (run|runmultiple|runthese|runclosest|runthat|runfailed|verify|locate|",
                "resetclosest|resetthese|resetthat|clearthat|clearthese|clearall|stop|pos|create)",
            ),
            "/tick (query|rate|step|sprint|unfreeze|freeze)",
            "/time (set|add|pause|resume|rate|query|of)",
            "/title <targets> (clear|reset|title|subtitle|actionbar|times)",
            "/trigger <objective> [add|set]",
            "/waypoint (list|modify)",
            "/weather (clear|rain|thunder)",
            "/worldborder (add|set|center|damage|get|warning)",
            "/jfr (start|stop)",
            "/ban-ip <target> [<reason>]",
            "/banlist [ips|players]",
            "/ban <targets> [<reason>]",
            "/deop <targets>",
            "/op <targets>",
            "/pardon <targets>",
            "/pardon-ip <target>",
            "/perf (start|stop)",
            "/save-all [flush]",
            "/save-off",
            "/save-on",
            "/setidletimeout <minutes>",
            "/stop",
            "/transfer <hostname> [<port>]",
            "/whitelist (on|off|list|add|remove|reload)",
        ]
    );
    let player = d.help_lines(None, &Level(0)).expect("help");
    assert_eq!(
        player,
        [
            "/me <action>",
            "/help [<command>]",
            "/list [uuids]",
            "/msg <targets> <message>",
            "/tell -> msg",
            "/w -> msg",
            "/random (value|roll)",
            "/teammsg <message>",
            "/tm -> teammsg",
            "/trigger <objective> [add|set]",
        ]
    );
    let gamemode = d
        .help_lines(Some("gamemode"), &Level(4))
        .expect("help gamemode");
    assert_eq!(gamemode, ["/gamemode <gamemode> [<target>]"]);
    assert_eq!(
        d.help_lines(Some("tp"), &Level(4)).expect("help tp"),
        [] as [std::string::String; 0]
    );
    assert!(d.help_lines(Some("nothing"), &Level(4)).is_err());
}

#[test]
fn hostile_input_fails_cleanly() {
    let d = syntax::dispatcher();
    let deep_nbt = format!("tp @e[nbt={}] 0 0 0", "{a:".repeat(50_000));
    assert!(parse(&d, &deep_nbt, 4).is_err());
    let nested = format!("tp @e[{}", "[".repeat(50_000));
    assert!(parse(&d, &nested, 4).is_err());
    let long = format!("msg Bob {}", "x".repeat(40_000));
    assert!(parse(&d, &long, 4).is_err());
    let long_message = format!("say {}", "x".repeat(300));
    assert_eq!(
        parse(&d, &long_message, 4).err().map(|e| e.key),
        Some("argument.message.too_long")
    );
    assert!(parse(&d, "tp 99999999999999999999 0 0", 4).is_ok());
    assert!(parse(&d, "time add 99999999999999999999999d", 4).is_ok());
    assert!(parse(&d, "kick \"unterminated", 4).is_err());
    assert!(parse(&d, "msg Bob \u{1F600}\u{0}\u{7}", 0).is_ok());
    assert_eq!(
        d.suggest(&format!("/tp @e[nbt={}", "{a:".repeat(50_000)), &Level(4))
            .list,
        [] as [hybrid_command::Suggestion; 0]
    );
    // Suggestions for operator commands are not even parsed for players (SEC-11).
    let selector_spam = format!("/tp @e[{}", "tag=a,".repeat(10_000));
    assert_eq!(
        d.suggest(&selector_spam, &Level(0)).list,
        [] as [hybrid_command::Suggestion; 0]
    );
}

/// Brigadier reads a child only with two characters left (`canRead(2)`), so a lone trailing
/// space stays unread and `finishParsing` rejects the line; only a greedy argument at the end
/// (a message, a greedy string) takes it.
#[test]
fn trailing_whitespace_is_rejected_like_vanilla() {
    for input in [
        "summon minecraft:oak_boat 1 2 3",
        "summon minecraft:oak_boat ~ ~1 ~",
        "summon minecraft:oak_boat 1 2 3 {Invulnerable:1b}",
        "summon minecraft:pig",
        "tp 1 2 3",
        "tp Bob Alice",
        "teleport @s ~ ~1 ~ 90 0",
        "gamemode creative",
        "gamemode survival Bob",
        "time set 1d",
        "time query gametime",
        "setblock 1 2 3 minecraft:stone",
        "setblock 1 2 3 minecraft:chest[facing=north]{Items:[]}",
        "fill 0 1 0 3 1 3 stone",
        "give @s minecraft:stone 3",
        "give @s minecraft:diamond_sword[minecraft:damage=3]",
        "kill @e[type=minecraft:pig,limit=1]",
        "effect give @s minecraft:speed 10 1 true",
        "data merge entity @s {Invulnerable:1b}",
        "data get entity @s Pos[0]",
        "scoreboard objectives add a dummy",
        "scoreboard players set Bob a 3",
        "gamerule random_tick_speed 0",
        "execute as @s at @s run summon minecraft:pig ~ ~ ~",
        "execute if block 1 2 3 minecraft:stone",
        "execute positioned 1 2 3 rotated 0 0 run tp @s ~ ~ ~",
        "weather clear 100",
        "difficulty hard",
        "particle minecraft:flame 1 2 3",
        "playsound minecraft:block.note_block.harp master @a 1 2 3",
        "ride @s mount @e[limit=1]",
        "ride @s dismount",
        "damage @s 2 minecraft:generic",
        "clear @s minecraft:stone 0",
        "list uuids",
        "reload",
    ] {
        assert!(command(input).is_some(), "{input} should parse");
        let spaced = format!("{input} ");
        assert!(
            command(&spaced).is_none(),
            "{spaced:?} should be rejected for its trailing space"
        );
    }
    // A greedy argument at the end takes the space, like in Vanilla.
    for input in ["say hi ", "kick Bob Bye bye ", "me waves "] {
        assert!(command(input).is_some(), "{input:?} should parse");
    }
}
