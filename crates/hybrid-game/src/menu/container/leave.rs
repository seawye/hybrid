//! How the menu of a player that leaves the server or its dead body closes.
use super::{Drop, Opener, close, give_back, with_player};
use crate::inventory::PlayerInventory;
use crate::level::Level;
use hybrid_world::entity::EntityId;

/// The open menu of a player that leaves closes before its quit event, whose handlers find it
/// closed; those of the close event read and write the player. Returns what drops of it.
pub fn close_leaving(level: &mut Level, player: EntityId) -> Vec<Drop> {
    let mut drops = Vec::new();
    with_player(level, player, |inv, level, who, _, _, _| {
        let who = Opener {
            disconnected: true,
            ..who
        };
        close(inv, level, who, &mut drops, None);
    });
    drops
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
