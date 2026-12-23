//! The player inventory (`Inventory`) and the inventory menu of container 0 (`InventoryMenu`)
//! with Vanilla's click handling and slot synchronisation.
//!
//! Menu slots: 0 crafting result, 1–4 crafting grid, 5–8 armour (head, chest, legs, feet),
//! 9–35 main inventory, 36–44 hotbar, 45 off hand. Inventory indices: 0–8 hotbar, 9–35 main,
//! 36–39 armour (feet, legs, chest, head), 40 off hand.

use hybrid_data::names;
use hybrid_protocol::packets::play::clientbound::{ContainerSetSlot, SetPlayerInventory};
use hybrid_protocol::packets::play::serverbound::{ContainerInput, HashedStack};

use crate::item::{self, EquipmentSlot, ItemStack, ToolTable};
use crate::sink::PacketSink;
use crate::slots::{self as menu, MenuSlots, MenuState};

pub use crate::slots::ClickContext;

/// Slots of the inventory menu.
pub const MENU_SLOTS: usize = 46;
/// Hotbar size (`Inventory.getSelectionSize`).
pub const HOTBAR: usize = 9;
/// Off hand inventory index.
pub const OFFHAND: usize = 40;
/// Inventory index of the body slot (`Inventory.EQUIPMENT_SLOT_MAPPING`).
pub const BODY: usize = 41;
/// Inventory index of the saddle slot.
pub const SADDLE: usize = 42;
pub use crate::state::inventory::{Crafted, Drop, ENDER_CHEST, PlayerInventory};

/// Where a menu slot is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotRef {
    Result,
    Craft(usize),
    Inv(usize),
}

fn slot_ref(menu_slot: usize) -> Option<SlotRef> {
    Some(match menu_slot {
        0 => SlotRef::Result,
        1..=4 => SlotRef::Craft(menu_slot - 1),
        5..=8 => SlotRef::Inv(39 - (menu_slot - 5)),
        9..=35 => SlotRef::Inv(menu_slot),
        36..=44 => SlotRef::Inv(menu_slot - 36),
        45 => SlotRef::Inv(OFFHAND),
        _ => return None,
    })
}

/// The menu slot that shows an inventory index (`findSlot`).
pub fn menu_slot_of(inventory_index: usize) -> Option<usize> {
    Some(match inventory_index {
        0..=8 => inventory_index + 36,
        9..=35 => inventory_index,
        36..=39 => 8 - (inventory_index - 36),
        OFFHAND => 45,
        _ => return None,
    })
}

/// The armour slot of menu slots 5–8.
fn armor_slot(menu_slot: usize) -> Option<EquipmentSlot> {
    match menu_slot {
        5 => Some(EquipmentSlot::Head),
        6 => Some(EquipmentSlot::Chest),
        7 => Some(EquipmentSlot::Legs),
        8 => Some(EquipmentSlot::Feet),
        _ => None,
    }
}

impl Default for PlayerInventory {
    fn default() -> Self {
        PlayerInventory {
            items: std::array::from_fn(|_| ItemStack::EMPTY),
            armor: std::array::from_fn(|_| ItemStack::EMPTY),
            offhand: ItemStack::EMPTY,
            body: ItemStack::EMPTY,
            saddle: ItemStack::EMPTY,
            selected: 0,
            craft: std::array::from_fn(|_| ItemStack::EMPTY),
            craft_result: ItemStack::EMPTY,
            ender_chest: std::array::from_fn(|_| ItemStack::EMPTY),
            menu: MenuState::new(0, MENU_SLOTS, 0),
            container: None,
            container_counter: 0,
            prepared: None,
            result_updates: Vec::new(),
            inventory_updates: Vec::new(),
            crafted: Vec::new(),
            quick_crafted: false,
            bundle_selection: None,
            awards: Vec::new(),
            equips: Vec::new(),
        }
    }
}

impl PlayerInventory {
    // --- Inventory (`Inventory`) ---------------------------------------------------------

    /// The stack at an inventory index (0–42).
    pub fn get(&self, index: usize) -> &ItemStack {
        match index {
            0..=35 => self.items.get(index),
            36..=39 => self.armor.get(index - 36),
            OFFHAND => Some(&self.offhand),
            BODY => Some(&self.body),
            SADDLE => Some(&self.saddle),
            _ => None,
        }
        .unwrap_or(&ItemStack::EMPTY)
    }

