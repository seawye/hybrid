//! Milestone 1 smoke test: two in-memory clients join, see each other (spawn, movement,
//! sneaking), get statistics and advancements, one leaves and rejoins at the position it left
//! with its advancements.

use hybrid_base::jcast;
use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use hybrid_data::entity::ids;
use hybrid_protocol::chat::LastSeenUpdate;
use hybrid_protocol::client::TestClient;
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::commands::NodeKind;
use hybrid_protocol::item::ItemStack;
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::play::clientbound::GameMode;
use hybrid_protocol::packets::play::serverbound::{
    AcceptTeleportation, Chat, ChatCommand, ChunkBatchReceived, ClientCommand, ClientCommandAction,
    ClientTickEnd, CommandSuggestion, DigAction, Hand, Input, MoveFlags, MovePlayerPos,
    PlayerActionPacket, PlayerInput, PlayerLoaded, SetCreativeModeSlot, UseItemOn,
};
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_protocol::types::BlockPos as WirePos;
use hybrid_protocol::types::{GameProfile, Uuid};
use hybrid_server::{ServerBuilder, VanillaPack, VirtualConnection, VirtualOpener};

const TIMEOUT: Duration = Duration::from_secs(20);

/// A virtual connection as a byte stream with uncompressed length-prefixed frames, so the
/// protocol's test client can drive it.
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
        // Split complete frames: a VarInt length, then the body.
        loop {
            let mut len = 0usize;
            let mut shift = 0;
            let mut header = 0;
            let mut complete = false;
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

struct Player {
    client: TestClient<Mem>,
    uuid: u128,
    /// Root literals of the command tree the player got on joining.
    commands: Vec<String>,
    /// `test:walk` came in an advancements update (it may arrive while waiting for other
    /// packets: the `location` trigger runs every 20 ticks).
    walk_added: bool,
    /// The advancements of the first, resetting advancements update (it comes with the
    /// level tick after joining and may arrive while the join still waits for chunks).
    reset_added: Option<Vec<String>>,
    /// An advancement was announced in chat.
    announced: bool,
    /// While set, it sends this position every tick like a real client: the server pairs
    /// entities in chunks sent since with it only at a move it takes (`ChunkMap.move`).
    idle: Option<(f64, f64, f64)>,
    last_idle: Instant,
    /// Chunks the player got: block changes in a chunk not sent yet reach it only with the
    /// chunk (`ChunkMap.getPlayers` skips pending chunks), not as `block_update`.
    chunks: HashSet<(i32, i32)>,
}

impl Player {
    fn recv(&mut self) -> ClientboundPlay {
        let raw = self.client.recv_raw().expect("receive");
        ClientboundPlay::decode(&raw).expect("decode")
    }

    /// Receives until `f` matches, answering what a client must answer on the way.
    fn until<T>(&mut self, what: &str, mut f: impl FnMut(&ClientboundPlay) -> Option<T>) -> T {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            let packet = self.recv();
            if let Some((x, y, z)) = self.idle
                && self.last_idle.elapsed() >= Duration::from_millis(50)
            {
                self.last_idle = Instant::now();
                let flags = MoveFlags {
                    on_ground: true,
                    horizontal_collision: false,
                };
                self.send(&MovePlayerPos { x, y, z, flags });
                self.send(&ClientTickEnd);
            }
            match &packet {
                ClientboundPlay::LevelChunkWithLight(c) => {
                    self.chunks.insert((c.x, c.z));
                }
                ClientboundPlay::ChunkBatchFinished(_) => self
                    .client
                    .send(&ChunkBatchReceived {
                        desired_chunks_per_tick: 64.0,
                    })
                    .unwrap(),
                ClientboundPlay::KeepAlive(k) => self
                    .client
                    .send(&hybrid_protocol::packets::play::serverbound::KeepAlive { id: k.id })
                    .unwrap(),
                ClientboundPlay::Disconnect(d) => panic!("kicked: {}", d.reason.plain()),
                ClientboundPlay::UpdateAdvancements(u) => {
                    self.walk_added |= u.added.iter().any(|e| e.id.as_str() == "test:walk");
                    if u.reset {
                        self.reset_added =
                            Some(u.added.iter().map(|e| e.id.as_str().to_owned()).collect());
                    }
                }
                _ => {}
            }
            self.announced |= system_key(&packet, "chat.type.advancement.task").is_some();
            if let Some(v) = f(&packet) {
                return v;
            }
        }
    }

    fn send<P: hybrid_protocol::Packet>(&mut self, packet: &P) {
        self.client.send(packet).expect("send");
    }
}

