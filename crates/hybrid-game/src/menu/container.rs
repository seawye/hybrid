//! Container menus (`ChestMenu`, `DispenserMenu`, `HopperMenu`, `ShulkerBoxMenu`,
//! `CraftingMenu`, `AbstractFurnaceMenu`): opening, closing and the slots over a block's
//! container, the player's ender chest or the menu's own crafting grid.
//!
//! A block asks for a menu with a [`MenuRequest`]; [`open`] turns it into the player's
//! [`ContainerMenu`] (`ServerPlayer.openMenu`). While it is open, [`ContainerView`] gives the
//! click code ([`super::click`]) its slots: the container's first, then the main inventory
//! (27) and the hotbar (9), like `addStandardInventorySlots`.

use crate::hooks::codes::{menu_flag, xp_orb_reason};
use hybrid_base::{BlockPos, Vec3};

mod slots;
mod unlock;

use hybrid_protocol::packets::play::clientbound::{
    ContainerCloseClientbound, MountScreenOpen, OpenScreen,
};
use hybrid_world::entity::EntityId;

use super::{ClickContext, MenuState};
use crate::actions::{Game, PlayerActions};
use crate::advancements::award::Award;
use crate::block::container as blocks;
use crate::inventory::{Drop, PlayerInventory};
use crate::item::{self, ItemStack};
use crate::level::{BlockEntity, Level};
use crate::recipe::{CookingKind, CraftingInput};
use crate::sink::PacketSink;
use crate::state::advancements::trigger::Event;

pub mod data;
mod detached;
mod leave;
pub use leave::{close_leaving, close_on_leave};
mod kind;
pub mod plugin;
pub mod remote;
pub mod shared_click;

pub use data::{
    AnvilFields, anvil_fields, anvil_text, open_container, open_menu_data, set_anvil_fields,
    set_open_menu_data,
};
pub use kind::MenuKind;
pub use plugin::{
    SharedContainer, SharedItems, click, close_any_for, close_for, close_for_as, craft_prepare_now,
    cursor, open_menu_item, open_menu_size, open_plugin, open_shared, plugin_kind, set_cursor,
    set_title, with_open_menu,
};

pub(crate) use crate::state::menu::container::PreparedMenu;
pub use crate::state::menu::container::{ContainerMenu, MenuRequest, Storage};
use unlock::{blocks_of, crafter_built, prepare_with, spectator_cant_open, unlock};

/// Where a menu slot is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Container(usize),
    Inv(usize),
    /// The crafter's result display (after the inventory).
    CrafterResult,
}

impl ContainerMenu {
    pub(super) fn source(&self, slot: usize) -> Option<Source> {
        let n = self.kind.container_slots();
        if self.kind == MenuKind::Lectern {
            return (slot == 0).then_some(Source::Container(0));
        }
        if self.kind == MenuKind::Crafter && slot == n + 36 {
            return Some(Source::CrafterResult);
        }
        if slot < n && matches!(self.storage, Storage::Player(id, false) if Some(id) == self.opener)
        {
            return Some(Source::Inv(slot));
        }
        if slot < n {
            Some(Source::Container(slot))
        } else if slot < n + 27 {
            Some(Source::Inv(slot - n + 9))
        } else if slot < n + 36 {
            Some(Source::Inv(slot - n - 27))
        } else {
            None
        }
    }

    /// The menu slot that shows an inventory index (`findSlot(inventory, index)`).
    pub fn slot_of_inventory(&self, index: usize) -> Option<usize> {
        let n = self.kind.container_slots();
        if self.kind == MenuKind::Lectern {
            return None;
        }
        match index {
            0..=8 => Some(n + 27 + index),
            9..=35 => Some(n + index - 9),
            _ => None,
        }
    }

    /// Number of slots.
    pub fn slot_count(&self) -> usize {
        match self.kind {
            MenuKind::Lectern => 1,
            MenuKind::Crafter => 46,
            kind => kind.container_slots() + 36,
        }
    }

    /// The container positions whose viewers this menu counts.
    /// The blocks whose viewer count this menu holds (`hasContainerOpen`).
    pub fn storage_positions(&self) -> [Option<BlockPos>; 2] {
        self.viewed()
    }

    fn viewed(&self) -> [Option<BlockPos>; 2] {
        match self.storage {
            Storage::Ender(_) if self.plugin => [None, None],
            Storage::Block(p) | Storage::Ender(p) => [Some(p), None],
            Storage::Double(a, b) => [
                (!detached::independent(self, 0)).then_some(a),
                (!detached::independent(self, 27)).then_some(b),
            ],
            Storage::Player(..)
            | Storage::Local
            | Storage::Entity(_)
            | Storage::Merchant(_)
            | Storage::Mount(_) => [None, None],
        }
    }
}

/// A container menu with the player's inventory and the level: the slots the click code works
/// on.
#[derive(Debug)]
pub struct ContainerView<'a> {
    /// The menu.
    pub menu: &'a mut ContainerMenu,
    /// The player's inventory.
    pub inv: &'a mut PlayerInventory,
    /// The level.
    pub level: &'a mut Level,
    /// The player's position (experience of furnace results).
    pub player_pos: Vec3,
    /// The player's experience (anvil costs).
    pub xp: Option<&'a mut crate::state::survival::player::Experience>,
    /// The player's own random (`Entity.random`: anvil wear, enchantment seed); `None`: the
    /// level random.
    pub random: Option<&'a mut hybrid_base::random::LegacyRandom>,
    /// Both are in the level instead (`Entities::acting`): the plugins' handlers read
    /// and change them during the menu's events.
    pub acting: bool,
}

/// `getSlot(slot).getItem()` of an open container menu.
fn slot_item<'a>(
    menu: &'a ContainerMenu,
    inv: &'a PlayerInventory,
    level: &'a Level,
    slot: usize,
) -> &'a ItemStack {
    match menu.source(slot) {
        Some(Source::Container(i)) => container_item(menu, inv, level, i),
        Some(Source::Inv(i)) => inv.get(i),
        // A plugin's crafter menu has no result: its `local` slots are the grid.
        Some(Source::CrafterResult) if menu.plugin => &menu.preview,
        Some(Source::CrafterResult) => menu.local.first().unwrap_or(&ItemStack::EMPTY),
        None => &ItemStack::EMPTY,
    }
}

