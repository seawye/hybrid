use hybrid_base::hash::FxHashMap;
use hybrid_base::{Aabb, BlockPos, Vec3};

/// `PathType` with its default malus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PathType {
    Blocked,
    Open,
    Walkable,
    WalkableDoor,
    DropDown,
    PowderSnow,
    OnTopOfPowderSnow,
    Fence,
    Lava,
    Water,
    WaterBorder,
    Rail,
    UnpassableRail,
    FireInNeighbor,
    Fire,
    DamagingInNeighbor,
    Damaging,
    DoorOpen,
    DoorWoodClosed,
    DoorIronClosed,
    Breach,
    Leaves,
    Sticky,
    AvoidInAir,
    DamageCautious,
    OnTopOfDropDown,
    BigMobsCloseToDanger,
}

/// The node evaluator of a search (`NodeEvaluator` subclasses).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Evaluator {
    /// `WalkNodeEvaluator`.
    #[default]
    Walk,
    /// `SwimNodeEvaluator(allowBreaching)`.
    Swim { breaching: bool },
    /// `FlyNodeEvaluator`.
    Fly,
    /// `AmphibiousNodeEvaluator(prefersShallowSwimming)`; `frog` is the frog's evaluator
    /// (`#frog_prefer_jump_to` blocks count as open, the start in water is the box bottom).
    Amphibious { prefers_shallow: bool, frog: bool },
}

/// What the path finder needs to know about the mob.
#[derive(Clone, Copy, Debug)]
pub struct PathMob {
    /// The node evaluator.
    pub evaluator: Evaluator,
    /// `canWalkOverFences`.
    pub can_walk_over_fences: bool,
    /// `canStandOnFluid(lava)` (striders).
    pub stands_on_lava: bool,
    /// `level.getSeaLevel()` (shallow swimming).
    pub sea_level: i32,
    pub pos: Vec3,
    pub aabb: Aabb,
    pub width: f32,
    pub height: f32,
    pub on_ground: bool,
    pub max_up_step: f32,
    pub max_fall_distance: i32,
    /// `isInFloatableFluid` (water).
    pub in_water: bool,
    pub can_float: bool,
    pub can_open_doors: bool,
    pub can_pass_doors: bool,
    /// The creaking heart a creaking keeps near (`Creaking.HomeNodeEvaluator`): blocks more
    /// than 32 blocks from it are blocked unless the mob is even farther.
    pub home: Option<BlockPos>,
    /// The warden's path finder: the step cost between nodes ignores Y
    /// (`Node.distanceToXZ` in its `PathFinder.distance`).
    pub xz_distance: bool,
}

/// The malus overrides a mob kind sets: `(type, cost)`.
pub type MalusTable = [(PathType, f32)];

/// A node of a computed path.
#[derive(Clone, Copy, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct PathNode {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub kind: PathType,
}

/// `Path`: the nodes, the next node to walk to and the target.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct Path {
    pub nodes: Vec<PathNode>,
    pub next: usize,
    pub target: BlockPos,
    pub dist_to_target: f32,
    pub reached: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) z: i32,
    pub(crate) heap_idx: i32,
    pub(crate) g: f32,
    pub(crate) h: f32,
    pub(crate) f: f32,
    pub(crate) came_from: u32,
    pub(crate) closed: bool,
    pub(crate) walked: f32,
    pub(crate) cost_malus: f32,
    pub(crate) kind: PathType,
}

/// The reusable state of a path search (`PathFinder` + `WalkNodeEvaluator`). One per world;
/// a search leaves nothing behind but its result.
#[derive(Debug, Default)]
pub struct PathFinder {
    pub(crate) nodes: Vec<Node>,
    pub(crate) index: NodeIndex,
    pub(crate) heap: Vec<u32>,
    pub(crate) types: FxHashMap<i64, PathType>,
    pub(crate) collisions: FxHashMap<[u64; 6], bool>,
    pub(crate) boxes: Vec<Aabb>,
    /// The block states the running search has read.
    pub(crate) states: StateCache,
    /// Facts of positions kept across searches while the world's blocks stay the same.
    pub(crate) world: WorldCache,
    /// Nodes visited by searches since the last [`Self::take_visited`] (for budgets).
    pub(crate) visited: u64,
}

impl PathFinder {
    /// Back to [`PathFinder::default`]; a finder no search used since is left as it is.
    pub(crate) fn reset(&mut self) {
        if !self.is_unused() {
            *self = Self::default();
        }
    }

