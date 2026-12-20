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
fn cancelled_crossbow_keeps_only_an_unfired_charge() {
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
        assert_eq!(p.stats.get(used), i32::from(cancel_at == 2));
        if cancel_at == 1 {
            assert_eq!(p.inventory.get(0), &bow);
        } else {
            assert!(!crate::crossbow::is_charged(p.inventory.get(0)));
            assert_eq!(item::damage(p.inventory.get(0)), damage);
        }
    }
}
