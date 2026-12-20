use crate::item::ItemStack;
use hybrid_base::{BlockPos, Vec3};

/// The kind data of an item entity.
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent flags of Vanilla's ItemEntity and Entity fields"
)]
pub struct ItemData {
    /// The stack (`DATA_ITEM`).
    pub stack: crate::state::cut::Tracked<ItemStack>,
    /// Ticks lived.
    pub age: i16,
    /// Ticks until it can be picked up.
    pub pickup_delay: i16,
    /// Who threw it.
    pub thrower: Option<u128>,
    /// Only this player may pick it up (`target`).
    pub target: Option<u128>,
    /// `tickCount`.
    pub tick_count: u32,
    /// `health`: explosions and fire wear it down from 5.
    pub health: i16,
    /// `remainingFireTicks`.
    pub fire_ticks: i32,
    /// The 48-bit state of the item's own random (`Entity.random`, not saved: a loaded item
    /// gets a fresh one).
    pub random: i64,
    /// `wasTouchingWater`: the item touched water at its last fluid update (not saved).
    pub in_water: bool,
    /// The last fluid update kept a fluid tracker (not saved; see `FluidContact::tracked`).
    pub fluid_tracked: bool,
    /// `stuckSpeedMultiplier`: a cobweb or powder snow slows the next move (not saved).
    pub stuck: Vec3,
    /// `finalMovementsThisTick`: the way of the last move, walked again while the item rests
    /// (`applyEffectsFromBlocksForLastMovements`; not saved).
    pub last_movement: Option<crate::state::motion::Movement>,
    /// `fallDistance` (not saved).
    pub fall_distance: f64,
    /// `noPhysics`: the item was inside a block at its last tick and moves without
    /// collisions, also when a piston pushes it (not saved).
    pub no_physics: bool,
    /// `mainSupportingBlockPos`: the block the item stands on (not saved).
    pub supporting: Option<BlockPos>,
    /// `onGroundNoBlocks`: on the ground without a block below (not saved).
    pub ground_no_blocks: bool,
    /// `CustomName`, encoded as the network's text component.
    pub custom_name: Option<Box<[u8]>>,
}
