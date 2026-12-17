use super::super::is_water;
use super::*;
use hybrid_base::RandomSource;
use hybrid_base::hash::FxHashMap;
use hybrid_data::block::ids;
use hybrid_data::block::property::DOUBLE_BLOCK_HALF;
use hybrid_data::block::values::DoubleBlockHalf;

struct Flat;
impl Blocks for Flat {
    fn state(&self, pos: BlockPos) -> BlockState {
        if pos.y < 64 || (pos.y == 64 && pos.x == 3 && pos.z <= 2) {
            ids::STONE.default_state()
        } else {
            BlockState::AIR
        }
    }
}

/// A pool: water from y 60 to 63 for x in 0..10, z in -3..=3, stone around and below.
struct Pool;
impl Blocks for Pool {
    fn state(&self, pos: BlockPos) -> BlockState {
        let inside = (0..10).contains(&pos.x) && (-3..=3).contains(&pos.z);
        if inside && (60..=63).contains(&pos.y) {
            ids::WATER.default_state()
        } else if pos.y < 64 {
            ids::STONE.default_state()
        } else {
            BlockState::AIR
        }
    }
}

/// A gap: ground at y 63 for x <= 2 and x >= 8, nothing in between down to the void.
struct Gap;
impl Blocks for Gap {
    fn state(&self, pos: BlockPos) -> BlockState {
        if pos.y == 63 && (pos.x <= 2 || pos.x >= 8) {
            ids::STONE.default_state()
        } else {
            BlockState::AIR
        }
    }
}

/// A wall at x = 3 with a closed oak door at z = 0.
struct Door;
impl Blocks for Door {
    fn state(&self, pos: BlockPos) -> BlockState {
        if pos.y < 64 {
            return ids::STONE.default_state();
        }
        if pos.x == 3 && pos.y <= 66 {
            if pos.z == 0 && pos.y <= 65 {
                let door = ids::OAK_DOOR.default_state();
                let half = if pos.y == 64 {
                    DoubleBlockHalf::Lower
                } else {
                    DoubleBlockHalf::Upper
                };
                return door.set(DOUBLE_BLOCK_HALF, half);
            }
            return ids::STONE.default_state();
        }
        BlockState::AIR
    }
}

/// A random world in x and z -24..24, y 56..72 (across a section border), stone below,
/// air above; `epoch` is its read epoch.
struct Random {
    id: u64,
    epoch: u64,
    blocks: Vec<BlockState>,
}

impl Random {
    const MIN: BlockPos = BlockPos {
        x: -24,
        y: 56,
        z: -24,
    };

    fn new(id: u64, random: &mut LegacyRandom) -> Random {
        let palette = [
            ids::STONE.default_state(),
            ids::WATER.default_state(),
            ids::LAVA.default_state(),
            ids::OAK_FENCE.default_state(),
            ids::OAK_DOOR.default_state(),
            ids::IRON_DOOR.default_state(),
            ids::MAGMA_BLOCK.default_state(),
            ids::CACTUS.default_state(),
            ids::SWEET_BERRY_BUSH.default_state(),
            ids::HONEY_BLOCK.default_state(),
            ids::POWDER_SNOW.default_state(),
            ids::OAK_TRAPDOOR.default_state(),
            ids::RAIL.default_state(),
            ids::OAK_SLAB.default_state(),
            ids::OAK_STAIRS.default_state(),
            ids::FIRE.default_state(),
            ids::OAK_LEAVES.default_state(),
            ids::SNOW.default_state(),
            ids::CAMPFIRE.default_state(),
            ids::COBWEB.default_state(),
        ];
        let blocks = (0..48 * 48 * 16)
            .map(|_| match random.next_int_bounded(100) {
                0..60 => BlockState::AIR,
                60..85 => palette[0],
                // Even worlds: no block that alarms `checkNeighbourBlocks`.
                _ if id.is_multiple_of(2) => {
                    let calm = [0, 3, 4, 5, 11, 12, 13, 14, 16, 17, 19];
                    palette[calm[usize::try_from(random.next_int_bounded(11)).unwrap_or(0)]]
                }
                _ => palette[usize::try_from(random.next_int_bounded(20)).unwrap_or(0)],
            })
            .collect();
        Random {
            id,
            epoch: 0,
            blocks,
        }
    }

