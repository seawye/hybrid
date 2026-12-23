//! The workstation menus without block entity: stonecutter (`StonecutterMenu`), anvil
//! (`AnvilMenu`), grindstone (`GrindstoneMenu`) and smithing table (`SmithingMenu`). Their
//! input and result slots belong to the menu ([`ContainerMenu::local`]); every change of an
//! input slot computes the result again, like their `SimpleContainer.setChanged`.

use crate::actions::{Game, PlayerActions};

use crate::hooks::EventKind;
use hybrid_base::random::RandomSource;
use hybrid_data::item::ids as items;
use hybrid_data::registry::is_identifier;
use hybrid_protocol::components::ids as components;
use hybrid_protocol::text::Component;

use super::container::{ContainerView, MenuKind};
use super::{ClickContext, MenuSlots};
use crate::inventory::Drop;
use crate::inventory_events;
use crate::item::{self, ItemStack};
use crate::recipe::{Recipes, Smithing};
use hybrid_gamedata::enchant::Enchanting;
pub use hybrid_gamedata::enchant::crafting_enchantments;
use hybrid_gamedata::enchant::enchantment_component;
pub use hybrid_gamedata::enchant::set_crafting_enchantments;

/// `Mth.clamp`-free saturating `(int)Math.min(baseCost * 2L + 1L, MAX)`.
fn increased_repair_cost(base: i32) -> i32 {
    base.saturating_mul(2).saturating_add(1)
}

/// The result slot index of a workstation.
pub(super) fn result_slot(kind: MenuKind) -> Option<usize> {
    match kind {
        MenuKind::Stonecutter => Some(1),
        MenuKind::Anvil | MenuKind::Grindstone => Some(2),
        MenuKind::Smithing | MenuKind::Loom => Some(3),
        MenuKind::CartographyTable => Some(2),
        _ => None,
    }
}

/// `Slot.mayPlace` of a workstation's own slot `i`.
pub(super) fn may_place(
    data: Option<&hybrid_gamedata::GameData>,
    kind: MenuKind,
    i: usize,
    stack: &ItemStack,
) -> bool {
    if kind == MenuKind::Enchantment {
        return i == 0 || item::item_id(stack) == items::LAPIS_LAZULI;
    }
    if result_slot(kind) == Some(i) {
        return false;
    }
    if matches!(kind, MenuKind::Loom | MenuKind::CartographyTable) {
        return ContainerView::station_may_place(data, kind, i, stack);
    }
    let Some(d) = data else {
        return matches!(kind, MenuKind::Stonecutter | MenuKind::Anvil);
    };
    match kind {
        MenuKind::Grindstone => item::is_damageable(stack) || has_any_enchantments(stack),
        MenuKind::Smithing => {
            let sets = d.recipes.smithing_sets();
            match i {
                0 => sets.0.binary_search(&stack.item).is_ok(),
                1 => sets.1.binary_search(&stack.item).is_ok(),
                _ => sets.2.binary_search(&stack.item).is_ok(),
            }
        }
        _ => true,
    }
}

/// `ItemCombinerMenu.mayPickup` of the result slot.
pub(super) fn may_pickup_result(view: &ContainerView<'_>) -> bool {
    match view.menu.kind {
        MenuKind::Anvil => {
            let cost = view.menu.data.first().copied().unwrap_or(0);
            let level = view.experience().map_or(0, |x| x.level);
            (view.menu.state.creative || level >= cost) && cost > 0
        }
        _ => true,
    }
}

/// `state.is(BlockTags.ANVIL)` (the anvil class without data packs).
pub(crate) fn is_anvil_block(
    data: Option<&hybrid_gamedata::GameData>,
    state: hybrid_data::block::BlockState,
) -> bool {
    crate::tags::block_known(data, state.block().0, hybrid_data::tags::block::ANVIL)
        .unwrap_or_else(|| state.block().info().kind == hybrid_data::block::BlockKind::AnvilBlock)
}

/// `EnchantmentHelper.canStoreEnchantments`: the stack has its enchantment component (every
/// item has `enchantments` by default, the enchanted book `stored_enchantments`), so only a
/// patch removing it takes it away.
fn can_store_enchantments(stack: &ItemStack) -> bool {
    !stack
        .patch()
        .is_some_and(|p| p.is_removed(enchantment_component(stack)))
}

/// `EnchantmentHelper.hasAnyEnchantments`.
pub fn has_any_enchantments(stack: &ItemStack) -> bool {
    !hybrid_gamedata::enchant::read(stack.component(components::ENCHANTMENTS)).is_empty()
        || !hybrid_gamedata::enchant::read(stack.component(components::STORED_ENCHANTMENTS))
            .is_empty()
}

fn repair_cost(stack: &ItemStack) -> i32 {
    hybrid_gamedata::enchant::read_int(stack.component(components::REPAIR_COST))
}

fn set_repair_cost(stack: &mut ItemStack, cost: i32) {
    if cost == 0 {
        stack.patch_mut().unset(components::REPAIR_COST);
    } else {
        stack.set_component(
            components::REPAIR_COST,
            hybrid_gamedata::enchant::write_int(cost),
        );
    }
}

/// `getHoverName().getString()` with the server's language.
fn hover_name(stack: &ItemStack) -> String {
    hybrid_item::item_name::hover_name(stack).to_string_in(&Game::translate)
}

fn set_custom_name(stack: &mut ItemStack, name: Option<&str>) {
    use hybrid_protocol::codec::Encode;
    match name {
        Some(name) => {
            let mut out = Vec::new();
            Component::text(name).encode(&mut out);
            stack.set_component(components::CUSTOM_NAME, out.into_boxed_slice());
        }
        None => stack.patch_mut().unset(components::CUSTOM_NAME),
    }
}

