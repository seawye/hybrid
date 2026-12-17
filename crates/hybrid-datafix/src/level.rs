//! The fixes of `level.dat`'s `Data` compound (Vanilla's `LEVEL` type) from 1.20 up to the file
//! fixer of 26.1 (`hybrid_storage::world_fix`), which moves most of it into saved data.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates and saturates like Java's primitive conversions"
)]

use hybrid_nbt::{Compound, List, Tag};

use super::{bool_or, double_or, float_or, int_or, number, rename, text};

/// Runs every `LEVEL` fix newer than `data_version` on `data`, in Vanilla's order, up to
/// `LevelDatToSavedDataPreparationFix` (4771). The last steps leave the parts that 26.1 keeps in
/// saved data under the keys `hybrid_storage::world_fix` extracts.
pub fn upgrade_level(data: &mut Compound, data_version: i64) {
    let runs = |key: i64| data_version * 10 < key;
    for (key, flag) in [
        (3939_0, "minecraft:update_1_21"),
        (4067_0, "minecraft:bundle"),
        (4180_0, "minecraft:winter_drop"),
    ] {
        if runs(key) {
            remove_feature_flag(data, flag);
        }
    }
    for key in [4290_0, 4291_0, 4292_0] {
        if runs(i64::from(key))
            && let Some(Tag::Compound(events)) = data.get_mut("CustomBossEvents")
        {
            for (_, event) in events.iter_mut() {
                if let Tag::Compound(event) = event {
                    text::field_step(event, "Name", key);
                }
            }
        }
    }
    if runs(4424_0) {
        remove_feature_flag(data, "minecraft:locator_bar");
    }
    if runs(4544_0) {
        legacy_world_border(data);
    }
    if runs(4548_0) {
        world_spawn(data);
    }
    if runs(4658_0) {
        update_compound(data, "GameRules", "game_rules", game_rules);
    }
    if runs(4766_0) {
        day_time_to_clock(data);
    }
    if runs(4771_0) {
        difficulty(data);
        saved_data_preparation(data);
    }
}

/// `FeatureFlagRemoveFix`: `flag` moves from `enabled_features` to `removed_features`.
pub(super) fn remove_feature_flag(data: &mut Compound, flag: &str) {
    let Some(Tag::List(List(enabled))) = data.get_mut("enabled_features") else {
        return;
    };
    let before = enabled.len();
    enabled.retain(|f| f.as_str() != Some(flag));
    if enabled.len() == before {
        return;
    }
    let mut removed = match data.remove("removed_features") {
        Some(Tag::List(List(removed))) => removed,
        _ => Vec::new(),
    };
    removed.push(Tag::from(flag));
    data.insert("removed_features", List(removed));
}

/// `LegacyWorldBorderFix` (4544): the `Border*` fields become `world_border`.
fn legacy_world_border(data: &mut Compound) {
    let double = |data: &Compound, key: &str, default: f64| double_or(data.get(key), default);
    let border = Compound::with_capacity(9)
        .with("center_x", double(data, "BorderCenterX", 0.0))
        .with("center_z", double(data, "BorderCenterZ", 0.0))
        .with(
            "size",
            double(data, "BorderSize", f64::from(5.999_997E7_f32)),
        )
        .with("lerp_time", long_or(data.get("BorderSizeLerpTime"), 0))
        .with("lerp_target", double(data, "BorderSizeLerpTarget", 0.0))
        .with("safe_zone", double(data, "BorderSafeZone", 5.0))
        .with(
            "damage_per_block",
            double(data, "BorderDamagePerBlock", 0.2),
        )
        .with("warning_blocks", int_or(data.get("BorderWarningBlocks"), 5))
        .with("warning_time", int_or(data.get("BorderWarningTime"), 15));
    for key in [
        "BorderCenterX",
        "BorderCenterZ",
        "BorderSize",
        "BorderSizeLerpTime",
        "BorderSizeLerpTarget",
        "BorderSafeZone",
        "BorderDamagePerBlock",
        "BorderWarningBlocks",
        "BorderWarningTime",
    ] {
        data.remove(key);
    }
    data.insert("world_border", border);
}

/// `WorldSpawnDataFix` (4548): `SpawnX`, `SpawnY`, `SpawnZ` and `SpawnAngle` become `spawn`.
fn world_spawn(data: &mut Compound) {
    let pos = ["SpawnX", "SpawnY", "SpawnZ"].map(|key| int_or(data.get(key), 0));
    let spawn = Compound::with_capacity(4)
        .with("dimension", "minecraft:overworld")
        .with("pos", Tag::IntArray(pos.to_vec()))
        .with("yaw", float_or(data.get("SpawnAngle"), 0.0))
        .with("pitch", 0.0f32);
    for key in ["SpawnX", "SpawnY", "SpawnZ", "SpawnAngle"] {
        data.remove(key);
    }
    data.insert("spawn", spawn);
}