fn connect(opener: &VirtualOpener, name: &str) -> Player {
    let uuid = Uuid::offline(name);
    let conn = opener.open(
        GameProfile {
            id: uuid,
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
    Player {
        client,
        uuid: uuid.0,
        commands: Vec::new(),
        walk_added: false,
        reset_added: None,
        announced: false,
        idle: None,
        last_idle: Instant::now(),
        chunks: HashSet::new(),
    }
}

/// Configuration and the join sequence; returns the teleport position.
fn join(player: &mut Player) -> (f64, f64, f64) {
    player.client.configure().unwrap();
    // Like Vanilla, no keepalive right after a protocol switch: the client answers it before
    // its outbound protocol is switched and disconnects (#135).
    assert!(
        !player.client.received.contains(&"keep_alive"),
        "keepalive during configuration"
    );
    // `login` comes first: the client has no level before it and fails on other play packets,
    // also on broadcasts that reach a player already listed (#199).
    let first = player.recv();
    assert!(
        matches!(first, ClientboundPlay::Login(_)),
        "first play packet is not login: {first:?}"
    );
    let packet_name = |packet: &ClientboundPlay| match packet {
        ClientboundPlay::Unhandled { id } => {
            let name =
                hybrid_protocol::ids::play::clientbound::NAMES[usize::try_from(*id).unwrap()];
            name.strip_prefix("minecraft:").unwrap_or(name)
        }
        _ => packet.name(),
    };
    let mut order = Vec::new();
    let teleport = player.until("player_position", |p| {
        order.push(packet_name(p));
        match p {
            ClientboundPlay::PlayerPosition(t) => Some(t.clone()),
            _ => None,
        }
    });
    let pos = teleport.change.position;
    player.send(&AcceptTeleportation {
        id: teleport.teleport_id,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        y_rot: teleport.change.y_rot,
        x_rot: teleport.change.x_rot,
    });
    let mut content = None;
    player.commands = player.until("commands", |p| {
        order.push(packet_name(p));
        match p {
            ClientboundPlay::ContainerSetContent(c) => {
                content = Some((c.state_id, c.items[0].clone()));
                None
            }
            ClientboundPlay::ContainerSetSlot(slot) => {
                let (state, result) = content.take().expect("full menu before result");
                assert_eq!(
                    (slot.container_id, slot.slot, slot.state_id),
                    (0, 0, state + 1)
                );
                assert_eq!(slot.item, result);
                None
            }
            ClientboundPlay::Commands(tree) => {
                let nodes = &tree.0.nodes;
                let root = usize::try_from(tree.0.root).ok().and_then(|i| nodes.get(i));
                Some(
                    root.map(|r| {
                        r.children
                            .iter()
                            .filter_map(|&c| match nodes.get(usize::try_from(c).ok()?)?.kind {
                                NodeKind::Literal(ref name) => Some(name.clone()),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                )
            }
            ClientboundPlay::LevelChunkWithLight(_) => panic!("chunk before command tree"),
            _ => None,
        }
    });
    // Stable landmarks of Purpur #2670, excluding weather and other players' broadcasts.
    let expected = [
        "change_difficulty",
        "player_abilities",
        "set_held_slot",
        "update_recipes",
        "entity_event",
        "recipe_book_settings",
        "recipe_book_add",
        "player_position",
        "server_data",
        "initialize_border",
        "set_time",
        "set_default_spawn_position",
        "ticking_state",
        "ticking_step",
        "container_set_content",
        "container_set_slot",
        "player_info_update",
        "set_chunk_cache_radius",
        "set_simulation_distance",
        "set_chunk_cache_center",
        "initialize_border",
        "set_time",
        "set_default_spawn_position",
        "ticking_state",
        "ticking_step",
        "post_effects",
        "container_set_content",
        "container_set_slot",
        "commands",
    ];
    order.retain(|packet| expected.contains(packet));
    assert_eq!(order, expected);
    player.until("chunks", |p| {
        matches!(p, ClientboundPlay::LevelChunkWithLight(_)).then_some(())
    });
    player.send(&PlayerLoaded);
    (pos.x, pos.y, pos.z)
}

/// `Some(())` for a system message with the translation key `key`.
fn system_key(packet: &ClientboundPlay, key: &str) -> Option<()> {
    let ClientboundPlay::SystemChat(chat) = packet else {
        return None;
    };
    let mut stack = vec![&chat.content];
    while let Some(c) = stack.pop() {
        if let hybrid_protocol::text::Content::Translatable { key: k, .. } = &c.content
            && k == key
        {
            return Some(());
        }
        stack.extend(c.extra.iter());
    }
    None
}

/// Waits until `viewer` sees an entity with `uuid` spawn and returns its network id.
fn sees_spawn(viewer: &mut Player, uuid: u128) -> i32 {
    viewer.until("add_entity", |p| match p {
        ClientboundPlay::AddEntity(a) if a.uuid.0 == uuid => Some(a.entity_id),
        _ => None,
    })
}

#[test]
fn two_players_join_see_each_other_and_rejoin() {
    let dir = std::env::temp_dir().join(format!("hybrid-join-smoke-{}", std::process::id()));
    write_world(&dir).unwrap();
    let start = |dir: &std::path::Path| {
        let mut builder = ServerBuilder::new(dir);
        builder.vanilla_pack(VanillaPack::None).network(false);
        builder.start().expect("server starts")
    };

    let server = start(&dir);
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let mut a = connect(&opener, "Alice");
    let (x, y, z) = join(&mut a);
    // The F3 debug ping is echoed with the same payload.
    let time = 0x0123_4567_89ab_cdef;
    a.send(&hybrid_protocol::packets::play::serverbound::PingRequest { time });
    a.until("pong_response", |p| match p {
        ClientboundPlay::PongResponse(r) => {
            assert_eq!(r.time, time);
            Some(())
        }
        _ => None,
    });
    let mut b = connect(&opener, "Bob");
    b.idle = Some(join(&mut b));

    // Both see each other with a skin entry in the tab list.
    let alice_id = sees_spawn(&mut b, a.uuid);
    b.idle = None;
    a.until("Bob in the tab list", |p| match p {
        ClientboundPlay::PlayerInfoUpdate(u) => u
            .entries
            .iter()
            .any(|e| e.id.0 == b.uuid && e.profile.is_some())
            .then_some(()),
        _ => None,
    });
    sees_spawn(&mut a, b.uuid);

    // Alice walks; Bob sees the movement.
    let target = (x + 1.5, y, z - 0.5);
    a.send(&MovePlayerPos {
        x: target.0,
        y: target.1,
        z: target.2,
        flags: MoveFlags {
            on_ground: true,
            horizontal_collision: false,
        },
    });
    a.send(&ClientTickEnd);
    b.until("Alice moving", |p| match p {
        ClientboundPlay::MoveEntityPos(m) if m.entity_id == alice_id => Some(()),
        ClientboundPlay::MoveEntityPosRot(m) if m.entity_id == alice_id => Some(()),
        ClientboundPlay::EntityPositionSync(m) if m.entity_id == alice_id => Some(()),
        _ => None,
    });

    // Alice sneaks; Bob gets her entity data (crouching flag 0x02, pose 5).
    a.send(&PlayerInput(Input {
        shift: true,
        ..Input::default()
    }));
    b.until("Alice sneaking", |p| match p {
        ClientboundPlay::SetEntityData(d) if d.entity_id == alice_id => {
            (d.items.0.windows(3).any(|w| w == [0, 0, 0x02])).then_some(())
        }
        _ => None,
    });

    // Alice chats; both get her (unsigned) message as player chat.
    a.send(&Chat {
        message: "hello world".to_owned(),
        timestamp: 0,
        salt: 0,
        signature: None,
        last_seen: LastSeenUpdate::default(),
    });
    let alice = a.uuid;
    for viewer in [&mut b, &mut a] {
        viewer.until("Alice's chat message", |p| match p {
            ClientboundPlay::PlayerChat(c) if c.sender.0 == alice => {
                (c.content == "hello world" && c.signature.is_none()).then_some(())
            }
            _ => None,
        });
    }

    // The command tree follows the permission level.
    assert!(a.commands.iter().any(|c| c == "gamemode"));
    assert!(a.commands.iter().any(|c| c == "list"));
    assert!(!b.commands.iter().any(|c| c == "gamemode"));
    assert!(b.commands.iter().any(|c| c == "msg"));

    // Alice (operator) changes her game mode: the game event to her, the tab list to Bob.
    a.send(&ChatCommand {
        command: "gamemode creative".to_owned(),
    });
    a.until("creative game event", |p| match p {
        ClientboundPlay::GameEvent(e) if e.event == 3 && e.param == 1.0 => Some(()),
        _ => None,
    });
    a.until("game mode feedback", |p| {
        system_key(p, "commands.gamemode.success.self")
    });
    b.until("Alice creative in the tab list", |p| match p {
        ClientboundPlay::PlayerInfoUpdate(u) => u
            .entries
            .iter()
            .any(|e| e.id.0 == alice && e.game_mode == GameMode::Creative)
            .then_some(()),
        _ => None,
    });

    place_and_break(&mut a, &mut b, target);
    drop_stats_and_grants(&mut a, &mut b);

    commands_of_bob(&mut a, &mut b);

    // Alice leaves; Bob sees her go.
    let alice_uuid = a.uuid;
    drop(a);
    b.until("Alice removed", |p| match p {
        ClientboundPlay::RemoveEntities(r) if r.ids.0.contains(&alice_id) => Some(()),
        _ => None,
    });
    b.until("Alice off the tab list", |p| match p {
        ClientboundPlay::PlayerInfoRemove(r) => {
            r.ids.iter().any(|u| u.0 == alice_uuid).then_some(())
        }
        _ => None,
    });

    // She rejoins where she left.
    let mut alice_again = connect(&opener, "Alice");
    let rejoined = join(&mut alice_again);
    assert_eq!(rejoined, target);
    // Her advancements were saved and come back with the first, resetting update.
    if alice_again.reset_added.is_none() {
        alice_again.until("saved advancements", |p| {
            matches!(p, ClientboundPlay::UpdateAdvancements(u) if u.reset).then_some(())
        });
    }
    let saved = alice_again.reset_added.as_deref().unwrap_or_default();
    assert!(
        saved.iter().any(|id| id == "test:a"),
        "saved advancements: {saved:?}"
    );
    sees_spawn(&mut b, alice_again.uuid);

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The server folder of [`two_players_join_see_each_other_and_rejoin`]: Alice an operator and
/// a data pack with two advancements.
fn write_world(dir: &std::path::Path) -> io::Result<()> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("server.properties"), "view-distance=2\n")?;
    // Alice is an operator.
    std::fs::write(
        dir.join("ops.json"),
        format!(
            r#"[{{"uuid":"{}","name":"Alice","level":4,"bypassesPlayerLimit":false}}]"#,
            Uuid::offline("Alice")
        ),
    )?;
    std::fs::write(dir.join("eula.txt"), "eula=true\n")?;
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n")?;
    // A data pack with two advancement tabs: one only commands grant, one for being in the
    // overworld (the `location` trigger).
    let pack = dir.join("world/datapacks/test");
    let advancements = pack.join("data/test/advancement");
    std::fs::create_dir_all(&advancements)?;
    std::fs::write(
        pack.join("pack.mcmeta"),
        r#"{"pack": {"description": "Test", "min_format": 121, "max_format": 121}}"#,
    )?;
    let display = r#""display":{"icon":{"id":"minecraft:stone"},"title":"T","description":"D","background":"minecraft:b"}"#;
    std::fs::write(
        advancements.join("a.json"),
        format!(r#"{{"criteria":{{"x":{{"trigger":"minecraft:impossible"}}}},{display}}}"#),
    )?;
    std::fs::write(
        advancements.join("walk.json"),
        format!(
            r#"{{"criteria":{{"here":{{"trigger":"minecraft:location","conditions":{{"player":
            {{"type":"minecraft:entity_properties","entity":"this","predicate":
            {{"minecraft:location":{{"dimension":"minecraft:overworld"}}}}}}}}}}}},{display}}}"#
        ),
    )?;
    Ok(())
}

