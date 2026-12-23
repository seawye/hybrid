//! What a headless Bedrock client gets while it sprints (the movement speed with the sprint
//! bonus), while it or another player mines (cracks) and for the blocks of a chunk whose look
//! Bedrock takes from block actor data (bed colours and the like).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::time::{Duration, Instant};

use hybrid_bedrock::Version;
use hybrid_bedrock::client::{
    self, AuthInput, Client, block_action, input_flag as flag, packet_id as id,
};
use hybrid_server::{ServerBuilder, ServerHandle, VanillaPack};

const TIMEOUT: Duration = Duration::from_secs(30);
const START_CRACK: i32 = 3600;
const STOP_CRACK: i32 = 3601;
const CRACK_SPEED: i32 = 3602;

/// A client in the world that sends its input every tick.
struct Player {
    c: Client,
    eye: [f32; 3],
    tick: u64,
    ticker: tokio::time::Interval,
    seen: Vec<(u32, Vec<u8>)>,
}

impl Player {
    async fn join(
        addr: std::net::SocketAddr,
        xuid: &str,
        name: &str,
        version: &'static Version,
    ) -> Self {
        let mut c = Client::connect_as(addr, xuid, name, version)
            .await
            .expect("Bedrock login");
        let start = c.recv(id::START_GAME).await.expect("start_game");
        let (own_id, eye) = client::read_start_game(&start).unwrap();
        c.send(id::REQUEST_CHUNK_RADIUS, &[8, 8]).await.unwrap();
        let mut seen = Vec::new();
        loop {
            let (p, body) = c.next(TIMEOUT).await.expect("spawn");
            if p == id::PLAY_STATUS {
                break;
            }
            seen.push((p, body));
        }
        c.send(
            id::SET_LOCAL_PLAYER_AS_INITIALIZED,
            &[u8::try_from(own_id).unwrap()],
        )
        .await
        .unwrap();
        Self {
            c,
            eye,
            tick: 0,
            ticker: tokio::time::interval(Duration::from_millis(50)),
            seen,
        }
    }

    fn feet(&self) -> [i32; 3] {
        [
            self.eye[0].floor() as i32,
            (self.eye[1] - 1.62).round() as i32,
            self.eye[2].floor() as i32,
        ]
    }

    /// One client tick: input with `flags` and block actions, then what came since is kept.
    async fn tick(&mut self, flags: &[u32], blocks: &[(i32, [i32; 3], i32)]) {
        self.ticker.tick().await;
        self.tick += 1;
        let input = AuthInput {
            pitch: 0.0,
            yaw: 0.0,
            position: self.eye,
            head_yaw: 0.0,
            move_vector: [0.0; 2],
            flags: flags
                .iter()
                .fold(1 << flag::VERTICAL_COLLISION, |f, b| f | 1 << b),
            tick: self.tick,
            delta: [0.0, -0.078, 0.0],
        };
        let v = self.c.version();
        let body = if blocks.is_empty() {
            client::auth_input(&input, v)
        } else {
            client::auth_input_with_blocks(&input, v, blocks)
        };
        self.c.send(id::PLAYER_AUTH_INPUT, &body).await.unwrap();
        while let Ok(p) = self.c.next(Duration::from_millis(1)).await {
            self.seen.push(p);
        }
    }

    /// Ticks until a kept packet `pid` satisfies `f`; drops the packets up to it.
    async fn until<T>(&mut self, what: &str, pid: u32, f: impl Fn(&[u8]) -> Option<T>) -> T {
        let (i, found) = self.find(what, pid, f).await;
        self.seen.drain(..=i);
        found
    }

    /// Ticks until a kept packet `pid` satisfies `f`; returns its index in `seen` too.
    async fn find<T>(
        &mut self,
        what: &str,
        pid: u32,
        f: impl Fn(&[u8]) -> Option<T>,
    ) -> (usize, T) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let found = self
                .seen
                .iter()
                .enumerate()
                .filter(|(_, (p, _))| *p == pid)
                .find_map(|(i, (_, b))| Some((i, f(b)?)));
            if let Some(found) = found {
                return found;
            }
            assert!(Instant::now() < deadline, "timed out: {what}");
            self.tick(&[], &[]).await;
        }
    }

    /// Waits for the own movement speed `want`.
    async fn speed(&mut self, what: &str, want: f32) {
        self.until(what, id::UPDATE_ATTRIBUTES, |b| {
            let name = b"minecraft:movement";
            let at = b.windows(name.len()).position(|w| w == name)?;
            // Min, max, value, default min, default max, default, name length, name.
            let value = b.get(at - 1 - 16..at - 1 - 12)?;
            let value = f32::from_le_bytes(value.try_into().unwrap());
            ((value - want).abs() < 1e-4).then_some(())
        })
        .await;
    }

    /// Waits for a crack event `event` at the block `pos` and returns its data.
    async fn crack(&mut self, what: &str, event: i32, pos: [i32; 3]) -> i32 {
        self.until(what, id::LEVEL_EVENT, |b| {
            let (e, p, data) = client::read_level_event(b)?;
            (e == event && p == pos).then_some(data)
        })
        .await
    }

    /// Waits for the block actor data at `pos` holding `needle` and drops only that packet:
    /// the data of several blocks comes in any order, also while this waits.
    async fn actor(&mut self, what: &str, pos: [i32; 3], needle: &[u8]) {
        let mut at = Vec::new();
        for v in pos {
            // Zigzag VarInt.
            let mut v = ((v << 1) ^ (v >> 31)).cast_unsigned();
            while v >= 0x80 {
                at.push((v & 0x7f) as u8 | 0x80);
                v >>= 7;
            }
            at.push(v as u8);
        }
        let (i, ()) = self
            .find(what, id::BLOCK_ACTOR_DATA, |b| {
                (b.starts_with(&at) && b.windows(needle.len()).any(|w| w == needle)).then_some(())
            })
            .await;
        self.seen.remove(i);
    }
}

