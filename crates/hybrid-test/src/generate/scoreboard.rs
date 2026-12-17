//! The `scoreboard` family: scoreboard objectives of every criterion, every display slot,
//! every team option and every game rule, each with the scores, client packets and command
//! feedback compared:
//!
//! - `gen_scoreboard_criteria_<stat type>`: an objective for every entry of the stat type's
//!   registry (and `gen_scoreboard_criteria_special` for the criteria that are no statistic),
//!   then the player eats, crafts, mines, picks up, drops, breaks a tool, kills and dies.
//! - `gen_scoreboard_display_<slot>`: objectives of every render type and number format shown
//!   in the slot and changed there.
//! - `gen_scoreboard_team_<option>`: every value of a team option set, listed and taken back.
//! - `gen_scoreboard_gamerule_<rule>`: every game rule queried and set to booleans and
//!   integers in and out of range, with the player there to see what it changes.

use serde_json::{Value, json};
use hybrid_protocol::packets::play::serverbound::{
    Attack, ContainerInput, DigAction, Hand, PlayerActionPacket, SetCarriedItem, UseItem,
};
use hybrid_protocol::types::BlockPos as WirePos;

use super::client::{PLAYER, Script, scenario};

/// The team colours (`ChatFormatting` colours) and `reset`.
const COLORS: &[&str] = &[
    "black",
    "dark_blue",
    "dark_green",
    "dark_aqua",
    "dark_red",
    "dark_purple",
    "gold",
    "gray",
    "dark_gray",
    "blue",
    "green",
    "aqua",
    "red",
    "light_purple",
    "yellow",
    "white",
];

/// Criteria that are no statistic (`ObjectiveCriteria`), the team ones once per colour.
const SPECIAL: &[&str] = &[
    "dummy",
    "trigger",
    "deathCount",
    "playerKillCount",
    "totalKillCount",
    "health",
    "xp",
    "level",
    "food",
    "air",
    "armor",
];

/// Team options and their values (`team modify`).
const TEAM_OPTIONS: &[(&str, &[&str])] = &[
    (
        "displayName",
        &["\"Team\"", "{\"text\":\"T\",\"color\":\"red\"}"],
    ),
    ("friendlyFire", &["false", "true"]),
    ("seeFriendlyInvisibles", &["false", "true"]),
    (
        "nametagVisibility",
        &["never", "hideForOtherTeams", "hideForOwnTeam", "always"],
    ),
    (
        "deathMessageVisibility",
        &["never", "hideForOtherTeams", "hideForOwnTeam", "always"],
    ),
    (
        "collisionRule",
        &["never", "pushOtherTeams", "pushOwnTeam", "always"],
    ),
    ("prefix", &["\"[P] \"", "{\"text\":\"<\",\"bold\":true}"]),
    ("suffix", &["\" [S]\"", "{\"text\":\">\",\"italic\":true}"]),
];