/// Alice places stone in creative and breaks it again; Bob sees both.
fn place_and_break(a: &mut Player, b: &mut Player, target: (f64, f64, f64)) {
    // Alice takes stone from the creative inventory and places it; Bob sees the block.
    a.send(&SetCreativeModeSlot {
        slot: 36,
        item: ItemStack::new(1, 64),
    });
    let below = WirePos {
        x: jcast::d2i(target.0.floor()) + 2,
        y: jcast::d2i(target.1.floor()) - 1,
        z: jcast::d2i(target.2.floor()),
    };
    // Bob must have the chunk first, or he gets the stone with it instead of as an update.
    let chunk = (below.x >> 4, below.z >> 4);
    if !b.chunks.contains(&chunk) {
        b.until("the chunk Alice builds in", |p| match p {
            ClientboundPlay::LevelChunkWithLight(c) if (c.x, c.z) == chunk => Some(()),
            _ => None,
        });
    }
    a.send(&UseItemOn {
        hand: Hand::MainHand,
        pos: below,
        face: 1,
        cursor_x: 0.5,
        cursor_y: 1.0,
        cursor_z: 0.5,
        inside: false,
        world_border_hit: false,
        sequence: 1,
    });
    a.until("place acknowledged", |p| match p {
        ClientboundPlay::BlockChangedAck(ack) if ack.sequence == 1 => Some(()),
        _ => None,
    });
    // One change of a section in a tick comes as `block_update`, more as `section_blocks_update`.
    let above = WirePos {
        y: below.y + 1,
        ..below
    };
    let placed = b.until("Alice's stone", |p| match p {
        ClientboundPlay::BlockUpdate(u) if u.state == 1 => Some(u.pos),
        ClientboundPlay::SectionBlocksUpdate(u) => [below, above].into_iter().find(|&pos| {
            u.section == section_of(pos) && u.changes.contains(&((1 << 12) | local_of(pos)))
        }),
        _ => None,
    });
    assert!(placed == below || placed == above);
    // She breaks it again (instantly in creative); Bob sees the particles and the air.
    a.send(&PlayerActionPacket {
        action: DigAction::StartDestroyBlock,
        pos: placed,
        direction: 1,
        sequence: 2,
    });
    a.until("break acknowledged", |p| match p {
        ClientboundPlay::BlockChangedAck(ack) if ack.sequence == 2 => Some(()),
        _ => None,
    });
    let local = local_of(placed);
    let (mut particles, mut air) = (false, false);
    b.until("break particles and the broken stone", |p| {
        match p {
            ClientboundPlay::LevelEvent(e) if e.event == 2001 && e.pos == placed => {
                particles = e.data == 1;
            }
            ClientboundPlay::BlockUpdate(u) if u.pos == placed => air = u.state == 0,
            ClientboundPlay::SectionBlocksUpdate(u) => {
                air |= u.changes.contains(&local);
            }
            _ => {}
        }
        (particles && air).then_some(())
    });
}

