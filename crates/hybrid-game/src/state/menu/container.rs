use crate::item::ItemStack;
use crate::state::menu::MenuState;
use crate::state::menu::container::data::AnvilFields;
use crate::state::menu::container::kind::MenuKind;
use crate::state::menu::container::plugin::SharedContainer;
use hybrid_base::BlockPos;
use hybrid_data::block::BlockId;
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

/// Where a menu's container slots live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage {
    /// The block entity at a position.
    Block(BlockPos),
    /// A double chest: the first half holds slots 0–26.
    Double(BlockPos, BlockPos),
    /// The player's ender chest, opened at an ender chest block.
    Ender(BlockPos),
    /// Live player storage. The flag selects the ender chest.
    Player(EntityId, bool),
    /// The menu's own slots (crafting grid and result).
    Local,
    /// A container entity: a chest or hopper minecart, a chest boat or raft.
    Entity(EntityId),
    /// The merchant (villager or wandering trader) of a merchant menu; the slots are the
    /// menu's own.
    Merchant(EntityId),
    /// The mount of a mount inventory menu: its saddle and body slots and its chest.
    Mount(EntityId),
}

/// A menu a block asks to open (`MenuProvider`).
#[derive(Clone, Debug, PartialEq)]
pub struct MenuRequest {
    /// The player that used the block.
    pub player: Option<EntityId>,
    /// The menu type.
    pub menu: MenuKind,
    /// Where its slots live.
    pub storage: Storage,
    /// The title.
    pub title: Component,
    /// The block (for `stillValid`).
    pub pos: BlockPos,
    /// The block that opened it.
    pub block: BlockId,
}

/// A container a player used whose loot waits for a structure search: it opens then.
#[derive(Clone, Debug)]
pub(crate) struct WaitingMenu {
    pub request: MenuRequest,
    /// The world it is in.
    pub world: u128,
    /// Its block entities when it was used.
    pub opened_on: [Option<u32>; 2],
}

/// What a plugin's [`crate::menu::prepare_block`] did for the menu it opens next.
#[derive(Clone, Debug)]
pub(crate) struct PreparedMenu {
    /// The caller's session: only that opening uses it.
    pub session: u64,
    /// The block's storage, whose lock let the player in.
    pub storage: Storage,
    /// A crafter's result and [`ContainerMenu::crafter_seen`] after its `CRAFT_PREPARE`.
    pub crafter: Option<(ItemStack, Vec<ItemStack>)>,
}

#[derive(Clone, Debug)]
pub(crate) enum PendingAction {
    Click(Box<PendingClick>),
    Close,
    Closing,
}

/// A shared menu action waiting for its listeners. The stacks are comparison guards only.
#[derive(Clone, Debug)]
pub(crate) struct PendingClick {
    pub event: Option<crate::event::Event>,
    pub input: hybrid_protocol::packets::play::serverbound::ContainerInput,
    pub slot: i16,
    pub button: i8,
    pub version: u64,
    pub cursor: ItemStack,
    pub items: Vec<ItemStack>,
}

/// The player's open container menu (`player.containerMenu`).
#[derive(Clone, Debug)]
pub struct ContainerMenu {
    /// Carried stack and synchronisation.
    pub state: MenuState,
    /// The menu type.
    pub kind: MenuKind,
    /// Where its container slots live.
    pub storage: Storage,
    /// The block it was opened at.
    pub pos: BlockPos,
    /// The block it was opened at.
    pub block: BlockId,
    /// The identities of the block entities it was opened on (`stillValid` compares them).
    pub opened_on: [Option<u32>; 2],
    /// The menu's own slots (crafting result and grid).
    pub local: Vec<ItemStack>,
    /// Crafting results to send right away (`slotChangedCraftingGrid`).
    pub(crate) result_updates: Vec<ItemStack>,
    /// Its `CRAFT_PREPARE` handlers run: a grid they change computes the result without
    /// asking them again (no endless recursion).
    pub(crate) preparing: bool,
    /// The menu's own data slots (stonecutter selection, anvil cost, smithing error).
    pub data: Vec<i32>,
    /// `AnvilMenu.itemName`.
    pub item_name: Option<String>,
    /// `AnvilMenu.repairItemCountCost`.
    pub repair_item_count_cost: i32,
    /// `AnvilMenu.onlyRenaming`.
    pub only_renaming: bool,
    /// The anvil fields plugins set (`AnvilView`): the "too expensive" limit and whether
    /// enchantments may exceed their maximum level.
    pub anvil: AnvilFields,
    /// `StonecutterMenu.input`: the input the recipe list was made for.
    pub last_input: ItemStack,
    /// The stonecutter recipes (indices) for the input; the loom's selectable patterns
    /// (`minecraft:banner_pattern` ids).
    pub recipes: Vec<usize>,
    /// The crafter grid the result display was computed for.
    pub(crate) crafter_grid: Vec<ItemStack>,
    /// `lastSlots`: the slots as `CrafterMenu.slotChanged` heard of them last, while plugins
    /// listen to `CRAFT_PREPARE` (else empty).
    pub(crate) crafter_seen: Vec<ItemStack>,
    /// `player.mayBuild()` of the last button click (the lectern's take button).
    pub may_build: bool,
    /// `StonecutterMenu.lastSoundTime`.
    pub last_sound: i64,
    /// The merchant menu's state.
    pub merchant: crate::state::menu::merchant::MerchantMenu,
    /// A furnace result was quick-moved: the following `onTake` counts nothing
    /// (`FurnaceResultSlot.removeCount` is spent).
    pub(crate) quick_crafted: bool,
    /// Opened by a plugin (`menu_open`): its container slots are the menu's own (`local`)
    /// and its events carry `crate::hooks::codes::menu_flag::PLUGIN`.
    pub plugin: bool,
    /// The UUID of the player it is open for, when plugins are loaded (0 otherwise): what its
    /// plugin events name.
    pub player: u128,
    /// The entity of the player it is open for (the source of the container game events).
    pub opener: Option<EntityId>,
    /// The plugin container whose slots a plugin menu shows (its `local` slots are a copy).
    pub shared: Option<std::sync::Arc<SharedContainer>>,
    /// The version of the plugin container's slots `local` holds.
    pub shared_version: u64,
    pub(crate) pending_action: Option<PendingAction>,
    /// Storage kept by the layer for an unrestricted view after block replacement.
    pub fallback: Option<Box<plugin::Fallback>>,
    /// Optional caller session. Range checks are independent of owner validity.
    pub session: u64,
    /// Whether a live binding checks the distance to its owner.
    pub reachable: bool,
    /// A virtual crafter has nine local inputs and a separate display.
    pub preview: ItemStack,
    /// Window actions awaiting the joint owner phase. While parked, no world-local
    /// code may follow the target's entity ids or block coordinates.
    pub remote: Option<Vec<hybrid_protocol::sets::ServerboundPlay>>,
}
pub(crate) mod data {
    /// The anvil fields of a menu (`AnvilView`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct AnvilFields {
        /// `repairItemCountCost`.
        pub repair_item_count_cost: i32,
        /// The "too expensive" limit.
        pub maximum_repair_cost: i32,
        /// Combined enchantments may exceed their maximum level.
        pub bypass_enchantment_level_restriction: bool,
    }
}