impl ContainerView<'_> {
    /// The player's experience ([`Self::xp`], or in the level: [`Self::acting`]).
    pub(super) fn experience(&self) -> Option<&crate::state::survival::player::Experience> {
        match self.level.entities.acting.as_deref() {
            Some(acting) if self.acting => Some(&acting.survival.xp),
            _ => self.xp.as_deref(),
        }
    }

    /// [`Self::experience`], to change.
    pub(super) fn experience_mut(
        &mut self,
    ) -> Option<&mut crate::state::survival::player::Experience> {
        match self.level.entities.acting.as_deref_mut() {
            Some(acting) if self.acting => Some(&mut acting.survival.xp),
            _ => self.xp.as_deref_mut(),
        }
    }

    /// The player's own random ([`Self::random`], or in the level), else the level's.
    pub(super) fn player_random(&mut self) -> &mut hybrid_base::random::LegacyRandom {
        match (self.random.as_deref_mut(), self.acting) {
            (Some(random), _) => random,
            (None, true) if self.level.entities.acting.is_some() => {
                match self.level.entities.acting.as_deref_mut() {
                    Some(acting) => &mut acting.survival.random,
                    None => &mut self.level.random,
                }
            }
            (None, _) => self.level.random(),
        }
    }

    /// The plugin events of a click on this menu before it runs (`INVENTORY_CLICK`,
    /// `INVENTORY_DRAG`, `CRAFT_ITEM` on a crafting table's result). `false` when a plugin
    /// cancelled it: the caller skips the click and resends the menu.
    pub fn click_events(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        hooks: &dyn crate::hooks::GameHooks,
        player: u128,
        slot: i16,
        button: i8,
        input: hybrid_protocol::packets::play::serverbound::ContainerInput,
    ) -> bool {
        let info = super::MenuEventInfo {
            player,
            key: self.menu.kind.name(),
            flags: if self.menu.plugin {
                crate::hooks::codes::menu_flag::PLUGIN
            } else {
                0
            },
            // The level is read through the lent view itself.
            world: crate::hooks::HookWorld::NONE,
        };
        let guarded = (self.menu.session != 0 || self.menu.shared.is_some())
            // A drag over one slot is a click.
            && (hooks.wants(crate::hooks::EventKind::InventoryClick)
                || input
                    == hybrid_protocol::packets::play::serverbound::ContainerInput::QuickCraft
                    && hooks.wants(crate::hooks::EventKind::InventoryDrag));
        let allowed = super::click_event(data, self, hooks, info, slot, button, input);
        // As Paper, the click runs on the slots and cursor as the handlers left them (it reads
        // them live), not on a copy from before the event; only a menu whose block storage
        // changed under it is skipped.
        if guarded {
            if detached::changed(self.menu, self.level) {
                return false;
            }
            plugin::pull(self.menu);
        }
        if !allowed {
            return false;
        }
        if self.menu.kind != MenuKind::Crafting || slot != 0 || self.menu.plugin {
            return true;
        }
        super::craft_item_event(
            data,
            hooks,
            info,
            self,
            |view| {
                let menu = &*view.menu;
                (
                    menu.local.first().unwrap_or(&ItemStack::EMPTY),
                    &menu.state.carried,
                    (menu.local.get(1..10).unwrap_or_default(), 3, 3),
                )
            },
            slot,
            button,
            input,
        )
    }

    /// After [`Self::click_events`] (`writes` was [`Level::plugin_writes`] before): whether the
    /// click may run. When their handlers wrote the world, the menu must still be valid
    /// ([`menu_still_valid`]: its block entity may be gone, its contents dropped); else the
    /// caller skips the click and corrects the client.
    pub fn still_valid_after(
        &self,
        writes: u64,
        player: Option<hybrid_world::entity::EntityId>,
        in_range: &dyn Fn(BlockPos) -> bool,
        in_entity_range: &dyn Fn(&hybrid_base::Aabb) -> bool,
    ) -> bool {
        // The handlers change entities at once, without counting it as a block write.
        let entity = matches!(
            self.menu.storage,
            Storage::Entity(_) | Storage::Merchant(_) | Storage::Mount(_)
        );
        writes == self.level.plugin_writes() && !(entity && self.level.entities.acting.is_some())
            || !detached::changed(self.menu, self.level)
                && menu_still_valid(self.menu, self.level, player, in_range, in_entity_range)
    }
}

/// The stack in a container slot of an open container menu.
fn container_item<'a>(
    menu: &'a ContainerMenu,
    inv: &'a PlayerInventory,
    level: &'a Level,
    i: usize,
) -> &'a ItemStack {
    let empty = &ItemStack::EMPTY;
    if detached::independent(menu, i) {
        return menu.local.get(i).unwrap_or(empty);
    }
    if !detached::original(menu, level, i) {
        return empty;
    }
    if menu.kind == MenuKind::Lectern {
        return match menu.storage {
            Storage::Block(pos) => match level.block_entity(pos) {
                Some(BlockEntity::Lectern(l)) if i == 0 => &l.book,
                _ => empty,
            },
            Storage::Local => menu.local.get(i).unwrap_or(empty),
            _ => empty,
        };
    }
    if menu.kind == MenuKind::Beacon {
        return menu.local.get(i).unwrap_or(empty);
    }
    match menu.storage {
        Storage::Block(pos) => blocks::items(level, pos)
            .and_then(|items| items.get(i))
            .unwrap_or(empty),
        Storage::Double(a, b) => {
            let (pos, i) = if i < 27 { (a, i) } else { (b, i - 27) };
            blocks::items(level, pos)
                .and_then(|items| items.get(i))
                .unwrap_or(empty)
        }
        Storage::Player(id, ender) if level.entities.menu_slots.0 == Some((id, ender)) => {
            level.entities.menu_slots.1.get(i).unwrap_or(empty)
        }
        Storage::Player(id, ender) => level
            .entities
            .player(id)
            .and_then(|owner| {
                if ender {
                    owner.inventory.ender_chest.get(i)
                } else {
                    owner.inventory.items.get(i)
                }
            })
            .unwrap_or(empty),
        Storage::Ender(_) => inv.ender_chest.get(i).unwrap_or(empty),
        Storage::Local | Storage::Merchant(_) => menu.local.get(i).unwrap_or(empty),
        Storage::Mount(id) => super::mount::mount_item_in(level, id, i),
        Storage::Entity(id) => level
            .entities
            .container_items(id)
            .and_then(|items| items.get(i))
            .unwrap_or(empty),
    }
}