    fn index(pos: BlockPos) -> Option<usize> {
        let (x, y, z) = (
            pos.x - Self::MIN.x,
            pos.y - Self::MIN.y,
            pos.z - Self::MIN.z,
        );
        if (0..48).contains(&x) && (0..16).contains(&y) && (0..48).contains(&z) {
            usize::try_from((y * 48 + z) * 48 + x).ok()
        } else {
            None
        }
    }
}

impl Blocks for Random {
    fn state(&self, pos: BlockPos) -> BlockState {
        match Self::index(pos) {
            Some(i) => self.blocks[i],
            None if pos.y < Self::MIN.y => ids::STONE.default_state(),
            None => BlockState::AIR,
        }
    }

    fn read_epoch(&self) -> Option<(u64, u64)> {
        Some((self.id, self.epoch))
    }

    fn section_may_contain(
        &self,
        x: i32,
        y: i32,
        z: i32,
        test: &dyn Fn(BlockState) -> bool,
    ) -> bool {
        (0..4096).any(|i| {
            let pos = BlockPos::new(
                x * 16 + (i & 15),
                y * 16 + (i >> 8),
                z * 16 + ((i >> 4) & 15),
            );
            test(self.state(pos))
        })
    }
}

/// The node index finds what a map finds, across searches and while it grows.
#[test]
fn node_index_is_a_map() {
    let mut random = LegacyRandom::new(7);
    let mut index = NodeIndex::default();
    for search in 0..50 {
        index.begin();
        let mut map: FxHashMap<i64, u32> = FxHashMap::default();
        let count = 100 + random.next_int_bounded(20_000);
        for _ in 0..count {
            let pos = BlockPos::new(
                random.next_int_bounded(64) - 32,
                random.next_int_bounded(16),
                random.next_int_bounded(64) - 32,
            );
            let next = u32::try_from(map.len()).unwrap_or(NONE);
            let expected = *map.entry(pos.as_long()).or_insert(next);
            assert_eq!(
                index.get_or_insert(pos.as_long(), next),
                expected,
                "{search}"
            );
        }
    }
}

