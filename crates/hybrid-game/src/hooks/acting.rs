//! The acting player's inventory next to its living data in the level, and the menus lent with
//! both.

use crate::state::Level;
use crate::state::inventory::PlayerInventory;

/// Runs `f`, whose events do not lend the inventory themselves, with the acting player's
/// inventory in the level next to its living data (without that: `f` alone). `menu_out`: the
/// caller holds the open menu.
pub(crate) fn with_inventory<R>(
    inventory: &mut PlayerInventory,
    level: &mut Level,
    menu_out: bool,
    f: impl FnOnce(&mut Level) -> R,
) -> R {
    let lent = lend_inventory(inventory, level, menu_out);
    let result = f(level);
    if lent {
        return_inventory(inventory, level);
    }
    result
}

/// Moves the acting player's inventory next to its living data in the level; `false` when that
/// is not there. [`return_inventory`] moves it back.
pub(crate) fn lend_inventory(
    inventory: &mut PlayerInventory,
    level: &mut Level,
    menu_out: bool,
) -> bool {
    match level.entities.acting.as_deref_mut() {
        Some(acting) if acting.inventory.is_none() => {
            acting.inventory = Some(std::mem::take(inventory));
            acting.menu_out = menu_out;
            true
        }
        _ => false,
    }
}

/// Moves the inventory back after [`lend_inventory`] answered `true`.
pub(crate) fn return_inventory(inventory: &mut PlayerInventory, level: &mut Level) {
    let acting = level.entities.acting.as_deref_mut();
    if let Some(back) = acting.and_then(|a| a.inventory.take()) {
        *inventory = back;
    }
}

/// A menu lent with its level and its player's inventory: with the living data in the level
/// ([`crate::state::Entities`]) its handlers may change the player.
pub trait ActingMenu {
    /// Whether [`Self::world`]'s inventory misses this menu while it is lent.
    const MENU_OUT: bool;
    /// The player's level.
    fn world(&self) -> (&Level, &PlayerInventory);
    /// The player's level and inventory.
    fn world_mut(&mut self) -> (&mut Level, &mut PlayerInventory);
}