impl ContainerView<'_> {
    fn container_item_mut(&mut self, i: usize) -> Option<&mut ItemStack> {
        if detached::independent(self.menu, i) {
            return self.menu.local.get_mut(i);
        }
        if !detached::original(self.menu, self.level, i) {
            return None;
        }
        if self.menu.kind == MenuKind::Lectern {
            return None;
        }
        if self.menu.kind == MenuKind::Beacon {
            return self.menu.local.get_mut(i);
        }
        match self.menu.storage {
            Storage::Block(pos) => blocks::items_mut(self.level, pos)?.get_mut(i),
            Storage::Double(a, b) => {
                let (pos, i) = if i < 27 { (a, i) } else { (b, i - 27) };
                blocks::items_mut(self.level, pos)?.get_mut(i)
            }
            Storage::Player(id, ender) if self.level.entities.menu_slots.0 == Some((id, ender)) => {
                self.level.entities.menu_slots.1.get_mut(i)
            }
            Storage::Player(id, ender) => {
                let inv = &mut self.level.entities.player_mut(id)?.inventory;
                if ender {
                    inv.ender_chest.get_mut(i)
                } else {
                    inv.items.get_mut(i)
                }
            }
            Storage::Ender(_) => self.inv.ender_chest.get_mut(i),
            Storage::Local | Storage::Merchant(_) => self.menu.local.get_mut(i),
            Storage::Entity(id) => self.level.entities.container_items_mut(id)?.get_mut(i),
            Storage::Mount(id) => self.mount_item_mut(id, i),
        }
    }

    /// `slotChangedCraftingGrid` of the crafting table.
    fn craft_changed(&mut self, data: Option<&hybrid_gamedata::GameData>) {
        let result = data.map_or(ItemStack::EMPTY, |d| {
            let grid = self.menu.local.get(1..10).unwrap_or_default();
            let input = CraftingInput::of(3, 3, grid);
            d.recipes
                .crafting_for_in(&input, &|m| {
                    crate::map::info(self.level, m).map(|i| i.scale)
                })
                .map(|r| d.recipes.assemble(data, r, &input))
                .unwrap_or_default()
        });
        if let Some(slot) = self.menu.local.get_mut(0) {
            *slot = result.clone();
        }
        let result = self.craft_prepare(data, result);
        self.menu.state.set_remote(0, &result);
        self.menu.result_updates.push(result);
    }

    /// Bukkit's `PrepareItemCraftEvent` (`CRAFT_PREPARE`) of the result just computed, at once
    /// like `slotChangedCraftingGrid` fires it: also between the crafts of a quick move, so a
    /// result plugins deny is not taken again. The handlers get the menu lent and read the grid
    /// as it is now. The result as they leave it.
    fn craft_prepare(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        result: ItemStack,
    ) -> ItemStack {
        if self.menu.plugin || self.menu.preparing {
            return result;
        }
        let Some(hooks) = self.level.hooks_for(crate::hooks::EventKind::CraftPrepare) else {
            return result;
        };
        self.menu.preparing = true;
        let new = super::craft_prepare_event_lent(
            game_data,
            &*hooks,
            self.menu.player,
            self,
            0,
            |view| {
                let menu = &*view.menu;
                (
                    menu.local.first().unwrap_or(&ItemStack::EMPTY),
                    (menu.local.get(1..10).unwrap_or_default(), 3, 3),
                )
            },
        );
        self.menu.preparing = false;
        let slot = self.menu.local.get_mut(0);
        match (new, slot) {
            (Some(new), Some(slot)) => {
                *slot = new.clone();
                new
            }
            // Unchanged, or a handler changed the grid (its result was computed then).
            (None, Some(slot)) => slot.clone(),
            (new, None) => new.unwrap_or(result),
        }
    }

    fn can_smelt(&self, data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> bool {
        let MenuKind::Furnace(kind) = self.menu.kind else {
            return false;
        };
        data.is_some_and(|d| d.recipes.is_cooking_input(kind, stack))
    }

    fn is_fuel(&self, data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> bool {
        let MenuKind::Furnace(kind) = self.menu.kind else {
            return false;
        };
        let fast = matches!(kind, CookingKind::Blasting | CookingKind::Smoking);
        data.is_some_and(|d| d.recipes.fuel(stack, fast).is_some())
    }

    /// Sends the crafting results computed during a click.
    pub fn flush_result_updates(&mut self, sink: &dyn PacketSink) {
        if self.menu.kind == MenuKind::Merchant {
            self.flush_merchant(sink);
        }
        for item in std::mem::take(&mut self.menu.result_updates) {
            let state_id = self.menu.state.next_state_id();
            sink.send(
                &hybrid_protocol::packets::play::clientbound::ContainerSetSlot {
                    container_id: self.menu.state.container_id,
                    state_id,
                    slot: 0,
                    item,
                },
            );
        }
    }
}

impl ContainerView<'_> {
    /// `BeaconMenu.updateEffects`: new powers paid with the payment slot's item.
    pub fn update_beacon(&mut self, primary: Option<i32>, secondary: Option<i32>) -> bool {
        if self.menu.kind == MenuKind::Beacon && self.menu.storage == Storage::Local {
            use crate::block::beacon;
            use hybrid_item::effect::MobEffect;
            let (primary, secondary) = (
                primary.and_then(MobEffect::from_id),
                secondary.and_then(MobEffect::from_id),
            );
            let Some(payment) = self.menu.local.first_mut().filter(|s| !s.is_empty()) else {
                return false;
            };
            let [levels, first, second] = self.menu.data.as_mut_slice() else {
                return false;
            };
            if !beacon::validate_effects(primary, secondary, *levels) {
                return false;
            }
            *first = beacon::encode_effect(beacon::filter(primary));
            *second = beacon::encode_effect(beacon::filter(secondary));
            payment.shrink(1);
            return true;
        }
        let Storage::Block(pos) = self.menu.storage else {
            return false;
        };
        let Some(payment) = self.menu.local.get_mut(0) else {
            return false;
        };
        let player = self.menu.player;
        crate::block::beacon::update_effects(self.level, pos, player, payment, primary, secondary)
    }

    /// `clickMenuButton`: whether the button did something.
    pub fn button(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        id: i32,
        drops: &mut Vec<Drop>,
    ) -> bool {
        match self.menu.kind {
            MenuKind::Lectern => self.lectern_button(id, drops),
            _ => self.workstation_button(game_data, id),
        }
    }

    /// `FurnaceResultSlot.checkTakeAchievements`: `onCraftedBy` (the crafted statistic), then
    /// `awardUsedRecipesAndPopExperience`: the experience, the used recipes unlocked and
    /// `recipe_crafted` for each with the furnace's items.
    fn furnace_take(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        item: u16,
        count: i32,
    ) {
        /// The most experience a plugin may give.
        const MAX_XP: i64 = 100_000;
        if count > 0 && item != 0 {
            let stat = crate::stats::Stat::of(crate::stats::StatType::Crafted, item);
            self.inv.awards.push(Award::Stat(stat, count));
        }
        let Storage::Block(pos) = self.menu.storage else {
            return;
        };
        let (used, items) = match self.level.block_entity(pos) {
            Some(BlockEntity::Furnace(f)) => (
                f.recipes_used
                    .iter()
                    .map(|(id, _)| id.clone())
                    .collect::<Vec<_>>(),
                f.items.to_vec(),
            ),
            _ => return,
        };
        let known: Vec<String> = game_data.map_or_else(Vec::new, |d| {
            used.into_iter()
                .filter(|id| d.recipes.cooking.iter().any(|r| r.id == *id))
                .collect()
        });
        // Bukkit's `FurnaceExtractEvent`: plugins may change the (summed) experience.
        if let Some(hooks) = self
            .level
            .hooks_for(crate::hooks::EventKind::FurnaceExtract)
        {
            let mut rewards = crate::block::furnace::pop_experience(self.level, pos);
            let taken = if item == 0 || count <= 0 {
                ItemStack::EMPTY
            } else {
                ItemStack::new(item, count)
            };
            let mut ev = crate::hooks::Event {
                entity: self.menu.player,
                pos,
                state: Some(self.level.block(pos)),
                item: crate::hooks::item_snbt(&taken),
                value: rewards.iter().map(|&x| i64::from(x)).sum(),
                ..crate::hooks::Event::new(crate::hooks::EventKind::FurnaceExtract)
            };
            hooks.event(crate::hooks::HookWorld::of(self.level), &mut ev);
            rewards = vec![i32::try_from(ev.value.clamp(0, MAX_XP)).unwrap_or(0)];
            let at = self.player_pos;
            let cause = crate::output::orb_cause(xp_orb_reason::FURNACE, 0, self.menu.player);
            for xp in rewards {
                self.level.award_experience_by(at, xp, cause);
            }
        } else {
            let cause = crate::output::orb_cause(xp_orb_reason::FURNACE, 0, self.menu.player);
            let player_pos = self.player_pos;
            self.level.with_orb_cause(cause, |level| {
                crate::block::furnace::award_experience(level, pos, player_pos);
            });
        }
        if !known.is_empty() {
            self.inv.awards.push(Award::Recipes(known.clone()));
            for id in known {
                self.inv
                    .awards
                    .push(Award::Trigger(Event::RecipeCrafted(id, items.clone())));
            }
        }
    }

    /// `ResultSlot.onTake` of the crafting table.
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
        let grid: Vec<ItemStack> = self.menu.local.get(1..10).unwrap_or_default().to_vec();
        let input = CraftingInput::of(3, 3, &grid);
        let recipe = data.recipes.crafting_for_in(&input, &|m| {
            crate::map::info(self.level, m).map(|i| i.scale)
        });
        let counted = if std::mem::take(&mut self.menu.quick_crafted) {
            &ItemStack::EMPTY
        } else {
            taken
        };
        self.inv.crafted.push(crate::inventory::crafted(
            game_data,
            counted,
            recipe,
            grid.clone(),
        ));
        let remaining = data.recipes.remainders(recipe, &input);
        for y in 0..input.height {
            for x in 0..input.width {
                let slot = x + input.left + (y + input.top) * 3;
                let replacement = remaining
                    .get(x + y * input.width)
                    .cloned()
                    .unwrap_or_default();
                crate::inventory::take_ingredient(
                    game_data,
                    self,
                    1 + slot,
                    replacement,
                    ctx,
                    drops,
                );
            }
        }
    }
}

