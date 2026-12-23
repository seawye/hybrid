//! A headless Bedrock client plays on an in-process server (flat test world): takes blocks from
//! the creative palette, breaks and places blocks, moves items in the survival inventory and
//! drops one, which comes back as an item entity; places a chest, opens it and stores items.
//! Others watch a wolf in the rain, iron golems with a flower, the poses of wardens, an
//! armadillo that rolls up, mobs with their look and a lit sulfur cube.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::time::Duration;

use hybrid_bedrock::Version;
use hybrid_bedrock::client::{
    self, AuthInput, Client, RequestAction as A, block_action, container, input_flag,
    packet_id as id,
};
use hybrid_server::{ServerBuilder, VanillaPack};

const TIMEOUT: Duration = Duration::from_secs(30);

/// Waits for a packet `pid` that `f` accepts.
async fn until(c: &mut Client, what: &str, pid: u32, mut f: impl FnMut(&[u8]) -> bool) -> Vec<u8> {
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        let (p, body) = c
            .next(TIMEOUT)
            .await
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(p != id::DISCONNECT, "{what}: disconnected");
        if p == pid && f(&body) {
            return body;
        }
    }
}

#[test]
fn oldest_bedrock_version_builds_and_uses_the_inventory() {
    builds_and_uses_the_inventory(Version::oldest());
}

#[test]
fn newest_bedrock_version_builds_and_uses_the_inventory() {
    builds_and_uses_the_inventory(Version::latest());
}

/// A fresh server directory for `version` (flat test world, Bedrock frontend, offline).
fn test_dir(name: &str, version: &Version) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hybrid-bedrock-{name}-{}-{}",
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
    dir
}

/// The chest phase: the given chest is placed on the stone at `target`, opened, filled with the
/// stones and opened again.
async fn chest_phase(c: &mut Client, version: &'static Version, target: [i32; 3], air: u32) {
    // Window 0 slot 0, no container name, no storage item, then a non-air item.
    until(c, "chest given", id::INVENTORY_SLOT, |b| {
        b.get(..2) == Some(&[0, 0]) && b.get(4..6).is_some_and(|i| i != [0, 0])
    })
    .await;
    c.send(
        id::INVENTORY_TRANSACTION,
        &client::use_item_on(version, target, 1, 0, [0.5, 1.0, 0.5]),
    )
    .await
    .unwrap();
    let chest = [target[0], target[1] + 1, target[2]];
    until(
        c,
        "chest placed",
        id::UPDATE_BLOCK,
        |b| matches!(client::read_update_block(b), Some((p, rid, 0)) if p == chest && rid != air),
    )
    .await;
    c.send(
        id::INVENTORY_TRANSACTION,
        &client::use_item_on(version, chest, 1, 0, [0.5, 1.0, 0.5]),
    )
    .await
    .unwrap();
    let open = until(c, "chest open", id::CONTAINER_OPEN, |b| {
        b.get(1) == Some(&0)
    })
    .await;
    let window = open[0];
    until(c, "chest content", id::INVENTORY_CONTENT, |b| {
        b.first() == Some(&window)
    })
    .await;
    let store = client::stack_request(
        5,
        &[
            A::Take(15, (container::INVENTORY, 9), (container::CURSOR, 0)),
            A::Place(15, (container::CURSOR, 0), (container::LEVEL_ENTITY, 0)),
        ],
    );
    c.send(id::ITEM_STACK_REQUEST, &store).await.unwrap();
    let r = until(c, "store", id::ITEM_STACK_RESPONSE, |_| true).await;
    assert_eq!(client::read_stack_response(&r), Some((5, true)));
    c.send(id::CONTAINER_CLOSE, &[window, 0, 0]).await.unwrap();
    until(c, "chest closed", id::CONTAINER_CLOSE, |b| {
        b.first() == Some(&window)
    })
    .await;
    // Opened again, the chest holds the stones: the server stored them.
    c.send(
        id::INVENTORY_TRANSACTION,
        &client::use_item_on(version, chest, 1, 0, [0.5, 1.0, 0.5]),
    )
    .await
    .unwrap();
    let open = until(c, "chest open again", id::CONTAINER_OPEN, |_| true).await;
    let window = open[0];
    let content = until(c, "chest content again", id::INVENTORY_CONTENT, |b| {
        b.first() == Some(&window)
    })
    .await;
    // Window, 27 slots, then the first item: a non-air id and a count of 15.
    assert_eq!(content[1], 27);
    assert_ne!(
        &content[2..4],
        &[0, 0],
        "the first chest slot holds the stones"
    );
    assert_eq!(u16::from_le_bytes([content[4], content[5]]), 15);
}