/// `Dynamic.asLong(default)`: Java's `Number.longValue` of any number.
fn long_or(tag: Option<&Tag>, default: i64) -> i64 {
    match tag {
        Some(Tag::Long(v)) => *v,
        Some(tag) => number(tag).map_or(default, |v| v as i64),
        None => default,
    }
}

/// `Dynamic.renameAndFixField` on a compound field.
fn update_compound(data: &mut Compound, from: &str, to: &str, fix: fn(&mut Compound)) {
    match data.remove(from) {
        Some(Tag::Compound(mut c)) => {
            fix(&mut c);
            data.insert(to, c);
        }
        Some(other) => data.insert(to, other),
        None => {}
    }
}

/// How an old game rule value converts (`GameRuleRegistryFix`).
#[derive(Clone, Copy)]
enum Rule {
    Bool,
    Inverted,
    /// An integer clamped to `[min, max]`.
    Int(i32, i32),
}

/// The game rules of `GameRuleRegistryFix`: old name, new name and conversion, in Vanilla's
/// order (`commandBlocksEnabled` after `enableCommandBlocks`, so it wins).
const RULES: &[(&str, &str, Rule)] = &[
    (
        "allowEnteringNetherUsingPortals",
        "minecraft:allow_entering_nether_using_portals",
        Rule::Bool,
    ),
    (
        "announceAdvancements",
        "minecraft:show_advancement_messages",
        Rule::Bool,
    ),
    (
        "blockExplosionDropDecay",
        "minecraft:block_explosion_drop_decay",
        Rule::Bool,
    ),
    (
        "commandBlockOutput",
        "minecraft:command_block_output",
        Rule::Bool,
    ),
    (
        "enableCommandBlocks",
        "minecraft:command_blocks_work",
        Rule::Bool,
    ),
    (
        "commandBlocksEnabled",
        "minecraft:command_blocks_work",
        Rule::Bool,
    ),
    (
        "commandModificationBlockLimit",
        "minecraft:max_block_modifications",
        Rule::Int(1, i32::MAX),
    ),
    (
        "disableElytraMovementCheck",
        "minecraft:elytra_movement_check",
        Rule::Inverted,
    ),
    (
        "disablePlayerMovementCheck",
        "minecraft:player_movement_check",
        Rule::Inverted,
    ),
    ("disableRaids", "minecraft:raids", Rule::Inverted),
    ("doDaylightCycle", "minecraft:advance_time", Rule::Bool),
    ("doEntityDrops", "minecraft:entity_drops", Rule::Bool),
    (
        "doImmediateRespawn",
        "minecraft:immediate_respawn",
        Rule::Bool,
    ),
    ("doInsomnia", "minecraft:spawn_phantoms", Rule::Bool),
    (
        "doLimitedCrafting",
        "minecraft:limited_crafting",
        Rule::Bool,
    ),
    ("doMobLoot", "minecraft:mob_drops", Rule::Bool),
    ("doMobSpawning", "minecraft:spawn_mobs", Rule::Bool),
    ("doPatrolSpawning", "minecraft:spawn_patrols", Rule::Bool),
    ("doTileDrops", "minecraft:block_drops", Rule::Bool),
    (
        "doTraderSpawning",
        "minecraft:spawn_wandering_traders",
        Rule::Bool,
    ),
    ("doVinesSpread", "minecraft:spread_vines", Rule::Bool),
    ("doWardenSpawning", "minecraft:spawn_wardens", Rule::Bool),
    ("doWeatherCycle", "minecraft:advance_weather", Rule::Bool),
    ("drowningDamage", "minecraft:drowning_damage", Rule::Bool),
    (
        "enderPearlsVanishOnDeath",
        "minecraft:ender_pearls_vanish_on_death",
        Rule::Bool,
    ),
    ("fallDamage", "minecraft:fall_damage", Rule::Bool),
    ("fireDamage", "minecraft:fire_damage", Rule::Bool),
    (
        "forgiveDeadPlayers",
        "minecraft:forgive_dead_players",
        Rule::Bool,
    ),
    ("freezeDamage", "minecraft:freeze_damage", Rule::Bool),
    (
        "globalSoundEvents",
        "minecraft:global_sound_events",
        Rule::Bool,
    ),
    ("keepInventory", "minecraft:keep_inventory", Rule::Bool),
    (
        "lavaSourceConversion",
        "minecraft:lava_source_conversion",
        Rule::Bool,
    ),
    ("locatorBar", "minecraft:locator_bar", Rule::Bool),
    (
        "logAdminCommands",
        "minecraft:log_admin_commands",
        Rule::Bool,
    ),
    (
        "maxCommandChainLength",
        "minecraft:max_command_sequence_length",
        Rule::Int(0, i32::MAX),
    ),
    (
        "maxCommandForkCount",
        "minecraft:max_command_forks",
        Rule::Int(0, i32::MAX),
    ),
    (
        "maxEntityCramming",
        "minecraft:max_entity_cramming",
        Rule::Int(0, i32::MAX),
    ),
    (
        "minecartMaxSpeed",
        "minecraft:max_minecart_speed",
        Rule::Int(i32::MIN, i32::MAX),
    ),
    (
        "mobExplosionDropDecay",
        "minecraft:mob_explosion_drop_decay",
        Rule::Bool,
    ),
    ("mobGriefing", "minecraft:mob_griefing", Rule::Bool),
    (
        "naturalRegeneration",
        "minecraft:natural_health_regeneration",
        Rule::Bool,
    ),
    (
        "playersNetherPortalCreativeDelay",
        "minecraft:players_nether_portal_creative_delay",
        Rule::Int(0, i32::MAX),
    ),
    (
        "playersNetherPortalDefaultDelay",
        "minecraft:players_nether_portal_default_delay",
        Rule::Int(0, i32::MAX),
    ),
    (
        "playersSleepingPercentage",
        "minecraft:players_sleeping_percentage",
        Rule::Int(0, i32::MAX),
    ),
    (
        "projectilesCanBreakBlocks",
        "minecraft:projectiles_can_break_blocks",
        Rule::Bool,
    ),
    ("pvp", "minecraft:pvp", Rule::Bool),
    (
        "randomTickSpeed",
        "minecraft:random_tick_speed",
        Rule::Int(0, i32::MAX),
    ),
    (
        "reducedDebugInfo",
        "minecraft:reduced_debug_info",
        Rule::Bool,
    ),
    (
        "sendCommandFeedback",
        "minecraft:send_command_feedback",
        Rule::Bool,
    ),
    (
        "showDeathMessages",
        "minecraft:show_death_messages",
        Rule::Bool,
    ),
    (
        "snowAccumulationHeight",
        "minecraft:max_snow_accumulation_height",
        Rule::Int(0, 8),
    ),
    ("spawnMonsters", "minecraft:spawn_monsters", Rule::Bool),
    (
        "spawnRadius",
        "minecraft:respawn_radius",
        Rule::Int(i32::MIN, i32::MAX),
    ),
    (
        "spawnerBlocksEnabled",
        "minecraft:spawner_blocks_work",
        Rule::Bool,
    ),
    (
        "spectatorsGenerateChunks",
        "minecraft:spectators_generate_chunks",
        Rule::Bool,
    ),
    ("tntExplodes", "minecraft:tnt_explodes", Rule::Bool),
    (
        "tntExplosionDropDecay",
        "minecraft:tnt_explosion_drop_decay",
        Rule::Bool,
    ),
    ("universalAnger", "minecraft:universal_anger", Rule::Bool),
    (
        "waterSourceConversion",
        "minecraft:water_source_conversion",
        Rule::Bool,
    ),
];