    /// The stack at an inventory index, mutably.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut ItemStack> {
        match index {
            0..=35 => self.items.get_mut(index),
            36..=39 => self.armor.get_mut(index - 36),
            OFFHAND => Some(&mut self.offhand),
            BODY => Some(&mut self.body),
            SADDLE => Some(&mut self.saddle),
            _ => None,
        }
    }

    /// Sets an inventory index.
    pub fn set(&mut self, index: usize, stack: ItemStack) {
        if let Some(slot) = self.get_mut(index) {
            *slot = stack;
        }
    }

    /// `Inventory.contains(stack)`: a stack of the same item and components anywhere.
    pub fn contains(&self, stack: &ItemStack) -> bool {
        self.items
            .iter()
            .chain(self.armor.iter())
            .chain([&self.offhand, &self.body, &self.saddle])
            .any(|s| !s.is_empty() && s.same_item_same_components(stack))
    }

    /// The stack on the cursor (`containerMenu.getCarried()`): the open container menu's
    /// carried stack, else the inventory menu's. Commands, `/clear` and plugins read and
    /// write the cursor through this, never through `menu.carried` directly.
    pub fn carried(&self) -> &ItemStack {
        match self.container.as_deref() {
            Some(menu) => &menu.state.carried,
            None => &self.menu.carried,
        }
    }

    /// [`Self::carried`], mutably (`containerMenu.setCarried`).
    pub fn carried_mut(&mut self) -> &mut ItemStack {
        match self.container.as_deref_mut() {
            Some(menu) => &mut menu.state.carried,
            None => &mut self.menu.carried,
        }
    }

    /// The selected hotbar stack (`getSelectedItem`).
    pub fn selected_item(&self) -> &ItemStack {
        self.get(self.selected)
    }

    /// The selected hotbar stack, mutably.
    pub fn selected_item_mut(&mut self) -> Option<&mut ItemStack> {
        self.items.get_mut(self.selected)
    }

    /// The stack in an equipment slot.
    pub fn equipment(&self, slot: EquipmentSlot) -> &ItemStack {
        match slot {
            EquipmentSlot::MainHand => self.selected_item(),
            EquipmentSlot::OffHand => &self.offhand,
            EquipmentSlot::Feet => self.get(36),
            EquipmentSlot::Legs => self.get(37),
            EquipmentSlot::Chest => self.get(38),
            EquipmentSlot::Head => self.get(39),
            EquipmentSlot::Body | EquipmentSlot::Saddle => &ItemStack::EMPTY,
        }
    }

    fn has_remaining_space(slot: &ItemStack, new: &ItemStack) -> bool {
        !slot.is_empty()
            && slot.same_item_same_components(new)
            && item::is_stackable(slot)
            && slot.count < item::max_stack_size(slot).min(menu::CONTAINER_MAX)
    }

    /// How many of `stack` [`PlayerInventory::add`] would take (Bukkit's `canHold`).
    pub fn room_for(&self, stack: &ItemStack) -> i32 {
        if stack.is_empty() {
            return 0;
        }
        if item::is_damageable(stack) && item::damage(stack) > 0 {
            return if self.free_slot().is_some() {
                stack.count
            } else {
                0
            };
        }
        let max = item::max_stack_size(stack).min(menu::CONTAINER_MAX);
        let mut room: i32 = 0;
        // The off hand only takes more of what it holds (`getSlotWithRemainingSpace`).
        let offhand = (!self.offhand.is_empty()).then_some(&self.offhand);
        for slot in self.items.iter().chain(offhand) {
            if slot.is_empty() {
                room = room.saturating_add(max);
            } else if Self::has_remaining_space(slot, stack) {
                let max = item::max_stack_size(slot).min(menu::CONTAINER_MAX);
                room = room.saturating_add(max.saturating_sub(slot.count));
            }
            if room >= stack.count {
                return stack.count;
            }
        }
        room
    }

    /// `getFreeSlot`.
    pub fn free_slot(&self) -> Option<usize> {
        self.items.iter().position(ItemStack::is_empty)
    }

    /// `getSlotWithRemainingSpace`.
    pub fn slot_with_remaining_space(&self, new: &ItemStack) -> Option<usize> {
        if Self::has_remaining_space(self.selected_item(), new) {
            return Some(self.selected);
        }
        if Self::has_remaining_space(&self.offhand, new) {
            return Some(OFFHAND);
        }
        self.items
            .iter()
            .position(|s| Self::has_remaining_space(s, new))
    }

    /// `addResource(slot, stack)`: returns the count that did not fit.
    fn add_resource_at(&mut self, slot: usize, stack: &ItemStack) -> i32 {
        let count = stack.count;
        let Some(target) = self.get_mut(slot) else {
            return count;
        };
        if target.is_empty() {
            *target = ItemStack {
                count: 0,
                ..stack.clone()
            };
        }
        let max_to_add = item::max_stack_size(target)
            .min(menu::CONTAINER_MAX)
            .saturating_sub(target.count);
        let to_add = count.min(max_to_add).max(0);
        target.grow(to_add);
        count - to_add
    }

    fn add_resource(&mut self, stack: &ItemStack) -> i32 {
        match self
            .slot_with_remaining_space(stack)
            .or_else(|| self.free_slot())
        {
            Some(slot) => self.add_resource_at(slot, stack),
            None => stack.count,
        }
    }

    /// `Inventory.add(slot, stack)`: moves what fits from `stack` into the inventory (`slot`
    /// `None` = anywhere). Returns whether the stack was consumed. Partial insertion leaves the
    /// remainder in `stack` and returns false. Infinite materials consume any remainder.
    pub fn add(&mut self, slot: Option<usize>, stack: &mut ItemStack, infinite: bool) -> bool {
        if stack.is_empty() {
            return false;
        }
        if item::is_damageable(stack) && item::damage(stack) > 0 {
            let slot = slot.or_else(|| self.free_slot());
            return match slot {
                Some(slot) => {
                    self.set(slot, std::mem::take(stack));
                    true
                }
                None if infinite => {
                    *stack = ItemStack::EMPTY;
                    true
                }
                None => false,
            };
        }
        loop {
            let last = stack.count;
            let rest = match slot {
                Some(slot) => self.add_resource_at(slot, stack),
                None => self.add_resource(stack),
            };
            stack.count = rest;
            if stack.count <= 0 {
                *stack = ItemStack::EMPTY;
                return true;
            }
            if stack.count >= last {
                if infinite {
                    *stack = ItemStack::EMPTY;
                    return true;
                }
                return false;
            }
        }
    }

    /// `placeItemBackInInventory`: what does not fit is dropped; every slot that took some is
    /// sent (`ClientboundSetPlayerInventoryPacket`, with the next menu broadcast).
    pub fn place_back(&mut self, stack: ItemStack, infinite: bool, drops: &mut Vec<Drop>) {
        self.place_back_inner(stack, infinite, drops, true);
    }

    /// `placeItemBackInInventory(stack, false, ...)`: like [`Self::place_back`] without the
    /// inventory slot packets (recipe placement).
    pub fn place_back_unsent(&mut self, stack: ItemStack, infinite: bool, drops: &mut Vec<Drop>) {
        self.place_back_inner(stack, infinite, drops, false);
    }

    fn place_back_inner(
        &mut self,
        mut stack: ItemStack,
        infinite: bool,
        drops: &mut Vec<Drop>,
        send: bool,
    ) {
        while !stack.is_empty() {
            let Some(slot) = self
                .slot_with_remaining_space(&stack)
                .or_else(|| self.free_slot())
            else {
                drops.push(Drop {
                    stack,
                    thrown: false,
                });
                break;
            };
            let space = item::max_stack_size(&stack).saturating_sub(self.get(slot).count);
            let mut part = stack.split(space);
            if self.add(Some(slot), &mut part, infinite) && send {
                let item = self.get(slot).clone();
                self.inventory_updates.push((slot, item));
            }
        }
    }

    /// `removeFromSelected`: one item, or the whole stack.
    pub fn remove_from_selected(&mut self, all: bool) -> ItemStack {
        let selected = self.selected;
        let Some(stack) = self.items.get_mut(selected) else {
            return ItemStack::EMPTY;
        };
        if stack.is_empty() {
            return ItemStack::EMPTY;
        }
        let n = if all { stack.count } else { 1 };
        stack.split(n)
    }

    /// `ServerPlayer.drop(all)` (Q / Ctrl+Q): the removed stack; the client already predicted
    /// the slot.
    pub fn drop_selected(&mut self, all: bool) -> ItemStack {
        let removed = self.remove_from_selected(all);
        let current = self.selected_item().clone();
        match &mut self.container {
            Some(open) => {
                if let Some(slot) = open.slot_of_inventory(self.selected) {
                    open.state.set_remote(slot, &current);
                }
            }
            None => {
                if let Some(slot) = menu_slot_of(self.selected) {
                    self.menu.set_remote(slot, &current);
                }
            }
        }
        removed
    }

    /// Swaps main and off hand (`SWAP_ITEM_WITH_OFFHAND`).
    pub fn swap_hands(&mut self) {
        let selected = self.selected;
        if let Some(main) = self.items.get_mut(selected) {
            std::mem::swap(main, &mut self.offhand);
        }
    }

    /// `pickSlot`/`addAndPickItem` helper: `getSuitableHotbarSlot`.
    pub fn suitable_hotbar_slot(&self) -> usize {
        for i in 0..HOTBAR {
            let index = (self.selected + i) % HOTBAR;
            if self.get(index).is_empty() {
                return index;
            }
        }
        for i in 0..HOTBAR {
            let index = (self.selected + i) % HOTBAR;
            if item::enchantments(self.get(index)).is_empty() {
                return index;
            }
        }
        self.selected
    }

    /// `findSlotMatchingItem`.
    pub fn find_matching(&self, stack: &ItemStack) -> Option<usize> {
        self.items
            .iter()
            .position(|s| !s.is_empty() && s.same_item_same_components(stack))
    }

    /// `Player.tryPickItem` with `addAndPickItem`/`pickSlot`: selects or fetches `stack` for
    /// the hotbar. Returns whether the selected slot changed (`set_held_slot` to send).
    pub fn pick_item(&mut self, stack: ItemStack, infinite: bool) -> bool {
        let (target, source) = self.pick_slots(&stack);
        self.pick_item_at(stack, infinite, target, source)
    }

    /// The slots of `tryPickItem` for `stack` (Paper's `PlayerPickItemEvent`): the hotbar slot
    /// it goes to and the slot that holds it, `None` for none.
    pub fn pick_slots(&self, stack: &ItemStack) -> (usize, Option<usize>) {
        let source = self.find_matching(stack);
        let target = match source {
            Some(slot) if slot < HOTBAR => slot,
            _ => self.suitable_hotbar_slot(),
        };
        (target, source)
    }

    /// [`Self::pick_item`] with the slots of [`Self::pick_slots`] as a plugin may have changed
    /// them: the source slot's stack trades places with the target slot's, which is selected
    /// (a hotbar source that is the target is only selected); without a source a player with
    /// infinite materials gets `stack` there. Out of range slots pick nothing.
    pub fn pick_item_at(
        &mut self,
        stack: ItemStack,
        infinite: bool,
        target: usize,
        source: Option<usize>,
    ) -> bool {
        let before = self.selected;
        if target >= HOTBAR || source.is_some_and(|s| s >= self.items.len()) {
            return false;
        }
        match source {
            Some(slot) if slot == target => self.selected = slot,
            Some(slot) => {
                self.selected = target;
                self.items.swap(target, slot);
            }
            None if infinite => {
                self.selected = target;
                if !self.get(target).is_empty()
                    && let Some(free) = self.free_slot()
                {
                    self.items.swap(target, free);
                }
                self.set(target, stack);
            }
            None => {}
        }
        self.selected != before
    }

    // --- Inventory menu (`InventoryMenu`) ------------------------------------------------

    /// `Slot.mayPickup` of the armour slots: a stack with Curse of Binding stays unless the
    /// player is in creative.
    pub(crate) fn armor_locked(
        &self,
        game_data: Option<&hybrid_gamedata::GameData>,
        stack: &ItemStack,
    ) -> bool {
        !self.menu.creative && game_data.is_some_and(|d| d.prevents_armor_change(stack))
    }

    /// `slotChangedCraftingGrid`: the result of the 2×2 grid; the client gets it at once.
    fn craft_changed(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        let result = game_data.map_or(ItemStack::EMPTY, |d| {
            let input = crate::recipe::CraftingInput::of(2, 2, &self.craft);
            d.recipes
                .crafting_for(&input)
                .map(|r| d.recipes.assemble(game_data, r, &input))
                .unwrap_or_default()
        });
        self.craft_result = result.clone();
        self.menu.set_remote(0, &result);
        self.result_updates.push(result);
    }

    /// `CRAFT_PREPARE` (Bukkit's `PrepareItemCraftEvent`) for a 2 × 2 crafting result computed
    /// since the last [`Self::flush_result_updates`], in `world` (whose handlers read the grid
    /// through this inventory): the result a plugin set, for [`Self::set_craft_prepared`].
    pub fn craft_prepared(
        &self,
        game_data: Option<&hybrid_gamedata::GameData>,
        hooks: &dyn crate::hooks::GameHooks,
        world: crate::hooks::HookWorld<'_>,
        player: u128,
    ) -> Option<ItemStack> {
        if self.result_updates.is_empty() {
            return None;
        }
        let grid = (&self.craft[..], 2, 2);
        let world = world.with_player(player, self);
        menu::craft_prepare_event(game_data, hooks, world, player, &self.craft_result, grid)
    }

    /// Whether a 2 × 2 crafting result waits for [`Self::craft_prepared`].
    pub fn craft_prepare_due(&self) -> bool {
        !self.result_updates.is_empty()
    }

    /// The crafting result a plugin set in [`Self::craft_prepared`].
    pub fn set_craft_prepared(&mut self, new: ItemStack) {
        self.menu.set_remote(0, &new);
        if let Some(last) = self.result_updates.last_mut() {
            *last = new.clone();
        }
        self.craft_result = new;
    }

    /// Sends the inventory slots [`Self::place_back`] filled (`set_player_inventory`) and the
    /// crafting results [`Self::craft_changed`] computed (`ClientboundContainerSetSlotPacket`
    /// of slot 0).
    pub fn flush_result_updates(&mut self, sink: &dyn PacketSink) {
        for (slot, contents) in std::mem::take(&mut self.inventory_updates) {
            sink.send(&SetPlayerInventory {
                slot: i32::try_from(slot).unwrap_or(0),
                item: contents,
            });
        }
        for item in std::mem::take(&mut self.result_updates) {
            let state_id = self.menu.next_state_id();
            sink.send(&ContainerSetSlot {
                container_id: 0,
                state_id,
                slot: 0,
                item,
            });
        }
    }

    /// `ResultSlot.onTake`: one of every ingredient is used up; remainders stay in the grid or
    /// go to the inventory.
    fn take_crafted(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        taken: &ItemStack,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) {
        let Some(data) = game_data else {
            return;
        };
        let input = crate::recipe::CraftingInput::of(2, 2, &self.craft);
        let recipe = data.recipes.crafting_for(&input);
        let counted = if std::mem::take(&mut self.quick_crafted) {
            &ItemStack::EMPTY
        } else {
            taken
        };
        self.crafted
            .push(crafted(game_data, counted, recipe, self.craft.to_vec()));
        let remaining = data.recipes.remainders(recipe, &input);
        for y in 0..input.height {
            for x in 0..input.width {
                let slot = x + input.left + (y + input.top) * 2;
                let replacement = remaining
                    .get(x + y * input.width)
                    .cloned()
                    .unwrap_or_default();
                take_ingredient(game_data, self, 1 + slot, replacement, ctx, drops);
            }
        }
    }

    /// `handleSetCreativeModeSlot` for a valid menu slot (1–45).
    pub fn set_creative_slot(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        menu_slot: usize,
        stack: &ItemStack,
    ) {
        menu::set_by_player(game_data, self, menu_slot, stack.clone());
        self.menu.set_remote(menu_slot, stack);
    }

    /// `InventoryMenu.removed` (closing the inventory): the carried stack and the crafting
    /// grid go back into the inventory or are dropped.
    pub fn close(&mut self, infinite: bool, drops: &mut Vec<Drop>) {
        let carried = std::mem::take(&mut self.menu.carried);
        self.place_back(carried, infinite, drops);
        self.craft_result = ItemStack::EMPTY;
        for i in 0..self.craft.len() {
            let stack = self
                .craft
                .get_mut(i)
                .map(std::mem::take)
                .unwrap_or_default();
            self.place_back(stack, infinite, drops);
        }
    }

    /// `doClick` on the inventory menu.
    pub fn click(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        slot: i16,
        button: i8,
        input: ContainerInput,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) {
        menu::click(data, self, slot, button, input, ctx, drops);
    }

    /// The client's state id.
    pub fn state_id(&self) -> i32 {
        self.menu.state_id()
    }

    /// Takes over the client's predictions of a click.
    pub fn receive_predictions(&mut self, changed: &[(i16, HashedStack)], carried: &HashedStack) {
        menu::receive_predictions(&mut self.menu, changed, carried);
    }

    /// `sendAllDataToRemote`.
    pub fn send_all(&mut self, sink: &dyn PacketSink) {
        self.flush_result_updates(sink);
        menu::send_all(self, sink);
    }

    /// `broadcastChanges`.
    pub fn broadcast_changes(&mut self, sink: &dyn PacketSink) {
        self.flush_result_updates(sink);
        menu::broadcast_changes(self, sink);
    }

    /// `broadcastFullState`.
    pub fn broadcast_full_state(&mut self, sink: &dyn PacketSink) {
        self.flush_result_updates(sink);
        menu::broadcast_full_state(self, sink);
    }
}