fn builds_and_uses_the_inventory(version: &'static Version) {
    let dir = test_dir("play", version);
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = Client::connect_as(bedrock_addr, "2535400000000002", "Builder", version)
            .await
            .expect("Bedrock login");
        let start = c.recv(id::START_GAME).await.expect("start_game");
        let (own_id, eye) = client::read_start_game(&start).unwrap();
        c.send(id::REQUEST_CHUNK_RADIUS, &[8, 8]).await.unwrap();
        until(&mut c, "spawn", id::PLAY_STATUS, |_| true).await;
        c.send(
            id::SET_LOCAL_PLAYER_AS_INITIALIZED,
            &[u8::try_from(own_id).unwrap()],
        )
        .await
        .unwrap();
        let feet = [
            eye[0].floor() as i32,
            (eye[1] - 1.62).round() as i32,
            eye[2].floor() as i32,
        ];
        let input = |tick: u64| AuthInput {
            pitch: 60.0,
            yaw: 0.0,
            position: eye,
            head_yaw: 0.0,
            move_vector: [0.0; 2],
            flags: 1 << input_flag::VERTICAL_COLLISION,
            tick,
            delta: [0.0; 3],
        };
        c.send(
            id::PLAYER_AUTH_INPUT,
            &client::auth_input(&input(1), version),
        )
        .await
        .unwrap();

        // Creative: a stack of stone from the palette into the first hotbar slot.
        handle.console("gamemode creative .Builder".into());
        until(&mut c, "creative", id::SET_PLAYER_GAME_TYPE, |b| b == [2]).await;
        let stone =
            client::creative_net_id(version, "minecraft:stone").expect("stone in the palette");
        let take = client::stack_request(
            1,
            &[
                A::CraftCreative(stone),
                A::Take(16, (container::CREATED_OUTPUT, 50), (container::CURSOR, 0)),
            ],
        );
        c.send(id::ITEM_STACK_REQUEST, &take).await.unwrap();
        let r = until(&mut c, "creative take", id::ITEM_STACK_RESPONSE, |_| true).await;
        assert_eq!(client::read_stack_response(&r), Some((1, true)));
        let place = client::stack_request(
            2,
            &[A::Place(16, (container::CURSOR, 0), (container::HOTBAR, 0))],
        );
        c.send(id::ITEM_STACK_REQUEST, &place).await.unwrap();
        let r = until(&mut c, "creative place", id::ITEM_STACK_RESPONSE, |_| true).await;
        assert_eq!(client::read_stack_response(&r), Some((2, true)));

        // Break the grass two blocks east (creative breaks at once).
        let target = [feet[0] + 2, feet[1] - 1, feet[2]];
        let breaking = client::auth_input_with_blocks(
            &input(2),
            version,
            &[(block_action::START_BREAK, target, 1)],
        );
        c.send(id::PLAYER_AUTH_INPUT, &breaking).await.unwrap();
        let air = client::air_runtime_id(version);
        until(&mut c, "block broken", id::UPDATE_BLOCK, |b| {
            client::read_update_block(b) == Some((target, air, 0))
        })
        .await;

        // Place the stone into the hole.
        let below = [target[0], target[1] - 1, target[2]];
        c.send(
            id::INVENTORY_TRANSACTION,
            &client::use_item_on(version, below, 1, 0, [0.5, 1.0, 0.5]),
        )
        .await
        .unwrap();
        until(&mut c, "block placed", id::UPDATE_BLOCK, |b| {
            matches!(client::read_update_block(b), Some((p, rid, 0)) if p == target && rid != air)
        })
        .await;

        // Survival: move the stack into the main inventory with Java clicks, drop one.
        handle.console("gamemode survival .Builder".into());
        until(&mut c, "survival", id::SET_PLAYER_GAME_TYPE, |b| b == [0]).await;
        let mv = client::stack_request(
            3,
            &[
                A::Take(16, (container::HOTBAR, 0), (container::CURSOR, 0)),
                A::Place(16, (container::CURSOR, 0), (container::INVENTORY, 9)),
            ],
        );
        c.send(id::ITEM_STACK_REQUEST, &mv).await.unwrap();
        let r = until(&mut c, "inventory move", id::ITEM_STACK_RESPONSE, |_| true).await;
        assert_eq!(client::read_stack_response(&r), Some((3, true)));
        let drop = client::stack_request(4, &[A::Drop(1, (container::INVENTORY, 9))]);
        c.send(id::ITEM_STACK_REQUEST, &drop).await.unwrap();
        let r = until(&mut c, "drop", id::ITEM_STACK_RESPONSE, |_| true).await;
        assert_eq!(client::read_stack_response(&r), Some((4, true)));
        // The dropped stone is an item entity, which proves the server moved the stack.
        until(&mut c, "item entity", id::ADD_ITEM_ACTOR, |_| true).await;

        // Digging the stone by hand shows a crack at the server's speed (hardness 1.5, the
        // wrong tool: 1/150 of the block per tick); an abort removes it.
        let dig = client::auth_input_with_blocks(
            &input(3),
            version,
            &[(block_action::START_BREAK, target, 1)],
        );
        c.send(id::PLAYER_AUTH_INPUT, &dig).await.unwrap();
        let crack = until(&mut c, "crack", id::LEVEL_EVENT, |b| {
            client::read_level_event(b).is_some_and(|(e, p, _)| e == 3600 && p == target)
        })
        .await;
        assert_eq!(client::read_level_event(&crack), Some((3600, target, 437)));
        let abort = client::auth_input_with_blocks(
            &input(4),
            version,
            &[(block_action::ABORT_BREAK, target, 1)],
        );
        c.send(id::PLAYER_AUTH_INPUT, &abort).await.unwrap();
        until(&mut c, "crack removed", id::LEVEL_EVENT, |b| {
            client::read_level_event(b).is_some_and(|(e, p, _)| e == 3601 && p == target)
        })
        .await;

        // A chest: place it on the stone, open it and move the stones into it.
        handle.console("give .Builder minecraft:chest 1".into());
        chest_phase(&mut c, version, target, air).await;
    });

    handle.stop();
    thread.join().unwrap();
}

