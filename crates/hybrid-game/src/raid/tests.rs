//! Unit tests of the raids.
use super::*;

#[test]
fn groups_by_difficulty_and_bonus_wave() {
    let seeds = &crate::seeds::Seeds::default();
    assert_eq!(num_groups(Difficulty::Easy), 3);
    assert_eq!(num_groups(Difficulty::Hard), 7);
    let mut r = Raid::new(seeds, BlockPos::ZERO, Difficulty::Easy);
    assert!(r.has_more_waves());
    r.groups_spawned = 3;
    assert!(!r.has_more_waves());
    r.raid_omen_level = 2;
    assert!(r.has_more_waves());
    assert!(r.should_spawn_bonus_group());
    r.groups_spawned = 4;
    assert!(!r.has_more_waves());
}

#[test]
fn raid_omen_absorbs_up_to_five() {
    let seeds = &crate::seeds::Seeds::default();
    let mut r = Raid::new(seeds, BlockPos::ZERO, Difficulty::Normal);
    assert!(!r.absorb_raid_omen(None));
    assert!(r.absorb_raid_omen(Some(3)));
    assert_eq!(r.raid_omen_level, 4);
    r.absorb_raid_omen(Some(3));
    assert_eq!(r.raid_omen_level, 5);
    assert!((r.enchant_odds() - 0.75).abs() < 1e-6);
}

#[test]
fn saved_data_round_trip() {
    let seeds = &crate::seeds::Seeds::default();
    let mut raids = Raids::default();
    let mut r = Raid::new(seeds, BlockPos::new(1, 64, -3), Difficulty::Hard);
    r.status = RaidStatus::Victory;
    r.heroes.push(0x1234_5678_9abc_def0_0fed_cba9_8765_4321);
    r.total_health = 12.5;
    raids.raids.push((2, r));
    raids.next_id = 2;
    let saved = raids.save();
    let back = Raids::load(seeds, &saved);
    assert_eq!(back.save(), saved);
    assert_eq!(back.get(2).map(|r| r.num_groups), Some(7));
}

#[test]
fn nearby_raid_needs_active_within_range() {
    let seeds = &crate::seeds::Seeds::default();
    let mut raids = Raids::default();
    raids.raids.push((
        2,
        Raid::new(seeds, BlockPos::new(0, 64, 0), Difficulty::Normal),
    ));
    assert!(raids.raid_at(BlockPos::new(50, 64, 0)).is_some());
    assert!(raids.raid_at(BlockPos::new(97, 64, 0)).is_none());
    raids.raids[0].1.active = false;
    assert!(!raids.is_raided(BlockPos::new(0, 64, 0)));
}

#[test]
fn tick_counter_moves_without_raids() {
    let seeds = &crate::seeds::Seeds::default();
    let mut raids = Raids::load(seeds, &Compound::new().with("tick", 198));
    raids.tick_counter();
    assert_eq!((raids.tick, raids.dirty), (199, false));
    raids.tick_counter();
    assert_eq!((raids.tick, raids.dirty), (200, true));
    assert_eq!(raids.save().get("tick"), Some(&Tag::Int(200)));
    // Vanilla leaves the empty list out.
    assert_eq!(raids.save().get("raids"), None);
}
