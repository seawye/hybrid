//! Session recording on a world in the own format (#376) and in Spigot's layout: a player
//! joins and walks, the snapshot ends up as Anvil files of the recorded dimension, and the
//! recording replays as a scenario.

#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use hybrid_base::jcast;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use hybrid_protocol::client::TestClient;
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::play::serverbound::{
    AcceptTeleportation, ClientTickEnd, MoveFlags, MovePlayerPos, PlayerLoaded,
};
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_protocol::types::{GameProfile, Uuid};
use hybrid_server::{ServerBuilder, VirtualConnection};
use hybrid_test::scenario::Scenario;
use hybrid_test::world::Execution;

const TIMEOUT: Duration = Duration::from_secs(30);

/// A virtual connection as a byte stream with uncompressed length-prefixed frames.
struct Mem {
    conn: VirtualConnection,
    input: Vec<u8>,
    pos: usize,
    output: Vec<u8>,
}

impl Read for Mem {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.input.len() {
            let deadline = Instant::now() + TIMEOUT;
            let body = loop {
                match self.conn.from_server.try_recv() {
                    Ok(body) => break body,
                    Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => return Ok(0),
                    Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                        if Instant::now() > deadline {
                            return Err(io::ErrorKind::TimedOut.into());
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
            };
            self.input.clear();
            self.pos = 0;
            write_varint(&mut self.input, i32::try_from(body.len()).unwrap());
            self.input.extend_from_slice(&body);
        }
        let n = buf.len().min(self.input.len() - self.pos);
        buf[..n].copy_from_slice(&self.input[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl Write for Mem {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.output.extend_from_slice(buf);
        loop {
            let (mut len, mut shift, mut header, mut complete) = (0usize, 0, 0, false);
            for &b in self.output.iter().take(5) {
                len |= usize::from(b & 0x7F) << shift;
                shift += 7;
                header += 1;
                if b & 0x80 == 0 {
                    complete = true;
                    break;
                }
            }
            if !complete || self.output.len() < header + len {
                return Ok(buf.len());
            }
            let body = self.output[header..header + len].to_vec();
            self.output.drain(..header + len);
            self.conn
                .to_server
                .blocking_send(body)
                .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn files(dir: &Path, ext: &str) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == ext))
        .count()
}

/// An own command that changes the settings (`hybrid reload config` of the console while
/// the player was on, [`record_walk`]) is marked `own` in the recording: the replay ends before
/// it and the rest of the session counts as not comparable, never as equal.
fn own_command_is_not_compared(session: &Path, packets: &Path) {
    use hybrid_server::Untracked;
    use hybrid_test::session::{ends_untracked, not_comparable, scenario, ticks};
    let text = std::fs::read_to_string(packets).unwrap();
    let entry: serde_json::Value = text
        .lines()
        .find(|l| l.contains("\"untracked\""))
        .map_or_else(
            || panic!("the own command is not marked:\n{text}"),
            |l| serde_json::from_str(l).unwrap(),
        );
    assert_eq!(entry["kind"], "own", "{entry}");
    let tick = entry["tick"].as_u64().unwrap();
    let json = scenario(session, None, None).expect("session scenario");
    assert!(ends_untracked(&json), "{json}");
    assert!(json["ticks"].as_u64().unwrap() <= tick, "{json}");
    let excluded = not_comparable(session, 0, None).expect("not comparable");
    assert_eq!(excluded.kind, Untracked::Own);
    assert_eq!(excluded.tick, tick);
    assert_eq!(excluded.ticks, ticks(session) - tick);
    // A segment that starts at the change compares nothing; one after it is not affected.
    assert_eq!(not_comparable(session, tick, None), Some(excluded));
    assert_eq!(not_comparable(session, tick + 1, None), None);
    // Entries of recordings from before `kind`.
    assert_eq!(Untracked::of_entry(None, "plugin"), Untracked::Plugin);
    assert_eq!(
        Untracked::of_entry(None, "console hybrid"),
        Untracked::Own
    );
    assert_eq!(
        Untracked::of_entry(None, "console fill"),
        Untracked::Command
    );
}

/// Starts a server in `dir` with the `[storage]` lines `storage`, lets a remote player join
/// and walk, stops it and returns the recording and the player's start position.
fn record_walk(dir: &Path, storage: &str) -> (std::path::PathBuf, hybrid_protocol::types::Vec3) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    // A flat world: noise generation of the spawn in a debug build can hold the join back for
    // longer than the receive timeout on a busy machine, and this test is not about worldgen.
    std::fs::write(
        dir.join("server.properties"),
        "view-distance=2\nlevel-type=minecraft:flat\n",
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(
        dir.join("hybrid.toml"),
        format!("profile = \"vanilla\"\n[storage]\n{storage}\n[debug]\nsession-recording = true\n"),
    )
    .unwrap();
    let mut builder = ServerBuilder::new(dir);
    builder.network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    // A remote client (not a test bot): it starts the session. A remote virtual connection is
    // a Bedrock player of the frontend to the server (#434).
    let name = "Walker";
    let conn = opener.open_remote(
        GameProfile {
            id: Uuid::offline(name),
            name: name.to_owned(),
            properties: Vec::new(),
        },
        ([127, 0, 0, 1], 0).into(),
    );
    let mut client = TestClient::new(Mem {
        conn,
        input: Vec::new(),
        pos: 0,
        output: Vec::new(),
    });
    client.handshake("localhost", 25565, Intent::Login).unwrap();
    client.login(name, None).unwrap();
    client.configure().unwrap();
    let recv = |client: &mut TestClient<Mem>| {
        ClientboundPlay::decode(&client.recv_raw().expect("receive")).expect("decode")
    };
    let teleport = loop {
        if let ClientboundPlay::PlayerPosition(t) = recv(&mut client) {
            break t;
        }
    };
    let pos = teleport.change.position;
    client
        .send(&AcceptTeleportation {
            id: teleport.teleport_id,
            x: pos.x,
            y: pos.y,
            z: pos.z,
            y_rot: teleport.change.y_rot,
            x_rot: teleport.change.x_rot,
        })
        .unwrap();
    while !matches!(recv(&mut client), ClientboundPlay::LevelChunkWithLight(_)) {}
    client.send(&PlayerLoaded).unwrap();
    for step in 1..=10 {
        let flags = MoveFlags {
            on_ground: true,
            horizontal_collision: false,
        };
        let x = pos.x + f64::from(step) * 0.1;
        client
            .send(&MovePlayerPos {
                x,
                y: pos.y,
                z: pos.z,
                flags,
            })
            .unwrap();
        client.send(&ClientTickEnd).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    // An own command that may change the simulation while the session runs.
    handle.console("hybrid reload config".to_owned());
    // The recorder marks it at the start of the next server tick: a slow snapshot tick on a
    // busy machine may hold that tick back until after the stop otherwise.
    let tick_count = || {
        let (tx, rx) = std::sync::mpsc::channel();
        handle.run_global(move |server| {
            let _ = tx.send(server.tick_count());
        });
        rx.recv_timeout(TIMEOUT).expect("the server ticks")
    };
    let command_tick = tick_count();
    while tick_count() <= command_tick {
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(client);
    std::thread::sleep(Duration::from_millis(300));
    handle.stop();
    thread.join().unwrap();

    let recordings: Vec<_> = std::fs::read_dir(dir.join("recordings"))
        .expect("a recording")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    assert_eq!(recordings.len(), 1, "{recordings:?}");
    (recordings[0].clone(), pos)
}

#[test]
fn own_format_session_is_recorded_as_anvil_and_replays() {
    let dir = std::env::temp_dir().join(format!("hybrid-session-own-{}", std::process::id()));
    let (session, pos) = record_walk(&dir, "world-format = \"hybrid\"");
    let session = &session;
    assert!(
        files(
            &dir.join("world/dimensions/minecraft/overworld/region"),
            "vwr"
        ) > 0,
        "the world is not in the own format"
    );
    // The conversion runs beside the server; it is done when `world/` exists.
    let deadline = Instant::now() + TIMEOUT;
    while !session.join("world").is_dir() {
        assert!(Instant::now() < deadline, "the snapshot was not converted");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!session.join("world-own").exists());
    let region = session.join("world/region");
    assert!(files(&region, "mca") > 0, "no Anvil region files");
    assert_eq!(files(&region, "vwr"), 0);
    // The player's chunk is in the snapshot.
    let (cx, cz) = (
        jcast::d2i(pos.x.floor()) >> 4,
        jcast::d2i(pos.z.floor()) >> 4,
    );
    let path = region.join(format!("r.{}.{}.mca", cx >> 5, cz >> 5));
    let file = hybrid_storage::region::RegionFile::open(&path, false)
        .unwrap()
        .expect("the player's region file");
    assert!(
        file.read_record(hybrid_base::ChunkPos::new(cx, cz))
            .unwrap()
            .is_some(),
        "the player's chunk is not in the snapshot"
    );

    // Recorded as a Bedrock player, which the parity replay does not compare (#434); as a Java
    // player it replays.
    let packets = session.join("packets.jsonl");
    let text = std::fs::read_to_string(&packets).unwrap();
    assert!(
        text.contains("\"edition\":\"bedrock\""),
        "not marked as Bedrock"
    );
    let rejected = hybrid_test::session::scenario(session, None, None).unwrap_err();
    assert!(
        rejected.starts_with(hybrid_test::session::ONLY_BEDROCK),
        "{rejected}"
    );
    std::fs::write(
        &packets,
        text.replace("\"edition\":\"bedrock\"", "\"edition\":\"java\""),
    )
    .unwrap();
    let json = hybrid_test::session::scenario(session, None, None).expect("session scenario");
    let scenario = Scenario::parse("session_own_format", &json.to_string()).expect("scenario");
    let trace = hybrid_test::runner::record(
        &scenario,
        hybrid_test::server_world::factory,
        Execution::Serial,
    )
    .expect("the session replays");
    assert!(trace.frames.len() > 1, "{} frames", trace.frames.len());
    own_command_is_not_compared(session, &packets);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A world in Spigot's layout (`world_nether/`, `world_the_end/`) records like any other: the
/// session's snapshot holds the recorded dimension's folders, which a Vanilla replay reads as
/// its own overworld, without any setting.
#[test]
fn spigot_layout_session_replays() {
    let dir = std::env::temp_dir().join(format!("hybrid-session-spigot-{}", std::process::id()));
    let (session, _) = record_walk(&dir, "layout = \"spigot\"\nworld-format = \"anvil\"");
    assert!(
        dir.join("world_nether").is_dir(),
        "not in the Spigot layout"
    );
    assert!(
        files(&session.join("world/region"), "mca") > 0,
        "no Anvil region files"
    );
    // The remote test client is recorded as a Bedrock player; replayed as a Java one.
    let packets = session.join("packets.jsonl");
    let text = std::fs::read_to_string(&packets).unwrap();
    std::fs::write(
        &packets,
        text.replace("\"edition\":\"bedrock\"", "\"edition\":\"java\""),
    )
    .unwrap();
    let json = hybrid_test::session::scenario(&session, None, None).expect("session scenario");
    let snapshot = json["world"]["snapshot"].as_str().expect("a snapshot");
    assert_eq!(
        Path::new(snapshot),
        std::fs::canonicalize(session.join("world")).unwrap()
    );
    let scenario = Scenario::parse("session_spigot_layout", &json.to_string()).expect("scenario");
    let trace = hybrid_test::runner::record(
        &scenario,
        hybrid_test::server_world::factory,
        Execution::Serial,
    )
    .expect("the session replays");
    assert!(trace.frames.len() > 1, "{} frames", trace.frames.len());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn checkpoint_preserves_a_dig_until_the_matching_stop() {
    use hybrid_test::session::{Start, scenario_from};
    let dir = std::env::temp_dir().join(format!("hybrid-dig-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("world")).unwrap();
    std::fs::write(dir.join("meta.json"), r#"{"seed":1}"#).unwrap();
    std::fs::write(dir.join("state.json"), r#"{"players":[{"name":"p0","pos":[8.5,-59,8.5],"rot":[0,0],"game_mode":"survival","food":20,"inventory":[[0,"minecraft:wooden_pickaxe",1]]}]}"#).unwrap();
    std::fs::write(
        dir.join("packets.jsonl"),
        r#"{"tick":1,"player":"p0","packet":"player_action","data":"000000020000008fc40101"}
{"tick":20,"player":"p0","packet":"move_player_status_only","data":"01"}
{"tick":24,"player":"p0","packet":"player_action","data":"030000020000008fc40102"}
"#,
    )
    .unwrap();
    let start = Start::checkpoint(24, &dir).unwrap();
    let mut json = scenario_from(&dir, &start, Some(25), None, None).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(json["entities"][0]["dig"]["elapsed"], 23);
    json["world"] = serde_json::json!({"seed":1});
    json["setup"] = serde_json::json!([{"op":"set","pos":[8,-60,8],"block":"minecraft:stone"}]);
    let scenario = Scenario::parse("checkpoint_dig", &json.to_string()).unwrap();
    let trace = hybrid_test::runner::record(
        &scenario,
        hybrid_test::server_world::factory,
        Execution::Serial,
    )
    .unwrap();
    let index = trace
        .index_of(hybrid_base::BlockPos::new(8, -60, 8))
        .unwrap();
    let block = |tick: usize| {
        &trace.palette[usize::try_from(trace.frames[tick].blocks.get(index).unwrap()).unwrap()]
    };
    assert_eq!(block(0), "minecraft:stone");
    assert_eq!(block(1), "minecraft:air");
}

#[test]
fn checkpoint_dig_state_resumes_a_delayed_destroy() {
    use hybrid_test::session::{Start, scenario_from};
    let dir = std::env::temp_dir().join(format!("hybrid-delayed-{}", std::process::id()));
    let checkpoint = dir.join("checkpoints/12");
    std::fs::create_dir_all(dir.join("world")).unwrap();
    std::fs::create_dir_all(checkpoint.join("world")).unwrap();
    std::fs::write(dir.join("meta.json"), r#"{"seed":1}"#).unwrap();
    let player = r#""pos":[8.5,-59,8.5],"rot":[0,0],"game_mode":"survival","food":20,"inventory":[[0,"minecraft:wooden_pickaxe",1]]"#;
    // The stop after 4 of the 23 ticks a wooden pickaxe needs for stone leaves the destroy
    // delayed past the checkpoint, as the recorder keeps it there.
    std::fs::write(
        checkpoint.join("state.json"),
        format!(
            r#"{{"players":[{{"name":"p0",{player},"dig":{{"pos":[8,-60,8],"face":1,"elapsed":10,"active":false,"crack":4,"delayed":{{"pos":[8,-60,8],"elapsed":10}}}}}}]}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("packets.jsonl"),
        format!(
            r#"{{"tick":0,"join":"p0",{player}}}
{{"tick":1,"player":"p0","packet":"move_player_status_only","data":"01"}}
{{"tick":2,"player":"p0","packet":"player_action","data":"000000020000008fc40101"}}
{{"tick":6,"player":"p0","packet":"player_action","data":"030000020000008fc40102"}}
"#
        ),
    )
    .unwrap();
    let stone = |start: &Start| {
        let mut json = scenario_from(&dir, start, Some(40), None, None).unwrap();
        json["world"] = serde_json::json!({"seed":1});
        json["setup"] = serde_json::json!([{"op":"set","pos":[8,-60,8],"block":"minecraft:stone"}]);
        let scenario = Scenario::parse("delayed_dig", &json.to_string()).unwrap();
        let trace = hybrid_test::runner::record(
            &scenario,
            hybrid_test::server_world::factory,
            Execution::Serial,
        )
        .unwrap();
        let index = trace
            .index_of(hybrid_base::BlockPos::new(8, -60, 8))
            .unwrap();
        trace
            .frames
            .iter()
            .map(|f| {
                trace.palette[usize::try_from(f.blocks.get(index).unwrap()).unwrap()]
                    == "minecraft:stone"
            })
            .collect::<Vec<_>>()
    };
    let whole = stone(&Start::session(&dir));
    let resumed = stone(&Start::checkpoint(12, &checkpoint).unwrap());
    std::fs::remove_dir_all(dir).unwrap();
    // Frame k of the segment is frame 12 + k of the whole session.
    let broken = whole.iter().position(|s| !s).unwrap();
    let n = resumed.len().min(whole.len() - 12);
    assert!(broken > 13 && broken < 12 + n, "broken at frame {broken}");
    assert_eq!(whole[12..12 + n], resumed[..n]);
}

#[test]
fn checkpoint_health_reaches_the_scenario_and_old_states_keep_full_health() {
    use hybrid_test::session::{Start, scenario_from};
    let player = |health: &str| {
        let dir = std::env::temp_dir().join(format!(
            "hybrid-health-{}-{}",
            std::process::id(),
            health.len()
        ));
        std::fs::create_dir_all(dir.join("world")).unwrap();
        std::fs::write(dir.join("meta.json"), r#"{"seed":1}"#).unwrap();
        std::fs::write(
            dir.join("state.json"),
            format!(
                r#"{{"players":[{{"name":"p0","pos":[8.5,-59,8.5],"rot":[0,0],"game_mode":"survival","food":20{health},"inventory":[]}}]}}"#
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("packets.jsonl"),
            "{\"tick\":2,\"player\":\"p0\",\"packet\":\"move_player_status_only\",\"data\":\"01\"}\n",
        )
        .unwrap();
        let start = Start::checkpoint(1, &dir).unwrap();
        let json = scenario_from(&dir, &start, Some(3), None, None).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        let entity = json["entities"][0].clone();
        let scenario = Scenario::parse("checkpoint_health", &json.to_string()).unwrap();
        (entity, scenario.entities[0].health)
    };
    let (entity, health) = player(r#","health":6.25338316"#);
    assert_eq!(entity["health"], 6.25338316);
    assert_eq!(health, Some(6.253_383_f32));
    let (entity, health) = player("");
    assert!(entity.get("health").is_none(), "{entity}");
    assert_eq!(health, None);
}

#[test]
fn checkpoint_container_counter_reaches_the_scenario_and_old_states_start_at_zero() {
    use hybrid_test::session::{Start, scenario_from};
    let player = |counter: &str| {
        let dir = std::env::temp_dir().join(format!(
            "hybrid-counter-{}-{}",
            std::process::id(),
            counter.len()
        ));
        std::fs::create_dir_all(dir.join("world")).unwrap();
        std::fs::write(dir.join("meta.json"), r#"{"seed":1}"#).unwrap();
        std::fs::write(
            dir.join("state.json"),
            format!(
                r#"{{"players":[{{"name":"p0","pos":[8.5,-59,8.5],"rot":[0,0],"game_mode":"survival","food":20{counter},"inventory":[]}}]}}"#
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("packets.jsonl"),
            "{\"tick\":2,\"player\":\"p0\",\"packet\":\"move_player_status_only\",\"data\":\"01\"}\n",
        )
        .unwrap();
        let start = Start::checkpoint(1, &dir).unwrap();
        let json = scenario_from(&dir, &start, Some(3), None, None).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        let entity = json["entities"][0].clone();
        let scenario = Scenario::parse("checkpoint_counter", &json.to_string()).unwrap();
        (entity, scenario.entities[0].container_counter)
    };
    let (entity, counter) = player(r#","container_counter":4"#);
    assert_eq!(entity["container_counter"], 4);
    assert_eq!(counter, Some(4));
    let (entity, counter) = player("");
    assert!(entity.get("container_counter").is_none(), "{entity}");
    assert_eq!(counter, None);
}