/// The runtime id and event of the next actor event out of `events` within `wait`.
async fn next_event(c: &mut Client, wait: Duration, events: &[u8]) -> Option<(Vec<u8>, u8)> {
    let deadline = std::time::Instant::now() + wait;
    loop {
        let left = deadline.checked_duration_since(std::time::Instant::now())?;
        let Ok(packet) = tokio::time::timeout(left, c.next(TIMEOUT)).await else {
            return None;
        };
        let (p, body) = packet.expect("connected");
        assert!(p != id::DISCONNECT, "disconnected");
        if p != id::ACTOR_EVENT {
            continue;
        }
        // Runtime id (VarInt), event, data (VarInt), no position.
        let event = body.iter().position(|b| b & 0x80 == 0).unwrap() + 1;
        if events.contains(&body[event]) {
            return Some((body[..event].to_vec(), body[event]));
        }
    }
}

/// The next start (`true`) or stop (`false`) of a wolf's shake within `wait`.
async fn next_shake(c: &mut Client, wait: Duration) -> Option<bool> {
    next_event(c, wait, &[8, 79]).await.map(|(_, e)| e == 8)
}

/// In rain every shake of a wet wolf is cancelled at once; dry again, it shakes once.
#[test]
fn a_wolf_shakes_only_after_the_rain() {
    let version = Version::oldest();
    let dir = test_dir("wolf", version);
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = Client::connect_as(bedrock_addr, "2535400000000003", "Watcher", version)
            .await
            .expect("Bedrock login");
        let start = c.recv(id::START_GAME).await.expect("start_game");
        let (own_id, _) = client::read_start_game(&start).unwrap();
        c.send(id::REQUEST_CHUNK_RADIUS, &[8, 8]).await.unwrap();
        until(&mut c, "spawn", id::PLAY_STATUS, |_| true).await;
        c.send(
            id::SET_LOCAL_PLAYER_AS_INITIALIZED,
            &[u8::try_from(own_id).unwrap()],
        )
        .await
        .unwrap();
        handle.console("weather rain".into());
        handle.console("execute at .Watcher run summon minecraft:wolf ~2 ~ ~".into());
        for _ in 0..5 {
            assert_eq!(next_shake(&mut c, TIMEOUT).await, Some(true));
            assert_eq!(next_shake(&mut c, TIMEOUT).await, Some(false));
        }
        handle.console("weather clear".into());
        // The rain fades out; the first shake not cancelled within a second is the dry one.
        loop {
            assert_eq!(next_shake(&mut c, TIMEOUT).await, Some(true));
            match next_shake(&mut c, Duration::from_secs(1)).await {
                Some(started) => assert!(!started, "a second shake without a stop"),
                None => break,
            }
        }
        // It lasts two seconds and leaves the wolf dry.
        assert_eq!(next_shake(&mut c, Duration::from_secs(3)).await, None);
    });

    handle.stop();
    thread.join().unwrap();
}