/// `ResultSlot.onQuickCraft` → `checkTakeAchievements`: `onCraftedBy` of the shift-clicked
/// result with the count moved.
pub(crate) fn quick_crafted(
    awards: &mut Vec<crate::state::advancements::award::Award>,
    item: u16,
    count: i32,
) {
    if count > 0 && item != 0 {
        let stat = crate::stats::Stat::of(crate::stats::StatType::Crafted, item);
        awards.push(crate::state::advancements::award::Award::Stat(stat, count));
    }
}

/// `ResultSlot.checkTakeAchievements` of crafting recipe `recipe` from `grid`.
pub(crate) fn crafted(
    data: Option<&hybrid_gamedata::GameData>,
    taken: &ItemStack,
    recipe: Option<usize>,
    grid: Vec<ItemStack>,
) -> Crafted {
    let recipe = recipe.and_then(|i| data?.recipes.crafting.get(i).map(|r| r.id.clone()));
    Crafted {
        stack: taken.clone(),
        recipe,
        ingredients: grid,
    }
}

/// One cell of `ResultSlot.onTake`: removes one item from crafting slot `slot` of `s` and puts
/// the recipe's remainder for it back into the grid, the inventory or the world.
pub(crate) fn take_ingredient<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    mut replacement: ItemStack,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) {
    if !s.item(slot).is_empty() {
        s.remove(data, slot, 1);
    }
    if replacement.is_empty() {
        return;
    }
    let current = s.item(slot).clone();
    if current.is_empty() {
        s.set_item(data, slot, replacement);
    } else if current.same_item_same_components(&replacement) {
        replacement.grow(current.count);
        s.set_item(data, slot, replacement);
    } else if !s.inventory().add(None, &mut replacement, ctx.infinite) || !replacement.is_empty() {
        drops.push(Drop {
            stack: replacement,
            thrown: false,
        });
    }
}