pub(crate) mod kind {
    use crate::recipe::CookingKind;

    /// The menu types this server opens (`MenuType`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum MenuKind {
        /// `generic_9xN`: chests, barrels, ender chests.
        Generic {
            /// Rows of nine slots (3 or 6).
            rows: u8,
        },
        /// `jukebox`: a single chest above a jukebox (`JukeboxMenu`, three rows); its data slot
        /// is the jukebox's playlist position.
        Jukebox,
        /// `generic_3x3`: dispensers and droppers.
        Dispenser,
        /// `hopper`.
        Hopper,
        /// `shulker_box`.
        ShulkerBox,
        /// `crafting`: the crafting table.
        Crafting,
        /// `furnace`, `blast_furnace`, `smoker`.
        Furnace(CookingKind),
        /// `stonecutter`.
        Stonecutter,
        /// `anvil`.
        Anvil,
        /// `grindstone`.
        Grindstone,
        /// `smithing`.
        Smithing,
        /// `brewing_stand`.
        BrewingStand,
        /// `enchantment`: the enchanting table.
        Enchantment,
        /// `loom`.
        Loom,
        /// `cartography_table`.
        CartographyTable,
        /// `crafter_3x3`: the grid of a crafter block entity and a result display slot after the
        /// player's inventory.
        Crafter,
        /// `lectern`: the book of a lectern, without the player's inventory.
        Lectern,
        /// `beacon`: the payment slot (the menu's own) and the beacon's levels and powers.
        Beacon,
        /// `merchant`: two payment slots and the result of a villager's or wandering trader's
        /// offer (the menu's own slots).
        Merchant,
        /// The inventory of a horse, llama, camel or nautilus (`HorseInventoryMenu`,
        /// `NautilusInventoryMenu`): saddle, body armour, then the chest columns (three rows each).
        /// It has no `minecraft:menu` type: `mount_screen_open` opens it.
        Mount {
            /// `inventoryColumns`.
            columns: u8,
        },
    }
}

pub(crate) mod plugin {
    use crate::item::ItemStack;
    use std::sync::{Arc, Mutex};

    /// A block's independent slots. Each half of a double chest detaches separately.
    #[derive(Debug, Clone)]
    pub struct Fallback {
        /// Handles kept alive with the view.
        pub stores: [Option<Arc<SharedContainer>>; 2],
        /// For double chests, a nonzero version marks an independent half.
        pub versions: [u64; 2],
        /// Neighbour updates may call plugins. Emit only after both halves are unlocked.
        pub(crate) defer_signal: bool,
        pub(crate) signal: bool,
    }

    /// The slots of a plugin container and their version, which every change raises.
    #[derive(Debug, Default)]
    pub struct SharedItems {
        /// The stacks by slot.
        pub items: Vec<ItemStack>,
        /// Raised by every change.
        pub version: u64,
        /// Per-slot contributions in insertion order, only for tracked virtual storage.
        pub(crate) contributions: Option<Vec<Vec<(u128, i32)>>>,
    }

    /// A plugin container: slots that live outside any world, shown by the plugin menus of all its
    /// viewers. A click locks it while it runs, so two viewers (also in two worlds) never take the
    /// same stack; every viewer's menu takes the change over with its next tick.
    #[derive(Debug, Default)]
    pub struct SharedContainer(pub(crate) Mutex<SharedItems>);
}
