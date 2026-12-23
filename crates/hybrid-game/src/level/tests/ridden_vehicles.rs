//! Vehicles that belong to the player aboard.

use super::*;

/// A vehicle with exactly one player aboard goes with that player's data, so its chunk neither
/// stores nor removes it.
#[test]
fn unloading_a_chunk_leaves_the_vehicle_of_a_player() {
    let mut level = flat_level();
    let boat = "{id:\"minecraft:oak_chest_boat\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}";
    assert!(level.load_entity(hybrid_nbt::snbt::parse_compound(boat).expect("snbt")));
    let uuid = 0x1_0000_0002_0000_0003_0000_0004;
    let boat = level.entities.store.by_uuid(uuid).expect("boat");
    let at = hybrid_base::Vec3::new(4.5, -60.0, 4.5);
    let mode = hybrid_config::GameMode::Survival;
    let rider = crate::block::spawner_tests::add_player(&mut level, at, mode);
    level.entities.add_passenger(rider, boat, false);
    let chunk = ChunkPos::new(0, 0);
    level.unload_hidden_entities(chunk);
    assert!(level.entities.store.contains(boat));
    assert_eq!(level.entity_list(chunk).expect("list").0.len(), 0);
    level.entities.remove_passenger(rider);
    level.unload_hidden_entities(chunk);
    assert!(!level.entities.store.contains(boat));
    assert_eq!(level.chunks.stored_entities(chunk).len(), 1);
}
