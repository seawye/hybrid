use crate::item::ItemStack;
use crate::state::block::bell::Bell;
use crate::state::block::lectern::Lectern;
use crate::state::block::piston::moving::MovingPiston;
use crate::state::block::sculk::SculkSensor;
use crate::state::game_event::GameEventListeners;
use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_nbt::Compound;
use hybrid_protocol::text::Component;

/// The data of one block entity, by kind. Kinds whose behaviour does not exist yet have no
/// variant; their blocks simply have no live block entity.
#[derive(Clone, Debug, PartialEq)]
pub enum BlockEntity {
    /// `ComparatorBlockEntity`: the output signal.
    Comparator {
        /// `output`.
        output: i32,
    },
    /// `PistonMovingBlockEntity`.
    MovingPiston(Box<MovingPiston>),
    /// `DaylightDetectorBlockEntity` (no data; it ticks).
    DaylightDetector,
    /// `BellBlockEntity`.
    Bell(Bell),
    /// `LecternBlockEntity`.
    Lectern(Lectern),
    /// `SculkSensorBlockEntity` and `CalibratedSculkSensorBlockEntity`.
    SculkSensor(Box<SculkSensor>),
    /// `HopperBlockEntity`: its stacks and the transfer timing.
    Hopper(Box<crate::state::block::hopper::Hopper>),
    /// Chests, trapped chests, barrels, shulker boxes, dispensers and droppers.
    Container(Box<crate::state::block::container::Container>),
    /// `EnderChestBlockEntity`: the viewers of the lid (the stacks are the player's).
    EnderChest {
        /// Players that have it open.
        openers: i32,
        /// A plugin keeps the lid open (Paper's `openersCounter.opened`; not saved).
        plugin_open: bool,
    },
    /// Furnaces, blast furnaces and smokers.
    Furnace(Box<crate::state::block::furnace::Furnace>),
    /// Brewing stands.
    BrewingStand(Box<crate::state::block::brewing::BrewingStand>),
    /// Signs and hanging signs.
    Sign(Box<crate::state::block::sign::Sign>),
    /// Heads and skulls.
    Skull(Box<crate::state::block::decor::Skull>),
    /// Banners.
    Banner(Box<crate::state::block::decor::Banner>),
    /// Decorated pots.
    DecoratedPot(Box<crate::state::block::pot::DecoratedPot>),
    /// Chiseled bookshelves.
    ChiseledBookshelf(Box<crate::state::block::bookshelf::Bookshelf>),
    /// Campfires and soul campfires.
    Campfire(Box<crate::state::block::campfire::Campfire>),
    /// Suspicious sand and gravel.
    Brushable(Box<crate::state::block::brushable::Brushable>),
    /// Crafters.
    Crafter(Box<crate::state::block::crafter::Crafter>),
    /// Beacons.
    Beacon(Box<crate::state::block::beacon::Beacon>),
    /// Conduits.
    Conduit(Box<crate::state::block::beacon::Conduit>),
    /// `SpawnerBlockEntity` (`BaseSpawner`).
    Spawner(Box<crate::state::block::spawner::MobSpawner>),
    /// `TrialSpawnerBlockEntity`.
    TrialSpawner(Box<crate::state::block::trial_spawner::TrialSpawner>),
    /// `VaultBlockEntity`.
    Vault(Box<crate::state::block::vault::Vault>),
    /// `SculkShriekerBlockEntity`.
    SculkShrieker(Box<crate::state::block::sculk_shrieker::Shrieker>),
    /// `SculkCatalystBlockEntity` with its `SculkSpreader`.
    SculkCatalyst(Box<crate::state::block::sculk_catalyst::Catalyst>),
    /// `TheEndPortalBlockEntity` (no data; clients render the portal from it).
    EndPortal,
    /// `TheEndGatewayBlockEntity`.
    EndGateway(crate::state::block::portal::Gateway),
    /// `CommandBlockEntity` (impulse, chain and repeating command blocks).
    CommandBlock(Box<crate::state::block::technical::command_block::CommandBlock>),
    /// `StructureBlockEntity`.
    StructureBlock(Box<crate::state::block::technical::structure_block::StructureBlock>),
    /// `JigsawBlockEntity`.
    Jigsaw(Box<crate::state::block::technical::jigsaw::Jigsaw>),
    /// `TestBlockEntity`.
    TestBlock(Box<crate::state::block::technical::test_block::TestBlock>),
    /// `TestInstanceBlockEntity`.
    TestInstance(Box<crate::state::block::technical::test_instance::TestInstance>),
    /// `BeehiveBlockEntity` (beehives and bee nests).
    Beehive(Box<crate::state::block::beehive::Beehive>),
    /// `CreakingHeartBlockEntity`.
    CreakingHeart(Box<crate::state::block::creaking_heart::CreakingHeart>),
    /// `JukeboxBlockEntity`.
    Jukebox(Box<crate::state::block::jukebox::Jukebox>),
    /// `EnchantingTableBlockEntity`: its custom name.
    EnchantingTable(Option<Box<Component>>),
    /// `ShelfBlockEntity`.
    Shelf(Box<Shelf>),
    /// `CopperGolemStatueBlockEntity`: the components it keeps for the golem (its name).
    CopperGolemStatue(Option<Box<Compound>>),
    /// `PotentSulfurBlockEntity`: the eruption countdown.
    PotentSulfur {
        /// `countdown` (`waitingCountdown`).
        countdown: i32,
    },
}

