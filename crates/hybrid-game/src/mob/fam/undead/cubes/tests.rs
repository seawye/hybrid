use super::spawn::is_slime_chunk;
use super::*;
use crate::mob::fam::SpawnReason;
use crate::survival::rules::Difficulty;

#[test]
fn sizes_set_health_and_dimensions() {
    let mut m = MobData::new(Kind::Slime, 1);
    set_size(&mut m, 4, true);
    assert_eq!(m.health, 16.0);
    assert_eq!(m.attrs.attack_damage, 4.0);
    let d = dimensions(&m).expect("cube dimensions");
    assert!((d.width - 0.52 * 4.0).abs() < 1e-6);
    let mut magma = MobData::new(Kind::MagmaCube, 1);
    set_size(&mut magma, 2, true);
    assert_eq!(magma.attrs.armor, 6.0);
}

#[test]
fn spawn_sizes_are_powers_of_two() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    for seed in 0..32 {
        let mut m = MobData::new(Kind::Slime, seed);
        let mut ctx = SpawnContext::simple(Difficulty::Hard, SpawnReason::Command);
        kinds::finalize_spawn(
            data,
            &mut m,
            &mut ctx,
            &mut hybrid_base::random::LegacyRandom::new(1),
        );
        assert!(matches!(size(&m), 1 | 2 | 4), "{}", size(&m));
    }
}

#[test]
fn size_round_trip() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut m = MobData::new(Kind::MagmaCube, 1);
    set_size(&mut m, 4, true);
    let mut out = Compound::new();
    save(data, &m, &mut out);
    let mut n = MobData::new(Kind::MagmaCube, 2);
    load(&mut n, &out);
    assert_eq!(size(&n), 4);
}

#[test]
fn slime_chunks_are_one_in_ten() {
    let n = (0..100)
        .flat_map(|x| (0..100).map(move |z| (x, z)))
        .filter(|&(x, z)| is_slime_chunk(x, z, 12345))
        .count();
    assert!((800..1200).contains(&n), "{n}");
}

#[test]
fn sulfur_cubes_are_size_two_adults() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut m = MobData::new(Kind::SulfurCube, 1);
    let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Command);
    kinds::finalize_spawn(
        data,
        &mut m,
        &mut ctx,
        &mut hybrid_base::random::LegacyRandom::new(1),
    );
    assert_eq!(size(&m), 2);
    assert!(!m.baby);
    assert_eq!(m.health, 8.0);
}

/// A block put into a sulfur cube (here by a dispenser; players, plugins and shears change it
/// the same way) reaches the players tracking the cube on its next tick
/// (`detectEquipmentUpdates`), once.
#[test]
fn swallowed_block_goes_out_to_trackers() {
    use crate::output::Effect;
    let mut level = crate::level::tests::flat_level();
    let mut m = MobData::new(Kind::SulfurCube, 3);
    m.persistent = true;
    let id = crate::mob::spawn::add_mob(
        &mut level,
        m,
        Vec3::new(0.5, -60.0, 0.5),
        0.0,
        SpawnReason::Command,
    );
    let sends_equipment = |level: &mut Level| {
        crate::level::mob_env::with_mob_env(level, |level, ents, env, cx| {
            crate::mob::tick(level, ents, env, cx, id);
            let Some(Effect::Tracking { packet: now, .. }) =
                crate::mob::equipment::tracking_update(ents, id)
            else {
                return false;
            };
            env.out.iter().any(|e| {
                matches!(e, Effect::Tracking { entity, packet, .. }
                    if *entity == id && packet.body() == now.body())
            })
        })
    };
    assert!(!sends_equipment(&mut level), "nothing changed yet");
    let mut stack = ItemStack::new(hybrid_data::item::ids::STONE.0, 1);
    let at = hybrid_base::BlockPos::new(0, -60, 0);
    assert!(dispense_swallow(&mut level, at, &mut stack));
    assert!(sends_equipment(&mut level), "the swallowed block goes out");
    assert!(!sends_equipment(&mut level), "only once");
}
