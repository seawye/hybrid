//! Light updates a client gets, counted per step against Vanilla 26.4: a joining player on a
//! void superflat world builds a platform with `/fill` (sky light under it goes dark), flies
//! across chunk borders and teleports into fresh terrain (steps of the real-client comparison,
//! `cargo xtask multiversion client-parity`), in the default profile, whose `fast-view-fill`
//! sends chunks before the chunks around them are lit. Vanilla sends a `light_update` only for
//! the changed light sections of chunks on the border of a player's tracked area
//! (`ChunkHolder.broadcastChanges`); a chunk inside it is lit by the client itself and a chunk
//! packet carries its light. More than Vanilla is wasted bandwidth, fewer leaves dark spots.
//!
//! With `HYBRID_LIGHT_SERVER=<host:port>` the same session runs over TCP against another
//! server (offline mode, compression off, the properties of [`PROPERTIES`], the player an
//! operator) and prints its counts: the Vanilla counts below were recorded that way.

#![allow(
    clippy::unwrap_used,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use hybrid_protocol::client::TestClient;
use hybrid_protocol::codec::{Reader, write_varint};
use hybrid_protocol::ids::play::clientbound as ids;
use hybrid_protocol::packets::common::ClientInfo;
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::play::serverbound::{
    AcceptTeleportation, ChatCommand, ChunkBatchReceived, ClientInformation, ClientTickEnd,
    KeepAlive, MoveFlags, MovePlayerPos, PlayerLoaded,
};
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_protocol::types::{GameProfile, Uuid, Vec3};
use hybrid_server::{ServerBuilder, VirtualConnection};

const NAME: &str = "Lighter";

/// How long a read waits for a packet while the client plays.
const POLL: Duration = Duration::from_millis(5);

/// The server properties of both servers (as in the real-client comparison).
const PROPERTIES: &str = "view-distance=4\nsimulation-distance=4\nspawn-protection=0\n\
    level-seed=1194\nlevel-type=minecraft:flat\ngenerate-structures=false\n\
    generator-settings={\"layers\":[{\"block\":\"minecraft:bedrock\",\"height\":1}],\
    \"biome\":\"minecraft:the_void\"}\n";

/// The most light updates Vanilla 26.4 sent in a step of [`Client::session`] over several
/// runs. Fresh void chunks change no light the client already has. The platform's shadow
/// reaches the client only while chunks next to it are not sent yet (Vanilla sends a chunk's
/// light update to a player whose neighbouring chunks are pending): 0 to 18 by timing.
const VANILLA: [(&str, usize); 4] = [("join", 0), ("platform", 18), ("walk", 0), ("far", 0)];

/// The platform's x and top (players stand on it).
const X: i32 = 40;
const Y: i32 = 150;

/// A virtual connection as a byte stream with uncompressed length-prefixed frames; a read
/// without data for `wait` ends with `TimedOut`, like a socket with a read timeout.
struct Mem {
    conn: VirtualConnection,
    wait: Duration,
    input: Vec<u8>,
    pos: usize,
    output: Vec<u8>,
}

impl Read for Mem {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.input.len() {
            let deadline = Instant::now() + self.wait;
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

/// The client: answers what a client must answer, keeps the chunks it has and counts the
/// light updates.
struct Client<S> {
    conn: TestClient<S>,
    pos: Vec3,
    /// The chunks the client holds.
    chunks: HashSet<(i32, i32)>,
    /// Light updates since the last [`Self::take`].
    light: Vec<(i32, i32)>,
    /// Light updates of chunks the client did not hold.
    unknown: usize,
    last_move: Instant,
}

impl<S: Read + Write> Client<S> {
    fn new(mut client: TestClient<S>) -> Self {
        client.handshake("localhost", 25565, Intent::Login).unwrap();
        client.login(NAME, None).unwrap();
        client.configure().unwrap();
        // The real client's render distance in the comparison.
        client
            .send(&ClientInformation(ClientInfo {
                view_distance: 4,
                ..ClientInfo::default()
            }))
            .unwrap();
        Client {
            conn: client,
            pos: Vec3::new(0.0, 0.0, 0.0),
            chunks: HashSet::new(),
            light: Vec::new(),
            unknown: 0,
            last_move: Instant::now(),
        }
    }

    /// Reads packets for `ms` milliseconds, sending the player's position every tick.
    fn pump(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if self.last_move.elapsed() >= Duration::from_millis(50) {
                self.last_move = Instant::now();
                self.moved();
            }
            match self.conn.recv_raw() {
                Ok(raw) => self.handle(&raw),
                Err(hybrid_protocol::client::ClientError::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) => {}
                Err(e) => panic!("receive: {e:?}"),
            }
        }
    }

    fn moved(&mut self) {
        let Vec3 { x, y, z } = self.pos;
        let flags = MoveFlags {
            on_ground: false,
            horizontal_collision: false,
        };
        self.conn.send(&MovePlayerPos { x, y, z, flags }).unwrap();
        self.conn.send(&ClientTickEnd).unwrap();
    }

