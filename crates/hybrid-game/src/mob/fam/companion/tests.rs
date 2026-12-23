//! Tests of the companion family.

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_nbt::Compound;

use super::*;
use crate::item::EquipmentSlot;
use crate::mob::fam::{FamilyHooks, SpawnContext, SpawnReason};
use crate::survival::rules::Difficulty;

const KINDS: [Kind; 15] = [
    Kind::Horse,
    Kind::Donkey,
    Kind::Mule,
    Kind::SkeletonHorse,
    Kind::ZombieHorse,
    Kind::Llama,
    Kind::TraderLlama,
    Kind::Wolf,
    Kind::Cat,
    Kind::Ocelot,
    Kind::Parrot,
    Kind::Fox,
    Kind::Panda,
    Kind::PolarBear,
    Kind::Rabbit,
];

#[test]
fn every_kind_has_goals_and_state() {
    for kind in KINDS {
        let m = MobData::new(kind, 7);
        assert_eq!(kind.family(), crate::mob::Family::Companion, "{kind:?}");
        assert!(!m.goals.slots.is_empty(), "{kind:?} has no goals");
        assert!(
            matches!(m.ext, crate::mob::fam::Ext::Companion(_)),
            "{kind:?}"
        );
        assert!(kind.ageable());
    }
}

#[test]
fn finalize_spawn_is_deterministic_per_seed() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    for kind in KINDS {
        let run = || {
            let mut m = MobData::new(kind, 42);
            let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Natural);
            crate::mob::kinds::finalize_spawn(
                data,
                &mut m,
                &mut ctx,
                &mut hybrid_base::random::LegacyRandom::new(1),
            );
            (
                m.variant,
                m.attrs.max_health.to_bits(),
                st(&m).strength,
                st(&m).main_gene,
            )
        };
        assert_eq!(run(), run(), "{kind:?}");
    }
}

fn spawn_random(seed: i64) -> crate::mob::fam::SpawnRandom {
    crate::mob::fam::SpawnRandom::Legacy(LegacyRandom::new(seed))
}

#[test]
fn horse_variant_and_attributes_are_in_range() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    for seed in 0..50 {
        let mut m = MobData::new(Kind::Horse, seed);
        let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Natural);
        horse::finalize_spawn(data, &mut m, &mut ctx, &mut spawn_random(seed));
        assert!((0..7).contains(&(m.variant & 0xFF)));
        assert!((0..5).contains(&(m.variant >> 8)));
        assert!((15.0..=30.0).contains(&m.attrs.max_health));
        assert!(m.attrs.jump_strength >= 0.4 && m.attrs.jump_strength <= 1.0);
    }
}

#[test]
fn horse_and_donkey_breed_a_mule() {
    let horse = MobData::new(Kind::Horse, 1);
    let donkey = MobData::new(Kind::Donkey, 2);
    assert_eq!(horse::offspring_kind(&horse, &donkey), Kind::Mule);
    assert_eq!(horse::offspring_kind(&donkey, &horse), Kind::Mule);
    assert_eq!(horse::offspring_kind(&horse, &horse), Kind::Horse);
}

#[test]
fn foal_colours_come_from_the_parents_mostly() {
    let mut a = MobData::new(Kind::Horse, 1);
    let mut b = MobData::new(Kind::Horse, 2);
    a.variant = 2 | (1 << 8);
    b.variant = 5 | (3 << 8);
    let mut from_parent = 0;
    for seed in 0..200 {
        let mut child = MobData::new(Kind::Horse, seed);
        let mut r = LegacyRandom::new(seed);
        horse::breed_offspring(&a, &b, &mut child, &mut r);
        let v = child.variant & 0xFF;
        if v == 2 || v == 5 {
            from_parent += 1;
        }
        assert!((15.0..=30.0).contains(&child.attrs.max_health));
    }
    // Eight in nine inherit a parent's colour, plus the random hits.
    assert!(from_parent > 150, "{from_parent}");
}

