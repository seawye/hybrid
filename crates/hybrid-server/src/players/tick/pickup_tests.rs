use std::sync::{Arc, Mutex};

use hybrid_base::{ChunkPos, Vec3};
use hybrid_config::{Profile, RuleSet, WorldRules};
use hybrid_data::item::ids::OAK_LOG;
use hybrid_game::block::Behaviours;
use hybrid_game::hooks::{Event, EventKind, HookWorld};
use hybrid_game::item_entity::ItemData;
use hybrid_game::level::LevelSettings;
use hybrid_game::player::PacketSink;
use hybrid_game::stats::{Stat, StatType};
use hybrid_protocol::frame::encode_body;
use hybrid_world::entity::{NetworkId, NetworkIds, Rotation};
use hybrid_world::tracking::{
    ChunkTracker, EntityTracker, EntityUpdate, TrackerInput, TrackerOutput, TrackerSettings,
    Viewer, inline_fork,
};

use super::*;

#[derive(Default)]
struct Recorder(Mutex<Vec<Vec<u8>>>);

impl PacketSink for Recorder {
    fn send_body(&self, body: Vec<u8>) -> bool {
        self.0.lock().unwrap().push(body);
        true
    }
    fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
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

#[derive(Default)]
struct PickupHooks {
    cancel: std::sync::atomic::AtomicBool,
    slots: Mutex<Vec<i64>>,
}

impl GameHooks for PickupHooks {
    fn wants(&self, kind: EventKind) -> bool {
        matches!(
            kind,
            EventKind::EntityPickupItem | EventKind::InventorySlotChange
        )
    }
    fn event(&self, _: HookWorld<'_>, event: &mut Event) {
        if event.kind == EventKind::EntityPickupItem {
            assert_eq!(event.value, 5);
            event.cancelled = self.cancel.load(std::sync::atomic::Ordering::Relaxed);
        } else {
            self.slots.lock().unwrap().push(event.value);
        }
    }
}

fn packet(item_id: i32, player_id: i32, amount: i32) -> Vec<u8> {
    encode_body(&TakeItemEntity {
        item_id,
        player_id,
        amount,
    })
}

fn collect(level: &mut Level, hooks: Option<&(dyn GameHooks + Send)>) {
    let mut players = level.entities.lend_players();
    let mut lists = TickLists::default();
    let ids: Vec<EntityId> = players.iter().map(|(id, _)| id).collect();
    for (row, id) in (0..).zip(ids) {
        let entity = level.entities.store.get(id).unwrap();
        let (uuid, reach) = (entity.uuid(), entity.aabb());
        pick_up_items(
            hooks,
            level,
            (&mut players, row),
            (id, uuid),
            &reach,
            &mut lists,
        );
    }
    level.entities.restore_players(players);
    for take in lists.taken {
        take.deliver(level);
    }
}

fn track(tracker: &mut ChunkTracker, level: &mut Level, viewers: &[Viewer]) -> TrackerOutput {
    let (view, seen) = level.entities.tracking_parts();
    let input = TrackerInput {
        entities: view.store,
        viewers,
        chunk_pending: &|_, _| false,
        moved_viewers: &[],
        shown: &|_, _| None,
        update_scale: 1,
        threads: 1,
        fork: &inline_fork,
    };
    let mut out = TrackerOutput::default();
    tracker.update(&input, seen, &mut out);
    tracker.send_changes(&input, seen, &mut out);
    out
}

#[test]
fn partial_pickup_reports_each_share_to_both_players() {
    for profile in Profile::ALL {
        check_pickup(profile);
    }
}

fn check_pickup(profile: Profile) {
    let report = matches!(profile, Profile::Balanced | Profile::Performance);
    let rules = WorldRules::for_profile(profile);
    let mut settings = LevelSettings::default();
    let max_chained = settings.max_chained_neighbor_updates;
    crate::world_setup::apply_simulation_rules(&mut settings, &rules, max_chained);
    let mut level = Level::new(
        crate::anti_xray::tests::flat_chunks(),
        settings,
        Arc::new(Behaviours::vanilla()),
        Arc::new(NetworkIds::new()),
        0,
    );
    let sinks = [Arc::new(Recorder::default()), Arc::new(Recorder::default())];
    let pos = Vec3::new(0.5, -60.0, 0.5);
    let logs = |count| ItemStack::new(OAK_LOG.0, count);
    let [a, b] = [0_u8, 1].map(|i| {
        let mut player = PlayerData::placeholder();
        player.connection.sink = sinks[usize::from(i)].clone();
        player.inventory.items.fill(logs(64));
        level.entities.spawn_player_as(
            NetworkId(i32::from(i) + 1),
            u128::from(i) + 1,
            pos,
            Rotation::default(),
            player,
        )
    });
    let viewers = [a, b].map(|entity| Viewer {
        entity,
        view_center: ChunkPos::new(0, 0),
        view_distance: 4,
        sent_radius: 4,
    });
    let mut tracker = ChunkTracker::new(TrackerSettings::new(4, 100, &rules.tracking));
    let spawn = |level: &mut Level, net| {
        level.entities.spawn_item(
            NetworkId(net),
            99,
            pos,
            Vec3::ZERO,
            0.0,
            ItemData::new(logs(6), 0, None, 0),
        )
    };
    let stat = Stat::of(StatType::PickedUp, OAK_LOG.0);
    let first = spawn(&mut level, 3);
    track(&mut tracker, &mut level, &viewers);
    level.entities.store.clear_changes();
    level
        .entities
        .store
        .get_mut(first)
        .unwrap()
        .set_flags(EntityFlags::DATA_DIRTY, false);
    let player = level.entities.player_mut(a).unwrap();
    player.inventory.items[0] = logs(59);
    player.advancements.check_inventory(&player.inventory, None);
    let hooks = Arc::new(PickupHooks {
        cancel: true.into(),
        ..PickupHooks::default()
    });
    // The inventory listener takes the level's hooks.
    level.set_hooks(hooks.clone());
    collect(&mut level, Some(&*hooks));
    assert!(hooks.slots.lock().unwrap().is_empty());
    assert_eq!(*level.entities.item(first).unwrap().stack, logs(6));
    assert_eq!(
        level.entities.player(a).unwrap().inventory.items[0],
        logs(59)
    );
    assert_eq!(level.entities.player(a).unwrap().stats.get(stat), 0);
    hooks
        .cancel
        .store(false, std::sync::atomic::Ordering::Relaxed);
    collect(&mut level, Some(&*hooks));
    assert_eq!(*hooks.slots.lock().unwrap(), [36]);
    assert_eq!(*level.entities.item(first).unwrap().stack, logs(1));
    assert_eq!(
        level.entities.player(a).unwrap().inventory.items[0],
        logs(64)
    );
    assert_eq!(
        level.entities.player(a).unwrap().stats.get(stat),
        if report { 5 } else { 0 },
        "{profile}"
    );
    assert_eq!(level.entities.player(b).unwrap().stats.get(stat), 0);
    assert_eq!(
        level
            .entities
            .store
            .get(first)
            .unwrap()
            .flags()
            .contains(EntityFlags::DATA_DIRTY),
        report,
        "{profile}"
    );
    let out = track(&mut tracker, &mut level, &viewers);
    let data = out
        .messages()
        .iter()
        .find(|m| m.entity == first && matches!(m.update, EntityUpdate::Data));
    assert_eq!(data.is_some(), report, "{profile}");
    if let Some(data) = data {
        let recipients = out.viewers_of(data, level.entities.seen_by());
        assert!(recipients.contains(&a) && recipients.contains(&b));
    }
    level.entities.player_mut(b).unwrap().inventory.items[0] = logs(63);
    collect(&mut level, None);
    assert!(level.entities.item(first).is_none());
    assert_eq!(
        level.entities.player(b).unwrap().inventory.items[0],
        logs(64)
    );

    let second = spawn(&mut level, 4);
    track(&mut tracker, &mut level, &viewers);
    for id in [a, b] {
        level.entities.player_mut(id).unwrap().inventory.items[0] = logs(61);
    }
    collect(&mut level, None);
    assert!(level.entities.item(second).is_none());
    for id in [a, b] {
        assert_eq!(
            level.entities.player(id).unwrap().inventory.items[0],
            logs(64)
        );
    }
    assert_eq!(
        level.entities.player(a).unwrap().stats.get(stat),
        if report { 8 } else { 0 },
        "{profile}"
    );
    assert_eq!(level.entities.player(b).unwrap().stats.get(stat), 4);
    let expected = if report {
        vec![
            packet(3, 1, 5),
            packet(3, 2, 1),
            packet(4, 1, 3),
            packet(4, 2, 3),
        ]
    } else {
        vec![packet(3, 2, 1), packet(4, 2, 3)]
    };
    for sink in sinks {
        assert_eq!(*sink.0.lock().unwrap(), expected, "{profile}");
    }
}

/// A pickup handler that removes the item: as Paper's `playerTouch`, the pickup goes on with
/// the removed item's stack, so the player holds it exactly once and nothing is lost; a
/// handler that also gives the stack itself adds a second one, as on Paper.
#[test]
fn pickup_handler_that_removes_the_item_still_gets_its_stack() {
    struct Remove {
        give: bool,
        amount: Option<i32>,
    }
    impl GameHooks for Remove {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityPickupItem
        }
        fn event_entities(&self, _: Option<&Level>, entities: &mut Entities, event: &mut Event) {
            let item = entities.store.by_uuid(event.other).unwrap();
            if let Some(amount) = self.amount {
                entities.item_mut(item).unwrap().stack.count = amount;
            }
            let stack = entities.item(item).unwrap().stack.clone();
            assert!(entities.remove_by_plugin(item));
            if self.give {
                let player = entities.player_by_uuid(event.entity).unwrap();
                entities.player_mut(player).unwrap().inventory.items[0] = stack;
            }
        }
    }
    // A handler that changes the amount before it removes the item: the player gets that.
    for (give, amount, expected) in [(false, None, 6), (true, None, 12), (false, Some(4), 4)] {
        let hooks: Arc<dyn GameHooks + Send> = Arc::new(Remove { give, amount });
        check_removed_pickup(&hooks, expected);
    }
}

