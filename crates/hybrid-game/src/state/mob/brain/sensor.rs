use crate::state::callback::Tick;
use crate::state::mob::brain::memory::MemoryType;
use hybrid_world::entity::EntityId;

/// Which entities a [`SensorKind::Mob`] sensor looks for, and when it is ready.
pub type MobTest = fn(&Tick<'_, '_>, EntityId) -> bool;

/// The sensor types.
#[derive(Clone, Copy, Debug)]
pub enum SensorKind {
    /// `NEAREST_ITEMS`.
    NearestItems,
    /// `NEAREST_LIVING_ENTITIES`.
    NearestLivingEntities,
    /// `NEAREST_PLAYERS`.
    NearestPlayers,
    /// `HURT_BY`.
    HurtBy,
    /// `NEAREST_ADULT`: the nearest visible adult of the own type.
    NearestAdult,
    /// `NEAREST_ADULT_ANY_TYPE`: of `#followable_friendly_mobs`.
    NearestAdultAnyType,
    /// `IS_IN_WATER`.
    IsInWater,
    /// `TemptingSensor`: an item tag, or the animal's food (`None`).
    Tempting(Option<hybrid_data::tags::ItemTag>),
    /// `MobSensor(scanRate, mobTest, readyTest, memory, ttl)`.
    Mob {
        scan_rate: i32,
        test: MobTest,
        ready: fn(&Tick<'_, '_>) -> bool,
        memory: MemoryType,
        ttl: i32,
    },
    /// A family sensor.
    Fam(FamSensor),
}

/// A family sensor.
#[derive(Clone, Copy, Debug)]
pub enum FamSensor {
    Brainy(crate::state::mob::fam::brainy::Sensor),
    Mount(crate::state::mob::fam::mount::Sensor),
    Village(crate::state::mob::fam::village::ai::Sensor),
    Warden(crate::state::mob::boss::warden::ai::Sensor),
}

/// A sensor with its countdown.
#[derive(Clone, Copy, Debug)]
pub struct SensorState {
    pub kind: SensorKind,
    pub scan_rate: i32,
    pub time_to_tick: i64,
}