/// `SectionPos.asLong` of the section holding `pos`.
fn section_of(pos: WirePos) -> i64 {
    let (x, y, z) = (
        i64::from(pos.x >> 4),
        i64::from(pos.y >> 4),
        i64::from(pos.z >> 4),
    );
    ((x & 0x3F_FFFF) << 42) | ((z & 0x3F_FFFF) << 20) | (y & 0xF_FFFF)
}

/// The section-relative position in a `section_blocks_update` change.
fn local_of(pos: WirePos) -> i64 {
    i64::from(((pos.x & 15) << 8) | ((pos.z & 15) << 4) | (pos.y & 15))
}

/// Alice drops an item, her statistics count it, both get the `test:walk` advancement and
/// Alice grants herself `test:a`.
fn drop_stats_and_grants(a: &mut Player, b: &mut Player) {
    // She drops one stone (Q); Bob sees the item entity.
    a.send(&PlayerActionPacket {
        action: DigAction::DropItem,
        pos: WirePos { x: 0, y: 0, z: 0 },
        direction: 0,
        sequence: 0,
    });
    b.until("dropped item", |p| match p {
        ClientboundPlay::AddEntity(e) if e.entity_type == i32::from(ids::ITEM.0) => Some(()),
        _ => None,
    });
    // Her statistics count the drop (`minecraft:custom` 8, `minecraft:drop` 24).
    a.send(&ClientCommand {
        action: ClientCommandAction::RequestStats,
    });
    a.until("statistics", |p| match p {
        ClientboundPlay::AwardStats(s) => s
            .stats
            .iter()
            .any(|v| v.stat_type == 8 && v.value_id == 24 && v.count == 1)
            .then_some(()),
        _ => None,
    });
    // Being in the overworld grants `test:walk` to both, announced in chat.
    if !a.walk_added {
        a.until("walk advancement", |p| match p {
            ClientboundPlay::UpdateAdvancements(u) => u
                .added
                .iter()
                .any(|e| e.id.as_str() == "test:walk")
                .then_some(()),
            _ => None,
        });
    }
    if !b.announced {
        b.until("announcement", |p| {
            system_key(p, "chat.type.advancement.task")
        });
    }
    // Alice grants herself `test:a` once.
    a.send(&ChatCommand {
        command: "advancement grant @s only test:a".to_owned(),
    });
    a.until("grant feedback", |p| {
        system_key(p, "commands.advancement.grant.one.to.one.success")
    });
    a.send(&ChatCommand {
        command: "advancement grant Alice only test:a x".to_owned(),
    });
    a.until("grant failure", |p| {
        system_key(p, "commands.advancement.grant.criterion.to.one.failure")
    });
}

/// Bob's commands: an unknown one, `/list`, Alice's `/say` and the suggestions of `/msg`.
fn commands_of_bob(a: &mut Player, b: &mut Player) {
    // Bob may not: the command is unknown to him (permission before parse, SEC-11).
    b.send(&ChatCommand {
        command: "gamemode creative".to_owned(),
    });
    b.until("unknown command error", |p| {
        system_key(p, "command.unknown.command")
    });
    // Bob lists the players.
    b.send(&ChatCommand {
        command: "list".to_owned(),
    });
    b.until("player list", |p| system_key(p, "commands.list.players"));
    // Alice says something; unsigned commands come as system messages with the say type.
    a.send(&ChatCommand {
        command: "say hi there".to_owned(),
    });
    b.until("say message", |p| match p {
        ClientboundPlay::DisguisedChat(c) => (c.message.plain() == "hi there").then_some(()),
        _ => None,
    });
    // Bob completes `/msg `: both names.
    b.send(&CommandSuggestion {
        id: 7,
        command: "/msg ".to_owned(),
    });
    b.until("suggestions", |p| match p {
        ClientboundPlay::CommandSuggestions(s) if s.id == 7 => {
            let names: Vec<&str> = s.suggestions.iter().map(|s| s.text.as_str()).collect();
            assert!(
                names.contains(&"Alice") && names.contains(&"Bob"),
                "{names:?}"
            );
            assert_eq!(s.start, 5);
            Some(())
        }
        _ => None,
    });
}

