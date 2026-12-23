//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// Closes the open menu of a player about to leave, as [`drop_menus_on_leave`] would after the
/// quit event: Paper's close event comes first, and what its handlers change is saved.
pub(crate) fn close_menu_of_leaving(level: &mut Level, id: EntityId) {
    if hybrid_game::menu::open_container(level, id).is_some() {
        let drops = hybrid_game::menu::close_leaving(level, id);
        throw(level, id, drops);
    }
}

/// `Player.remove` for a player that leaves or a dead player that respawns: open menus close,
/// the carried stack and the crafting grid drop (`player.drop(stack, false)`).
pub(crate) fn drop_menus_on_leave(level: &mut Level, id: EntityId) {
    let Some(player) = level.entities.player_mut(id) else {
        return;
    };
    let spectator = player.unseen();
    let mut inv = std::mem::take(&mut player.inventory);
    let mut drops = Vec::new();
    hybrid_game::menu::close_on_leave(&mut inv, level, spectator, &mut drops);
    if let Some(player) = level.entities.player_mut(id) {
        player.inventory = inv;
    }
    throw(level, id, drops);
}

/// `player.drop(stack, false)` for each of `drops`.
fn throw(level: &mut Level, id: EntityId, drops: Vec<hybrid_game::inventory::Drop>) {
    for drop in drops {
        hybrid_game::player::drop_in_level(level, id, drop);
    }
}
