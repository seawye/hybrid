use super::*;
use crate::rule::{AntiXrayMode, GeneratorEngine};
use crate::{Profile, RuleSet};

/// Every profile keeps the tick-exact redstone wire: Alternate Current changes what piston
/// doors, comparator circuits and update-order races end in, so it is opt-in only.
#[test]
fn redstone_wire_by_profile() {
    for profile in Profile::ALL {
        let rules = ServerRules::for_profile(profile);
        assert_eq!(
            rules.redstone.implementation,
            RedstoneImplementation::Vanilla,
            "{profile}"
        );
    }
}

/// Named plugin generators: parsed into the registered name and the id, and malformed
/// values refused when the configuration is read.
#[test]
fn plugin_generators_are_parsed_and_checked() {
    use crate::{Config, EnvOverrides, ServerProperties, plugin_generator};
    assert_eq!(
        plugin_generator("plugin:terra:overworld"),
        Some(Ok(("terra", "overworld")))
    );
    assert_eq!(plugin_generator("plugin:terra"), Some(Ok(("terra", ""))));
    assert_eq!(
        plugin_generator("bukkit:VoidGen:x"),
        Some(Ok(("bukkit", "VoidGen:x")))
    );
    assert!(matches!(plugin_generator("plugin:"), Some(Err(_))));
    assert!(matches!(plugin_generator("plugin:a/b"), Some(Err(_))));
    assert!(matches!(plugin_generator("bukkit::x"), Some(Err(_))));
    assert_eq!(plugin_generator("minecraft:overworld"), None);
    let config = |text: &str| {
        Config::from_parts(
            ServerProperties::default(),
            text.parse().unwrap(),
            &EnvOverrides::from_vars([]),
        )
    };
    let ok = config("[worlds.\"minecraft:overworld\".generation]\ngenerator = \"plugin:terra\"\n")
        .unwrap();
    let rules = ok.world_rules("minecraft:overworld");
    assert_eq!(rules.generation.generator, "plugin:terra");
    assert_eq!(rules.generation.engine, GeneratorEngine::Exact);
    assert_eq!(
        ok.world_rules("minecraft:the_nether").generation.generator,
        ""
    );
    assert!(config("[generation]\ngenerator = \"flat\"\n").is_err());
    assert!(config("[generation]\nengine = \"fast\"\n").is_err());
    assert!(config("[extra-worlds.farm]\ngenerator = \"bukkit:\"\n").is_err());
    let farm = config("[extra-worlds.farm]\ngenerator = \"bukkit:Iris:x\"\n").unwrap();
    assert_eq!(farm.extra_worlds[0].generator, "bukkit:Iris:x");
}

/// `performance` builds on `balanced`: a rule without a `performance` value takes the `balanced`
/// value, then the `vanilla` one; its own values win.
#[test]
fn performance_falls_back_to_paper() {
    let (vanilla, balanced, performance) = (
        WorldRules::for_profile(Profile::Vanilla),
        WorldRules::for_profile(Profile::Balanced),
        WorldRules::for_profile(Profile::Performance),
    );
    // Only `balanced` sets these.
    assert!(vanilla.exploits.tnt_duplication);
    assert!(!balanced.exploits.tnt_duplication);
    assert_eq!(performance.exploits, balanced.exploits);
    assert_eq!(performance.anti_xray.engine_mode, AntiXrayMode::Disabled);
    assert!(
        ServerRules::for_profile(Profile::Performance)
            .commands
            .bukkit_commands
    );
    // Neither sets it: `vanilla`.
    assert_eq!(
        performance.spawning.creature_interval,
        vanilla.spawning.creature_interval
    );
    // No profile changes the mob caps (farms must keep their rates).
    assert_eq!(balanced.spawning.monster_cap, VanillaOr::Vanilla);
    let caps = |s: &SpawningRules| {
        [
            s.monster_cap,
            s.creature_cap,
            s.ambient_cap,
            s.axolotls_cap,
            s.underground_water_creature_cap,
            s.water_creature_cap,
            s.water_ambient_cap,
        ]
    };
    assert_eq!(caps(&performance.spawning), [VanillaOr::Vanilla; 7]);
    assert!(balanced.parallel_chunk_ticks.enabled && performance.parallel_chunk_ticks.enabled);
    assert!(!vanilla.parallel_chunk_ticks.enabled);
    assert!(
        !WorldRules::for_profile(Profile::Spigot)
            .parallel_chunk_ticks
            .enabled
    );
    // `crowd` builds on `performance`, so on `balanced` as well.
    let crowd = WorldRules::for_profile(Profile::Crowd);
    assert_eq!(crowd.exploits, balanced.exploits);
    assert_eq!(crowd.spawning, performance.spawning);
    assert_eq!(crowd.distances, performance.distances);
}

/// The spawn intervals are Vanilla's in every profile.
#[test]
fn spawn_intervals_by_profile() {
    for profile in [Profile::Vanilla, Profile::Balanced, Profile::Performance] {
        let rules = WorldRules::for_profile(profile);
        let s = &rules.spawning;
        assert_eq!(
            [
                s.monster_interval,
                s.creature_interval,
                s.ambient_interval,
                s.axolotls_interval,
                s.underground_water_creature_interval,
                s.water_creature_interval,
                s.water_ambient_interval,
            ],
            [1, 400, 1, 1, 1, 1, 1],
            "{profile}"
        );
    }
}

