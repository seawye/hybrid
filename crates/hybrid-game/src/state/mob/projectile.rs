use hybrid_base::Vec3;
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityId;

/// The kind data of an arrow or spectral arrow.
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct ArrowData {
    pub owner: Option<EntityId>,
    /// The owner's UUID (`EntityReference`): the owner is looked up again by it every tick,
    /// also after a reload or the owner's respawn.
    pub owner_uuid: Option<u128>,
    pub base_damage: f64,
    pub in_ground: bool,
    pub life: i32,
    pub shake: i32,
    pub crit: bool,
    /// The arrow left its owner's box (`leftOwner`).
    pub left_owner: bool,
    pub last_state: Option<BlockState>,
    pub tick_count: i32,
    /// `pickup`: 0 disallowed, 1 allowed, 2 creative only.
    pub pickup: u8,
    /// The state of its own random ([`LegacyRandom::state`]).
    pub random_state: i64,
    /// The knockback of the weapon's enchantments (Punch).
    pub knockback: f32,
    /// `remainingFireTicks`: a burning arrow (Flame, wither skeletons, lava, fire) sets what
    /// it hits on fire for 5 seconds.
    pub fire: i32,
    /// `wasTouchingWater`: the water contact `baseTick` found at the end of the last flying
    /// tick (`isInWater`).
    pub touching_water: bool,
    pub fluid_tracked: bool,
    /// The item it is picked up as (`pickupItemStack`): an arrow, a tipped arrow with its
    /// `potion_contents`, or a spectral arrow.
    pub item: crate::state::cut::Tracked<crate::item::ItemStack>,
    /// `inGroundTime`.
    pub in_ground_time: i32,
    /// The glowing ticks of a spectral arrow (`duration`).
    pub spectral_duration: i32,
    /// `hasBeenShot`: the `PROJECTILE_SHOOT` game event was posted.
    pub has_been_shot: bool,
    /// `PIERCE_LEVEL`: how many more entities it passes through (Piercing).
    pub pierce_level: u8,
    /// `piercingIgnoreEntityIds`: the entities it pierced (hits them no more).
    pub pierced: Vec<EntityId>,
    /// `piercedAndKilledEntities`: what a piercing arrow killed, with the type and the
    /// position at the kill (for `KILLED_BY_ARROW`).
    pub pierced_killed: Vec<(EntityId, &'static str, Vec3)>,
    /// `soundEvent` is `item.crossbow.hit` (shot from a crossbow) instead of
    /// `entity.arrow.hit`.
    pub crossbow_sound: bool,
    /// The bow or crossbow it was shot from (`firedFromWeapon`).
    pub weapon: crate::state::cut::Tracked<Option<crate::item::ItemStack>>,
    /// `Projectile.lastDeflectedBy`.
    pub last_deflected: Option<EntityId>,
}

/// `DATA_ARROW_COUNT_ID` and `removeArrowTime`, `DATA_STINGER_COUNT_ID` and
/// `removeStingerTime`: the arrows and bee stingers stuck in a living entity's body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StuckArrows {
    /// Never negative (`setArrowCount` refuses it); Paper takes any count up to `i32::MAX`.
    pub count: i32,
    /// At most `20 * 30` ticks.
    pub remove_time: i16,
    pub stingers: i32,
    pub remove_stinger_time: i16,
}

/// How a projectile takes a bubble column's drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BubbleDrag {
    /// `Projectile.onAbove/InsideBubbleColumn`: the drag adds to the motion, uncapped.
    Projectile,
    /// `Entity.handleOnAbove/InsideBubbleColumn` (ender pearls): capped like any entity's.
    Entity,
}
