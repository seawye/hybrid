//! Container menus (`ChestMenu`, `DispenserMenu`, `HopperMenu`, `ShulkerBoxMenu`,
//! `CraftingMenu`, `AbstractFurnaceMenu`): opening, closing and the slots over a block's
//! container, the player's ender chest or the menu's own crafting grid.
//!
//! A block asks for a menu with a [`MenuRequest`]; [`open`] turns it into the player's
//! [`ContainerMenu`] (`ServerPlayer.openMenu`). While it is open, [`ContainerView`] gives the
//! click code ([`super::click`]) its slots: the container's first, then the main inventory
//! (27) and the hotbar (9), like `addStandardInventorySlots`.

use crate::hooks::codes::xp_orb_reason;
use hybrid_base::{BlockPos, Vec3};

mod slots;

use hybrid_protocol::packets::play::clientbound::{
    ContainerCloseClientbound, MountScreenOpen, OpenScreen,
};
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

use super::{ClickContext, MenuState};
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
    SharedContainer, SharedItems, click, close_any_for, close_for, craft_prepare_now, cursor,
    open_menu_item, open_menu_size, open_plugin, open_shared, plugin_kind, set_cursor, set_title,
    with_open_menu,
};

pub use crate::state::menu::container::{ContainerMenu, MenuRequest, Storage};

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
            && hooks.wants(
                if input
                    == hybrid_protocol::packets::play::serverbound::ContainerInput::QuickCraft
                {
                    crate::hooks::EventKind::InventoryDrag
                } else {
                    crate::hooks::EventKind::InventoryClick
                },
            );
        let allowed = super::click_event(self, hooks, info, slot, button, input);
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
        writes == self.level.plugin_writes()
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
        let new =
            super::craft_prepare_event_lent(game_data, &*hooks, self.menu.player, self, |view| {
                let menu = &*view.menu;
                (
                    menu.local.first().unwrap_or(&ItemStack::EMPTY),
                    (menu.local.get(1..10).unwrap_or_default(), 3, 3),
                )
            });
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
    open_with(inv, level, request, who, drops, sink, None);
}

/// `ServerPlayer.openMenu` without a menu for a spectator: `container.spectatorCantOpen`.
fn spectator_cant_open(sink: &dyn PacketSink) {
    use hybrid_protocol::text::{Color, NamedColor};
    sink.send(
        &hybrid_protocol::packets::play::clientbound::SystemChat {
            content: Component::translatable("container.spectatorCantOpen", Vec::new())
                .color(Color::Named(NamedColor::Red)),
            overlay: true,
        },
    );
}

