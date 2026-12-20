//! The scenario world's preparation, against the recorder's.

#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use hybrid_world::entity::NetworkId;

use super::ServerWorld;
use crate::scenario::Scenario;

#[test]
fn recorded_nether_generates_on_first_visit() {
    use crate::world::ScenarioWorld;
    use hybrid_base::BlockPos;

    let dir = std::env::temp_dir().join(format!("recorded-nether-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("region")).unwrap();
    std::fs::create_dir_all(dir.join("nether/region")).unwrap();
    let json = serde_json::json!({
        "world": {"seed": 1, "snapshot": dir, "dimensions": { "minecraft:the_nether": dir.join("nether") }},
        "region": [[0, 60, 0], [1, 61, 1]], "ticks": 1, "dimensions": true,
        "views": [{"dimension": super::NETHER, "region": [[0, 70, 0], [1, 71, 1]]}],
        "entities": [{"name": "p", "type": "minecraft:player", "dimension": super::NETHER, "pos": [0.5, 70.0, 0.5]}]
    });
    let scenario = Scenario::parse("recorded_nether", &json.to_string()).unwrap();
    let mut world = ServerWorld::new(&scenario.world).unwrap();
    let roof = BlockPos::new(0, 127, 0);
    world.select_dimension(super::NETHER).unwrap();
    assert!(!world.level().forced.contains(roof.chunk()));
    assert_ne!(world.pending_nether.as_ref().unwrap().tickets, []);
    world.select_dimension(super::OVERWORLD).unwrap();
    world
        .add_entities(&scenario.entities, scenario.entity_seed)
        .unwrap();
    world.step();
    world.select_dimension(super::NETHER).unwrap();
    assert!(world.pending_nether.is_none());
    assert!(world.level().forced.contains(roof.chunk()));
    assert!(world.is_loaded(roof));
    assert_eq!(
        world.block(roof).block(),
        super::BlockId::by_name("minecraft:bedrock").unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A snapshot's world without its entities starts empty and with the entity ids from 1, like
/// the recorder's: what chunk generation spawned (a mineshaft's chest minecart) goes without
/// dropping its loot and gives its id back. An id taken there shifted the four-tick rhythm of
/// every resting item (`(tickCount + id) % 4`).
#[test]
fn generated_entities_give_their_ids_back() {
    let snapshot = std::env::temp_dir().join(format!(
        "hybrid-generated-entity-ids-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(snapshot.join("region")).unwrap();
    let json = format!(
        r#"{{"world": {{"seed": 1, "snapshot": {}}}, "region": [[0, 60, 0], [15, 70, 15]],
            "ticks": 1, "dimensions": true}}"#,
        serde_json::to_string(&snapshot.display().to_string()).unwrap()
    );
    let scenario = Scenario::parse("generated_entity_ids", &json).unwrap();
    let mut world = ServerWorld::new(&scenario.world).unwrap();
    // As generated: a chest minecart with its loot table.
    world.server.command(
        "summon minecraft:chest_minecart 8 100 8 \
         {LootTable: \"minecraft:chests/abandoned_mineshaft\", NoGravity: 1b}",
    );
    let selected = world.selected;
    assert_eq!(
        world
            .server
            .world(selected)
            .level_mut()
            .entities
            .store
            .len(),
        1
    );
    world.restart_entity_ids(&scenario.world);
    world.server.step();
    let level = world.server.world(selected).level_mut();
    assert_eq!(
        level.entities.store.len(),
        0,
        "nothing left, no loot dropped"
    );
    assert_eq!(level.network_ids().next(), NetworkId(1));
    std::fs::remove_dir_all(&snapshot).unwrap();
}

#[test]
fn respawn_settles_snapshot_chunks_before_scheduled_ticks() {
    use crate::world::ScenarioWorld;
    use hybrid_base::BlockPos;
    use hybrid_data::block::{BlockState, ids};
    use hybrid_protocol::packets::play::serverbound::{ClientCommand, ClientCommandAction};
    use hybrid_protocol::sets::ServerboundPlay;

    let snapshot = std::env::temp_dir().join(format!("hybrid-respawn-{}", std::process::id()));
    std::fs::create_dir_all(snapshot.join("region")).unwrap();
    let json = serde_json::json!({
        "world": {"seed": 1, "snapshot": snapshot},
        "region": [[0, 60, 0], [15, 70, 15]], "dimensions": true, "ticks": 3,
        "rules": {"respawn_radius": "0"},
        "entities": [{"name": "player", "type": "minecraft:player", "client": true,
                      "pos": [8.5, 120.0, 8.5], "rot": [0, 0]}]
    });
    let scenario = Scenario::parse("respawn_ticks", &json.to_string()).unwrap();
    let mut world = ServerWorld::new(&scenario.world).unwrap();
    world.add_entities(&scenario.entities, 1).unwrap();
    world.client_begin().unwrap();
    world.client_end().unwrap();
    world.step();

    // Chunk (4, 0) is loaded but starts ticking only when the player respawns in (1, 0).
    let pos = BlockPos::new(64, 200, 8);
    world.server.command("setworldspawn 24 120 8");
    world.server.command("setblock 64 200 8 sand");
    world.server.command("kill player");
    world.step();
    assert!(!world.level().is_block_ticking(pos.chunk()));
    assert!(world.level().chunks.has_block_tick(pos, ids::SAND.0));

    world
        .send_packet(
            "player",
            ServerboundPlay::ClientCommand(ClientCommand {
                action: ClientCommandAction::PerformRespawn,
            }),
        )
        .unwrap();
    world.client_end().unwrap();
    world.step();
    assert_eq!(world.level().block(pos), BlockState::AIR);
    std::fs::remove_dir_all(&snapshot).unwrap();
}

/// The frames `ticks` of `json` run in the `performance` profile with `config` on top.
fn performance_frames(
    json: &serde_json::Value,
    config: &str,
    ticks: &[u32],
) -> Vec<crate::trace::Frame> {
    let mut scenario = Scenario::parse("performance_farm", &json.to_string()).unwrap();
    scenario.world.profile = "performance".to_owned();
    scenario.world.config = config.to_owned();
    let mut frames = Vec::new();
    crate::runner::stream(
        &scenario,
        crate::server_world::factory,
        crate::world::Execution::Parallel,
        &mut |_, frame| {
            if ticks.contains(&frame.tick) {
                frames.push(frame);
            }
            Ok(true)
        },
    )
    .unwrap();
    frames
}

/// The spawning floor of a mob farm (12 zombies at night) `afk` blocks below a creative
/// player.
fn mob_floor(afk: i32) -> serde_json::Value {
    let mut entities = vec![
        serde_json::json!({"name": "afk", "type": "minecraft:player",
        "pos": [7.5, f64::from(afk - 40), 7.5], "game_mode": "creative"}),
    ];
    for i in 0..12 {
        entities.push(
            serde_json::json!({"name": format!("z{i}"), "type": "minecraft:zombie",
            "pos": [f64::from(2 + 3 * (i % 4)) + 0.5, -40.0, f64::from(3 + 4 * (i / 4)) + 0.5],
            "seed": i + 1, "baby": false}),
        );
    }
    serde_json::json!({
        "dimensions": true, "time": 18000, "region": [[0, -61, 0], [15, -36, 15]],
        "ticks": 1500, "entities": entities,
        "setup": [
            {"op": "fill", "from": [0, -41, 0], "to": [15, -41, 15], "block": "minecraft:stone"},
            {"op": "set", "pos": [7, afk - 41, 7], "block": "minecraft:glass"}
        ]
    })
}

/// Zombies of the frame by name with their position.
fn zombies(frame: &crate::trace::Frame) -> std::collections::BTreeMap<String, [f64; 3]> {
    frame
        .entities
        .iter()
        .filter(|e| e.kind == "minecraft:zombie")
        .filter_map(|e| {
            let name = e.detail.as_ref()?.get("name")?.as_str()?;
            Some((name.to_owned(), e.pos))
        })
        .collect()
}

/// The performance profile keeps mob farms working: zombies on a spawning floor 24 blocks
/// below the AFK spot go on wandering after their first 10 seconds (Vanilla: 10 of 12 from
/// tick 300 to 1500), also with dynamic activation on (it once thought out of step with
/// Vanilla's goal ticks, and those mobs never chose a goal again: none walked), and a floor
/// 100 blocks away is not despawned at once (the profile's hard despawn range was 96).
#[test]
fn performance_keeps_mob_farm_floors_working() {
    let dynamic = "\n[performance.activation-range.dynamic]\nstart-distance = 12\n";
    for config in ["", dynamic] {
        let ticks: Vec<u32> = (300..=1500).collect();
        let frames = performance_frames(&mob_floor(24), config, &ticks);
        let before = zombies(&frames[0]);
        assert_eq!(before.len(), 12, "{config}");
        let walked = before
            .iter()
            .filter(|(name, at)| {
                frames.iter().any(|f| {
                    zombies(f)
                        .get(*name)
                        .is_some_and(|now| (now[0] - at[0]).abs() + (now[2] - at[2]).abs() > 0.5)
                })
            })
            .count();
        assert!(
            walked >= 8,
            "{walked} of 12 walked from tick 300 on {config}"
        );
    }
    let frames = performance_frames(&mob_floor(100), "", &[20]);
    assert_eq!(zombies(&frames[0]).len(), 12);
}

/// The performance profile merges item stacks like Vanilla: the items of one water stream stay
/// there instead of jumping through the wall into a parallel stream two blocks away.
#[test]
fn performance_keeps_items_in_their_stream() {
    let wall = |z: i32| {
        serde_json::json!({"op": "fill", "from": [0, -60, z], "to": [11, -59, z],
        "block": "minecraft:stone"})
    };
    let mut actions = vec![
        serde_json::json!({"tick": 1, "op": "place", "pos": [1, -60, 2], "block": "minecraft:water"}),
        serde_json::json!({"tick": 1, "op": "place", "pos": [1, -60, 4], "block": "minecraft:water"}),
    ];
    for i in 0..20 {
        for (tick, z, count) in [(40 + i * 20, 2, 1), (50 + i * 20, 4, 3)] {
            actions.push(serde_json::json!({"tick": tick, "op": "command", "command": format!(
                "summon minecraft:item 1.5 -59.9 {z}.5 {{Item:{{id:\"minecraft:cobblestone\",count:{count}}}}}"
            )}));
        }
    }
    let json = serde_json::json!({
        "dimensions": true, "region": [[0, -61, 0], [11, -57, 6]], "ticks": 600,
        "entities": [{"name": "afk", "type": "minecraft:player", "pos": [5.5, -60.0, 9.5],
                      "game_mode": "creative"}],
        "setup": [wall(1), wall(3), wall(5),
            {"op": "fill", "from": [0, -60, 1], "to": [0, -59, 5], "block": "minecraft:stone"},
            {"op": "fill", "from": [9, -60, 1], "to": [11, -59, 5], "block": "minecraft:stone"}],
        "actions": actions
    });
    let frames = performance_frames(&json, "", &[600]);
    let in_stream = |z: f64| -> u64 {
        frames[0]
            .entities
            .iter()
            .filter(|e| e.pos[2].floor() == z)
            .filter_map(|e| e.detail.as_ref()?.get("count")?.as_u64())
            .sum()
    };
    assert_eq!([in_stream(2.0), in_stream(4.0)], [20, 60]);
}

/// Non-player entities tick only in entity ticking range (`inEntityTickingRange`, simulation
/// level 31): a mob in a loaded entity ticking chunk on the simulation ring at level 32 stays.
#[test]
fn mobs_stay_still_on_the_block_ticking_simulation_ring() {
    use hybrid_base::{BlockPos, ChunkPos};
    use hybrid_world::chunks::Visibility;

    let snapshot = std::env::temp_dir().join(format!(
        "hybrid-entity-ticking-ring-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(snapshot.join("region")).unwrap();
    let json = serde_json::json!({
        "world": {"seed": 1, "snapshot": snapshot},
        "region": [[0, 60, 0], [15, 70, 15]], "ticks": 1, "dimensions": true
    });
    let scenario = Scenario::parse("entity_ticking_ring", &json.to_string()).unwrap();
    let mut world = ServerWorld::new(&scenario.world).unwrap();
    let selected = world.selected;
    let ring = ChunkPos::new(5, 0);
    {
        let chunks = &mut world.server.world(selected).level_mut().chunks;
        chunks.add_ticket(ring, 31);
        chunks.add_simulation_ticket(ChunkPos::new(4, 0), 31);
    }
    for _ in 0..400 {
        let level = world.server.world_ref(selected).level();
        if level.chunks.visibility(ring) == Visibility::Ticking && level.is_block_ticking(ring) {
            break;
        }
        world.server.step();
    }
    let level = world.server.world_ref(selected).level();
    assert_eq!(level.chunks.visibility(ring), Visibility::Ticking);
    assert!(level.is_block_ticking(ring));
    assert!(!level.chunks.in_entity_ticking_range(ring));

    world.server.command("summon minecraft:zombie 8.5 200 8.5");
    world.server.command("summon minecraft:zombie 88.5 200 8.5");
    for _ in 0..3 {
        world.server.step();
    }
    let level = world.server.world_ref(selected).level();
    let mut heights: Vec<(i32, f64)> = level
        .entities
        .store
        .ids()
        .filter_map(|id| level.entities.store.get(id))
        .map(|e| (BlockPos::containing(e.pos().x, 0.0, 0.0).x, e.pos().y))
        .collect();
    heights.sort_by_key(|h| h.0);
    assert_eq!(heights.len(), 2);
    assert!(heights[0].1 < 200.0, "the zombie at the forced chunk falls");
    assert!(
        (heights[1].1 - 200.0).abs() < f64::EPSILON,
        "the zombie on the ring stays"
    );
    std::fs::remove_dir_all(&snapshot).unwrap();
}

/// The performance profile keeps flush farms collecting like Vanilla: six items resting on
/// the floor of a lane are carried by water from a source at its back into a hopper with a
/// chest, both when the water stays (Vanilla 6 of 6) and when the source is gone after 10
/// ticks and only a wave runs down the lane (Vanilla 6 of 6). Resting items that checked for
/// water only every 4th tick (`items.idle-interval` 4) fell behind the front and stayed on the
/// floor (after the 10-tick flush none of six reached the hopper).
#[test]
fn performance_flush_farms_collect_every_item() {
    let (y, lanes) = (-60, [(2, None, "stone"), (5, Some(10), "gravel")]);
    let mut setup = Vec::new();
    let mut actions = Vec::new();
    for z in [1, 4, 7] {
        setup.push(
            serde_json::json!({"op": "fill", "from": [-1, y, z], "to": [9, y + 1, z],
            "block": "minecraft:stone"}),
        );
    }
    for x in [-1, 8] {
        setup.push(
            serde_json::json!({"op": "fill", "from": [x, y, 1], "to": [x, y + 1, 7],
            "block": "minecraft:stone"}),
        );
    }
    for (z, pulse, kind) in lanes {
        setup.push(
            serde_json::json!({"op": "set", "pos": [7, y - 1, z], "block": "minecraft:hopper"}),
        );
        setup.push(
            serde_json::json!({"op": "set", "pos": [7, y - 2, z], "block": "minecraft:chest"}),
        );
        for x in 1..7 {
            actions.push(serde_json::json!({"tick": 5, "op": "command", "command": format!(
                "summon minecraft:item {x}.5 -59.9 {z}.5 {{Item:{{id:\"minecraft:{kind}\",count:1}}}}"
            )}));
        }
        actions.push(serde_json::json!({"tick": 60, "op": "place", "pos": [0, y, z], "block": "minecraft:water"}));
        if let Some(p) = pulse {
            actions.push(
                serde_json::json!({"tick": 60 + p, "op": "place", "pos": [0, y, z],
                "block": "minecraft:air"}),
            );
        }
    }
    let json = serde_json::json!({
        "dimensions": true, "block_entities": true, "region": [[-1, y - 2, 1], [9, y + 1, 7]],
        "ticks": 400, "setup": setup, "actions": actions,
        "entities": [{"name": "afk", "type": "minecraft:player", "pos": [4.5, -60.0, 10.5],
                      "game_mode": "creative"}]
    });
    let frames = performance_frames(&json, "", &[400]);
    let all = crate::farm::items(&frames[0]);
    let lying: Vec<_> = frames[0]
        .entities
        .iter()
        .filter(|e| e.kind == "minecraft:item")
        .map(|e| e.pos)
        .collect();
    for (_, _, kind) in lanes {
        let collected = all.get(&format!("minecraft:{kind}")).copied().unwrap_or(0)
            - frames[0]
                .entities
                .iter()
                .filter_map(|e| e.detail.as_ref())
                .filter(|d| {
                    d.get("item").and_then(|i| i.as_str()) == Some(&format!("minecraft:{kind}"))
                })
                .filter_map(|d| d.get("count")?.as_u64())
                .sum::<u64>();
        assert_eq!(collected, 6, "{kind}: items left at {lying:?}");
    }
}

/// `/damage ... by <player>` from the overworld's console on a dragon in the End keeps the
/// player as the cause (`DamageCommand` hurts with the causing entity of any dimension): the
/// dragon, which takes no damage without a causing player or an explosion, is hurt.
#[test]
fn damage_from_another_dimension_keeps_the_attacker() {
    use crate::world::ScenarioWorld;

    let json = serde_json::json!({
        "region": [[0, -61, 0], [3, -58, 3]], "ticks": 1, "dimensions": true,
        "views": [{"dimension": super::END, "region": [[0, 60, 0], [3, 63, 3]]}],
        "entities": [{"name": "slayer", "type": "minecraft:player", "dimension": super::END,
                      "pos": [0.5, 70.0, 0.5]}]
    });
    let scenario = Scenario::parse("damage_elsewhere", &json.to_string()).unwrap();
    let mut world = ServerWorld::new(&scenario.world).unwrap();
    world
        .add_entities(&scenario.entities, scenario.entity_seed)
        .unwrap();
    world.step();
    world.server.command(
        "execute in minecraft:the_end run summon minecraft:ender_dragon 0.5 70 0.5 {NoAI:1b}",
    );
    world.server.command(
        "damage @e[type=minecraft:ender_dragon,limit=1] 10 minecraft:player_attack by slayer",
    );
    world.step();
    world.select_dimension(super::END).unwrap();
    let entities = &world.level().entities;
    // The End's own fight may have a dragon too: one of them took the hit.
    let health: Vec<f32> = entities
        .store
        .ids()
        .filter_map(|id| entities.mob(id))
        .filter(|m| m.kind == hybrid_game::mob::Kind::EnderDragon)
        .map(|m| m.health)
        .collect();
    assert!(
        health.iter().any(|&h| h < 200.0),
        "the dragon ignored the player's damage: {health:?}"
    );
}
