//! The data slots of container menus (`ContainerData`) as plugins read and change them, and the
//! anvil fields plugins set (Bukkit's `InventoryView` subtypes such as `AnvilView`).

use hybrid_block::PosExt;
use hybrid_world::entity::EntityId;

use super::{ContainerMenu, MenuKind, Storage, with_player};
use crate::block::beacon;
use crate::level::{BlockEntity, Level};
use hybrid_item::effect::MobEffect;

/// The level cost from which an anvil gives no result outside creative mode (`AnvilMenu`'s
/// "too expensive" limit).
pub const DEFAULT_MAXIMUM_REPAIR_COST: i32 = 40;

/// The block entity a block-backed menu shows.
fn block_entity<'a>(menu: &ContainerMenu, level: &'a Level) -> Option<&'a BlockEntity> {
    match menu.storage {
        Storage::Block(pos) => level.block_entity(pos),
        _ => None,
    }
}

/// `ContainerData.get` of a menu: block-backed menus read their block entity, the others their
/// own data slots.
pub(super) fn data(menu: &ContainerMenu, level: &Level, index: usize) -> i32 {
    if super::detached::changed(menu, level) || menu.plugin && menu.storage == Storage::Local {
        return menu.data.get(index).copied().unwrap_or_default();
    }
    let be = || block_entity(menu, level);
    match menu.kind {
        MenuKind::Furnace(_) => match be() {
            Some(BlockEntity::Furnace(f)) => f.data(index),
            _ => 0,
        },
        MenuKind::BrewingStand => match be() {
            Some(BlockEntity::BrewingStand(b)) => b.data(index),
            _ => 0,
        },
        MenuKind::Crafter => match be() {
            Some(BlockEntity::Crafter(c)) => c.data(index),
            _ => 0,
        },
        MenuKind::Lectern => match be() {
            Some(BlockEntity::Lectern(l)) if index == 0 => l.page,
            _ => 0,
        },
        MenuKind::Beacon => match be() {
            Some(BlockEntity::Beacon(b)) => b.data(index),
            _ => 0,
        },
        // The chest's menu shows the jukebox below it.
        MenuKind::Jukebox => match menu.storage {
            Storage::Block(pos) => match level.block_entity(pos.below()) {
                Some(BlockEntity::Jukebox(j)) if index == 0 => j.playlist_data(),
                _ => 0,
            },
            _ => menu.data.get(index).copied().unwrap_or(0),
        },
        _ => menu.data.get(index).copied().unwrap_or(0),
    }
}

/// `BeaconMenu.decodeEffect`: registry id + 1, 0 for none.
fn decode_effect(value: i32) -> Option<MobEffect> {
    u8::try_from(value - 1).ok().map(MobEffect)
}

/// `ContainerData.set` of a menu; false when the menu has no such data slot.
fn set_data(menu: &mut ContainerMenu, level: &mut Level, index: usize, value: i32) -> bool {
    if index >= menu.kind.data_count() {
        return false;
    }
    if menu.plugin
        && menu.storage == Storage::Local
        && let Some(slot) = menu.data.get_mut(index)
    {
        *slot = value;
        return true;
    }
    let pos = match menu.storage {
        Storage::Block(pos) => Some(pos),
        _ => None,
    };
    match menu.kind {
        MenuKind::Lectern => {
            if let Some(pos) = pos {
                crate::block::lectern::set_page(level, pos, value);
            }
        }
        MenuKind::Jukebox => {
            if let Some(BlockEntity::Jukebox(j)) =
                pos.and_then(|p| level.block_entity_mut(p.below()))
            {
                j.playlist_position = Some(value);
            }
        }
        MenuKind::Furnace(_) | MenuKind::BrewingStand | MenuKind::Crafter | MenuKind::Beacon => {
            match pos.and_then(|p| level.block_entity_mut(p)) {
                Some(BlockEntity::Furnace(f)) => match index {
                    0 => f.lit_time_remaining = value,
                    1 => f.lit_total_time = value,
                    2 => f.cooking_timer = value,
                    _ => f.cooking_total_time = value,
                },
                // Slot 2 is the recipe's brew time (`BrewingStandView.setRecipeBrewTime`).
                Some(BlockEntity::BrewingStand(b)) => match index {
                    0 => b.brew_time = value,
                    1 => b.fuel = value,
                    2 => b.total_brew_time = value,
                    _ => {}
                },
                Some(BlockEntity::Crafter(c)) => {
                    if let Some(d) = c.disabled.get_mut(index) {
                        *d = value == 1;
                    } else {
                        c.triggered = value == 1;
                    }
                }
                Some(BlockEntity::Beacon(b)) => match index {
                    0 => b.levels = value,
                    1 => b.primary = beacon::filter(decode_effect(value)),
                    _ => b.secondary = beacon::filter(decode_effect(value)),
                },
                _ => {}
            }
        }
        _ => {
            if let Some(d) = menu.data.get_mut(index) {
                *d = value;
            }
        }
    }
    true
}