/// An iron golem holds out its flower to a villager and puts it away again.
#[test]
fn an_iron_golem_offers_a_flower() {
    let version = Version::oldest();
    let dir = test_dir("golem", version);
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = Client::connect_as(bedrock_addr, "2535400000000004", "Watcher", version)
            .await
            .expect("Bedrock login");
        let start = c.recv(id::START_GAME).await.expect("start_game");
        let (own_id, _) = client::read_start_game(&start).unwrap();
        c.send(id::REQUEST_CHUNK_RADIUS, &[8, 8]).await.unwrap();
        until(&mut c, "spawn", id::PLAY_STATUS, |_| true).await;
        c.send(
            id::SET_LOCAL_PLAYER_AS_INITIALIZED,
            &[u8::try_from(own_id).unwrap()],
        )
        .await
        .unwrap();
        // A golem offers its flower about every 800 seconds: many golems and fast ticks, in pens
        // that keep them close to a villager. They must be able to walk: one without speed never
        // ends its first stroll, which comes before the flower.
        handle.console("time set day".into());
        for x in [8, 20] {
            handle.console(format!(
                "execute at .Watcher run fill ~{} ~-1 ~-6 ~{} ~3 ~6 minecraft:barrier outline",
                x - 6,
                x + 6,
            ));
            handle.console(format!(
                "execute at .Watcher run summon minecraft:villager ~{x} ~ ~ {{NoAI:1b}}"
            ));
            for i in (0..49).filter(|i| *i != 24) {
                handle.console(format!(
                    "execute at .Watcher run summon minecraft:iron_golem ~{:.1} ~ ~{:.1}",
                    f64::from(x) + f64::from(i % 7 - 3) * 1.4,
                    f64::from(i / 7 - 3) * 1.4,
                ));
            }
        }
        handle.console("tick rate 100".into());
        let wait = Duration::from_secs(180);
        let (golem, _) = next_event(&mut c, wait, &[19]).await.expect("an offer");
        loop {
            let (id, _) = next_event(&mut c, wait, &[20]).await.expect("a stop");
            if id == golem {
                break;
            }
        }
    });

    handle.stop();
    thread.join().unwrap();
}

/// Logs a client in and brings it into the world; returns its eye position too.
async fn join(addr: std::net::SocketAddr, xuid: &str, name: &str) -> (Client, [f32; 3]) {
    let mut c = Client::connect_as(addr, xuid, name, Version::oldest())
        .await
        .expect("Bedrock login");
    let start = c.recv(id::START_GAME).await.expect("start_game");
    let (own_id, eye) = client::read_start_game(&start).unwrap();
    c.send(id::REQUEST_CHUNK_RADIUS, &[8, 8]).await.unwrap();
    until(&mut c, "spawn", id::PLAY_STATUS, |_| true).await;
    c.send(
        id::SET_LOCAL_PLAYER_AS_INITIALIZED,
        &[u8::try_from(own_id).unwrap()],
    )
    .await
    .unwrap();
    (c, eye)
}

const ROARING: i64 = 1 << (84 - 64);
const EMERGING: i64 = 1 << (104 - 64);
const SNIFFING: i64 = 1 << (105 - 64);
const DIGGING: i64 = 1 << (106 - 64);

/// The unsigned `VarInt` at the start of `body`.
fn varint(body: &[u8]) -> u64 {
    let mut value = 0;
    for (i, b) in body.iter().enumerate() {
        value |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            break;
        }
    }
    value
}

/// Waits for a `set_actor_data` that `f` accepts. The client plays the sounds of a mob's
/// animations itself: none of `sounds` may arrive meanwhile. It stands still and sends its input
/// like a real client: the server shows entities to players that move.
async fn watch<T>(
    c: &mut (Client, [f32; 3]),
    what: &str,
    sounds: &[&str],
    f: impl FnMut(&[u8]) -> Option<T>,
) -> T {
    watch_for(c, what, id::SET_ACTOR_DATA, sounds, f).await
}

