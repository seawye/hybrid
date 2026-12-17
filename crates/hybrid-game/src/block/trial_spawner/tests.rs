use super::*;
use serde_json::Value;

#[test]
fn mob_targets_grow_with_players() {
    let c = TrialConfig::default();
    assert_eq!(c.target_total_mobs(0), 6);
    assert_eq!(c.target_total_mobs(2), 10);
    assert_eq!(c.target_simultaneous_mobs(0), 2);
    assert_eq!(c.target_simultaneous_mobs(3), 5);
}

#[test]
fn config_from_registry_json() {
    let json: Value = serde_json::from_str(
        r#"{"simultaneous_mobs": 1.0, "simultaneous_mobs_added_per_player": 0.5,
                "spawn_potentials": [{"data": {"entity": {"id": "minecraft:breeze"}}, "weight": 1}],
                "ticks_between_spawn": 20, "total_mobs": 2.0, "total_mobs_added_per_player": 1.0}"#,
    )
    .expect("json");
    let c = TrialConfig::from_json(&json);
    assert_eq!(c.ticks_between_spawn, 20);
    assert_eq!(c.target_simultaneous_mobs(1), 1);
    assert_eq!(c.target_total_mobs(1), 3);
    assert_eq!(c.spawn_potentials.0.len(), 1);
    assert_eq!(
        c.spawn_potentials.0[0].0.entity_name(),
        Some("minecraft:breeze")
    );
    assert_eq!(c.loot_tables_to_eject.len(), 2);
}

#[test]
fn nbt_round_trip() {
    let mut s = TrialSpawner {
        normal_config: ConfigRef::Named("minecraft:trial_chamber/melee/zombie".into()),
        ..TrialSpawner::default()
    };
    s.detected_players
        .push(0x1234_5678_9abc_def0_1122_3344_5566_7788);
    s.total_mobs_spawned = 3;
    s.cooldown_ends_at = 99;
    let mut c = Compound::new();
    s.save(&mut c);
    let back = TrialSpawner::load(&c);
    assert_eq!(back.detected_players, s.detected_players);
    assert_eq!(back.total_mobs_spawned, 3);
    assert_eq!(back.cooldown_ends_at, 99);
    assert_eq!(back.normal_config, s.normal_config);
}

#[test]
fn ejection_timing() {
    let s = TrialSpawner {
        cooldown_ends_at: 36_000 + 100,
        ..TrialSpawner::default()
    };
    // The cooldown started at 100: the shutter opens 40 ticks later, items every 30.
    assert!(!s.ready_to_open_shutter(139));
    assert!(s.ready_to_open_shutter(140));
    assert!(s.ready_to_eject(130));
    assert!(!s.ready_to_eject(131));
}
