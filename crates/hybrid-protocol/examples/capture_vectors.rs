//! Records the packet test vectors from a real Vanilla server; run by `cargo xtask vectors`,
//! which starts the pinned Vanilla server (offline mode, flat world, no compression, `Alice`
//! an operator) and passes its address and the repository root.
//!
//! Two clients, `Alice` (operator) and `Bob`, join, walk, turn, sneak, dig, run commands, ask
//! for suggestions, take damage, die, respawn and leave. The first body of every clientbound
//! play packet is kept; the files that already exist in the vector folders are rewritten:
//! `hybrid-protocol/tests/vectors/play/<packet>.bin` and `.../text/<name>.bin` (system chat
//! answers of commands), `hybrid-command-exec/tests/vectors/commands_*.bin` (command trees) and
//! `suggest_*.bin` (command suggestions). A vector the session does not produce is an error.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::needless_pass_by_value,
    clippy::indexing_slicing,
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a developer tool over small fixed values"
)]

use std::collections::BTreeMap;
use std::io::Write as _;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hybrid_protocol::Packet;
use hybrid_protocol::client::TestClient;
use hybrid_protocol::frame::FrameEncoder;
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::play::serverbound as sb;
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_protocol::types::{BlockPos, VarIntList};

type R<T> = Result<T, String>;

const NAMES: [&str; 2] = ["Alice", "Bob"];
const ALICE: usize = 0;
const BOB: usize = 1;

/// Suggestion requests of Alice (operator): file and command line.
const SUGGEST: [(&str, &str); 11] = [
    ("suggest_s00", "/gamemode "),
    ("suggest_s01", "/tp "),
    ("suggest_s02", "/msg "),
    ("suggest_s03", "/time q"),
    ("suggest_s04", "/whitelist "),
    ("suggest_s05", "/op "),
    ("suggest_s06", "/tp @e["),
    ("suggest_s07", "/tp @e[type="),
    ("suggest_s08", "/help "),
    ("suggest_s09", "/"),
    ("suggest_s10", "/gamemode creative "),
];

/// Commands of Alice whose answer (the system chat message holding the word) is a text
/// vector; a parse error comes as two messages, the vector is the one with the context.
const TEXT: [(&str, &str, &str); 10] = [
    ("list", "list", "commands.list.players"),
    ("list_uuids", "list uuids", "commands.list.nameAndId"),
    ("parse_error_context", "foo", "command.context.here"),
    ("parse_error_incomplete", "gamemode", "command.context.here"),
    (
        "resource_not_found",
        "time query daytime",
        "command.context.here",
    ),
    ("seed", "seed", "commands.seed.success"),
    (
        "time_gametime",
        "time query gametime",
        "commands.time.query.gametime",
    ),
    (
        "time_long_arg",
        "time query minecraft:day",
        "commands.time.query.timeline",
    ),
    (
        "teleport_entity",
        "tp Bob Alice",
        "commands.teleport.success.entity",
    ),
    (
        "teleport_location",
        "tp 1.5 -60 3.5",
        "commands.teleport.success.location",
    ),
];

/// The write half of a client: the stream and an encoder without compression.
struct Out {
    stream: TcpStream,
    encoder: FrameEncoder,
    buf: Vec<u8>,
}

fn send<P: Packet>(out: &Mutex<Out>, packet: &P) -> R<()> {
    let mut o = out.lock().map_err(|_| "writer lock poisoned".to_owned())?;
    let Out {
        stream,
        encoder,
        buf,
    } = &mut *o;
    buf.clear();
    encoder
        .packet(packet, buf)
        .map_err(|e| format!("encode: {e:?}"))?;
    stream.write_all(buf).map_err(|e| format!("send: {e}"))
}