/// The plugin events of a click on the inventory menu before it runs (`INVENTORY_CLICK`,
/// `INVENTORY_DRAG`, `CRAFT_ITEM` on the result slot). `false` when a plugin cancelled it: the
/// caller skips the click and resends the menu. `menu` lends the inventory, with what else the
/// handlers may read and change.
pub fn click_events<L: crate::hooks::LentMenu>(
    menu: &mut L,
    game_data: Option<&hybrid_gamedata::GameData>,
    hooks: &dyn crate::hooks::GameHooks,
    player: u128,
    (slot, button, input): (i16, i8, ContainerInput),
) -> bool {
    let info = menu::MenuEventInfo {
        player,
        key: names::creative_mode_tab::INVENTORY,
        flags: 0,
        world: crate::hooks::HookWorld::NONE,
    };
    menu::click_event(game_data, menu, hooks, info, slot, button, input)
        && (slot != 0
            || menu::craft_item_event(
                game_data,
                hooks,
                info,
                menu,
                |menu| {
                    let inv = menu.inventory();
                    (&inv.craft_result, &inv.menu.carried, (&inv.craft[..], 2, 2))
                },
                slot,
                button,
                input,
            ))
}

impl crate::hooks::LentMenu for PlayerInventory {
    fn inventory(&self) -> &PlayerInventory {
        self
    }