impl ContainerView<'_> {
    fn local(&self, i: usize) -> ItemStack {
        self.menu.local.get(i).cloned().unwrap_or_default()
    }

    fn set_local(&mut self, i: usize, stack: ItemStack) {
        if let Some(s) = self.menu.local.get_mut(i) {
            *s = stack;
        }
    }

    fn set_data(&mut self, i: usize, value: i32) {
        if let Some(d) = self.menu.data.get_mut(i) {
            *d = value;
        }
    }

    /// `slotsChanged` of the workstation's input container.
    pub(super) fn workstation_changed(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        match self.menu.kind {
            MenuKind::Stonecutter => self.stonecutter_changed(game_data),
            MenuKind::Anvil => self.anvil_result(game_data),
            MenuKind::Grindstone => {
                let result = grindstone_result(game_data, &self.local(0), &self.local(1));
                self.set_local(2, result);
                self.prepare_result();
            }
            MenuKind::Enchantment => self.enchantment_changed(game_data),
            MenuKind::Loom => self.loom_changed(game_data),
            MenuKind::CartographyTable => self.cartography_changed(game_data),
            MenuKind::Smithing => {
                // `ItemCombinerMenu.slotsChanged` prepares the result, then Paper's
                // `SmithingMenu.slotsChanged` once more.
                self.smithing_result(game_data);
                self.prepare_result();
                let has_error = !self.local(0).is_empty()
                    && !self.local(1).is_empty()
                    && !self.local(2).is_empty()
                    && self.local(3).is_empty();
                self.set_data(0, i32::from(has_error));
                self.prepare_result();
            }
            _ => {}
        }
    }

    // --- Stonecutter -----------------------------------------------------------------------

    fn stonecutter_changed(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        let input = self.local(0);
        let same = if input.is_empty() {
            self.menu.last_input.is_empty()
        } else {
            !self.menu.last_input.is_empty() && self.menu.last_input.item == input.item
        };
        if same {
            // Paper's `slotsChanged` prepares the result also when the input stays.
            self.prepare_result();
            return;
        }
        self.menu.last_input = input.clone();
        // `setupRecipeList`.
        self.set_data(0, -1);
        self.set_local(1, ItemStack::EMPTY);
        self.prepare_result();
        self.menu.recipes = match game_data {
            Some(d) if !input.is_empty() => d
                .recipes
                .stonecutting
                .iter()
                .enumerate()
                .filter(|(_, r)| r.ingredient.test(&input))
                .map(|(i, _)| i)
                .collect(),
            _ => Vec::new(),
        };
    }

    fn stonecutter_setup_result(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        index: i32,
    ) {
        let recipe = usize::try_from(index)
            .ok()
            .and_then(|i| self.menu.recipes.get(i))
            .copied();
        let result = match (recipe, game_data) {
            (Some(r), Some(d)) => d
                .recipes
                .stonecutting
                .get(r)
                .map(|r| r.result.clone())
                .unwrap_or_default(),
            _ => ItemStack::EMPTY,
        };
        self.set_local(1, result);
        self.prepare_result();
    }

    /// Whether the menu's result changes fire the prepare events: the server's own menus, also
    /// those plugins open (Paper's `MenuType` views and `openAnvil`, `openMerchant`, ...), but
    /// not a menu showing a plugin's container (a custom inventory has no workstation logic).
    pub(super) fn fires_result_events(&self) -> bool {
        !self.menu.plugin || self.menu.shared.is_none()
    }

    /// `PREPARE_RESULT` (Bukkit's `PrepareSmithingEvent`, `PrepareGrindstoneEvent`, Paper's
    /// `PrepareResultEvent`) after the menu computed its result: plugins may replace it.
    pub(super) fn prepare_result(&mut self) {
        if !self.fires_result_events() {
            return;
        }
        let Some(slot) = result_slot(self.menu.kind) else {
            return;
        };
        let Some(hooks) = self.level.hooks_for(EventKind::PrepareResult) else {
            return;
        };
        let result = self.local(slot);
        let kind = self.menu.kind.name();
        if let Some(changed) =
            inventory_events::prepare_result(&*hooks, (self.menu.player, self), kind, &result)
        {
            self.set_local(slot, changed);
        }
    }

    /// Paper's `PlayerStonecutterRecipeSelectEvent` or `PlayerLoomPatternSelectEvent`
    /// (`MENU_SELECT`): the player picks `index` of the menu's list. The index to select (a
    /// plugin may pick another entry of the list), `None` when cancelled: the client, which
    /// already showed its pick, gets the whole menu again.
    pub(super) fn menu_select(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        index: i32,
    ) -> Option<i32> {
        if self.menu.plugin {
            return Some(index);
        }
        let Some(hooks) = self.level.hooks_for(EventKind::MenuSelect) else {
            return Some(index);
        };
        let names = self.selectable_names(game_data);
        let key = usize::try_from(index)
            .ok()
            .and_then(|i| names.get(i))
            .map_or("", String::as_str);
        let kind = self.menu.kind.name();
        match inventory_events::menu_select(&*hooks, self.menu.player, kind, index, key) {
            None => {
                self.menu.state.forget_remote();
                None
            }
            Some(Some(other)) => {
                let picked = names.iter().position(|n| is_identifier(n, &other));
                Some(picked.and_then(|i| i32::try_from(i).ok()).unwrap_or(index))
            }
            Some(None) => Some(index),
        }
    }

    /// The ids of the stonecutter's recipes or the loom's patterns the menu lists.
    fn selectable_names(&self, game_data: Option<&hybrid_gamedata::GameData>) -> Vec<String> {
        let Some(d) = game_data else {
            return Vec::new();
        };
        self.menu
            .recipes
            .iter()
            .map(|&r| {
                match self.menu.kind {
                    MenuKind::Loom => d.banner_patterns.names.get(r).cloned(),
                    _ => d.recipes.stonecutting.get(r).map(|x| x.id.clone()),
                }
                .unwrap_or_default()
            })
            .collect()
    }

    /// `clickMenuButton`: whether the button did something.
    pub(super) fn workstation_button(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        id: i32,
    ) -> bool {
        match self.menu.kind {
            MenuKind::Enchantment => self.enchant_button(game_data, id),
            MenuKind::Loom => self.loom_button(game_data, id),
            MenuKind::Stonecutter => {
                if self.menu.data.first() == Some(&id) {
                    return false;
                }
                let valid = usize::try_from(id).is_ok_and(|i| i < self.menu.recipes.len());
                if valid {
                    let Some(id) = self.menu_select(game_data, id) else {
                        return true;
                    };
                    self.set_data(0, id);
                    self.stonecutter_setup_result(game_data, id);
                }
                true
            }
            _ => false,
        }
    }

    // --- Anvil -----------------------------------------------------------------------------

    /// `AnvilMenu.setItemName`.
    pub fn rename(&mut self, game_data: Option<&hybrid_gamedata::GameData>, name: &str) -> bool {
        if self.menu.kind != MenuKind::Anvil {
            return false;
        }
        // `StringUtil.filterText`: no section signs or control characters; at most 50.
        let filtered: String = name
            .chars()
            .filter(|&c| c != '\u{a7}' && c >= ' ' && c != '\u{7f}')
            .collect();
        // `String.length`: UTF-16 code units.
        if filtered.encode_utf16().count() > 50 || self.menu.item_name.as_deref() == Some(&filtered)
        {
            return false;
        }
        let blank = filtered.trim().is_empty();
        let mut result = self.local(2);
        if !result.is_empty() {
            set_custom_name(&mut result, (!blank).then_some(filtered.as_str()));
            self.set_local(2, result);
        }
        self.menu.item_name = Some(filtered);
        self.anvil_result(game_data);
        true
    }

    /// `AnvilMenu.createResult` with `ANVIL_PREPARE` (Bukkit's `PrepareAnvilEvent`): plugins
    /// may replace the result and change the level cost.
    fn anvil_result(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        /// The highest level cost a plugin may set.
        const MAX_COST: i64 = 32767;
        self.anvil_create_result(game_data);
        if !self.fires_result_events() {
            return;
        }
        let Some(hooks) = self.level.hooks_for(EventKind::AnvilPrepare) else {
            return;
        };
        let mut ev = crate::hooks::Event {
            entity: self.menu.player,
            item: crate::hooks::item_snbt(&self.local(2)),
            value: i64::from(self.menu.data.first().copied().unwrap_or(0)),
            text: self.menu.item_name.clone().unwrap_or_default(),
            ..crate::hooks::Event::new(EventKind::AnvilPrepare)
        };
        // As the other prepare events: the handlers read the anvil's view (its inputs).
        let player = self.menu.player;
        hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, player, self);
        if let Some(result) = ev.item_out.as_deref().and_then(crate::hooks::parse_item) {
            self.set_local(2, result);
        }
        self.set_data(0, i32::try_from(ev.value.clamp(0, MAX_COST)).unwrap_or(0));
    }

    /// `AnvilMenu.createResult`.
    fn anvil_create_result(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        let Some(d) = game_data else {
            return;
        };
        let e = &d.enchanting;
        let input = self.local(0);
        self.menu.only_renaming = false;
        self.set_data(0, 1);
        if input.is_empty() || !can_store_enchantments(&input) {
            self.set_local(2, ItemStack::EMPTY);
            self.set_data(0, 0);
            return;
        }
        let infinite = self.menu.state.creative;
        let mut result = input.clone();
        let addition = self.local(1);
        let mut enchantments = crafting_enchantments(&result);
        let tax = i64::from(repair_cost(&input)) + i64::from(repair_cost(&addition));
        let mut price: i32 = 0;
        let mut naming_cost = 0;
        self.menu.repair_item_count_cost = 0;
        let fail = |view: &mut ContainerView<'_>| {
            view.set_local(2, ItemStack::EMPTY);
            view.set_data(0, 0);
        };
        if !addition.is_empty() {
            // `addition.has(STORED_ENCHANTMENTS)`: patched, or the enchanted book's default.
            let using_book = match addition.patch() {
                Some(p) if p.get(components::STORED_ENCHANTMENTS).is_some() => true,
                Some(p) if p.is_removed(components::STORED_ENCHANTMENTS) => false,
                _ => item::item_id(&addition) == items::ENCHANTED_BOOK,
            };
            if item::is_damageable(&result) && e.is_valid_repair_item(game_data, &input, &addition)
            {
                let mut repair = item::damage(&result).min(item::max_damage(&result) / 4);
                if repair <= 0 {
                    fail(self);
                    return;
                }
                let mut count = 0;
                while repair > 0 && count < addition.count {
                    let new_damage = item::damage(&result) - repair;
                    item::set_damage(&mut result, new_damage);
                    price += 1;
                    repair = item::damage(&result).min(item::max_damage(&result) / 4);
                    count += 1;
                }
                self.menu.repair_item_count_cost = count;
            } else {
                if !using_book && (result.item != addition.item || !item::is_damageable(&result)) {
                    fail(self);
                    return;
                }
                if item::is_damageable(&result) && !using_book {
                    let remaining1 = item::max_damage(&input) - item::damage(&input);
                    let remaining2 = item::max_damage(&addition) - item::damage(&addition);
                    let additional = remaining2 + item::max_damage(&result) * 12 / 100;
                    let remaining = remaining1 + additional;
                    let new_damage = (item::max_damage(&result) - remaining).max(0);
                    if new_damage < item::damage(&result) {
                        item::set_damage(&mut result, new_damage);
                        price += 2;
                    }
                }
                let (any_compatible, any_incompatible) = self.anvil_merge_enchantments(
                    e,
                    &input,
                    &addition,
                    using_book,
                    &mut enchantments,
                    &mut price,
                );
                if any_incompatible && !any_compatible {
                    fail(self);
                    return;
                }
            }
        }
        let name = self.menu.item_name.clone().filter(|n| !n.trim().is_empty());
        match name {
            Some(name) => {
                if name != hover_name(&input) {
                    naming_cost = 1;
                    price += naming_cost;
                    set_custom_name(&mut result, Some(&name));
                }
            }
            None => {
                if input.component(components::CUSTOM_NAME).is_some() {
                    naming_cost = 1;
                    price += naming_cost;
                    set_custom_name(&mut result, None);
                }
            }
        }
        let final_price = if price <= 0 {
            0
        } else {
            i32::try_from((tax + i64::from(price)).clamp(0, i64::from(i32::MAX))).unwrap_or(0)
        };
        self.set_data(0, final_price);
        if price <= 0 {
            result = ItemStack::EMPTY;
        }
        if naming_cost == price && naming_cost > 0 {
            let max = self.menu.anvil.maximum_repair_cost;
            if self.menu.data.first().is_some_and(|&c| c >= max) {
                self.set_data(0, max.saturating_sub(1));
            }
            self.menu.only_renaming = true;
        }
        let max = self.menu.anvil.maximum_repair_cost;
        if self.menu.data.first().is_some_and(|&c| c >= max) && !infinite {
            result = ItemStack::EMPTY;
        }
        if !result.is_empty() {
            let mut base = repair_cost(&result).max(repair_cost(&addition));
            if naming_cost != price || naming_cost == 0 {
                base = increased_repair_cost(base);
            }
            set_repair_cost(&mut result, base);
            set_crafting_enchantments(&mut result, &enchantments);
        }
        self.set_local(2, result);
    }

    /// The enchantment-merging loop of `AnvilMenu.createResult`; returns
    /// `(any_compatible, any_incompatible)`.
    fn anvil_merge_enchantments(
        &self,
        e: &Enchanting,
        input: &ItemStack,
        addition: &ItemStack,
        using_book: bool,
        enchantments: &mut Vec<(u32, i32)>,
        price: &mut i32,
    ) -> (bool, bool) {
        let mut any_compatible = false;
        let mut any_incompatible = false;
        for (id, level) in crafting_enchantments(addition) {
            let current = enchantments
                .iter()
                .find(|(e, _)| *e == id)
                .map_or(0, |(_, l)| *l);
            let mut level = if current == level {
                level + 1
            } else {
                level.max(current)
            };
            let mut compatible = e.can_enchant(id, input);
            if self.menu.state.creative || item::item_id(input) == items::ENCHANTED_BOOK {
                compatible = true;
            }
            for &(other, _) in &*enchantments {
                if other != id && !e.compatible(id, other) {
                    compatible = false;
                    *price += 1;
                }
            }
            if !compatible {
                any_incompatible = true;
                continue;
            }
            any_compatible = true;
            let info = e.get(id);
            let max = info.map_or(1, |i| i.max_level);
            if level > max && !self.menu.anvil.bypass_enchantment_level_restriction {
                level = max;
            }
            match enchantments.iter_mut().find(|(e, _)| *e == id) {
                Some(entry) => entry.1 = level,
                None => enchantments.push((id, level)),
            }
            let mut fee = info.map_or(1, |i| i.anvil_cost);
            if using_book {
                fee = (fee / 2).max(1);
            }
            *price += fee * level;
            if input.count > 1 {
                *price = 40;
            }
        }
        (any_compatible, any_incompatible)
    }

    /// `player.getRandom().nextFloat()`.
    fn player_random_float(&mut self) -> f32 {
        self.player_random().next_float()
    }

    /// `AnvilMenu.onTake`.
    fn anvil_take(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        let cost = self.menu.data.first().copied().unwrap_or(0);
        if !self.menu.state.creative
            && let Some(xp) = self.experience_mut()
        {
            xp.give_levels(-cost);
        }
        if self.menu.repair_item_count_cost > 0 {
            let mut addition = self.local(1);
            if !addition.is_empty() && addition.count > self.menu.repair_item_count_cost {
                addition.shrink(self.menu.repair_item_count_cost);
                self.set_local(1, addition);
            } else {
                self.set_local(1, ItemStack::EMPTY);
            }
            self.workstation_changed(game_data);
        } else if !self.menu.only_renaming {
            self.set_local(1, ItemStack::EMPTY);
            self.workstation_changed(game_data);
        }
        self.set_data(0, 0);
        self.set_local(0, ItemStack::EMPTY);
        self.workstation_changed(game_data);
        // The anvil wears (12 %, the player's own random) unless the player is in creative.
        let pos = self.menu.pos;
        let state = self.level.block(pos);
        let is_anvil =
            self.menu.block != hybrid_data::block::ids::AIR && is_anvil_block(game_data, state);
        if !self.menu.state.creative && is_anvil && self.player_random_float() < 0.12 {
            use hybrid_data::block::ids;
            // The damage state it gets: 1 chipped, 2 damaged, 3 broken.
            let mut damage = if state.block() == ids::ANVIL {
                1
            } else if state.block() == ids::CHIPPED_ANVIL {
                2
            } else {
                3
            };
            // Paper's `AnvilDamagedEvent`: cancelled, the anvil stays (without a sound).
            if let Some(hooks) = self.level.hooks_for(EventKind::AnvilDamage) {
                let world = crate::hooks::HookWorld::of(self.level);
                let player = self.menu.player;
                match inventory_events::anvil_damage(&*hooks, world, player, pos, state, damage) {
                    Some(d) => damage = d,
                    None => return,
                }
            }
            let damaged = match damage {
                0 => Some(ids::ANVIL),
                1 => Some(ids::CHIPPED_ANVIL),
                2 => Some(ids::DAMAGED_ANVIL),
                _ => None,
            };
            if let Some(block) = damaged {
                let new = hybrid_block::with_properties_of(block, state);
                self.level
                    .set_block(pos, new, crate::level::update::CLIENTS);
                self.level.level_event(None, 1030, pos, 0);
            } else {
                self.level.remove_block(pos, false);
                self.level.level_event(None, 1029, pos, 0);
            }
        } else {
            self.level.level_event(None, 1030, pos, 0);
        }
    }

    // --- Smithing --------------------------------------------------------------------------

    fn smithing_result(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        let Some(d) = game_data else {
            return;
        };
        let (template, base, addition) = (self.local(0), self.local(1), self.local(2));
        let result = smithing_result(&d.recipes, &d.enchanting, &template, &base, &addition);
        self.set_local(3, result);
    }

    /// The crafted part of the `onTake` of the smithing table's and the stonecutter's result
    /// slot: `carried.onCraftedBy(player, count)` and `awardUsedRecipes` with the inputs
    /// (`recipe_crafted`, the recipe unlocked).
    pub(super) fn workstation_crafted(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        taken: &ItemStack,
    ) {
        use crate::advancements::award::Award;
        let Some(d) = game_data else {
            return;
        };
        let (recipe, inputs) = match self.menu.kind {
            MenuKind::Stonecutter => {
                let recipe = self
                    .menu
                    .data
                    .first()
                    .and_then(|&i| usize::try_from(i).ok())
                    .and_then(|i| self.menu.recipes.get(i))
                    .and_then(|&r| d.recipes.stonecutting.get(r))
                    .map(|r| r.id.clone());
                (recipe, vec![self.local(0)])
            }
            MenuKind::Smithing => {
                let inputs = vec![self.local(0), self.local(1), self.local(2)];
                let recipe = smithing_recipe(&d.recipes, &inputs[0], &inputs[1], &inputs[2]);
                (recipe, inputs)
            }
            _ => return,
        };
        if !taken.is_empty() {
            let stat = crate::stats::Stat::of(crate::stats::StatType::Crafted, taken.item);
            self.inv.awards.push(Award::Stat(stat, taken.count));
        }
        if let Some(id) = recipe {
            self.inv.awards.push(Award::Trigger(
                crate::state::advancements::trigger::Event::RecipeCrafted(id.clone(), inputs),
            ));
            self.inv.awards.push(Award::Recipes(vec![id]));
        }
    }

    /// The `onTake` of a workstation's result slot.
    pub(super) fn workstation_take(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        _ctx: ClickContext,
        _drops: &mut Vec<Drop>,
    ) {
        let pos = self.menu.pos;
        match self.menu.kind {
            MenuKind::Stonecutter => {
                let input = self.local(0);
                if !input.is_empty() {
                    let mut rest = input;
                    rest.shrink(1);
                    self.set_local(0, rest.clone());
                    self.workstation_changed(game_data);
                    if !rest.is_empty() {
                        let selected = self.menu.data.first().copied().unwrap_or(-1);
                        self.stonecutter_setup_result(game_data, selected);
                    }
                }
                let time = self.level.game_time();
                if self.menu.last_sound != time {
                    let sound = crate::block::sound_id("ui.stonecutter.take_result");
                    self.level.play_block_sound(None, pos, sound, 4, 1.0, 1.0);
                    self.menu.last_sound = time;
                }
            }
            MenuKind::Anvil => self.anvil_take(game_data),
            MenuKind::Grindstone => {
                let xp = grindstone_experience(game_data, self);
                let at = crate::block::furnace::center(pos);
                let cause = crate::output::orb_cause(
                    crate::hooks::codes::xp_orb_reason::GRINDSTONE,
                    0,
                    self.menu.player,
                );
                self.level.award_experience_by(at, xp, cause);
                self.level.level_event(None, 1042, pos, 0);
                self.set_local(0, ItemStack::EMPTY);
                self.set_local(1, ItemStack::EMPTY);
                self.workstation_changed(game_data);
            }
            MenuKind::Smithing => {
                for i in 0..3 {
                    let mut s = self.local(i);
                    if !s.is_empty() {
                        s.shrink(1);
                        self.set_local(i, s);
                    }
                }
                self.workstation_changed(game_data);
                self.level.level_event(None, 1044, pos, 0);
            }
            _ => {}
        }
    }

    /// `quickMoveStack` of the workstations.
    #[allow(
        clippy::comparison_chain,
        reason = "Vanilla's quickMoveStack branches, in Vanilla's order"
    )]
    pub(super) fn workstation_quick_move(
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
        let kind = self.menu.kind;
        if kind == MenuKind::Loom {
            return self.loom_quick_move(data, index, ctx, drops);
        }
        if kind == MenuKind::CartographyTable {
            return self.cartography_quick_move(data, index, ctx, drops);
        }
        let mut stack = original.clone();
        if kind == MenuKind::Enchantment {
            let moved = if index < 2 {
                super::move_to(data, self, &mut stack, 2, 38, true)
            } else if item::item_id(&stack) == items::LAPIS_LAZULI {
                super::move_to(data, self, &mut stack, 1, 2, true)
            } else {
                if !self.local(0).is_empty() {
                    return ItemStack::EMPTY;
                }
                let single = stack.split(1);
                super::set_by_player(data, self, 0, single);
                true
            };
            if !moved {
                return ItemStack::EMPTY;
            }
            return super::finish_quick_move(data, self, index, stack, &original, ctx, drops);
        }
        let Some(result) = result_slot(kind) else {
            return ItemStack::EMPTY;
        };
        let inv_start = result + 1;
        let inv_end = inv_start + 27;
        let use_end = inv_end + 9;
        let moved = if index == result {
            let moved = super::move_to(data, self, &mut stack, inv_start, use_end, true);
            if moved && kind == MenuKind::Grindstone {
                // `onQuickCraft` has no effect for these result slots.
            }
            moved
        } else if index < result {
            super::move_to(data, self, &mut stack, inv_start, use_end, false)
        } else {
            match kind {
                MenuKind::Stonecutter => {
                    let accepted = data.is_some_and(|d| {
                        d.recipes
                            .stonecutting
                            .iter()
                            .any(|r| r.ingredient.test(&stack))
                    });
                    if accepted {
                        super::move_to(data, self, &mut stack, 0, 1, false)
                    } else if index < inv_end {
                        super::move_to(data, self, &mut stack, inv_end, use_end, false)
                    } else {
                        super::move_to(data, self, &mut stack, inv_start, inv_end, false)
                    }
                }
                MenuKind::Grindstone => {
                    if !self.local(0).is_empty() && !self.local(1).is_empty() {
                        if index < inv_end {
                            super::move_to(data, self, &mut stack, inv_end, use_end, false)
                        } else {
                            super::move_to(data, self, &mut stack, inv_start, inv_end, false)
                        }
                    } else {
                        super::move_to(data, self, &mut stack, 0, 2, false)
                    }
                }
                _ => {
                    // `ItemCombinerMenu`: into the inputs if they take it.
                    if self.can_move_into_inputs(data, &stack) {
                        super::move_to(data, self, &mut stack, 0, result, false)
                    } else if index < inv_end {
                        super::move_to(data, self, &mut stack, inv_end, use_end, false)
                    } else {
                        super::move_to(data, self, &mut stack, inv_start, inv_end, false)
                    }
                }
            }
        };
        if !moved {
            return ItemStack::EMPTY;
        }
        let out = super::finish_quick_move(data, self, index, stack.clone(), &original, ctx, drops);
        if kind == MenuKind::Stonecutter && index == result && !out.is_empty() && !stack.is_empty()
        {
            drops.push(Drop {
                stack,
                thrown: false,
            });
        }
        out
    }

    fn can_move_into_inputs(
        &self,
        data: Option<&hybrid_gamedata::GameData>,
        stack: &ItemStack,
    ) -> bool {
        match self.menu.kind {
            MenuKind::Smithing => {
                (may_place(data, MenuKind::Smithing, 0, stack) && self.local(0).is_empty())
                    || (may_place(data, MenuKind::Smithing, 1, stack) && self.local(1).is_empty())
                    || (may_place(data, MenuKind::Smithing, 2, stack) && self.local(2).is_empty())
            }
            _ => true,
        }
    }
}

