//! `handleSetCreativeModeSlot` with Bukkit's `InventoryCreativeEvent`.

use super::{Digging, Drop, PlayContext, flush_equips};
use crate::item::{self, ItemStack};
use crate::menu::MenuSlots;

impl Digging {
    /// `handleSetCreativeModeSlot`. `false` when a plugin cancelled it: the caller sends the
    /// slot back to the client.
    pub fn set_creative_slot(
        &mut self,
        ctx: &mut PlayContext<'_>,
        slot: i16,
        stack: ItemStack,
    ) -> bool {
        if !ctx.actor.creative() {
            return true;
        }
        let drop = slot < 0;
        let valid_slot = (1..=45).contains(&slot);
        let valid_data = stack.is_empty() || stack.count <= item::max_stack_size(&stack);
        let menu_slot = usize::try_from(slot).unwrap_or(0);
        // Bukkit's `InventoryCreativeEvent`: for a drop, or a valid slot whose stack differs.
        let fires = ctx.hooks.wants(crate::hooks::EventKind::InventoryCreative)
            && (drop || (valid_slot && !item::matches(ctx.inventory.item(menu_slot), &stack)));
        let stack = if fires {
            let event_slot = if drop { -1 } else { i32::from(slot) };
            match crate::inventory_events::creative_slot(
                ctx.hooks,
                ctx.hook_world(),
                ctx.actor.uuid,
                event_slot,
                stack,
            ) {
                Some(stack) => stack,
                None => return false,
            }
        } else {
            stack
        };
        if valid_slot && valid_data {
            ctx.inventory
                .set_creative_slot(Some(ctx.data), menu_slot, &stack);
            flush_equips(ctx);
        } else if drop && valid_data && !stack.is_empty() {
            // `dropSpamThrottler`: 20 per drop, threshold 1480.
            if self.drop_spam < 1480 {
                self.drop_spam = self.drop_spam.saturating_add(20);
                ctx.drops.push(Drop {
                    stack,
                    thrown: true,
                });
            } else {
                let what = "A player was dropping items too fast in creative mode, ignoring.";
                self.warnings.warn(what, format_args!("{what}"));
            }
        }
        true
    }
}
