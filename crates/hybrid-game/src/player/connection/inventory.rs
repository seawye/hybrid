//! Inventory packets with their Bukkit events: `handleSetCreativeModeSlot`
//! (`InventoryCreativeEvent`) and `handleBundleItemSelectedPacket` (Paper's
//! `PlayerBundleItemSelectEvent`).

use hybrid_protocol::packets::play::clientbound::{ContainerSetSlot, SetCursorItem};

use super::Connection;
use crate::item::ItemStack;
use crate::menu::MenuSlots;
use crate::player::play::PlayContext;

impl Connection {
    /// `handleSetCreativeModeSlot`, then the inventory menu's `broadcastChanges`.
    pub(super) fn creative_slot(
        &mut self,
        slot: i16,
        stack: ItemStack,
        play: &mut PlayContext<'_>,
    ) {
        let sink = self.sink.as_ref();
        if !self.play.set_creative_slot(play, slot, stack)
            && let Ok(index) = usize::try_from(slot)
        {
            // A cancelled `InventoryCreativeEvent`: the client gets the slot back and an empty
            // cursor.
            let item = play.inventory.item(index).clone();
            let menu = &mut play.inventory.menu;
            sink.send(&ContainerSetSlot {
                container_id: menu.container_id,
                state_id: menu.next_state_id(),
                slot,
                item,
            });
            sink.send(&SetCursorItem {
                item: ItemStack::EMPTY,
            });
            return;
        }
        play.inventory.broadcast_changes(sink);
    }
}

/// `AbstractContainerMenu.setSelectedBundleItemIndex` of the open menu, with Paper's
/// `PlayerBundleItemSelectEvent` (it may select another index).
pub(super) fn select_bundle_item(slot: i32, index: i32, play: &mut PlayContext<'_>) {
    let Ok(slot_index) = usize::try_from(slot) else {
        return;
    };
    let stack = if play.inventory.container.is_some() {
        let pos = play.actor.pos;
        let Some(level) = play.level.level_mut() else {
            return;
        };
        crate::menu::container::with_view(play.inventory, level, pos, None, None, |view| {
            (slot_index < view.slot_count()).then(|| view.item(slot_index).clone())
        })
        .flatten()
    } else {
        (slot_index < crate::inventory::MENU_SLOTS).then(|| play.inventory.item(slot_index).clone())
    };
    let Some(stack) = stack else {
        return;
    };
    let selection = play.inventory.bundle_selection;
    if let Some(mut contents) = hybrid_item::bundle::Contents::of(&stack, selection) {
        let index = crate::inventory_events::bundle_select(
            play.hooks,
            play.actor.uuid,
            slot,
            &stack,
            contents.selected,
            index,
        );
        contents.toggle_selected(index);
        play.inventory.bundle_selection = (contents.selected >= 0)
            .then(|| (hybrid_item::bundle::key(&stack), contents.selected));
    }
}