/// `GrindstoneMenu.computeResult`.
fn grindstone_result(
    data: Option<&hybrid_gamedata::GameData>,
    input: &ItemStack,
    additional: &ItemStack,
) -> ItemStack {
    let Some(d) = data else {
        return ItemStack::EMPTY;
    };
    let e = &d.enchanting;
    if input.is_empty() && additional.is_empty() {
        return ItemStack::EMPTY;
    }
    if input.count > 1 || additional.count > 1 {
        return ItemStack::EMPTY;
    }
    if input.is_empty() || additional.is_empty() {
        let only = if input.is_empty() { additional } else { input };
        if !has_any_enchantments(only) {
            return ItemStack::EMPTY;
        }
        return remove_non_curses(e, only.clone());
    }
    if input.item != additional.item {
        return ItemStack::EMPTY;
    }
    let durability = item::max_damage(input).max(item::max_damage(additional));
    let remaining1 = item::max_damage(input) - item::damage(input);
    let remaining2 = item::max_damage(additional) - item::damage(additional);
    let remaining = remaining1 + remaining2 + durability * 5 / 100;
    let mut count = 1;
    if !item::is_damageable(input) {
        if item::max_stack_size(input) < 2 || !item::matches(input, additional) {
            return ItemStack::EMPTY;
        }
        count = 2;
    }
    let mut out = input.with_count(count);
    if item::is_damageable(&out) {
        if durability != item::max_damage(&out) {
            out.set_component(
                components::MAX_DAMAGE,
                hybrid_gamedata::enchant::write_int(durability),
            );
        }
        item::set_damage(&mut out, (durability - remaining).max(0));
    }
    // `mergeEnchantsFrom`: curses only if new, others upgrade.
    let mut list = crafting_enchantments(&out);
    for (id, level) in crafting_enchantments(additional) {
        let current = list.iter().find(|(e, _)| *e == id).map_or(0, |(_, l)| *l);
        if !e.is_curse(id) || current == 0 {
            match list.iter_mut().find(|(e, _)| *e == id) {
                Some(entry) => entry.1 = entry.1.max(level),
                None => list.push((id, level)),
            }
        }
    }
    set_crafting_enchantments(&mut out, &list);
    remove_non_curses(e, out)
}

