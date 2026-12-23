use super::*;

/// A new player placed away from the world spawn (a plugin's spawn location, the parity
/// harness's scenario player) has its spawn chunks prepared where it will stand, not around
/// the world spawn (`PrepareSpawnTask`): it is placed only once the chunk under it is there.
/// Chunks prepared at the world spawn instead would go live (and run their generation's
/// post-processing) for a player that is never there, and the player would stand above
/// chunks that are not loaded yet.
#[test]
fn a_new_player_placed_elsewhere_waits_for_its_own_chunks() {
    let (dir, mut server) = start("join-new-at", "");
    let here = hybrid_base::ChunkPos::new(250, 250);
    let loaded = |server: &Server| match &server.worlds {
        Worlds::Sequential(worlds) => worlds[0]
            .as_ref()
            .is_some_and(|w| w.level().chunks.chunk(here).is_some()),
        Worlds::Parallel(_) => unreachable!("sequential test server"),
    };
    assert!(!loaded(&server), "the player's chunk is new terrain");
    let uuid = 0x5a7e;
    let _inbound = server.join_new_at(
        "Walker",
        uuid,
        None,
        2,
        ("minecraft:overworld", [4000.5, 100.0, 4000.5], [0.0, 0.0]),
    );
    let deadline = Instant::now() + WAIT;
    while !server.holds_player(WorldId(0), uuid) && Instant::now() < deadline {
        server.step_once();
    }
    assert!(
        server.holds_player(WorldId(0), uuid),
        "the player is placed"
    );
    assert!(loaded(&server), "placed only above its own loaded chunk");
    server.shutdown();

    // A restart and a server list ping must not pin the spawn, even with old settings.
    let mut server = start_in(
        &dir,
        r#"
[performance.chunks]
warm-spawn = true
[worlds."minecraft:overworld".performance.chunks]
warm-spawn = true
"#,
    );
    let config = fs::read_to_string(dir.join(HYBRID_FILE)).unwrap();
    assert!(!config.contains("warm-spawn"));
    server.warm_up();
    server.step_once();
    server.warm_up();
    server.run_in_world(
        WorldId(0),
        Box::new(|world| {
            let at = world.players.level.spawn.0;
            let spawn = hybrid_base::BlockPos::containing(at.x, at.y, at.z).chunk();
            for dx in -4..=4 {
                for dz in -4..=4 {
                    let pos = hybrid_base::ChunkPos::new(spawn.x + dx, spawn.z + dz);
                    assert!(world.chunks().level(pos) > hybrid_world::chunks::MAX_TICKET_LEVEL);
                }
            }
        }),
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