/// Paths with the facts kept across searches equal paths computed from the blocks alone,
/// over many random worlds, mobs, starts and goals, also after blocks change.
#[test]
fn kept_facts_give_the_same_paths() {
    let game_data: Option<&hybrid_gamedata::GameData> = None;
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut random = LegacyRandom::new(318);
    let mut kept = PathFinder::new();
    let water_ok = [(PathType::Water, 0.0), (PathType::Fence, 2.0)];
    let mut reached = 0;
    for world in 0..40 {
        let mut blocks = Random::new(world + 1, &mut random);
        for round in 0..60 {
            if round % 20 == 19 {
                // Some blocks change: a new read epoch.
                for _ in 0..=199 * (world % 3) {
                    let i = usize::try_from(random.next_int_bounded(48 * 48 * 16)).unwrap_or(0);
                    blocks.blocks[i] = if blocks.blocks[i].is_air() {
                        ids::WATER.default_state()
                    } else {
                        BlockState::AIR
                    };
                }
                blocks.epoch += 1;
            }
            let coord = |random: &mut LegacyRandom| random.next_int_bounded(44) - 22;
            let pos = Vec3::new(
                f64::from(coord(&mut random)) + 0.5,
                72.0,
                f64::from(coord(&mut random)) + 0.5,
            );
            let (width, height) = match round % 4 {
                0 => (0.6, 1.95),
                1 => (1.4, 0.9),
                2 => (0.4, 0.7),
                _ => (0.9, 1.4),
            };
            let half = f64::from(width) / 2.0;
            let aabb = Aabb::new(
                pos.x - half,
                pos.y,
                pos.z - half,
                pos.x + half,
                pos.y + f64::from(height),
                pos.z + half,
            );
            let mut mob = PathMob::walking(pos, aabb, width, height);
            mob.on_ground = false;
            mob.can_float = round % 3 == 0;
            mob.can_open_doors = round % 5 == 0;
            mob.can_walk_over_fences = round % 7 == 0;
            mob.max_up_step = if round % 6 == 0 { 1.0 } else { 0.6 };
            let targets: Vec<BlockPos> = (0..=round % 2)
                .map(|_| {
                    BlockPos::new(
                        coord(&mut random),
                        56 + random.next_int_bounded(16),
                        coord(&mut random),
                    )
                })
                .collect();
            let malus: &MalusTable = if round % 2 == 0 { &[] } else { &water_ok };
            let search = Search {
                max_path_length: 24.0,
                reach_range: round % 3,
                max_visited_nodes: 400,
                malus,
                min_y: -64,
            };
            let seed = i64::from(round);
            let with_kept = kept.find_path(
                game_data,
                &blocks,
                &mob,
                &targets,
                search,
                &mut LegacyRandom::new(seed),
            );
            let plain = PathFinder::new().find_path_in(
                data,
                &blocks,
                None,
                None,
                &mob,
                &targets,
                search,
                &mut LegacyRandom::new(seed),
            );
            assert_eq!(with_kept, plain, "world {world} round {round}");
            reached += usize::from(plain.is_some_and(|p| p.reached && p.nodes.len() > 3));
        }
    }
    assert!(reached > 100, "too few real paths: {reached}");
}

fn mob(pos: Vec3) -> PathMob {
    let aabb = Aabb::new(
        pos.x - 0.3,
        pos.y,
        pos.z - 0.3,
        pos.x + 0.3,
        pos.y + 1.95,
        pos.z + 0.3,
    );
    PathMob::walking(pos, aabb, 0.6, 1.95)
}

fn search(malus: &MalusTable) -> Search<'_> {
    Search {
        max_path_length: 16.0,
        reach_range: 0,
        max_visited_nodes: 512,
        malus,
        min_y: -64,
    }
}

fn find(
    data: Option<&hybrid_gamedata::GameData>,
    blocks: &dyn Blocks,
    mob: &PathMob,
    to: BlockPos,
    malus: &MalusTable,
) -> Path {
    let mut finder = PathFinder::new();
    let mut random = LegacyRandom::new(1);
    finder
        .find_path(data, blocks, mob, &[to], search(malus), &mut random)
        .unwrap_or_else(|| panic!("no start"))
}

#[test]
fn finds_a_path_over_a_step() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let path = find(
        data,
        &Flat,
        &mob(Vec3::new(0.5, 64.0, 0.5)),
        BlockPos::new(6, 64, 0),
        &[],
    );
    assert!(path.reached);
    assert_eq!(
        path.nodes.first().map(PathNode::pos),
        Some(BlockPos::new(0, 64, 0))
    );
    assert_eq!(
        path.nodes.last().map(PathNode::pos),
        Some(BlockPos::new(6, 64, 0))
    );
    // The wall at x = 3 is one block high: the path jumps on it.
    assert!(path.nodes.iter().any(|n| n.y == 65));
}

#[test]
fn walkable_ground_and_open_air() {
    assert_eq!(path_type_static(&Flat, -64, 0, 64, 0), PathType::Walkable);
    assert_eq!(path_type_static(&Flat, -64, 0, 66, 0), PathType::Open);
    assert_eq!(path_type_static(&Flat, -64, 0, 63, 0), PathType::Blocked);
}