/// [`watch`] for the packet `pid`.
async fn watch_for<T>(
    (c, eye): &mut (Client, [f32; 3]),
    what: &str,
    pid: u32,
    sounds: &[&str],
    mut f: impl FnMut(&[u8]) -> Option<T>,
) -> T {
    let deadline = std::time::Instant::now() + 2 * TIMEOUT;
    let mut input = tokio::time::interval(Duration::from_millis(50));
    let mut tick = 0;
    loop {
        assert!(std::time::Instant::now() < deadline, "timed out: {what}");
        let packet = tokio::select! {
            biased;
            _ = input.tick() => {
                tick += 1;
                let input = AuthInput {
                    pitch: 0.0,
                    yaw: 0.0,
                    position: *eye,
                    head_yaw: 0.0,
                    move_vector: [0.0; 2],
                    flags: 1 << input_flag::VERTICAL_COLLISION,
                    tick,
                    delta: [0.0; 3],
                };
                let input = client::auth_input(&input, Version::oldest());
                c.send(id::PLAYER_AUTH_INPUT, &input).await.unwrap();
                continue;
            }
            packet = c.next(TIMEOUT) => packet,
        };
        let (p, body) = packet.unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(p != id::DISCONNECT, "{what}: disconnected");
        if p == id::PLAY_SOUND {
            for name in sounds {
                let doubled = body.windows(name.len()).any(|w| w == name.as_bytes());
                assert!(!doubled, "{what}: {name} is heard twice");
            }
        }
        if p == pid
            && let Some(found) = f(&body)
        {
            return found;
        }
    }
}

/// Waits until the warden pose flags of an entity are `pose` and returns its runtime id.
async fn pose(c: &mut (Client, [f32; 3]), what: &str, pose: i64) -> u64 {
    let sounds = [
        "mob.warden.emerge",
        "mob.warden.sniff",
        "mob.warden.roar",
        "mob.warden.dig",
        "mob.warden.clicking",
    ];
    watch(c, what, &sounds, |body| {
        // `FLAGS_TWO` (key 92) of type long (7, written twice): a zigzag VarInt.
        let at = body.windows(3).position(|w| w == [92, 7, 7])?;
        let zigzag = varint(&body[at + 3..]);
        let flags = (zigzag >> 1).cast_signed() ^ -(zigzag & 1).cast_signed();
        (flags & (ROARING | EMERGING | SNIFFING | DIGGING) == pose).then(|| varint(body))
    })
    .await
}

const UNROLLED: u8 = 0;
const ROLLED_UP: u8 = 1;
const PEEKING: u8 = 2;
const UNROLLING: u8 = 4;

/// Waits for the next `armadillo_state` property, which must be `state`.
async fn armadillo(c: &mut (Client, [f32; 3]), what: &str, state: u8) {
    let sounds = [
        "mob.armadillo.roll",
        "mob.armadillo.land",
        "mob.armadillo.peek",
        "mob.armadillo.unroll",
    ];
    let shown = watch(c, what, &sounds, |body| {
        let id = body.iter().position(|b| b & 0x80 == 0)? + 1;
        // No metadata, one int property (index 0, a zigzag `VarInt`), no floats, tick 0.
        match body.get(id..)? {
            [0, 1, 0, value, 0, 0] => Some(value / 2),
            _ => None,
        }
    })
    .await;
    assert_eq!(shown, state, "{what}");
}

/// A warden emerges, sniffs, roars and digs; a player who joins in the middle of a pose sees
/// it and its end.
#[test]
fn a_warden_shows_its_poses() {
    let dir = test_dir("warden", Version::oldest());
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = join(bedrock_addr, "2535400000000005", "Watcher").await;
        handle.console("gamemode survival .Watcher".into());
        handle.console("effect give .Watcher minecraft:resistance infinite 4".into());
        handle.console(
            "execute at .Watcher run summon minecraft:warden ~4 ~ ~ {Brain:{memories:{\
             \"minecraft:is_emerging\":{value:{},ttl:134L},\
             \"minecraft:dig_cooldown\":{value:{},ttl:12000L}}}}"
                .into(),
        );
        pose(&mut c, "emerging", EMERGING).await;
        // Time for another player to join before it ends.
        handle.console("tick rate 5".into());
        let late = async {
            let mut late = join(bedrock_addr, "2535400000000006", "Late").await;
            pose(&mut late, "emerging, seen late", EMERGING).await;
            handle.console("tick rate 20".into());
            pose(&mut late, "emerged, seen late", 0).await;
        };
        tokio::join!(pose(&mut c, "emerged", 0), late);
        pose(&mut c, "sniffing", SNIFFING).await;
        pose(&mut c, "sniffed", 0).await;
        handle.console(
            "execute as @e[type=minecraft:warden] run damage @s 1 minecraft:player_attack \
             by .Watcher"
                .into(),
        );
        pose(&mut c, "roaring", ROARING).await;
        pose(&mut c, "roared", 0).await;
        handle.console("kill @e[type=minecraft:warden]".into());
        // Without a dig cooldown it digs at once and is gone afterwards.
        handle.console("gamemode creative .Watcher".into());
        handle.console(
            "execute at .Watcher run summon minecraft:warden ~4 ~ ~ {Brain:{memories:{}}}".into(),
        );
        let warden = pose(&mut c, "digging", DIGGING).await;
        // The unique id: the same number as a zigzag `VarInt`.
        until(&mut c.0, "gone", id::REMOVE_ACTOR, |b| {
            varint(b) == warden * 2
        })
        .await;
    });

    handle.stop();
    thread.join().unwrap();
}