#[test]
fn oldest_bedrock_version_sprints_mines_and_sees_beds() {
    sprints_mines_and_sees_beds(Version::oldest());
}

#[test]
fn newest_bedrock_version_sprints_mines_and_sees_beds() {
    sprints_mines_and_sees_beds(Version::latest());
}

fn sprints_mines_and_sees_beds(version: &'static Version) {
    let dir = std::env::temp_dir().join(format!(
        "hybrid-bedrock-feel-{}-{}",
        std::process::id(),
        version.protocol
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("server.properties"),
        "view-distance=2\nonline-mode=false\nspawn-protection=0\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("hybrid.toml"),
        "profile = \"vanilla\"\n[bedrock]\nenabled = true\nonline-mode = false\n",
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    let mut builder = ServerBuilder::new(dir.clone());
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut a = Player::join(addr, "2535400000000011", "Runner", version).await;
        sprint(&mut a, &handle).await;
        let blocks = existing_blocks(&a, &handle);
        // A player who joins gets them with the chunk.
        let mut b = Player::join(addr, "2535400000000012", "Watcher", version).await;
        for (what, pos, needle) in &blocks {
            b.actor(what, *pos, needle).await;
        }
        b.seen.clear();
        // The block entity changes later, in a chunk the client has.
        let campfire = blocks[2].1.map(|v| v.to_string()).join(" ");
        handle.console(format!(
            "data merge block {campfire} {{Items:[{{Slot:0b,id:\"minecraft:beef\",count:1}}],\
             CookingTotalTimes:[I;9999,0,0,0]}}"
        ));
        b.actor("food on the campfire", blocks[2].1, b"Item1").await;
        cracks(&mut a, &mut b, &handle).await;
    });

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every modifier counts once: sprinting, Speed II, both.
async fn sprint(a: &mut Player, handle: &ServerHandle) {
    a.seen.clear();
    a.tick(&[flag::START_SPRINTING], &[]).await;
    a.speed("sprint", 0.13).await;
    handle.console("effect give .Runner minecraft:speed 600 1 true".into());
    a.speed("sprint with Speed II", 0.182).await;
    a.tick(&[flag::STOP_SPRINTING], &[]).await;
    a.speed("Speed II", 0.14).await;
    a.tick(&[flag::START_SPRINTING], &[]).await;
    a.speed("sprint again", 0.182).await;
    handle.console("effect clear .Runner".into());
    a.speed("sprint without the effect", 0.13).await;
    a.tick(&[flag::START_SNEAKING], &[]).await;
    a.speed("sneaking ends the sprint", 0.1).await;
    a.tick(&[flag::STOP_SNEAKING], &[]).await;
}

/// Blocks placed before a player joins: name, position and what their block actor data holds.
fn existing_blocks(a: &Player, handle: &ServerHandle) -> Vec<(&'static str, [i32; 3], Vec<u8>)> {
    let [x, y, z] = a.feet();
    let blocks: [(&str, i32, &[u8]); 8] = [
        ("red_bed[part=foot,facing=south]", 0, b"\x01\x05color\x0e"),
        ("lime_bed[part=foot,facing=south]", 1, b"\x01\x05color\x05"),
        ("campfire", 2, b"Campfire"),
        ("blue_banner", 3, b"Banner"),
        ("skeleton_skull", 4, b"SkullType"),
        ("shulker_box[facing=west]", 5, b"\x01\x06facing\x04"),
        ("decorated_pot", 6, b"DecoratedPot"),
        ("chest[type=left,facing=north]", 7, b"pairlead"),
    ];
    blocks
        .into_iter()
        .map(|(name, i, needle)| {
            let pos = [x - 4 + i, y, z + 4];
            handle.console(format!(
                "setblock {} {} {} minecraft:{name}",
                pos[0], pos[1], pos[2]
            ));
            (name, pos, needle.to_vec())
        })
        .collect()
}

/// The own dig and, for the other player, the same dig: start, a speed every tick, stop.
async fn cracks(a: &mut Player, b: &mut Player, handle: &ServerHandle) {
    let [x, y, z] = a.feet();
    let stone = [x + 2, y, z];
    handle.console(format!(
        "setblock {} {} {} minecraft:stone",
        stone[0], stone[1], stone[2]
    ));
    a.until("stone", id::UPDATE_BLOCK, |b| {
        client::read_update_block(b).filter(|(p, _, layer)| *p == stone && *layer == 0)
    })
    .await;
    a.seen.clear();
    b.seen.clear();
    a.tick(&[], &[(block_action::START_BREAK, stone, 1)]).await;
    // Stone by hand: 1 / 1.5 / 100 per tick.
    assert_eq!(a.crack("own crack", START_CRACK, stone).await, 437);
    for _ in 0..3 {
        assert_eq!(a.crack("own crack speed", CRACK_SPEED, stone).await, 437);
    }
    b.crack("crack of the other player", START_CRACK, stone)
        .await;
    b.crack("its speed", CRACK_SPEED, stone).await;
    handle.console("effect give .Runner minecraft:haste 600 1 true".into());
    a.until("faster with Haste II", id::LEVEL_EVENT, |b| {
        client::read_level_event(b).filter(|e| *e == (CRACK_SPEED, stone, 612))
    })
    .await;
    a.tick(&[], &[(block_action::ABORT_BREAK, stone, 1)]).await;
    a.crack("own crack gone", STOP_CRACK, stone).await;
    b.crack("the other crack gone", STOP_CRACK, stone).await;
}
