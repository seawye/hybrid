//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::wildcard_imports, reason = "every record of the events")]

use hybrid_abi as abi;

use super::EventKind;
use super::records::*;

///  An entity is about to mount a vehicle (`VehicleEvent`); cancellable.
#[derive(Debug)]
pub enum VehicleEnter {}

impl EventKind for VehicleEnter {
    const KIND: u32 = abi::events::event::VEHICLE_ENTER;
    type Event<'a> = VehicleEvent<'a>;
}

///  An entity is about to leave its vehicle (`VehicleEvent`); cancellable where
///  Vanilla lets it stay.
#[derive(Debug)]
pub enum VehicleExit {}

impl EventKind for VehicleExit {
    const KIND: u32 = abi::events::event::VEHICLE_EXIT;
    type Event<'a> = VehicleEvent<'a>;
}

///  Since 1.5. A boat or minecart is about to enter the world, from its item, a
///  dispenser, `/summon`, a structure or a plugin's spawn, before its `ENTITY_SPAWN`
///  (`VehicleEvent`: `passenger` is the player who
///  places it from its item, else zero); cancellable: it is not added and an item
///  stays.
#[derive(Debug)]
pub enum VehicleCreate {}

impl EventKind for VehicleCreate {
    const KIND: u32 = abi::events::event::VEHICLE_CREATE;
    type Event<'a> = VehicleEvent<'a>;
}

///  Since 1.5. A boat or minecart is about to take damage
///  (`VehicleDamageEvent`); cancellable.
#[derive(Debug)]
pub enum VehicleDamage {}

impl EventKind for VehicleDamage {
    const KIND: u32 = abi::events::event::VEHICLE_DAMAGE;
    type Event<'a> = VehicleDamageEvent<'a>;
}

///  Since 1.5. A boat or minecart is about to break from damage
///  (`VehicleDamageEvent`); cancellable: it
///  stays with its damage.
#[derive(Debug)]
pub enum VehicleDestroy {}

impl EventKind for VehicleDestroy {
    const KIND: u32 = abi::events::event::VEHICLE_DESTROY;
    type Event<'a> = VehicleDamageEvent<'a>;
}

///  Since 1.5. A boat or minecart moved this tick
///  (`VehicleMoveEvent`). Read-only context.
#[derive(Debug)]
pub enum VehicleMove {}

impl EventKind for VehicleMove {
    const KIND: u32 = abi::events::event::VEHICLE_MOVE;
    type Event<'a> = VehicleMoveEvent<'a>;
}

///  Since 1.5. A boat or minecart ticks (`VehicleEvent`,
///  no passenger). Read-only context.
#[derive(Debug)]
pub enum VehicleUpdate {}

impl EventKind for VehicleUpdate {
    const KIND: u32 = abi::events::event::VEHICLE_UPDATE;
    type Event<'a> = VehicleEvent<'a>;
}

///  Since 1.5. A boat or minecart ran into a block
///  (`VehicleBlockEvent`); since 1.22 also
///  the mobs Bukkit counts as vehicles (pigs, striders, horses and their kin,
///  camels, happy ghasts, nautiluses). Read-only context.
#[derive(Debug)]
pub enum VehicleBlockCollision {}

impl EventKind for VehicleBlockCollision {
    const KIND: u32 = abi::events::event::VEHICLE_BLOCK_COLLISION;
    type Event<'a> = VehicleBlockEvent<'a>;
}

///  Since 1.5. A boat or minecart is about to push or pick up an entity
///  (`VehicleCollisionEvent`); cancellable:
///  neither happens.
#[derive(Debug)]
pub enum VehicleEntityCollision {}

impl EventKind for VehicleEntityCollision {
    const KIND: u32 = abi::events::event::VEHICLE_ENTITY_COLLISION;
    type Event<'a> = VehicleCollisionEvent<'a>;
}

///  A player is about to break a block (`PlayerBlockEvent`); cancellable.
#[derive(Debug)]
pub enum BlockBreak {}

