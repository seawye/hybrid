//! Session recording across dimensions (#1124): an operator goes overworld → Nether →
//! overworld in one session and plays in the End in the next. The recordings keep the player's
//! anonymous id across the changes, write `dimension` entries and snapshot every dimension;
//! their scenarios place the player in its dimension and observe the regions there, and replay
//! on Hybrid.
//!
//! With `HYBRID_SESSION_RECORDINGS=<dir>` the two recordings are kept in `<dir>/session_nether/`
//! and `<dir>/session_end/`: the nightly compares them with Vanilla (`cargo xtask parity replay`).

#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hybrid_protocol::client::TestClient;
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::play::serverbound::{
    AcceptTeleportation, ChatCommand, ClientCommand, ClientCommandAction, ClientTickEnd, MoveFlags,
    MovePlayerPos, PlayerLoaded,
};
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_protocol::types::{GameProfile, Uuid, Vec3};
use hybrid_server::{ServerBuilder, VirtualConnection, VirtualOpener};
use hybrid_test::scenario::Scenario;
use hybrid_test::world::Execution;

const TIMEOUT: Duration = Duration::from_secs(60);
const NAME: &str = "Traveller";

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

/// A client of the test player and where it stands.
struct Player {
    client: TestClient<Mem>,
    pos: Vec3,
}

impl Player {
    fn recv(&mut self) -> ClientboundPlay {
        loop {
            let raw = self.client.recv_raw().expect("receive");
            match ClientboundPlay::decode(&raw).expect("decode") {
                ClientboundPlay::Disconnect(d) => panic!("disconnected: {d:?}"),
                // A debug build may take long for a dimension's chunks.
                ClientboundPlay::KeepAlive(k) => self
                    .client
                    .send(&hybrid_protocol::packets::play::serverbound::KeepAlive { id: k.id })
                    .unwrap(),
                // A client asks for the next chunks.
                ClientboundPlay::ChunkBatchFinished(_) => self
                    .client
                    .send(
                        &hybrid_protocol::packets::play::serverbound::ChunkBatchReceived {
                            desired_chunks_per_tick: 64.0,
                        },
                    )
                    .unwrap(),
                packet => return packet,
            }
        }
    }

