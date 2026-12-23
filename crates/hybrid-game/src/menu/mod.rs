//! Menus (`AbstractContainerMenu`): Vanilla's click handling, slot rules and slot
//! synchronisation, shared by the inventory menu and every container menu.
//!
//! A menu is a list of slots over some storage. [`MenuSlots`] is what a menu kind supplies:
//! where its slots live and their rules (`Slot.mayPlace`, `getMaxStackSize`, `onTake`, …) and
//! its `quickMoveStack`. [`click`] is `AbstractContainerMenu.doClick` over any menu,
//! [`broadcast_changes`] and [`send_all`] are its synchronisation with the client.

pub(crate) mod container;
pub(crate) mod merchant;
pub(crate) mod mount;
pub(crate) mod recipe_place;
pub(crate) mod station;
pub(crate) mod workstation;

pub use station::{BannerPatterns, add_layer, dye_color};

pub use crate::slots::{
    CLICKED_OUTSIDE, CONTAINER_MAX, ClickContext, CraftParts, MenuEventInfo, MenuSlots, MenuState,
    Taken, broadcast_changes, broadcast_changes_of, broadcast_full_state, broadcast_slot_changes,
    click, click_code, click_event, craft_item_event, craft_prepare_event,
    craft_prepare_event_lent, finish_quick_move, finish_quick_move_taking, is_valid_slot_index,
    move_to, receive_predictions, redstone_signal, safe_insert, safe_take, send_all, set_by_player,
    set_by_player_from, try_remove,
};

#[cfg(test)]
mod event_change_tests;
#[cfg(test)]
mod fuzz_tests;
#[cfg(test)]
mod merchant_tests;
#[cfg(test)]
mod plugin_write_tests;
#[cfg(test)]
pub(crate) mod tests;

pub use container::data::{menu_recipe, merchant_menu};
pub use container::plugin::{
    open_bound, open_entity, open_merchant, open_player_storage, own_offers, prepare_bound,
    set_own_offers, with_menu_owner,
};
pub use container::{
    AnvilFields, ContainerView, MenuKind, Opener, SharedContainer, SharedItems, Storage,
    anvil_fields, anvil_text, broadcast_container_slots, broadcast_rest, close, close_any_for,
    close_as, close_for, close_for_as, close_leaving, close_on_leave, craft_prepare_now, cursor,
    open_container, open_menu_data, open_menu_item, open_menu_size, open_plugin, open_requests,
    open_shared, plugin_kind, save_menu_items, set_anvil_fields, set_cursor, set_open_menu_data,
    set_title, still_valid, with_open_menu, with_view,
};
pub use container::{remote, shared_click};
pub use merchant::open_offers;
pub use mount::{
    chest_item as mount_chest, chest_item_mut as mount_chest_mut, request as mount_request,
};
