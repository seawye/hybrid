use super::*;
use hybrid_plugin_host::{FakePlayer, GlobalWorlds};

/// `hybrid.fakeplayers`: a placed player is online and in its world when the call returns
/// (Paper's `placeNewPlayer`), a second one with its UUID is refused, a client that logs in with
/// its UUID kicks it (the duplicate path) and joins after it left and was saved, so the UUID
/// never has two players or two live copies of its data, and `remove` lets one quit at once.
#[test]
fn placed_players_are_online_at_once_and_never_doubled() {
    let (dir, mut server) = start("fake-players", "");
    let services = server.services();
    let mut at = to(&services, WorldId(0));
    at.pos.y = 95.0;
    let uuid = 0xfa_4e;
    let fake = |name: &str| FakePlayer {
        id: uuid,
        name: name.to_owned(),
        properties: String::new(),
        at,
        view_distance: 2,
    };
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        worlds.place_fake(&fake("Bot")).unwrap();
        assert_eq!(worlds.entity_world(uuid), Some(0));
        assert_eq!(worlds.place_fake(&fake("Bot")), Err(status::DENIED));
    }
    assert!(
        server
            .global
            .roster
            .players
            .contains(crate::player_list::Uuid(uuid))
    );
    assert!(server.holds_player(WorldId(0), uuid));
    server.step_once();
    assert!(
        server.holds_player(WorldId(0), uuid),
        "it stays without a client"
    );

    // `accept_joins` of a client with the same UUID: the older session is kicked first.
    let (sink, _) = server
        .global
        .roster
        .players
        .connection(crate::player_list::Uuid(uuid))
        .unwrap();
    sink.kick(hybrid_protocol::text::Component::text("duplicate"));
    for _ in 0..3 {
        server.step_once();
    }
    assert!(
        !server
            .global
            .roster
            .players
            .contains(crate::player_list::Uuid(uuid))
    );
    assert!(!server.holds_player(WorldId(0), uuid));
    assert!(
        server.player_store.load(uuid).unwrap().is_some(),
        "saved on leaving"
    );
    let _inbound = server.join_unread("Bot", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let count = server
        .global
        .roster
        .players
        .snapshot()
        .iter()
        .filter(|p| p.uuid.0 == uuid)
        .count();
    assert_eq!(count, 1);
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        // The client's player is no placed one.
        assert_eq!(worlds.remove_fake(uuid), Err(status::NOT_FOUND));
        let other = 0xfa_4f;
        worlds
            .place_fake(&FakePlayer {
                id: other,
                ..fake("Bot2")
            })
            .unwrap();
        worlds.remove_fake(other).unwrap();
        assert_eq!(worlds.entity_world(other), None);
    }
    assert!(
        !server
            .global
            .roster
            .players
            .contains(crate::player_list::Uuid(0xfa_4f))
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A placed player's knockback reaches the plugin that holds it (`take_packet`), as on Paper
/// its connection gets the `set_entity_motion` of its own entity; other packets stay dropped.
#[test]
fn placed_players_keep_the_motion_of_their_hits() {
    use hybrid_world::entity::EntityFlags;
    let (dir, mut server) = start("fake-player-motion", "");
    let services = server.services();
    let mut at = to(&services, WorldId(0));
    at.pos.y = 95.0;
    let uuid = 0xfa_50;
    let push = hybrid_base::Vec3::new(-0.4, 0.4, 0.0);
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        worlds
            .place_fake(&FakePlayer {
                id: uuid,
                name: "Bot".to_owned(),
                properties: String::new(),
                at,
                view_distance: 2,
            })
            .unwrap();
        while worlds.take_fake_packet(uuid).unwrap().is_some() {}
        // A hit's knockback (`hurtMarked`), sent by the tracker.
        let entities = worlds.world(0).unwrap().entities_mut();
        let id = entities
            .store
            .ids()
            .find(|&id| entities.store.get(id).is_some_and(|e| e.uuid() == uuid))
            .unwrap();
        let mut e = entities.store.get_mut(id).unwrap();
        e.set_velocity(push);
        e.set_flags(EntityFlags::HURT_MARKED, true);
    }
    server.step_once();
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    let mut pushed = false;
    while let Some(body) = worlds.take_fake_packet(uuid).unwrap() {
        let packet = hybrid_protocol::sets::ClientboundPlay::decode(&body).unwrap();
        let hybrid_protocol::sets::ClientboundPlay::SetEntityMotion(motion) = packet else {
            panic!("only the player's motion is kept: {packet:?}");
        };
        pushed |= (motion.movement.0.x - push.x).abs() < 1.0e-3;
    }
    assert!(pushed, "the hit's motion is kept");
    assert_eq!(worlds.take_fake_packet(0xfa_51), Err(status::NOT_FOUND));
    drop(worlds);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A world's owner places a plugin's player itself (a world's own callbacks, handed worlds):
/// the player list entry reserves the UUID before the saved data is read, so a second world
/// is refused and only one player with one copy of the data exists; a player whose saved data
/// is in another world is left to that world without a trace here.
#[test]
fn worlds_place_their_own_players_once_and_hand_saved_ones_on() {
    let (dir, mut server) = start(
        "fake-players-worlds",
        "[extra-worlds.lobby]\ngenerator = \"flat\"\nseed = \"42\"\n",
    );
    server.step_until_loaded(WorldId(1));
    let services = server.services();
    let mut at = to(&services, WorldId(0));
    at.pos.y = 95.0;
    let mut lobby = to(&services, WorldId(1));
    lobby.pos.y = 5.0;
    let (first, second) = (0xfa_60, 0xfa_61);
    let fake = |id, at| FakePlayer {
        id,
        name: "Bot".to_owned(),
        properties: String::new(),
        at,
        view_distance: 2,
    };
    let placed =
        |r: Result<Option<WorldHandle>, i32>| r.map(|w| w.map(|w| (w.index, w.generation)));
    let count = |server: &Server, uuid: u128| {
        let listed = (server.global.roster.players.snapshot().iter())
            .filter(|p| p.uuid.0 == uuid)
            .count();
        let held = [WorldId(0), WorldId(1)]
            .into_iter()
            .filter(|&w| server.holds_player(w, uuid))
            .count();
        (listed, held)
    };
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let overworld = worlds.world(0).unwrap();
        assert_eq!(
            placed(overworld.place_fake(&fake(first, at), false)),
            Ok(None)
        );
        let other = worlds.world(1).unwrap();
        let again = other.place_fake(&fake(first, lobby), true);
        assert_eq!(placed(again), Err(status::DENIED));
    }
    assert_eq!(count(&server, first), (1, 1));
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let other = worlds.world(1).unwrap();
        assert_eq!(other.remove_fake(first), Err(status::NOT_FOUND));
        worlds.world(0).unwrap().remove_fake(first).unwrap();
        // A new player stays where the plugin puts it and is saved there.
        worlds.place_fake(&fake(second, lobby)).unwrap();
        assert_eq!(worlds.entity_world(second), Some(1));
        worlds.remove_fake(second).unwrap();
    }
    assert_eq!(count(&server, first), (0, 0));
    assert_eq!(count(&server, second), (0, 0));
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let lobby_handle = handle(&services, WorldId(1));
        let overworld = worlds.world(0).unwrap();
        assert_eq!(
            placed(overworld.place_fake(&fake(second, at), false)),
            Ok(Some((lobby_handle.index, lobby_handle.generation)))
        );
    }
    assert_eq!(
        count(&server, second),
        (0, 0),
        "nothing stays of a handed player"
    );
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        worlds.place_fake(&fake(second, at)).unwrap();
        assert_eq!(worlds.entity_world(second), Some(1));
    }
    assert_eq!(count(&server, second), (1, 1));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A plugin's player placed in an event in the middle of its world's step waits in the world's
