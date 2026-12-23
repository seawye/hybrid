//! The slot behaviour of container menus (`MenuSlots`): access, placement, pickup and quick moves.

use super::super::{ClickContext, MenuSlots, MenuState};
use super::{ContainerView, MenuKind, Source, Storage, data, is_shulker_box, slot_item};
use crate::advancements::award::Award;
use crate::block::container as blocks;
use crate::inventory::{Drop, PlayerInventory};
use crate::item::{self, ItemStack};
use crate::level::BlockEntity;
use crate::state::advancements::trigger::Event;
use hybrid_data::item::ids as items;

impl crate::hooks::LentMenu for ContainerView<'_> {
    fn inventory(&self) -> &crate::inventory::PlayerInventory {
        self.inv
    }

    fn inventory_mut(&mut self) -> &mut crate::inventory::PlayerInventory {
        self.inv
    }

    fn slots(&self) -> &dyn MenuSlots {
        self
    }

    fn slots_mut(&mut self) -> &mut dyn MenuSlots {
        self
    }

    fn own_offers(&self) -> Option<&hybrid_gamedata::trading::MerchantOffers> {
        self.menu.merchant.own.as_deref()
    }

    fn storage_owner(&self) -> Option<(u128, bool)> {
        let Storage::Player(id, ender) = self.menu.storage else {
            return None;
        };
        Some((self.level.entities.store.get(id)?.uuid(), ender))
    }

    fn level(&self) -> Option<&crate::state::Level> {
        Some(self.level)
    }

    fn level_mut(&mut self) -> Option<&mut crate::state::Level> {
        Some(self.level)
    }

    fn play(&self) -> Option<&dyn crate::hooks::LentPlay> {
        self.level.entities.acting.is_some().then_some(self)
    }

    fn play_mut(&mut self) -> Option<&mut dyn crate::hooks::LentPlay> {
        self.level.entities.acting.is_some().then_some(self)
    }
}

impl crate::hooks::acting::ActingMenu for ContainerView<'_> {
    const MENU_OUT: bool = true;

    fn world(&self) -> (&crate::state::Level, &PlayerInventory) {
        (self.level, self.inv)
    }

    fn world_mut(&mut self) -> (&mut crate::state::Level, &mut PlayerInventory) {
        (self.level, self.inv)
    }
}

