use crate::state::mob::boss;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityId;

/// Explosion parameters (`Level.explode`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionRequest {
    pub source: Option<EntityId>,
    /// The entity responsible (`getIndirectSourceEntity`); `None`: the source itself.
    pub indirect: Option<EntityId>,
    pub pos: Vec3,
    pub radius: f32,
    /// `ExplosionInteraction.MOB`: blocks only break with `mobGriefing`.
    pub mob: bool,
    /// The source's `getBlockExplosionResistance` (the wither's skulls, primed TNT minecarts).
    pub resistance: hybrid_gamedata::explosion::BlockResistance,
    /// `fire`: blown up positions may catch fire (ghast fireballs with `mobGriefing`).
    pub fire: bool,
}

/// A wind charge burst (`AbstractWindCharge.explode`): a knockback-only explosion that
/// triggers blocks instead of breaking them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindBurst {
    /// The exploding charge.
    pub source: Option<EntityId>,
    pub pos: Vec3,
    pub radius: f32,
    /// The knockback multiplier of the damage calculator.
    pub knockback: f64,
    /// The burst sound.
    pub sound: &'static str,
}

/// A change of the world a mob tick causes; applied right after that entity's tick (see
/// `docs/architecture/world-access.md`). Reads of the same tick that must see it go through
/// [`Tick::block`].
#[derive(Clone, Debug, PartialEq)]
pub enum WorldAction {
    Explode(ExplosionRequest),
    /// `addFreshEntity` of an area effect cloud at the position (after an explosion queued
    /// before it: `Creeper.spawnLingeringCloud`).
    SpawnCloud(Vec3, Box<crate::state::effect::cloud::CloudData>),
    /// `setBlock(pos, state, flags)`.
    SetBlock(BlockPos, BlockState, u32),
    /// `destroyBlock(pos, drop)`.
    DestroyBlock(BlockPos, bool),
    /// `setBlockAndUpdate(pos, Block.updateFromNeighbourShapes(state, level, pos))` (an
    /// enderman putting its block down).
    PlaceShaped(BlockPos, BlockState),
    /// `CopperGolemStatueBlockEntity.createStatue`: the statue keeps the golem's custom name
    /// (network NBT) as its `custom_name` component.
    StatueName(BlockPos, Option<Box<[u8]>>),
    /// `levelEvent(event, pos, data)`.
    LevelEvent(i32, BlockPos, i32),
    /// `convertCommon`'s team: the converted mob (UUID `to`) joins the team of the mob it was
    /// (`from`), which leaves it (`leave`); without `leave` (an evoker's vexes) `from` stays.
    ConvertTeam {
        from: u128,
        to: u128,
        leave: bool,
    },
    /// `globalLevelEvent(event, pos, data)` (the `global_sound_events` rule decides who hears
    /// it).
    GlobalLevelEvent(i32, BlockPos, i32),
    /// `DoorBlock.setOpen(mob, level, state, pos, open)`.
    SetDoorOpen(BlockPos, bool, Option<EntityId>),
    /// A wind charge burst.
    WindBurst(WindBurst),
    /// `explode(source, damageSource(source, indirect), pos, radius, interaction)` with
    /// `ExplosionInteraction.BLOCK` (`blocks`) or `NONE`.
    ExplodeWith {
        source: Option<EntityId>,
        indirect: Option<EntityId>,
        pos: Vec3,
        radius: f32,
        blocks: bool,
    },
    /// Game events, listener moves and sculk catalyst charges.
    Level(boss::warden::LevelAction),
    /// `entityInside` of the block at the position for the entity (`applyEffectsFromBlocks`).
    EntityInside(BlockPos, EntityId),
    /// `stepOn` of the block at the position for the entity standing on it.
    StepOn(BlockPos, EntityId),
    /// `Entity.sendBubbleColumnParticles` at the top of the bubble column at the position.
    BubbleColumnParticles(BlockPos),
    /// `triggerOnDeathMobEffects` of a dead player (with the `max_entity_cramming` rule).
    PlayerDeathEffects(EntityId, i32),
    /// `onProjectileHit` of the block at the position, hit by the projectile at the point
    /// with the speed.
    ProjectileHitBlock(BlockPos, Vec3, EntityId, f64),
    /// A hopper minecart takes in an item (`MinecartHopper.tryConsumeItems`).
    HopperMinecart(EntityId, Vec3),
    /// A chest minecart or chest boat that still had its loot table was destroyed.
    DestroyLootVehicle(Box<crate::output::LootVehicleDrop>),
    /// A spawner minecart ticks its spawner (`MinecartSpawner.tick`).
    SpawnerMinecart(EntityId),
    /// `updateNeighbourForOutputSignal(pos, AIR)`: comparators re-read an item frame.
    OutputSignal(BlockPos),
    /// A command block minecart runs its command (`BaseCommandBlock.performCommand`).
    MinecartCommand(EntityId),
    /// A burning mob in a water or powder snow cauldron takes a level of it.
    BurningInCauldron(BlockPos),
    /// `BellBlock.attemptToRing(entity, level, pos, null)`.
    RingBell(BlockPos, Option<EntityId>),
    /// `Block.popResource(level, pos, stack)`.
    PopResource(BlockPos, crate::item::ItemStack),
    /// `CaveVines.use(entity, …)`: the entity picks the glow berries of the vine.
    PickGlowBerries(BlockPos, EntityId),
    /// `BoneMealItem.growCrop` on the block (a villager's bone meal).
    BoneMeal(BlockPos),
    /// `ServerLevel.sendParticles`.
    Particles(Box<hybrid_protocol::packets::play::clientbound::LevelParticles>),
    /// `BeehiveBlockEntity.addOccupant`: the bee, saved as `data` when it entered (its tick
    /// discards it), moves into the hive at `hive`; `flower` is its saved flower.
    EnterHive {
        hive: BlockPos,
        bee: EntityId,
        data: Box<hybrid_nbt::Compound>,
        flower: Option<BlockPos>,
    },
    /// `CreakingHeartBlockEntity.creakingHurt` of the heart at the position.
    CreakingHurt(BlockPos),
    /// `BlockAttachedEntity.move` of an item frame or painting a shulker pushed: it breaks.
    BreakDecoration(EntityId),
    /// `container.startOpen(user)` (`true`) or `stopOpen(user)` of a block container by a mob.
    ContainerOpen(
        crate::state::block::container::access::ContainerRef,
        bool,
        EntityId,
    ),
    /// `setItem` of the given slots of a block container by a mob, then `setChanged`.
    ContainerSlots(
        crate::state::block::container::access::ContainerRef,
        Vec<(usize, crate::item::ItemStack)>,
    ),
    /// `TurtleEggBlock.destroyEgg` of an entity stepping (randomness 100) or falling (3) on
    /// turtle eggs; `can_destroy` is `canDestroyEgg`.
    TrampleTurtleEgg {
        pos: BlockPos,
        by: EntityId,
        can_destroy: bool,
        randomness: i32,
    },
    /// `FarmlandBlock.turnToBaseBlock(entity, …)`: the entity trampled the farmland; a player
    /// with its known movement when it landed (the motion its push up keeps).
    TrampleFarmland(BlockPos, EntityId, Option<Vec3>),
    /// `destroyBlock(pos, drop, breaker)` (ravagers in crops).
    DestroyBlockBy(BlockPos, bool, EntityId),
    /// `PiglinAi.angerNearbyPiglins(player, true)` of a chest vehicle the player opened or
    /// broke: queued like the block containers' ([`crate::level::LevelOutput::piglin_anger`]).
    PiglinAnger(EntityId),
    /// A world effect of an enchantment (`replace_block`, `run_function`, `explode`, ...).
    Enchant(Box<hybrid_gamedata::enchant::world::EnchantAction>),
    /// The rest of `ThrownEnderpearl.onHit` (the owner's teleport) of the pearl whose entity
    /// hit queued an explosion before it (an end crystal's): it runs after that explosion, as
    /// Vanilla's explodes inside the hit (`crate::mob::fam::wildlife::ender_pearl::land_after`).
    PearlLanding(EntityId),
}
