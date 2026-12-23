//! The merchant menu (`MerchantMenu`, `MerchantContainer`, `MerchantResultSlot`): two payment
//! slots and the result of the selected or matching offer of a villager or wandering trader.
//!
//! The menu's slots are its own ([`super::container::ContainerMenu::local`]: payment A,
//! payment B, result); the offers live in the merchant mob, or in the menu for a plugin's
//! merchant (Bukkit's `Server.createMerchant`). What the merchant does about a trade (uses,
//! experience, levels, sounds) is in `crate::mob::fam::village::merchant`; a plugin's merchant
//! only counts the offer's uses (Paper's custom merchant).

use crate::hooks::EventKind;
use hybrid_world::entity::EntityId;

use super::container::{ContainerMenu, ContainerView, Storage};
use super::{ClickContext, MenuSlots};
use crate::inventory::Drop;
use crate::inventory_events;
use crate::item::{self, ItemStack};
use crate::mob::fam::village::{self as village, merchant};
use crate::state::Level;
use hybrid_gamedata::trading::MerchantOffers;

pub use crate::state::menu::merchant::MerchantMenu;

/// The offers a merchant menu trades: the merchant mob's (made on first use) or a plugin's.
fn offers_of<'a>(menu: &'a ContainerMenu, level: &'a mut Level) -> Option<&'a MerchantOffers> {
    match (menu.storage, &menu.merchant.own) {
        (_, Some(own)) => Some(own),
        (Storage::Merchant(id), None) => merchant::offers_in_level(level, id),
        _ => None,
    }
}

/// The offers of a merchant menu, read-only (a mob's as they are).
fn offers_ref<'a>(menu: &'a ContainerMenu, level: &'a Level) -> Option<&'a MerchantOffers> {
    match (menu.storage, &menu.merchant.own) {
        (_, Some(own)) => Some(own),
        (Storage::Merchant(id), None) => level
            .entities
            .mob(id)
            .and_then(|m| village::state(m).merchant.offers.as_ref()),
        _ => None,
    }
}

/// The merchant menu's offers were replaced (a plugin's `set_offers`): the result of the old
/// offers goes at once, so no click before the next sync can take it without paying the new
/// price; the sync makes it again and sends the offers.
pub(crate) fn offers_replaced(menu: &mut ContainerMenu) {
    if let Some(result) = menu.local.get_mut(RESULT) {
        *result = ItemStack::EMPTY;
    }
    menu.merchant.update_sell = true;
    menu.merchant.send_offers = true;
}

/// The offers the player's open merchant menu trades (a mob's as it holds them, a plugin's
/// with their uses); `None` without a merchant menu or offers.
pub fn open_offers(level: &Level, player: EntityId) -> Option<&MerchantOffers> {
    offers_ref(super::container::open_container(level, player)?, level)
}

/// `MerchantMenu.removed` of the merchant: a mob stops trading.
pub(super) fn removed(level: &mut Level, storage: Storage, opener: Option<EntityId>) {
    if let Storage::Merchant(id) = storage
        && merchant::still_trading(level, id, opener)
    {
        merchant::stop_trading_in_level(level, id);
    }
}

/// The merchant packet of a plugin's merchant (`sendMerchantOffers` of Paper's custom
/// merchant: no level, no progress, no restock).
fn own_offers_packet(
    offers: &MerchantOffers,
    container_id: i32,
) -> hybrid_protocol::packets::play::clientbound::MerchantOffers {
    hybrid_protocol::packets::play::clientbound::MerchantOffers {
        container_id,
        offers: hybrid_gamedata::trading::nbt::to_wire(offers),
        villager_level: 1,
        villager_xp: 0,
        show_progress: false,
        can_restock: false,
    }
}

/// `MerchantMenu` slot ids.
const PAYMENT_A: usize = 0;
const PAYMENT_B: usize = 1;
const RESULT: usize = 2;