/// Whether a stack is a shulker box (`ShulkerBoxSlot` and `canFitInsideContainerItems`).
pub fn is_shulker_box(stack: &ItemStack) -> bool {
    item::item_id(stack)
        .block()
        .is_some_and(|b| b.info().kind == hybrid_data::block::BlockKind::ShulkerBoxBlock)
}

/// What opening and closing need to know about the player.
#[derive(Clone, Copy, Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts about the opening player, each read on its own"
)]
pub struct Opener {
    /// The player is a spectator (not counted as a viewer, cannot click).
    pub spectator: bool,
    /// The player has infinite materials (creative).
    pub infinite: bool,
    /// The player left: what the menu holds drops instead of going back into the inventory.
    pub disconnected: bool,
}

/// `ServerPlayer.openMenu`: closes the open menu, opens the requested one and sends it.
pub fn open(
    inv: &mut PlayerInventory,
    level: &mut Level,
    request: MenuRequest,
    who: Opener,
    drops: &mut Vec<Drop>,
    sink: &dyn PacketSink,
) {
    inv.prepared = None;
    // As plugins hear of it on Paper, the lock decides before the open menu closes, which stays
    // when the block does not open.
    if inv.container.is_some()
        && blocks_of(request.storage)[0].is_some()
        && level.hooks_for(crate::hooks::EventKind::MenuLock).is_some()
        && !prepare_with(inv, level, &request, who, 0, sink)
    {
        if who.spectator {
            spectator_cant_open(sink);
        }
        return;
    }
    open_with(inv, level, request, who, drops, sink, None);
}

/// Whether the loot of a container can be rolled for `player` now
/// ([`crate::block::chest_loot::ready`]).
pub(crate) fn loot_ready(level: &mut Level, storage: Storage, player: Option<EntityId>) -> bool {
    let mut ready = true;
    for pos in blocks_of(storage).into_iter().flatten() {
        ready &= crate::block::chest_loot::ready(level, pos, player);
    }
    ready
}

/// The block entities of `storage` ([`Level::block_entity_identity`]).
pub(crate) fn identities(level: &Level, storage: Storage) -> [Option<u32>; 2] {
    blocks_of(storage).map(|pos| pos.and_then(|pos| level.block_entity_identity(pos)))
}

/// The loot of a container that opens for `player`, `false` for a spectator, who opens none
/// that still has its loot table (`RandomizableContainerBlockEntity.canOpen`, `createMenu` of
/// container minecarts and chest boats).
fn unpack_loot(
    level: &mut Level,
    storage: Storage,
    player: Option<EntityId>,
    spectator: bool,
    sink: &dyn PacketSink,
) -> bool {
    use crate::block::chest_loot;
    let blocks = blocks_of(storage);
    if spectator
        && (blocks
            .iter()
            .flatten()
            .any(|&p| chest_loot::has_loot(level, p))
            || matches!(storage, Storage::Entity(id) if chest_loot::entity_has_loot(level, id)))
    {
        spectator_cant_open(sink);
        return false;
    }
    for p in blocks.into_iter().flatten() {
        chest_loot::unpack(level, p, player);
    }
    if let Storage::Entity(id) = storage {
        chest_loot::unpack_entity(level, id, player);
    }
    true
}

