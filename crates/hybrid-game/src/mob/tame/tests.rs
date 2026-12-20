use hybrid_base::{BlockPos, Vec3};

use crate::mob::{self, Kind, MobData, fam::SpawnReason};

/// `PathfinderMob.whenLeashedTo` homes a leashed mob at its holder with the elastic distance
/// less one, each leash tick; other leashed mobs (a bat leashed by data) get no home.
#[test]
fn only_pathfinder_mobs_home_at_the_leash_holder() {
    let mut level = crate::level::tests::flat_level();
    let mut add = |kind: Kind, x: f64| {
        let mut m = MobData::new(kind, 1);
        m.no_ai = true;
        let at = Vec3::new(x, -60.0, 0.5);
        mob::spawn::add_mob(&mut level, m, at, 0.0, SpawnReason::Natural)
    };
    let holder = add(Kind::Cow, 0.5);
    let wolf = add(Kind::Wolf, 2.5);
    let bat = add(Kind::Bat, 3.5);
    crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
        ents.set_leash(wolf, holder);
        ents.set_leash(bat, holder);
        assert!(!ents.mob(wolf).unwrap().has_restriction());
        mob::tick(level, ents, env, cx, wolf);
        mob::tick(level, ents, env, cx, bat);
        let w = ents.mob(wolf).unwrap();
        assert_eq!(
            (w.restrict_center, w.restrict_radius),
            (BlockPos::new(0, -60, 0), 5)
        );
        assert!(!ents.mob(bat).unwrap().has_restriction());
    });
}
