use hybrid_base::Aabb;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::slot_map::{RawKey, SlotKey};
use hybrid_data::block::ids;

use super::*;
use crate::mob::physics::Blocks;

/// Stone below y 64 with pillars and walls of up to three blocks.
struct Pillars;

impl Blocks for Pillars {
    fn state(&self, pos: BlockPos) -> BlockState {
        let h = (pos.x.wrapping_mul(73_856_093) ^ pos.z.wrapping_mul(19_349_663)) & 15;
        if pos.y < 64 || (h < 3 && pos.y < 64 + h + 1) {
            ids::STONE.default_state()
        } else {
            BlockState::AIR
        }
    }

    fn read_epoch(&self) -> Option<(u64, u64)> {
        Some((1, 0))
    }
}

/// The deferred searches give the paths of inline searches, whatever the number of lanes.
#[test]
fn lanes_give_the_inline_paths() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut random = LegacyRandom::new(328);
    let requests: Vec<PathRequest> = (0..60_u32)
        .map(|i| {
            let coord = |r: &mut LegacyRandom| f64::from(r.next_int_bounded(40) - 20) + 0.5;
            let pos = Vec3::new(coord(&mut random), 64.0, coord(&mut random));
            let aabb = Aabb::new(
                pos.x - 0.3,
                pos.y,
                pos.z - 0.3,
                pos.x + 0.3,
                pos.y + 1.95,
                pos.z + 0.3,
            );
            let target = BlockPos::new(
                random.next_int_bounded(40) - 20,
                64,
                random.next_int_bounded(40) - 20,
            );
            PathRequest {
                owner: hybrid_world::entity::EntityId::from_raw(
                    RawKey::from_bits(1 << 32 | 1).expect("live key"),
                ),
                ticket: i,
                moving: i % 2 == 0,
                mob: PathMob::walking(pos, aabb, 0.6, 1.95),
                targets: vec![target],
                search: Search {
                    max_path_length: 35.0,
                    reach_range: 0,
                    max_visited_nodes: 560,
                    malus: &[],
                    min_y: -64,
                },
                random: LegacyRandom::new(i64::from(i)),
                reserved: None,
            }
        })
        .collect();
    let inline: Vec<(Option<Path>, u64)> = requests
        .iter()
        .map(|r| {
            let mut finder = path::PathFinder::new();
            let mut random = r.random.clone();
            let path = finder.find_path(data, &Pillars, &r.mob, &r.targets, r.search, &mut random);
            (path, finder.take_visited())
        })
        .collect();
    assert!(inline.iter().filter(|(p, _)| p.is_some()).count() > 40);
    let mut queue = PathQueue {
        requests,
        ..PathQueue::default()
    };
    for threads in [1, 3, 4] {
        let (requests, lanes) = queue.lanes(threads);
        for lane in lanes.iter_mut() {
            lane.run(data, requests, &Pillars);
        }
        let n = lanes.len();
        for (i, expected) in inline.iter().enumerate() {
            assert_eq!(
                &lanes[i % n].results[i / n],
                expected,
                "{threads} lanes, {i}"
            );
        }
    }
}

/// A spider in the air finds no path (`createPath` needs `canUpdatePath`). Only
/// `WallClimberNavigation.moveTo(entity, speed)` (reach 1) then climbs straight at the entity's
/// speed; `MeleeAttackGoal`'s plain `moveTo(entity, 0, speed)` fails and keeps the speed of the
/// last path.
#[test]
fn a_spider_without_a_path_climbs_only_in_its_own_move_to() {
    use crate::mob::fam::SpawnReason;
    use crate::mob::{Kind, MobData, Tick};
    for (reach, moved, speed) in [(0, false, 0.8), (1, true, 1.0)] {
        let mut level = crate::level::tests::flat_level();
        let mob = MobData::new(Kind::Spider, 1);
        let at = Vec3::new(0.5, -58.5, 0.5);
        let id = crate::mob::spawn::add_mob(&mut level, mob, at, 0.0, SpawnReason::Natural);
        crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
            let mut t = Tick {
                level,
                ents,
                env,
                cx,
                id,
            };
            t.mob().nav.speed_modifier = 0.8;
            let target = Vec3::new(4.5, -60.0, 0.5);
            assert_eq!(
                move_to_entity(&mut t, target, reach, 1.0),
                moved,
                "reach {reach}"
            );
            let nav = &t.mob_ref().nav;
            assert!(nav.path.is_none(), "reach {reach}");
            assert_eq!(
                nav.speed_modifier.to_bits(),
                f64::to_bits(speed),
                "reach {reach}"
            );
        });
    }
}
