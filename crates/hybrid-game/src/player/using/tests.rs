use super::*;

#[test]
fn bow_power_curve() {
    assert_eq!(bow_power(0), 0.0);
    assert!((bow_power(10) - (0.25 + 1.0) / 3.0).abs() < 1e-6);
    assert!((bow_power(20) - 1.0).abs() < 1e-6);
    assert!((bow_power(100) - 1.0).abs() < 1e-6);
}

/// Fish buckets carry `food` without `consumable`: they are not eaten (#119).
#[test]
fn fish_buckets_are_not_eaten() {
    use hybrid_data::item::ids;
    let data: Option<&GameData> = None;
    for bucket in [
        ids::COD_BUCKET,
        ids::SALMON_BUCKET,
        ids::PUFFERFISH_BUCKET,
        ids::TROPICAL_FISH_BUCKET,
    ] {
        assert!(bucket.info().food.is_some(), "{}", bucket.name());
        assert_eq!(
            use_duration(data, &ItemStack::new(bucket.0, 1)),
            0,
            "{}",
            bucket.name()
        );
    }
    assert_eq!(use_duration(data, &ItemStack::new(ids::COD.0, 1)), 32);
    assert_eq!(
        use_duration(data, &ItemStack::new(ids::DRIED_KELP.0, 1)),
        16
    );
    assert_eq!(
        use_duration(data, &ItemStack::new(ids::HONEY_BOTTLE.0, 1)),
        40
    );
    assert_eq!(use_duration(data, &ItemStack::new(ids::SHIELD.0, 1)), 72000);
}

#[test]
fn living_flags_of_hands() {
    let u = UsingItem {
        hand: Hand::OffHand,
        item: 1,
        ticks: 0,
        duration: 32,
        crossbow: crate::crossbow::UseFlags::default(),
        emptied: false,
    };
    assert_eq!(living_flags(Some(u)), 3);
    assert_eq!(living_flags(None), 0);

    let mut player = crate::player::PlayerData::placeholder();
    let session = player.connection.presence.clone();
    assert_eq!(session.item_use_hand(), None);
    for hand in [Hand::MainHand, Hand::OffHand] {
        player.set_using_item(Some(UsingItem { hand, ..u }));
        assert_eq!(session.item_use_hand(), Some(hand));
        player.set_using_item(None);
        assert_eq!(session.item_use_hand(), None);
    }
    player.set_using_item(Some(u));
    player.restore_after_death(true);
    assert_eq!(session.item_use_hand(), None);
}

#[test]
fn cancelled_crossbow_shot_costs_the_charge() {
    use crate::hooks::{Event, GameHooks, HookWorld};
    use crate::stats::{Stat, StatType};
    use hybrid_data::item::ids;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CancelAt(AtomicUsize);
    impl GameHooks for CancelAt {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityShootBow
        }

        fn event(&self, _: HookWorld<'_>, event: &mut Event) {
            event.cancelled = self.0.fetch_sub(1, Ordering::Relaxed) == 1;
        }
    }

    for (ammo, damage, cancel_at) in [
        (ids::ARROW, 1, 1),
        (ids::ARROW, 1, 2),
        (ids::FIREWORK_ROCKET, 3, 1),
        (ids::FIREWORK_ROCKET, 3, 2),
    ] {
        let mut level = crate::level::tests::flat_level();
        let id =
            crate::block::spawner_tests::add_player(&mut level, Vec3::ZERO, GameMode::Survival);
        let mut bow = ItemStack::new(ids::CROSSBOW.0, 1);
        crate::crossbow::set_charged(&mut bow, &vec![ItemStack::new(ammo.0, 1); 3]);
        level
            .entities
            .player_mut(id)
            .expect("player")
            .inventory
            .set(0, bow.clone());
        let listener = std::sync::Arc::new(CancelAt(AtomicUsize::new(cancel_at)));
        level.set_hooks(listener.clone());
        crate::mob::brain::tests::with_tick(&mut level, id, 0, |t| {
            start(t.ents, t.env, t.level.network_ids(), id, Hand::MainHand);
        });
        assert_eq!(listener.0.load(Ordering::Relaxed), 0);
        assert_eq!(level.entities.store.len(), cancel_at);
        let p = level.entities.player(id).expect("player");
        let used = Stat::of(StatType::Used, bow.item);
        assert_eq!(p.stats.get(used), 1);
        assert!(!crate::crossbow::is_charged(p.inventory.get(0)));
        let shots = i32::try_from(cancel_at - 1).expect("shots");
        assert_eq!(item::damage(p.inventory.get(0)), damage * shots);
    }
}

