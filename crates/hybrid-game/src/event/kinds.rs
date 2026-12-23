//! The kinds of the game's hook events ([`Event::kind`](super::Event::kind)): what a hook site
//! fires and a plugin bridge listens to. The game owns this numbering; a bridge maps it to its
//! own (the plugin ABI's bridge uses the same values and guards that they stay the same).

/// Declares [`EventKind`] and its [`EventKind::ALL`] from one list, so no kind can be left out.
macro_rules! event_kinds {
    ($( $(#[$doc:meta])* $name:ident = $value:literal, )*) => {
        /// The kind of a hook event.
        #[repr(u32)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum EventKind {
            $( $(#[$doc])* $name = $value, )*
        }

        impl EventKind {
            /// Every kind, in declaration order.
            pub const ALL: &'static [EventKind] = &[$(EventKind::$name),*];
        }
    };
}

event_kinds! {
    /// A player joined, after the join message.
    PlayerJoin = 0x101,
    /// A player sends a chat message; cancellable.
    PlayerChat = 0x104,
    /// A player moved or turned, per movement packet; cancellable:
    /// the player is set back. Read-only context.
    PlayerMove = 0x107,
    /// A player is about to be teleported; cancellable.
    PlayerTeleport = 0x108,
    /// A player uses its item on a block or in the air, hits a block or swings, or steps
    /// on a pressure plate; cancellable.
    PlayerInteract = 0x109,
    /// A player uses its item on an entity; cancellable.
    PlayerInteractEntity = 0x10A,
    /// A player is about to attack an entity; cancellable.
    PlayerAttackEntity = 0x10B,
    /// A player drops an item; cancellable: the item stays.
    PlayerDropItem = 0x10C,
    /// A player starts or stops sneaking.
    PlayerToggleSneak = 0x10D,
    /// A player starts or stops sprinting.
    PlayerToggleSprint = 0x10E,
    /// A player starts or stops flying; cancellable.
    PlayerToggleFlight = 0x10F,
    /// A player selects another hotbar slot; cancellable.
    PlayerItemHeld = 0x110,
    /// A player finishes eating or drinking; cancellable.
    PlayerItemConsume = 0x111,
    /// A player's statistic changes; cancellable.
    PlayerStatistic = 0x113,
    /// A player's client reports a resource pack status.
    PlayerResourcePack = 0x114,
    /// A player swaps the items of its hands; cancellable.
    PlayerSwapHands = 0x115,
    /// A player gains experience from an orb.
    PlayerExpChange = 0x116,
    /// A player is about to throw or shoot a projectile from an item it uses; cancellable: the item stays.
    PlayerLaunchProjectile = 0x117,
    /// A fishing rod action; cancellable.
    PlayerFish = 0x118,
    /// A player is about to fall asleep (`PlayerBlockEvent`: the bed's head);
    /// cancellable.
    PlayerBedEnter = 0x119,
    /// A player left its bed.
    PlayerBedLeave = 0x11A,
    /// A bed or respawn anchor is about to become a player's respawn point; cancellable.
    PlayerSpawnChange = 0x11B,
    /// A player died.
    PlayerDeath = 0x11C,
    /// Since 1.7. A criterion of an advancement was revoked from a player.
    PlayerAdvancementCriterionRevoke = 0x141,
    /// Since 1.7. A done advancement was revoked from a player, after its last
    /// criterion.
    PlayerAdvancementRevoke = 0x142,
    /// Since 1.37. The tracker is about to show an entity to a player (`entity` the player,
    /// `other` the entity, `value` its network id, `from` where it is); cancellable: the
    /// spawn does not go out.
    PlayerTrackEntity = 0x143,
    /// Since 1.37. The tracker stopped showing an entity to a player (`entity` the player,
    /// `other` the entity, `value` its network id, `from` where it is or was last, `flags`
    /// bit 1: the entity left its world).
    PlayerUntrackEntity = 0x144,
    /// Since 1.3. A player's food level is about to change: eating, exhaustion, the
    /// Saturation effect, cake; cancellable.
    PlayerFoodLevelChange = 0x123,
    /// Since 1.3. A player is about to empty or fill a bucket; cancellable.
    PlayerBucket = 0x124,
    /// Since 1.3. A player's client reported another language.
    PlayerLocaleChange = 0x125,
    /// Since 1.3. A player is about to pick up an arrow or trident from the ground; cancellable.
    PlayerPickupArrow = 0x126,
    /// Since 1.3. An egg a player threw hit something and may hatch.
    PlayerEggThrow = 0x127,
    /// Since 1.3. A player clicked a recipe in the recipe book; cancellable.
    PlayerRecipeBookClick = 0x128,
    /// Since 1.3. A player is about to be granted a criterion of an advancement; cancellable.
    PlayerAdvancementCriterion = 0x129,
    /// Since 1.3. A player's client sent its options: language, view distance, chat,
    /// skin parts, main hand.
    PlayerClientOptions = 0x12A,
    /// Since 1.3. A player's client loaded the world after joining or respawning, or the
    /// server stopped waiting for it.
    PlayerClientLoaded = 0x12B,
    /// Since 1.3. A player pressed or released movement keys.
    PlayerInput = 0x12C,
    /// Since 1.3. A player swings its arm (a left click); cancellable.
    PlayerArmSwing = 0x12D,
    /// Since 1.3. A player attacked or used an entity id the server does not know.
    PlayerUseUnknownEntity = 0x12E,
    /// Since 1.3. A player opened, closed or filtered a recipe book.
    PlayerRecipeBookSettings = 0x12F,
    /// Since 1.3. Where a joining player appears is decided; runs on the global owner.
    PlayerSpawnLocation = 0x131,
    /// Since 1.3. A player or the console ran a command the server does not know.
    UnknownCommand = 0x133,
    /// An entity is about to take damage; cancellable.
    EntityDamage = 0x201,
    /// A mob died.
    EntityDeath = 0x202,
    /// An entity is about to be added to a world; cancellable.
    /// Not for players and entities loaded from disk.
    EntitySpawn = 0x203,
    /// An entity died and is about to drop its loot; players too,
    /// before their inventory drops.
    EntityDrops = 0x204,
    /// Since 1.50. A mob or armor stand is about to die ([`Dying`](super::Dying)); cancellable:
    /// it lives on.
    EntityDying = 0x22C,
    /// Since 1.52. An entity is about to load its fully drawn crossbow; cancellable: it stays
    /// empty.
    EntityLoadCrossbow = 0x22D,
    /// A mob is about to change its target; cancellable.
    EntityTarget = 0x205,
    /// An explosion is about to happen; cancellable.
    EntityExplode = 0x206,
    /// An entity picks up an item, arrow or trident; cancellable.
    EntityPickupItem = 0x207,
    /// An animal is about to be tamed; cancellable.
    EntityTame = 0x208,
    /// Two animals are about to make a child; cancellable.
    EntityBreed = 0x209,
    /// An entity is about to travel through a portal; cancellable.
    EntityPortal = 0x20A,
    /// An entity is about to turn into another; cancellable.
    EntityTransform = 0x20B,
    /// An entity is about to die of damage a death protection item saves from; cancellable: it dies. Since
    /// 1.15 also without such an item in a hand: then it arrives cancelled, and
    /// uncancelled the entity lives on with one health point and nothing is used up.
    EntityResurrect = 0x20C,
    /// A player is about to dye a sheep; cancellable.
    SheepDyeWool = 0x20D,
    /// An entity is about to drop an item on its own (`spawnAtLocation`, `throwItem`, a
    /// shearing drop), e.g. a chicken's egg; cancellable: nothing drops.
    EntityDropItem = 0x20E,
    /// A command is about to change an attribute;
    /// cancellable.
    EntityAttributeChange = 0x20F,
    /// Since 1.7. An entity is inside a portal block (`PortalEvent`: `to` is the
    /// portal block); cancellable: the portal ignores it.
    EntityPortalEnter = 0x240,
    /// Since 1.7. An entity waited long enough in a nether portal and is about to look for
    /// its destination (`PortalEvent`: only `to.world` is set; changeable);
    /// cancellable: it stays.
    EntityPortalReady = 0x241,
    /// Since 1.7. An entity besides players is about to come out of a portal at its
    /// destination (`PortalEvent`: `to` changeable in the destination world;
    /// not cancellable).
    EntityPortalExit = 0x242,
    /// Since 1.8. The equipment of a living entity changed since its last tick
    /// (`LivingEntity.detectEquipmentUpdates`; Paper's `EntityEquipmentChangedEvent`:
    /// `EquipmentChangeEvent`); not
    /// cancellable. Mobs compare with what they had when a plugin last saw them: one
    /// that held equipment before the first handler was added reports it once as new.
    EquipmentChange = 0x243,
    /// Since 1.3. A living entity is about to regain health; cancellable.
    EntityRegainHealth = 0x210,
    /// Since 1.3. An entity is about to be set on fire; cancellable.
    EntityCombust = 0x211,
    /// Since 1.3. An entity is about to shoot a bow or crossbow; cancellable.
    EntityShootBow = 0x212,
    /// Since 1.3. An entity is about to change a block (players only where Bukkit fires it
    /// for them: melting powder snow, trampling farmland); cancellable.
    EntityChangeBlock = 0x213,
    /// Since 1.4. A player is about to get exhaustion;
    /// cancellable.
    EntityExhaustion = 0x214,
    /// Since 1.4. An item of an entity is about to lose durability; cancellable.
    ItemDamage = 0x215,
    /// Since 1.4. An item of an entity broke.
    ItemBreak = 0x216,
    /// Since 1.4. An experience orb is about to mend an item of a player; cancellable.
    PlayerItemMend = 0x217,
    /// Since 1.4. A player's experience level changed.
    PlayerLevelChange = 0x218,
    /// Since 1.4. An entity is about to start or stop gliding, swimming or sitting; cancellable.
    EntityToggle = 0x219,
    /// Since 1.4. An item entity is about to despawn of age;
    /// cancellable: its age starts again.
    ItemDespawn = 0x21A,
    /// Since 1.4. An item or experience orb is about to merge into another; cancellable.
    EntityMerge = 0x21B,
    /// Since 1.4. A mob is about to be made by natural spawning or a spawner; cancellable.
    PreCreatureSpawn = 0x21C,
    /// Since 1.4. A status effect of a living entity is about to be added, changed or
    /// removed; cancellable.
    EntityPotionEffect = 0x21D,
    /// Since 1.4. An entity's smaller action:
    /// teleports, explosions, leads, shearing, knockback, air and more; cancellable where
    /// its `gameplay_action` says so.
    GameplayAction = 0x21E,
    /// Since 1.4. The air of an entity is about to change
    /// (`ActionEvent` with
    /// `gameplay_action::AIR_CHANGE`);
    /// cancellable. Its own kind: it comes every tick while an entity is under water.
    EntityAirChange = 0x21F,
    /// Since 1.4. An entity was added to or removed from a world
    /// (`ActionEvent` with
    /// `gameplay_action::ADD_TO_WORLD`
    /// or `gameplay_action::REMOVE_FROM_WORLD`).
    /// Its own kind: it comes for every entity of a chunk that loads or unloads.
    EntityWorldChange = 0x220,
    /// Since 1.16. A player's client ended a tick (`client_tick_end`)
    /// (`ActionEvent` with
    /// `gameplay_action::CLIENT_TICK_END`).
    /// Its own kind: it comes every tick of every player.
    ClientTickEnd = 0x221,
    /// Since 1.16. A mob moved or turned in its tick
    /// (`ActionEvent` with
    /// `gameplay_action::ENTITY_MOVE`);
    /// cancellable. Its own kind: it comes every tick of every moving mob.
    EntityMove = 0x222,
    /// Since 1.16. A chunk was sent to a player or forgotten by it
    /// (`ActionEvent` with
    /// `gameplay_action::PLAYER_CHUNK_LOAD`
    /// or `gameplay_action::PLAYER_CHUNK_UNLOAD`).
    /// Its own kind: it comes for every chunk of a view.
    PlayerChunkSend = 0x223,
    /// Since 1.16. Two entities are about to push each other
    /// (`ActionEvent` with
    /// `gameplay_action::ENTITY_COLLIDE`);
    /// cancellable. Its own kind: it comes every tick for every crowded mob.
    EntityCollide = 0x224,
    /// Since 1.16. A status effect is about to apply its tick
    /// (`ActionEvent` with
    /// `gameplay_action::EFFECT_TICK`);
    /// cancellable. Its own kind: some effects apply every tick.
    EntityEffectTick = 0x225,
    /// Since 1.16. A mob is about to jump
    /// (`ActionEvent` with
    /// `gameplay_action::ENTITY_JUMP`);
    /// cancellable. Its own kind: mobs in water jump every few ticks.
    EntityJump = 0x226,
    /// Since 1.16. A mob is about to search a path
    /// (`ActionEvent` with
    /// `gameplay_action::ENTITY_PATHFIND`);
    /// cancellable. Its own kind: mobs search paths all the time.
    EntityPathfind = 0x227,
    /// Since 1.22. An enderman checks whether a player stares at it
    /// (`ActionEvent` with
    /// `gameplay_action::ENDERMAN_ATTACK_PLAYER`);
    /// cancellable. Its own kind: endermen check the players around them often.
    EndermanAttackPlayer = 0x228,
    /// Since 1.22. A block is about to act on an entity inside it
    /// (`ActionEvent` with
    /// `gameplay_action::INSIDE_BLOCK`);
    /// cancellable. Its own kind: it comes every tick an entity stays inside.
    EntityInsideBlock = 0x229,
    /// Since 1.23. A slime, magma cube or sulfur cube is about to swim, go for its
    /// target, wander or change direction
    /// (`ActionEvent` with
    /// `gameplay_action::SLIME_SWIM` to
    /// `gameplay_action::SLIME_CHANGE_DIRECTION`);
    /// cancellable. Its own kind: it comes every tick for every cube.
    SlimePathfind = 0x22A,
    /// Since 1.23. Natural spawning is about to pick the chunks around a player
    /// (`ActionEvent` with
    /// `gameplay_action::PLAYER_NATURAL_SPAWN`);
    /// cancellable. Its own kind: it comes every tick for every player while mobs spawn.
    PlayerNaturalSpawn = 0x22B,
    /// A projectile is launched; cancellable: it is removed.
    ProjectileLaunch = 0x301,
    /// A projectile hits something; cancellable.
    ProjectileHit = 0x302,
    /// Since 1.3. A splash potion is about to apply its effects; cancellable.
    PotionSplash = 0x303,
    /// Since 1.31. An area effect cloud is about to apply its effects to the living
    /// entities in reach (`PotionSplashEvent`); cancellable.
    AreaEffectCloudApply = 0x304,
    /// An entity is about to mount a vehicle; cancellable.
    VehicleEnter = 0x401,
    /// An entity is about to leave its vehicle; cancellable where
    /// Vanilla lets it stay.
    VehicleExit = 0x402,
    /// Since 1.5. A boat or minecart is about to enter the world, from its item, a
    /// dispenser, `/summon`, a structure or a plugin's spawn, before its `ENTITY_SPAWN`
    /// (`VehicleEvent`: `passenger` is the player who
    /// places it from its item, else zero); cancellable: it is not added and an item
    /// stays.
    VehicleCreate = 0x403,
    /// Since 1.5. A boat or minecart is about to take damage; cancellable.
    VehicleDamage = 0x404,
    /// Since 1.5. A boat or minecart is about to break from damage; cancellable: it
    /// stays with its damage.
    VehicleDestroy = 0x405,
    /// Since 1.5. A boat or minecart moved this tick. Read-only context.
    VehicleMove = 0x406,
    /// Since 1.5. A boat or minecart ticks (`VehicleEvent`,
    /// no passenger). Read-only context.
    VehicleUpdate = 0x407,
    /// Since 1.5. A boat or minecart ran into a block; since 1.22 also
    /// the mobs Bukkit counts as vehicles (pigs, striders, horses and their kin,
    /// camels, happy ghasts, nautiluses). Read-only context.
    VehicleBlockCollision = 0x408,
    /// Since 1.5. A boat or minecart is about to push or pick up an entity; cancellable:
    /// neither happens.
    VehicleEntityCollision = 0x409,
    /// A player is about to break a block; cancellable.
    BlockBreak = 0x501,
    /// A player is about to place a block; cancellable.
    BlockPlace = 0x502,
    /// A broken block is about to drop; cancellable.
    BlockDrop = 0x503,
    /// A crop, stem, cactus, cane, sapling stage or similar grows; cancellable.
    BlockGrow = 0x504,
    /// A block forms: snow, ice, concrete, obsidian, cobblestone; cancellable.
    BlockForm = 0x505,
    /// A block spreads: grass, mycelium, vines, fire, sculk;
    /// cancellable.
    BlockSpread = 0x506,
    /// A block fades: ice and snow melt, coral dies, fire goes out, farmland dries; cancellable.
    BlockFade = 0x507,
    /// Leaves decay; cancellable.
    LeavesDecay = 0x508,
    /// A fluid flows into a block; cancellable.
    BlockFluidFlow = 0x509,
    /// Fire destroys a block; cancellable.
    BlockBurn = 0x50A,
    /// A block catches fire; cancellable.
    BlockIgnite = 0x50B,
    /// A player uses bone meal; cancellable.
    BlockFertilize = 0x50C,
    /// A sapling or mushroom grows into a tree or huge mushroom; cancellable.
    StructureGrow = 0x50D,
    /// A piston extends or retracts; cancellable.
    BlockPiston = 0x50E,
    /// A player changes a sign's text; cancellable.
    SignChange = 0x50F,
    /// A dispenser or dropper is about to dispense; cancellable.
    BlockDispense = 0x510,
    /// Since 1.3. A sculk sensor or shrieker is about to receive a game event; cancellable.
    BlockReceiveGameEvent = 0x511,
    /// Since 1.7. A note block is about to play; cancellable.
    NotePlay = 0x512,
    /// Since 1.7. A bell is about to ring; cancellable.
    BellRing = 0x513,
    /// Since 1.7. A rung bell is about to reveal raiders;
    /// cancellable: none glows.
    BellResonate = 0x514,
    /// Since 1.7. TNT is about to be primed; cancellable: it
    /// stays.
    TntPrime = 0x515,
    /// Since 1.7. A sponge is about to absorb water;
    /// cancellable: it stays dry.
    SpongeAbsorb = 0x516,
    /// Since 1.7. Farmland's moisture changes; cancellable.
    MoistureChange = 0x517,
    /// Since 1.7. A cauldron's level or content changes;
    /// cancellable.
    CauldronLevelChange = 0x518,
    /// Since 1.7. A flowing fluid's level changes;
    /// cancellable.
    FluidLevelChange = 0x519,
    /// Since 1.7. A block is about to react to a change next to it; cancellable: it keeps its state. Very frequent.
    BlockPhysics = 0x51A,
    /// Since 1.7. A player starts to break a block;
    /// cancellable.
    BlockDamage = 0x51B,
    /// Since 1.7. A player stops breaking a block before it broke.
    BlockDamageAbort = 0x51C,
    /// Since 1.7. Whether a block may be placed where a player places it.
    BlockCanBuild = 0x51D,
    /// Since 1.7. A dispenser is about to put armor on an entity; cancellable.
    BlockDispenseArmor = 0x51E,
    /// Since 1.7. A dispenser is about to shear an entity; cancellable.
    BlockShearEntity = 0x51F,
    /// Since 1.7. A trial spawner or vault is about to eject loot; cancellable.
    BlockDispenseLoot = 0x520,
    /// Since 1.7. A redstone component's power changes: wire,
    /// torches, lamps, buttons, levers, pressure plates, tripwire hooks, detector rails.
    BlockRedstone = 0x521,
    /// Since 1.7. An entity forms a block: snow golems' snow, frost walker's ice; cancellable.
    EntityBlockForm = 0x522,
    /// Since 1.7. A sculk catalyst is about to bloom;
    /// cancellable.
    SculkBloom = 0x523,
    /// Since 1.7. A vault is about to show an item;
    /// cancellable.
    VaultDisplayItem = 0x524,
    /// Since 1.7. A vault's state is about to change;
    /// cancellable.
    VaultChangeState = 0x525,
    /// Since 1.7. A beacon became active (`PlayerBlockEvent`, no player).
    BeaconActivate = 0x526,
    /// Since 1.7. A beacon became inactive (`PlayerBlockEvent`, no player).
    BeaconDeactivate = 0x527,
    /// Since 1.7. A beacon is about to give a player its effect; cancellable.
    BeaconApplyEffect = 0x528,
    /// Since 1.7. A block is broken by another block: a fluid or a piston.
    BlockBreakBlock = 0x529,
    /// Since 1.7. The breaking progress of a block changes.
    BlockBreakProgress = 0x52A,
    /// Since 1.7. A dispenser or dropper found nothing to dispense
    /// (`PlayerBlockEvent`, no player).
    BlockFailedDispense = 0x52B,
    /// Since 1.7. A dispenser or dropper chose the slot it dispenses from; cancellable.
    BlockPreDispense = 0x52C,
    /// Since 1.7. A dragon egg is about to appear after a dragon fight; cancellable.
    DragonEggForm = 0x52D,
    /// Since 1.7. A player is about to shear a block: a pumpkin, a beehive; cancellable.
    PlayerShearBlock = 0x52E,
    /// Since 1.7. A projectile hit a target block;
    /// cancellable: no signal.
    TargetHit = 0x52F,
    /// Since 1.7. A block is about to be destroyed by the world: it lost its support or
    /// was removed with drops; cancellable.
    BlockDestroy = 0x530,
    /// Since 1.7. An item is about to be composted by a hopper, villager or player; cancellable.
    CompostItem = 0x531,
    /// A player's menu opens; cancellable: it stays closed.
    InventoryOpen = 0x601,
    /// A player clicks in its open menu; cancellable: nothing changes
    /// and the client is corrected.
    InventoryClick = 0x602,
    /// A player drags its cursor stack over slots; cancellable.
    InventoryDrag = 0x603,
    /// A player's menu closed. Since 1.11
    /// also when the player closes its own inventory (container 0,
    /// `minecraft:inventory`, flag `CLIENT`).
    InventoryClose = 0x604,
    /// A crafting grid's result is computed.
    CraftPrepare = 0x605,
    /// A player takes a crafting result; cancellable.
    CraftItem = 0x606,
    /// An anvil's result is computed.
    AnvilPrepare = 0x607,
    /// A furnace, smoker or blast furnace finishes an item;
    /// cancellable.
    FurnaceSmelt = 0x608,
    /// A furnace starts burning fuel; cancellable.
    FurnaceBurn = 0x609,
    /// A player takes results out of a furnace.
    FurnaceExtract = 0x60A,
    /// A hopper or hopper minecart moves an item; cancellable.
    InventoryMoveItem = 0x60B,
    /// A player enchants an item at an enchanting table; cancellable.
    EnchantItem = 0x60C,
    /// A brewing stand finishes brewing; cancellable.
    Brew = 0x60D,
    /// Since 1.5. A smithing table, grindstone, stonecutter, loom or cartography table
    /// computed its result.
    PrepareResult = 0x60E,
    /// Since 1.5. An enchanting table computed its offers for an item; cancellable: no
    /// offers.
    EnchantPrepare = 0x60F,
    /// Since 1.5. A furnace, smoker or blast furnace starts cooking an item.
    FurnaceStartSmelt = 0x610,
    /// Since 1.5. A campfire starts cooking an item.
    CampfireStart = 0x611,
    /// Since 1.5. A brewing stand starts brewing.
    BrewingStart = 0x612,
    /// Since 1.5. A campfire finishes cooking an item; cancellable: the item stays.
    CampfireCook = 0x613,
    /// Since 1.5. A brewing stand is about to take fuel; cancellable.
    BrewingFuel = 0x614,
    /// Since 1.5. A hopper or hopper minecart is about to pick up an item entity; cancellable.
    InventoryPickupItem = 0x615,
    /// Since 1.5. A hopper looks for the container it pulls from or pushes into.
    HopperSearch = 0x616,
    /// Since 1.5. A crafter is about to craft; cancellable.
    CrafterCraft = 0x617,
    /// Since 1.5. A creative player sets a slot of its inventory; cancellable.
    InventoryCreative = 0x618,
    /// Since 1.5. A player selects a trade in a merchant menu; cancellable.
    TradeSelect = 0x619,
    /// Since 1.5. A player is about to trade with a villager or wandering trader; cancellable.
    PlayerTrade = 0x61A,
    /// Since 1.5. A merchant is about to get a new trade; cancellable.
    VillagerAcquireTrade = 0x61B,
    /// Since 1.5. A villager is about to restock a trade; cancellable.
    VillagerReplenishTrade = 0x61C,
    /// Since 1.5. A slot of a player's inventory changed.
    InventorySlotChange = 0x61D,
    /// Since 1.5. A player's armour changed.
    ArmorChange = 0x61E,
    /// Since 1.5. A player is about to unlock a recipe; cancellable.
    RecipeDiscover = 0x620,
    /// Since 1.5. A player selects a stonecutter recipe or a loom pattern; cancellable.
    MenuSelect = 0x621,
    /// Since 1.5. A player confirms the effects of a beacon; cancellable.
    BeaconEffect = 0x622,
    /// Since 1.5. A player selects an item in a bundle.
    BundleSelect = 0x623,
    /// Since 1.5. Using an anvil is about to damage it; cancellable.
    AnvilDamage = 0x624,
    /// Since 1.5. A player is about to take the book from a lectern; cancellable.
    LecternTake = 0x625,
    /// Since 1.5. A player is about to put a book on a lectern; cancellable.
    LecternInsert = 0x626,
    /// Since 1.5. A player turns a lectern's page; cancellable.
    LecternPage = 0x627,
    /// Since 1.39. A merchant menu computed its result.
    TradeResultUpdate = 0x628,
    /// Since 1.43. A player is about to open the menu of a block that can be locked.
    MenuLock = 0x629,
    /// A chunk was loaded.
    ChunkLoad = 0x701,
    /// A chunk is about to be unloaded.
    ChunkUnload = 0x702,
    /// A world is about to be saved.
    WorldSave = 0x703,
    /// A world's weather is about to change; cancellable.
    WeatherChange = 0x704,
    /// A world's time is about to skip ahead by sleeping;
    /// cancellable.
    TimeSkip = 0x705,
    /// A nether portal is about to be created; cancellable.
    PortalCreate = 0x706,
    /// A world was loaded.
    WorldLoad = 0x707,
    /// An extra world is about to be unloaded; cancellable: it
    /// stays loaded.
    WorldUnload = 0x708,
    /// A world's overload regulator changed its level.
    WorldOverload = 0x709,
    /// Since 1.7. A game event (vibration) is about to be sent out; cancellable. Very frequent.
    GenericGameEvent = 0x70A,
    /// Since 1.7. A loot table is about to fill a container; cancellable: it stays empty.
    LootGenerate = 0x70B,
    /// Since 1.7. A world's spawn point changed.
    SpawnChange = 0x70C,
    /// Since 1.7. The difficulty changed.
    DifficultyChange = 0x70D,
    /// Since 1.7. A game rule is about to change;
    /// cancellable.
    GameRuleChange = 0x70E,
    /// Since 1.7. A world border's size is about to change;
    /// cancellable.
    BorderSizeChange = 0x70F,
    /// Since 1.7. A world border finished changing its size.
    BorderSizeFinish = 0x710,
    /// Since 1.7. A world border's center is about to move;
    /// cancellable.
    BorderCenterChange = 0x711,
    /// Since 1.7. Lightning is about to strike; cancellable.
    LightningStrike = 0x712,
    /// Since 1.27. A structure search is about to run
    /// (`StructuresLocateEvent`; Paper's
    /// `StructuresLocateEvent`): `/locate structure`, exploration maps of loot and
    /// cartographers, eyes of ender, dolphins and `worlds.locate_structure`; cancellable:
    /// nothing is found. A handler may change what is searched or give the result. Runs
    /// on the world's owner, read-only.
    StructuresLocate = 0x717,
    /// Since 1.47. An extra world is built and has no chunk yet.
    WorldInit = 0x71A,
    /// Since 1.7. A raid is about to start; cancellable.
    RaidTrigger = 0x801,
    /// Since 1.7. A raid's wave spawned.
    RaidSpawnWave = 0x802,
    /// Since 1.7. A raid was won (`RaidEvent`: the heroes).
    RaidFinish = 0x803,
    /// Since 1.7. A raid stopped.
    RaidStop = 0x804,
    /// Since 1.30. A player edits or signs a book; cancellable.
    PlayerEditBook = 0x139,
    /// Since 1.30. A player harvests a block without breaking it (sweet berries, glow
    /// berries); cancellable.
    PlayerHarvestBlock = 0x13A,
    /// Since 1.30. A player puts an item into an item frame, takes it out or turns it; cancellable.
    PlayerItemFrameChange = 0x13B,
    /// Since 1.32. A player picks a block (middle click); cancellable.
    PlayerPickBlock = 0x13E,
    /// Since 1.32. A player picks an entity (middle click); cancellable.
    PlayerPickEntity = 0x13F,
    /// Since 1.30. The entities of a chunk were loaded.
    EntitiesLoad = 0x718,
    /// Since 1.30. The entities of a chunk are about to be unloaded.
    EntitiesUnload = 0x719,
}

impl EventKind {
    /// The kind's number.
    pub const fn code(self) -> u32 {
        self as u32
    }
}