impl MenuSlots for ContainerView<'_> {
    fn state(&mut self) -> &mut MenuState {
        &mut self.menu.state
    }

    fn state_ref(&self) -> &MenuState {
        &self.menu.state
    }

    fn slot_count(&self) -> usize {
        self.menu.slot_count()
    }

    fn trigger_slot_listeners(&mut self) {
        if self.menu.kind == MenuKind::Crafter {
            self.crafter_slots_changed();
        }
    }

    fn item(&self, slot: usize) -> &ItemStack {
        slot_item(self.menu, self.inv, self.level, slot)
    }

    fn item_mut(&mut self, slot: usize) -> Option<&mut ItemStack> {
        match self.menu.source(slot)? {
            Source::Container(i) => self.container_item_mut(i),
            Source::Inv(i) => self.inv.get_mut(i),
            Source::CrafterResult => None,
        }
    }

    fn set_item(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: ItemStack,
    ) {
        match self.menu.source(slot) {
            Some(Source::Container(i)) => {
                if !super::detached::independent(self.menu, i)
                    && !super::detached::original(self.menu, self.level, i)
                {
                    return;
                }
                if let (MenuKind::Furnace(_), Storage::Block(pos)) =
                    (self.menu.kind, self.menu.storage)
                {
                    if let Some(BlockEntity::Furnace(f)) = self.level.block_entity_mut(pos) {
                        f.set_item(game_data, i, stack);
                    }
                    return;
                }
                if let (MenuKind::Crafter, Storage::Block(pos)) =
                    (self.menu.kind, self.menu.storage)
                {
                    if let Some(BlockEntity::Crafter(c)) = self.level.block_entity_mut(pos) {
                        c.set_item(i, stack);
                    }
                    self.crafter_changed(game_data);
                    return;
                }
                if self.menu.kind == MenuKind::Lectern {
                    // The lectern's book access ignores `setItem`.
                    return;
                }
                if self.menu.kind == MenuKind::Merchant {
                    self.merchant_set_item(i, stack);
                    return;
                }
                if let Storage::Mount(id) = self.menu.storage {
                    self.mount_set_item(id, i, stack);
                    return;
                }
                if let Some(target) = self.container_item_mut(i) {
                    *target = stack;
                }
                if self.menu.kind == MenuKind::Crafting && i > 0 {
                    self.craft_changed(game_data);
                }
                if self.menu.kind.is_workstation()
                    && Some(i) != super::super::workstation::result_slot(self.menu.kind)
                {
                    self.workstation_changed(game_data);
                }
            }
            Some(Source::Inv(i)) => self.inv.set(i, stack),
            // `ResultContainer.setItem`: the next broadcast finds it changed and computes the
            // result again, which nobody hears of without listening plugins.
            Some(Source::CrafterResult) => {
                if !self.menu.crafter_seen.is_empty()
                    && let Some(result) = self.menu.local.first_mut()
                {
                    *result = stack;
                }
            }
            None => {}
        }
    }

    fn before_set_by_player(&mut self, slot: usize, stack: &ItemStack, previous: &ItemStack) {
        if let (Storage::Mount(id), Some(Source::Container(i))) =
            (self.menu.storage, self.menu.source(slot))
        {
            self.mount_before_set_by_player(id, i, stack, previous);
        }
    }

    fn container_set_item(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: ItemStack,
    ) {
        // A workstation's input container calls `slotsChanged` from its own `setItem`
        // (`set_item` runs `workstation_changed`), a merchant's `updateSellItem` for a payment
        // slot; `Slot.setChanged` would run them again (and a merchant's would compute the
        // result a plugin just wrote anew).
        let own_reaction = self.menu.kind.is_workstation() || self.menu.kind == MenuKind::Merchant;
        self.set_item(game_data, slot, stack);
        if !own_reaction {
            self.set_changed(game_data, slot);
        }
    }

    fn set_changed(&mut self, game_data: Option<&hybrid_gamedata::GameData>, slot: usize) {
        if let Some(Source::Container(i)) = self.menu.source(slot)
            && self.menu.kind.is_workstation()
            && Some(i) != super::super::workstation::result_slot(self.menu.kind)
        {
            self.workstation_changed(game_data);
        }
        if let Some(Source::Container(_)) = self.menu.source(slot) {
            match self.menu.storage {
                Storage::Block(pos) => blocks::set_changed(self.level, pos),
                Storage::Double(a, b) => {
                    if let Some(f) = &mut self.menu.fallback
                        && f.defer_signal
                    {
                        f.signal = true;
                        return;
                    }
                    for pos in [a, b] {
                        if super::detached::can_stop(self.menu, self.level, pos) {
                            blocks::set_changed(self.level, pos);
                        }
                    }
                }
                Storage::Player(..)
                | Storage::Ender(_)
                | Storage::Local
                | Storage::Entity(_)
                | Storage::Merchant(_)
                | Storage::Mount(_) => {}
            }
            if self.menu.kind == MenuKind::Crafter {
                self.crafter_changed(game_data);
            }
            // `MerchantContainer.setChanged`.
            if self.menu.kind == MenuKind::Merchant {
                self.merchant_update_sell();
            }
        }
    }

    fn inventory_slots_changed(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        match self.menu.kind {
            MenuKind::Crafting => self.craft_changed(game_data),
            MenuKind::Merchant => self.merchant_update_sell(),
            MenuKind::Stonecutter | MenuKind::Loom | MenuKind::CartographyTable => {
                self.workstation_changed(game_data);
            }
            _ => {}
        }
    }

    fn slot_contents_changed(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
    ) {
        if let Some(Source::Container(i)) = self.menu.source(slot)
            && self.menu.kind.is_workstation()
            && Some(i) != super::super::workstation::result_slot(self.menu.kind)
        {
            self.workstation_changed(game_data);
        }
        if self.menu.kind == MenuKind::Crafting
            && matches!(self.menu.source(slot), Some(Source::Container(i)) if i > 0)
        {
            self.craft_changed(game_data);
        }
    }

    fn remove(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        amount: i32,
    ) -> ItemStack {
        if self.menu.kind == MenuKind::Merchant
            && let Some(Source::Container(i)) = self.menu.source(slot)
        {
            return self.merchant_remove(i, amount);
        }
        // `ResultContainer.removeItem`: the whole stack, whatever the amount.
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
            self.slot_contents_changed(game_data, slot);
        }
        taken
    }

    fn may_place(
        &self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: &ItemStack,
    ) -> bool {
        let source = self.menu.source(slot);
        if source == Some(Source::CrafterResult) {
            return false;
        }
        let Some(Source::Container(i)) = source else {
            return true;
        };
        match self.menu.kind {
            // `ShulkerBoxSlot`: `canFitInsideContainerItems`.
            MenuKind::ShulkerBox => !is_shulker_box(stack),
            MenuKind::Crafting => i != 0,
            MenuKind::Furnace(_) => match i {
                0 => true,
                1 => self.is_fuel(game_data, stack) || item::item_id(stack) == items::BUCKET,
                _ => false,
            },
            kind if kind.is_workstation() => {
                super::super::workstation::may_place(game_data, kind, i, stack)
            }
            MenuKind::Crafter => !self.crafter_disabled(i),
            // The lectern's book access ignores `setItem`: Vanilla would void the stack.
            MenuKind::Lectern => false,
            // `MerchantResultSlot.mayPlace`.
            MenuKind::Merchant => i != 2,
            // `BeaconMenu.PaymentSlot`.
            MenuKind::Beacon => game_data.is_some_and(|d| {
                d.tags
                    .item(stack.item, hybrid_data::tags::item::BEACON_PAYMENT_ITEMS)
            }),
            MenuKind::Mount { .. } => match self.menu.storage {
                Storage::Mount(id) => self.mount_may_place(game_data, id, i, stack),
                _ => false,
            },
            MenuKind::BrewingStand => match i {
                0..=2 => crate::block::brewing::is_potion_input(game_data, stack),
                3 => crate::block::brewing::is_reagent(game_data, stack),
                _ => crate::block::brewing::is_fuel(stack),
            },
            _ => true,
        }
    }

    fn slot_max(&self, slot: usize) -> i32 {
        match (self.menu.kind, self.menu.source(slot)) {
            (MenuKind::BrewingStand, Some(Source::Container(0..=2)))
            | (
                MenuKind::Enchantment | MenuKind::Lectern | MenuKind::Beacon,
                Some(Source::Container(0)),
            )
            | (MenuKind::Mount { .. }, Some(Source::Container(0..=1))) => 1,
            // `Slot.getMaxStackSize`: the container's, which a plugin may have set.
            (_, Some(Source::Container(_))) => {
                let block = match self.menu.storage {
                    Storage::Block(p) => Some(crate::block::ContainerRef::Block(p)),
                    Storage::Double(a, b) => Some(crate::block::ContainerRef::Double(a, b)),
                    _ => None,
                };
                block
                    .and_then(|c| c.max_stack_override(self.level))
                    .unwrap_or(super::super::CONTAINER_MAX)
            }
            _ => super::super::CONTAINER_MAX,
        }
    }

    fn may_pickup(&self, game_data: Option<&hybrid_gamedata::GameData>, slot: usize) -> bool {
        match self.menu.source(slot) {
            // Only the take button (with `mayBuild`) takes the book: Vanilla's slot would hand
            // a modified client the book (in adventure mode too) and its swap shares the
            // instance with the lectern.
            Some(Source::CrafterResult) => false,
            Some(Source::Container(_)) if self.menu.kind == MenuKind::Lectern => false,
            Some(Source::Container(i)) if matches!(self.menu.kind, MenuKind::Mount { .. }) => {
                self.mount_may_pickup(game_data, i)
            }
            Some(Source::Container(2)) if self.menu.kind == MenuKind::Merchant => {
                self.merchant_may_pickup_result()
            }
            Some(Source::Container(i))
                if self.menu.kind.is_workstation()
                    && Some(i) == super::super::workstation::result_slot(self.menu.kind) =>
            {
                super::super::workstation::may_pickup_result(self)
            }
            _ => true,
        }
    }

    fn max_stack(&self, slot: usize, stack: &ItemStack) -> i32 {
        if let (MenuKind::Furnace(_), Some(Source::Container(1))) =
            (self.menu.kind, self.menu.source(slot))
            && item::item_id(stack) == items::BUCKET
        {
            return 1;
        }
        if let (MenuKind::BrewingStand, Some(Source::Container(0..=2)))
        | (MenuKind::Enchantment | MenuKind::Beacon, Some(Source::Container(0))) =
            (self.menu.kind, self.menu.source(slot))
        {
            return 1;
        }
        self.slot_max(slot).min(item::max_stack_size(stack))
    }

    fn on_take(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        taken: &mut ItemStack,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) {
        let Some(Source::Container(i)) = self.menu.source(slot) else {
            return;
        };
        match (self.menu.kind, i) {
            (MenuKind::Merchant, 2) => self.merchant_take_result(game_data, taken),
            (MenuKind::BrewingStand, 0..=2) => {
                // `PotionSlot.onTake`: `BREWED_POTION` with the potion contents (also the
                // item's default ones).
                let contents = hybrid_protocol::components::ids::POTION_CONTENTS;
                if hybrid_item::item_nbt::effective_component(taken, contents).is_some() {
                    let potion = crate::recipe::potion_of(taken)
                        .and_then(|p| hybrid_data::registry::POTION.name(p))
                        .map(str::to_owned);
                    self.inv
                        .awards
                        .push(Award::Trigger(Event::BrewedPotion(potion)));
                }
            }
            (MenuKind::Loom, 3) => self.loom_take(game_data),
            (MenuKind::CartographyTable, 2) => self.cartography_take(game_data, taken),
            (kind, i)
                if kind.is_workstation()
                    && Some(i) == super::super::workstation::result_slot(kind) =>
            {
                self.workstation_crafted(game_data, taken);
                self.workstation_take(game_data, ctx, drops);
            }
            (MenuKind::Crafting, 0) => {
                // `ResultSlot.checkTakeAchievements` → `onCraftedBy` → `onCraftedPostProcess`.
                crate::map::on_crafted(self.level, taken);
                self.take_crafted(game_data, taken, ctx, drops);
            }
            (MenuKind::Furnace(_), 2) => {
                let count = if std::mem::take(&mut self.menu.quick_crafted) {
                    0
                } else {
                    taken.count
                };
                self.furnace_take(game_data, taken.item, count);
            }
            _ => {}
        }
        self.set_changed(game_data, slot);
    }

    fn on_quick_craft(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        count: i32,
    ) {
        if self.menu.kind == MenuKind::Merchant
            && self.menu.source(slot) == Some(Source::Container(2))
        {
            self.menu.merchant.remove_count += count;
        }
        if let (MenuKind::Crafting, Some(Source::Container(0))) =
            (self.menu.kind, self.menu.source(slot))
        {
            let item = self.item(slot).item;
            crate::inventory::quick_crafted(&mut self.inv.awards, item, count);
            self.menu.quick_crafted = true;
        }
        if let (MenuKind::Furnace(_), Some(Source::Container(2))) =
            (self.menu.kind, self.menu.source(slot))
        {
            let item = self.item(slot).item;
            self.furnace_take(game_data, item, count);
            self.menu.quick_crafted = true;
        }
    }

    fn quick_move(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        index: usize,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) -> ItemStack {
        let original = self.item(index).clone();
        if original.is_empty() {
            return ItemStack::EMPTY;
        }
        let mut stack = original.clone();
        let n = self.menu.kind.container_slots();
        let total = self.slot_count();
        if self.menu.kind.is_workstation() {
            return self.workstation_quick_move(game_data, index, ctx, drops);
        }
        match self.menu.kind {
            MenuKind::Lectern => ItemStack::EMPTY,
            MenuKind::Merchant => self.merchant_quick_move(game_data, index, ctx, drops),
            MenuKind::Mount { .. } => self.mount_quick_move(game_data, index, ctx, drops),
            MenuKind::Beacon => {
                let payment_free = self.item(0).is_empty();
                let moved = if index == 0 {
                    super::super::move_to(game_data, self, &mut stack, 1, 37, true)
                } else if payment_free && self.may_place(game_data, 0, &stack) && stack.count == 1 {
                    super::super::move_to(game_data, self, &mut stack, 0, 1, false)
                } else if (1..28).contains(&index) {
                    super::super::move_to(game_data, self, &mut stack, 28, 37, false)
                } else if (28..37).contains(&index) {
                    super::super::move_to(game_data, self, &mut stack, 1, 28, false)
                } else {
                    super::super::move_to(game_data, self, &mut stack, 1, 37, false)
                };
                if !moved {
                    return ItemStack::EMPTY;
                }
                super::super::finish_quick_move(
                    game_data, self, index, stack, &original, ctx, drops,
                )
            }
            MenuKind::Crafter => {
                if index >= 45 {
                    return ItemStack::EMPTY;
                }
                let moved = if index < 9 {
                    super::super::move_to(game_data, self, &mut stack, 9, 45, true)
                } else {
                    super::super::move_to(game_data, self, &mut stack, 0, 9, false)
                };
                if !moved {
                    return ItemStack::EMPTY;
                }
                super::super::finish_quick_move(
                    game_data, self, index, stack, &original, ctx, drops,
                )
            }
            MenuKind::Generic { .. }
            | MenuKind::Jukebox
            | MenuKind::Hopper
            | MenuKind::ShulkerBox => {
                // Both panes can name the very same player slots. Move around the source.
                let moved = if matches!(self.menu.storage, Storage::Player(id, false) if Some(id) == self.menu.opener)
                {
                    self.move_around_alias(game_data, &mut stack, index, n, total)
                } else if index < n {
                    super::super::move_to(game_data, self, &mut stack, n, total, true)
                } else {
                    super::super::move_to(game_data, self, &mut stack, 0, n, false)
                };
                if !moved {
                    return ItemStack::EMPTY;
                }
                // These menus return the original stack even if only part moved.
                if stack.is_empty() {
                    super::super::set_by_player(game_data, self, index, ItemStack::EMPTY);
                } else {
                    if let Some(target) = self.item_mut(index) {
                        *target = stack;
                    }
                    self.set_changed(game_data, index);
                }
                original
            }
            MenuKind::Dispenser => {
                let moved = if index < 9 {
                    super::super::move_to(game_data, self, &mut stack, 9, 45, true)
                } else {
                    super::super::move_to(game_data, self, &mut stack, 0, 9, false)
                };
                if !moved {
                    return ItemStack::EMPTY;
                }
                super::super::finish_quick_move(
                    game_data, self, index, stack, &original, ctx, drops,
                )
            }
            MenuKind::Crafting => {
                self.crafting_quick_move(game_data, index, ctx, drops, &original, stack)
            }
            MenuKind::Stonecutter
            | MenuKind::Anvil
            | MenuKind::Grindstone
            | MenuKind::Smithing
            | MenuKind::Enchantment
            | MenuKind::Loom
            | MenuKind::CartographyTable => ItemStack::EMPTY,
            MenuKind::BrewingStand => {
                self.brewing_quick_move(game_data, index, ctx, drops, &original, stack)
            }
            MenuKind::Furnace(_) => {
                let moved = if index == 2 {
                    let moved = super::super::move_to(game_data, self, &mut stack, 3, 39, true);
                    if moved {
                        self.on_quick_craft(game_data, index, original.count - stack.count);
                    }
                    moved
                } else if index != 1 && index != 0 {
                    if self.can_smelt(game_data, &stack) {
                        super::super::move_to(game_data, self, &mut stack, 0, 1, false)
                    } else if self.is_fuel(game_data, &stack) {
                        super::super::move_to(game_data, self, &mut stack, 1, 2, false)
                    } else if (3..30).contains(&index) {
                        super::super::move_to(game_data, self, &mut stack, 30, 39, false)
                    } else if (30..39).contains(&index) {
                        super::super::move_to(game_data, self, &mut stack, 3, 30, false)
                    } else {
                        true
                    }
                } else {
                    super::super::move_to(game_data, self, &mut stack, 3, 39, false)
                };
                if !moved {
                    return ItemStack::EMPTY;
                }
                super::super::finish_quick_move(
                    game_data, self, index, stack, &original, ctx, drops,
                )
            }
        }
    }

    fn can_take_for_pick_all(&self, slot: usize) -> bool {
        // `CraftingMenu` and `StonecutterMenu.canTakeItemForPickAll`: not the result;
        // `MerchantMenu`: no slot.
        !((self.menu.kind == MenuKind::Crafting && slot == 0)
            || self.menu.kind == MenuKind::Merchant
            || (self.menu.kind == MenuKind::Stonecutter && slot == 1)
            || (self.menu.kind == MenuKind::CartographyTable && slot == 2)
            || (self.menu.kind == MenuKind::Smithing && slot == 3))
    }

    fn result_container(&self, slot: usize) -> bool {
        // `ResultContainer`: the crafting table, the stonecutter, the grindstone, the
        // cartography table, the anvil and the smithing table (the loom's output is a
        // `SimpleContainer`).
        let Some(Source::Container(i)) = self.menu.source(slot) else {
            return false;
        };
        match self.menu.kind {
            MenuKind::Crafting => i == 0,
            MenuKind::Loom => false,
            kind => super::super::workstation::result_slot(kind) == Some(i),
        }
    }

    fn inventory(&mut self) -> &mut PlayerInventory {
        self.inv
    }

    fn data_count(&self) -> usize {
        self.menu.kind.data_count()
    }

    fn data(&self, index: usize) -> i32 {
        data::data(self.menu, self.level, index)
    }
}