/// Reads one client's packets, answers keep-alives, pings, teleports and chunk batches, and
/// passes every packet on (an empty one when the connection ended).
fn reader(
    bot: usize,
    mut client: TestClient<TcpStream>,
    out: Arc<Mutex<Out>>,
    tx: Sender<(usize, Vec<u8>)>,
) {
    loop {
        let raw = match client.recv_raw() {
            Ok(raw) => raw,
            Err(e) => {
                eprintln!("{}: connection ended: {e}", NAMES[bot]);
                let _ = tx.send((bot, Vec::new()));
                return;
            }
        };
        if std::env::var_os("CAPTURE_DEBUG").is_some()
            && let Ok(ClientboundPlay::SystemChat(c)) = ClientboundPlay::decode(&raw)
        {
            eprintln!("{} <- {:?}", NAMES[bot], c.content);
        }
        let answer = match ClientboundPlay::decode(&raw) {
            Ok(ClientboundPlay::KeepAlive(k)) => send(&out, &sb::KeepAlive { id: k.id }),
            Ok(ClientboundPlay::Ping(p)) => send(&out, &sb::Pong { id: p.id }),
            Ok(ClientboundPlay::ChunkBatchFinished(_)) => send(
                &out,
                &sb::ChunkBatchReceived {
                    desired_chunks_per_tick: 20.0,
                },
            ),
            Ok(ClientboundPlay::PlayerPosition(p)) => {
                let c = &p.change;
                send(
                    &out,
                    &sb::AcceptTeleportation {
                        id: p.teleport_id,
                        x: c.position.x,
                        y: c.position.y,
                        z: c.position.z,
                        y_rot: c.y_rot,
                        x_rot: c.x_rot,
                    },
                )
                .and_then(|()| send(&out, &sb::PlayerLoaded))
            }
            _ => Ok(()),
        };
        if let Err(e) = answer {
            eprintln!("{}: {e}", NAMES[bot]);
            let _ = tx.send((bot, Vec::new()));
            return;
        }
        if tx.send((bot, raw)).is_err() {
            return;
        }
    }
}

struct Session {
    rx: Receiver<(usize, Vec<u8>)>,
    tx: Sender<(usize, Vec<u8>)>,
    outs: Vec<Arc<Mutex<Out>>>,
    /// The first body of every play packet, by name.
    play: BTreeMap<String, Vec<u8>>,
    /// Text and game vectors by file name (without extension).
    text: BTreeMap<String, Vec<u8>>,
    game: BTreeMap<String, Vec<u8>>,
    pos: [[f64; 3]; 2],
    entity: [i32; 2],
    /// Every packet of each client, and how far `wait` has looked at them.
    log: [Vec<Vec<u8>>; 2],
    cursor: [usize; 2],
    root: PathBuf,
    undecodable: usize,
}

fn contains(raw: &[u8], word: &str) -> bool {
    raw.windows(word.len()).any(|w| w == word.as_bytes())
}

impl Session {
    fn join(&mut self, addr: &str, bot: usize) -> R<()> {
        let stream = TcpStream::connect(addr).map_err(|e| format!("{addr}: {e}"))?;
        let write = stream.try_clone().map_err(|e| e.to_string())?;
        let mut client = TestClient::new(stream);
        let (host, port) = addr.rsplit_once(':').ok_or("address without port")?;
        let port = port.parse().map_err(|_| "bad port".to_owned())?;
        let err = |e: hybrid_protocol::client::ClientError| format!("{}: {e}", NAMES[bot]);
        client.handshake(host, port, Intent::Login).map_err(err)?;
        client.login(NAMES[bot], None).map_err(err)?;
        client.configure().map_err(err)?;
        let out = Arc::new(Mutex::new(Out {
            stream: write,
            encoder: FrameEncoder::new(),
            buf: Vec::new(),
        }));
        self.outs.push(Arc::clone(&out));
        let tx = self.tx.clone();
        std::thread::spawn(move || reader(bot, client, out, tx));
        Ok(())
    }

    fn send<P: Packet>(&self, bot: usize, packet: &P) -> R<()> {
        send(&self.outs[bot], packet)
    }

    fn command(&self, bot: usize, command: &str) -> R<()> {
        self.send(
            bot,
            &sb::ChatCommand {
                command: command.to_owned(),
            },
        )
    }

