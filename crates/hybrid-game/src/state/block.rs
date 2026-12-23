use crate::state::callback::{World, WorldTypes};
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_world::entity::EntityId;

/// `onPlace(state, level, pos, oldState, movedByPiston)`.
pub type PlaceFn<C = World> =
    fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, BlockState, bool);

/// `affectNeighborsAfterRemoval(state, level, pos, movedByPiston)`.
pub type RemovalFn<C = World> = fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, bool);

/// `neighborChanged(state, level, pos, sourceBlock, orientation, movedByPiston)`.
pub type NeighborFn<C = World> =
    fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, BlockId, bool);

/// `tick` and `randomTick(state, level, pos, random)`; the random is the level's.
pub type TickFn<C = World> = fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos);

/// `triggerEvent(state, level, pos, b0, b1)`: whether the event goes to clients.
pub type EventFn<C = World> =
    fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, i32, i32) -> bool;

/// `getSignal` and `getDirectSignal(state, level, pos, direction)`: the signal `state` at `pos`
/// emits towards the neighbour at `pos - direction`.
pub type SignalFn<C = World> =
    fn(&<C as WorldTypes>::Level, BlockState, BlockPos, Direction) -> i32;

/// `getAnalogOutputSignal(state, level, pos, direction)`: what a comparator facing away in
/// `direction` reads.
pub type AnalogFn<C = World> =
    fn(&<C as WorldTypes>::Level, BlockState, BlockPos, Direction) -> i32;

/// `useWithoutItem(state, level, pos, player, hitResult)`.
pub type UseFn<C = World> =
    fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, &UseContext) -> Interaction;

/// `useItemOn(stack, state, level, pos, player, hand, hitResult)`: the stack is the one in
/// the hand; a handler that uses items shrinks it (creative players keep theirs).
pub type UseItemFn<C = World> = fn(
    &mut <C as WorldTypes>::Level,
    BlockState,
    BlockPos,
    &UseContext,
    &mut crate::item::ItemStack,
) -> ItemInteraction;

/// `entityInside(state, level, pos, entity, effectApplier, isPrecise)`.
pub type EntityInsideFn<C = World> =
    fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, EntityId);

/// `attack(state, level, pos, player)`: a player starts to break the block.
pub type AttackFn<C = World> = fn(&mut <C as WorldTypes>::Level, BlockState, BlockPos, EntityId);

/// What a block does to the player that used it; the player handlers apply it after the use
/// (the player's data is not part of the level).
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEffect {
    /// `player.getFoodData().eat(nutrition, saturation)`.
    Eat(i32, f32),
    /// `ItemUtils.createFilledResult` for a creative player: the stack goes into the inventory
    /// unless it already holds the same item and components.
    GiveIfMissing(crate::item::ItemStack),
    /// `player.setItemInHand(hand, stack)` of the used hand, also for creative players (whose
    /// held stack does not change otherwise).
    SetHand(crate::item::ItemStack),
    /// A plugin cancelled the change of the block: the held stack and the food level the client
    /// predicted are sent again.
    Denied,
}

/// What a block learns about a player that uses it with an empty hand (or an item without a
/// use of its own): `useWithoutItem`'s player and hit result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UseContext {
    /// The player.
    pub player: EntityId,
    /// `player.getAbilities().mayBuild`.
    pub may_build: bool,
    /// The player's yaw, for `player.getDirection()`.
    pub yaw: f32,
    /// The clicked face.
    pub face: Direction,
    /// The exact hit location.
    pub hit: Vec3,
    /// `player.hasInfiniteMaterials()` (creative).
    pub infinite: bool,
    /// `player.canEat(false)`: invulnerable or hungry.
    pub can_eat: bool,
    /// `player.canUseGameMasterBlocks()`: creative with operator permission level 2.
    pub game_master: bool,
    /// The click is with the main hand.
    pub main_hand: bool,
    /// The item id in the player's off hand.
    pub off_hand_item: u16,
    /// The player's respawn position if it is in this world (`getRespawnConfig`).
    pub respawn_here: Option<BlockPos>,
}