    fn inventory_mut(&mut self) -> &mut PlayerInventory {
        self
    }

    fn slots(&self) -> &dyn MenuSlots {
        self
    }

    fn slots_mut(&mut self) -> &mut dyn MenuSlots {
        self
    }
}

impl MenuSlots for PlayerInventory {
    fn state(&mut self) -> &mut MenuState {
        &mut self.menu
    }

    fn state_ref(&self) -> &MenuState {
        &self.menu
    }

    fn slot_count(&self) -> usize {
        MENU_SLOTS
    }

    fn item(&self, slot: usize) -> &ItemStack {
        match slot_ref(slot) {
            Some(SlotRef::Result) => &self.craft_result,
            Some(SlotRef::Craft(i)) => self.craft.get(i).unwrap_or(&ItemStack::EMPTY),
            Some(SlotRef::Inv(i)) => self.get(i),
            None => &ItemStack::EMPTY,
        }
    }

    fn item_mut(&mut self, slot: usize) -> Option<&mut ItemStack> {
        match slot_ref(slot)? {
            SlotRef::Result => Some(&mut self.craft_result),
            SlotRef::Craft(i) => self.craft.get_mut(i),
            SlotRef::Inv(i) => self.get_mut(i),
        }
    }

    fn set_item(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: ItemStack,
    ) {
        match slot_ref(slot) {
            Some(SlotRef::Result) => self.craft_result = stack,
            Some(SlotRef::Craft(i)) => {
                if let Some(s) = self.craft.get_mut(i) {
                    *s = stack;
                }
                self.craft_changed(game_data);
            }
            Some(SlotRef::Inv(i)) => self.set(i, stack),
            None => {}
        }
    }