fn initial_slots(kind: MenuKind) -> Vec<ItemStack> {
    match kind {
        MenuKind::Crafting
        | MenuKind::Stonecutter
        | MenuKind::Anvil
        | MenuKind::Grindstone
        | MenuKind::Smithing
        | MenuKind::Enchantment
        | MenuKind::Loom
        | MenuKind::CartographyTable => vec![ItemStack::EMPTY; kind.container_slots()],
        MenuKind::Crafter | MenuKind::Beacon => vec![ItemStack::EMPTY],
        MenuKind::Merchant => vec![ItemStack::EMPTY; 3],
        _ => Vec::new(),
    }
}

/// Bukkit's `InventoryOpenEvent` of a menu being opened.
struct OpenEvent {
    player: u128,
    title: String,
    pos: BlockPos,
    plugin: bool,
    by_block: bool,
}

impl OpenEvent {
    /// Fires it with the new menu (in `inv`) lent to the handlers: what they write into it
    /// applies at once, as on Paper's menu. Whether the menu opens (not cancelled).
    fn fire(self, inv: &mut PlayerInventory, level: &mut Level) -> bool {
        let Some(hooks) = level.hooks_for(crate::hooks::EventKind::InventoryOpen) else {
            return true;
        };
        let Some(menu) = inv.container.as_deref() else {
            return true;
        };
        let mut ev = crate::hooks::Event {
            entity: self.player,
            key: menu.kind.name().to_owned(),
            value: i64::from(menu.state.container_id),
            text: self.title,
            pos: self.pos,
            flags: u32::from(self.plugin) * crate::hooks::codes::menu_flag::PLUGIN,
            // Whether a block opened it.
            extra: i64::from(self.by_block),
            ..crate::hooks::Event::new(crate::hooks::EventKind::InventoryOpen)
        };
        let player = self.player;
        with_view(inv, level, Vec3::default(), None, None, |view| {
            hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, player, view);
        });
        !ev.cancelled
    }
}

/// The new menu of `request` with the window id `id`; `plugin_items` makes it a plugin menu
/// whose container slots are these (the menu's own) stacks.
fn built_menu(
    level: &Level,
    request: &MenuRequest,
    id: i32,
    plugin_items: Option<Vec<ItemStack>>,
) -> ContainerMenu {
    let kind = request.menu;
    let player = request
        .player
        .and_then(|id| level.entities.store.get(id))
        .map_or(0, |entity| entity.uuid());
    let slots = kind.container_slots() + 36;
    let plugin = plugin_items.is_some();
    let local = plugin_items.unwrap_or_else(|| initial_slots(kind));
    let data = match kind {
        // `DataSlot.standalone()` starts at 0; a changed input sets -1.
        MenuKind::Stonecutter | MenuKind::Loom | MenuKind::Anvil | MenuKind::Smithing => vec![0],
        MenuKind::Enchantment => vec![0, 0, 0, 0, -1, -1, -1, -1, -1, -1],
        _ if plugin => vec![0; kind.data_count()],
        _ => Vec::new(),
    };
    ContainerMenu {
        state: MenuState::new(id, slots, kind.data_count()),
        kind,
        storage: request.storage,
        pos: request.pos,
        block: request.block,
        opened_on: opened_on(level, request.storage),
        local,
        result_updates: Vec::new(),
        preparing: false,
        data,
        item_name: None,
        repair_item_count_cost: 0,
        only_renaming: false,
        anvil: AnvilFields::default(),
        last_input: ItemStack::EMPTY,
        recipes: Vec::new(),
        last_sound: 0,
        quick_crafted: false,
        crafter_grid: Vec::new(),
        crafter_seen: Vec::new(),
        may_build: true,
        merchant: super::merchant::MerchantMenu::default(),
        plugin,
        player,
        opener: request.player,
        shared: None,
        shared_version: 0,
        pending_action: None,
        fallback: None,
        session: 0,
        reachable: true,
        preview: ItemStack::EMPTY,
        remote: None,
    }
}

/// [`open`]; `plugin_items` makes it a plugin menu whose container slots are these (the
/// menu's own) stacks.
fn open_with(
    inv: &mut PlayerInventory,
    level: &mut Level,
    request: MenuRequest,
    who: Opener,
    drops: &mut Vec<Drop>,
    sink: &dyn PacketSink,
    plugin_items: Option<Vec<ItemStack>>,
) {
    let level_data = level.game_data_arc().cloned();
    if inv.container.is_some() {
        close_as(inv, level, who, drops, Some(sink), menu_flag::REPLACED);
    }
    // `nextContainerCounter` comes before `createMenu`, also for a menu that does not open.
    inv.container_counter = inv.container_counter % 100 + 1;
    let id = inv.container_counter;
    let prepared = inv.prepared.take().filter(|p| p.storage == request.storage);
    let mut menu = built_menu(level, &request, id, plugin_items);
    menu.state.hashes = std::sync::Arc::clone(&inv.menu.hashes);
    let (kind, opener) = (menu.kind, menu.opener);
    let open_event = OpenEvent {
        player: menu.player,
        title: request.title.to_json_string(),
        pos: request.pos,
        plugin: menu.plugin,
        by_block: request.block != hybrid_data::block::ids::AIR,
    };
    inv.container = Some(Box::new(menu));
    // `createMenu` of the block or entity: the lock, then the loot table.
    let unlocked = prepared.is_some() || unlock(inv, level, &request.title, who.spectator, sink);
    if !unlocked && who.spectator {
        spectator_cant_open(sink);
    }
    if !unlocked || !unpack_loot(level, request.storage, opener, who.spectator, sink) {
        inv.container.take_if(|m| m.state.container_id == id);
        return;
    }
    match prepared.and_then(|p| p.crafter) {
        Some((result, seen)) => {
            if let Some(m) = inv.container.as_deref_mut()
                && let Some(slot) = m.local.first_mut()
            {
                *slot = result;
                m.crafter_seen = seen;
            }
        }
        None => crafter_built(inv, level),
    }
    // Bukkit's `InventoryOpenEvent` on the new menu, which its handlers read and change: a
    // cancelled menu is dropped unopened.
    if !open_event.fire(inv, level) {
        inv.container.take_if(|m| m.state.container_id == id);
        return;
    }
    // A handler may have opened another menu instead.
    let Some(menu) = inv.container.take_if(|m| m.state.container_id == id) else {
        return;
    };
    // The menu's constructor counts the viewer (`container.startOpen`).
    for pos in menu.viewed().into_iter().flatten() {
        crate::hooks::acting::with_inventory(inv, level, true, |level| {
            blocks::start_open(level, pos, who.spectator, menu.opener);
        });
    }
    if let Storage::Mount(mount) = request.storage {
        // `openHorseInventory` / `openNautilusInventory`.
        let MenuKind::Mount { columns } = kind else {
            return;
        };
        let Some(entity_id) = level.entities.store.get(mount).map(|e| e.network_id().0) else {
            return;
        };
        sink.send(&MountScreenOpen {
            container_id: id,
            inventory_columns: i32::from(columns),
            entity_id,
        });
    } else if !(level.entities.acting.as_deref()).is_some_and(|a| a.survival.is_dead_or_dying()) {
        // A menu a plugin opens for a dead player stays unseen behind its death screen.
        sink.send(&OpenScreen {
            container_id: id,
            menu: kind.type_id(),
            title: request.title,
        });
    }
    inv.container = Some(menu);
    with_view(inv, level, Vec3::default(), None, None, |view| {
        if view.menu.kind == MenuKind::Crafter {
            view.crafter_changed(level_data.as_deref());
        }
        super::send_all(view, sink);
        // `openTradingScreen`: the offers follow the screen (none when there are none).
        if let Storage::Merchant(id) = view.menu.storage
            && let Some(packet) = crate::mob::fam::village::merchant::offers_packet(
                view.level,
                id,
                view.menu.state.container_id,
            )
            && !packet.offers.is_empty()
        {
            sink.send(&packet);
        }
    });
}