/// `InteractionResult` as far as block use goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    /// `PASS`: the block does nothing; the item's own use runs.
    Pass,
    /// `SUCCESS`: the block reacted; the player swings their arm.
    Success,
    /// `SUCCESS_SERVER`: like `Success`, but the client does not predict the swing, so the
    /// player sees its own swing too (`SwingSource.SERVER_ONLY`).
    SuccessServer,
    /// `CONSUME`: the block reacted without an arm swing.
    Consume,
    /// `FAIL`.
    Fail,
}

/// What `useItemOn` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemInteraction {
    /// A result of its own (consumes the click unless it is `Pass` or `Fail`).
    Done(Interaction),
    /// [`Self::Done`] of a block that changes the real held stack, also for a player with
    /// infinite materials (creative): it goes back into the hand.
    DoneWithStack(Interaction),
    /// `TRY_WITH_EMPTY_HAND`: `useWithoutItem` runs for the main hand.
    TryWithEmptyHand,
    /// `PASS`: the item's own use runs.
    Pass,
}

/// The behaviour of one block.
#[derive(Clone, Copy, Debug, Default)]
pub struct BlockBehaviour<C: WorldTypes = World> {
    /// `onPlace`.
    pub on_place: Option<PlaceFn<C>>,
    /// `affectNeighborsAfterRemoval`.
    pub affect_neighbors_after_removal: Option<RemovalFn<C>>,
    /// `neighborChanged`.
    pub neighbor_changed: Option<NeighborFn<C>>,
    /// Scheduled `tick`.
    pub tick: Option<TickFn<C>>,
    /// `randomTick`; only called for states that tick randomly.
    pub random_tick: Option<TickFn<C>>,
    /// `triggerEvent`.
    pub trigger_event: Option<EventFn<C>>,
    /// `getSignal`. Signals may read block states and block entities only: wire cascades
    /// keep what they read of blocks without a block entity while no block changes
    /// (the level's redstone memo).
    pub signal: Option<SignalFn<C>>,
    /// `getDirectSignal`, read under the same rule as [`Self::signal`].
    pub direct_signal: Option<SignalFn<C>>,
    /// `getAnalogOutputSignal`.
    pub analog_output: Option<AnalogFn<C>>,
    /// `useWithoutItem`.
    pub use_without_item: Option<UseFn<C>>,
    /// `useItemOn` (`TRY_WITH_EMPTY_HAND` without an entry).
    pub use_item_on: Option<UseItemFn<C>>,
    /// `entityInside`.
    pub entity_inside: Option<EntityInsideFn<C>>,
    /// `attack`.
    pub attack: Option<AttackFn<C>>,
    /// `onProjectileHit`.
    pub projectile_hit: Option<projectile_hit::ProjectileHitFn<C>>,
}

/// The behaviour table of all blocks.
#[derive(Debug)]
pub struct Behaviours<C: WorldTypes = World> {
    pub(crate) blocks: Box<[BlockBehaviour<C>]>,
    /// Redstone wire has Vanilla's behaviour (no plugin or rule replaced it).
    pub(crate) vanilla_wire: bool,
}
pub(crate) mod beacon;
pub(crate) mod bed;
pub(crate) mod beehive;
pub(crate) mod bell;
pub(crate) mod bookshelf;
pub(crate) mod brewing;
pub(crate) mod brushable;
pub(crate) mod campfire;
pub(crate) mod container;
pub(crate) mod crafter;
pub(crate) mod creaking_heart;
pub(crate) mod decor;
pub(crate) mod falling;
pub(crate) mod fire;
pub(crate) mod furnace;
pub(crate) mod hopper;
pub(crate) mod jukebox;
pub(crate) mod lectern;
pub(crate) mod piston;
pub(crate) mod portal;
pub(crate) mod pot;
pub(crate) mod projectile_hit;
pub(crate) mod sculk;
pub(crate) mod sculk_catalyst;
pub(crate) mod sculk_shrieker;
pub(crate) mod sculk_vibration;
pub(crate) mod sign;
pub(crate) mod spawner;
pub(crate) mod technical;
pub(crate) mod tree;
pub(crate) mod trial_spawner;
pub(crate) mod vault;
pub(crate) mod weather;