/// The first of `keys` a system message has.
fn system_keys(packet: &ClientboundPlay, keys: &[&'static str]) -> Option<&'static str> {
    keys.iter()
        .copied()
        .find(|k| system_key(packet, k).is_some())
}

#[test]
fn data_packs_are_listed_enabled_disabled_and_created() {
    let dir = std::env::temp_dir().join(format!("hybrid-packs-smoke-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let pack = dir.join("world/datapacks/test");
    std::fs::create_dir_all(pack.join("data/t/function")).unwrap();
    std::fs::write(
        pack.join("pack.mcmeta"),
        r#"{"pack": {"description": "Test", "min_format": 121, "max_format": 121}}"#,
    )
    .unwrap();
    std::fs::write(pack.join("data/t/function/hello.mcfunction"), "say hi\n").unwrap();
    // Not UTF-8 (Latin-1) and with old Mac line ends: Vanilla still loads it.
    std::fs::write(
        pack.join("data/t/function/legacy.mcfunction"),
        b"tag @s add t\rsay caf\xe9\r# \xa7a comment\r",
    )
    .unwrap();
    // Lines naming the pack's own advancement and function tag: compiled at start and on
    // reload against the packs' new advancements and tags (the loot data needs the Vanilla
    // pack, which this test runs without).
    for (file, text) in [
        (
            "advancement/adv.json",
            r#"{"criteria": {"a": {"trigger": "minecraft:impossible"}}}"#,
        ),
        ("tags/function/tag.json", r#"{"values": ["t:hello"]}"#),
        (
            "function/uses_pack_data.mcfunction",
            "advancement grant @s only t:adv\nadvancement revoke @s only t:adv\n\
             function #t:tag\nexecute if function #t:tag run say f\n\
             schedule function #t:tag 1t\n",
        ),
    ] {
        let path = pack.join("data/t").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::write(dir.join("server.properties"), "view-distance=2\n").unwrap();
    std::fs::write(
        dir.join("ops.json"),
        format!(
            r#"[{{"uuid":"{}","name":"Alice","level":4,"bypassesPlayerLimit":false}}]"#,
            Uuid::offline("Alice")
        ),
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());
    let mut a = connect(&opener, "Alice");
    join(&mut a);
    let command = |a: &mut Player, line: &str, keys: &[&'static str]| {
        a.send(&ChatCommand {
            command: line.to_owned(),
        });
        a.until(line, |p| system_keys(p, keys))
    };

    // The new world pack was enabled at start.
    let enabled = ["commands.datapack.list.enabled.success"];
    assert_eq!(
        command(&mut a, "datapack list enabled", &enabled),
        enabled[0]
    );
    let function = [
        "commands.function.scheduled.single",
        "arguments.function.unknown",
    ];
    assert_eq!(
        command(&mut a, "function t:uses_pack_data", &function),
        function[0]
    );
    let unknown = ["commands.datapack.unknown"];
    assert_eq!(
        command(&mut a, "datapack disable nope", &unknown),
        unknown[0]
    );
    let disable = ["commands.datapack.modify.disable"];
    assert_eq!(
        command(&mut a, "datapack disable \"file/test\"", &disable),
        disable[0]
    );
    // The reload loads on a worker, but the selection changes at once.
    let available = [
        "commands.datapack.list.available.success",
        "commands.datapack.list.available.none",
    ];
    assert_eq!(
        command(&mut a, "datapack list available", &available),
        available[0]
    );
    // The functions follow once the reload is applied.
    let until_function = |a: &mut Player, expected: &str| {
        for _ in 0..100 {
            if command(a, "function t:hello", &function) == expected {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("function t:hello never gave {expected}");
    };
    until_function(&mut a, function[1]);
    let enable = ["commands.datapack.modify.enable"];
    assert_eq!(
        command(&mut a, "datapack enable \"file/test\" first", &enable),
        enable[0]
    );
    let reload = ["commands.reload.success"];
    assert_eq!(command(&mut a, "reload", &reload), reload[0]);
    until_function(&mut a, function[0]);
    for name in ["legacy", "uses_pack_data"] {
        assert_eq!(
            command(&mut a, &format!("function t:{name}"), &function),
            function[0],
            "{name}"
        );
    }

    let created = ["commands.datapack.create.success"];
    assert_eq!(
        command(&mut a, "datapack create made \"Made\"", &created),
        created[0]
    );
    let meta = std::fs::read_to_string(dir.join("world/datapacks/made/pack.mcmeta")).unwrap();
    assert!(meta.contains("\"description\": \"Made\""), "{meta}");
    let exists = ["commands.datapack.create.already_exists"];
    assert_eq!(
        command(&mut a, "datapack create made x", &exists),
        exists[0]
    );
    let invalid = ["commands.datapack.create.invalid_name"];
    assert_eq!(
        command(&mut a, "datapack create Made x", &invalid),
        invalid[0]
    );

    handle.stop();
    thread.join().unwrap();
    // `level.dat` keeps the selection.
    let level = hybrid_storage::level_dat::LevelData::read(&dir.join("world"))
        .unwrap()
        .unwrap();
    let (enabled, _) = level.data_packs().unwrap();
    assert!(enabled.iter().any(|p| p == "file/test"), "{enabled:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A data pack with a broken element of a reloadable registry (here an advancement) stops the
/// start (`RegistryDataLoader`), `safe_mode` starts with the Vanilla pack only, and `/reload`
/// fails as a whole and keeps the previous data until the file is fixed.
#[test]
fn registry_errors_fail_the_start_and_the_reload() {
    let dir = std::env::temp_dir().join(format!("hybrid-registry-errors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let pack = dir.join("world/datapacks/test");
    std::fs::create_dir_all(pack.join("data/t/function")).unwrap();
    std::fs::create_dir_all(pack.join("data/t/advancement")).unwrap();
    std::fs::write(
        pack.join("pack.mcmeta"),
        r#"{"pack": {"description": "Test", "min_format": 121, "max_format": 121}}"#,
    )
    .unwrap();
    std::fs::write(pack.join("data/t/function/hello.mcfunction"), "say hi\n").unwrap();
    let advancement = pack.join("data/t/advancement/adv.json");
    std::fs::write(&advancement, r#"{"criteria": {}}"#).unwrap();
    std::fs::write(dir.join("server.properties"), "view-distance=2\n").unwrap();
    std::fs::write(
        dir.join("ops.json"),
        format!(
            r#"[{{"uuid":"{}","name":"Alice","level":4,"bypassesPlayerLimit":false}}]"#,
            Uuid::offline("Alice")
        ),
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let Err(error) = builder.start() else {
        panic!("a pack with a broken advancement must stop the start");
    };
    assert!(error.to_string().contains("--safeMode"), "{error}");

    let mut builder = ServerBuilder::new(&dir);
    builder
        .vanilla_pack(VanillaPack::None)
        .network(false)
        .safe_mode(true);
    let server = builder.start().expect("server starts in safe mode");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());
    let mut a = connect(&opener, "Alice");
    join(&mut a);
    let command = |a: &mut Player, line: &str, keys: &[&'static str]| {
        a.send(&ChatCommand {
            command: line.to_owned(),
        });
        a.until(line, |p| system_keys(p, keys))
    };
    let function = [
        "commands.function.scheduled.single",
        "arguments.function.unknown",
    ];
    assert_eq!(command(&mut a, "function t:hello", &function), function[1]);
    // The reload finds the pack, fails on the advancement and keeps the old data.
    let failure = ["commands.reload.failure"];
    assert_eq!(command(&mut a, "reload", &failure), failure[0]);
    assert_eq!(command(&mut a, "function t:hello", &function), function[1]);

    std::fs::write(
        &advancement,
        r#"{"criteria": {"a": {"trigger": "minecraft:impossible"}}}"#,
    )
    .unwrap();
    let reload = ["commands.reload.success"];
    assert_eq!(command(&mut a, "reload", &reload), reload[0]);
    let mut loaded = false;
    for _ in 0..100 {
        if command(&mut a, "function t:hello", &function) == function[0] {
            loaded = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(loaded, "the fixed pack never loaded");
    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Waits for the respawn packet into `dimension` and returns how much data the client keeps.
fn respawns_in(player: &mut Player, dimension: &str) -> u8 {
    player.until("respawn", |p| match p {
        ClientboundPlay::Respawn(r) if r.spawn.dimension.to_string() == dimension => {
            Some(r.data_to_keep)
        }
        _ => None,
    })
}

/// Waits for the next teleport, accepts it and returns its position.
fn teleported(player: &mut Player) -> (f64, f64, f64) {
    let t = player.until("player_position", |p| match p {
        ClientboundPlay::PlayerPosition(t) => Some(t.clone()),
        _ => None,
    });
    let pos = t.change.position;
    player.send(&AcceptTeleportation {
        id: t.teleport_id,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        y_rot: t.change.y_rot,
        x_rot: t.change.x_rot,
    });
    (pos.x, pos.y, pos.z)
}

/// Puts an End portal block at `pos` of `world`.
fn end_portal_at(handle: &hybrid_server::ServerHandle, world: u16, pos: (f64, f64, f64)) {
    let pos = hybrid_base::BlockPos::containing(pos.0, pos.1, pos.2);
    handle.run_in_world(hybrid_server::WorldId(world), move |w| {
        let portal = hybrid_data::block::ids::END_PORTAL.default_state();
        w.level_mut()
            .set_block(pos, portal, hybrid_game::level::update::ALL);
    });
}

#[test]
fn players_travel_to_the_end_and_back_through_the_credits() {
    let dir = std::env::temp_dir().join(format!("hybrid-end-trip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("server.properties"), "view-distance=2\n").unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let mut p = connect(&opener, "Carol");
    let start = join(&mut p);

    // An End portal at the player's feet takes it onto the End's obsidian platform.
    end_portal_at(&handle, 0, start);
    assert_eq!(respawns_in(&mut p, "minecraft:the_end"), 3);
    assert_eq!(teleported(&mut p), (100.5, 49.0, 0.5));

    // The exit portal rolls the credits the first time; afterwards the player respawns in
    // the overworld with everything it had.
    end_portal_at(&handle, 2, (100.5, 49.0, 0.5));
    p.until("credits", |packet| match packet {
        ClientboundPlay::GameEvent(e) if e.event == 4 => Some(()),
        _ => None,
    });
    p.send(
        &hybrid_protocol::packets::play::serverbound::ClientCommand {
            action:
                hybrid_protocol::packets::play::serverbound::ClientCommandAction::PerformRespawn,
        },
    );
    assert_eq!(respawns_in(&mut p, "minecraft:overworld"), 1);
    teleported(&mut p);

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A player data file Vanilla 26.3 wrote (`bot00000` riding a pig, with tags, an earlier game
/// mode, ender items, equipment, attributes, effects, a respawn point and a waypoint colour)
/// is loaded and saved again without losing or adding a key (besides the play times kept in
/// `hybrid`, or in `bukkit` and `Paper` as Bukkit servers do); what the player did not change
/// keeps its value, and the player rides the pig again.
#[test]
fn vanilla_player_data_round_trips() {
    use hybrid_nbt::Tag;
    let dir = std::env::temp_dir().join(format!("hybrid-player-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("server.properties"), "view-distance=2\n").unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n").unwrap();
    let original = dir.join("original.dat");
    std::fs::write(&original, include_bytes!("data/vanilla_player.dat")).unwrap();
    let uuid = Uuid::offline("bot00000");
    let players = dir.join("world/players/data");
    std::fs::create_dir_all(&players).unwrap();
    let file = players.join(format!("{uuid}.dat"));
    std::fs::copy(&original, &file).unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let mut p = connect(&opener, "bot00000");
    // Riding, its moves only turn it, but each is a tracker check that pairs the pig.
    p.idle = Some(join(&mut p));
    p.until("the pig", |packet| match packet {
        ClientboundPlay::AddEntity(a) if a.entity_type == i32::from(ids::PIG.0) => Some(()),
        _ => None,
    });
    drop(p);
    handle.stop();
    thread.join().unwrap();

    let read =
        |path: &std::path::Path| hybrid_storage::files::read_gzip_nbt(path).unwrap().unwrap();
    let (before, after) = (read(&original), read(&file));
    let keys = |c: &hybrid_nbt::Compound| {
        let mut k: Vec<String> = c
            .iter()
            .map(|(k, _)| k.to_owned())
            .filter(|k| k != "bukkit" && k != "Paper" && k != "hybrid")
            .collect();
        k.sort();
        k
    };
    assert_eq!(keys(&after), keys(&before));
    // The fixture may be older than the pinned version: it is saved with the current one.
    assert_eq!(
        after.get("DataVersion"),
        Some(&Tag::Int(hybrid_data::version::DATA_VERSION))
    );
    for key in [
        "Dimension",
        "EnderItems",
        "Inventory",
        "SelectedItemSlot",
        "Score",
        "Tags",
        "UUID",
        "XpLevel",
        "XpP",
        "XpTotal",
        "abilities",
        "attributes",
        "equipment",
        "locator_bar_icon",
        "playerGameType",
        "post_effects",
        "previousPlayerGameType",
        "respawn",
        "seenCredits",
    ] {
        // Without data packs there is no enchantment registry: item components that refer to
        // one cannot be read, so the stacks are compared without their components.
        let strip = |tag: Option<&Tag>| match tag {
            Some(Tag::List(hybrid_nbt::List(items))) if key == "Inventory" => {
                Some(Tag::List(hybrid_nbt::List(
                    items
                        .iter()
                        .map(|item| match item {
                            Tag::Compound(c) => {
                                let mut c = c.clone();
                                c.remove("components");
                                sorted(&Tag::Compound(c))
                            }
                            other => sorted(other),
                        })
                        .collect(),
                )))
            }
            other => other.map(sorted),
        };
        assert_eq!(strip(after.get(key)), strip(before.get(key)), "{key}");
    }
    let vehicle = |c: &hybrid_nbt::Compound| match c.get("RootVehicle") {
        Some(Tag::Compound(v)) => (
            v.get("Attach").cloned(),
            match v.get("Entity") {
                Some(Tag::Compound(e)) => (
                    e.get("id").cloned(),
                    e.get("UUID").cloned(),
                    e.get("Tags").cloned(),
                ),
                _ => (None, None, None),
            },
        ),
        _ => panic!("no RootVehicle"),
    };
    assert_eq!(vehicle(&after), vehicle(&before));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A tag with the keys of its compounds sorted: the order of compound keys carries no meaning.
fn sorted(tag: &hybrid_nbt::Tag) -> hybrid_nbt::Tag {
    use hybrid_nbt::{Compound, List, Tag};
    match tag {
        Tag::Compound(c) => {
            let mut entries: Vec<(&str, &Tag)> = c.iter().collect();
            entries.sort_by_key(|(k, _)| *k);
            let mut out = Compound::new();
            for (k, v) in entries {
                out.insert(k, sorted(v));
            }
            Tag::Compound(out)
        }
        Tag::List(List(items)) => Tag::List(List(items.iter().map(sorted).collect())),
        other => other.clone(),
    }
}

/// Arrows, spectral arrows and tridents resting in a block send no synched data and no
/// movement but Vanilla's forced position every 60 ticks: the client restarts the shake on
/// every `IN_GROUND` it receives, so data sent each tick made resting arrows jitter (#198).
#[test]
fn resting_arrows_send_no_updates() {
    let dir = std::env::temp_dir().join(format!("hybrid-arrows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("server.properties"), "view-distance=2\n").unwrap();
    std::fs::write(
        dir.join("ops.json"),
        format!(
            r#"[{{"uuid":"{}","name":"Erin","level":4,"bypassesPlayerLimit":false}}]"#,
            Uuid::offline("Erin")
        ),
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let mut p = connect(&opener, "Erin");
    join(&mut p);
    let kinds = [ids::ARROW, ids::SPECTRAL_ARROW, ids::TRIDENT];
    for (i, kind) in ["arrow", "spectral_arrow", "trident"].iter().enumerate() {
        let z = 2 * i32::try_from(i).unwrap() - 2;
        for command in [
            format!("setblock ~3 ~ ~{z} minecraft:stone"),
            format!("summon minecraft:{kind} ~3 ~3 ~{z} {{Motion:[0.0,-0.5,0.0]}}"),
        ] {
            p.send(&ChatCommand { command });
        }
    }
    let mut network_ids = [None; 3];
    p.until("arrows", |packet| {
        if let ClientboundPlay::AddEntity(a) = packet
            && let Some(i) = kinds.iter().position(|k| a.entity_type == i32::from(k.0))
        {
            network_ids[i] = Some(a.entity_id);
        }
        network_ids.iter().all(Option::is_some).then_some(())
    });
    let network_ids = network_ids.map(Option::unwrap);
    // The time sync every 20 ticks is the clock: two for landing, six to watch them rest.
    let mut syncs = 0;
    let mut data = [0; 3];
    let mut moves = [0; 3];
    p.until("120 resting ticks", |packet| {
        let (counter, id) = match packet {
            ClientboundPlay::SetTime(_) => {
                syncs += 1;
                return (syncs == 8).then_some(());
            }
            ClientboundPlay::SetEntityData(d) => (&mut data, d.entity_id),
            ClientboundPlay::MoveEntityPos(m) => (&mut moves, m.entity_id),
            ClientboundPlay::MoveEntityPosRot(m) => (&mut moves, m.entity_id),
            ClientboundPlay::MoveEntityRot(m) => (&mut moves, m.entity_id),
            ClientboundPlay::EntityPositionSync(m) => (&mut moves, m.entity_id),
            ClientboundPlay::SetEntityMotion(m) => (&mut moves, m.entity_id),
            _ => return None,
        };
        if syncs >= 2
            && let Some(i) = network_ids.iter().position(|&n| n == id)
        {
            counter[i] += 1;
        }
        None
    });
    assert_eq!(data, [0; 3], "synched data of resting arrows");
    assert!(
        moves.iter().all(|&m| m <= 2),
        "movement of resting arrows: {moves:?}"
    );

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The translation keys of the system messages `player` gets until a plain `marker` message.
fn keys_until(player: &mut Player, marker: &str) -> Vec<String> {
    let mut keys = Vec::new();
    player.until(marker, |p| {
        let ClientboundPlay::SystemChat(chat) = p else {
            return None;
        };
        if chat.content.plain() == marker {
            return Some(());
        }
        let mut stack = vec![&chat.content];
        while let Some(c) = stack.pop() {
            if let hybrid_protocol::text::Content::Translatable { key, args, .. } = &c.content {
                keys.push(key.clone());
                stack.extend(args.iter().filter_map(|a| match a {
                    hybrid_protocol::text::Arg::Component(c) => Some(&**c),
                    _ => None,
                }));
            }
            stack.extend(c.extra.iter());
        }
        None
    });
    keys
}

/// Command feedback goes to its source only; a success that informs admins also reaches the
/// other operators (any op level) as `chat.type.admin`, never players without op and never
/// the source twice; failures reach nobody else (#628, `CommandSourceStack.sendSuccess`).
#[test]
fn command_feedback_reaches_only_the_source_and_other_operators() {
    let dir = std::env::temp_dir().join(format!("hybrid-feedback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("server.properties"), "view-distance=2\n").unwrap();
    std::fs::write(
        dir.join("ops.json"),
        format!(
            r#"[{{"uuid":"{}","name":"Alice","level":4,"bypassesPlayerLimit":false}},
                {{"uuid":"{}","name":"Bob","level":1,"bypassesPlayerLimit":false}}]"#,
            Uuid::offline("Alice"),
            Uuid::offline("Bob")
        ),
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());
    let mut players: Vec<Player> = ["Alice", "Bob", "Carol"]
        .iter()
        .map(|name| {
            let mut p = connect(&opener, name);
            join(&mut p);
            p
        })
        .collect();
    let round = |players: &mut Vec<Player>, command: &str, marker: &str| {
        let alice = &mut players[0];
        for line in [command.to_owned(), format!("tellraw @a \"{marker}\"")] {
            alice.send(&ChatCommand { command: line });
        }
        players
            .iter_mut()
            .map(|p| keys_until(p, marker))
            .collect::<Vec<_>>()
    };

    // Join messages and the like first.
    round(&mut players, "tellraw @a \"start\"", "m0");
    let seen = round(&mut players, "gamemode creative", "m1");
    assert!(
        seen[0]
            .iter()
            .any(|k| k == "commands.gamemode.success.self"),
        "{seen:?}"
    );
    assert!(!seen[0].iter().any(|k| k == "chat.type.admin"), "{seen:?}");
    assert!(seen[1].iter().any(|k| k == "chat.type.admin"), "{seen:?}");
    assert!(seen[2].is_empty(), "{seen:?}");

    let seen = round(&mut players, "gamemode survival Nobody", "m2");
    assert!(!seen[0].is_empty(), "{seen:?}");
    assert!(seen[1].is_empty() && seen[2].is_empty(), "{seen:?}");

    // Without `send_command_feedback` neither the source nor the operators hear of it.
    round(&mut players, "gamerule send_command_feedback false", "m3");
    let seen = round(&mut players, "gamemode survival", "m4");
    assert!(seen.iter().all(Vec::is_empty), "{seen:?}");

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A plugin sends a player in play back to configuration (`network.reconfigure`, Paper's
/// `reenterConfiguration`): the player leaves the world without its connection closing, waits
/// in configuration while the plugin holds it, and joins again with what it carried.
#[test]
fn player_goes_back_to_configuration_and_joins_again() {
    use hybrid_protocol::packets::play::serverbound::ConfigurationAcknowledged;
    const HOLDER: u32 = 7;
    let dir = std::env::temp_dir().join(format!("hybrid-reconfigure-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("server.properties"), "view-distance=2\n").unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"vanilla\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let connections = server.connections().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let mut p = connect(&opener, "Erin");
    join(&mut p);
    let diamond = hybrid_data::registry::ITEM
        .id("minecraft:diamond")
        .expect("diamond");
    let (tx, rx) = std::sync::mpsc::channel();
    handle.run_in_world(hybrid_server::WorldId(0), move |w| {
        let mut asked = Vec::new();
        for (_, player) in w.level_mut().entities.all_players_mut() {
            player
                .inventory
                .set(0, hybrid_game::item::ItemStack::new(diamond, 5));
            asked.push(player.connection.sink.request_reconfigure(HOLDER));
        }
        let _ = tx.send(asked);
    });
    assert_eq!(rx.recv_timeout(TIMEOUT).unwrap(), vec![true]);

    p.until("start_configuration", |packet| {
        matches!(packet, ClientboundPlay::StartConfiguration(_)).then_some(())
    });
    p.send(&ConfigurationAcknowledged);
    // The plugin's hold keeps the client in configuration; it learns the connection's number
    // from its packets (the packet tap). Releasing every connection's hold of the holder
    // releases this one.
    std::thread::sleep(Duration::from_millis(200));
    for connection in 0..64 {
        let _ = connections.release_configuration(HOLDER, connection);
    }
    p.client
        .configure()
        .expect("configuration after start_configuration");
    let first = p.recv();
    assert!(
        matches!(first, ClientboundPlay::Login(_)),
        "first play packet after the configuration is not login: {first:?}"
    );
    let count = p.until("inventory", |packet| match packet {
        ClientboundPlay::ContainerSetContent(c) if c.container_id == 0 => Some(
            c.items
                .iter()
                .filter(|s| s.item == diamond)
                .map(|s| s.count)
                .sum::<i32>(),
        ),
        _ => None,
    });
    assert_eq!(
        count, 5,
        "the player joins again with exactly what it carried"
    );

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The last argument of a system message with the translation key `key`, as a number.
fn system_number(packet: &ClientboundPlay, key: &str) -> Option<i64> {
    use hybrid_protocol::text::{Arg, Content};
    let ClientboundPlay::SystemChat(chat) = packet else {
        return None;
    };
    let Content::Translatable { key: k, args, .. } = &chat.content.content else {
        return None;
    };
    if k != key {
        return None;
    }
    match args.last()? {
        Arg::Int(n) => Some(i64::from(*n)),
        Arg::Long(n) => Some(*n),
        Arg::String(s) => s.parse().ok(),
        Arg::Component(c) => c.plain().parse().ok(),
        _ => None,
    }
}

/// An operator pasting a build with commands (a schematic mod sends thousands at once) stays
/// connected and every command runs, in order; once deopped, the same volume kicks it.
#[test]
fn operator_command_burst_is_not_kicked() {
    const BURST: i64 = 5000;
    let dir = std::env::temp_dir().join(format!("hybrid-op-burst-{}", std::process::id()));
    write_world(&dir).unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let mut a = connect(&opener, "Alice");
    join(&mut a);
    a.send(&ChatCommand {
        command: "scoreboard objectives add burst dummy".to_owned(),
    });
    a.until("objective", |p| {
        system_key(p, "commands.scoreboard.objectives.add.success")
    });
    // Far beyond the command bucket, the inbound queue and a tick's packets.
    for n in 1..=BURST {
        a.send(&ChatCommand {
            command: format!("scoreboard players set Alice burst {n}"),
        });
    }
    for n in 1..=BURST {
        let got = a.until("score set", |p| {
            system_number(p, "commands.scoreboard.players.set.success.single")
        });
        assert_eq!(got, n, "commands out of order or lost");
    }

    // Deopped, the same volume is a flood again.
    handle.console("deop Alice".to_owned());
    a.until("permission level 0", |p| {
        matches!(p, ClientboundPlay::EntityEvent(e) if e.event == 24).then_some(())
    });
    for id in 0..500 {
        let suggest = CommandSuggestion {
            id,
            command: "/scoreboard ".to_owned(),
        };
        if a.client.send(&suggest).is_err() {
            break;
        }
    }
    let deadline = Instant::now() + TIMEOUT;
    let reason = loop {
        assert!(Instant::now() < deadline, "flood not kicked");
        match a.client.recv_raw().map(|raw| ClientboundPlay::decode(&raw)) {
            Ok(Ok(ClientboundPlay::Disconnect(d))) => break d.reason,
            Ok(_) => {}
            Err(e) => panic!("closed without a disconnect: {e:?}"),
        }
    };
    assert!(
        matches!(&reason.content, hybrid_protocol::text::Content::Translatable { key, .. }
            if key == "disconnect.exceeded_packet_rate"),
        "kick reason: {reason:?}"
    );

    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