    fn handle(&mut self, raw: &[u8]) {
        let mut r = Reader::new(raw);
        let id = r.varint().unwrap();
        if id == ids::LIGHT_UPDATE {
            let at = (r.varint().unwrap(), r.varint().unwrap());
            if !self.chunks.contains(&at) {
                self.unknown += 1;
            }
            self.light.push(at);
            return;
        }
        let Ok(packet) = ClientboundPlay::decode(raw) else {
            return;
        };
        match packet {
            ClientboundPlay::Disconnect(d) => panic!("disconnected: {d:?}"),
            ClientboundPlay::KeepAlive(k) => self.conn.send(&KeepAlive { id: k.id }).unwrap(),
            ClientboundPlay::ChunkBatchFinished(_) => self
                .conn
                .send(&ChunkBatchReceived {
                    // About what a real client asks for: chunks arrive over many ticks, so the
                    // chunks next to pending ones are on the border of the tracked area.
                    desired_chunks_per_tick: 3.0,
                })
                .unwrap(),
            ClientboundPlay::LevelChunkWithLight(c) => {
                if self.chunks.is_empty() {
                    self.conn.send(&PlayerLoaded).unwrap();
                }
                self.chunks.insert((c.x, c.z));
            }
            ClientboundPlay::ForgetLevelChunk(c) => {
                let at = hybrid_base::ChunkPos::from_long(c.pos);
                self.chunks.remove(&(at.x, at.z));
            }
            ClientboundPlay::PlayerPosition(t) => {
                let pos = t.change.position;
                self.conn
                    .send(&AcceptTeleportation {
                        id: t.teleport_id,
                        x: pos.x,
                        y: pos.y,
                        z: pos.z,
                        y_rot: t.change.y_rot,
                        x_rot: t.change.x_rot,
                    })
                    .unwrap();
                self.pos = pos;
            }
            _ => {}
        }
    }

    fn command(&mut self, command: &str) {
        self.conn
            .send(&ChatCommand {
                command: command.to_owned(),
            })
            .unwrap();
        self.pump(200);
    }

    /// The light updates since the last call.
    fn take(&mut self, step: &'static str) -> Step {
        let light = std::mem::take(&mut self.light);
        let unknown = std::mem::take(&mut self.unknown);
        if std::env::var_os("HYBRID_LIGHT_VERBOSE").is_some() {
            eprintln!("{step}: {light:?}");
        }
        Step {
            name: step,
            packets: light.len(),
            unknown,
        }
    }

    /// The steps of the real-client comparison that change light or load chunks.
    fn session(&mut self) -> Vec<Step> {
        let mut steps = Vec::new();
        self.pump(3000);
        steps.push(self.take("join"));
        self.command(&format!("forceload add {} -10 {} 4", X - 3, X + 3));
        self.pump(500);
        for c in [
            format!("fill {} {} -10 {} {} 4 stone", X - 3, Y - 2, X + 3, Y - 2),
            format!("fill {} {} -10 {} {} 4 dirt", X - 3, Y - 1, X + 3, Y - 1),
            format!("gamemode creative {NAME}"),
            format!("tp {NAME} {X}.5 {Y} 0.5"),
        ] {
            self.command(&c);
        }
        self.pump(3000);
        steps.push(self.take("platform"));
        // Flies 64 blocks north over 80 ticks: new chunks come into view, old ones leave.
        for _ in 0..80 {
            self.pos.z -= 0.8;
            self.pump(50);
        }
        self.pump(2000);
        steps.push(self.take("walk"));
        // Fresh terrain around the player: its chunks go out while the ones around them are
        // still being generated and lit.
        self.command(&format!("tp {NAME} 3000.5 {Y} 0.5"));
        self.pump(4000);
        steps.push(self.take("far"));
        steps
    }
}

#[derive(Debug)]
struct Step {
    name: &'static str,
    /// Light updates.
    packets: usize,
    /// Light updates of chunks the client did not hold.
    unknown: usize,
}

fn server_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-light-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("server.properties"), PROPERTIES).unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(
        dir.join("ops.json"),
        format!(
            "[{{\"uuid\":\"{}\",\"name\":\"{NAME}\",\"level\":2,\"bypassesPlayerLimit\":false}}]",
            Uuid::offline(NAME)
        ),
    )
    .unwrap();
    // The default profile, as in the comparison: `fast-view-fill` sends a chunk before its
    // neighbours are lit, so their light steps change chunks the client holds.
    std::fs::write(dir.join("hybrid.toml"), "").unwrap();
    dir
}

#[test]
fn light_updates_match_vanilla() {
    if let Some(addr) = std::env::var_os("HYBRID_LIGHT_SERVER") {
        let stream = TcpStream::connect(addr.to_str().unwrap()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let mut client = Client::new(TestClient::new(stream));
        client
            .conn
            .stream_mut()
            .set_read_timeout(Some(POLL))
            .unwrap();
        let steps = client.session();
        eprintln!("{steps:#?}");
        return;
    }
    let dir = server_dir();
    let mut builder = ServerBuilder::new(&dir);
    builder.network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());
    let conn = opener.open_remote(
        GameProfile {
            id: Uuid::offline(NAME),
            name: NAME.to_owned(),
            properties: Vec::new(),
        },
        ([127, 0, 0, 1], 0).into(),
    );
    let mut client = Client::new(TestClient::new(Mem {
        conn,
        wait: Duration::from_secs(20),
        input: Vec::new(),
        pos: 0,
        output: Vec::new(),
    }));
    client.conn.stream_mut().wait = POLL;
    let steps = client.session();
    drop(client);
    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    eprintln!("{steps:#?}");
    // Light steps run on the worker threads: on a loaded machine a step's updates can reach
    // the client during the next step, so the updates so far are held against Vanilla's.
    let (mut sent, mut allowed) = (0, 0);
    for (step, vanilla) in steps.iter().zip(VANILLA) {
        assert_eq!(step.name, vanilla.0);
        sent += step.packets;
        allowed += vanilla.1;
        assert!(
            sent <= allowed,
            "up to {}: {sent} light updates, Vanilla at most {allowed} ({steps:#?})",
            step.name,
        );
        assert_eq!(
            step.unknown, 0,
            "light updates of chunks the client does not hold"
        );
    }
}
