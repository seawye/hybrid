//! What blocks did to the player during a use ([`crate::block::PlayerEffect`]): cake, items
//! given back, the held stack replaced.

use hybrid_protocol::packets::play::serverbound::Hand;

use super::PlayContext;

/// Applies what blocks did to the player during a use ([`crate::block::PlayerEffect`]). Whether
/// a plugin cancelled what the client predicted.
pub(super) fn apply_player_effects(ctx: &mut PlayContext<'_>, hand: Hand) -> bool {
    use crate::block::PlayerEffect;
    let Some(level) = ctx.level.level_mut() else {
        return false;
    };
    let effects = level.take_player_effects();
    let mut denied = false;
    for (player, effect) in effects {
        if Some(player) != ctx.actor.entity {
            continue;
        }
        match effect {
            PlayerEffect::Eat(nutrition, saturation) => {
                let old = ctx.survival.as_deref().map_or(0, |s| s.food.food_level);
                // Bukkit's `FoodLevelChangeEvent` (cake): cancelled, nothing is eaten.
                let Some(level) = crate::hook_events::food_level(
                    ctx.hooks,
                    ctx.hook_world(),
                    ctx.actor.uuid,
                    old.saturating_add(nutrition),
                    None,
                ) else {
                    continue;
                };
                if let Some(s) = ctx.survival.as_deref_mut() {
                    s.food.eat(&crate::survival::food::FoodProperties {
                        nutrition: level.saturating_sub(old),
                        saturation,
                        can_always_eat: false,
                    });
                }
            }
            PlayerEffect::Denied => {
                denied = true;
                if let Some(s) = ctx.survival.as_deref_mut() {
                    s.resend_health();
                }
            }
            PlayerEffect::GiveIfMissing(mut stack) => {
                if !ctx.inventory.contains(&stack) {
                    ctx.inventory.add(None, &mut stack, true);
                }
            }
            PlayerEffect::SetHand(stack) => {
                let slot = match hand {
                    Hand::MainHand => ctx.inventory.selected_item_mut(),
                    Hand::OffHand => Some(&mut ctx.inventory.offhand),
                };
                if let Some(slot) = slot {
                    *slot = stack;
                }
            }
        }
    }
    denied
}