/// The bow event has the draw (Paper's `drawStrength`), not the arrow's speed: of a player, and of
/// a skeleton, whose arrow always flies at 1.6.
#[test]
fn bow_event_has_the_draw_and_not_the_speed() {
    use crate::hooks::{Event, GameHooks, HookWorld};
    use hybrid_data::item::ids;
    use std::sync::Mutex;

    struct Forces(Mutex<Vec<(f64, String)>>);
    impl GameHooks for Forces {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityShootBow
        }

        fn event(&self, _: HookWorld<'_>, event: &mut Event) {
            let shot = (event.amount, event.other_item.clone());
            self.0.lock().expect("forces").push(shot);
        }
    }

    for (skeleton, ticks, speed) in [
        (false, 10, bow_power(10) * 3.0),
        (false, 20, 3.0),
        (true, 20, 1.6),
    ] {
        let mut level = crate::level::tests::flat_level();
        let player =
            crate::block::spawner_tests::add_player(&mut level, Vec3::ZERO, GameMode::Creative);
        let bow = ItemStack::new(ids::BOW.0, 1);
        let shooter = if skeleton {
            let mut m = crate::mob::MobData::new(crate::mob::Kind::Skeleton, 1);
            m.equipment.set(item::EquipmentSlot::MainHand, bow);
            crate::mob::spawn::add_mob(
                &mut level,
                m,
                Vec3::new(8.0, 0.0, 0.0),
                0.0,
                crate::mob::fam::SpawnReason::Command,
            )
        } else {
            let p = level.entities.player_mut(player).expect("player");
            p.set_using_item(Some(UsingItem {
                hand: Hand::MainHand,
                item: bow.item,
                ticks,
                duration: 72000,
                crossbow: crate::crossbow::UseFlags::default(),
                emptied: false,
            }));
            p.inventory.set(0, bow);
            p.inventory.set(9, ItemStack::new(ids::ARROW.0, 8));
            player
        };
        let hooks = std::sync::Arc::new(Forces(Mutex::default()));
        level.set_hooks(hooks.clone());
        crate::mob::brain::tests::with_tick(&mut level, shooter, 0, |t| {
            if skeleton {
                crate::mob::projectile::skeleton_shoot(t, player, bow_power(ticks));
            } else {
                release(t.ents, t.env, t.level.network_ids(), player);
            }
        });
        let forces = hooks.0.lock().expect("forces").clone();
        let [(force, ammo)] = forces.as_slice() else {
            panic!("one shot: {forces:?}");
        };
        assert_eq!(*force, f64::from(bow_power(ticks)));
        assert!(ammo.contains("count:1"), "one of the stack: {ammo}");
        let ents = &level.entities;
        let arrow = ents.store.ids().find(|&id| ents.arrow(id).is_some());
        let flown = arrow.and_then(|id| ents.store.get(id)).expect("arrow");
        let off = flown.velocity().length_sqr().sqrt() - f64::from(speed);
        assert!(off.abs() < 0.15, "speed {speed}, off by {off}");
    }
}