/// write queue (W) as a draft: a step's level cannot place it, so it joins at the next phase
/// boundary of the same tick, with the whole world. A removal queued behind it lets it quit
/// there after its join: it was online once, is saved once, and its UUID is free again.
#[test]
fn players_placed_in_a_step_join_at_its_next_phase_boundary() {
    use hybrid_plugin_host::api::{Error, Subject, World};
    let (dir, mut server) = start("fake-players-step", "");
    let services = server.services();
    let mut at = to(&services, WorldId(0));
    at.pos.y = 95.0;
    let global = server.global.clone();
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let hooks = crate::plugins::world_hooks(&global, WorldId(0));
        worlds
            .world(0)
            .unwrap()
            .level_mut()
            .set_hooks(Arc::new(hooks));
    }
    let slot = crate::plugins::world_slot(&global, WorldId(0)).expect("a slot");
    let (stays, leaves) = (0xfa_70_u128, 0xfa_71_u128);
    for id in [stays, leaves] {
        let fake = FakePlayer {
            id,
            name: "Bot".to_owned(),
            properties: String::new(),
            at,
            view_distance: 2,
        };
        slot.writes.add_draft(Uuid::from_u128(id));
        slot.writes.push(
            Subject::World(at.world),
            None,
            Vec::new(),
            Box::new(move |w: &mut dyn World| {
                w.place_fake(&fake, false).map(drop).map_err(Error::from)
            }),
        );
    }
    slot.writes.push(
        Subject::Entity(Uuid::from_u128(leaves)),
        None,
        Vec::new(),
        Box::new(move |w: &mut dyn World| w.remove_fake(leaves).map_err(Error::from)),
    );
    let listed = |server: &Server, id: u128| {
        (server.global.roster.players)
            .snapshot()
            .iter()
            .filter(|p| p.uuid.0 == id)
            .count()
    };
    server.step_once();
    assert!(!slot.writes.is_pending(), "applied within the tick");
    assert!(server.holds_player(WorldId(0), stays));
    assert_eq!(listed(&server, stays), 1);
    assert!(!server.holds_player(WorldId(0), leaves));
    assert_eq!(listed(&server, leaves), 0);
    assert!(
        server.player_store.load(leaves).unwrap().is_some(),
        "saved on leaving"
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
