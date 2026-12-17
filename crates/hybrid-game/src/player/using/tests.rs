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
}