/// `GrindstoneMenu.removeNonCursesFrom`.
fn remove_non_curses(e: &Enchanting, mut stack: ItemStack) -> ItemStack {
    let mut list = crafting_enchantments(&stack);
    list.retain(|(id, _)| e.is_curse(*id));
    set_crafting_enchantments(&mut stack, &list);
    if item::item_id(&stack) == items::ENCHANTED_BOOK && list.is_empty() {
        // `transmuteCopy(Items.BOOK)`.
        stack.item = items::BOOK.0;
        stack.patch_mut().unset(components::STORED_ENCHANTMENTS);
    }
    let mut cost = 0;
    for _ in 0..list.len() {
        cost = increased_repair_cost(cost);
    }
    set_repair_cost(&mut stack, cost);
    stack
}

/// The experience the grindstone gives for its inputs.
fn grindstone_experience(
    data: Option<&hybrid_gamedata::GameData>,
    view: &mut ContainerView<'_>,
) -> i32 {
    let Some(d) = data else {
        return 0;
    };
    let mut amount = 0;
    for i in 0..2 {
        for (id, level) in crafting_enchantments(&view.local(i)) {
            if !d.enchanting.is_curse(id) {
                amount += d.enchanting.get(id).map_or(0, |e| e.min_cost.at(level));
            }
        }
    }
    if amount <= 0 {
        return 0;
    }
    let half = (amount + 1) / 2;
    half + view.level.random().next_int_bounded(half)
}