    fn result_container(&self, slot: usize) -> bool {
        matches!(slot_ref(slot), Some(SlotRef::Result))
    }

    fn inventory_slots_changed(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        self.craft_changed(game_data);
    }

    fn slot_contents_changed(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
    ) {
        if let Some(SlotRef::Craft(_)) = slot_ref(slot) {
            self.craft_changed(game_data);
        }
    }

    fn before_set_by_player(&mut self, slot: usize, stack: &ItemStack, previous: &ItemStack) {
        let equipment = match slot {
            45 => Some(EquipmentSlot::OffHand),
            _ => armor_slot(slot),
        };
        if let Some(eq) = equipment {
            self.equips.push((eq, previous.clone(), stack.clone()));
        }
    }

    fn may_place(
        &self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: &ItemStack,
    ) -> bool {
        match armor_slot(slot) {
            // `ArmorSlot.mayPlace`: `isEquippableInSlot` for the player.
            Some(eq) => item::equippable(stack).is_some_and(|e| {
                e.slot == eq && e.can_be_equipped_by(game_data, hybrid_data::entity::ids::PLAYER.0)
            }),
            None => slot != 0,
        }
    }

    fn may_pickup(&self, game_data: Option<&hybrid_gamedata::GameData>, slot: usize) -> bool {
        if armor_slot(slot).is_some() {
            let stack = self.item(slot);
            return stack.is_empty() || !self.armor_locked(game_data, stack);
        }
        true
    }

    fn slot_max(&self, slot: usize) -> i32 {
        if armor_slot(slot).is_some() {
            1
        } else {
            menu::CONTAINER_MAX
        }
    }

