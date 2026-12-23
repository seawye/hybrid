use crate::item;
use crate::item::{EquipmentSlot, ItemStack};
use crate::state::menu;
use crate::state::menu::{CONTAINER_MAX, ClickContext, MenuState};

/// Size of the ender chest inventory.
pub const ENDER_CHEST: usize = 27;

/// A stack the player drops (`Player.drop`): thrown from the eye position in look direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drop {
    /// The stack.
    pub stack: ItemStack,
    /// Whether the player threw it on purpose (it remembers the thrower).
    pub thrown: bool,
}

/// A result taken from a crafting grid (`ResultSlot.checkTakeAchievements`): the taken stack,
/// the recipe and the grid it was crafted from.
#[derive(Clone, Debug, PartialEq)]
pub struct Crafted {
    pub stack: ItemStack,
    pub recipe: Option<String>,
    pub ingredients: Vec<ItemStack>,
}

/// A player's inventory and its inventory menu.
#[derive(Clone, Debug)]
pub struct PlayerInventory {
    /// Hotbar (0–8) and main inventory (9–35).
    pub items: [ItemStack; 36],
    /// Feet, legs, chest, head.
    pub armor: [ItemStack; 4],
    /// Off hand.
    pub offhand: ItemStack,
    /// The body and saddle equipment slots: only commands and plugins fill them.
    pub body: ItemStack,
    pub saddle: ItemStack,
    /// Selected hotbar slot.
    pub selected: usize,
    /// Crafting grid of the inventory menu.
    pub craft: [ItemStack; 4],
    /// Crafting result of the inventory menu.
    pub craft_result: ItemStack,
    /// The ender chest inventory (`PlayerEnderChestContainer`).
    pub ender_chest: [ItemStack; ENDER_CHEST],
    /// The inventory menu's state (carried stack, synchronisation).
    pub menu: MenuState,
    /// The open container menu (`containerMenu` when it is not the inventory menu).
    pub container: Option<Box<menu::container::ContainerMenu>>,
    /// The block's menu a plugin prepared and may open next.
    pub(crate) prepared: Option<Box<menu::container::PreparedMenu>>,
    /// `containerCounter`: the id of the last opened container menu (1–100).
    pub container_counter: i32,
    /// Result slots of the crafting grid to send (`slotChangedCraftingGrid` sends them right
    /// away, in this order).
    pub(crate) result_updates: Vec<ItemStack>,
    /// Inventory slots [`Self::place_back`] filled, with their new stack, to send
    /// (`ClientboundSetPlayerInventoryPacket`) before the next menu broadcast.
    pub(crate) inventory_updates: Vec<(usize, ItemStack)>,
    /// Crafting results taken since the server last took them (statistics and triggers).
    pub crafted: Vec<Crafted>,
    /// A shift-click on the crafting result counted its statistic already
    /// (`ResultSlot.onQuickCraft`), so its `onTake` does not.
    pub(crate) quick_crafted: bool,
    /// The selected item of a bundle: its contents key and index ([`hybrid_item::bundle`]).
    pub bundle_selection: Option<(u64, i32)>,
    /// Statistics and triggers menus awarded since the server last took them.
    pub awards: Vec<crate::state::advancements::award::Award>,
    /// Armour and offhand changes from `Slot.setByPlayer` awaiting `onEquipItem` at the level.
    /// Each entry holds the slot, the old stack and the new stack.
    pub equips: Vec<(EquipmentSlot, ItemStack, ItemStack)>,
}