/// The player's open container menu.
pub fn open_container(level: &Level, player: EntityId) -> Option<&ContainerMenu> {
    level
        .entities
        .player(player)?
        .inventory
        .container
        .as_deref()
}

/// A data slot of the player's open container menu; `None` without one or without that slot.
pub fn open_menu_data(level: &Level, player: EntityId, index: usize) -> Option<i32> {
    let menu = open_container(level, player)?;
    (index < menu.kind.data_count()).then(|| data(menu, level, index))
}

/// Changes a data slot of the player's open container menu (the per-tick broadcast sends it).
/// `None` without an open menu, `Some(false)` without that slot.
pub fn set_open_menu_data(
    level: &mut Level,
    player: EntityId,
    index: usize,
    value: i32,
) -> Option<bool> {
    with_player(level, player, |inv, level, _, _, _, _| {
        let mut menu = inv.container.take()?;
        if menu.remote.is_none() {
            super::detached::refresh(&mut menu, level);
        }
        let set = set_data(&mut menu, level, index, value);
        inv.container = Some(menu);
        Some(set)
    })
    .flatten()
}

pub use crate::state::menu::container::data::AnvilFields;

impl Default for AnvilFields {
    fn default() -> Self {
        Self {
            repair_item_count_cost: 0,
            maximum_repair_cost: DEFAULT_MAXIMUM_REPAIR_COST,
            bypass_enchantment_level_restriction: false,
        }
    }
}

/// The player's open anvil menu.
fn open_anvil(level: &Level, player: EntityId) -> Option<&ContainerMenu> {
    open_container(level, player).filter(|m| m.kind == MenuKind::Anvil)
}

/// The name typed into the player's open anvil menu (`None` without an anvil menu).
pub fn anvil_text(level: &Level, player: EntityId) -> Option<String> {
    open_anvil(level, player).map(|m| m.item_name.clone().unwrap_or_default())
}

/// The anvil fields of the player's open anvil menu.
pub fn anvil_fields(level: &Level, player: EntityId) -> Option<AnvilFields> {
    open_anvil(level, player).map(|m| AnvilFields {
        repair_item_count_cost: m.repair_item_count_cost,
        ..m.anvil
    })
}

/// Changes the anvil fields of the player's open anvil menu; `None` without one.
pub fn set_anvil_fields(level: &mut Level, player: EntityId, fields: AnvilFields) -> Option<()> {
    with_player(level, player, |inv, _, _, _, _, _| {
        let menu = inv
            .container
            .as_deref_mut()
            .filter(|m| m.kind == MenuKind::Anvil)?;
        menu.repair_item_count_cost = fields.repair_item_count_cost;
        menu.anvil = fields;
        Some(())
    })
    .flatten()
}

/// The merchant mob of the player's open merchant menu (`None` inside: a plugin's merchant)
/// and the offer the player picked (`selectionHint`, -1 for none); `None` without an open
/// merchant menu.
pub fn merchant_menu(level: &Level, player: EntityId) -> Option<(Option<EntityId>, i32)> {
    let menu = open_container(level, player).filter(|m| m.kind == MenuKind::Merchant)?;
    let entity = match menu.storage {
        Storage::Merchant(id) => Some(id),
        _ => None,
    };
    let hint = menu.merchant.selection_hint;
    Some((entity, if hint < 0 { -1 } else { hint }))
}

/// The id of the recipe the result of the player's open crafting table, smithing table or
/// stonecutter comes from (`ResultContainer.getRecipeUsed`); `None` without one.
pub fn menu_recipe(level: &Level, player: EntityId) -> Option<String> {
    let menu = open_container(level, player)?;
    let d = level.game_data()?;
    let local = |i: usize| menu.local.get(i).cloned().unwrap_or_default();
    match menu.kind {
        MenuKind::Crafting => {
            let grid = menu.local.get(1..10)?;
            let input = crate::recipe::CraftingInput::of(3, 3, grid);
            let index = d.recipes.crafting_for(&input)?;
            d.recipes.crafting.get(index).map(|r| r.id.clone())
        }
        MenuKind::Smithing => {
            super::super::workstation::smithing_recipe(&d.recipes, &local(0), &local(1), &local(2))
        }
        MenuKind::Stonecutter => menu
            .data
            .first()
            .and_then(|&i| usize::try_from(i).ok())
            .and_then(|i| menu.recipes.get(i))
            .and_then(|&r| d.recipes.stonecutting.get(r))
            .map(|r| r.id.clone()),
        _ => None,
    }
}
