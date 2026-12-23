//! An empty server pauses after `pause-when-empty-seconds`, but plugins' chunk requests
//! (pregeneration) resume it and are served.

use hybrid_base::ChunkPos;
use hybrid_plugin_host::ServerHost;
use std::sync::atomic::AtomicBool;

use super::super::*;

impl Server {
    fn pause_test_step(&mut self) {
        self.wait_until_next_tick(0, true);
        self.tick_server();
        self.wait_until_next_tick(0, true);
    }

    fn overworld_has_full(&self, pos: ChunkPos) -> bool {
        match &self.worlds {
            Worlds::Sequential(worlds) => worlds
                .first()
                .and_then(Option::as_ref)
                .is_some_and(|w| w.level().chunks.is_full(pos)),
            Worlds::Parallel(_) => false,
        }
    }
}

#[test]
fn plugin_chunk_requests_resume_a_paused_server() {
    let dir = std::env::temp_dir().join(format!("hybrid-pause-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\npause-when-empty-seconds=1\n",
    )
    .unwrap();
    fs::write(dir.join(HYBRID_FILE), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    let mut server = builder.start().expect("server starts");

    // Empty for a second: paused, the game time stands.
    for _ in 0..30 {
        server.pause_test_step();
    }
    let paused_at = server.tick_count;
    server.pause_test_step();
    assert_eq!(server.tick_count, paused_at, "an empty server pauses");

    // A plugin asks for a chunk far from spawn: the server resumes and generates it.
    let services = crate::plugins::services(
        &server.frame,
        &server.compute,
        &server.config,
        &server.dir,
        &server.player_store,
    );
    let pos = ChunkPos::new(40, 40);
    services
        .request_chunk(hybrid_plugin_host::ChunkRequest {
            world: 0,
            plugin: "test",
            x: pos.x,
            z: pos.z,
            generate: true,
            token: 1,
        })
        .expect("the request is queued");
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut loaded = false;
    while !loaded && Instant::now() < deadline {
        server.pause_test_step();
        loaded = server.overworld_has_full(pos);
    }
    assert!(
        loaded,
        "the requested chunk is generated while nobody is online"
    );
    assert!(
        server.tick_count > paused_at,
        "the request resumed the server"
    );
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_restart_scheduled_while_paused_stops_the_server() {
    let dir = std::env::temp_dir().join(format!("hybrid-pause-restart-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\npause-when-empty-seconds=1\n",
    )
    .unwrap();
    fs::write(dir.join(HYBRID_FILE), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    let mut server = builder.start().expect("server starts");

    for _ in 0..30 {
        server.pause_test_step();
    }
    let paused_at = server.tick_count;
    server.pause_test_step();
    assert_eq!(server.tick_count, paused_at, "an empty server pauses");

    assert!(crate::operator::restart::schedule(
        &server.global,
        &server.frame,
        0,
        "test"
    ));
    server.pause_test_step();
    assert!(!server.running, "the paused server stops for the restart");
    assert!(server.frame.operator.restart.restarting());
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_save_while_paused_finishes_without_ticks() {
    let dir = std::env::temp_dir().join(format!("hybrid-pause-save-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\npause-when-empty-seconds=1\n",
    )
    .unwrap();
    fs::write(dir.join(HYBRID_FILE), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    let mut server = builder.start().expect("server starts");

    for _ in 0..30 {
        server.pause_test_step();
    }
    let paused_at = server.tick_count;
    // The save of a paused server (backups, `save-all`) runs in the held ticks.
    let saved = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&saved);
    server.save_everything(
        false,
        true,
        Some(Box::new(move |ok| done.store(ok, Ordering::SeqCst))),
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    while !saved.load(Ordering::SeqCst) && Instant::now() < deadline {
        server.pause_test_step();
    }
    assert!(
        saved.load(Ordering::SeqCst),
        "the save finishes while paused"
    );
    assert_eq!(server.tick_count, paused_at, "the server stays paused");
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn paused_server_releases_memory_after_ping_hold() {
    let dir = std::env::temp_dir().join(format!("hybrid-pause-hint-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\npause-when-empty-seconds=1\n",
    )
    .unwrap();
    fs::write(dir.join(HYBRID_FILE), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    let mut server = builder.start().expect("server starts");

    for _ in 0..30 {
        server.pause_test_step();
    }
    let paused_at = server.tick_count;
    // A server-list ping right at the pause must not suppress release for the entire pause.
    server.last_join_hint = Some(server.empty_ticks);
    server.memory_settle_ticks = 0;
    let mut released = false;
    for _ in 0..(super::HINT_HOLD_TICKS + 2 * 1200) {
        server.pause_test_step();
        if server.memory_settle_ticks > 0 {
            released = true;
            break;
        }
    }
    assert_eq!(server.tick_count, paused_at, "the server stays paused");
    assert!(
        released,
        "the paused server releases its memory after the hold"
    );
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_ping_before_the_pause_holds_the_memory_release_back_only_for_a_while() {
    let dir = std::env::temp_dir().join(format!("hybrid-pause-ping-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    fs::write(
        dir.join("server.properties"),
        "view-distance=2\nsimulation-distance=2\npause-when-empty-seconds=1\n",
    )
    .unwrap();
    fs::write(dir.join(HYBRID_FILE), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    builder.harness = true;
    let mut server = builder.start().expect("server starts");

    for _ in 0..30 {
        server.pause_test_step();
    }
    let paused_at = server.tick_count;
    // A server-list ping (the client of the player who just left) right at the pause.
    server.last_join_hint = Some(server.empty_ticks);
    server.memory_settle_ticks = 0;
    let mut released = false;
    for _ in 0..(super::HINT_HOLD_TICKS + 2 * 1200) {
        server.pause_test_step();
        if server.memory_settle_ticks > 0 {
            released = true;
            break;
        }
    }
    assert_eq!(server.tick_count, paused_at, "the server stays paused");
    assert!(
        released,
        "the paused server releases its memory after the hold"
    );
    drop(server);
    let _ = fs::remove_dir_all(&dir);
}