pub(super) fn scoreboard() -> Result<Vec<(String, Value)>, String> {
    let mut out = Vec::new();
    for stat in hybrid_data::registry::STAT_TYPE.entries {
        let path = stat.trim_start_matches("minecraft:");
        let registry = match path {
            "mined" => &hybrid_data::registry::BLOCK,
            "crafted" | "used" | "broken" | "picked_up" | "dropped" => {
                &hybrid_data::registry::ITEM
            }
            "killed" | "killed_by" => &hybrid_data::registry::ENTITY_TYPE,
            "custom" => &hybrid_data::registry::CUSTOM_STAT,
            other => return Err(format!("stat type {other}: no registry known")),
        };
        // `Stat.buildName`: `minecraft.<type>:minecraft.<entry>`.
        let criteria = registry
            .entries
            .iter()
            .map(|e| format!("minecraft.{path}:{}", e.replacen(':', ".", 1)))
            .collect::<Vec<_>>();
        out.push((
            format!("gen_scoreboard_criteria_{path}"),
            criteria_scenario(stat, &criteria),
        ));
    }
    let mut special: Vec<String> = SPECIAL.iter().map(|c| (*c).to_owned()).collect();
    for color in COLORS {
        special.push(format!("teamkill.{color}"));
        special.push(format!("killedByTeam.{color}"));
    }
    out.push((
        "gen_scoreboard_criteria_special".to_owned(),
        criteria_scenario("special", &special),
    ));
    let mut slots = vec![
        "list".to_owned(),
        "sidebar".to_owned(),
        "below_name".to_owned(),
    ];
    slots.extend(COLORS.iter().map(|c| format!("sidebar.team.{c}")));
    for slot in &slots {
        out.push((
            format!("gen_scoreboard_display_{}", slot.replace('.', "_")),
            display_scenario(slot),
        ));
    }
    let mut colors = COLORS.to_vec();
    colors.push("reset");
    out.push((
        "gen_scoreboard_team_color".to_owned(),
        team_scenario("color", &colors),
    ));
    for (option, values) in TEAM_OPTIONS {
        out.push((
            format!("gen_scoreboard_team_{option}"),
            team_scenario(option, values),
        ));
    }
    for rule in hybrid_data::registry::GAME_RULE.entries {
        out.push((
            format!(
                "gen_scoreboard_gamerule_{}",
                rule.trim_start_matches("minecraft:")
            ),
            gamerule_scenario(rule),
        ));
    }
    Ok(out)
}

/// The scenario with the scores and the scoreboard packets in its frames.
fn with_scores(description: &str, script: &Script, ticks: u32) -> Value {
    let mut json = scenario(description, script, ticks);
    json["scores"] = json!(true);
    json["client_view"] = json!(true);
    json["entities"][0]["food"] = json!(4);
    if let Some(list) = json["entities"].as_array_mut() {
        list.push(json!({"name": "cow", "type": "minecraft:cow",
            "pos": [2.5, -60.0, 4.0], "seed": 3}));
    }
    json
}

fn criteria_scenario(kind: &str, criteria: &[String]) -> Value {
    let mut s = Script::new();
    for (i, criterion) in criteria.iter().enumerate() {
        s.command(format!("scoreboard objectives add o{i} {criterion}"));
    }
    s.command("scoreboard objectives setdisplay sidebar o0");
    s.wait(1);
    activity(&mut s);
    let description =
        format!("Generated: an objective for every {kind} criterion; the player is busy.");
    with_scores(&description, &s, 20)
}

/// What a player does that statistics count: eat, craft, mine, pick up, drop, wear out a
/// tool, kill, gain experience and die.
fn activity(s: &mut Script) {
    s.give(0, "minecraft:apple", 2);
    s.give(1, "minecraft:iron_sword[damage=249]", 1);
    s.give(9, "minecraft:oak_log", 4);
    s.give(10, "minecraft:cobblestone", 8);
    s.command(format!(
        "item replace entity {PLAYER} armor.chest with minecraft:iron_chestplate"
    ));
    s.command(format!("xp add {PLAYER} 30 levels"));
    s.command("setblock 2 -60 5 minecraft:short_grass");
    s.wait(1);
    s.packet(
        &UseItem {
            hand: Hand::MainHand,
            sequence: 1,
            y_rot: 0.0,
            x_rot: 30.0,
        },
        None,
    );
    s.wait(40);
    // A log into the inventory's crafting grid, planks shift-clicked out.
    s.place_one(0, 9, 1);
    s.click(0, 0, 0, ContainerInput::QuickMove);
    s.click(0, 1, 0, ContainerInput::QuickMove);
    s.wait(1);
    s.click(0, 10, 0, ContainerInput::Throw);
    s.command("summon minecraft:item 2.5 -60 2.5 {Item:{id:\"minecraft:dirt\",count:3}}");
    s.packet(
        &PlayerActionPacket {
            action: DigAction::StartDestroyBlock,
            pos: WirePos { x: 2, y: -60, z: 5 },
            direction: 1,
            sequence: 2,
        },
        None,
    );
    s.wait(2);
    s.packet(&SetCarriedItem { slot: 1 }, None);
    s.wait(1);
    s.packet(&Attack { entity_id: 0 }, Some("cow"));
    s.wait(12);
    s.command(format!(
        "damage @e[type=minecraft:cow,limit=1] 100 minecraft:player_attack by {PLAYER}"
    ));
    s.wait(25);
    s.command("summon minecraft:zombie 2.5 -60 6.5 {NoAI:1b,Silent:1b,Tags:[\"z\"]}");
    s.command(format!(
        "damage {PLAYER} 1000 minecraft:mob_attack by @e[tag=z,limit=1]"
    ));
    s.wait(2);
}