/// `BaseContainerBlockEntity.sendChestLockedNotifications`: the `container.isLocked` overlay
/// and `block.chest.locked` at the block's centre (between the halves of a double chest).
fn send_chest_locked(
    level: &mut Level,
    positions: [Option<BlockPos>; 2],
    title: &Component,
    sink: &dyn PacketSink,
) {
    sink.send(
        &hybrid_protocol::packets::play::clientbound::SystemChat {
            content: Component::translatable("container.isLocked", vec![title.clone()]),
            overlay: true,
        },
    );
    let center = |p: BlockPos| {
        (
            f64::from(p.x) + 0.5,
            f64::from(p.y) + 0.5,
            f64::from(p.z) + 0.5,
        )
    };
    let Some(first) = positions[0] else {
        return;
    };
    let (mut x, y, mut z) = center(first);
    if let Some(second) = positions[1] {
        let (x2, _, z2) = center(second);
        x += (x2 - x) / 2.0;
        z += (z2 - z) / 2.0;
    }
    let sound = crate::block::sound_id("block.chest.locked");
    level.play_sound(None, x, y, z, sound, crate::output::SOUND_BLOCKS, 1.0, 1.0);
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
        close(inv, level, who, drops, Some(sink));
    }
    // `nextContainerCounter` comes before `createMenu`, also for a menu that does not open.
    inv.container_counter = inv.container_counter % 100 + 1;
    let id = inv.container_counter;
    // `RandomizableContainerBlockEntity.canOpen`: spectators cannot open containers with a
    // loot table; `createMenu` rolls the tables for the player (both halves of a chest).
    let positions = match request.storage {
        Storage::Block(p) => [Some(p), None],
        Storage::Double(a, b) => [Some(a), Some(b)],
        _ => [None, None],
    };
    if who.spectator
        && positions
            .iter()
            .flatten()
            .any(|&p| crate::block::chest_loot::has_loot(level, p))
    {
        spectator_cant_open(sink);
        return;
    }
    // `LockCode.canUnlock`: a locked block opens only with a matching main-hand item
    // (`BaseContainerBlockEntity.createMenu`, the double chest's menu provider).
    if !who.spectator {
        let key = inv.selected_item().clone();
        if positions
            .iter()
            .flatten()
            .any(|&p| !crate::block::lock::can_open(level, p, &key))
        {
            send_chest_locked(level, positions, &request.title, sink);
            return;
        }
    }
    for p in positions.into_iter().flatten() {
        crate::block::chest_loot::unpack(level, p, request.player);
    }
    // `AbstractMinecartContainer.createMenu` and `AbstractChestBoat.createMenu`: the same
    // for a chest minecart, a hopper minecart and a chest boat.
    if let Storage::Entity(id) = request.storage {
        if who.spectator && crate::block::chest_loot::entity_has_loot(level, id) {
            spectator_cant_open(sink);
            return;
        }
        crate::block::chest_loot::unpack_entity(level, id, request.player);
    }
    let kind = request.menu;
    let player = request
        .player
        .and_then(|id| level.entities.store.get(id))
        .map_or(0, |entity| entity.uuid());
    // Bukkit's `InventoryOpenEvent`: a cancelled menu stays closed.
    if let Some(hooks) = level.hooks_for(crate::hooks::EventKind::InventoryOpen) {
        let mut ev = crate::hooks::Event {
            entity: player,
            key: kind.name().to_owned(),
            value: i64::from(id),
            text: request.title.to_json_string(),
            pos: request.pos,
            flags: u32::from(plugin_items.is_some()) * crate::hooks::codes::menu_flag::PLUGIN,
            // Whether a block opened it.
            extra: i64::from(request.block != hybrid_data::block::ids::AIR),
            ..crate::hooks::Event::new(crate::hooks::EventKind::InventoryOpen)
        };
        // The opener's inventory is out of the level while its packets are handled: its
        // handlers read the main hand (`BlockLockCheckEvent.getKeyItem`) from here.
        let world = crate::hooks::HookWorld {
            player: (player != 0).then_some((player, &*inv)),
            ..crate::hooks::HookWorld::of(level)
        };
        hooks.event(world, &mut ev);
        if ev.cancelled {
            return;
        }
    }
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
    let menu = ContainerMenu {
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
    };
    // The menu's constructor counts the viewer (`container.startOpen`).
    for pos in menu.viewed().into_iter().flatten() {
        blocks::start_open(level, pos, who.spectator, menu.opener);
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
    } else {
        sink.send(&OpenScreen {
            container_id: id,
            menu: kind.type_id(),
            title: request.title,
        });
    }
    inv.container = Some(Box::new(menu));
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
    let mut drops: Vec<(Vec3, Drop)> = Vec::new();
    for request in requests {
        let Some(player) = request.player else {
            continue;
        };
        let Some(row) = level.entities.player_row(player) else {
            continue;
        };
        let pos = level
            .entities
            .store
            .get(player)
            .map_or(Vec3::default(), |e| e.pos());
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
        open(
            &mut p.inventory,
            level,
            request,
            who,
            &mut out,
            sink.as_ref(),
        );
        drops.extend(out.into_iter().map(|d| (pos, d)));
    }
    level.entities.restore_players(players);
    for (pos, drop) in drops {
        crate::block::drops::spawn_item(level, pos, drop.stack, Vec3::default(), 40, None);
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
        f(&mut p.inventory, level, who, pos, &mut drops, sink.as_ref())
    });
    level.entities.restore_players(players);
    for drop in drops {
        crate::block::drops::spawn_item(level, pos, drop.stack, Vec3::default(), 40, None);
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
        if sink.is_none() && !who.disconnected {
            ev.flags |= crate::hooks::codes::menu_flag::CLIENT;
        }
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
        };
        hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, player, &mut view);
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
            blocks::stop_open(level, pos, who.spectator, menu.opener);
        }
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

/// `Player.remove` of a player that left: the open menu closes and the inventory menu's
/// carried stack and crafting grid drop (before the player is saved).
pub fn close_on_leave(
    inv: &mut PlayerInventory,
    level: &mut Level,
    spectator: bool,
    drops: &mut Vec<Drop>,
) {
    let who = Opener {
        spectator,
        infinite: false,
        disconnected: true,
    };
    close(inv, level, who, drops, None);
    let carried = std::mem::take(&mut inv.menu.carried);
    give_back(inv, carried, who, drops);
    for i in 0..inv.craft.len() {
        let stack = inv.craft.get_mut(i).map(std::mem::take).unwrap_or_default();
        give_back(inv, stack, who, drops);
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
    let in_entity_range =
        |bounds: &hybrid_base::Aabb| !menu.reachable || in_entity_range(bounds);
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