/// `Dynamic.asString("")` followed by Java's `Boolean.parseBoolean`.
fn parse_bool(tag: &Tag) -> bool {
    tag.as_str().is_some_and(|s| s.eq_ignore_ascii_case("true"))
}

/// `GameRuleRegistryFix` (4658): the string values of the old rules become typed values under
/// their registry ids; the fire tick rules become `fire_spread_radius_around_player`.
fn game_rules(rules: &mut Compound) {
    let flag =
        |rules: &Compound, key: &str, default: bool| rules.get(key).map_or(default, parse_bool);
    let radius = if !flag(rules, "doFireTick", true) {
        0
    } else if !flag(rules, "allowFireTicksAwayFromPlayer", false) {
        128
    } else {
        -1
    };
    if radius != 128 {
        rules.insert("minecraft:fire_spread_radius_around_player", radius);
    }
    for key in [
        "spawnChunkRadius",
        "entitiesWithPassengersCanUsePortals",
        "gameLoopFunction",
        "doFireTick",
        "allowFireTicksAwayFromPlayer",
    ] {
        rules.remove(key);
    }
    for &(old, new, rule) in RULES {
        let Some(value) = rules.remove(old) else {
            continue;
        };
        let value = match rule {
            Rule::Bool => Tag::from(parse_bool(&value)),
            Rule::Inverted => Tag::from(!parse_bool(&value)),
            Rule::Int(min, max) => match value.as_str().map(str::parse::<i32>) {
                Some(Ok(v)) => Tag::Int(v.clamp(min, max)),
                _ => value,
            },
        };
        rules.insert(new, value);
    }
}

