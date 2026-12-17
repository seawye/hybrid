use super::*;
use crate::mob::fam::GroupData;
use crate::player::encode::DataWriter;
use crate::player::encode::serializer;
use hybrid_nbt::Compound;

#[test]
fn variants_construct_with_goals() {
    for kind in [
        Kind::Husk,
        Kind::Drowned,
        Kind::ZombieVillager,
        Kind::ZombifiedPiglin,
    ] {
        let m = MobData::new(kind, 7);
        assert!(!m.goals.slots.is_empty(), "{kind:?}");
        assert!(!m.targets.slots.is_empty(), "{kind:?}");
    }
    assert!(MobData::new(Kind::Giant, 1).goals.slots.is_empty());
}

#[test]
fn finalize_is_deterministic() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let run = || {
        let mut m = MobData::new(Kind::Husk, 42);
        let mut ctx = SpawnContext::simple(Difficulty::Hard, SpawnReason::Command);
        kinds::finalize_spawn(
            data,
            &mut m,
            &mut ctx,
            &mut hybrid_base::random::LegacyRandom::new(1),
        );
        (
            m.baby,
            m.equipment.clone(),
            m.attrs.follow_range,
            zs(&m).map(|z| z.reinforcement),
        )
    };
    assert_eq!(run(), run());
}

#[test]
fn spawn_group_shares_baby_status() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    // `ZombieGroupData`: the first member rolls, the others take it over.
    for seed in 0..40 {
        let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Natural);
        let mut random = hybrid_base::random::LegacyRandom::new(seed);
        let mut first = MobData::new(Kind::Zombie, seed);
        kinds::finalize_spawn(data, &mut first, &mut ctx, &mut random);
        assert_eq!(ctx.group, GroupData::Zombie(first.baby));
        for i in 1..4 {
            let mut m = MobData::new(Kind::Zombie, seed * 10 + i);
            kinds::finalize_spawn(data, &mut m, &mut ctx, &mut random);
            assert_eq!(m.baby, first.baby);
        }
    }
}

#[test]
fn zombified_piglins_hold_gold() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut m = MobData::new(Kind::ZombifiedPiglin, 3);
    let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Command);
    kinds::finalize_spawn(
        data,
        &mut m,
        &mut ctx,
        &mut hybrid_base::random::LegacyRandom::new(1),
    );
    let name = crate::item::item_id(m.equipment.get(EquipmentSlot::MainHand)).name();
    assert!(name.starts_with("minecraft:golden_"), "{name}");
    assert_eq!(zs(&m).map(|z| z.reinforcement), Some(0.0));
}

#[test]
fn nbt_round_trip() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut m = MobData::new(Kind::ZombieVillager, 9);
    start_curing(data, &mut m, Some(5), 4000, Difficulty::Normal);
    super::super::set_baby(&mut m, true);
    let mut out = Compound::new();
    save(data, &m, &mut out);
    let mut n = MobData::new(Kind::ZombieVillager, 10);
    load(&mut n, &out);
    let (a, b) = (zs(&m).cloned().unwrap(), zs(&n).cloned().unwrap());
    assert_eq!(
        (a.curing, a.cure_time, a.cure_starter),
        (b.curing, b.cure_time, b.cure_starter)
    );
    assert_eq!(
        (a.villager_type, a.profession),
        (b.villager_type, b.profession)
    );
    assert!(n.baby);
}

#[test]
fn babies_are_faster_and_small() {
    let mut m = MobData::new(Kind::Husk, 1);
    let speed = m.attrs.movement_speed;
    super::super::set_baby(&mut m, true);
    assert!((m.attrs.movement_speed - speed * 1.5).abs() < 1e-9);
    assert_eq!(crate::mob::kinds::mob_dimensions(&m).height, 0.98);
}

#[test]
fn villager_types_by_biome() {
    assert_eq!(
        villager_type_of_biome("minecraft:desert"),
        "minecraft:desert"
    );
    assert_eq!(villager_type_of_biome("minecraft:grove"), "minecraft:snow");
    assert_eq!(
        villager_type_of_biome("minecraft:forest"),
        "minecraft:plains"
    );
}

/// The ids of the synched data items written.
fn data_ids(m: &MobData) -> Vec<u8> {
    let mut out = Vec::new();
    encode_data(&mut DataWriter::new(&mut out, true), m);
    let mut ids = Vec::new();
    let mut i = 0;
    while i < out.len() {
        ids.push(out[i]);
        let serializer = out[i + 1];
        i += 2;
        i += match i32::from(serializer) {
            serializer::BOOLEAN => 1,
            serializer::INT => 1,
            serializer::VILLAGER_DATA => 3,
            _ => unreachable!("unexpected serializer"),
        };
    }
    ids
}

#[test]
fn synched_data_ids() {
    let husk = MobData::new(Kind::Husk, 1);
    assert_eq!(data_ids(&husk), vec![16, 17, 18, 19]);
    let zv = MobData::new(Kind::ZombieVillager, 1);
    assert_eq!(data_ids(&zv), vec![16, 17, 18, 19, 20, 21, 22]);
}

#[test]
fn drowning_conversion_round_trip() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut m = MobData::new(Kind::Zombie, 1);
    let z = zs_mut(&mut m);
    z.drowning.converting = true;
    z.drowning.time = 123;
    let mut out = Compound::new();
    save_conversion(data, &m, &mut out);
    let mut n = MobData::new(Kind::Zombie, 2);
    load_conversion(&mut n, &out);
    assert!(zs(&n).is_some_and(|z| z.drowning.converting && z.drowning.time == 123));
}

#[test]
fn attributes_round_trip() {
    let mut m = MobData::new(Kind::Zombie, 1);
    m.attrs.max_health = 50.0;
    m.attrs.follow_range = 70.0;
    m.attrs.knockback_resistance = 0.03;
    zs_mut(&mut m).reinforcement_base = 0.6;
    let mut out = Compound::new();
    save_attributes(&m, &mut out);
    let mut n = MobData::new(Kind::Zombie, 2);
    load_attributes(&mut n, &out);
    let same = |a: f64, b: f64| (a - b).abs() < 1e-12;
    assert!(same(n.attrs.max_health, 50.0));
    assert!(same(n.attrs.follow_range, 70.0));
    assert!(same(n.attrs.knockback_resistance, 0.03));
    assert!(zs(&n).is_some_and(|z| same(z.reinforcement, 0.6)));
}