    /// Takes packets until `bot` gets one that `want` accepts; returns it.
    fn wait(
        &mut self,
        bot: usize,
        what: &str,
        secs: u64,
        want: &dyn Fn(&ClientboundPlay, &[u8]) -> bool,
    ) -> R<Vec<u8>> {
        let from_log = self.log[bot]
            .iter()
            .enumerate()
            .skip(self.cursor[bot])
            .find(|(_, raw)| ClientboundPlay::decode(raw).is_ok_and(|p| want(&p, raw)));
        if let Some((i, raw)) = from_log {
            let raw = raw.clone();
            self.cursor[bot] = i + 1;
            return Ok(raw);
        }
        let until = Instant::now() + Duration::from_secs(secs);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let (from, raw) = self
                .rx
                .recv_timeout(left)
                .map_err(|_| format!("{}: no {what} in {secs} s", NAMES[bot]))?;
            if raw.is_empty() {
                if from == bot {
                    return Err(format!("{} left while waiting for {what}", NAMES[bot]));
                }
                continue;
            }
            let packet = match ClientboundPlay::decode(&raw) {
                Ok(p) => p,
                Err(e) => {
                    let n = self.undecodable;
                    self.undecodable += 1;
                    let file = self
                        .root
                        .join(format!("target/vectors/undecodable-{n}.bin"));
                    eprintln!(
                        "{}: undecodable packet ({}): {e:?}",
                        NAMES[from],
                        file.display()
                    );
                    let _ = std::fs::write(file, &raw);
                    continue;
                }
            };
            self.note(from, &packet, &raw);
            self.log[from].push(raw.clone());
            if from == bot && want(&packet, &raw) {
                self.cursor[bot] = self.log[bot].len();
                return Ok(raw);
            }
        }
    }

    /// Takes packets for a while.
    fn idle(&mut self, secs: u64) {
        let _ = self.wait(ALICE, "nothing", secs, &|_, _| false);
    }

    fn note(&mut self, bot: usize, packet: &ClientboundPlay, raw: &[u8]) {
        let name = packet.name().trim_start_matches("minecraft:").to_owned();
        self.play.entry(name).or_insert_with(|| raw.to_vec());
        match packet {
            ClientboundPlay::Login(l) => self.entity[bot] = l.entity_id,
            ClientboundPlay::PlayerPosition(p) => {
                let v = &p.change.position;
                self.pos[bot] = [v.x, v.y, v.z];
            }
            _ => {}
        }
    }

    fn named(&mut self, bot: usize, name: &str, secs: u64) -> R<Vec<u8>> {
        self.wait(bot, name, secs, &|p, _| {
            p.name().trim_start_matches("minecraft:") == name
        })
    }

    /// Waits until some client got a packet of this name.
    fn ensure(&mut self, name: &str, secs: u64) -> R<()> {
        if !self.play.contains_key(name) {
            self.wait(ALICE, name, secs, &|_, _| false).ok();
        }
        if self.play.contains_key(name) {
            Ok(())
        } else {
            Err(format!("no {name} in {secs} s"))
        }
    }

    /// The next system chat message of `bot` that holds `word`.
    fn chat(&mut self, bot: usize, word: &str) -> R<Vec<u8>> {
        self.wait(bot, word, 10, &|p, raw| {
            matches!(p, ClientboundPlay::SystemChat(_)) && contains(raw, word)
        })
    }

    /// Runs a command of Alice and waits for its answer holding `word`.
    fn alice(&mut self, command: &str, word: &str) -> R<Vec<u8>> {
        self.idle(0);
        self.cursor[ALICE] = self.log[ALICE].len();
        self.command(ALICE, command)?;
        self.wait(ALICE, command, 10, &|p, raw| {
            matches!(p, ClientboundPlay::SystemChat(_)) && contains(raw, word)
        })
    }

    /// Bob walks a few steps east and back, turning; then sneaks.
    fn walk(&mut self) -> R<()> {
        let [x, y, z] = self.pos[BOB];
        let flags = sb::MoveFlags {
            on_ground: true,
            horizontal_collision: false,
        };
        for step in 0..80 {
            let dx = f64::from(if step < 40 { step } else { 80 - step }) * 0.1;
            let yaw = (step * 9) as f32;
            match step % 3 {
                0 => self.send(
                    BOB,
                    &sb::MovePlayerPos {
                        x: x + dx,
                        y,
                        z,
                        flags,
                    },
                )?,
                1 => self.send(
                    BOB,
                    &sb::MovePlayerRot {
                        y_rot: yaw,
                        x_rot: 10.0,
                        flags,
                    },
                )?,
                _ => self.send(
                    BOB,
                    &sb::MovePlayerPosRot {
                        x: x + dx,
                        y,
                        z,
                        y_rot: yaw,
                        x_rot: 0.0,
                        flags,
                    },
                )?,
            }
            self.send(BOB, &sb::ClientTickEnd)?;
            self.idle(0);
            std::thread::sleep(Duration::from_millis(50));
        }
        let shift = sb::Input {
            shift: true,
            ..Default::default()
        };
        self.send(BOB, &sb::PlayerInput(shift))?;
        self.wait(ALICE, "Bob's set_entity_data", 10, &|p, _| {
            matches!(p, ClientboundPlay::SetEntityData(_))
        })?;
        self.send(BOB, &sb::PlayerInput(sb::Input::default()))?;
        self.named(ALICE, "entity_position_sync", 10)?;
        Ok(())
    }

    fn dig(&mut self, bot: usize, action: sb::DigAction, below: i32, sequence: i32) -> R<()> {
        let [x, y, z] = self.pos[bot];
        let pos = BlockPos {
            x: x.floor() as i32,
            y: y.floor() as i32 - 1,
            z: z.floor() as i32 + below,
        };
        self.send(
            bot,
            &sb::PlayerActionPacket {
                action,
                pos,
                direction: 1,
                sequence,
            },
        )
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("capture_vectors: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> R<()> {
    let mut args = std::env::args().skip(1);
    let addr = args
        .next()
        .ok_or("usage: capture_vectors <host:port> <repo root>")?;
    let root = PathBuf::from(args.next().ok_or("missing repo root")?);
    let (tx, rx) = channel();
    let mut s = Session {
        rx,
        tx,
        outs: Vec::new(),
        play: BTreeMap::new(),
        text: BTreeMap::new(),
        game: BTreeMap::new(),
        pos: [[0.0; 3]; 2],
        entity: [0; 2],
        log: [Vec::new(), Vec::new()],
        cursor: [0; 2],
        root: root.clone(),
        undecodable: 0,
    };
    s.join(&addr, ALICE)?;
    let tree = s.named(ALICE, "commands", 30)?;
    s.game.insert("commands_op4".into(), tree);
    s.named(ALICE, "player_position", 30)?;
    s.alice("gamemode creative", "commands.gamemode.success")?;
    s.send(
        ALICE,
        &sb::DebugSubscriptionRequest {
            subscriptions: VarIntList(vec![0]),
        },
    )?;
    s.send(ALICE, &sb::PingRequest { time: 1234 })?;

    s.join(&addr, BOB)?;
    let tree = s.named(BOB, "commands", 30)?;
    s.game.insert("commands_level0".into(), tree);
    s.named(BOB, "player_position", 30)?;
    let joined = s.chat(ALICE, "multiplayer.player.joined")?;
    s.text.insert("joined".into(), joined);
    s.named(ALICE, "add_entity", 10)?;

    for (i, (file, line)) in SUGGEST.iter().enumerate() {
        let id = i as i32;
        s.send(
            ALICE,
            &sb::CommandSuggestion {
                id,
                command: (*line).to_owned(),
            },
        )?;
        let answer = s.wait(
            ALICE,
            file,
            10,
            &|p, _| matches!(p, ClientboundPlay::CommandSuggestions(c) if c.id == id),
        )?;
        s.game.insert((*file).to_owned(), answer);
    }
    s.send(
        BOB,
        &sb::CommandSuggestion {
            id: 100,
            command: "/msg ".into(),
        },
    )?;
    let answer = s.wait(
        BOB,
        "suggest_sb00",
        10,
        &|p, _| matches!(p, ClientboundPlay::CommandSuggestions(c) if c.id == 100),
    )?;
    s.game.insert("suggest_sb00".into(), answer);

    for (file, command, word) in TEXT {
        let answer = s.alice(command, word)?;
        s.text.insert(file.to_owned(), answer);
    }
    s.alice("tp Bob Alice", "commands.teleport")?;
    s.named(BOB, "player_position", 10)?;
    s.alice("whitelist add Bob", "commands.whitelist.add")?;
    let list = s.alice("whitelist list", "commands.whitelist.list")?;
    s.text.insert("whitelist_list".into(), list);
    s.alice("whitelist off", "commands.whitelist")?;

    world_packets(&mut s)?;
    s.walk()?;
    combat(&mut s)?;

    s.command(ALICE, "op Bob")?;
    let broadcast = s.chat(BOB, "chat.type.admin")?;
    s.text.insert("admin_broadcast".into(), broadcast);
    s.command(ALICE, "kick Bob Bye bye")?;
    let kick = s.chat(ALICE, "commands.kick.success")?;
    s.text.insert("kick".into(), kick);
    let left = s.chat(ALICE, "multiplayer.player.left")?;
    s.text.insert("left".into(), left);
    s.named(ALICE, "remove_entities", 10)?;
    s.idle(2);
    write_all(&root, &s)
}

/// Blocks, sounds, items and entities around the players.
fn world_packets(s: &mut Session) -> R<()> {
    // Alice (creative) breaks the block under her, Bob starts digging the one beside his.
    s.dig(ALICE, sb::DigAction::StartDestroyBlock, 0, 1)?;
    s.named(ALICE, "block_changed_ack", 10)?;
    s.named(BOB, "level_event", 10)?;
    s.dig(BOB, sb::DigAction::StartDestroyBlock, 2, 1)?;
    s.named(ALICE, "block_destruction", 10)?;
    s.dig(BOB, sb::DigAction::AbortDestroyBlock, 2, 2)?;
    for command in [
        "fill ~4 ~ ~4 ~6 ~1 ~6 stone",
        "summon falling_block ~-3 ~3 ~ {BlockState:{Name:\"minecraft:sand\"}}",
        "summon sheep ~ ~ ~-3 {NoAI:1b}",
        "setblock ~ ~ ~-4 dispenser[facing=south]{Items:[{Slot:0b,id:\"minecraft:shears\",count:1}]}",
        "setblock ~ ~1 ~-4 redstone_block",
        "summon small_fireball ~ ~20 ~ {Motion:[0.0,0.1,0.0],acceleration_power:0.1d}",
        "summon firework_rocket ~ ~1 ~-6 {LifeTime:15}",
        "xp add Bob 10",
        "item replace entity Bob weapon.mainhand with stone",
        "give Alice stone",
        "item replace entity Alice hotbar.3 with dirt",
        "swing Bob",
        "tp @e[type=small_fireball,limit=1] ~ ~15 ~",
    ] {
        s.command(ALICE, command)?;
        s.idle(1);
    }
    // A stack left in the crafting grid goes back into the inventory when it closes.
    let stone = hybrid_data::registry::ITEM
        .id("minecraft:stone")
        .ok_or("no stone")?;
    s.send(
        ALICE,
        &sb::SetCreativeModeSlot {
            slot: 1,
            item: hybrid_protocol::item::ItemStack {
                item: stone,
                count: 1,
                patch: None,
            },
        },
    )?;
    s.send(ALICE, &sb::ContainerClose { container_id: 0 })?;
    s.ensure("set_player_inventory", 10)?;
    s.ensure("teleport_entity", 10)?;
    s.ensure("projectile_power", 10)?;
    s.ensure("add_transient_block", 10)?;
    s.ensure("sound_entity", 10)?;
    Ok(())
}

/// Bob is hurt by a slime, leaves combat, is killed and respawns, then dies to the slime.
fn combat(s: &mut Session) -> R<()> {
    s.alice("summon slime ~ ~ ~2 {NoAI:1b,Size:0}", "commands.summon")?;
    s.alice(
        "damage Bob 1 minecraft:mob_attack by @e[type=slime,limit=1]",
        "commands.damage",
    )?;
    s.named(BOB, "player_combat_enter", 10)?;
    s.named(BOB, "player_combat_end", 30)?;
    s.command(ALICE, "kill Bob")?;
    s.named(BOB, "player_combat_kill", 10)?;
    s.send(
        BOB,
        &sb::ClientCommand {
            action: sb::ClientCommandAction::PerformRespawn,
        },
    )?;
    s.named(BOB, "respawn", 10)?;
    s.named(BOB, "player_position", 10)?;
    s.alice("tp Bob Alice", "commands.teleport")?;
    s.named(BOB, "player_position", 10)?;
    s.command(
        ALICE,
        "damage Bob 100 minecraft:mob_attack by @e[type=slime,limit=1]",
    )?;
    let death = s.chat(ALICE, "death.attack.mob")?;
    s.text.insert("death_mob".into(), death);
    s.send(
        BOB,
        &sb::ClientCommand {
            action: sb::ClientCommandAction::PerformRespawn,
        },
    )?;
    s.named(BOB, "respawn", 10)?;
    s.named(BOB, "player_position", 10)?;
    s.alice("tp Bob Alice", "commands.teleport")?;
    Ok(())
}

/// Rewrites the vector files that exist; fails on the ones the session did not produce.
fn write_all(root: &Path, s: &Session) -> R<()> {
    let mut missing = Vec::new();
    let mut written = 0;
    for (dir, found) in [
        ("crates/hybrid-protocol/tests/vectors/play", &s.play),
        ("crates/hybrid-protocol/tests/vectors/text", &s.text),
        ("crates/hybrid-command-exec/tests/vectors", &s.game),
    ] {
        let dir = root.join(dir);
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_none_or(|e| e != "bin") {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_owned();
            match found.get(&stem) {
                Some(body) => {
                    std::fs::write(&path, body).map_err(|e| format!("{}: {e}", path.display()))?;
                    written += 1;
                }
                None => missing.push(path.display().to_string()),
            }
        }
    }
    println!("capture_vectors: wrote {written} vectors");
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("not captured: {}", missing.join(", ")))
    }
}