/// Paper's `playerTouch` discards the item a pickup handler removed once more when it took
/// it all: a second `EntityRemoveEvent`, of the cause `PICKUP`, after the plugin's.
#[test]
fn an_item_a_pickup_handler_removed_is_removed_again_by_the_pickup() {
    #[derive(Default)]
    struct Causes(Mutex<Vec<u32>>);
    impl GameHooks for Causes {
        fn wants(&self, kind: EventKind) -> bool {
            matches!(
                kind,
                EventKind::EntityPickupItem | EventKind::EntityWorldChange
            )
        }
        fn event(&self, _: HookWorld<'_>, event: &mut Event) {
            if event.kind == EventKind::EntityWorldChange {
                self.0.lock().unwrap().push(event.cause);
            }
        }
        fn event_entities(&self, _: Option<&Level>, entities: &mut Entities, event: &mut Event) {
            if event.kind == EventKind::EntityPickupItem {
                let item = entities.store.by_uuid(event.other).unwrap();
                assert!(entities.remove_by_plugin(item));
            } else {
                self.event(HookWorld::entities(entities), event);
            }
        }
    }
    use hybrid_game::gameplay_actions::remove_cause::{PICKUP, PLUGIN};
    let hooks = Arc::new(Causes::default());
    let lent: Arc<dyn GameHooks + Send> = hooks.clone();
    let (level, _) = removed_pickup(&lent);
    assert_eq!(level.entities.store.len(), 1);
    assert_eq!(*hooks.0.lock().unwrap(), [PLUGIN, PICKUP]);
}