/// The projectile of a bow's shot is there for the handlers of its event, but not added yet: what
/// they write flies. Replaced, removed or cancelled it is gone and its ammunition spent. The weapon
/// wears unless the shot was cancelled or the projectile removed.
#[test]
fn bow_event_lends_the_projectile_that_flies() {
    use crate::hook_events::Shot;
    use crate::hooks::{Event, GameHooks};
    use crate::level::Level;
    use hybrid_data::item::ids;

    struct Listener(Option<Shot>);
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityShootBow
        }

        fn event_entities(&self, _: Option<&Level>, ents: &mut Entities, event: &mut Event) {
            let id = ents.store.by_uuid(event.other).expect("the arrow is made");
            assert_eq!(ents.unadded, [id]);
            let shooter = ents.store.by_uuid(event.entity).expect("shooter");
            let left = ents.player(shooter).expect("player").inventory.get(9);
            assert_eq!(left.count, 7, "the arrow is drawn");
            assert!(ents.arrow(id).is_some_and(|a| a.fire == 0));
            let mut e = ents.store.get_mut(id).expect("arrow");
            match self.0 {
                None | Some(Shot::Flies(_)) => e.set_velocity(Vec3::new(0.0, 0.5, 0.0)),
                Some(Shot::Replaced) => event.other = 1,
                Some(Shot::Removed) => assert!(ents.remove_by_plugin(id)),
                Some(Shot::Cancelled) => event.cancelled = true,
            }
        }
    }

    for (shot, arrows, damage) in [
        (None, 7, 1),
        (Some(Shot::Replaced), 7, 1),
        (Some(Shot::Removed), 7, 0),
        (Some(Shot::Cancelled), 7, 0),
    ] {
        let mut level = crate::level::tests::flat_level();
        let player =
            crate::block::spawner_tests::add_player(&mut level, Vec3::ZERO, GameMode::Survival);
        let bow = ItemStack::new(ids::BOW.0, 1);
        let p = level.entities.player_mut(player).expect("player");
        p.set_using_item(Some(UsingItem {
            hand: Hand::MainHand,
            item: bow.item,
            ticks: 20,
            duration: 72000,
            crossbow: crate::crossbow::UseFlags::default(),
            emptied: false,
        }));
        p.inventory.set(0, bow);
        p.inventory.set(9, ItemStack::new(ids::ARROW.0, 8));
        level.set_hooks(std::sync::Arc::new(Listener(shot)));
        crate::mob::brain::tests::with_tick(&mut level, player, 0, |t| {
            release(t.ents, t.env, t.level.network_ids(), player);
        });
        let ents = &level.entities;
        assert_eq!(ents.unadded, []);
        let inventory = &ents.player(player).expect("player").inventory;
        assert_eq!(inventory.get(9).count, arrows, "{shot:?}");
        assert_eq!(item::damage(inventory.get(0)), damage, "{shot:?}");
        let flying: Vec<_> = ents
            .store
            .ids()
            .filter(|&id| ents.arrow(id).is_some())
            .filter_map(|id| ents.store.get(id).map(|e| e.velocity()))
            .collect();
        assert_eq!(
            flying,
            vec![Vec3::new(0.0, 0.5, 0.0); usize::from(shot.is_none())]
        );
    }
}

/// Answers `ENTITY_LOAD_CROSSBOW` and notes the hands it was asked for.
struct Loading {
    cancel: bool,
    consume: bool,
    hands: std::sync::Mutex<Vec<u32>>,
}

impl crate::hooks::GameHooks for Loading {
    fn wants(&self, kind: EventKind) -> bool {
        kind == EventKind::EntityLoadCrossbow
    }

    fn event(&self, _: crate::hooks::HookWorld<'_>, event: &mut crate::hooks::Event) {
        assert_eq!(event.flags, 1);
        event.cancelled = self.cancel;
        event.flags = u32::from(self.consume);
        self.hands.lock().expect("hands").push(event.cause);
    }
}

fn loading(cancel: bool, consume: bool) -> std::sync::Arc<Loading> {
    std::sync::Arc::new(Loading {
        cancel,
        consume,
        hands: std::sync::Mutex::default(),
    })
}

/// No listener, one that lets it pass, one that makes it free, one that cancels.
const ANSWERS: [Option<(bool, bool)>; 4] = [
    None,
    Some((false, true)),
    Some((false, false)),
    Some((true, true)),
];