/// An armadillo rolls up, peeks out and unrolls; a player who joins while it is rolled up sees
/// it rolled up.
#[test]
fn an_armadillo_rolls_up() {
    let dir = test_dir("armadillo", Version::oldest());
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = join(bedrock_addr, "2535400000000007", "Watcher").await;
        // Rolls up for a danger it remembers for `ttl` ticks.
        let summon = |ttl: u32| {
            handle.console(format!(
                "execute at .Watcher run summon minecraft:armadillo ~3 ~ ~ {{Brain:{{memories:{{\
                 \"minecraft:danger_detected_recently\":{{value:1b,ttl:{ttl}L}}}}}}}}"
            ));
        };
        summon(12_000);
        armadillo(&mut c, "rolls up", ROLLED_UP).await;
        let late = async {
            let mut late = join(bedrock_addr, "2535400000000008", "Late").await;
            armadillo(&mut late, "seen late", ROLLED_UP).await;
        };
        let peek = async {
            armadillo(&mut c, "peeks out", PEEKING).await;
            armadillo(&mut c, "peeked", ROLLED_UP).await;
        };
        tokio::join!(peek, late);
        handle.console("kill @e[type=minecraft:armadillo]".into());
        summon(100);
        armadillo(&mut c, "rolls up again", ROLLED_UP).await;
        armadillo(&mut c, "unrolls", UNROLLING).await;
        armadillo(&mut c, "unrolled", UNROLLED).await;
    });

    handle.stop();
    thread.join().unwrap();
}

/// A camel sits down and stands up, also for a player who joins while it sits.
#[test]
fn a_camel_sits() {
    let dir = test_dir("camel", Version::oldest());
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let sits = |body: &[u8]| {
        let at = body.windows(3).position(|w| w == [0, 7, 7])?;
        Some((varint(&body[at + 3..]) >> 1) & (1 << 24) != 0)
    };
    runtime.block_on(async {
        let mut c = join(bedrock_addr, "2535400000000011", "Watcher").await;
        let pose = |tick: i32| {
            handle.console(format!(
                "data merge entity @e[type=minecraft:camel,limit=1] {{LastPoseTick:{tick}L}}"
            ));
        };
        handle.console("execute at .Watcher run summon minecraft:camel ~3 ~ ~ {NoAI:1b}".into());
        let (_, camel) = added(&mut c, "minecraft:camel").await;
        pose(-1);
        watch(&mut c, "sits", &["mob.camel.sit"], |body| {
            (varint(body) == camel && sits(body)?).then_some(())
        })
        .await;
        let mut late = join(bedrock_addr, "2535400000000012", "Late").await;
        let mob = "minecraft:camel";
        let (camel, seen) = watch_for(&mut late, "seen late", id::ADD_ACTOR, &[], |body| {
            let name = body.windows(mob.len()).position(|w| w == mob.as_bytes())?;
            let unique = body.iter().position(|b| b & 0x80 == 0)? + 1;
            Some((varint(&body[unique..]), sits(&body[name + mob.len()..])))
        })
        .await;
        assert_eq!(seen, Some(true), "seen late");
        pose(1);
        watch(&mut late, "stands up", &["mob.camel.stand"], |body| {
            (varint(body) == camel && !sits(body)?).then_some(())
        })
        .await;
    });

    handle.stop();
    thread.join().unwrap();
}

