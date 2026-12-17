//! The scenario world's preparation, against the recorder's.

#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use hybrid_world::entity::NetworkId;

use super::ServerWorld;
use crate::scenario::Scenario;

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
