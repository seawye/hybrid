use crate::item::ItemStack;
use hybrid_base::Vec3;
use hybrid_base::random::LegacyRandom;
use hybrid_data::entity::EntityTypeId;

/// A boat type: its entity type, whether it is a raft and whether it has a chest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoatKind {
    pub kind: EntityTypeId,
    pub raft: bool,
    pub chest: bool,
}

/// `AbstractBoat.Status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    InWater,
    UnderWater,
    UnderFlowingWater,
    OnLand,
    InAir,
    /// Not computed yet (`null` before the first tick).
    #[default]
    Unset,
}

/// The kind data of a boat.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct BoatData {
    pub kind: BoatKind,
    pub status: Status,
    pub old_status: Status,
    pub out_of_control_ticks: f32,
    pub delta_rotation: f32,
    pub water_level: f64,
    pub land_friction: f32,
    pub last_yd: f64,
    /// `DATA_ID_HURT`, `DATA_ID_HURTDIR`, `DATA_ID_DAMAGE`.
    pub hurt_time: i32,
    pub hurt_dir: i32,
    pub damage: f32,
    /// `DATA_ID_PADDLE_LEFT` / `RIGHT`.
    pub paddles: (bool, bool),
    pub fall_distance: f64,
    /// Custom name (the `custom_name` component of the item it came from), encoded.
    pub custom_name: Option<Box<[u8]>>,
    pub tick_count: i32,
    /// The 27 slots of a chest boat or raft (empty for the others).
    pub items: crate::state::cut::Tracked<Vec<ItemStack>>,
    /// `LootTable` and `LootTableSeed` of a chest boat until the loot is rolled
    /// ([`crate::block::chest_loot::unpack_entity`]).
    pub loot_table: crate::state::cut::Tracked<Option<(String, i64)>>,
    /// `paddlePositions`: the paddle angles for the paddle sounds.
    pub paddle_positions: [f32; 2],
    /// The boat's own random (`Entity.random`).
    pub random: LegacyRandom,
    /// `DATA_ID_BUBBLE_TIME`, `isAboveBubbleColumn` and `bubbleColumnDirectionIsDown`.
    pub bubble_time: i32,
    pub above_bubble_column: bool,
    pub bubble_column_down: bool,
    /// A leash read from NBT until its holder is found (`delayedLeashInfo`).
    pub pending_leash: Option<crate::state::motion::LeashRef>,
    /// Bukkit's `lastLocation`: the tick count and place of the last `VehicleMoveEvent` check
    /// (only while a plugin listens).
    pub last_place: Option<(i32, crate::event::Place)>,
    /// `EntityFluidInteraction` after the last `baseTick`: touching water, eyes in water, and
    /// whether a fluid tracker is kept (the next update applies currents then too).
    pub in_water: bool,
    pub eye_in_water: bool,
    pub fluid_tracked: bool,
    /// `isInLava` after the last fluid update.
    pub in_lava: bool,
    /// `remainingFireTicks`: the boat burns down like any entity (`Entity.baseTick`).
    pub fire_ticks: i32,
    /// `stuckSpeedMultiplier` of cobweb and powder snow for the next move the server makes.
    pub(crate) stuck: Vec3,
    /// `Entity.firstTick`: true until the end of the first `baseTick` of this entity object
    /// (also after a load).
    pub first_tick: bool,
    pub steps: crate::state::motion::StepDistance,
}