impl ContainerView<'_> {
    fn move_around_alias(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        stack: &mut ItemStack,
        index: usize,
        n: usize,
        total: usize,
    ) -> bool {
        let Some(Source::Inv(i)) = self.menu.source(index) else {
            return false;
        };
        let Some(alias) = self.menu.slot_of_inventory(i) else {
            return false;
        };
        let (lo, mid, hi, reverse) = if index < n {
            (n, alias, total, true)
        } else {
            (0, i, n, false)
        };
        let mut moved = super::super::move_to(game_data, self, stack, lo, mid, reverse);
        if !stack.is_empty() {
            moved |= super::super::move_to(game_data, self, stack, mid + 1, hi, reverse);
        }
        moved
    }

    /// `CraftingMenu.quickMoveStack`.
    fn crafting_quick_move(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        index: usize,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
        original: &ItemStack,
        mut stack: ItemStack,
    ) -> ItemStack {
        let moved = if index == 0 {
            // `item.onCraftedBy(stack, player)` before moving.
            crate::map::on_crafted(self.level, &mut stack);
            let moved = super::super::move_to(game_data, self, &mut stack, 10, 46, true);
            if moved {
                self.on_quick_craft(game_data, index, original.count - stack.count);
            }
            moved
        } else if (10..46).contains(&index) {
            super::super::move_to(game_data, self, &mut stack, 1, 10, false)
                || if index < 37 {
                    super::super::move_to(game_data, self, &mut stack, 37, 46, false)
                } else {
                    super::super::move_to(game_data, self, &mut stack, 10, 37, false)
                }
        } else {
            super::super::move_to(game_data, self, &mut stack, 10, 46, false)
        };
        if !moved {
            return ItemStack::EMPTY;
        }
        let result = super::super::finish_quick_move(
            game_data,
            self,
            index,
            stack.clone(),
            original,
            ctx,
            drops,
        );
        if index == 0 && !result.is_empty() && !stack.is_empty() {
            drops.push(Drop {
                stack,
                thrown: false,
            });
        }
        result
    }

    /// `BrewingStandMenu.quickMoveStack`.
    fn brewing_quick_move(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        index: usize,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
        original: &ItemStack,
        mut stack: ItemStack,
    ) -> ItemStack {
        use crate::block::brewing;
        let moved = if index > 4 {
            if brewing::is_fuel(original) {
                if super::super::move_to(data, self, &mut stack, 4, 5, false) {
                    // Vanilla moved part of the slot's own stack and stops the shift
                    // click here: the slot keeps the rest.
                    if let Some(target) = self.item_mut(index) {
                        *target = stack;
                    }
                    self.set_changed(data, index);
                    return ItemStack::EMPTY;
                }
                if brewing::is_reagent(data, &stack)
                    && !super::super::move_to(data, self, &mut stack, 3, 4, false)
                {
                    return ItemStack::EMPTY;
                }
                true
            } else if brewing::is_reagent(data, &stack) {
                super::super::move_to(data, self, &mut stack, 3, 4, false)
            } else if brewing::is_potion_input(data, original) {
                super::super::move_to(data, self, &mut stack, 0, 3, false)
            } else if (5..32).contains(&index) {
                super::super::move_to(data, self, &mut stack, 32, 41, false)
            } else if (32..41).contains(&index) {
                super::super::move_to(data, self, &mut stack, 5, 32, false)
            } else {
                super::super::move_to(data, self, &mut stack, 5, 41, false)
            }
        } else {
            super::super::move_to(data, self, &mut stack, 5, 41, true)
        };
        if !moved {
            return ItemStack::EMPTY;
        }
        // `slot.onTake(player, clicked)`: the potion slots see the whole stack taken.
        let taken = super::super::Taken::Original;
        super::super::finish_quick_move_taking(
            data, self, index, stack, original, taken, ctx, drops,
        )
    }
}