    /// Whether `self` is as [`PathFinder::default`] makes it, without memory of its own.
    fn is_unused(&self) -> bool {
        // Every field by name: a new one must say when it is unused.
        let PathFinder {
            nodes,
            index:
                NodeIndex {
                    slots: index,
                    stamp: index_stamp,
                    len,
                },
            heap,
            types,
            collisions,
            boxes,
            states:
                StateCache {
                    slots: states,
                    statics,
                    mob_types,
                    stamp: states_stamp,
                },
            world:
                WorldCache {
                    key,
                    cells,
                    table,
                    alarms,
                    used,
                },
            visited,
        } = self;
        nodes.capacity() == 0
            && index.capacity() == 0
            && heap.capacity() == 0
            && types.capacity() == 0
            && collisions.capacity() == 0
            && boxes.capacity() == 0
            && states.capacity() == 0
            && statics.capacity() == 0
            && mob_types.capacity() == 0
            && cells.capacity() == 0
            && table.capacity() == 0
            && alarms.capacity() == 0
            && key.is_none()
            && (*index_stamp, *len, *states_stamp, *used, *visited) == (0, 0, 0, 0, 0)
    }
}

/// The nodes of a search by position (`PathFinder.nodes`): open addressing with a stamp per
/// slot, so a new search starts without clearing the table.
#[derive(Debug, Default)]
pub(crate) struct NodeIndex {
    /// Position key, stamp of the search that wrote it, node.
    pub(crate) slots: Vec<(i64, u32, u32)>,
    pub(crate) stamp: u32,
    pub(crate) len: usize,
}

/// The block states one search has read, by position. A search asks for most blocks many
/// times (every walkable block looks at its 26 neighbours); the world does not change while
/// it runs. Vanilla's `PathTypeCache` plays this part.
#[derive(Debug, Default)]
pub(crate) struct StateCache {
    pub(crate) slots: Vec<std::cell::Cell<StateSlot>>,
    /// `getPathTypeStatic` by position: a walking search asks for most positions several
    /// times (each node checks the blocks of the mob's whole box, and every result looks at
    /// up to 24 neighbours).
    pub(crate) statics: Vec<std::cell::Cell<StaticSlot>>,
    /// `getCachedPathType` (the type of the mob's whole box) by position, in place of a map.
    pub(crate) mob_types: Vec<std::cell::Cell<StaticSlot>>,
    /// The running search; slots of earlier searches do not count.
    pub(crate) stamp: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StateSlot {
    pub(crate) pos: BlockPos,
    pub(crate) stamp: u32,
    pub(crate) state: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StaticSlot {
    pub(crate) pos: BlockPos,
    pub(crate) stamp: u32,
    pub(crate) kind: u8,
}

/// Facts of positions that depend only on the world's blocks (`getPathTypeStatic` and what
/// `getFloorLevel` reads), kept across searches as long as the blocks cannot have changed: the
/// key is the blocks' [`Blocks::read_epoch`], which moves on with every change to a chunk or a
/// block. Many mobs search through the same area in one tick; each position is computed once
/// per key instead of once per search, with the same result. In sections of 16³ positions, at
/// most [`WorldCache::SECTIONS`] of them (positions beyond are computed per search as before).
#[derive(Debug, Default)]
pub(crate) struct WorldCache {
    /// The read epoch and the world's minimum y the facts belong to.
    pub(crate) key: Option<(u64, u64, i32)>,
    /// Per position of an assigned section: the static path type + 1 in the low byte, the
    /// floor facts ([`PathFinder::floor_facts`]) in the high byte; 0 = not computed.
    pub(crate) cells: Vec<u16>,
    /// Open addressing table: section key and section number + 1 (0 = empty slot).
    pub(crate) table: Vec<(i64, u32)>,
    /// Per section number: whether a block in it may alarm [`check_neighbour_blocks`]
    /// (0 = not known yet, 1 = none can, 2 = one may).
    pub(crate) alarms: Vec<u8>,
    /// Sections assigned under the current key.
    pub(crate) used: u32,
}

/// The parameters of one search besides the mob.
#[derive(Clone, Copy, Debug)]
pub struct Search<'a> {
    pub max_path_length: f32,
    pub reach_range: i32,
    pub max_visited_nodes: i32,
    pub malus: &'a MalusTable,
    pub min_y: i32,
}