/// Opens the menus players asked for at entities (`ServerPlayer.openMenu`), with the
/// entities back in the level; what the closed menus give back and does not fit drops at the
/// player.
pub fn open_requests(level: &mut Level, requests: Vec<MenuRequest>) {
    if requests.is_empty() {
        return;
    }
    let mut players = level.entities.lend_players();
    let mut drops: Vec<(EntityId, Drop)> = Vec::new();
    let mut opened = Vec::new();
    for request in requests {
        let Some(player) = request.player else {
            continue;
        };
        let Some(row) = level.entities.player_row(player) else {
            continue;
        };
        let Some(p) = players.get_mut(row) else {
            continue;
        };
        let who = Opener {
            spectator: p.game_mode == hybrid_config::GameMode::Spectator,
            infinite: p.game_mode == hybrid_config::GameMode::Creative,
            disconnected: false,
        };
        let sink = std::sync::Arc::clone(&p.connection.sink);
        let mut out = Vec::new();
        p.acting(level, player, |p, level| {
            open(
                &mut p.inventory,
                level,
                request,
                who,
                &mut out,
                sink.as_ref(),
            );
        });
        drops.extend(out.into_iter().map(|d| (player, d)));
        opened.push(player);
    }
    level.entities.restore_players(players);
    // The menu's slots reach the inventory's listener as it opens.
    if level
        .entities
        .hooks_for(crate::hooks::EventKind::InventorySlotChange)
        .is_some()
    {
        for player in opened {
            Game::check_inventory_in(level, player);
        }
    }
    for (player, drop) in drops {
        Game::drop_in_level(level, player, drop);
    }
}

/// Runs `f` on a player of the level with its inventory, how it opens menus, its position and
/// its packet sink; what `f` drops spawns at the player afterwards (as [`open_requests`]).
/// `None` when the player is not in the level.
fn with_player<R>(
    level: &mut Level,
    player: EntityId,
    f: impl FnOnce(&mut PlayerInventory, &mut Level, Opener, Vec3, &mut Vec<Drop>, &dyn PacketSink) -> R,
) -> Option<R> {
    let target = open_container(level, player).map(|m| m.storage);
    with_player_target(level, player, target, f)
}
fn with_player_target<R>(
    level: &mut Level,
    player: EntityId,
    target: Option<Storage>,
    f: impl FnOnce(&mut PlayerInventory, &mut Level, Opener, Vec3, &mut Vec<Drop>, &dyn PacketSink) -> R,
) -> Option<R> {
    let row = level.entities.player_row(player)?;
    let pos = level.entities.store.get(player).map(|e| e.pos())?;
    let mut players = level.entities.lend_players();
    let mut drops = Vec::new();
    let result = plugin::with_owner(level, &mut players, row, target, |p, level| {
        let who = Opener {
            spectator: p.game_mode == hybrid_config::GameMode::Spectator,
            infinite: p.game_mode == hybrid_config::GameMode::Creative,
            disconnected: false,
        };
        let sink = std::sync::Arc::clone(&p.connection.sink);
        p.acting(level, player, |p, level| {
            f(&mut p.inventory, level, who, pos, &mut drops, sink.as_ref())
        })
    });
    level.entities.restore_players(players);
    for drop in drops {
        Game::drop_in_level(level, player, drop);
    }
    result
}

/// `containerMenu.broadcastChanges()` of `ServerPlayer.tick`, at the player's place in the
/// entity walk: the slots of the open menu's container. Its inventory slots, carried stack
/// and data slots follow in the tick's late broadcast ([`broadcast_rest`]), after the
/// inventory triggers; what entities later in the walk or block entities change in the
/// container goes out with the next tick's walk, as in Vanilla.
pub fn broadcast_container_slots(level: &mut Level, player: EntityId) {
    let Some(row) = level.entities.player_row(player) else {
        return;
    };
    let Some(pos) = level.entities.store.get(player).map(|e| e.pos()) else {
        return;
    };
    let mut players = level.entities.lend_players();
    plugin::with_menu_owner(level, &mut players, row, |p, level| {
        let sink = std::sync::Arc::clone(&p.connection.sink);
        let (xp, random) = (&mut p.survival.xp, &mut p.survival.random);
        with_view(
            &mut p.inventory,
            level,
            pos,
            Some(xp),
            Some(random),
            |view| {
                let kind = view.menu.kind;
                super::broadcast_slot_changes(view, sink.as_ref(), |slot| {
                    shows_container(kind, slot)
                });
            },
        );
    });
    level.entities.restore_players(players);
}

/// The rest of `broadcastChanges` after [`broadcast_container_slots`]: the inventory slots of
/// the open menu, its carried stack and its data slots.
pub fn broadcast_rest(view: &mut ContainerView<'_>, sink: &dyn PacketSink) {
    let kind = view.menu.kind;
    super::broadcast_changes_of(view, sink, |slot| !shows_container(kind, slot));
}

