use super::*;
use crate::player_list::{PlayerList, Uuid as PlayerUuid};
use hybrid_abi::Uuid as AbiUuid;
use hybrid_plugin_host::GlobalWorlds as _;
use hybrid_plugin_host::api::PlayersWrite as _;
use hybrid_protocol::Packet;
use hybrid_protocol::packets::play::clientbound::{AddEntity, PlayerInfoRemove, RemoveEntities};

/// What a client gets.
#[derive(Default)]
struct Client(Mutex<Vec<Vec<u8>>>);

impl hybrid_game::player::PacketSink for Client {
    fn send_body(&self, body: Vec<u8>) -> bool {
        self.0.lock().unwrap().push(body);
        true
    }
    fn send_shared(&self, packet: &Arc<hybrid_protocol::SharedPacket>) -> bool {
        self.send_body(packet.body().to_vec())
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

impl Client {
    /// The ids of the packets since the last call that name `uuid` (its spawn, its tab list
    /// entry, its waypoint) or remove entities.
    fn about(&self, uuid: u128) -> Vec<i32> {
        let wire = uuid.to_be_bytes();
        let packets = std::mem::take(&mut *self.0.lock().unwrap());
        (packets.iter())
            .filter_map(|body| {
                Some((
                    hybrid_protocol::codec::Reader::new(body).varint().ok()?,
                    body,
                ))
            })
            .filter(|(id, body)| {
                *id == RemoveEntities::ID || body.windows(wire.len()).any(|w| w == wire)
            })
            .map(|(id, _)| id)
            .collect()
    }
}

const VIEWER: u128 = 0x1111_2222_3333_4444_5555_6666_7777_0001;
const HIDDEN: u128 = 0x1111_2222_3333_4444_5555_6666_7777_0002;

/// `hideEntity` (or `showEntity`) of `entity` for the viewer, by a plugin that has the world.
fn hide(server: &mut Server, entity: u128, hidden: bool) {
    let frame = Arc::clone(&server.frame);
    let mut worlds = lent::LentWorlds::new(server);
    worlds.lend();
    let mut world = crate::plugins::PluginWorld(worlds.world(0).unwrap(), &*frame);
    let (viewer, entity) = (AbiUuid::from_u128(VIEWER), AbiUuid::from_u128(entity));
    world.set_entity_hidden(viewer, entity, hidden).unwrap();
}

fn steps(server: &mut Server, n: u32) {
    for _ in 0..n {
        server.step_once();
    }
}

/// Ticks until the client has the entity `uuid`: the chunks of a player that just joined load
/// in their own time, and the tracker looks again only when the player or the entity moved to
/// another chunk. The packets about it so far.
fn step_until_seen(server: &mut Server, client: &Client, uuid: u128) -> Vec<i32> {
    let deadline = Instant::now() + WAIT;
    let mut seen = client.about(uuid);
    while !seen.contains(&AddEntity::ID) {
        assert!(Instant::now() < deadline, "never seen: {seen:?}");
        let mut worlds = lent::LentWorlds::new(server);
        worlds.lend();
        let entities = worlds.world(0).unwrap().entities_mut();
        let viewer = entities.player_by_uuid(VIEWER).unwrap();
        let viewer = entities.player_mut(viewer).unwrap();
        viewer.connection.movement.chunk_move = true;
        drop(worlds);
        steps(server, 1);
        seen.extend(client.about(uuid));
    }
    seen
}

fn players(server: &Server) -> &PlayerList {
    &server.global.roster.players
}

fn names(server: &Server) -> Vec<String> {
    let seen = players(server).visible_to(PlayerUuid(VIEWER));
    seen.into_iter().map(|p| p.name).collect()
}

/// A hidden player leaves the client at once, first the entity, then the tab list entry, and
/// nothing names it any more: no movement, no waypoint, no entry in `/list` or the suggested
/// names. Shown again it all comes back.
#[test]
fn a_hidden_player_is_gone_everywhere() {
    let (dir, mut server) = start("hidden-player", "");
    let client = Arc::new(Client::default());
    let _viewer = server.join_unread("Viewer", VIEWER, Some(Arc::clone(&client) as _), 2);
    server.step_until_held(WorldId(0), VIEWER);
    let _hidden = server.join_unread("Vanished", HIDDEN, None, 2);
    server.step_until_held(WorldId(0), HIDDEN);
    let seen = step_until_seen(&mut server, &client, HIDDEN);
    assert!(seen.len() >= 3, "entry, spawn and waypoint: {seen:?}");
    steps(&mut server, 2);
    client.about(HIDDEN);
    assert_eq!(names(&server), ["Viewer", "Vanished"]);

    hide(&mut server, HIDDEN, true);
    assert_eq!(
        client.about(HIDDEN),
        [RemoveEntities::ID, PlayerInfoRemove::ID]
    );
    // Again: nothing more to remove.
    hide(&mut server, HIDDEN, true);
    assert_eq!(client.about(HIDDEN), [0; 0]);
    assert_eq!(names(&server), ["Viewer"]);
    steps(&mut server, 1);
    // The waypoint goes with the tick's update; its packet names the player once.
    assert_eq!(client.about(HIDDEN).len(), 1);
    server.run_console_command("tp Vanished 5.5 -60 5.5");
    server.run_console_command("gamemode creative Vanished");
    steps(&mut server, 3);
    assert_eq!(client.about(HIDDEN), [0; 0]);

    hide(&mut server, HIDDEN, false);
    steps(&mut server, 2);
    assert!(client.about(HIDDEN).len() >= 3);
    assert_eq!(names(&server), ["Viewer", "Vanished"]);
    // Hidden and shown in one go, the client gets it anew (how plugins refresh a player).
    hide(&mut server, HIDDEN, true);
    hide(&mut server, HIDDEN, false);
    steps(&mut server, 1);
    let seen = client.about(HIDDEN);
    assert_eq!(seen[..2], [RemoveEntities::ID, PlayerInfoRemove::ID]);
    assert!(seen.len() >= 4, "{seen:?}");
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// The first `hideEntity` of a tick counts for what enters in the same tick.
#[test]
fn a_mob_hidden_as_it_enters_never_shows() {
    let (dir, mut server) = start("hidden-mob", "");
    let client = Arc::new(Client::default());
    let _viewer = server.join_unread("Viewer", VIEWER, Some(Arc::clone(&client) as _), 2);
    server.step_until_held(WorldId(0), VIEWER);
    let summon = |uuid: u128| {
        let [a, b, c, d]: [i32; 4] = std::array::from_fn(|i| {
            let wire = uuid.to_be_bytes();
            i32::from_be_bytes(wire[i * 4..][..4].try_into().unwrap())
        });
        format!("execute at Viewer run summon zombie ~ ~ ~ {{NoAI:1b,UUID:[I;{a},{b},{c},{d}]}}")
    };
    // One that shows, to know that the check sees it.
    server.run_console_command(&summon(HIDDEN));
    step_until_seen(&mut server, &client, HIDDEN);
    let mob = HIDDEN + 1;
    // The entity phase has not run since: the tracker has not paired it yet.
    hide(&mut server, mob, true);
    server.run_console_command(&summon(mob));
    steps(&mut server, 3);
    assert_eq!(client.about(mob), [0; 0]);
    // The hide goes with the mob (Paper's `onEntityRemove`).
    server.run_console_command("kill @e[type=zombie]");
    steps(&mut server, 25);
    let told = |server: &Server| {
        let (_, presence) = players(server).presence(PlayerUuid(VIEWER)).unwrap();
        presence.told(mob)
    };
    assert_eq!(told(&server), None);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A hide ends with the hidden player's session, and its tab list entry goes to nobody before
/// its join listeners ran.
#[test]
fn a_hide_ends_with_the_session_and_an_entry_waits_for_the_join() {
    let (dir, mut server) = start("hidden-session", "");
    let client = Arc::new(Client::default());
    let _viewer = server.join_unread("Viewer", VIEWER, Some(Arc::clone(&client) as _), 2);
    server.step_until_held(WorldId(0), VIEWER);
    let _hidden = server.join_unread("Vanished", HIDDEN, None, 2);
    server.step_until_held(WorldId(0), HIDDEN);
    hide(&mut server, HIDDEN, true);

    let list = PlayerList::new(5);
    for mut entry in players(&server).snapshot() {
        entry.listed = entry.uuid.0 == VIEWER;
        assert!(list.add(entry));
    }
    let (_, presence) = list.presence(PlayerUuid(VIEWER)).unwrap();
    presence.forget_told(HIDDEN);
    client.about(HIDDEN);
    let update = |list: &PlayerList| {
        let entries = list.info_entries();
        list.broadcast_info(&hybrid_game::player::player_info_add(&entries), None);
        client.about(HIDDEN).len()
    };
    assert_eq!(update(&list), 0, "its join listeners have not run");
    assert_eq!(list.list(PlayerUuid(VIEWER)).len(), 1);
    // Hidden meanwhile: neither an entry nor its removal.
    list.change_sight(HIDDEN, |_| {
        assert!(presence.tell(HIDDEN, None, Some(false)))
    })
    .send();
    assert_eq!(list.list(PlayerUuid(HIDDEN)).len(), 2);
    assert_eq!(update(&list), 0);
    assert!(
        list.listed_at(PlayerUuid(HIDDEN))
            .contains(&PlayerUuid(HIDDEN))
    );
    assert!(
        !list
            .listed_at(PlayerUuid(HIDDEN))
            .contains(&PlayerUuid(VIEWER))
    );

    // Gone, it is forgotten: back again, the viewer sees it.
    let gone = list.remove(PlayerUuid(HIDDEN)).unwrap();
    assert_eq!(presence.told(HIDDEN), None);
    assert!(list.add(gone));
    assert_eq!(update(&list), 1);
    // Hidden by default, only those told to see it do.
    let (_, own) = list.presence(PlayerUuid(HIDDEN)).unwrap();
    own.set_hidden_by_default(true);
    assert_eq!(list.visible_to(PlayerUuid(VIEWER)).len(), 1);
    assert_eq!(list.visible_to(PlayerUuid(HIDDEN)).len(), 2);
    assert!(presence.tell(HIDDEN, None, Some(true)));
    assert_eq!(list.visible_to(PlayerUuid(VIEWER)).len(), 2);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