    fn on_take(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        taken: &mut ItemStack,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) {
        if slot == 0 {
            self.take_crafted(data, taken, ctx, drops);
        }
    }

    /// `ResultSlot.onQuickCraft`: the crafted statistic of what a shift-click moved.
    fn on_quick_craft(
        &mut self,
        _data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        count: i32,
    ) {
        if slot == 0 {
            quick_crafted(&mut self.awards, self.craft_result.item, count);
            self.quick_crafted = true;
        }
    }

    fn quick_move(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        index: usize,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) -> ItemStack {
        let original = self.item(index).clone();
        if original.is_empty() {
            return ItemStack::EMPTY;
        }
        let mut stack = original.clone();
        let eq = item::equipment_slot(&original);
        let armor_dest = match eq {
            EquipmentSlot::Head => Some(5),
            EquipmentSlot::Chest => Some(6),
            EquipmentSlot::Legs => Some(7),
            EquipmentSlot::Feet => Some(8),
            _ => None,
        };
        let moved = if index == 0 {
            let moved = menu::move_to(data, self, &mut stack, 9, 45, true);
            if moved {
                self.on_quick_craft(data, index, original.count - stack.count);
            }
            moved
        } else if (1..9).contains(&index) {
            menu::move_to(data, self, &mut stack, 9, 45, false)
        } else if let Some(pos) = armor_dest.filter(|&p| self.item(p).is_empty()) {
            menu::move_to(data, self, &mut stack, pos, pos + 1, false)
        } else if eq == EquipmentSlot::OffHand && self.item(45).is_empty() {
            menu::move_to(data, self, &mut stack, 45, 46, false)
        } else if (9..36).contains(&index) {
            menu::move_to(data, self, &mut stack, 36, 45, false)
        } else if (36..45).contains(&index) {
            menu::move_to(data, self, &mut stack, 9, 36, false)
        } else {
            menu::move_to(data, self, &mut stack, 9, 45, false)
        };
        if !moved {
            return ItemStack::EMPTY;
        }
        let result =
            menu::finish_quick_move(data, self, index, stack.clone(), &original, ctx, drops);
        if index == 0 && !result.is_empty() {
            // `player.drop(stack, false)`: what did not fit of the crafted stack.
            if !stack.is_empty() {
                drops.push(Drop {
                    stack,
                    thrown: false,
                });
            }
        }
        result
    }

    fn can_take_for_pick_all(&self, slot: usize) -> bool {
        slot != 0
    }

    fn inventory(&mut self) -> &mut PlayerInventory {
        self
    }
}

/// `Player.getDestroySpeed` with the player's `mining_efficiency` and `block_break_speed`, the
/// dig effects (Haste / Conduit Power amplification, Mining Fatigue amplifier), the
/// `submerged_mining_speed` while the eyes are in water, and whether it stands on the ground.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
pub fn destroy_speed(
    tools: &ToolTable,
    stack: &ItemStack,
    state: hybrid_data::block::BlockState,
    mining_efficiency: f32,
    dig_speed: Option<i32>,
    mining_fatigue: Option<i32>,
    block_break_speed: f32,
    submerged_mining_speed: Option<f32>,
    on_ground: bool,
) -> f32 {
    let mut speed = tools.destroy_speed(stack, state);
    if speed > 1.0 {
        speed += mining_efficiency;
    }
    speed = dig_effects(speed, dig_speed, mining_fatigue);
    speed *= block_break_speed;
    if let Some(factor) = submerged_mining_speed {
        speed *= factor;
    }
    if !on_ground {
        speed /= 5.0;
    }
    speed
}

// --- Persistence -------------------------------------------------------------------------

use hybrid_nbt::{Compound, List, Tag};

/// Equipment keys of Vanilla's `equipment` compound with their inventory index.
const EQUIPMENT_KEYS: [(&str, usize); 7] = [
    ("feet", 36),
    ("legs", 37),
    ("chest", 38),
    ("head", 39),
    ("offhand", OFFHAND),
    ("body", BODY),
    ("saddle", SADDLE),
];

pub use hybrid_item::item_nbt::{stack_from_nbt, stack_to_nbt};

impl PlayerInventory {
    /// Writes Vanilla's `Inventory`, `SelectedItemSlot` and `equipment` into `out`.
    pub fn save(&self, out: &mut Compound) {
        let mut list = List::new();
        for (i, stack) in self.items.iter().enumerate() {
            if !stack.is_empty() {
                let mut c = stack_to_nbt(stack);
                c.insert("Slot", i8::try_from(i).unwrap_or(0));
                list.0.push(Tag::Compound(c));
            }
        }
        out.insert("Inventory", list);
        out.insert(
            "SelectedItemSlot",
            i32::try_from(self.selected).unwrap_or(0),
        );
        let mut equipment = Compound::new();
        for (key, index) in EQUIPMENT_KEYS {
            let stack = self.get(index);
            if !stack.is_empty() {
                equipment.insert(key, stack_to_nbt(stack));
            }
        }
        // `LivingEntity.addAdditionalSaveData`: only equipment that is there.
        if !equipment.is_empty() {
            out.insert("equipment", equipment);
        }
        let mut ender = Compound::new();
        save_items(&self.ender_chest, &mut ender);
        out.insert(
            "EnderItems",
            ender
                .get("Items")
                .cloned()
                .unwrap_or(Tag::List(List::new())),
        );
    }