impl EventKind for BlockBreak {
    const KIND: u32 = abi::events::event::BLOCK_BREAK;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  A player is about to place a block (`PlayerBlockEvent`); cancellable.
#[derive(Debug)]
pub enum BlockPlace {}

impl EventKind for BlockPlace {
    const KIND: u32 = abi::events::event::BLOCK_PLACE;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  A broken block is about to drop (`BlockDropEvent`); cancellable.
#[derive(Debug)]
pub enum BlockDrop {}

impl EventKind for BlockDrop {
    const KIND: u32 = abi::events::event::BLOCK_DROP;
    type Event<'a> = BlockDropEvent<'a>;
}

///  A crop, stem, cactus, cane, sapling stage or similar grows
///  (`BlockChangeEvent`); cancellable.
#[derive(Debug)]
pub enum BlockGrow {}

impl EventKind for BlockGrow {
    const KIND: u32 = abi::events::event::BLOCK_GROW;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  A block forms: snow, ice, concrete, obsidian, cobblestone
///  (`BlockChangeEvent`); cancellable.
#[derive(Debug)]
pub enum BlockForm {}

impl EventKind for BlockForm {
    const KIND: u32 = abi::events::event::BLOCK_FORM;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  A block spreads: grass, mycelium, vines, fire, sculk (`BlockChangeEvent`);
///  cancellable.
#[derive(Debug)]
pub enum BlockSpread {}

impl EventKind for BlockSpread {
    const KIND: u32 = abi::events::event::BLOCK_SPREAD;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  A block fades: ice and snow melt, coral dies, fire goes out, farmland dries
///  (`BlockChangeEvent`); cancellable.
#[derive(Debug)]
pub enum BlockFade {}

impl EventKind for BlockFade {
    const KIND: u32 = abi::events::event::BLOCK_FADE;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  Leaves decay (`BlockChangeEvent`); cancellable.
#[derive(Debug)]
pub enum LeavesDecay {}

impl EventKind for LeavesDecay {
    const KIND: u32 = abi::events::event::LEAVES_DECAY;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  A fluid flows into a block (`FluidFlowEvent`); cancellable.
#[derive(Debug)]
pub enum BlockFluidFlow {}

impl EventKind for BlockFluidFlow {
    const KIND: u32 = abi::events::event::BLOCK_FLUID_FLOW;
    type Event<'a> = FluidFlowEvent<'a>;
}

///  Fire destroys a block (`BlockChangeEvent`); cancellable.
#[derive(Debug)]
pub enum BlockBurn {}

impl EventKind for BlockBurn {
    const KIND: u32 = abi::events::event::BLOCK_BURN;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  A block catches fire (`IgniteEvent`); cancellable.
#[derive(Debug)]
pub enum BlockIgnite {}

impl EventKind for BlockIgnite {
    const KIND: u32 = abi::events::event::BLOCK_IGNITE;
    type Event<'a> = IgniteEvent<'a>;
}

///  A player uses bone meal (`PlayerBlockEvent`); cancellable.
#[derive(Debug)]
pub enum BlockFertilize {}

impl EventKind for BlockFertilize {
    const KIND: u32 = abi::events::event::BLOCK_FERTILIZE;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  A sapling or mushroom grows into a tree or huge mushroom
///  (`StructureGrowEvent`); cancellable.
#[derive(Debug)]
pub enum StructureGrow {}

impl EventKind for StructureGrow {
    const KIND: u32 = abi::events::event::STRUCTURE_GROW;
    type Event<'a> = StructureGrowEvent<'a>;
}

///  A piston extends or retracts (`PistonEvent`); cancellable.
#[derive(Debug)]
pub enum BlockPiston {}

impl EventKind for BlockPiston {
    const KIND: u32 = abi::events::event::BLOCK_PISTON;
    type Event<'a> = PistonEvent<'a>;
}

///  A player changes a sign's text (`SignChangeEvent`); cancellable.
#[derive(Debug)]
pub enum SignChange {}

impl EventKind for SignChange {
    const KIND: u32 = abi::events::event::SIGN_CHANGE;
    type Event<'a> = SignChangeEvent<'a>;
}

///  A dispenser or dropper is about to dispense (`DispenseEvent`); cancellable.
#[derive(Debug)]
pub enum BlockDispense {}

impl EventKind for BlockDispense {
    const KIND: u32 = abi::events::event::BLOCK_DISPENSE;
    type Event<'a> = DispenseEvent<'a>;
}

///  Since 1.3. A sculk sensor or shrieker is about to receive a game event
///  (`BlockGameEvent`); cancellable.
#[derive(Debug)]
pub enum BlockReceiveGameEvent {}

impl EventKind for BlockReceiveGameEvent {
    const KIND: u32 = abi::events::event::BLOCK_RECEIVE_GAME_EVENT;
    type Event<'a> = BlockGameEvent<'a>;
}

///  Since 1.7. A note block is about to play (`NotePlayEvent`); cancellable.
#[derive(Debug)]
pub enum NotePlay {}

impl EventKind for NotePlay {
    const KIND: u32 = abi::events::event::NOTE_PLAY;
    type Event<'a> = NotePlayEvent<'a>;
}

///  Since 1.7. A bell is about to ring (`BellRingEvent`); cancellable.
#[derive(Debug)]
pub enum BellRing {}

impl EventKind for BellRing {
    const KIND: u32 = abi::events::event::BELL_RING;
    type Event<'a> = BellRingEvent<'a>;
}

///  Since 1.7. A rung bell is about to reveal raiders (`BellResonateEvent`);
///  cancellable: none glows.
#[derive(Debug)]
pub enum BellResonate {}

impl EventKind for BellResonate {
    const KIND: u32 = abi::events::event::BELL_RESONATE;
    type Event<'a> = BellResonateEvent<'a>;
}

///  Since 1.7. TNT is about to be primed (`TntPrimeEvent`); cancellable: it
///  stays.
#[derive(Debug)]
pub enum TntPrime {}

impl EventKind for TntPrime {
    const KIND: u32 = abi::events::event::TNT_PRIME;
    type Event<'a> = TntPrimeEvent<'a>;
}

///  Since 1.7. A sponge is about to absorb water (`SpongeAbsorbEvent`);
///  cancellable: it stays dry.
#[derive(Debug)]
pub enum SpongeAbsorb {}

impl EventKind for SpongeAbsorb {
    const KIND: u32 = abi::events::event::SPONGE_ABSORB;
    type Event<'a> = SpongeAbsorbEvent<'a>;
}

///  Since 1.7. Farmland's moisture changes (`BlockChangeEvent`); cancellable.
#[derive(Debug)]
pub enum MoistureChange {}

impl EventKind for MoistureChange {
    const KIND: u32 = abi::events::event::MOISTURE_CHANGE;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  Since 1.7. A cauldron's level or content changes (`CauldronEvent`);
///  cancellable.
#[derive(Debug)]
pub enum CauldronLevelChange {}

impl EventKind for CauldronLevelChange {
    const KIND: u32 = abi::events::event::CAULDRON_LEVEL_CHANGE;
    type Event<'a> = CauldronEvent<'a>;
}

///  Since 1.7. A flowing fluid's level changes (`BlockChangeEvent`);
///  cancellable.
#[derive(Debug)]
pub enum FluidLevelChange {}

impl EventKind for FluidLevelChange {
    const KIND: u32 = abi::events::event::FLUID_LEVEL_CHANGE;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  Since 1.7. A block is about to react to a change next to it
///  (`PhysicsEvent`); cancellable: it keeps its state. Very frequent.
#[derive(Debug)]
pub enum BlockPhysics {}

impl EventKind for BlockPhysics {
    const KIND: u32 = abi::events::event::BLOCK_PHYSICS;
    type Event<'a> = PhysicsEvent<'a>;
}

///  Since 1.7. A player starts to break a block (`BlockDamageEvent`);
///  cancellable.
#[derive(Debug)]
pub enum BlockDamage {}

impl EventKind for BlockDamage {
    const KIND: u32 = abi::events::event::BLOCK_DAMAGE;
    type Event<'a> = BlockDamageEvent<'a>;
}

///  Since 1.7. A player stops breaking a block before it broke
///  (`BlockDamageEvent`).
#[derive(Debug)]
pub enum BlockDamageAbort {}

impl EventKind for BlockDamageAbort {
    const KIND: u32 = abi::events::event::BLOCK_DAMAGE_ABORT;
    type Event<'a> = BlockDamageEvent<'a>;
}

///  Since 1.7. Whether a block may be placed where a player places it
///  (`CanBuildEvent`).
#[derive(Debug)]
pub enum BlockCanBuild {}

impl EventKind for BlockCanBuild {
    const KIND: u32 = abi::events::event::BLOCK_CAN_BUILD;
    type Event<'a> = CanBuildEvent<'a>;
}

///  Since 1.7. A dispenser is about to put armor on an entity
///  (`DispenseEntityEvent`); cancellable.
#[derive(Debug)]
pub enum BlockDispenseArmor {}

impl EventKind for BlockDispenseArmor {
    const KIND: u32 = abi::events::event::BLOCK_DISPENSE_ARMOR;
    type Event<'a> = DispenseEntityEvent<'a>;
}

///  Since 1.7. A dispenser is about to shear an entity
///  (`DispenseEntityEvent`); cancellable.
#[derive(Debug)]
pub enum BlockShearEntity {}

impl EventKind for BlockShearEntity {
    const KIND: u32 = abi::events::event::BLOCK_SHEAR_ENTITY;
    type Event<'a> = DispenseEntityEvent<'a>;
}

///  Since 1.7. A trial spawner or vault is about to eject loot
///  (`LootEvent`); cancellable.
#[derive(Debug)]
pub enum BlockDispenseLoot {}

impl EventKind for BlockDispenseLoot {
    const KIND: u32 = abi::events::event::BLOCK_DISPENSE_LOOT;
    type Event<'a> = LootEvent<'a>;
}

///  Since 1.7. A redstone component's power changes (`RedstoneEvent`): wire,
///  torches, lamps, buttons, levers, pressure plates, tripwire hooks, detector rails.
#[derive(Debug)]
pub enum BlockRedstone {}

impl EventKind for BlockRedstone {
    const KIND: u32 = abi::events::event::BLOCK_REDSTONE;
    type Event<'a> = RedstoneEvent<'a>;
}

///  Since 1.7. An entity forms a block: snow golems' snow, frost walker's ice
///  (`EntityBlockFormEvent`); cancellable.
#[derive(Debug)]
pub enum EntityBlockForm {}

impl EventKind for EntityBlockForm {
    const KIND: u32 = abi::events::event::ENTITY_BLOCK_FORM;
    type Event<'a> = EntityBlockFormEvent<'a>;
}

///  Since 1.7. A sculk catalyst is about to bloom (`SculkBloomEvent`);
///  cancellable.
#[derive(Debug)]
pub enum SculkBloom {}

impl EventKind for SculkBloom {
    const KIND: u32 = abi::events::event::SCULK_BLOOM;
    type Event<'a> = SculkBloomEvent<'a>;
}

///  Since 1.7. A vault is about to show an item (`BlockItemEvent`);
///  cancellable.
#[derive(Debug)]
pub enum VaultDisplayItem {}

impl EventKind for VaultDisplayItem {
    const KIND: u32 = abi::events::event::VAULT_DISPLAY_ITEM;
    type Event<'a> = BlockItemEvent<'a>;
}

///  Since 1.7. A vault's state is about to change (`PlayerBlockChangeEvent`);
///  cancellable.
#[derive(Debug)]
pub enum VaultChangeState {}

impl EventKind for VaultChangeState {
    const KIND: u32 = abi::events::event::VAULT_CHANGE_STATE;
    type Event<'a> = PlayerBlockChangeEvent<'a>;
}

///  Since 1.7. A beacon became active (`PlayerBlockEvent`, no player).
#[derive(Debug)]
pub enum BeaconActivate {}

impl EventKind for BeaconActivate {
    const KIND: u32 = abi::events::event::BEACON_ACTIVATE;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  Since 1.7. A beacon became inactive (`PlayerBlockEvent`, no player).
#[derive(Debug)]
pub enum BeaconDeactivate {}

impl EventKind for BeaconDeactivate {
    const KIND: u32 = abi::events::event::BEACON_DEACTIVATE;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  Since 1.7. A beacon is about to give a player its effect
///  (`BeaconApplyEvent`); cancellable.
#[derive(Debug)]
pub enum BeaconApplyEffect {}

impl EventKind for BeaconApplyEffect {
    const KIND: u32 = abi::events::event::BEACON_APPLY_EFFECT;
    type Event<'a> = BeaconApplyEvent<'a>;
}

///  Since 1.7. A block is broken by another block: a fluid or a piston
///  (`BlockBreakBlockEvent`).
#[derive(Debug)]
pub enum BlockBreakBlock {}

impl EventKind for BlockBreakBlock {
    const KIND: u32 = abi::events::event::BLOCK_BREAK_BLOCK;
    type Event<'a> = BlockBreakBlockEvent<'a>;
}

///  Since 1.7. The breaking progress of a block changes
///  (`BreakProgressEvent`).
#[derive(Debug)]
pub enum BlockBreakProgress {}

impl EventKind for BlockBreakProgress {
    const KIND: u32 = abi::events::event::BLOCK_BREAK_PROGRESS;
    type Event<'a> = BreakProgressEvent<'a>;
}

///  Since 1.7. A dispenser or dropper found nothing to dispense
///  (`PlayerBlockEvent`, no player).
#[derive(Debug)]
pub enum BlockFailedDispense {}

impl EventKind for BlockFailedDispense {
    const KIND: u32 = abi::events::event::BLOCK_FAILED_DISPENSE;
    type Event<'a> = PlayerBlockEvent<'a>;
}

///  Since 1.7. A dispenser or dropper chose the slot it dispenses from
///  (`PreDispenseEvent`); cancellable.
#[derive(Debug)]
pub enum BlockPreDispense {}

impl EventKind for BlockPreDispense {
    const KIND: u32 = abi::events::event::BLOCK_PRE_DISPENSE;
    type Event<'a> = PreDispenseEvent<'a>;
}

///  Since 1.7. A dragon egg is about to appear after a dragon fight
///  (`BlockChangeEvent`); cancellable.
#[derive(Debug)]
pub enum DragonEggForm {}

impl EventKind for DragonEggForm {
    const KIND: u32 = abi::events::event::DRAGON_EGG_FORM;
    type Event<'a> = BlockChangeEvent<'a>;
}

///  Since 1.7. A player is about to shear a block: a pumpkin, a beehive
///  (`ShearBlockEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerShearBlock {}

impl EventKind for PlayerShearBlock {
    const KIND: u32 = abi::events::event::PLAYER_SHEAR_BLOCK;
    type Event<'a> = ShearBlockEvent<'a>;
}

///  Since 1.7. A projectile hit a target block (`TargetHitEvent`);
///  cancellable: no signal.
#[derive(Debug)]
pub enum TargetHit {}

impl EventKind for TargetHit {
    const KIND: u32 = abi::events::event::TARGET_HIT;
    type Event<'a> = TargetHitEvent<'a>;
}

///  Since 1.7. A block is about to be destroyed by the world: it lost its support or
///  was removed with drops (`BlockDestroyEvent`); cancellable.
#[derive(Debug)]
pub enum BlockDestroy {}

impl EventKind for BlockDestroy {
    const KIND: u32 = abi::events::event::BLOCK_DESTROY;
    type Event<'a> = BlockDestroyEvent<'a>;
}

///  Since 1.7. An item is about to be composted by a hopper, since 1.52 also by a
///  villager or player (`CompostEvent`); cancellable:
///  an entity keeps the item.
#[derive(Debug)]
pub enum CompostItem {}

impl EventKind for CompostItem {
    const KIND: u32 = abi::events::event::COMPOST_ITEM;
    type Event<'a> = CompostEvent<'a>;
}

///  Since 1.29. The record kind of a `PhysicsBatchEvent`: the
///  `BLOCK_PHYSICS` events of one block change's neighbours in one call, for handlers
///  subscribed to `BLOCK_PHYSICS` with `subscribe_flag::BATCH`. Not subscribable
///  itself (`crate::status::UNSUPPORTED`) and not among the fired kinds.
#[derive(Debug)]
pub enum BlockPhysicsBatch {}

impl EventKind for BlockPhysicsBatch {
    const KIND: u32 = abi::events::event::BLOCK_PHYSICS_BATCH;
    type Event<'a> = PhysicsBatchEvent<'a>;
}

///  A player's menu opens (`MenuEvent`); cancellable: it stays closed.
#[derive(Debug)]
pub enum InventoryOpen {}

impl EventKind for InventoryOpen {
    const KIND: u32 = abi::events::event::INVENTORY_OPEN;
    type Event<'a> = MenuEvent<'a>;
}

///  A player clicks in its open menu (`ClickEvent`); cancellable: nothing changes
///  and the client is corrected.
#[derive(Debug)]
pub enum InventoryClick {}

impl EventKind for InventoryClick {
    const KIND: u32 = abi::events::event::INVENTORY_CLICK;
    type Event<'a> = ClickEvent<'a>;
}

///  A player drags its cursor stack over slots (`DragEvent`); cancellable.
#[derive(Debug)]
pub enum InventoryDrag {}

impl EventKind for InventoryDrag {
    const KIND: u32 = abi::events::event::INVENTORY_DRAG;
    type Event<'a> = DragEvent<'a>;
}

///  A player's menu closed (`MenuEvent`). Since 1.11
///  also when the player closes its own inventory (container 0,
///  `minecraft:inventory`, flag `CLIENT`).
#[derive(Debug)]
pub enum InventoryClose {}

impl EventKind for InventoryClose {
    const KIND: u32 = abi::events::event::INVENTORY_CLOSE;
    type Event<'a> = MenuEvent<'a>;
}

///  A crafting grid's result is computed (`CraftPrepareEvent`).
#[derive(Debug)]
pub enum CraftPrepare {}

impl EventKind for CraftPrepare {
    const KIND: u32 = abi::events::event::CRAFT_PREPARE;
    type Event<'a> = CraftPrepareEvent<'a>;
}

///  A player takes a crafting result (`CraftEvent`); cancellable.
#[derive(Debug)]
pub enum CraftItem {}

impl EventKind for CraftItem {
    const KIND: u32 = abi::events::event::CRAFT_ITEM;
    type Event<'a> = CraftEvent<'a>;
}

///  An anvil's result is computed (`AnvilPrepareEvent`).
#[derive(Debug)]
pub enum AnvilPrepare {}

impl EventKind for AnvilPrepare {
    const KIND: u32 = abi::events::event::ANVIL_PREPARE;
    type Event<'a> = AnvilPrepareEvent<'a>;
}

///  A furnace, smoker or blast furnace finishes an item (`SmeltEvent`);
///  cancellable.
#[derive(Debug)]
pub enum FurnaceSmelt {}

impl EventKind for FurnaceSmelt {
    const KIND: u32 = abi::events::event::FURNACE_SMELT;
    type Event<'a> = SmeltEvent<'a>;
}

///  A furnace starts burning fuel (`FuelBurnEvent`); cancellable.
#[derive(Debug)]
pub enum FurnaceBurn {}

impl EventKind for FurnaceBurn {
    const KIND: u32 = abi::events::event::FURNACE_BURN;
    type Event<'a> = FuelBurnEvent<'a>;
}

///  A player takes results out of a furnace (`FurnaceExtractEvent`).
#[derive(Debug)]
pub enum FurnaceExtract {}

impl EventKind for FurnaceExtract {
    const KIND: u32 = abi::events::event::FURNACE_EXTRACT;
    type Event<'a> = FurnaceExtractEvent<'a>;
}

///  A hopper or hopper minecart moves an item (`ItemMoveEvent`); cancellable.
#[derive(Debug)]
pub enum InventoryMoveItem {}

impl EventKind for InventoryMoveItem {
    const KIND: u32 = abi::events::event::INVENTORY_MOVE_ITEM;
    type Event<'a> = ItemMoveEvent<'a>;
}

///  A player enchants an item at an enchanting table (`EnchantEvent`); cancellable.
#[derive(Debug)]
pub enum EnchantItem {}

impl EventKind for EnchantItem {
    const KIND: u32 = abi::events::event::ENCHANT_ITEM;
    type Event<'a> = EnchantEvent<'a>;
}

///  A brewing stand finishes brewing (`BrewEvent`); cancellable.
#[derive(Debug)]
pub enum Brew {}

impl EventKind for Brew {
    const KIND: u32 = abi::events::event::BREW;
    type Event<'a> = BrewEvent<'a>;
}

///  Since 1.5. A smithing table, grindstone, stonecutter, loom or cartography table
///  computed its result (`ResultPrepareEvent`).
#[derive(Debug)]
pub enum PrepareResult {}

impl EventKind for PrepareResult {
    const KIND: u32 = abi::events::event::PREPARE_RESULT;
    type Event<'a> = ResultPrepareEvent<'a>;
}

///  Since 1.5. An enchanting table computed its offers for an item
///  (`EnchantPrepareEvent`); cancellable: no
///  offers.
#[derive(Debug)]
pub enum EnchantPrepare {}

impl EventKind for EnchantPrepare {
    const KIND: u32 = abi::events::event::ENCHANT_PREPARE;
    type Event<'a> = EnchantPrepareEvent<'a>;
}

///  Since 1.5. A furnace, smoker or blast furnace starts cooking an item
///  (`CookStartEvent`).
#[derive(Debug)]
pub enum FurnaceStartSmelt {}

impl EventKind for FurnaceStartSmelt {
    const KIND: u32 = abi::events::event::FURNACE_START_SMELT;
    type Event<'a> = CookStartEvent<'a>;
}

///  Since 1.5. A campfire starts cooking an item
///  (`CookStartEvent`).
#[derive(Debug)]
pub enum CampfireStart {}

impl EventKind for CampfireStart {
    const KIND: u32 = abi::events::event::CAMPFIRE_START;
    type Event<'a> = CookStartEvent<'a>;
}

///  Since 1.5. A brewing stand starts brewing
///  (`CookStartEvent`).
#[derive(Debug)]
pub enum BrewingStart {}

impl EventKind for BrewingStart {
    const KIND: u32 = abi::events::event::BREWING_START;
    type Event<'a> = CookStartEvent<'a>;
}

///  Since 1.5. A campfire finishes cooking an item
///  (`SmeltEvent`); cancellable: the item stays.
#[derive(Debug)]
pub enum CampfireCook {}

impl EventKind for CampfireCook {
    const KIND: u32 = abi::events::event::CAMPFIRE_COOK;
    type Event<'a> = SmeltEvent<'a>;
}

///  Since 1.5. A brewing stand is about to take fuel
///  (`BrewFuelEvent`); cancellable.
#[derive(Debug)]
pub enum BrewingFuel {}

impl EventKind for BrewingFuel {
    const KIND: u32 = abi::events::event::BREWING_FUEL;
    type Event<'a> = BrewFuelEvent<'a>;
}

///  Since 1.5. A hopper or hopper minecart is about to pick up an item entity
///  (`ContainerPickupEvent`); cancellable.
#[derive(Debug)]
pub enum InventoryPickupItem {}

impl EventKind for InventoryPickupItem {
    const KIND: u32 = abi::events::event::INVENTORY_PICKUP_ITEM;
    type Event<'a> = ContainerPickupEvent<'a>;
}

///  Since 1.5. A hopper looks for the container it pulls from or pushes into
///  (`HopperSearchEvent`).
#[derive(Debug)]
pub enum HopperSearch {}

impl EventKind for HopperSearch {
    const KIND: u32 = abi::events::event::HOPPER_SEARCH;
    type Event<'a> = HopperSearchEvent<'a>;
}

///  Since 1.5. A crafter is about to craft
///  (`CrafterCraftEvent`); cancellable.
#[derive(Debug)]
pub enum CrafterCraft {}

impl EventKind for CrafterCraft {
    const KIND: u32 = abi::events::event::CRAFTER_CRAFT;
    type Event<'a> = CrafterCraftEvent<'a>;
}

///  Since 1.5. A creative player sets a slot of its inventory
///  (`CreativeSlotEvent`); cancellable.
#[derive(Debug)]
pub enum InventoryCreative {}

impl EventKind for InventoryCreative {
    const KIND: u32 = abi::events::event::INVENTORY_CREATIVE;
    type Event<'a> = CreativeSlotEvent<'a>;
}

///  Since 1.5. A player selects a trade in a merchant menu
///  (`TradeSelectEvent`); cancellable.
#[derive(Debug)]
pub enum TradeSelect {}

impl EventKind for TradeSelect {
    const KIND: u32 = abi::events::event::TRADE_SELECT;
    type Event<'a> = TradeSelectEvent<'a>;
}

///  Since 1.5. A player is about to trade with a villager or wandering trader
///  (`PlayerTradeEvent`); cancellable.
#[derive(Debug)]
pub enum PlayerTrade {}

impl EventKind for PlayerTrade {
    const KIND: u32 = abi::events::event::PLAYER_TRADE;
    type Event<'a> = PlayerTradeEvent<'a>;
}

///  Since 1.5. A merchant is about to get a new trade
///  (`TradeEvent`); cancellable.
#[derive(Debug)]
pub enum VillagerAcquireTrade {}

impl EventKind for VillagerAcquireTrade {
    const KIND: u32 = abi::events::event::VILLAGER_ACQUIRE_TRADE;
    type Event<'a> = TradeEvent<'a>;
}

///  Since 1.5. A villager is about to restock a trade
///  (`TradeEvent`); cancellable.
#[derive(Debug)]
pub enum VillagerReplenishTrade {}

impl EventKind for VillagerReplenishTrade {
    const KIND: u32 = abi::events::event::VILLAGER_REPLENISH_TRADE;
    type Event<'a> = TradeEvent<'a>;
}

///  Since 1.5. A slot of a player's inventory changed
///  (`SlotChangeEvent`). A menu that opens reports
///  every filled slot of the inventory it shows, with an empty old stack; one a
///  plugin opened does with `broadcast_changes` or the player's next tick.
#[derive(Debug)]
pub enum InventorySlotChange {}

impl EventKind for InventorySlotChange {
    const KIND: u32 = abi::events::event::INVENTORY_SLOT_CHANGE;
    type Event<'a> = SlotChangeEvent<'a>;
}

///  Since 1.5. A player's armour changed (`SlotChangeEvent`).
#[derive(Debug)]
pub enum ArmorChange {}

impl EventKind for ArmorChange {
    const KIND: u32 = abi::events::event::ARMOR_CHANGE;
    type Event<'a> = SlotChangeEvent<'a>;
}

///  Since 1.5. A player is about to unlock a recipe
///  (`RecipeDiscoverEvent`); cancellable.
#[derive(Debug)]
pub enum RecipeDiscover {}

impl EventKind for RecipeDiscover {
    const KIND: u32 = abi::events::event::RECIPE_DISCOVER;
    type Event<'a> = RecipeDiscoverEvent<'a>;
}

///  Since 1.5. A player selects a stonecutter recipe or a loom pattern
///  (`MenuSelectEvent`); cancellable.
#[derive(Debug)]
pub enum MenuSelect {}

impl EventKind for MenuSelect {
    const KIND: u32 = abi::events::event::MENU_SELECT;
    type Event<'a> = MenuSelectEvent<'a>;
}

///  Since 1.5. A player confirms the effects of a beacon
///  (`BeaconEffectEvent`); cancellable.
#[derive(Debug)]
pub enum BeaconEffect {}

impl EventKind for BeaconEffect {
    const KIND: u32 = abi::events::event::BEACON_EFFECT;
    type Event<'a> = BeaconEffectEvent<'a>;
}

///  Since 1.5. A player selects an item in a bundle
///  (`BundleSelectEvent`).
#[derive(Debug)]
pub enum BundleSelect {}

impl EventKind for BundleSelect {
    const KIND: u32 = abi::events::event::BUNDLE_SELECT;
    type Event<'a> = BundleSelectEvent<'a>;
}

///  Since 1.5. Using an anvil is about to damage it
///  (`AnvilDamageEvent`); cancellable.
#[derive(Debug)]
pub enum AnvilDamage {}

impl EventKind for AnvilDamage {
    const KIND: u32 = abi::events::event::ANVIL_DAMAGE;
    type Event<'a> = AnvilDamageEvent<'a>;
}

///  Since 1.5. A player is about to take the book from a lectern
///  (`LecternEvent`); cancellable.
#[derive(Debug)]
pub enum LecternTake {}

impl EventKind for LecternTake {
    const KIND: u32 = abi::events::event::LECTERN_TAKE;
    type Event<'a> = LecternEvent<'a>;
}

///  Since 1.5. A player is about to put a book on a lectern
///  (`LecternEvent`); cancellable.
#[derive(Debug)]
pub enum LecternInsert {}

impl EventKind for LecternInsert {
    const KIND: u32 = abi::events::event::LECTERN_INSERT;
    type Event<'a> = LecternEvent<'a>;
}

///  Since 1.5. A player turns a lectern's page
///  (`LecternEvent`); cancellable.
#[derive(Debug)]
pub enum LecternPage {}

impl EventKind for LecternPage {
    const KIND: u32 = abi::events::event::LECTERN_PAGE;
    type Event<'a> = LecternEvent<'a>;
}

///  Since 1.39. A merchant menu computed its result
///  (`ResultPrepareEvent`, `menu_type`
///  `minecraft:merchant`; the result is only to read).
#[derive(Debug)]
pub enum TradeResultUpdate {}

impl EventKind for TradeResultUpdate {
    const KIND: u32 = abi::events::event::TRADE_RESULT_UPDATE;
    type Event<'a> = ResultPrepareEvent<'a>;
}

///  Since 1.43. A player is about to open the menu of a block that can be locked,
///  or a plugin opens it for them
///  (`MenuLockEvent`): once for each half of a
///  chest, the second only when the first may open.
#[derive(Debug)]
pub enum MenuLock {}

impl EventKind for MenuLock {
    const KIND: u32 = abi::events::event::MENU_LOCK;
    type Event<'a> = MenuLockEvent<'a>;
}

///  A chunk was loaded (`ChunkEvent`).
#[derive(Debug)]
pub enum ChunkLoad {}

impl EventKind for ChunkLoad {
    const KIND: u32 = abi::events::event::CHUNK_LOAD;
    type Event<'a> = ChunkEvent<'a>;
}

///  A chunk is about to be unloaded (`ChunkEvent`).
#[derive(Debug)]
pub enum ChunkUnload {}

impl EventKind for ChunkUnload {
    const KIND: u32 = abi::events::event::CHUNK_UNLOAD;
    type Event<'a> = ChunkEvent<'a>;
}

///  A world is about to be saved (`WorldEvent`).
#[derive(Debug)]
pub enum WorldSave {}

impl EventKind for WorldSave {
    const KIND: u32 = abi::events::event::WORLD_SAVE;
    type Event<'a> = WorldEvent<'a>;
}

///  A world's weather is about to change (`WeatherChangeEvent`); cancellable.
#[derive(Debug)]
pub enum WeatherChange {}

impl EventKind for WeatherChange {
    const KIND: u32 = abi::events::event::WEATHER_CHANGE;
    type Event<'a> = WeatherChangeEvent<'a>;
}

///  A world's time is about to skip ahead by sleeping (`TimeSkipEvent`);
///  cancellable.
#[derive(Debug)]
pub enum TimeSkip {}

impl EventKind for TimeSkip {
    const KIND: u32 = abi::events::event::TIME_SKIP;
    type Event<'a> = TimeSkipEvent<'a>;
}

///  A nether portal is about to be created (`PortalCreateEvent`); cancellable.
#[derive(Debug)]
pub enum PortalCreate {}

impl EventKind for PortalCreate {
    const KIND: u32 = abi::events::event::PORTAL_CREATE;
    type Event<'a> = PortalCreateEvent<'a>;
}

///  A world was loaded (`WorldLoadEvent`).
#[derive(Debug)]
pub enum WorldLoad {}

impl EventKind for WorldLoad {
    const KIND: u32 = abi::events::event::WORLD_LOAD;
    type Event<'a> = WorldLoadEvent<'a>;
}

///  An extra world is about to be unloaded (`WorldLoadEvent`); cancellable: it
///  stays loaded.
#[derive(Debug)]
pub enum WorldUnload {}

impl EventKind for WorldUnload {
    const KIND: u32 = abi::events::event::WORLD_UNLOAD;
    type Event<'a> = WorldLoadEvent<'a>;
}

///  A world's overload regulator changed its level (`OverloadEvent`).
#[derive(Debug)]
pub enum WorldOverload {}

impl EventKind for WorldOverload {
    const KIND: u32 = abi::events::event::WORLD_OVERLOAD;
    type Event<'a> = OverloadEvent<'a>;
}

///  Since 1.7. A game event (vibration) is about to be sent out
///  (`GameSignalEvent`); cancellable. Very frequent.
#[derive(Debug)]
pub enum GenericGameEvent {}

impl EventKind for GenericGameEvent {
    const KIND: u32 = abi::events::event::GENERIC_GAME_EVENT;
    type Event<'a> = GameSignalEvent<'a>;
}

///  Since 1.7. A loot table is about to fill a container
///  (`LootEvent`); cancellable: it stays empty.
#[derive(Debug)]
pub enum LootGenerate {}

impl EventKind for LootGenerate {
    const KIND: u32 = abi::events::event::LOOT_GENERATE;
    type Event<'a> = LootEvent<'a>;
}

///  Since 1.7. A world's spawn point changed (`SpawnChangeEvent`).
#[derive(Debug)]
pub enum SpawnChange {}

impl EventKind for SpawnChange {
    const KIND: u32 = abi::events::event::SPAWN_CHANGE;
    type Event<'a> = SpawnChangeEvent<'a>;
}

///  Since 1.7. The difficulty changed (`DifficultyEvent`).
#[derive(Debug)]
pub enum DifficultyChange {}

impl EventKind for DifficultyChange {
    const KIND: u32 = abi::events::event::DIFFICULTY_CHANGE;
    type Event<'a> = DifficultyEvent<'a>;
}

///  Since 1.7. A game rule is about to change (`GameRuleEvent`);
///  cancellable.
#[derive(Debug)]
pub enum GameRuleChange {}

impl EventKind for GameRuleChange {
    const KIND: u32 = abi::events::event::GAME_RULE_CHANGE;
    type Event<'a> = GameRuleEvent<'a>;
}

///  Since 1.7. A world border's size is about to change (`BorderEvent`);
///  cancellable.
#[derive(Debug)]
pub enum BorderSizeChange {}

impl EventKind for BorderSizeChange {
    const KIND: u32 = abi::events::event::BORDER_SIZE_CHANGE;
    type Event<'a> = BorderEvent<'a>;
}

///  Since 1.7. A world border finished changing its size (`BorderEvent`).
#[derive(Debug)]
pub enum BorderSizeFinish {}

impl EventKind for BorderSizeFinish {
    const KIND: u32 = abi::events::event::BORDER_SIZE_FINISH;
    type Event<'a> = BorderEvent<'a>;
}

///  Since 1.7. A world border's center is about to move (`BorderEvent`);
///  cancellable.
#[derive(Debug)]
pub enum BorderCenterChange {}

impl EventKind for BorderCenterChange {
    const KIND: u32 = abi::events::event::BORDER_CENTER_CHANGE;
    type Event<'a> = BorderEvent<'a>;
}

///  Since 1.7. Lightning is about to strike (`LightningEvent`); cancellable.
#[derive(Debug)]
pub enum LightningStrike {}

impl EventKind for LightningStrike {
    const KIND: u32 = abi::events::event::LIGHTNING_STRIKE;
    type Event<'a> = LightningEvent<'a>;
}

///  Since 1.9. A chunk pregeneration is about to start in a world
///  (`PregenEvent`); cancellable. Runs on the global owner.
#[derive(Debug)]
pub enum WorldPregenStart {}

impl EventKind for WorldPregenStart {
    const KIND: u32 = abi::events::event::WORLD_PREGEN_START;
    type Event<'a> = PregenEvent<'a>;
}

///  Since 1.9. A chunk pregeneration ended: done or cancelled
///  (`PregenEvent`). Runs on the global owner.
#[derive(Debug)]
pub enum WorldPregenFinish {}

impl EventKind for WorldPregenFinish {
    const KIND: u32 = abi::events::event::WORLD_PREGEN_FINISH;
    type Event<'a> = PregenEvent<'a>;
}

///  Since 1.12. Chunks of a world were handed to storage with changed blocks
///  (`ChunksSavedEvent`): autosave, `/save-all`,
///  unloading; batched, once per tick for the chunks since the last. For maps and
///  indexes that follow the world's changes. Runs on the world's owner.
#[derive(Debug)]
pub enum ChunksSaved {}

impl EventKind for ChunksSaved {
    const KIND: u32 = abi::events::event::CHUNKS_SAVED;
    type Event<'a> = ChunksSavedEvent<'a>;
}

///  Since 1.24. A structure is about to place its part in a chunk that generates
///  (`StructureGenerateEvent`), once per
///  structure and chunk (Paper's `AsyncStructureSpawnEvent`, Bukkit's
///  `AsyncStructureGenerateEvent`); cancellable: that part is left out. Runs on a
///  world generation thread, on many at once, with no world in the context: world,
///  chunk, block and entity calls are refused (one that waited for generation would
///  hang the server). A handler may add block and entity transformers to the part
///  (`hybrid.worldgen`).
#[derive(Debug)]
pub enum StructureGenerate {}

impl EventKind for StructureGenerate {
    const KIND: u32 = abi::events::event::STRUCTURE_GENERATE;
    type Event<'a> = StructureGenerateEvent<'a>;
}

///  Since 1.27. A structure search is about to run
///  (`StructuresLocateEvent`; Paper's
///  `StructuresLocateEvent`): `/locate structure`, exploration maps of loot and
///  cartographers, eyes of ender, dolphins and `worlds.locate_structure`; cancellable:
///  nothing is found. A handler may change what is searched or give the result. Runs
///  on the world's owner, read-only.
#[derive(Debug)]
pub enum StructuresLocate {}

impl EventKind for StructuresLocate {
    const KIND: u32 = abi::events::event::STRUCTURES_LOCATE;
    type Event<'a> = StructuresLocateEvent<'a>;
}

///  Since 1.47. An extra world is built and has no chunk yet
///  (`WorldLoadEvent`): before a new one's spawn is
///  searched and the chunks of its saved tickets load. The handlers run with the
///  world, for the settings that must hold from its first chunk on (spawn limits and
///  flags, distances, border). A new world's spawn set here is replaced by the
///  searched one. `WORLD_LOAD` follows once it is loaded.
#[derive(Debug)]
pub enum WorldInit {}

impl EventKind for WorldInit {
    const KIND: u32 = abi::events::event::WORLD_INIT;
    type Event<'a> = WorldLoadEvent<'a>;
}

///  Since 1.7. A raid is about to start (`RaidEvent`); cancellable.
#[derive(Debug)]
pub enum RaidTrigger {}

impl EventKind for RaidTrigger {
    const KIND: u32 = abi::events::event::RAID_TRIGGER;
    type Event<'a> = RaidEvent<'a>;
}

///  Since 1.7. A raid's wave spawned (`RaidEvent`).
#[derive(Debug)]
pub enum RaidSpawnWave {}

impl EventKind for RaidSpawnWave {
    const KIND: u32 = abi::events::event::RAID_SPAWN_WAVE;
    type Event<'a> = RaidEvent<'a>;
}

///  Since 1.7. A raid was won (`RaidEvent`: the heroes).
#[derive(Debug)]
pub enum RaidFinish {}

impl EventKind for RaidFinish {
    const KIND: u32 = abi::events::event::RAID_FINISH;
    type Event<'a> = RaidEvent<'a>;
}

///  Since 1.7. A raid stopped (`RaidEvent`).
#[derive(Debug)]
pub enum RaidStop {}

impl EventKind for RaidStop {
    const KIND: u32 = abi::events::event::RAID_STOP;
    type Event<'a> = RaidEvent<'a>;
}

///  A Bedrock player answered or closed a form (`FormResponseEvent`); runs on the
///  global owner.
#[derive(Debug)]
pub enum BedrockFormResponse {}

impl EventKind for BedrockFormResponse {
    const KIND: u32 = abi::events::event::BEDROCK_FORM_RESPONSE;
    type Event<'a> = FormResponseEvent<'a>;
}

///  Since 1.9. Never fires: the server has no maintenance mode any more
///  (`MaintenanceEvent`).
#[derive(Debug)]
pub enum ServerMaintenance {}

impl EventKind for ServerMaintenance {
    const KIND: u32 = abi::events::event::SERVER_MAINTENANCE;
    type Event<'a> = MaintenanceEvent<'a>;
}

///  Since 1.9. A restart is about to be scheduled
///  (`RestartEvent`); cancellable. Runs on the global owner.
#[derive(Debug)]
pub enum ServerRestartSchedule {}

impl EventKind for ServerRestartSchedule {
    const KIND: u32 = abi::events::event::SERVER_RESTART_SCHEDULE;
    type Event<'a> = RestartEvent<'a>;
}

///  Since 1.9. A scheduled restart was cancelled (`RestartEvent`). Runs
///  on the global owner.
#[derive(Debug)]
pub enum ServerRestartCancel {}

impl EventKind for ServerRestartCancel {
    const KIND: u32 = abi::events::event::SERVER_RESTART_CANCEL;
    type Event<'a> = RestartEvent<'a>;
}

///  Since 1.9. A backup is about to start (`BackupEvent`); cancellable.
///  Runs on the global owner.
#[derive(Debug)]
pub enum ServerBackupStart {}

impl EventKind for ServerBackupStart {
    const KIND: u32 = abi::events::event::SERVER_BACKUP_START;
    type Event<'a> = BackupEvent<'a>;
}

///  Since 1.9. A backup ended (`BackupEvent`). Runs on the global owner.
#[derive(Debug)]
pub enum ServerBackupFinish {}

impl EventKind for ServerBackupFinish {
    const KIND: u32 = abi::events::event::SERVER_BACKUP_FINISH;
    type Event<'a> = BackupEvent<'a>;
}

///  Since 1.30. The entities of a chunk were loaded
///  (`ChunkEntitiesEvent`).
#[derive(Debug)]
pub enum EntitiesLoad {}

impl EventKind for EntitiesLoad {
    const KIND: u32 = abi::events::event::ENTITIES_LOAD;
    type Event<'a> = ChunkEntitiesEvent<'a>;
}

///  Since 1.30. The entities of a chunk are about to be unloaded
///  (`ChunkEntitiesEvent`).
#[derive(Debug)]
pub enum EntitiesUnload {}

impl EventKind for EntitiesUnload {
    const KIND: u32 = abi::events::event::ENTITIES_UNLOAD;
    type Event<'a> = ChunkEntitiesEvent<'a>;
}

///  Since 1.30. A client asks for the server list status
///  (`ServerListPingEvent`); cancellable.
///  Runs on no owner, on a thread of its own: handlers may wait.
#[derive(Debug)]
pub enum ServerListPing {}

impl EventKind for ServerListPing {
    const KIND: u32 = abi::events::event::SERVER_LIST_PING;
    type Event<'a> = ServerListPingEvent<'a>;
}

///  Since 1.30. A server tick starts (`TickEvent`).
///  Runs on the global owner.
#[derive(Debug)]
pub enum TickStart {}

impl EventKind for TickStart {
    const KIND: u32 = abi::events::event::TICK_START;
    type Event<'a> = TickEvent<'a>;
}

///  Since 1.30. A server tick ended (`TickEvent`). Runs on
///  the global owner.
#[derive(Debug)]
pub enum TickEnd {}

impl EventKind for TickEnd {
    const KIND: u32 = abi::events::event::TICK_END;
    type Event<'a> = TickEvent<'a>;
}

///  Since 1.30. A plugin was enabled
///  (`PluginStateEvent`); not to the plugin
///  itself. Runs on the global owner.
#[derive(Debug)]
pub enum PluginEnable {}

impl EventKind for PluginEnable {
    const KIND: u32 = abi::events::event::PLUGIN_ENABLE;
    type Event<'a> = PluginStateEvent<'a>;
}

///  Since 1.30. A plugin is about to be disabled
///  (`PluginStateEvent`); not to the plugin
///  itself. Runs on the global owner.
#[derive(Debug)]
pub enum PluginDisable {}

impl EventKind for PluginDisable {
    const KIND: u32 = abi::events::event::PLUGIN_DISABLE;
    type Event<'a> = PluginStateEvent<'a>;
}

///  Since 1.30. The server's data packs were reloaded
///  (`ReloadEvent`). Runs on the global owner.
#[derive(Debug)]
pub enum ResourcesReloaded {}

impl EventKind for ResourcesReloaded {
    const KIND: u32 = abi::events::event::RESOURCES_RELOADED;
    type Event<'a> = ReloadEvent<'a>;
}