    /// Joins and loads like a client.
    fn join(opener: &VirtualOpener) -> Player {
        let conn = opener.open_remote(
            GameProfile {
                id: Uuid::offline(NAME),
                name: NAME.to_owned(),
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
        client.login(NAME, None).unwrap();
        client.configure().unwrap();
        let mut player = Player {
            client,
            pos: Vec3::new(0.0, 0.0, 0.0),
        };
        player.placed(true);
        player
    }

    /// Waits for the server's teleport (a join, a dimension change), accepts it and reports
    /// the world loaded.
    fn placed(&mut self, new_world: bool) {
        let deadline = Instant::now() + TIMEOUT;
        let teleport = loop {
            if let ClientboundPlay::PlayerPosition(t) = self.recv() {
                break t;
            }
            assert!(Instant::now() < deadline, "not placed");
        };
        let pos = teleport.change.position;
        self.client
            .send(&AcceptTeleportation {
                id: teleport.teleport_id,
                x: pos.x,
                y: pos.y,
                z: pos.z,
                y_rot: teleport.change.y_rot,
                x_rot: teleport.change.x_rot,
            })
            .unwrap();
        while new_world && !matches!(self.recv(), ClientboundPlay::LevelChunkWithLight(_)) {
            assert!(Instant::now() < deadline, "no chunks");
        }
        self.client.send(&PlayerLoaded).unwrap();
        self.pos = pos;
    }

    /// Flies `steps` ticks along x by `dx` per tick (a creative player that does not fall).
    fn fly(&mut self, steps: u32, dx: f64) {
        for _ in 0..steps {
            self.pos.x += dx;
            self.client
                .send(&MovePlayerPos {
                    x: self.pos.x,
                    y: self.pos.y,
                    z: self.pos.z,
                    flags: MoveFlags {
                        on_ground: false,
                        horizontal_collision: false,
                    },
                })
                .unwrap();
            self.client.send(&ClientTickEnd).unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn command(&mut self, command: &str) {
        self.client
            .send(&ChatCommand {
                command: command.to_owned(),
            })
            .unwrap();
    }

    /// A teleport into another dimension: waits until the player is placed there.
    fn travel(&mut self, command: &str) {
        self.command(command);
        self.respawned();
    }

    /// Waits for a dimension change and its placement.
    fn respawned(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        while !matches!(self.recv(), ClientboundPlay::Respawn(_)) {
            assert!(Instant::now() < deadline, "no dimension change");
        }
        self.placed(true);
    }
}

/// The recordings of the server in `dir`, oldest first.
fn recordings(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir.join("recordings"))
        .expect("recordings")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// Waits until the server ended the session it records in its newest folder after `before`.
fn wait_session_end(dir: &Path, before: usize) -> PathBuf {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let all = recordings(dir);
        if all.len() > before
            && let Some(last) = all.last()
            && last.join("complete").is_file()
        {
            return last.clone();
        }
        assert!(Instant::now() < deadline, "the session did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The entries of a recording.
fn entries(session: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(session.join("packets.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The remote test client is recorded as a Bedrock player (#434); replayed as a Java one.
fn as_java(session: &Path) {
    let packets = session.join("packets.jsonl");
    let text = std::fs::read_to_string(&packets).unwrap();
    std::fs::write(
        &packets,
        text.replace("\"edition\":\"bedrock\"", "\"edition\":\"java\""),
    )
    .unwrap();
}

/// The scenario of `session`, replayed on Hybrid; with `HYBRID_SESSION_RECORDINGS` the
/// recording is also copied there as `<name>/` for `cargo xtask parity replay`.
fn replays(session: &Path, name: &str) -> serde_json::Value {
    as_java(session);
    let json = hybrid_test::session::scenario(session, None, None).expect("session scenario");
    let scenario = Scenario::parse(name, &json.to_string()).expect("scenario");
    let trace = hybrid_test::runner::record(
        &scenario,
        hybrid_test::server_world::factory,
        Execution::Serial,
    )
    .expect("the session replays");
    assert!(trace.frames.len() > 1, "{} frames", trace.frames.len());
    if let Some(out) = std::env::var_os("HYBRID_SESSION_RECORDINGS") {
        let to = Path::new(&out).join(name);
        let _ = std::fs::remove_dir_all(&to);
        copy_tree(session, &to);
    }
    json
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        } else {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

fn respawn_in_place(p: &mut Player) {
    // Commands run ahead of play packets. Wait for PlayerLoaded to take effect
    // before /kill, and for the checkpoint tick before travelling again.
    let loaded = |p: &mut Player| {
        p.client
            .send(&ClientCommand {
                action: ClientCommandAction::RequestStats,
            })
            .unwrap();
        let deadline = Instant::now() + TIMEOUT;
        while !matches!(p.recv(), ClientboundPlay::AwardStats(_)) {
            assert!(Instant::now() < deadline, "no stats");
        }
    };
    loaded(p);
    p.command("kill @s");
    let deadline = Instant::now() + TIMEOUT;
    while !matches!(p.recv(), ClientboundPlay::PlayerCombatKill(_)) {
        assert!(Instant::now() < deadline, "no death");
    }
    p.client
        .send(&ClientCommand {
            action: ClientCommandAction::PerformRespawn,
        })
        .unwrap();
    while !matches!(p.recv(), ClientboundPlay::Respawn(_)) {
        assert!(Instant::now() < deadline, "no respawn");
    }
    p.placed(false);
    loaded(p);
}

fn check_respawn(setup: &Path) {
    let respawn = entries(setup)
        .into_iter()
        .find(|e| e["cause"] == "respawn")
        .expect("respawn in the same dimension");
    assert_eq!(respawn["dimension"], "minecraft:overworld");
    let tick = respawn["tick"].as_u64().unwrap() + 1;
    let state: serde_json::Value = serde_json::from_slice(
        &std::fs::read(setup.join(format!("checkpoints/{tick}/state.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(state["players"][0]["pos"], respawn["pos"]);
    assert_eq!(state["players"][0]["health"], 20.0);
    assert_eq!(state["players"][0]["container_counter"], 0);
}

#[test]
fn sessions_across_dimensions_are_recorded_and_replay() {
    let dir = std::env::temp_dir().join(format!("hybrid-session-dims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("server.properties"),
        "view-distance=2\nlevel-type=minecraft:flat\nspawn-protection=0\nlevel-seed=1124\n",
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(
        dir.join("ops.json"),
        format!(
            "[{{\"uuid\":\"{}\",\"name\":\"{NAME}\",\"level\":2,\"bypassesPlayerLimit\":false}}]",
            Uuid::offline(NAME)
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("hybrid.toml"),
        "profile = \"vanilla\"\n[storage]\nworld-format = \"anvil\"\n[debug]\nsession-recording = true\n",
    )
    .unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    // Setup: the Nether and the End get their chunks there, with air where the player flies
    // (a move into a block is rejected, and the chunks a replay loads at once may still have
    // been loading when the session's moves came), so the next sessions' snapshots hold them.
    let mut p = Player::join(&opener);
    respawn_in_place(&mut p);
    let home = p.pos;
    p.command("gamemode creative");
    p.travel("execute in minecraft:the_nether run tp @s 8.5 100 8.5");
    p.command("fill 4 98 4 16 104 12 air");
    p.fly(20, 0.0);
    p.travel("execute in minecraft:the_end run tp @s 1000.5 70 0.5");
    p.command("fill 996 68 -4 1012 74 4 air");
    p.fly(20, 0.0);
    p.travel(&format!(
        "execute in minecraft:overworld run tp @s {} {} {}",
        home.x, home.y, home.z
    ));
    drop(p);
    let setup = wait_session_end(&dir, 0);
    check_respawn(&setup);
    let data = dir.join("world/dimensions/minecraft/overworld/data");
    std::fs::write(data.join("snapshot.dat"), b"published").unwrap();
    std::fs::write(data.join("snapshot.tmp"), b"pending").unwrap();

    // Overworld → Nether → overworld; then the console sends the player into the End, which
    // the recording marks untracked.
    let mut p = Player::join(&opener);
    p.fly(40, 0.1);
    p.travel("execute in minecraft:the_nether run tp @s 8.5 100 8.5");
    p.fly(30, 0.1);
    p.travel(&format!(
        "execute in minecraft:overworld run tp @s {} {} {}",
        home.x, home.y, home.z
    ));
    p.fly(40, -0.1);
    handle.console(format!(
        "execute as {NAME} in minecraft:the_end run tp @s 1000.5 70 0.5"
    ));
    p.respawned();
    p.fly(5, 0.0);
    drop(p);
    let nether = wait_session_end(&dir, 1);
    let copy = nether.join("world/data");
    assert_eq!(
        std::fs::read(copy.join("snapshot.dat")).unwrap(),
        b"published"
    );
    assert!(!copy.join("snapshot.tmp").exists());

    // The next session starts with the player in the End, where it left.
    let mut p = Player::join(&opener);
    p.fly(60, 0.1);
    drop(p);
    let end = wait_session_end(&dir, 2);
    handle.stop();
    thread.join().unwrap();
    assert_ne!(setup, nether);

    // One player across the changes, each with its dimension and cause.
    let e = entries(&nether);
    let joins: Vec<_> = e.iter().filter(|e| e["join"].is_string()).collect();
    assert_eq!(joins.len(), 1, "{joins:?}");
    assert_eq!(joins[0]["dimension"], "minecraft:overworld");
    assert_eq!(joins[0]["health"], 20.0);
    let changes: Vec<(&str, &str)> = e
        .iter()
        .filter(|e| e["player"] == "p0" && e["dimension"].is_string())
        .map(|e| {
            (
                e["dimension"].as_str().unwrap(),
                e["cause"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        changes,
        [
            ("minecraft:the_nether", "teleport"),
            ("minecraft:overworld", "teleport"),
            ("minecraft:the_end", "teleport"),
        ]
    );
    let leaves: Vec<_> = e.iter().filter(|e| e["leave"].is_string()).collect();
    assert_eq!(leaves.len(), 1, "{leaves:?}");
    assert!(leaves[0]["tick"].as_u64() >= changes_tick(&e), "{leaves:?}");
    for folder in [
        "world",
        "dimensions/minecraft/the_nether",
        "dimensions/minecraft/the_end",
    ] {
        assert!(
            std::fs::read_dir(nether.join(folder).join("region"))
                .unwrap()
                .count()
                > 0,
            "{folder} not in the snapshot"
        );
    }
    // The checkpoint after the console's change waits until the player arrived in the End.
    let arrival = changes_tick(&e).unwrap();
    let resumed: Vec<u64> = std::fs::read_dir(nether.join("checkpoints"))
        .unwrap()
        .filter_map(|c| c.ok()?.file_name().to_str()?.parse().ok())
        .collect();
    assert!(
        resumed.iter().any(|&t| t >= arrival
            && nether
                .join(format!(
                    "checkpoints/{t}/dimensions/minecraft/the_end/region"
                ))
                .is_dir()),
        "no checkpoint in the End after tick {arrival}: {resumed:?}"
    );
    assert!(
        !resumed.iter().any(|&t| t < arrival && t > arrival - 5),
        "{resumed:?}"
    );
    let meta: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(nether.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta["format"], hybrid_server::SESSION_FORMAT);
    let end_joins: Vec<_> = entries(&end)
        .into_iter()
        .filter(|e| e["join"].is_string())
        .collect();
    assert_eq!(end_joins[0]["dimension"], "minecraft:the_end");

    let json = replays(&nether, "session_nether");
    assert!(json["dimension"].is_null(), "{}", json["dimension"]);
    assert_eq!(json["views"][0]["dimension"], "minecraft:the_nether");
    assert!(hybrid_test::session::ends_untracked(&json));
    let json = replays(&end, "session_end");
    assert_eq!(json["dimension"], "minecraft:the_end");
    assert_eq!(json["entities"][0]["dimension"], "minecraft:the_end");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tick of the last dimension change in `entries`.
fn changes_tick(entries: &[serde_json::Value]) -> Option<u64> {
    entries
        .iter()
        .filter(|e| e["dimension"].is_string() && e["player"].is_string())
        .filter_map(|e| e["tick"].as_u64())
        .max()
}