/// The size, `VARIANT` and baby flag in the entity data of a packet.
fn look(body: &[u8]) -> (Option<f32>, Option<u64>, bool) {
    // The key, then the type twice.
    let entry = |head: [u8; 3]| {
        let at = body.windows(3).position(|w| w == head)?;
        body.get(at + 3..)
    };
    let scale = entry([38, 3, 3]).and_then(|b| b.first_chunk::<4>());
    let flags = entry([0, 7, 7]).map_or(0, varint) >> 1;
    (
        scale.map(|b| f32::from_le_bytes(*b)),
        entry([2, 2, 2]).map(|b| varint(b) >> 1),
        flags & (1 << 11) != 0,
    )
}

/// Waits for the `add_entity` of a mob: its look and runtime id.
async fn added(c: &mut (Client, [f32; 3]), mob: &str) -> ((Option<f32>, Option<u64>, bool), u64) {
    watch_for(c, mob, id::ADD_ACTOR, &[], |body| {
        let name = body.windows(mob.len()).position(|w| w == mob.as_bytes())?;
        let unique = body.iter().position(|b| b & 0x80 == 0)? + 1;
        // After the name: position, motion, rotations.
        Some((look(&body[name + mob.len()..]), varint(&body[unique..])))
    })
    .await
}

/// Mobs arrive with their variant and size, also for players who join later, and follow changes.
#[test]
fn mobs_arrive_with_their_look() {
    let dir = test_dir("looks", Version::oldest());
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = join(bedrock_addr, "2535400000000009", "Watcher").await;
        let mobs = [
            ("fox", "Type:\"snow\"", (Some(1.0), Some(1), false)),
            ("fox", "Type:\"red\"", (Some(1.0), Some(0), false)),
            // Fed a golden dandelion: it does not grow.
            ("cat", "Age:-1,AgeLocked:1b", (Some(0.4), Some(1), true)),
            ("rabbit", "RabbitType:5", (Some(0.6), Some(5), false)),
            (
                "rabbit",
                "RabbitType:0,Age:-24000",
                (Some(0.4), Some(0), true),
            ),
        ];
        for (mob, nbt, expected) in mobs {
            handle.console(format!(
                "execute at .Watcher run summon minecraft:{mob} ~3 ~ ~ {{NoAI:1b,{nbt}}}"
            ));
            let (shown, _) = added(&mut c, &format!("minecraft:{mob}")).await;
            assert_eq!(shown, expected, "{mob} {nbt}");
            if mob != "cat" {
                handle.console(format!("kill @e[type=minecraft:{mob}]"));
            }
        }
        let mut late = join(bedrock_addr, "2535400000000010", "Late").await;
        let (shown, cat) = added(&mut late, "minecraft:cat").await;
        assert_eq!(shown, (Some(0.4), Some(1), true), "seen late");
        handle.console("data merge entity @e[type=minecraft:cat,limit=1] {Age:0}".into());
        let grown = watch(&mut late, "grown", &[], |body| {
            (varint(body) == cat && look(body).0.is_some()).then(|| look(body))
        })
        .await;
        assert_eq!(grown, (Some(0.8), Some(1), false));
        handle.console(
            "execute as @e[type=minecraft:cat] run attribute @s minecraft:scale base set 2".into(),
        );
        let large = watch(&mut late, "scaled", &[], |body| {
            (varint(body) == cat).then(|| look(body).0).flatten()
        })
        .await;
        assert_eq!(large, 1.6);
    });

    handle.stop();
    thread.join().unwrap();
}