/// Whether menu slot `slot` of a `kind` menu shows its container, not the player's inventory.
fn shows_container(kind: MenuKind, slot: usize) -> bool {
    let n = kind.container_slots();
    slot < n || (kind == MenuKind::Crafter && slot == n + 36)
}

/// Runs `f` on the open container menu with the player's inventory and the level.
pub fn with_view<R>(
    inv: &mut PlayerInventory,
    level: &mut Level,
    player_pos: Vec3,
    xp: Option<&mut crate::state::survival::player::Experience>,
    random: Option<&mut hybrid_base::random::LegacyRandom>,
    f: impl FnOnce(&mut ContainerView<'_>) -> R,
) -> Option<R> {
    let mut menu = inv.container.take()?;
    if menu.remote.is_some() {
        inv.container = Some(menu);
        return None;
    }
    detached::refresh(&mut menu, level);
    plugin::pull(&mut menu);
    let result = {
        let mut view = ContainerView {
            menu: &mut menu,
            inv,
            level,
            player_pos,
            xp,
            random,
            acting: false,
        };
        f(&mut view)
    };
    inv.container = Some(menu);
    Some(result)
}

/// `closeContainer` (`sink` given: the server closes it and tells the client) and
/// `doCloseContainer` (the client closed it): `removed` runs, the inventory menu takes over
/// what the client knows of the inventory slots.
pub fn close(
    inv: &mut PlayerInventory,
    level: &mut Level,
    who: Opener,
    drops: &mut Vec<Drop>,
    sink: Option<&dyn PacketSink>,
) {
    let why = match sink {
        _ if who.disconnected => menu_flag::PLAYER_LEFT,
        None => menu_flag::CLIENT,
        Some(_) => 0,
    };
    close_as(inv, level, who, drops, sink, why);
}

/// [`close`] for the reason `why`, bits of [`crate::hooks::codes::menu_flag`] its event has.
pub fn close_as(
    inv: &mut PlayerInventory,
    level: &mut Level,
    mut who: Opener,
    drops: &mut Vec<Drop>,
    sink: Option<&dyn PacketSink>,
    why: u32,
) {
    let Some(mut menu) = inv.container.take() else {
        return;
    };
    if !matches!(
        menu.pending_action,
        Some(crate::state::menu::container::PendingAction::Closing)
    ) && let Some(hooks) = level.hooks_for(crate::hooks::EventKind::InventoryClose)
    {
        let mut ev = menu_event(&menu, crate::hooks::EventKind::InventoryClose);
        ev.pos = menu.pos;
        ev.flags |= why;
        if menu.remote.is_none() {
            detached::refresh(&mut menu, level);
        }
        plugin::pull(&mut menu);
        let player = menu.player;
        let mut view = ContainerView {
            menu: &mut menu,
            inv,
            level,
            player_pos: Vec3::default(),
            xp: None,
            random: None,
            acting: false,
        };
        hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, player, &mut view);
        // `hasInfiniteMaterials` of what goes back is read live.
        if let Some(acting) = level.entities.acting.as_deref() {
            who.infinite = acting.game_mode() == hybrid_config::GameMode::Creative;
        }
    }
    if let Some(sink) = sink {
        sink.send(&ContainerCloseClientbound {
            container_id: menu.state.container_id,
        });
    }
    // `AbstractContainerMenu.removed`: the carried stack goes back.
    let carried = std::mem::take(&mut menu.state.carried);
    give_back(inv, carried, who, drops);
    // `ChestMenu.removed` etc.: one viewer less.
    for pos in menu.viewed().into_iter().flatten() {
        if detached::can_stop(&menu, level, pos) {
            crate::hooks::acting::with_inventory(inv, level, true, |level| {
                blocks::stop_open(level, pos, who.spectator, menu.opener);
            });
        }
    }
    // `stopOpen` of a chest minecart or chest boat (hopper minecarts have none); a vehicle
    // that is gone is heard where its menu was opened.
    if let Storage::Entity(id) = menu.storage
        && matches!(menu.kind, MenuKind::Generic { .. })
        && !who.spectator
    {
        let at = level.entities.store.get(id).map(|e| e.pos());
        level.game_event(
            crate::game_events::events().container_close,
            at.unwrap_or_else(|| crate::game_events::center(menu.pos)),
            crate::level::game_event::GameEventContext::of(menu.opener),
        );
    }
    // `CraftingMenu.removed`: the grid goes back; workstations give their inputs back.
    if menu.kind == MenuKind::Crafting {
        for stack in menu.local.drain(..).skip(1) {
            give_back(inv, stack, who, drops);
        }
    }
    let inputs = super::workstation::result_slot(menu.kind)
        .or((menu.kind == MenuKind::Enchantment).then_some(2));
    if let Some(result) = inputs {
        let inputs: Vec<ItemStack> = menu.local.drain(..).take(result).collect();
        for stack in inputs {
            give_back(inv, stack, who, drops);
        }
    }
    // `MerchantMenu.removed`: the merchant stops trading, the payment goes back (drops when
    // the player left).
    if menu.kind == MenuKind::Merchant {
        super::merchant::removed(level, menu.storage, menu.opener);
        for stack in menu.local.drain(..).take(2) {
            give_back(inv, stack, who, drops);
        }
    }
    // `BeaconMenu.removed`: the payment drops.
    if menu.kind == MenuKind::Beacon {
        for stack in menu.local.drain(..) {
            if !stack.is_empty() {
                drops.push(Drop {
                    stack,
                    thrown: false,
                });
            }
        }
    }
    // `inventoryMenu.transferState(containerMenu)`.
    let n = menu.kind.container_slots();
    inv.menu.transfer_from(&menu.state, |slot| {
        let index = match slot {
            9..=35 => slot,
            36..=44 => slot - 36,
            _ => return None,
        };
        match index {
            0..=8 => Some(n + 27 + index),
            _ => Some(n + index - 9),
        }
    });
}

