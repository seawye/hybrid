use crate::item::ItemStack;
use hybrid_base::Vec3;
use hybrid_base::random::LegacyRandom;
use hybrid_data::block::BlockState;
use hybrid_nbt::Compound;
use hybrid_world::entity::EntityId;

/// The kinds of minecart (`Minecart`, `MinecartChest`, …).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinecartKind {
    Plain,
    Chest,
    Hopper,
    Furnace,
    Tnt,
    CommandBlock,
    Spawner,
}

/// The kind data of a minecart.
#[derive(Clone, Debug, hybrid_macros::CutTracked)]
pub struct MinecartData {
    pub kind: MinecartKind,
    /// `DATA_ID_HURT`, `DATA_ID_HURTDIR`, `DATA_ID_DAMAGE`.
    pub hurt_time: i32,
    pub hurt_dir: i32,
    pub damage: f32,
    /// `DATA_ID_CUSTOM_DISPLAY_BLOCK` (`DisplayState`).
    pub display_state: Option<BlockState>,
    /// `DATA_ID_DISPLAY_OFFSET` (`DisplayOffset`).
    pub display_offset: i32,
    /// `flipped` (`FlippedRotation`).
    pub flipped: bool,
    pub on_rails: bool,
    /// `horizontalCollision` of the last move.
    pub horizontal_collision: bool,
    /// `verticalCollision` of the last move.
    pub vertical_collision: bool,
    /// `firstTick` (saved as `HasTicked`).
    pub first_tick: bool,
    /// `wasTouchingWater` / lava after the last fluid update, and whether that update kept a
    /// fluid tracker (the next one applies currents then too).
    pub in_water: bool,
    pub in_lava: bool,
    pub fluid_tracked: bool,
    pub fall_distance: f64,
    pub steps: crate::state::motion::StepDistance,
    /// `remainingFireTicks`: lava and fire set it, water and rain clear it; a minecart never
    /// ticks it down (`AbstractMinecart.tick` skips `Entity.baseTick`).
    pub fire_ticks: i32,
    pub(crate) stuck: Vec3,
    /// Custom name, encoded like the `custom_name` component.
    pub custom_name: Option<Box<[u8]>>,
    /// `tickCount`.
    pub tick_count: i32,
    /// The entity's own random.
    pub random: LegacyRandom,
    /// The slots of chest and hopper minecarts.
    pub items: crate::state::cut::Tracked<Vec<ItemStack>>,
    /// `LootTable` and `LootTableSeed` until the loot is rolled
    /// ([`crate::block::chest_loot::unpack_entity`]).
    pub loot_table: crate::state::cut::Tracked<Option<(String, i64)>>,
    /// Hopper minecart: `enabled` (off on a powered activator rail) and
    /// `consumedItemThisFrame`.
    pub enabled: bool,
    pub consumed_item: bool,
    /// Furnace minecart: `fuel` ticks, `push` and `DATA_ID_FUEL`.
    pub fuel: i32,
    pub push: Vec3,
    pub has_fuel: bool,
    /// TNT minecart: `fuse` (-1 unprimed), `explosion_power`, `explosion_speed_factor` and the
    /// entity that ignited it.
    pub fuse: i32,
    pub explosion_power: f32,
    pub explosion_speed_factor: f32,
    pub ignited_by: Option<EntityId>,
    /// Command block minecart: its `BaseCommandBlock` and `lastActivated`.
    pub command: crate::state::block::technical::command_block::BaseCommandBlock,
    pub last_activated: i32,
    /// What the kind saves that is not simulated (command block output).
    pub extra: crate::state::cut::Tracked<Compound>,
    /// Spawner minecart: its `BaseSpawner`.
    pub spawner: Option<Box<crate::state::block::spawner::MobSpawner>>,
    /// `NewMinecartBehavior.lerpSteps`: the steps since the tracker last sent them (only with
    /// the experiment).
    pub lerp_steps: Vec<LerpStep>,
}

/// `NewMinecartBehavior.MinecartStep`: one step of a minecart along its track, as clients
/// interpolate it (`move_minecart_along_track`).
#[derive(Clone, Copy, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct LerpStep {
    pub pos: Vec3,
    pub movement: Vec3,
    pub y_rot: f32,
    pub x_rot: f32,
    pub weight: f32,
}