impl ContainerView<'_> {
    /// The merchant mob of a merchant menu.
    fn merchant_id(&self) -> Option<EntityId> {
        match self.menu.storage {
            Storage::Merchant(id) => Some(id),
            _ => None,
        }
    }

    fn m_local(&self, i: usize) -> ItemStack {
        self.menu.local.get(i).cloned().unwrap_or_default()
    }

    fn m_set_local(&mut self, i: usize, stack: ItemStack) {
        if let Some(slot) = self.menu.local.get_mut(i) {
            *slot = stack;
        }
    }

    /// `MerchantContainer.setItem`: the stack is limited to its size; a payment slot updates
    /// the result.
    pub(super) fn merchant_set_item(&mut self, i: usize, mut stack: ItemStack) {
        let max = super::CONTAINER_MAX.min(item::max_stack_size(&stack));
        if stack.count > max {
            stack.count = max;
        }
        self.m_set_local(i, stack);
        if i == PAYMENT_A || i == PAYMENT_B {
            self.merchant_update_sell();
        }
    }

    /// `MerchantContainer.updateSellItem`.
    pub fn merchant_update_sell(&mut self) {
        let id = self.merchant_id();
        if id.is_none() && self.menu.merchant.own.is_none() {
            return;
        }
        self.menu.merchant.active_offer = None;
        let (a, b) = if self.m_local(PAYMENT_A).is_empty() {
            (self.m_local(PAYMENT_B), ItemStack::EMPTY)
        } else {
            (self.m_local(PAYMENT_A), self.m_local(PAYMENT_B))
        };
        if a.is_empty() {
            self.m_set_local(RESULT, ItemStack::EMPTY);
            self.menu.merchant.future_xp = 0;
            self.trade_result_update();
            return;
        }
        let hint = self.menu.merchant.selection_hint;
        let found = {
            let Some(offers) = offers_of(self.menu, self.level) else {
                return;
            };
            if offers.0.is_empty() {
                None
            } else {
                let mut active = None;
                let mut offer = offers.recipe_for(&a, &b, hint);
                if offer.is_none_or(|i| offers.0[i].is_out_of_stock()) {
                    active = offer;
                    offer = offers.recipe_for(&b, &a, hint);
                }
                match offer.filter(|&i| !offers.0[i].is_out_of_stock()) {
                    Some(i) => Some((Some(i), offers.0[i].result.clone(), offers.0[i].xp)),
                    None => Some((active, ItemStack::EMPTY, 0)),
                }
            }
        };
        if let Some((active, result, xp)) = found {
            self.menu.merchant.active_offer = active;
            self.m_set_local(RESULT, result);
            self.menu.merchant.future_xp = xp;
        }
        self.trade_result_update();
        let result = self.m_local(RESULT);
        if let Some(id) = id {
            merchant::notify_trade_updated_in_level(self.level, id, &result);
        }
    }

    /// Paper's `TradeResultUpdateEvent` at the end of `updateSellItem` (`PREPARE_RESULT` of
    /// the merchant menu): the handlers read the menu with its active offer and result.
    fn trade_result_update(&mut self) {
        if !self.fires_result_events() {
            return;
        }
        let Some(hooks) = self.level.hooks_for(EventKind::TradeResultUpdate) else {
            return;
        };
        let result = self.m_local(RESULT);
        let kind = self.menu.kind.name();
        inventory_events::trade_result_update(&*hooks, (self.menu.player, self), kind, &result);
    }

    /// `MerchantContainer.removeItem` and `MerchantResultSlot.remove`: the result goes as a
    /// whole.
    pub(super) fn merchant_remove(&mut self, i: usize, amount: i32) -> ItemStack {
        let Some(slot) = self.menu.local.get_mut(i) else {
            return ItemStack::EMPTY;
        };
        if i == RESULT {
            if !slot.is_empty() {
                self.menu.merchant.remove_count += amount.min(slot.count);
            }
            return std::mem::take(slot);
        }
        let taken = slot.split(amount);
        if !taken.is_empty() {
            self.merchant_update_sell();
        }
        taken
    }

    /// `MerchantResultSlot.mayPickup`.
    pub(super) fn merchant_may_pickup_result(&self) -> bool {
        let Some(active) = self.menu.merchant.active_offer else {
            return false;
        };
        let Some(offer) = offers_ref(self.menu, self.level).and_then(|o| o.0.get(active)) else {
            return false;
        };
        let (a, b) = (self.m_local(PAYMENT_A), self.m_local(PAYMENT_B));
        !offer.is_out_of_stock()
            && self.m_local(RESULT) == offer.result
            && (offer.satisfied_by(&a, &b) || offer.satisfied_by(&b, &a))
    }

    /// Paper's `PlayerTradeEvent` (`PLAYER_TRADE`): the player is about to take the result of
    /// the active offer `active` of the merchant `id`. Whether the merchant gets the trade
    /// experience and the offer counts a use, `None` when cancelled.
    fn player_trade(&self, id: EntityId, active: usize) -> Option<(bool, bool)> {
        if self.menu.plugin {
            return Some((true, true));
        }
        let Some(hooks) = self.level.hooks_for(EventKind::PlayerTrade) else {
            return Some((true, true));
        };
        let ents = &self.level.entities;
        let Some(offer) = ents
            .mob(id)
            .and_then(|m| village::state(m).merchant.offers.as_ref())
            .and_then(|o| o.0.get(active))
        else {
            return Some((true, true));
        };
        let before = offer.clone();
        let offer = hybrid_gamedata::trading::nbt::offer_snbt(offer);
        let merchant = ents.store.get(id).map_or(0, |e| e.uuid());
        let index = i32::try_from(active).unwrap_or(i32::MAX);
        let world = crate::hooks::HookWorld::of(self.level);
        let player = self.menu.player;
        let flags = inventory_events::player_trade(
            &*hooks, world, player, merchant, index, &offer, true, true,
        )?;
        let current = offers_ref(self.menu, self.level)?.0.get(active)?;
        (current == &before
            && !current.is_out_of_stock()
            && (merchant::still_trading(self.level, id, self.menu.opener)
                || super::remote::trading(self.level, id, self.menu.player, self.menu.session)))
        .then_some(flags)
    }

    /// `MerchantResultSlot.onTake`: the price is paid and the merchant notified. A cancelled
    /// `PLAYER_TRADE` takes the result (`taken`) back.
    pub(super) fn merchant_take_result(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        taken: &mut ItemStack,
    ) {
        use crate::advancements::trigger::{Event, TriggerKind};
        // `notifyTrade`: `TRADE` with the merchant and the offer's result, then
        // `TRADED_WITH_VILLAGER`.
        use crate::advancements::award::Award;
        let crafted = std::mem::take(&mut self.menu.merchant.remove_count);
        let decided = self.menu.merchant.trade.take();
        let Some(active) = self.menu.merchant.active_offer else {
            *taken = ItemStack::EMPTY;
            return;
        };
        let id = self.merchant_id();
        // A plugin's merchant fires no `PLAYER_TRADE` (only merchant mobs do).
        let (reward_exp, increase_uses) = match id {
            Some(id) => {
                let Some(flags) = decided.or_else(|| self.player_trade(id, active)) else {
                    *taken = ItemStack::EMPTY;
                    return;
                };
                flags
            }
            None => (true, true),
        };
        let mut a = self.m_local(PAYMENT_A);
        let mut b = self.m_local(PAYMENT_B);
        let (paid, result) = {
            let Some(offer) = offers_ref(self.menu, self.level).and_then(|o| o.0.get(active))
            else {
                *taken = ItemStack::EMPTY;
                return;
            };
            if offer.is_out_of_stock() {
                *taken = ItemStack::EMPTY;
                return;
            }
            let paid = offer.take(&mut a, &mut b) || offer.take(&mut b, &mut a);
            if !paid {
                *taken = ItemStack::EMPTY;
                return;
            }
            (paid, offer.result.clone())
        };
        // `checkTakeAchievements`: `onCraftedBy` with the count taken.
        if crafted > 0 {
            self.inv
                .awards
                .push(crate::advancements::award::Award::Stat(
                    crate::stats::Stat::of(crate::stats::StatType::Crafted, result.item),
                    crafted,
                ));
        }
        if paid && id.is_none() {
            // Paper's custom merchant: `notifyTrade` counts the use.
            if let Some(o) = self
                .menu
                .merchant
                .own
                .as_mut()
                .and_then(|o| o.0.get_mut(active))
            {
                o.increase_uses();
            }
            self.menu.merchant.send_offers = true;
            self.inv
                .awards
                .push(crate::advancements::award::Award::Stat(
                    crate::stats::custom::TRADED_WITH_VILLAGER,
                    1,
                ));
            self.merchant_set_item(PAYMENT_A, a);
            self.merchant_set_item(PAYMENT_B, b);
        } else if paid && let Some(id) = id {
            let pos = self.player_pos;
            let flags = (reward_exp, increase_uses);
            if merchant::notify_trade_in_level(self.level, id, active, pos, flags) {
                self.menu.merchant.send_offers = true;
            }
            let merchant = crate::advancements::view::snapshot(game_data, &self.level.entities, id);
            self.inv.awards.push(Award::Trigger(Event::EntityItem(
                TriggerKind::VILLAGER_TRADE,
                merchant,
                result,
            )));
            self.inv
                .awards
                .push(Award::Stat(crate::stats::custom::TRADED_WITH_VILLAGER, 1));
            self.merchant_set_item(PAYMENT_A, a);
            self.merchant_set_item(PAYMENT_B, b);
        }
    }

    /// `MerchantMenu.quickMoveStack`.
    pub(super) fn merchant_quick_move(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        index: usize,
        ctx: ClickContext,
        drops: &mut Vec<Drop>,
    ) -> ItemStack {
        let original = self.item(index).clone();
        if original.is_empty() {
            return ItemStack::EMPTY;
        }
        let mut stack = original.clone();
        let moved = if index == RESULT {
            let max = item::max_stack_size(&original).min(super::CONTAINER_MAX);
            let room = self
                .inv
                .items
                .iter()
                .map(|s| {
                    if s.is_empty() {
                        max
                    } else if s.same_item_same_components(&original) {
                        (max - s.count).max(0)
                    } else {
                        0
                    }
                })
                .sum::<i32>();
            if room < original.count || !self.merchant_may_pickup_result() {
                return ItemStack::EMPTY;
            }
            // `PLAYER_TRADE` before the result moves: cancelled, it stays.
            if let (Some(id), Some(active)) = (self.merchant_id(), self.menu.merchant.active_offer)
            {
                let Some(flags) = self.player_trade(id, active) else {
                    return ItemStack::EMPTY;
                };
                self.menu.merchant.trade = Some(flags);
            }
            let moved = super::move_to(game_data, self, &mut stack, 3, 39, true);
            if !moved {
                self.menu.merchant.trade = None;
            }
            if moved {
                // `slot.onQuickCraft(stack, clicked)`; the trade sound is client side.
                self.menu.merchant.remove_count += original.count - stack.count;
            }
            moved
        } else if index != PAYMENT_A && index != PAYMENT_B {
            if (3..30).contains(&index) {
                super::move_to(game_data, self, &mut stack, 30, 39, false)
            } else if (30..39).contains(&index) {
                super::move_to(game_data, self, &mut stack, 3, 30, false)
            } else {
                true
            }
        } else {
            super::move_to(game_data, self, &mut stack, 3, 39, false)
        };
        let out = if moved {
            super::finish_quick_move(game_data, self, index, stack, &original, ctx, drops)
        } else {
            ItemStack::EMPTY
        };
        self.menu.merchant.trade = None;
        out
    }

    /// Bukkit's `TradeSelectEvent` (`TRADE_SELECT`) for the offer `index` of the merchant `id`:
    /// `false` when cancelled.
    fn trade_select(&mut self, id: EntityId, index: i32) -> bool {
        if self.menu.plugin {
            return true;
        }
        let Some(hooks) = self.level.hooks_for(EventKind::TradeSelect) else {
            return true;
        };
        let ents = &self.level.entities;
        let offers = ents
            .mob(id)
            .and_then(|m| village::state(m).merchant.offers.as_ref())
            .map_or(0, |o| o.0.len());
        // Only an offer the merchant has: plugins look it up by its index.
        if !usize::try_from(index).is_ok_and(|i| i < offers) {
            return true;
        }
        let merchant = ents.store.get(id).map_or(0, |e| e.uuid());
        if inventory_events::trade_select(&*hooks, self.menu.player, merchant, index) {
            return true;
        }
        // The client already moved the payment: it gets the whole menu again.
        self.menu.state.forget_remote();
        false
    }

    /// `handleSelectTrade`: `setSelectionHint` and `tryMoveItems`.
    pub fn merchant_select(&mut self, data: Option<&hybrid_gamedata::GameData>, index: i32) {
        if self.merchant_id().is_none() && self.menu.merchant.own.is_none() {
            return;
        }
        if let Some(id) = self.merchant_id()
            && !self.trade_select(id, index)
        {
            return;
        }
        self.menu.merchant.selection_hint = index;
        self.merchant_update_sell();
        // `tryMoveItems(newTradeIndex)`.
        let costs = {
            let Some(offers) = offers_of(self.menu, self.level) else {
                return;
            };
            let Ok(i) = usize::try_from(index) else {
                return;
            };
            let Some(offer) = offers.0.get(i) else {
                return;
            };
            (offer.base_cost_a.clone(), offer.cost_b.clone())
        };
        for slot in [PAYMENT_A, PAYMENT_B] {
            let mut old = self.m_local(slot);
            if !old.is_empty() {
                if !super::move_to(data, self, &mut old, 3, 39, true) {
                    return;
                }
                self.merchant_set_item(slot, old);
            }
        }
        if self.m_local(PAYMENT_A).is_empty() && self.m_local(PAYMENT_B).is_empty() {
            self.move_to_payment(PAYMENT_A, &costs.0);
            if let Some(b) = &costs.1 {
                self.move_to_payment(PAYMENT_B, b);
            }
        }
    }

    /// `moveFromInventoryToPaymentSlot(paymentSlot, cost)`.
    fn move_to_payment(&mut self, payment: usize, cost: &hybrid_gamedata::trading::ItemCost) {
        for i in 3..39 {
            let inv = self.item(i).clone();
            if inv.is_empty() || !cost.test(&inv) {
                continue;
            }
            let current = self.m_local(payment);
            if !current.is_empty() && !current.same_item_same_components(&inv) {
                continue;
            }
            let max = item::max_stack_size(&inv);
            let count = (max - current.count).min(inv.count);
            let new = inv.with_count(current.count + count);
            if let Some(s) = self.item_mut(i) {
                s.shrink(count);
            }
            let full = new.count >= max;
            self.merchant_set_item(payment, new);
            if full {
                break;
            }
        }
    }

    /// Runs the merchant updates other code asked for and sends the offers again.
    pub(super) fn flush_merchant(&mut self, sink: &dyn crate::sink::PacketSink) {
        if std::mem::take(&mut self.menu.merchant.update_sell) {
            self.merchant_update_sell();
        }
        if !std::mem::take(&mut self.menu.merchant.send_offers) {
            return;
        }
        if let Some(own) = &self.menu.merchant.own {
            sink.send(&own_offers_packet(own, self.menu.state.container_id));
        } else if let Some(id) = self.merchant_id()
            && let Some(packet) =
                merchant::offers_packet(self.level, id, self.menu.state.container_id)
        {
            sink.send(&packet);
        }
    }
}