/// The smithing result of the first recipe that matches.
/// The id of the smithing recipe the inputs match (`getRecipeFor`).
pub(crate) fn smithing_recipe(
    recipes: &Recipes,
    template: &ItemStack,
    base: &ItemStack,
    addition: &ItemStack,
) -> Option<String> {
    let fits = |ing: &Option<crate::recipe::Ingredient>, s: &ItemStack| match ing {
        Some(i) => i.test(s),
        None => s.is_empty(),
    };
    recipes
        .smithing
        .iter()
        .find(|(_, recipe)| match recipe {
            Smithing::Transform {
                template: t,
                base: b,
                addition: a,
                ..
            } => fits(t, template) && fits(b, base) && fits(a, addition),
            Smithing::Trim {
                template: t,
                base: b,
                addition: a,
                ..
            } => t.test(template) && b.test(base) && a.test(addition),
        })
        .map(|(id, _)| id.clone())
}

fn smithing_result(
    recipes: &Recipes,
    e: &Enchanting,
    template: &ItemStack,
    base: &ItemStack,
    addition: &ItemStack,
) -> ItemStack {
    let fits = |ing: &Option<crate::recipe::Ingredient>, s: &ItemStack| match ing {
        Some(i) => i.test(s),
        None => s.is_empty(),
    };
    for (_, recipe) in &recipes.smithing {
        match recipe {
            Smithing::Transform {
                template: t,
                base: b,
                addition: a,
                result,
            } => {
                if fits(t, template) && fits(b, base) && fits(a, addition) {
                    // `createWithOriginalComponents(result, base)`: the base's patch, then the
                    // result's own components (`ItemStackTemplate.apply`).
                    let mut out = base.clone();
                    out.item = result.item;
                    out.count = result.count;
                    if let Some(own) = result.patch() {
                        for (t, v) in &own.added {
                            out.set_component(*t, v.clone());
                        }
                        for &t in &own.removed {
                            out.remove_component(t);
                        }
                    }
                    return out;
                }
            }
            Smithing::Trim {
                template: t,
                base: b,
                addition: a,
                pattern,
            } => {
                if t.test(template) && b.test(base) && a.test(addition) {
                    let (Some(material), Some(pattern)) =
                        (e.trim_material(addition), e.trim_pattern(pattern))
                    else {
                        return ItemStack::EMPTY;
                    };
                    // `ArmorTrim`: material and pattern holders (registry id + 1).
                    let mut value = Vec::new();
                    hybrid_protocol::codec::write_varint(
                        &mut value,
                        i32::try_from(material).unwrap_or(0) + 1,
                    );
                    hybrid_protocol::codec::write_varint(
                        &mut value,
                        i32::try_from(pattern).unwrap_or(0) + 1,
                    );
                    if base.component(components::TRIM) == Some(&value[..]) {
                        return ItemStack::EMPTY;
                    }
                    let mut out = base.with_count(1);
                    out.set_component(components::TRIM, value.into_boxed_slice());
                    return out;
                }
            }
        }
    }
    ItemStack::EMPTY
}