#[test]
fn panda_genes_follow_the_recessive_rule() {
    use panda::gene;
    assert_eq!(panda::variant(gene::BROWN, gene::BROWN), gene::BROWN);
    assert_eq!(panda::variant(gene::BROWN, gene::LAZY), gene::NORMAL);
    assert_eq!(panda::variant(gene::LAZY, gene::BROWN), gene::LAZY);
    let mut r = LegacyRandom::new(3);
    for _ in 0..100 {
        assert!(panda::random_gene(&mut r) <= gene::AGGRESSIVE);
    }
}

#[test]
fn panda_child_genes_come_from_the_parents() {
    use panda::gene;
    let mut a = MobData::new(Kind::Panda, 1);
    let mut b = MobData::new(Kind::Panda, 2);
    st_mut(&mut a).main_gene = gene::LAZY;
    st_mut(&mut a).hidden_gene = gene::LAZY;
    st_mut(&mut b).main_gene = gene::WORRIED;
    st_mut(&mut b).hidden_gene = gene::WORRIED;
    let mut inherited = 0;
    for seed in 0..64 {
        let mut child = MobData::new(Kind::Panda, 3);
        let mut r = LegacyRandom::new(seed);
        panda::breed_offspring(&a, &b, &mut child, &mut r);
        let s = st(&child);
        if matches!(s.main_gene, gene::LAZY | gene::WORRIED)
            && matches!(s.hidden_gene, gene::LAZY | gene::WORRIED)
        {
            inherited += 1;
        }
    }
    assert!(inherited > 50, "{inherited}");
}

#[test]
fn nbt_round_trips() {
    let game_data: Option<&hybrid_gamedata::GameData> = None;
    let data: Option<&hybrid_gamedata::GameData> = None;
    for kind in KINDS {
        let mut m = MobData::new(kind, 11);
        let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Natural);
        crate::mob::kinds::finalize_spawn(
            data,
            &mut m,
            &mut ctx,
            &mut hybrid_base::random::LegacyRandom::new(1),
        );
        m.tame = matches!(kind, Kind::Horse | Kind::Wolf);
        st_mut(&mut m).temper = 17;
        st_mut(&mut m).collar = 3;
        let mut out = Compound::new();
        <Hooks as FamilyHooks>::save(game_data, &m, &mut out);
        let mut n = MobData::new(kind, 12);
        <Hooks as FamilyHooks>::load(&mut n, &out);
        assert_eq!(n.variant, m.variant, "{kind:?}");
        if is_horse(kind) {
            assert_eq!(st(&n).temper, 17);
            assert_eq!(n.tame, m.tame);
        }
        if matches!(kind, Kind::Wolf | Kind::Cat) {
            assert_eq!(st(&n).collar, 3);
            assert_eq!(st(&n).sound_variant, st(&m).sound_variant);
        }
        if kind == Kind::Panda {
            assert_eq!(st(&n).main_gene, st(&m).main_gene);
            assert_eq!(st(&n).hidden_gene, st(&m).hidden_gene);
        }
    }
}

#[test]
fn encode_starts_with_the_baby_flag_and_writes_the_kind_ids() {
    for (kind, last) in [
        (Kind::Horse, 19u8),
        (Kind::Llama, 21),
        (Kind::Wolf, 24),
        (Kind::Cat, 24),
        (Kind::Fox, 21),
        (Kind::Panda, 23),
        (Kind::Rabbit, 18),
        (Kind::Parrot, 20),
    ] {
        let m = MobData::new(kind, 5);
        let mut out = Vec::new();
        let mut w = crate::player::encode::DataWriter::all_for_test(&mut out);
        <Hooks as FamilyHooks>::encode_data(&mut w, &m);
        assert_eq!(out.first(), Some(&16), "{kind:?}");
        assert!(out.contains(&last), "{kind:?} lacks {last}");
    }
}

#[test]
fn snow_foxes_spawn_in_snowy_biomes() {
    let snowy = crate::mob::spawn::BiomeSpawns {
        name: "minecraft:snowy_taiga".into(),
        tags: vec!["minecraft:spawns_snow_foxes".into()],
        ..Default::default()
    };
    let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Natural);
    ctx.biome = Some(&snowy);
    let mut m = MobData::new(Kind::Fox, 1);
    fox::finalize_spawn(&mut m, &mut ctx, &mut spawn_random(1));
    assert_eq!(m.variant, 1);
}

