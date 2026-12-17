/// The activation group of a mob kind: each has its own range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Animals,
    Monsters,
    Raiders,
    Misc,
    Water,
    Villagers,
    Flying,
}

/// The wake-up plan of one group (`wake-up-inactive.<group>-*`): one wake-up per tick on
/// average, up to `max_per_tick` in one tick when earlier ticks woke none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WakeUp {
    /// Mobs of the group woken up in one tick at most; 0 = none.
    pub max_per_tick: u16,
    /// Ticks a mob must have been inactive before it may be woken up.
    pub every: u32,
    /// Ticks a woken up mob stays active.
    pub ticks: u32,
}

/// The activation range rules of a world. The default is off (Vanilla).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActivationSettings {
    /// Range in blocks by [`Group`]; 0 = the group is always active.
    pub ranges: [u16; Group::COUNT],
    /// The wake-up plan by [`Group`].
    pub wake_up: [WakeUp; Group::COUNT],
    /// Ticks of inactivity after which a working villager becomes active; 0 = never.
    pub villager_work_after: u32,
    /// Ticks a working villager then stays active.
    pub villager_work_for: u32,
    /// Panicking villagers stay active.
    pub villager_panic: bool,
    /// Ticks between the goal and target selector runs of an inactive mob between its full
    /// ticks; `None` = none.
    pub goal_throttle: Option<u32>,
    /// Dynamic activation (`performance.activation-range.dynamic`); `None` = off.
    pub dynamic: Option<Dynamic>,
}

/// Dynamic activation: active mobs away from players think less often.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dynamic {
    /// Blocks from the nearest player within which mobs always think.
    pub start_distance: u16,
    /// Most ticks between two thinking ticks.
    pub max_interval: u8,
    /// The squared distance shifted right by this is the interval.
    pub distance_shift: u8,
}