/// `DayTimeToClockFix` (4766): `DayTime` (default: the game time) becomes the overworld clock.
fn day_time_to_clock(data: &mut Compound) {
    let game_time = long_or(data.get("Time"), 0);
    let day_time = long_or(data.remove("DayTime").as_ref(), game_time);
    let clock = Compound::with_capacity(2)
        .with("total_ticks", day_time)
        .with("paused", false);
    data.insert(
        "world_clocks",
        Compound::with_capacity(1).with("minecraft:overworld", clock),
    );
}

/// `LevelDatDifficultyFix` (4771): `Difficulty`, `hardcore` and `DifficultyLocked` become
/// `difficulty_settings`.
fn difficulty(data: &mut Compound) {
    let name = match int_or(data.get("Difficulty"), 2) {
        0 => "peaceful",
        1 => "easy",
        3 => "hard",
        _ => "normal",
    };
    let settings = Compound::with_capacity(3)
        .with("difficulty", name)
        .with("hardcore", bool_or(data.get("hardcore"), false))
        .with("locked", bool_or(data.get("DifficultyLocked"), false));
    for key in ["Difficulty", "hardcore", "DifficultyLocked"] {
        data.remove(key);
    }
    data.insert("difficulty_settings", settings);
}

/// `LevelDatToSavedDataPreparationFix` (4771): the parts that become saved data get their new
/// names and formats.
fn saved_data_preparation(data: &mut Compound) {
    // The dragon fight.
    if let Some(Tag::Compound(mut fight)) = data.remove("DragonFight") {
        for (old, new) in [
            ("NeedsStateScanning", "needs_state_scanning"),
            ("DragonKilled", "dragon_killed"),
            ("PreviouslyKilled", "previously_killed"),
            ("Dragon", "dragon_uuid"),
            ("ExitPortalLocation", "exit_portal_location"),
            ("Gateways", "gateways"),
        ] {
            rename(&mut fight, old, new);
        }
        if bool_or(fight.remove("IsRespawning").as_ref(), false) {
            fight.insert("respawn_stage", "start");
            fight.insert("respawn_time", 0);
        }
        data.insert("dragon_fight", fight);
    }
    // The wandering trader.
    let trader = Compound::with_capacity(2)
        .with(
            "spawn_delay",
            int_or(data.get("WanderingTraderSpawnDelay"), 24000),
        )
        .with(
            "spawn_chance",
            int_or(data.get("WanderingTraderSpawnChance"), 25),
        );
    for key in [
        "WanderingTraderSpawnDelay",
        "WanderingTraderSpawnChance",
        "WanderingTraderId",
    ] {
        data.remove(key);
    }
    data.insert("wandering_trader_migration_data", trader);
    // The weather.
    let weather = Compound::with_capacity(5)
        .with(
            "clear_weather_time",
            int_or(data.get("clearWeatherTime"), 0),
        )
        .with("rain_time", int_or(data.get("rainTime"), 0))
        .with("thunder_time", int_or(data.get("thunderTime"), 0))
        .with("raining", bool_or(data.get("raining"), false))
        .with("thundering", bool_or(data.get("thundering"), false));
    for key in [
        "clearWeatherTime",
        "rainTime",
        "thunderTime",
        "raining",
        "thundering",
    ] {
        data.remove(key);
    }
    data.insert("weather_data", weather);
    // The scheduled functions.
    let events = match data.remove("ScheduledEvents") {
        Some(Tag::List(List(events))) => events
            .into_iter()
            .map(|mut event| {
                if let Tag::Compound(event) = &mut event {
                    rename(event, "Name", "id");
                    rename(event, "TriggerTime", "trigger_time");
                    if let Some(mut callback) = event.remove("Callback") {
                        if let Tag::Compound(callback) = &mut callback {
                            rename(callback, "Type", "type");
                            rename(callback, "Name", "id");
                        }
                        event.insert("callback", callback);
                    }
                }
                event
            })
            .collect(),
        _ => Vec::new(),
    };
    data.insert(
        "scheduled_events",
        Compound::with_capacity(1).with("events", List(events)),
    );
    // The world generation settings.
    if let Some(mut settings) = data.remove("WorldGenSettings") {
        if let Tag::Compound(settings) = &mut settings {
            rename(settings, "generate_features", "generate_structures");
        }
        data.insert("world_gen_settings", settings);
    }
}