/// `ShelfBlockEntity`: three stacks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf {
    /// `Items`.
    pub items: [ItemStack; 3],
    /// `align_items_to_bottom`.
    pub align_items_to_bottom: bool,
}

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) entity: BlockEntity,
    /// Which block entity instance this is: kept while the entry is replaced in place, new
    /// when one is added where there was none (what Vanilla compares by object identity).
    pub(crate) id: u32,
    /// The ticker slot of this block entity, if it ticks.
    pub(crate) ticker: Option<u32>,
    /// What the block entity keeps without using it; boxed, so a block entity without any costs
    /// one pointer.
    pub(crate) kept: Option<Box<Kept>>,
    /// [`BlockEntities::change_seq`] of the last mutable access or replacement.
    pub(crate) changed: u64,
}

/// The saved data a live block entity keeps without using it.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    /// `BlockEntity.components`: the item components the block entity keeps without using them
    /// (`item_name`, `lore`, `custom_data`, ...), in their saved form (`"components"`).
    pub(crate) components: Compound,
    /// Keys other servers and mods add to block entity data ([`foreign_key`]): Bukkit's
    /// persistent data (`PublicBukkitValues`), Paper's own keys and mod data, kept as they were
    /// loaded and saved again.
    pub(crate) foreign: Compound,
}

/// The block entities of a level, per chunk.
#[derive(Debug, Default)]
pub struct BlockEntities {
    pub(crate) chunks: FxHashMap<ChunkPos, FxHashMap<BlockPos, Entry>>,
    /// Chunks whose block entities changed in a way the stored list does not show yet
    /// (removed or added ones); written back on save.
    pub(crate) touched: FxHashSet<ChunkPos>,
    /// `blockEntityTickers`: positions and slot ids in tick order; a slot is live while the
    /// entry at its position still holds its id.
    pub(crate) tickers: Vec<(BlockPos, u32)>,
    /// `pendingBlockEntityTickers`.
    pub(crate) pending: Vec<(BlockPos, u32)>,
    /// Where [`Self::pending`] stood when chunks were held back from ticking (`order.rs`).
    pub(crate) order_mark: Option<usize>,
    /// Ticker slots that died (block entity removed or replaced by one that does not tick)
    /// since the last pass that looked up every slot.
    pub(crate) ticker_deaths: usize,
    pub(crate) next_ticker: u32,
    /// The next [`Entry::id`].
    pub(crate) next_id: u32,
    /// Game event listeners, of block entities and (later) entities.
    pub(crate) listeners: GameEventListeners,
    /// The number of loaded End gateways: entities look for gateways around them only while
    /// there are any.
    pub(crate) gateways: usize,
    /// The number of moving pistons (`PistonMovingBlockEntity`), whose collision boxes change
    /// without a block change.
    pub(crate) moving_pistons: usize,
    /// Bumped whenever a shulker box lid moves, which changes the box's collision shape
    /// without a block change.
    pub(crate) lid_epoch: u64,
    /// Bumped by every mutable access to a block entity and every replacement: sleeping
    /// hoppers wake when a block entity they depend on has a newer [`Entry::changed`].
    pub(crate) change_seq: u64,
    /// The [`Self::change_seq`] when each chunk's block entities were last written into its
    /// stored list: a cut writes the chunks with a newer change ([`crate::level::cut`]).
    pub(crate) written_seq: FxHashMap<ChunkPos, u64>,
}