fn check_removed_pickup(hooks: &Arc<dyn GameHooks + Send>, expected: i32) {
    let (level, player) = removed_pickup(hooks);
    let player = level.entities.player(player).unwrap();
    let held: i32 = player.inventory.items.iter().map(|s| s.count).sum();
    let logs = |count| ItemStack::new(OAK_LOG.0, count);
    assert_eq!(
        (player.inventory.items[0].clone(), held),
        (logs(expected), expected)
    );
    let stat = Stat::of(StatType::PickedUp, OAK_LOG.0);
    assert_eq!(player.stats.get(stat), expected.min(6));
    assert_eq!(level.entities.store.len(), 1, "only the player is left");
}

/// A player and an item of six logs at the same place in a level with `hooks`, the player's
/// items collected once: the level and the player.
fn removed_pickup(hooks: &Arc<dyn GameHooks + Send>) -> (Level, EntityId) {
    let mut level = Level::new(
        crate::anti_xray::tests::flat_chunks(),
        LevelSettings::default(),
        Arc::new(Behaviours::vanilla()),
        Arc::new(NetworkIds::new()),
        0,
    );
    let pos = Vec3::new(0.5, -60.0, 0.5);
    let logs = |count| ItemStack::new(OAK_LOG.0, count);
    let player = level.entities.spawn_player_as(
        NetworkId(1),
        1,
        pos,
        Rotation::default(),
        PlayerData::placeholder(),
    );
    let item = level.entities.spawn_item(
        NetworkId(2),
        99,
        pos,
        Vec3::ZERO,
        0.0,
        ItemData::new(logs(6), 0, None, 0),
    );
    level.set_hooks(Arc::clone(hooks));
    collect(&mut level, Some(&**hooks));
    assert!(level.entities.item(item).is_none());
    (level, player)
}