/// A player's load uses up one arrow or rocket at most, and none when a plugin cancels it or
/// lets it cost nothing.
#[test]
fn plugins_decide_about_a_players_crossbow_load() {
    use crate::inventory::OFFHAND;
    use hybrid_data::item::ids;
    for (hand, ammo, slot, mode) in [
        (Hand::MainHand, ids::ARROW, 9, GameMode::Survival),
        (
            Hand::MainHand,
            ids::FIREWORK_ROCKET,
            OFFHAND,
            GameMode::Survival,
        ),
        (Hand::OffHand, ids::ARROW, 9, GameMode::Survival),
        (Hand::MainHand, ids::ARROW, 9, GameMode::Creative),
    ] {
        for answer in ANSWERS {
            let mut level = crate::level::tests::flat_level();
            let id = crate::block::spawner_tests::add_player(&mut level, Vec3::ZERO, mode);
            let bow_slot = if hand == Hand::OffHand { OFFHAND } else { 0 };
            let p = level.entities.player_mut(id).expect("player");
            p.inventory
                .set(bow_slot, ItemStack::new(ids::CROSSBOW.0, 1));
            p.inventory.set(slot, ItemStack::new(ammo.0, 5));
            p.set_using_item(Some(UsingItem {
                hand,
                item: ids::CROSSBOW.0,
                ticks: 25,
                duration: 72000,
                crossbow: crate::crossbow::UseFlags::default(),
                emptied: false,
            }));
            let listener = answer.map(|(cancel, consume)| loading(cancel, consume));
            if let Some(l) = &listener {
                level.set_hooks(l.clone());
            }
            crate::mob::brain::tests::with_tick(&mut level, id, 0, |t| {
                crossbow_use_tick(t.ents, t.env, id, hand, 25);
            });
            let (cancel, consume) = answer.unwrap_or((false, true));
            let free = mode == GameMode::Creative || !consume;
            let p = level.entities.player(id).expect("player");
            let loaded = crate::crossbow::charged(p.inventory.get(bow_slot));
            assert_eq!(loaded.len(), usize::from(!cancel), "{answer:?}");
            for stack in &loaded {
                assert_eq!((stack.item, stack.count), (ammo.0, 1));
                assert_eq!(crate::crossbow::is_intangible(stack), free);
            }
            let used = i32::from(!cancel && !free);
            assert_eq!(p.inventory.get(slot).count, 5 - used, "{answer:?}");
            if let Some(l) = listener {
                let seen = l.hands.lock().expect("hands").clone();
                assert_eq!(seen, [u32::from(hand == Hand::OffHand)]);
            }
        }
    }
}

/// A pillager's Multishot load takes one held rocket for three, and none when a plugin cancels it
/// or lets it cost nothing.
#[test]
fn plugins_decide_about_a_mobs_crossbow_load() {
    use crate::item::EquipmentSlot;
    use hybrid_data::item::ids;
    let add_two = serde_json::json!({"effects": {"minecraft:projectile_count":
        [{"effect": {"type": "minecraft:add", "value": 2.0}}]}});
    let multishot = crate::enchant::Enchantment::parse("minecraft:multishot", &add_two, &|_| None);
    let data = std::sync::Arc::new(GameData {
        enchants: crate::enchant::Enchantments::new(vec![multishot]),
        ..GameData::default()
    });
    let mut bow = ItemStack::new(ids::CROSSBOW.0, 1);
    hybrid_gamedata::enchant::set_crafting_enchantments(&mut bow, &[(0, 1)]);
    for answer in ANSWERS {
        let (mut level, id) = crate::mob::brain::tests::level_with(crate::mob::Kind::Pillager, 1);
        level.set_game_data(Some(data.clone()));
        let m = level.entities.mob_mut(id).expect("mob");
        m.equipment.set(EquipmentSlot::MainHand, bow.clone());
        let rockets = ItemStack::new(ids::FIREWORK_ROCKET.0, 5);
        m.equipment.set(EquipmentSlot::OffHand, rockets);
        if let Some((cancel, consume)) = answer {
            level.set_hooks(loading(cancel, consume));
        }
        crate::mob::brain::tests::with_tick(&mut level, id, 0, |t| {
            let mut flags = crate::crossbow::UseFlags::default();
            crate::crossbow::mob_use_tick(t, &mut flags, 25);
        });
        let (cancel, consume) = answer.unwrap_or((false, true));
        let m = level.entities.mob(id).expect("mob");
        let loaded = crate::crossbow::charged(m.equipment.get(EquipmentSlot::MainHand));
        let free = loaded.iter().filter(|s| crate::crossbow::is_intangible(s));
        let (n, free_n) = match (cancel, consume) {
            (true, _) => (0, 0),
            (_, true) => (3, 2),
            (_, false) => (3, 3),
        };
        assert_eq!((loaded.len(), free.count()), (n, free_n), "{answer:?}");
        let left = m.equipment.get(EquipmentSlot::OffHand).count;
        assert_eq!(left, 5 - i32::from(!cancel && consume), "{answer:?}");
    }
}
