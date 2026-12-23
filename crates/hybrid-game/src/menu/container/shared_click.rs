//! A shared plugin menu may trade with any online player. Keep one action on the
//! open menu until the global owner can run its listeners with all inventories live.

use super::{ClickContext, ContainerView, Level, with_player, with_view};
use crate::hooks::{Event, GameHooks, HookWorld, codes};
use crate::item::ItemStack;
use crate::menu::{MenuEventInfo, MenuSlots};
use crate::state::menu::container::{PendingAction, PendingClick};
use hybrid_protocol::packets::play::serverbound::ContainerInput;

pub(crate) fn park_close(
    menu: &mut super::ContainerMenu,
    hooks: &dyn GameHooks,
    player: u128,
) -> bool {
    if !hooks.wants(crate::hooks::EventKind::InventoryClose) || !hooks.queue_menu_click(player) {
        return false;
    }
    menu.pending_action = Some(PendingAction::Close);
    true
}

pub(crate) fn park(
    view: &mut ContainerView<'_>,
    hooks: &dyn GameHooks,
    player: u128,
    slot: i16,
    button: i8,
    input: ContainerInput,
) -> bool {
    if view.menu.pending_action.is_some() {
        return true;
    }
    let info = MenuEventInfo {
        player,
        key: view.menu.kind.name(),
        flags: codes::menu_flag::PLUGIN,
        world: HookWorld::NONE,
    };
    let data = view.level.game_data_arc().cloned();
    let data = data.as_deref();
    let Some(event) = crate::slots::click_record(data, view, hooks, info, slot, button, input)
    else {
        return false;
    };
    if !hooks.queue_menu_click(player) {
        return false;
    }
    view.menu.pending_action = Some(PendingAction::Click(Box::new(PendingClick {
        event: Some(event),
        slot,
        button,
        input,
        version: view.menu.shared_version,
        cursor: view.menu.state.carried.clone(),
        items: (0..view.slot_count())
            .map(|i| view.item(i).clone())
            .collect(),
    })));
    true
}

fn valid(view: &ContainerView<'_>, click: &PendingClick) -> bool {
    view.menu.shared_version == click.version
        && view.menu.state.carried == click.cursor
        && click
            .items
            .iter()
            .enumerate()
            .all(|(i, item)| item == view.item(i))
}

fn active(level: &Level, player: u128) -> bool {
    level
        .entities
        .player_by_uuid(player)
        .and_then(|id| level.entities.player(id))
        .is_some_and(|p| {
            !p.connection.sink.is_closed()
                && p.survival.health > 0.0
                && p.game_mode != hybrid_config::GameMode::Spectator
        })
}

/// Take the event once. A replaced menu has no pending action, even after window id wrap.
pub fn take(level: &mut Level, player: u128) -> Option<Event> {
    let id = level.entities.player_by_uuid(player)?;
    let menu = level
        .entities
        .player_mut(id)?
        .inventory
        .container
        .as_mut()?;
    if matches!(menu.pending_action, Some(PendingAction::Close)) {
        menu.pending_action = Some(PendingAction::Closing);
        let mut event = super::menu_event(menu, crate::hooks::EventKind::InventoryClose);
        event.flags |= codes::menu_flag::CLIENT;
        return Some(event);
    }
    if !active(level, player) {
        return None;
    }
    with_player(level, id, |inv, level, _, pos, _, _| {
        with_view(inv, level, pos, None, None, |view| {
            let PendingAction::Click(click) = view.menu.pending_action.as_ref()? else {
                return None;
            };
            if !valid(view, click) {
                return None;
            }
            let PendingAction::Click(click) = view.menu.pending_action.as_mut()? else {
                return None;
            };
            click.event.take()
        })
        .flatten()
    })
    .flatten()
}

/// Consume the action even on rejection. As Paper, an allowed click runs on the live view
/// as its handlers left it (their writes stay, the click reads the slots live); no cached
/// stack is ever written back. `cursor` is what the handlers of a drag put on the cursor in place
/// of its rest.
pub fn finish(level: &mut Level, player: u128, allowed: bool, cursor: Option<ItemStack>) {
    let Some(id) = level.entities.player_by_uuid(player) else {
        return;
    };
    let run = allowed && active(level, player);
    with_player(level, id, |inv, level, who, pos, drops, sink| {
        if inv
            .container
            .as_ref()
            .is_some_and(|menu| matches!(menu.pending_action, Some(PendingAction::Closing)))
        {
            super::close(inv, level, who, drops, None);
            inv.broadcast_changes(sink);
            return;
        }
        with_view(inv, level, pos, None, None, |view| {
            let Some(PendingAction::Click(click)) = view.menu.pending_action.take() else {
                return;
            };
            if run && click.event.is_none() {
                let data = view.level.game_data_arc().cloned();
                if click.input == ContainerInput::QuickCraft {
                    view.menu.state.quickcraft_cursor = cursor;
                }
                super::click(
                    data.as_deref(),
                    view,
                    click.slot,
                    click.button,
                    click.input,
                    ClickContext {
                        infinite: who.infinite,
                    },
                    drops,
                );
                view.flush_result_updates(sink);
            } else if click.input == ContainerInput::QuickCraft {
                view.menu.state.reset_quickcraft();
            }
            crate::menu::send_all(view, sink);
        });
    });
}
