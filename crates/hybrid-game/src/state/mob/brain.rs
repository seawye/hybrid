use crate::state::mob::brain::behavior::{Behavior, Status};
use crate::state::mob::brain::memory::{MEMORY_COUNT, MemoryStatus, MemoryType, Slot};
use crate::state::mob::brain::sensor::SensorState;
use hybrid_base::random::LegacyRandom;

/// `Activity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Activity {
    Core,
    Idle,
    Work,
    Play,
    Rest,
    Meet,
    Panic,
    Raid,
    PreRaid,
    Hide,
    Fight,
    Celebrate,
    AdmireItem,
    Avoid,
    Ride,
    PlayDead,
    LongJump,
    Ram,
    Tongue,
    Swim,
    LaySpawn,
    Sniff,
    Investigate,
    Roar,
    Emerge,
    Dig,
}

/// A schedule: the activity of each part of the day (`Timeline` keyframes of the
/// `villager_activity` attribute).
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    /// `(day time, activity)` sorted by time.
    pub keyframes: Vec<(i32, Activity)>,
}

/// One behaviour in the brain's arena.
#[derive(Clone, Debug)]
pub struct Node {
    pub behavior: Behavior,
    /// `endTimestamp` of timed behaviours.
    pub end: i64,
    pub min_duration: i32,
    pub max_duration: i32,
    /// Children of gates and sequences: node index, weight and the shuffle key.
    pub children: Vec<Child>,
    /// The own random of a shuffled gate (`ShufflingList.random`), seeded at its first
    /// shuffle ([`crate::seeds::Seeds::shuffle_seed`]): nothing draws from it before.
    pub random: Option<Box<LegacyRandom>>,
}

/// A child of a gate (`ShufflingList.WeightedEntry`).
#[derive(Clone, Copy, Debug)]
pub struct Child {
    pub node: u16,
    pub weight: i32,
    pub rand_weight: f64,
}

/// An activity's requirements and the memories erased when it stops.
#[derive(Clone, Debug)]
pub(crate) struct ActivityData {
    pub(crate) activity: Activity,
    pub(crate) requirements: Vec<(MemoryType, MemoryStatus)>,
    pub(crate) erase_when_stopped: Vec<MemoryType>,
}

/// `Brain`.
#[derive(Clone, Debug)]
pub struct Brain {
    /// Memory type → slot index (`u8::MAX`: not registered).
    pub(crate) index: [u8; MEMORY_COUNT],
    pub slots: Vec<Slot>,
    pub sensors: Vec<SensorState>,
    pub nodes: Vec<Node>,
    /// The status of each node, apart from the nodes: the scans over all behaviours of a tick
    /// read one small array instead of one cache line per node (#592).
    pub(crate) status: Vec<Status>,
    /// `availableBehaviorsByPriority`: `(priority, activity, node)` sorted by priority.
    pub(crate) by_priority: Vec<(i32, Activity, u16)>,
    pub(crate) activities: Vec<ActivityData>,
    pub(crate) core: u32,
    pub(crate) active: u32,
    pub(crate) default_activity: Activity,
    pub schedule: Option<Schedule>,
    pub(crate) last_schedule_update: i64,
    pub(crate) running: Vec<u16>,
    /// Whether the behaviour being stopped timed out (`Behavior.timedOut` in `stop`).
    pub stop_timed_out: bool,
}

/// A brain's memories name entities and positions, never stacks.
impl crate::state::cut::CutState for Brain {}
pub(crate) mod behavior;
pub(crate) mod memory;
pub(crate) mod sensor;