/// Only items returned or dropped on close. A result preview and the contents
/// of the backing container never belong to the player's recovery record.
pub fn save_menu_items(inv: &PlayerInventory, out: &mut hybrid_nbt::Compound) {
    use hybrid_nbt::{List, Tag};
    let mut list = List::new();
    let mut add = |stack: &ItemStack| {
        if !stack.is_empty() {
            list.0
                .push(Tag::Compound(crate::inventory::stack_to_nbt(stack)));
        }
    };
    add(inv.carried());
    inv.craft.iter().for_each(&mut add);
    if let Some(menu) = inv.container.as_ref() {
        let inputs = match menu.kind {
            MenuKind::Crafting => menu.local.get(1..),
            MenuKind::Enchantment | MenuKind::Merchant => menu.local.get(..2),
            MenuKind::Beacon => Some(menu.local.as_slice()),
            kind => super::workstation::result_slot(kind).and_then(|n| menu.local.get(..n)),
        };
        if let Some(inputs) = inputs {
            inputs.iter().for_each(add);
        }
    }
    if !list.0.is_empty() {
        out.insert("hybrid:menu_items", list);
    }
}

/// An event of `kind` about an open menu: `entity` the player, `key` the menu type, `value`
/// the container id, `flags` [`crate::hooks::codes::menu_flag::PLUGIN`] for plugin menus.
pub fn menu_event(menu: &ContainerMenu, kind: crate::hooks::EventKind) -> crate::hooks::Event {
    crate::hooks::Event {
        entity: menu.player,
        key: menu.kind.name().to_owned(),
        value: i64::from(menu.state.container_id),
        pos: menu.pos,
        flags: u32::from(menu.plugin) * crate::hooks::codes::menu_flag::PLUGIN,
        extra: i64::from(menu.block != hybrid_data::block::ids::AIR),
        ..crate::hooks::Event::new(kind)
    }
}

/// `dropOrPlaceInInventory`.
fn give_back(inv: &mut PlayerInventory, stack: ItemStack, who: Opener, drops: &mut Vec<Drop>) {
    if stack.is_empty() {
        return;
    }
    if who.disconnected {
        drops.push(Drop {
            stack,
            thrown: false,
        });
    } else {
        inv.place_back(stack, who.infinite, drops);
    }
}

/// The identities of the block entities a menu on `storage` is opened on.
fn opened_on(level: &Level, storage: Storage) -> [Option<u32>; 2] {
    match storage {
        Storage::Block(p) | Storage::Ender(p) => [level.block_entity_identity(p), None],
        Storage::Double(a, b) => [
            level.block_entity_identity(a),
            level.block_entity_identity(b),
        ],
        _ => [None, None],
    }
}

/// `stillValid`: the block is still there and the player close enough
/// (`isWithinBlockInteractionRange(pos, 4)`); a container entity is still there and the
/// player close enough to its box (`isWithinEntityInteractionRange(box, 4)`).
pub fn still_valid(
    inv: &PlayerInventory,
    level: &Level,
    player: Option<hybrid_world::entity::EntityId>,
    in_range: &dyn Fn(BlockPos) -> bool,
    in_entity_range: &dyn Fn(&hybrid_base::Aabb) -> bool,
) -> bool {
    inv.container
        .as_ref()
        .is_none_or(|menu| menu_still_valid(menu, level, player, in_range, in_entity_range))
}

/// [`still_valid`] of an open container menu (one taken out of the inventory, as a
/// [`ContainerView`] holds it).
pub fn menu_still_valid(
    menu: &ContainerMenu,
    level: &Level,
    player: Option<hybrid_world::entity::EntityId>,
    in_range: &dyn Fn(BlockPos) -> bool,
    in_entity_range: &dyn Fn(&hybrid_base::Aabb) -> bool,
) -> bool {
    // A plugin menu belongs to no block or entity: it stays until closed.
    if menu.plugin {
        return true;
    }
    if detached::permitted(menu) {
        return true;
    }
    let in_range = |pos| !menu.reachable || in_range(pos);
    let in_entity_range = |bounds: &hybrid_base::Aabb| !menu.reachable || in_entity_range(bounds);
    // `getBlockEntity(pos) == this`: still the block entity it was opened on.
    let same = |pos: BlockPos, half: usize| {
        let id = level.block_entity_identity(pos);
        id.is_some() && id == menu.opened_on[half]
    };
    let block_ok = |pos: BlockPos, half: usize| -> bool {
        match level.block_entity(pos) {
            Some(
                BlockEntity::Container(_)
                | BlockEntity::Hopper(_)
                | BlockEntity::Furnace(_)
                | BlockEntity::BrewingStand(_)
                | BlockEntity::Crafter(_),
            ) => same(pos, half) && in_range(pos),
            // `BeaconMenu.stillValid`: any beacon block there.
            Some(BlockEntity::Beacon(_)) => (menu.session == 0 || same(pos, 0)) && in_range(pos),
            // `bookAccess.stillValid`: the same lectern still has its book.
            Some(BlockEntity::Lectern(l)) => same(pos, half) && !l.book.is_empty() && in_range(pos),
            _ => false,
        }
    };
    match menu.storage {
        Storage::Player(id, _) => level.entities.player_row(id).is_some(),
        Storage::Block(pos) => block_ok(pos, 0),
        Storage::Double(a, b) => block_ok(a, 0) && block_ok(b, 1),
        Storage::Ender(pos) => {
            same(pos, 0)
                && matches!(
                    level.block_entity(pos),
                    Some(BlockEntity::EnderChest { .. })
                )
                && in_range(pos)
        }
        Storage::Local => {
            if menu.session != 0 && !menu.reachable {
                return true;
            }
            let block = level.block(menu.pos).block();
            // `AnvilMenu.isValidBlock`: any block of `#anvil`.
            let fits = if menu.kind == MenuKind::Anvil {
                super::workstation::is_anvil_block(level.game_data(), level.block(menu.pos))
            } else {
                block == menu.block
            };
            fits && in_range(menu.pos)
        }
        Storage::Entity(id) => {
            level.entities.container_items(id).is_some()
                && level
                    .entities
                    .store
                    .get(id)
                    .is_some_and(|e| in_entity_range(&e.aabb()))
        }
        // `AbstractMountInventoryMenu.stillValid`: the mount's inventory is the one the menu
        // shows (no chest equipped or removed since), it is alive and close enough.
        Storage::Mount(id) => {
            let MenuKind::Mount { columns } = menu.kind else {
                return false;
            };
            level
                .entities
                .mob(id)
                .is_some_and(|m| m.is_alive() && super::mount::columns(m) == columns)
                && level
                    .entities
                    .store
                    .get(id)
                    .is_some_and(|e| in_entity_range(&e.aabb()))
        }
        // `AbstractVillager.stillValid`: the merchant still trades with the player, is alive
        // and close enough.
        Storage::Merchant(id) => {
            crate::mob::fam::village::merchant::still_trading(level, id, player)
                && level
                    .entities
                    .store
                    .get(id)
                    .is_some_and(|e| in_entity_range(&e.aabb()))
        }
    }
}