/// A menu kind: its slots and their rules (`Slot` subclasses and the menu's overrides).
pub trait MenuSlots {
    /// The menu's state.
    fn state(&mut self) -> &mut MenuState;
    /// The menu's state, read only.
    fn state_ref(&self) -> &MenuState;
    /// `triggerSlotListeners` of `broadcastChanges`, for the menus that listen to their own
    /// slots.
    fn trigger_slot_listeners(&mut self) {}
    /// Number of slots.
    fn slot_count(&self) -> usize;
    /// `Slot.getItem`; the empty stack for invalid indices.
    fn item(&self, slot: usize) -> &ItemStack;
    /// The stack of a slot for in-place count changes (`moveItemStackTo`).
    fn item_mut(&mut self, slot: usize) -> Option<&mut ItemStack>;
    /// `Container.setItem` of the slot's container (with its own reactions, e.g. a crafting
    /// grid recomputing its result).
    fn set_item(
        &mut self,
        _data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: ItemStack,
    );
    /// `Slot.setChanged`.
    fn set_changed(&mut self, _data: Option<&hybrid_gamedata::GameData>, _slot: usize) {}
    /// `Container.setItem` of the slot's container as a plugin's inventory write runs it
    /// (Bukkit's `Inventory.setItem`), not `Slot.set`: a container that reacts to its own
    /// changes (a workstation's `slotsChanged`) reacts once, where a player's click (`set_item`
    /// and `set_changed`) makes it react twice, as in Vanilla.
    fn container_set_item(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: ItemStack,
    ) {
        self.set_item(data, slot, stack);
        self.set_changed(data, slot);
    }
    /// `slotsChanged(player.getInventory())`, what a bundle calls after it changed a stack in
    /// place: crafting grids recompute their result, other menus their own reactions.
    fn inventory_slots_changed(&mut self, _data: Option<&hybrid_gamedata::GameData>) {}
    /// What a slot does in `setByPlayer(stack, previous)` before it sets the stack
    /// (`ArmorSlot`: the owner's `onEquipItem`).
    fn before_set_by_player(&mut self, _slot: usize, _stack: &ItemStack, _previous: &ItemStack) {}
    /// `Slot.mayPlace`.
    fn may_place(
        &self,
        _data: Option<&hybrid_gamedata::GameData>,
        _slot: usize,
        _stack: &ItemStack,
    ) -> bool {
        true
    }
    /// `Slot.mayPickup`.
    fn may_pickup(&self, _data: Option<&hybrid_gamedata::GameData>, _slot: usize) -> bool {
        true
    }
    /// `Slot.getMaxStackSize()`.
    fn slot_max(&self, _slot: usize) -> i32 {
        CONTAINER_MAX
    }
    /// `Slot.getMaxStackSize(stack)`.
    fn max_stack(&self, slot: usize, stack: &ItemStack) -> i32 {
        self.slot_max(slot).min(item::max_stack_size(stack))
    }
    /// The slot is in a `ResultContainer`, which always hands out its whole stack.
    fn result_container(&self, _slot: usize) -> bool {
        false
    }
    /// `Slot.remove(amount)` (`Container.removeItem`; `ResultContainer.removeItem` takes the
    /// whole stack).
    fn remove(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        amount: i32,
    ) -> ItemStack {
        let amount = if self.result_container(slot) {
            i32::MAX
        } else {
            amount
        };
        let taken = self
            .item_mut(slot)
            .map(|s| s.split(amount))
            .unwrap_or_default();
        if !taken.is_empty() {
            self.slot_contents_changed(data, slot);
        }
        taken
    }
    /// What a container does when one of its slots changed outside `set_item` (a crafting
    /// grid recomputes its result).
    fn slot_contents_changed(&mut self, _data: Option<&hybrid_gamedata::GameData>, _slot: usize) {}
    /// `Slot.onTake`.
    fn on_take(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        _taken: &mut ItemStack,
        _ctx: ClickContext,
        _drops: &mut Vec<Drop>,
    ) {
        self.set_changed(data, slot);
    }
    /// `Slot.onQuickCraft(picked, count)` (stats of result slots).
    fn on_quick_craft(
        &mut self,
        _data: Option<&hybrid_gamedata::GameData>,
        _slot: usize,
        _count: i32,
    ) {
    }
    /// `Slot.onSwapCraft(count)`.
    fn on_swap_craft(&mut self, _slot: usize, _count: i32) {}
    /// `AbstractContainerMenu.quickMoveStack` (shift click).
    fn quick_move(
        &mut self,
        _data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) -> ItemStack;
    /// `canDragTo`.
    fn can_drag_to(&self, _slot: usize) -> bool {
        true
    }
    /// `canTakeItemForPickAll`.
    fn can_take_for_pick_all(&self, _slot: usize) -> bool {
        true
    }
    /// The player's inventory (`player.getInventory()`).
    fn inventory(&mut self) -> &mut PlayerInventory;
    /// Number of data slots.
    fn data_count(&self) -> usize {
        0
    }
    /// The value of a data slot.
    fn data(&self, _index: usize) -> i32 {
        0
    }
}
