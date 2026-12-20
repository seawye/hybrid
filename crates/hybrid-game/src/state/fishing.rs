use hybrid_world::entity::EntityId;

/// `FishHookState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HookState {
    #[default]
    Flying,
    HookedInEntity,
    Bobbing,
}

/// The state of a fishing bobber.
#[derive(Clone, Debug, Default, PartialEq, hybrid_macros::CutTracked)]
pub struct Bobber {
    pub state: HookState,
    pub biting: bool,
    pub open_water: bool,
    /// Ticks on the ground (`life`).
    pub ground_life: i32,
    pub nibble: i32,
    pub time_until_lured: i32,
    pub time_until_hooked: i32,
    pub out_of_water_time: i32,
    pub fish_angle: f32,
    pub luck: i32,
    pub lure_speed: i32,
    /// `hookedIn`.
    pub hooked: Option<EntityId>,
    /// The hooked entity's network id plus one (`DATA_HOOKED_ENTITY`).
    pub hooked_network: i32,
    /// The state of `synchronizedRandom` (`RandomSource.create(0)`, reseeded only before the
    /// biting dip in water).
    pub synced_state: i64,
}