/// Farms, redstone and chunk loaders keep ticking as far as in Vanilla: every profile takes the
/// simulation distance of server.properties, and the overload regulator lowers it only in
/// `spigot` (on weak hardware, where it is turned on).
#[test]
fn simulation_distance_is_vanillas_in_every_profile() {
    for profile in Profile::ALL {
        let rules = WorldRules::for_profile(profile);
        assert_eq!(
            rules.distances.simulation_distance,
            VanillaOr::Vanilla,
            "{profile}"
        );
        let lowered = profile == Profile::Spigot;
        assert_eq!(
            rules.overload.min_simulation_distance,
            if lowered {
                DisabledOr::Value(5)
            } else {
                DisabledOr::Disabled
            },
            "{profile}"
        );
    }
}

/// `balanced` runs the overload regulator with its farm-safe steps only (#799): no slower spawn
/// rounds, no paused wake-ups, no lower simulation distance; `performance` also slows spawn
/// rounds and pauses wake-ups, and `vanilla` has no regulator.
#[test]
fn balanced_overload_steps_are_farm_safe() {
    let (vanilla, balanced, performance) = (
        WorldRules::for_profile(Profile::Vanilla),
        WorldRules::for_profile(Profile::Balanced),
        WorldRules::for_profile(Profile::Performance),
    );
    assert_eq!(vanilla.overload.tick_millis, DisabledOr::Disabled);
    assert_eq!(vanilla.overload.memory_percent, DisabledOr::Disabled);
    assert_eq!(balanced.overload.tick_millis, DisabledOr::Value(45));
    assert_eq!(balanced.overload.memory_percent, DisabledOr::Value(85));
    assert_eq!(
        balanced.tracking.overload_tick_millis,
        DisabledOr::Value(45)
    );
    assert_eq!(balanced.overload.spawn_interval_scale, 1);
    assert!(!balanced.overload.pause_wake_ups);
    assert_eq!(
        balanced.overload.min_simulation_distance,
        DisabledOr::Disabled
    );
    assert_eq!(performance.overload.spawn_interval_scale, 4);
    assert!(performance.overload.pause_wake_ups);
}

/// Keys of removed rules (now Vanilla game rules or `server.properties` keys) are ignored with
/// a warning: a configuration that still sets them loads, top level and per world.
#[test]
fn removed_keys_still_load() {
    use crate::{Config, EnvOverrides, ServerProperties};
    let text = "[movement]\ntoo-fast-check = false\nelytra-too-fast-check = false\n\
                flying-kick = false\nwrong-movement-check = false\n\
                [performance.simulation]\nmax-chained-neighbor-updates = 10\n\
                [worlds.\"minecraft:overworld\".movement]\ntoo-fast-check = false\n";
    let config = Config::from_parts(
        ServerProperties::default(),
        text.parse().unwrap(),
        &EnvOverrides::from_vars([(
            "HYBRID_MOVEMENT__FLYING_KICK".to_owned(),
            "false".to_owned(),
        )]),
    )
    .unwrap();
    assert!(
        !config
            .world_rules("minecraft:overworld")
            .movement
            .wrong_movement_check
    );
}

/// The locator bar updates a moving player's dot every 5 ticks in `balanced` and `performance`
/// (its work grows with players²), every tick in `vanilla` and every 10 in `crowd`.
#[test]
fn locator_bar_interval_by_profile() {
    let interval = |profile| WorldRules::for_profile(profile).crowd.waypoint_interval;
    assert_eq!(interval(Profile::Vanilla), 1);
    assert_eq!(interval(Profile::Spigot), 1);
    assert_eq!(interval(Profile::Balanced), 5);
    assert_eq!(interval(Profile::Performance), 5);
    assert_eq!(interval(Profile::Crowd), 10);
}

/// `bedrock.attack-indicator`: the action bar by default, the three names in any case, an
/// unknown value refused.
#[test]
fn bedrock_attack_indicator_is_parsed() {
    use crate::{AttackIndicator, Config, EnvOverrides, ServerProperties};
    let config = |text: &str| {
        Config::from_parts(
            ServerProperties::default(),
            text.parse().unwrap(),
            &EnvOverrides::from_vars([]),
        )
    };
    let indicator = |value: &str| {
        config(&format!("[bedrock]\nattack-indicator = \"{value}\"\n"))
            .map(|c| c.server.bedrock.attack_indicator)
    };
    assert_eq!(
        config("").unwrap().server.bedrock.attack_indicator,
        AttackIndicator::ActionBar
    );
    assert_eq!(indicator("actionbar").unwrap(), AttackIndicator::ActionBar);
    assert_eq!(indicator("Title").unwrap(), AttackIndicator::Title);
    assert_eq!(indicator("off").unwrap(), AttackIndicator::Off);
    assert!(indicator("subtitle").is_err());
}