#[test]
fn taming_rolls_one_in_three() {
    let mut r = LegacyRandom::new(1234);
    let tamed = (0..3000).filter(|_| r.next_int_bounded(3) == 0).count();
    assert!((900..1100).contains(&tamed), "{tamed}");
}

#[test]
fn offspring_attribute_stays_in_range() {
    let mut r = LegacyRandom::new(5);
    for _ in 0..500 {
        let v = horse::offspring_attribute(15.0, 30.0, 15.0, 30.0, &mut r);
        assert!((15.0..=30.0).contains(&v));
    }
}

#[test]
fn wolf_taming_side_effects() {
    let mut m = MobData::new(Kind::Wolf, 1);
    m.tame = true;
    wolf::apply_taming_side_effects(&mut m);
    assert!((m.health - 40.0).abs() < f32::EPSILON);
    // `setBaseValue` marks the max health for the trackers' `update_attributes` (#695).
    assert_eq!(
        m.effects.modifiers.take_dirty(),
        [crate::effect::attribute::Attribute::MAX_HEALTH]
    );
    assert!((m.attrs.max_health - 40.0).abs() < f64::EPSILON);
}

/// Ticks a fox about to eat `stack` until it ate; its mouth and health, and what it dropped.
fn fox_eats(stack: &ItemStack) -> (ItemStack, f32, bool, Vec<ItemStack>) {
    use crate::output::Effect;
    let mut level = crate::level::tests::flat_level();
    level.chunks.load_now(hybrid_base::ChunkPos::new(0, 0));
    let id = crate::mob::spawn::add_mob(
        &mut level,
        MobData::new(Kind::Fox, 5),
        hybrid_base::Vec3::new(4.5, -60.0, 4.5),
        0.0,
        SpawnReason::Command,
    );
    let mut drops = Vec::new();
    for time in 0..3 {
        crate::mob::brain::tests::with_tick(&mut level, id, time, |t| {
            if time == 1 {
                let m = t.mob();
                m.health = 5.0;
                m.equipment.set(EquipmentSlot::MainHand, stack.clone());
                st_mut(m).ticks_since_eaten = 600;
            }
            crate::mob::tick(t.level, t.ents, t.env, t.cx, t.id);
            drops.extend(t.env.out.iter().filter_map(|e| match e {
                Effect::DropItem { stack, .. } => Some(stack.clone()),
                _ => None,
            }));
        });
    }
    let m = level.entities.mob(id).expect("fox");
    let mouth = m.equipment.get(EquipmentSlot::MainHand).clone();
    let regenerates = m.effects.has(hybrid_item::effect::MobEffect::REGENERATION);
    (mouth, m.health, regenerates, drops)
}

/// `finishUsingItem`: the food gives its effects and no health, and exactly one of the stack
/// is used up, also when its effects kill the fox and it drops the rest.
#[test]
fn a_fox_uses_up_one_of_its_food() {
    let stack = |name: &str, n| crate::mob::equipment::stack(name).with_count(n);
    let (mouth, health, regenerates, drops) = fox_eats(&stack("minecraft:golden_apple", 3));
    assert_eq!((mouth.count, health, regenerates), (2, 5.0, true));
    assert_eq!(drops, [] as [ItemStack; 0]);

    let (mouth, ..) = fox_eats(&stack("minecraft:chorus_fruit", 2));
    assert_eq!(mouth.count, 1);
    let (mouth, ..) = fox_eats(&stack("minecraft:honey_bottle", 1));
    assert_eq!(
        crate::item::item_id(&mouth).name(),
        "minecraft:glass_bottle"
    );

    let harming = hybrid_data::registry::POTION
        .id("minecraft:strong_harming")
        .expect("potion");
    for count in [1, 3] {
        let mut deadly = stack("minecraft:apple", count);
        deadly.set_component(
            hybrid_protocol::components::ids::POTION_CONTENTS,
            crate::status::potion::PotionContents::of(harming).encode(),
        );
        let (mouth, health, _, drops) = fox_eats(&deadly);
        assert!(health <= 0.0);
        assert!(mouth.is_empty());
        assert_eq!(drops.iter().map(|d| d.count).sum::<i32>(), count - 1);
    }
}