/// Bedrock repeats a use in the air while the button is held. A crossbow held through its loading
/// loads once and fires only with a new click; a shield clicked in the air does not stay raised.
#[test]
fn a_held_button_is_one_use() {
    let version = Version::oldest();
    let dir = test_dir("use", version);
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (mut c, eye) = join(bedrock_addr, "2535400000000009", "Archer").await;
        let input = AuthInput {
            pitch: 0.0,
            yaw: 0.0,
            position: eye,
            head_yaw: 0.0,
            move_vector: [0.0; 2],
            flags: 1 << input_flag::VERTICAL_COLLISION,
            tick: 1,
            delta: [0.0; 3],
        };
        c.send(id::PLAYER_AUTH_INPUT, &client::auth_input(&input, version))
            .await
            .unwrap();
        for command in [
            "gamemode creative .Archer",
            "item replace entity .Archer hotbar.0 with crossbow",
            "item replace entity .Archer hotbar.1 with shield",
        ] {
            handle.console(command.into());
        }
        until(&mut c, "shield given", id::INVENTORY_SLOT, |b| {
            b.get(..2) == Some(&[0, 1])
        })
        .await;
        let send = async |c: &mut Client, repeat, loaded| {
            let click = client::use_item(version, 0, repeat, loaded);
            c.send(id::INVENTORY_TRANSACTION, &click).await.unwrap();
        };
        send(&mut c, false, false).await;
        send(&mut c, true, false).await;
        until(&mut c, "crossbow loaded", id::ACTOR_EVENT, |b| {
            b.get(1) == Some(&74)
        })
        .await;
        until(&mut c, "loaded crossbow", id::INVENTORY_SLOT, |b| {
            b.get(..2) == Some(&[0, 0])
        })
        .await;
        // The client has not heard of it yet: the click would fire it.
        send(&mut c, true, false).await;
        let shot = |b: &[u8]| b.windows(15).any(|w| w == b"minecraft:arrow");
        loop {
            let (p, b) = c.next(TIMEOUT).await.unwrap();
            assert!(p != id::ADD_ACTOR || !shot(&b), "fired while loading");
            if p == id::INVENTORY_SLOT && b.get(..2) == Some(&[0, 0]) {
                break;
            }
        }
        send(&mut c, false, true).await;
        until(&mut c, "arrow fired", id::ADD_ACTOR, shot).await;

        let click = client::use_item(version, 1, false, false);
        c.send(id::INVENTORY_TRANSACTION, &click).await.unwrap();
        let end = std::time::Instant::now() + Duration::from_millis(500);
        while let Ok((p, body)) = c
            .next(end.saturating_duration_since(std::time::Instant::now()))
            .await
        {
            if p == id::SET_ACTOR_DATA
                && let Some(at) = body.windows(3).position(|w| w == [92, 7, 7])
            {
                let flags = varint(&body[at + 3..]) >> 1;
                assert_eq!(flags & (1 << (72 - 64)), 0, "the shield stays raised");
            }
        }
    });

    handle.stop();
    thread.join().unwrap();
}

/// Waits for the next fuse in entity data.
async fn fuse(c: &mut (Client, [f32; 3]), what: &str) -> i64 {
    watch(c, what, &["random.fuse"], |body| {
        // Key 55 of type int (2, written twice): a zigzag `VarInt`.
        let at = body.windows(3).position(|w| w == [55, 2, 2])?;
        let zigzag = varint(&body[at + 3..]);
        Some((zigzag >> 1).cast_signed() ^ -(zigzag & 1).cast_signed())
    })
    .await
}

/// The fuse of a lit sulfur cube counts down, also for a player who joins while it burns, and
/// ends when the cube is put out.
#[test]
fn a_lit_sulfur_cube_flashes() {
    let dir = test_dir("sulfur-cube", Version::oldest());
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let bedrock_addr = server.bedrock_addr().expect("Bedrock frontend runs");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut c = join(bedrock_addr, "2535400000000009", "Watcher").await;
        let summon = |fuse: u32| {
            handle.console(format!(
                "execute at .Watcher run summon minecraft:sulfur_cube ~3 ~ ~ \
                 {{Size:1,NoAI:1b,fuse:{fuse},equipment:{{body:{{id:\"minecraft:tnt\"}}}}}}"
            ));
        };
        summon(22);
        assert_eq!(fuse(&mut c, "lit").await, 22);
        // Java sends the data of a new entity again with its first update.
        let mut left = 22;
        while left > 0 {
            let next = fuse(&mut c, "burns").await;
            assert!(
                (0..left).contains(&next) || next == 22 && left == 22,
                "{next} after {left}"
            );
            left = next;
        }
        handle.console("kill @e[type=minecraft:sulfur_cube]".into());

        summon(100_000);
        assert_eq!(fuse(&mut c, "lit for long").await, 100_000);
        let late = async {
            let mut late = join(bedrock_addr, "2535400000000010", "Late").await;
            let first = fuse(&mut late, "seen late").await;
            while fuse(&mut late, "burns, seen late").await >= first {}
        };
        let burning = async {
            for _ in 0..3 {
                assert!(fuse(&mut c, "burns for long").await > 0);
            }
        };
        tokio::join!(burning, late);
        handle.console("data merge entity @e[type=minecraft:sulfur_cube,limit=1] {fuse:-1}".into());
        while fuse(&mut c, "put out").await >= 0 {}
    });

    handle.stop();
    thread.join().unwrap();
}