#[test]
fn fish_swim_through_water_only() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let pos = Vec3::new(1.5, 61.0, 0.5);
    let aabb = Aabb::new(
        pos.x - 0.25,
        pos.y,
        pos.z - 0.25,
        pos.x + 0.25,
        pos.y + 0.3,
        pos.z + 0.25,
    );
    let mut fish = PathMob::walking(pos, aabb, 0.5, 0.3);
    fish.evaluator = Evaluator::Swim { breaching: false };
    fish.in_water = true;
    fish.can_pass_doors = false;
    let path = find(data, &Pool, &fish, BlockPos::new(8, 61, 0), &[]);
    assert!(path.reached);
    assert!(
        path.nodes
            .iter()
            .all(|n| (60..=63).contains(&n.y) && is_water(Pool.state(n.pos())))
    );
    // Out of the water is never a node.
    let out = find(data, &Pool, &fish, BlockPos::new(8, 66, 0), &[]);
    assert!(!out.reached);
    assert!(out.nodes.iter().all(|n| n.y <= 63));
}

#[test]
fn dolphins_breach_the_surface() {
    assert_eq!(
        PathFinder::swim_type_of_mob(
            &Eval {
                blocks: &Pool,
                statics: None,
                world: None,
                mob: &mob(Vec3::new(1.5, 61.0, 0.5)),
                search: search(&[]),
                entity_width: 1,
                entity_height: 1,
                entity_depth: 1,
            },
            1,
            64,
            0
        ),
        PathType::Breach
    );
}

#[test]
fn flyers_cross_a_gap() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let pos = Vec3::new(1.5, 64.0, 0.5);
    let aabb = Aabb::new(
        pos.x - 0.25,
        pos.y,
        pos.z - 0.25,
        pos.x + 0.25,
        pos.y + 0.9,
        pos.z + 0.25,
    );
    let mut parrot = PathMob::walking(pos, aabb, 0.5, 0.9);
    parrot.evaluator = Evaluator::Fly;
    let path = find(data, &Gap, &parrot, BlockPos::new(9, 64, 0), &[]);
    assert!(path.reached);
    // A walker cannot: the gap is deeper than its fall distance.
    let walker = find(data, &Gap, &mob(pos), BlockPos::new(9, 64, 0), &[]);
    assert!(!walker.reached);
}

#[test]
fn amphibious_mobs_walk_into_the_water_and_swim() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let pos = Vec3::new(12.5, 64.0, 0.5);
    let aabb = Aabb::new(
        pos.x - 0.6,
        pos.y,
        pos.z - 0.6,
        pos.x + 0.6,
        pos.y + 0.4,
        pos.z + 0.6,
    );
    let mut turtle = PathMob::walking(pos, aabb, 1.2, 0.4);
    turtle.evaluator = Evaluator::Amphibious {
        prefers_shallow: false,
        frog: false,
    };
    let path = find(data, &Pool, &turtle, BlockPos::new(3, 61, 0), &[]);
    assert!(path.reached);
    assert!(path.nodes.iter().any(|n| n.y < 63));
    // The amphibious evaluator treats water as free.
    let walker = find(data, &Pool, &mob(pos), BlockPos::new(3, 61, 0), &[]);
    assert!(!walker.reached);
}

#[test]
fn doors_need_opening() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let pos = Vec3::new(1.5, 64.0, 0.5);
    let closed = find(data, &Door, &mob(pos), BlockPos::new(5, 64, 0), &[]);
    assert!(!closed.reached);
    let mut villager = mob(pos);
    villager.can_open_doors = true;
    let open = find(data, &Door, &villager, BlockPos::new(5, 64, 0), &[]);
    assert!(open.reached);
    assert!(
        open.nodes
            .iter()
            .any(|n| n.pos() == BlockPos::new(3, 64, 0) && n.kind == PathType::WalkableDoor)
    );
}

#[test]
fn pathfindable_by_type() {
    let water = ids::WATER.default_state();
    assert!(is_pathfindable(water, Computation::Water));
    assert!(is_pathfindable(BlockState::AIR, Computation::Air));
    assert!(!is_pathfindable(
        ids::STONE.default_state(),
        Computation::Air
    ));
    assert!(!is_pathfindable(
        ids::OAK_DOOR.default_state(),
        Computation::Water
    ));
}