    /// Reads the items of a player data file over this live inventory (`Entity.load` of an
    /// online player, Paper's `Player.loadData`): inventory, equipment, selected slot and
    /// ender chest as [`PlayerInventory::load`] reads them; the menus, the crafting grid and
    /// the carried stack stay.
    pub fn reload(&mut self, data: &Compound) {
        let l = PlayerInventory::load(data);
        self.items = l.items;
        self.armor = l.armor;
        self.offhand = l.offhand;
        self.body = l.body;
        self.saddle = l.saddle;
        self.selected = l.selected;
        self.ender_chest = l.ender_chest;
    }

    /// Reads what [`Self::save`] wrote (or Vanilla's data: stacks without their components).
    pub fn load(data: &Compound) -> PlayerInventory {
        let mut inv = PlayerInventory::default();
        if let Some(Tag::List(list)) = data.get("Inventory") {
            for tag in &list.0 {
                let Some(c) = tag.as_compound() else {
                    continue;
                };
                let slot = c.get("Slot").and_then(Tag::as_i64).unwrap_or(-1);
                if let Ok(slot) = usize::try_from(slot)
                    && slot < 36
                {
                    inv.set(slot, stack_from_nbt(c));
                }
            }
        }
        inv.selected = data
            .get("SelectedItemSlot")
            .and_then(Tag::as_i64)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v < HOTBAR)
            .unwrap_or(0);
        if let Some(equipment) = data.get("equipment").and_then(Tag::as_compound) {
            for (key, index) in EQUIPMENT_KEYS {
                if let Some(c) = equipment.get(key).and_then(Tag::as_compound) {
                    inv.set(index, stack_from_nbt(c));
                }
            }
        }
        if let Some(list @ Tag::List(_)) = data.get("EnderItems") {
            let mut ender = Compound::new();
            ender.insert("Items", list.clone());
            load_items(&ender, &mut inv.ender_chest);
        }
        inv
    }
}

/// `Player.getDestroySpeed`'s effect part: Haste / Conduit Power speed it up by 20 % per level,
/// Mining Fatigue slows it to `0.3^(level)`.
pub fn dig_effects(speed: f32, dig_speed: Option<i32>, fatigue: Option<i32>) -> f32 {
    let mut speed = speed;
    if let Some(amplification) = dig_speed {
        #[allow(
            clippy::cast_precision_loss,
            clippy::as_conversions,
            reason = "Java's primitive cast"
        )]
        let factor = 1.0 + (amplification as f32 + 1.0) * 0.2;
        speed *= factor;
    }
    if let Some(amplifier) = fatigue {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::as_conversions,
            reason = "Java's primitive cast"
        )]
        let scale = hybrid_base::jmath::pow(0.3, f64::from(amplifier.saturating_add(1))) as f32;
        speed *= scale;
    }
    speed
}

/// `ContainerHelper.saveAllItems`: the non-empty stacks with their slot.
pub fn save_items(items: &[ItemStack], out: &mut Compound) {
    let mut list = List::new();
    for (i, stack) in items.iter().enumerate() {
        if stack.is_empty() {
            continue;
        }
        let mut c = crate::inventory::stack_to_nbt(stack);
        c.insert("Slot", i8::try_from(i).unwrap_or(0));
        list.0.push(Tag::Compound(c));
    }
    if !list.0.is_empty() {
        out.insert("Items", list);
    }
}

/// `ContainerHelper.saveAllItems(output, items, true)`: `Items` even when empty.
pub fn save_items_always(items: &[ItemStack], out: &mut Compound) {
    save_items(items, out);
    if out.get("Items").is_none() {
        out.insert("Items", List::new());
    }
}

/// `ContainerHelper.loadAllItems`.
pub fn load_items(nbt: &Compound, items: &mut [ItemStack]) {
    let Some(Tag::List(list)) = nbt.get("Items") else {
        return;
    };
    for tag in &list.0 {
        let Some(c) = tag.as_compound() else {
            continue;
        };
        let slot = c.get("Slot").and_then(Tag::as_i64).unwrap_or(-1);
        // `Slot` is an unsigned byte.
        let slot = slot & 255;
        if let Some(target) = usize::try_from(slot).ok().and_then(|s| items.get_mut(s)) {
            *target = crate::inventory::stack_from_nbt(c);
        }
    }
}