fn display_scenario(slot: &str) -> Value {
    let mut s = Script::new();
    let objectives = [
        ("a", "dummy", "integer"),
        ("b", "health", "hearts"),
        ("c", "level", "integer"),
    ];
    for (name, criterion, render) in objectives {
        s.command(format!("scoreboard objectives add {name} {criterion}"));
        s.command(format!(
            "scoreboard objectives modify {name} rendertype {render}"
        ));
    }
    s.command(format!("scoreboard players set {PLAYER} a 7"));
    s.command("scoreboard players set #fake a -3");
    s.command("team add t");
    s.command("team modify t color red");
    s.command(format!("team join t {PLAYER}"));
    s.wait(1);
    for (name, _, _) in objectives {
        s.command(format!("scoreboard objectives setdisplay {slot} {name}"));
        s.wait(1);
    }
    for format in ["blank", "fixed \"X\"", "styled {\"color\":\"gold\"}"] {
        s.command(format!(
            "scoreboard objectives modify a numberformat {format}"
        ));
        s.command(format!(
            "scoreboard players display numberformat {PLAYER} a {format}"
        ));
        s.wait(1);
    }
    s.command("scoreboard objectives modify a numberformat");
    s.command("scoreboard objectives modify a displayname {\"text\":\"Shown\",\"bold\":true}");
    s.command(format!(
        "scoreboard players display name {PLAYER} a {{\"text\":\"Me\"}}"
    ));
    s.command(format!("scoreboard players add {PLAYER} a 5"));
    s.wait(1);
    s.command(format!("scoreboard objectives setdisplay {slot}"));
    s.wait(1);
    s.command(format!("scoreboard objectives setdisplay {slot} c"));
    s.command("scoreboard objectives remove c");
    s.wait(1);
    let description = format!("Generated: objectives shown and changed in display slot {slot}.");
    with_scores(&description, &s, 3)
}

fn team_scenario(option: &str, values: &[&str]) -> Value {
    let mut s = Script::new();
    s.command("team add t");
    s.command(format!("team join t {PLAYER} @e[type=minecraft:cow]"));
    s.wait(1);
    for value in values {
        s.command(format!("team modify t {option} {value}"));
        s.command("team list t");
        s.wait(1);
    }
    // The first value again: unchanged values report an error.
    if let Some(first) = values.first() {
        s.command(format!("team modify t {option} {first}"));
        s.command(format!("team modify t {option} {first}"));
    }
    s.wait(1);
    s.command(format!("team leave {PLAYER}"));
    s.command("team empty t");
    s.command("team remove t");
    s.command("team list");
    s.wait(1);
    let description = format!("Generated: every value of team option {option}.");
    with_scores(&description, &s, 3)
}

/// Game rules that set work per tick, with the largest value set instead of `2147483647`:
/// at the integer maximum every tick runs billions of steps on both servers.
const WORK_RULES: &[(&str, &str)] = &[("random_tick_speed", "4096")];

fn gamerule_scenario(rule: &str) -> Value {
    let mut s = Script::new();
    let name = rule.trim_start_matches("minecraft:");
    let max = WORK_RULES
        .iter()
        .find(|(r, _)| *r == name)
        .map_or("2147483647", |(_, max)| *max);
    s.command(format!("gamerule {name}"));
    for value in ["false", "true", "0", "1", max, "-1", "2147483648"] {
        s.command(format!("gamerule {name} {value}"));
        s.command(format!("gamerule {name}"));
        s.wait(1);
    }
    s.command(format!("gamerule {rule}"));
    s.wait(1);
    let description = format!("Generated: game rule {name} queried and set.");
    with_scores(&description, &s, 3)
}