// --- Enchanting table ------------------------------------------------------------------------

impl ContainerView<'_> {
    /// The player's `enchantmentSeed`.
    fn enchantment_seed(&self) -> i32 {
        self.experience().map_or(0, |x| x.seed)
    }

    /// Bookshelves around the table (`EnchantingTableBlock.BOOKSHELF_OFFSETS`).
    fn bookshelves(&self) -> i32 {
        let pos = self.menu.pos;
        let mut count = 0;
        for y in 0..=1 {
            for x in -2i32..=2 {
                for z in -2i32..=2 {
                    if x.abs() != 2 && z.abs() != 2 {
                        continue;
                    }
                    let shelf = hybrid_base::BlockPos::new(pos.x + x, pos.y + y, pos.z + z);
                    let between =
                        hybrid_base::BlockPos::new(pos.x + x / 2, pos.y + y, pos.z + z / 2);
                    // `enchantment_power_provider` (bookshelves) with a
                    // `enchantment_power_transmitter` (replaceable) block between.
                    let tags = &hybrid_block::tags().blocks;
                    if tags
                        .enchantment_power_provider
                        .contains(self.level.block(shelf))
                        && tags
                            .enchantment_power_transmitter
                            .contains(self.level.block(between))
                    {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    /// `EnchantmentMenu.slotsChanged`: the costs and clues of the three options.
    fn enchantment_changed(&mut self, game_data: Option<&hybrid_gamedata::GameData>) {
        let Some(d) = game_data else {
            return;
        };
        let item = self.local(0);
        let enchantable = d.enchanting.enchantable(&item);
        // `isEnchantable`: the `enchantments` component (every item's default) is there and
        // empty.
        let unenchanted = !item
            .patch()
            .is_some_and(|p| p.is_removed(components::ENCHANTMENTS))
            && hybrid_gamedata::enchant::read(item.component(components::ENCHANTMENTS)).is_empty();
        if item.is_empty() || enchantable == 0 || !unenchanted {
            for i in 0..3 {
                self.set_data(i, 0);
                self.set_data(4 + i, -1);
                self.set_data(7 + i, -1);
            }
            return;
        }
        let found = self.bookshelves();
        let shelves = found.min(15);
        let seed = self.enchantment_seed();
        let mut random = hybrid_base::random::LegacyRandom::new(i64::from(seed));
        let mut costs = [0i32; 3];
        for (slot, cost) in costs.iter_mut().enumerate() {
            // `EnchantmentHelper.getEnchantmentCost`.
            let selected = random.next_int_bounded(8)
                + 1
                + (shelves >> 1)
                + random.next_int_bounded(shelves + 1);
            let c = match slot {
                0 => (selected / 3).max(1),
                1 => selected * 2 / 3 + 1,
                _ => selected.max(shelves * 2),
            };
            *cost = if c < i32::try_from(slot).unwrap_or(0) + 1 {
                0
            } else {
                c
            };
        }
        let mut clues = [(-1i32, -1i32); 3];
        for slot in 0..3 {
            let cost = costs[slot];
            if cost > 0 {
                // `getEnchantmentList` reseeds the menu random (seed + slot) and advances it;
                // the clue is the next draw of that same random.
                let list = enchantment_list(
                    &d.enchanting,
                    &mut random,
                    &item,
                    seed,
                    slot,
                    cost,
                    enchantable,
                );
                if !list.is_empty() {
                    let len = i32::try_from(list.len()).unwrap_or(1);
                    let pick = usize::try_from(random.next_int_bounded(len)).unwrap_or(0);
                    if let Some(&(id, level)) = list.get(pick) {
                        clues[slot] = (i32::try_from(id).unwrap_or(-1), level);
                    }
                }
            }
        }
        self.enchant_prepare(&d.enchanting, &item, found, &mut costs, &mut clues);
        for slot in 0..3 {
            self.set_data(slot, costs[slot]);
            self.set_data(4 + slot, clues[slot].0);
            self.set_data(7 + slot, clues[slot].1);
        }
        self.set_data(3, seed);
    }

    /// Bukkit's `PrepareItemEnchantEvent` (`ENCHANT_PREPARE`) on the offers just computed for
    /// `item` with `bookshelves` around: cancelled, there are none; plugins may change them.
    fn enchant_prepare(
        &mut self,
        e: &Enchanting,
        item: &ItemStack,
        bookshelves: i32,
        costs: &mut [i32; 3],
        clues: &mut [(i32, i32); 3],
    ) {
        if self.menu.plugin {
            return;
        }
        let Some(hooks) = self.level.hooks_for(EventKind::EnchantPrepare) else {
            return;
        };
        let mut offers: [inventory_events::EnchantOffer; 3] = std::array::from_fn(|i| {
            let (id, level) = clues[i];
            let name = u32::try_from(id)
                .ok()
                .and_then(|id| e.get(id))
                .map(|info| info.name.clone());
            (name, level, costs[i])
        });
        let (player, pos) = (self.menu.player, self.menu.pos);
        if !inventory_events::enchant_prepare(
            &*hooks,
            player,
            pos,
            item,
            bookshelves,
            &mut offers,
            self,
        ) {
            *costs = [0; 3];
            *clues = [(-1, -1); 3];
            return;
        }
        for (i, (name, level, cost)) in offers.into_iter().enumerate() {
            costs[i] = cost;
            let id =
                name.and_then(|n| e.list.iter().position(|info| is_identifier(&info.name, &n)));
            clues[i] = match id.and_then(|id| i32::try_from(id).ok()) {
                Some(id) => (id, level),
                None => (-1, -1),
            };
        }
    }

    /// Bukkit's `EnchantItemEvent` for the offer `button` of level `cost`: the item as the
    /// handlers left it, and the enchantments to add, `None` when nothing is enchanted
    /// (cancelled, none left, or a changed cost above the player's level: the cost is what the
    /// player must have, the levels taken stay those of the button).
    fn enchant_event(
        &mut self,
        hooks: &dyn crate::hooks::GameHooks,
        d: &hybrid_gamedata::GameData,
        (button, cost): (i32, i32),
        item: ItemStack,
        list: &[(u32, i32)],
    ) -> (ItemStack, Option<Vec<(u32, i32)>>) {
        let mut chosen = hybrid_nbt::Compound::new();
        for &(id, level) in list {
            if let Some(e) = d.enchanting.get(id) {
                chosen.insert(e.name.clone(), hybrid_nbt::Tag::Int(level));
            }
        }
        let mut ev = crate::hooks::Event {
            entity: self.menu.player,
            pos: self.menu.pos,
            item: crate::hooks::item_snbt(&item),
            value: i64::from(cost),
            extra: i64::from(button),
            text: hybrid_nbt::snbt::to_string(&hybrid_nbt::Tag::Compound(chosen)),
            ..crate::hooks::Event::new(EventKind::EnchantItem)
        };
        let player = self.menu.player;
        let before = [self.local(0), self.local(1)];
        hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, player, self);
        // What handlers did to the table's slots themselves stays: nothing is enchanted then, or
        // the item they took out would be there twice.
        if before != [self.local(0), self.local(1)] {
            return (self.local(0), None);
        }
        let changed = ev.item_out.as_deref().and_then(crate::hooks::parse_item);
        let item = changed.unwrap_or(item);
        let level = self.experience().map_or(0, |x| x.level);
        if ev.cancelled || (ev.value > i64::from(level) && !self.menu.state.creative) {
            return (item, None);
        }
        let list = ev.text_out.map_or_else(
            || list.to_vec(),
            |text| chosen_enchantments(&d.enchanting, text.as_str()),
        );
        (item, (!list.is_empty()).then_some(list))
    }

    /// `EnchantmentMenu.clickMenuButton`.
    fn enchant_button(&mut self, game_data: Option<&hybrid_gamedata::GameData>, id: i32) -> bool {
        use crate::advancements::award::Award;
        let Some(d) = game_data else {
            return false;
        };
        let Ok(slot) = usize::try_from(id) else {
            return false;
        };
        if slot >= 3 {
            log::debug!("A player pressed invalid enchanting button id {id}");
            return false;
        }
        let infinite = self.menu.state.creative;
        let item = self.local(0);
        let currency = self.local(1);
        let cost = id + 1;
        let level = self.experience().map_or(0, |x| x.level);
        let option_cost = self.menu.data.get(slot).copied().unwrap_or(0);
        if (currency.is_empty() || currency.count < cost) && !infinite {
            return false;
        }
        if option_cost <= 0
            || item.is_empty()
            || ((level < cost || level < option_cost) && !infinite)
        {
            return false;
        }
        let enchantable = d.enchanting.enchantable(&item);
        let list = enchantment_list(
            &d.enchanting,
            &mut hybrid_base::random::LegacyRandom::new(0),
            &item,
            self.enchantment_seed(),
            slot,
            option_cost,
            enchantable,
        );
        let hinted = self.menu.data.get(4 + slot).is_some_and(|&clue| clue >= 0);
        let (item, list) = if !self.menu.plugin
            && (hinted || !list.is_empty())
            && let Some(hooks) = self.level.hooks_for(EventKind::EnchantItem)
        {
            let (item, enchant) = self.enchant_event(&*hooks, d, (id, option_cost), item, &list);
            // The handlers changed the item in its slot (Bukkit's `event.getItem()` is the slot's
            // stack), whether or not it is enchanted.
            if let Some(s) = self.menu.local.get_mut(0) {
                s.clone_from(&item);
            }
            match enchant {
                Some(list) => (item, list),
                None => return true,
            }
        } else {
            (item, list)
        };
        if item.is_empty() || list.is_empty() {
            return true;
        }
        // `onEnchantmentPerformed`: levels and a new seed.
        let new_seed = self.player_random().next_int();
        if let Some(xp) = self.experience_mut() {
            xp.enchantment_performed(cost, new_seed);
        }
        let mut result = item;
        if item::item_id(&result) == items::BOOK {
            result.item = items::ENCHANTED_BOOK.0;
        }
        let mut current = crafting_enchantments(&result);
        for (id, level) in list {
            match current.iter_mut().find(|(e, _)| *e == id) {
                Some(entry) => entry.1 = entry.1.max(level),
                None => current.push((id, level)),
            }
        }
        set_crafting_enchantments(&mut result, &current);
        let enchanted = result.clone();
        if let Some(s) = self.menu.local.get_mut(0) {
            *s = result;
        }
        let mut currency = currency;
        if !infinite {
            currency.shrink(cost);
        }
        if let Some(s) = self.menu.local.get_mut(1) {
            *s = if currency.is_empty() {
                ItemStack::EMPTY
            } else {
                currency
            };
        }
        self.inv
            .awards
            .push(Award::Stat(crate::stats::custom::ENCHANT_ITEM, 1));
        self.inv.awards.push(Award::Trigger(
            crate::state::advancements::trigger::Event::EnchantedItem(enchanted, cost),
        ));
        // `enchantmentSeed.set(player.getEnchantmentSeed())` before `slotsChanged`.
        let seed = self.enchantment_seed();
        self.set_data(3, seed);
        self.enchantment_changed(game_data);
        let pos = self.menu.pos;
        let pitch = self.level.random().next_float() * 0.1 + 0.9;
        let sound = crate::block::sound_id("block.enchantment_table.use");
        self.level.play_block_sound(None, pos, sound, 4, 1.0, pitch);
        true
    }
}

/// The enchantments a handler chose, as SNBT (`{"minecraft:sharpness":3}`); unknown ones and
/// levels below 1 add nothing.
fn chosen_enchantments(e: &Enchanting, snbt: &str) -> Vec<(u32, i32)> {
    let Ok(chosen) = hybrid_nbt::snbt::parse_compound(snbt) else {
        return Vec::new();
    };
    chosen
        .iter()
        .filter_map(|(name, level)| {
            let id = e
                .list
                .iter()
                .position(|info| is_identifier(&info.name, name))?;
            let level = level.as_i64().and_then(|l| i32::try_from(l).ok())?;
            Some((u32::try_from(id).ok()?, level.min(255))).filter(|&(_, level)| level > 0)
        })
        .collect()
}

/// `EnchantmentMenu.getEnchantmentList` with `EnchantmentHelper.selectEnchantment`.
/// `random` is the menu's, reseeded with `seed + slot` (int arithmetic).
fn enchantment_list(
    e: &Enchanting,
    random: &mut hybrid_base::random::LegacyRandom,
    item: &ItemStack,
    seed: i32,
    slot: usize,
    cost: i32,
    enchantable: i32,
) -> Vec<(u32, i32)> {
    hybrid_base::random::RandomSource::set_seed(
        random,
        i64::from(seed.wrapping_add(i32::try_from(slot).unwrap_or(0))),
    );
    if enchantable <= 0 {
        return Vec::new();
    }
    let mut results = hybrid_gamedata::enchant::select_enchantment(e, random, item, cost, &e.table);
    let is_book = item::item_id(item) == items::BOOK;
    if is_book && results.len() > 1 {
        let len = i32::try_from(results.len()).unwrap_or(1);
        let remove = usize::try_from(random.next_int_bounded(len)).unwrap_or(0);
        results.remove(remove);
    }
    results
}
