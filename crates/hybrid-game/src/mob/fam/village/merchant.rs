//! The merchant side of villagers and wandering traders (`AbstractVillager` and the trading
//! parts of `Villager`): offers from the trade sets, special prices, restocking, trade
//! experience and levels, starting a trade, and the merchant NBT (`Offers`, `Inventory`).
//!
//! Two contexts reach a merchant: its own tick ([`Tick`]) and the merchant menu of the trading
//! player (the [`Level`] with the entities in it). Both generate the offers on first use
//! (`getOffers`) from the trade sets with the set's random sequence.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ExperienceOrbActions, Game, MenuActions};
use hybrid_data::names;

use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_nbt::{Compound, List, Tag};
use hybrid_protocol::packets::play::clientbound::MerchantOffers as OffersPacket;
use hybrid_world::entity::{EntityId, Pose};

use super::{Merchant, state, state_mut};
use crate::item::ItemStack;
use crate::mob::animal::Interaction;
use crate::mob::fam::Interact;
use crate::mob::{Kind, MobData, Tick};
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use hybrid_gamedata::trading::MerchantOffers;

/// `getAmbientSoundInterval` of villagers and wandering traders (the `Mob` default).
const AMBIENT_INTERVAL: i32 = 80;
/// `VillagerData.NEXT_LEVEL_XP_THRESHOLDS`.
const LEVEL_XP: [i32; 5] = [0, 10, 70, 150, 250];

// --- NBT ------------------------------------------------------------------------------------

/// `addAdditionalSaveData` of `AbstractVillager`: `Offers` and the inventory.
pub fn save(m: &Merchant, out: &mut Compound) {
    if let Some(offers) = &*m.offers {
        out.insert(
            "Offers",
            hybrid_gamedata::trading::nbt::offers_to_nbt(offers),
        );
    }
    let items: Vec<Tag> = m
        .inventory
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| Tag::Compound(hybrid_item::item_nbt::stack_to_nbt(s)))
        .collect();
    out.insert("Inventory", List(items));
}

/// `readAdditionalSaveData` of `AbstractVillager`.
pub fn load(m: &mut Merchant, tag: &Compound) {
    *m.offers = match tag.get("Offers") {
        Some(Tag::Compound(c)) => Some(hybrid_gamedata::trading::nbt::offers_from_nbt(c)),
        _ => None,
    };
    if let Some(Tag::List(list)) = tag.get("Inventory") {
        // `fromItemList`: cleared, then each stack added.
        m.inventory = crate::state::cut::Tracked::default();
        for c in list.0.iter().filter_map(Tag::as_compound) {
            let stack = hybrid_item::item_nbt::stack_from_nbt(c);
            add_item(m, stack);
        }
    }
}

// --- Inventory (`SimpleContainer(8)`) -----------------------------------------------------------

/// `getMaxStackSize(stack)` of a `SimpleContainer`.
fn slot_max(stack: &ItemStack) -> i32 {
    crate::state::menu::CONTAINER_MAX.min(crate::item::max_stack_size(stack))
}

/// `SimpleContainer.addItem`: the rest that did not fit.
pub fn add_item(m: &mut Merchant, stack: ItemStack) -> ItemStack {
    container_add(&mut *m.inventory, stack)
}

/// `SimpleContainer.addItem` of the container `slots`: the rest that did not fit.
pub fn container_add(slots: &mut [ItemStack], stack: ItemStack) -> ItemStack {
    if stack.is_empty() {
        return ItemStack::EMPTY;
    }
    let mut rest = stack;
    for slot in slots.iter_mut() {
        if !slot.is_empty() && slot.same_item_same_components(&rest) {
            let room = (slot_max(slot) - slot.count).max(0);
            let moved = rest.count.min(room);
            if moved > 0 {
                slot.grow(moved);
                rest.shrink(moved);
            }
            if rest.is_empty() {
                return ItemStack::EMPTY;
            }
        }
    }
    if let Some(slot) = slots.iter_mut().find(|s| s.is_empty()) {
        *slot = std::mem::take(&mut rest);
    }
    rest
}

/// `SimpleContainer.canAddItem`.
#[cfg(test)]
pub fn can_add_item(m: &Merchant, stack: &ItemStack) -> bool {
    m.inventory.iter().any(|s| {
        s.is_empty()
            || (s.same_item_same_components(stack) && s.count < crate::item::max_stack_size(s))
    })
}

// --- Offers -------------------------------------------------------------------------------------

/// The trade sets the merchant's offers come from (`updateTrades`).
fn trade_sets(m: &MobData) -> Vec<String> {
    trade_sets_at(m, state(m).villager.level)
}

/// [`trade_sets`] of a villager of the level `lvl`.
fn trade_sets_at(m: &MobData, lvl: i32) -> Vec<String> {
    // `WanderingTrader.updateTrades`.
    if m.kind == Kind::WanderingTrader {
        return vec![
            names::trade_set::WANDERING_TRADER_BUYING.into(),
            names::trade_set::WANDERING_TRADER_UNCOMMON.into(),
            names::trade_set::WANDERING_TRADER_COMMON.into(),
        ];
    }
    let v = &state(m).villager;
    let profession = hybrid_data::registry::VILLAGER_PROFESSION
        .name(v.profession)
        .unwrap_or(names::villager_profession::NONE);
    let path = profession.strip_prefix("minecraft:").unwrap_or(profession);
    if matches!(path, "none" | "nitwit") || !(1..=5).contains(&lvl) {
        Vec::new()
    } else {
        vec![format!("minecraft:{path}/level_{lvl}")]
    }
}

/// `addOffersFromTradeSet(level, offers, set)` for the merchant `m` at `pos`. With `ahead` no
/// offer is made: the structure searches of all trades the set may give start.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn add_offers_from_set(
    level: &Level,
    m: &MobData,
    id: EntityId,
    pos: Vec3,
    key: &str,
    offers: &mut MerchantOffers,
    random: &mut LegacyRandom,
    ahead: bool,
) {
    static TYPES: std::sync::OnceLock<crate::state::damage::DamageTypes> =
        std::sync::OnceLock::new();
    let Some(data) = level.game_data() else {
        return;
    };
    let Some(set) = data.trades.sets.get(key) else {
        log::debug!("Missing expected trade set {key}");
        return;
    };
    let types = TYPES.get_or_init(|| crate::state::damage::DamageTypes::new(Vec::new()));
    let facts = hybrid_gamedata::predicate::EntityFacts {
        kind: Some(m.kind.type_id()),
        baby: m.baby,
        on_fire: m.is_on_fire(),
        villager_variant: (m.kind == Kind::Villager).then(|| state(m).villager.villager_type),
        ..Default::default()
    };
    let no_level = |_: &str| 0;
    let entity = crate::loot::EntityLootContext {
        this: facts,
        attacker: None,
        direct_attacker: None,
        last_damage_player: None,
        source: None,
        types,
        tags: data,
        attacker_enchantment_level: &no_level,
        ids: crate::loot::LootEntities::default(),
    };
    let in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let holder_set = |registry: &str, entry: &str| data.holder_set(registry, entry);
    // `exploration_map` of the cartographer's map trades, from the merchant's position.
    let search =
        crate::map::search::MapSearch::of(level, Some(crate::map::search::Asker::Entity(id)), true);
    let explore = |request: &crate::loot::ExplorationMap, origin: Vec3| {
        if ahead {
            search.prepared(request, origin);
            return None;
        }
        search.map(request, origin)
    };
    let ctx = crate::loot::LootContext {
        origin: Some(pos),
        this_entity: Some(id),
        exploration_map: Some(&explore),
        item_in_tag: &in_tag,
        enchanting: Some(&data.enchanting),
        holder_set: &holder_set,
        this_present: true,
        entity: Some(&entity),
        ..crate::loot::LootContext::empty()
    };
    if ahead {
        let mut eval = crate::loot::LootEval {
            tables: &data.loot,
            ctx: &ctx,
            rng: &mut random.clone(),
            additional_cost_allowed: true,
        };
        for trade in set.trades.iter().filter_map(|&t| data.trades.trade(t)) {
            let _ = trade.offer(level.game_data(), &mut eval, &holder_set);
        }
        return;
    }
    let mut add = |rng: &mut dyn crate::loot::LootRandom| {
        let mut eval = crate::loot::LootEval {
            tables: &data.loot,
            ctx: &ctx,
            rng,
            additional_cost_allowed: true,
        };
        data.trades
            .add_offers(level.game_data(), set, &mut eval, &holder_set, offers);
    };
    // `LootContext.Builder.create(randomSequence)`: the set's sequence, else the level random.
    match set.random_sequence.as_deref() {
        Some(sequence) => level.with_random_sequence(sequence, |rng| add(rng)),
        None => add(random),
    }
}

/// `updateTrades`: the offers of the merchant `id`'s trade sets added to `offers`, each with
/// `VILLAGER_ACQUIRE_TRADE`.
fn add_trades(
    level: &Level,
    ents: &Entities,
    id: EntityId,
    pos: Vec3,
    offers: &mut MerchantOffers,
    random: &mut LegacyRandom,
) {
    let Some(m) = ents.mob(id) else {
        return;
    };
    for key in trade_sets(m) {
        let start = offers.0.len();
        add_offers_from_set(level, m, id, pos, &key, offers, random, false);
        acquire_trades(level, ents, id, offers, start);
    }
}

/// Starts the structure searches of the maps the villager `id` may offer at its next level, so
/// that they have ended when it gets there in the middle of a trade.
fn search_next_level(level: &Level, ents: &Entities, id: EntityId, random: &mut LegacyRandom) {
    if !crate::map::search::in_background(level) {
        return;
    }
    let (Some(pos), Some(m)) = (ents.store.get(id).map(|e| e.pos()), ents.mob(id)) else {
        return;
    };
    if m.kind != Kind::Villager {
        return;
    }
    let mut none = MerchantOffers::default();
    for key in trade_sets_at(m, state(m).villager.level.saturating_add(1)) {
        add_offers_from_set(level, m, id, pos, &key, &mut none, random, true);
    }
}

/// Bukkit's `VillagerAcquireTradeEvent` (`VILLAGER_ACQUIRE_TRADE`) for each offer from `start`
/// on, just added for the merchant `id`: a cancelled one goes, plugins may replace one.
fn acquire_trades(
    level: &Level,
    ents: &Entities,
    id: EntityId,
    offers: &mut MerchantOffers,
    start: usize,
) {
    use crate::inventory_events::villager_trade;
    let kind = crate::hooks::EventKind::VillagerAcquireTrade;
    let Some(hooks) = level.hooks_for(kind) else {
        return;
    };
    let (Some(uuid), Some(m)) = (ents.store.get(id).map(|e| e.uuid()), ents.mob(id)) else {
        return;
    };
    let type_name = m.kind.type_id().name();
    let mut i = start;
    while let Some(offer) = offers.0.get(i) {
        let snbt = hybrid_gamedata::trading::nbt::offer_snbt(offer);
        let index = i32::try_from(i).unwrap_or(i32::MAX);
        let world = crate::hooks::HookWorld::split(level, ents);
        match villager_trade(&*hooks, world, kind, uuid, type_name, index, &snbt) {
            None => {
                offers.0.remove(i);
                continue;
            }
            Some(Some(new)) => {
                if let (Some(new), Some(slot)) = (
                    hybrid_gamedata::trading::nbt::offer_from_snbt(&new),
                    offers.0.get_mut(i),
                ) {
                    *slot = new;
                }
            }
            Some(None) => {}
        }
        i += 1;
    }
}

/// `resetUses` of each offer of the merchant `id` (`restock`, `catchUpDemand`), with Bukkit's
/// `VillagerReplenishTradeEvent` (`VILLAGER_REPLENISH_TRADE`) for each used one: cancelled, it
/// stays used; plugins may replace it.
fn replenish_offers(level: &Level, ents: &mut Entities, id: EntityId) {
    use crate::inventory_events::villager_trade;
    let kind = crate::hooks::EventKind::VillagerReplenishTrade;
    let Some(hooks) = level.hooks_for(kind) else {
        if let Some(offers) = ents
            .mob_mut(id)
            .and_then(|m| state_mut(m).merchant.offers.as_mut())
        {
            for o in &mut offers.0 {
                o.reset_uses();
            }
        }
        return;
    };
    let Some(uuid) = ents.store.get(id).map(|e| e.uuid()) else {
        return;
    };
    let count = ents
        .mob(id)
        .and_then(|m| state(m).merchant.offers.as_ref())
        .map_or(0, |o| o.0.len());
    for i in 0..count {
        let Some((type_name, offer)) = ents.mob(id).and_then(|m| {
            let offer = state(m).merchant.offers.as_ref()?.0.get(i)?;
            Some((m.kind.type_id().name(), offer))
        }) else {
            break;
        };
        let mut replaced = None;
        if offer.uses > 0 {
            let snbt = hybrid_gamedata::trading::nbt::offer_snbt(offer);
            let index = i32::try_from(i).unwrap_or(i32::MAX);
            let world = crate::hooks::HookWorld::split(level, ents);
            match villager_trade(&*hooks, world, kind, uuid, type_name, index, &snbt) {
                None => continue,
                Some(new) => {
                    replaced = new.and_then(|n| hybrid_gamedata::trading::nbt::offer_from_snbt(&n));
                }
            }
        }
        let Some(offer) = ents
            .mob_mut(id)
            .and_then(|m| state_mut(m).merchant.offers.as_mut())
            .and_then(|o| o.0.get_mut(i))
        else {
            break;
        };
        if let Some(new) = replaced {
            *offer = new;
        }
        offer.reset_uses();
    }
}

/// `getOffers` on the merchant in the level: generated on first use.
/// `random` is the level random.
pub(crate) fn ensure_offers_in(
    level: &Level,
    ents: &mut Entities,
    id: EntityId,
    random: &mut LegacyRandom,
) {
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some(m) = ents.mob(id) else {
        return;
    };
    if state(m).merchant.offers.is_some() {
        return;
    }
    let mut offers = MerchantOffers::default();
    add_trades(level, ents, id, pos, &mut offers, random);
    if let Some(m) = ents.mob_mut(id) {
        let villager = m.kind == Kind::Villager;
        let s = state_mut(m);
        *s.merchant.offers = Some(offers);
        // `Villager.updateTrades`: the special prices of a trading player.
        if villager && s.merchant.trading_player.is_some() {
            update_special_prices(m);
        }
    }
}

/// `getOffers` of a merchant in the level (the merchant menu): generated on first use.
pub fn offers_in_level(level: &mut Level, id: EntityId) -> Option<&MerchantOffers> {
    let mut ents = std::mem::take(&mut level.entities);
    let mut random = level.lend_random();
    ensure_offers_in(level, &mut ents, id, &mut random);
    level.restore_random(random);
    level.entities = ents;
    level
        .entities
        .mob(id)
        .and_then(|m| state(m).merchant.offers.as_ref())
}

/// The offers of a villager or wandering trader as it holds them (none before its first
/// trade); `None` for another entity.
pub fn offers_of(entities: &Entities, id: EntityId) -> Option<Option<&MerchantOffers>> {
    let m = entities.mob(id)?;
    matches!(m.kind, Kind::Villager | Kind::WanderingTrader)
        .then(|| state(m).merchant.offers.as_ref())
}

/// A plugin replaces the offers of a villager or wandering trader (Bukkit's
/// `Merchant.setRecipes`): the trading player's menu makes its result again and gets them.
/// `false` for another entity.
pub fn set_offers_in_level(level: &mut Level, id: EntityId, offers: MerchantOffers) -> bool {
    let ents = &mut level.entities;
    let Some(m) = ents
        .mob_mut(id)
        .filter(|m| matches!(m.kind, Kind::Villager | Kind::WanderingTrader))
    else {
        return false;
    };
    let s = state_mut(m);
    *s.merchant.offers = Some(offers);
    if let Some(player) = s.merchant.trading_player
        && let Some(p) = ents.player_mut(player)
        && let Some(menu) = p.inventory.container.as_deref_mut()
        && menu.kind == crate::state::menu::container::kind::MenuKind::Merchant
    {
        Game::offers_replaced(menu);
    }
    true
}

/// `getOffers` in the merchant's tick.
fn ensure_offers(t: &mut Tick<'_, '_>) {
    let id = t.id;
    ensure_offers_in(t.level, t.ents, id, t.env.random);
}

/// The `merchant_offers` packet of the merchant's current offers for a menu
/// (`sendMerchantOffers`).
pub fn offers_packet(level: &mut Level, id: EntityId, container_id: i32) -> Option<OffersPacket> {
    let offers = hybrid_gamedata::trading::nbt::to_wire(offers_in_level(level, id)?);
    let m = level.entities.mob(id)?;
    let villager = m.kind == Kind::Villager;
    let s = state(m);
    Some(OffersPacket {
        container_id,
        offers,
        villager_level: if villager { s.villager.level.max(1) } else { 1 },
        villager_xp: if villager { s.merchant.villager_xp } else { 0 },
        show_progress: villager,
        can_restock: villager,
    })
}

/// `Villager.updateSpecialPrices(player)` with the trading player's reputation and Hero of the
/// Village amplifier; whether the trading player must get the offers again.
pub(crate) fn update_special_prices(m: &mut MobData) -> bool {
    if m.kind != Kind::Villager {
        return false;
    }
    let uuid = state(m).merchant.trading_uuid;
    let reputation = super::villager::player_reputation(m, uuid);
    let s = state_mut(m);
    let hero = s
        .merchant
        .trading_hero
        .map_or(0.0, |amp| f64::from(0.3f32 + 0.0625f32 * amp as f32));
    let Some(offers) = s.merchant.offers.as_mut() else {
        return false;
    };
    for offer in &mut offers.0 {
        offer.reset_special_price_diff();
    }
    for offer in &mut offers.0 {
        if reputation != 0 {
            let diff = (reputation as f32 * offer.price_multiplier).floor() as i32;
            offer.add_to_special_price_diff(-diff);
        }
        if hero > 0.0 {
            let reduction = (hero * f64::from(offer.base_cost_a.count)).floor() as i32;
            offer.add_to_special_price_diff(-reduction.max(1));
        }
    }
    s.merchant.trading_player.is_some() && !offers.0.is_empty()
}

/// The UUID and Hero of the Village amplifier of a player.
pub(crate) fn player_facts(ents: &Entities, player: EntityId) -> Option<(u128, Option<i32>)> {
    let uuid = ents.store.get(player)?.uuid();
    let hero = ents.player(player).and_then(|p| {
        p.survival
            .effects
            .amplifier(hybrid_item::effect::MobEffect::HERO_OF_THE_VILLAGE)
    });
    Some((uuid, hero))
}

/// Asks the open merchant menu of `player` to update its result and get the offers again.
fn resend_offers(ents: &mut Entities, player: EntityId) {
    if let Some(p) = ents.player_mut(player)
        && let Some(menu) = p.inventory.container.as_deref_mut()
        && menu.kind == crate::state::menu::container::kind::MenuKind::Merchant
    {
        menu.merchant.update_sell = true;
        menu.merchant.send_offers = true;
    }
}

/// `updateSpecialPrices(getTradingPlayer())` after the villager's gossip changed: a reputation
/// event from the trading player (`about`, `onReputationEventFrom`) or new gossip from another
/// villager (`gossip`, `about` none). The open menu gets the new prices.
pub(crate) fn refresh_prices(ents: &mut Entities, id: EntityId, about: Option<u128>) {
    let Some(player) = ents.mob(id).and_then(|m| state(m).merchant.trading_player) else {
        return;
    };
    let Some((uuid, hero)) = player_facts(ents, player) else {
        return;
    };
    if about.is_some_and(|u| u != uuid) {
        return;
    }
    let Some(m) = ents.mob_mut(id) else {
        return;
    };
    let s = state_mut(m);
    s.merchant.trading_uuid = uuid;
    s.merchant.trading_hero = hero;
    if update_special_prices(m) {
        resend_offers(ents, player);
    }
}

/// `updateSpecialPrices` in the merchant's tick (the player's facts refreshed).
fn update_prices_in_tick(t: &mut Tick<'_, '_>) {
    let Some(player) = state(t.mob_ref()).merchant.trading_player else {
        return;
    };
    if let Some((uuid, hero)) = player_facts(t.ents, player) {
        let s = state_mut(t.mob());
        s.merchant.trading_uuid = uuid;
        s.merchant.trading_hero = hero;
    }
    if update_special_prices(t.mob()) {
        resend_offers(t.ents, player);
    }
}

// --- Restocking ---------------------------------------------------------------------------------

/// `Villager.shouldRestock(level)`.
pub fn should_restock(t: &mut Tick<'_, '_>) -> bool {
    ensure_offers(t);
    let game_time = t.game_time();
    let day = t.cx.env.day_count;
    let s = &mut state_mut(t.mob()).merchant;
    let mut new_day = game_time > s.last_restock + 12000;
    new_day |= s.last_restock_check_day > 0 && day > s.last_restock_check_day;
    s.last_restock_check_day = day;
    if new_day {
        s.last_restock = game_time;
        // `resetNumberOfRestocks`: `catchUpDemand`, then no restocks today.
        catch_up_demand(t);
        state_mut(t.mob()).merchant.restocks_today = 0;
    }
    let s = &state(t.mob_ref()).merchant;
    let allowed =
        s.restocks_today == 0 || (s.restocks_today < 2 && game_time > s.last_restock + 2400);
    allowed
        && s.offers.as_ref().is_some_and(|o| {
            o.0.iter()
                .any(hybrid_gamedata::trading::MerchantOffer::needs_restock)
        })
}

/// `Villager.catchUpDemand`.
fn catch_up_demand(t: &mut Tick<'_, '_>) {
    let missed = 2 - state(t.mob_ref()).merchant.restocks_today;
    if missed > 0 {
        replenish_offers(t.level, t.ents, t.id);
    }
    let s = &mut state_mut(t.mob()).merchant;
    if let Some(offers) = s.offers.as_mut() {
        for _ in 0..missed.max(0) {
            for o in &mut offers.0 {
                o.update_demand();
            }
        }
    }
    update_prices_in_tick(t);
}

/// `Villager.updateDemand`.
pub fn update_demand(t: &mut Tick<'_, '_>) {
    if let Some(offers) = state_mut(t.mob()).merchant.offers.as_mut() {
        for o in &mut offers.0 {
            o.update_demand();
        }
    }
}

/// `Villager.restock()`.
pub fn restock(t: &mut Tick<'_, '_>) {
    ensure_offers(t);
    let game_time = t.game_time();
    let s = &mut state_mut(t.mob()).merchant;
    if let Some(offers) = s.offers.as_mut() {
        for o in &mut offers.0 {
            o.update_demand();
        }
    }
    replenish_offers(t.level, t.ents, t.id);
    update_prices_in_tick(t);
    let s = &mut state_mut(t.mob()).merchant;
    s.last_restock = game_time;
    s.restocks_today += 1;
}

/// `Villager.updateTrades` after a profession or level change (the offers of the new level
/// added; `None` offers are generated on first use anyway).
pub fn update_trades(t: &mut Tick<'_, '_>) {
    if state(t.mob_ref()).merchant.offers.is_none() {
        ensure_offers(t);
        return;
    }
    let (id, pos) = (t.id, t.pos());
    let mut offers = state_mut(t.mob())
        .merchant
        .offers
        .take()
        .unwrap_or_default();
    add_trades(t.level, t.ents, id, pos, &mut offers, t.env.random);
    *state_mut(t.mob()).merchant.offers = Some(offers);
    update_prices_in_tick(t);
}

/// `AbstractVillager.stopTrading` (also when the villager dies or teleports).
pub fn stop_trading(t: &mut Tick<'_, '_>) {
    let trade = &mut state_mut(t.mob()).merchant;
    trade.trading_player = None;
    trade.remote_trade = None;
}

/// `stopTrading` from the merchant menu (`MerchantMenu.removed`).
pub fn stop_trading_in_level(level: &mut Level, id: EntityId) {
    if let Some(m) = level.entities.mob_mut(id) {
        state_mut(m).merchant.trading_player = None;
    }
}

/// Whether a merchant still trades with `player` and lives (`stillValid` without the
/// distance; without a player: with anyone).
pub fn still_trading(level: &Level, id: EntityId, player: Option<EntityId>) -> bool {
    level.entities.mob(id).is_some_and(|m| {
        let trading = state(m).merchant.trading_player;
        m.is_alive() && trading.is_some() && (player.is_none() || trading == player)
    })
}

// --- Trading in the menu -------------------------------------------------------------------------

/// `makeSound(sound)` of a merchant in the level (volume 1, the voice pitch).
fn sound_in_level(level: &mut Level, id: EntityId, sound: &str) {
    let Some(pos) = level.entities.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some(m) = level.entities.mob_mut(id) else {
        return;
    };
    if m.silent {
        return;
    }
    let volume = crate::mob::fam::mob_sound_volume(m);
    let a = m.random.next_float();
    let b = m.random.next_float();
    let pitch = if m.baby {
        (a - b) * 0.2 + 1.5
    } else {
        (a - b) * 0.2 + 1.0
    };
    let sound = hybrid_data::registry::SOUND_EVENT.id(sound).unwrap_or(0);
    level.play_sound(
        None,
        pos.x,
        pos.y,
        pos.z,
        sound,
        crate::output::SOUND_NEUTRAL,
        volume,
        pitch,
    );
}

/// `getTradeUpdatedSound(valid)`.
fn trade_updated_sound(kind: Kind, valid: bool) -> &'static str {
    match (kind, valid) {
        (Kind::WanderingTrader, true) => names::sound_event::ENTITY_WANDERING_TRADER_YES,
        (Kind::WanderingTrader, false) => names::sound_event::ENTITY_WANDERING_TRADER_NO,
        (_, true) => names::sound_event::ENTITY_VILLAGER_YES,
        (_, false) => names::sound_event::ENTITY_VILLAGER_NO,
    }
}

/// `notifyTradeUpdated(result)`: a yes or no at most once a second.
pub fn notify_trade_updated_in_level(level: &mut Level, id: EntityId, result: &ItemStack) {
    let Some(m) = level.entities.mob_mut(id) else {
        return;
    };
    if m.ambient_sound_time <= -AMBIENT_INTERVAL + 20 {
        return;
    }
    m.ambient_sound_time = -AMBIENT_INTERVAL;
    let sound = trade_updated_sound(m.kind, !result.is_empty());
    sound_in_level(level, id, sound);
}

/// `notifyTrade(offer)` with `rewardTradeXp`: the offer is used, the merchant gains experience
/// (a villager may level up) and an orb pops. Paper's `PlayerTradeEvent` decides
/// `(reward_exp, increase_uses)`: without the first nothing of `rewardTradeXp` happens,
/// without the second the use is not counted. Returns whether the trading player must get the
/// offers again (a new level brought new offers).
pub fn notify_trade_in_level(
    level: &mut Level,
    id: EntityId,
    offer: usize,
    _player_pos: Vec3,
    (reward_exp, increase_uses): (bool, bool),
) -> bool {
    let Some(pos) = level.entities.store.get(id).map(|e| e.pos()) else {
        return false;
    };
    let cause = trade_orb_cause(&level.entities, id);
    let Some(m) = level.entities.mob_mut(id) else {
        return false;
    };
    let kind = m.kind;
    let (xp, reward) = {
        let Some(o) = state_mut(m)
            .merchant
            .offers
            .as_mut()
            .and_then(|o| o.0.get_mut(offer))
        else {
            return false;
        };
        if increase_uses {
            o.increase_uses();
        }
        (o.xp, o.reward_exp)
    };
    m.ambient_sound_time = -AMBIENT_INTERVAL;
    if !reward_exp {
        return false;
    }
    let orb = Vec3::new(pos.x, pos.y + 0.5, pos.z);
    if kind == Kind::WanderingTrader {
        // `WanderingTrader.rewardTradeXp`.
        if reward {
            let pop = 3 + m.random.next_int_bounded(4);
            pop_orb(level, orb, pop, cause);
        }
        return false;
    }
    // `Villager.rewardTradeXp`.
    let mut pop = 3 + m.random.next_int_bounded(4);
    let s = state_mut(m);
    s.merchant.villager_xp += xp;
    s.merchant.last_traded_player = s.merchant.trading_player;
    let lvl = s.villager.level;
    let level_up = (1..5).contains(&lvl)
        && usize::try_from(lvl)
            .ok()
            .and_then(|l| LEVEL_XP.get(l))
            .is_some_and(|&max| s.merchant.villager_xp >= max);
    let mut resend = false;
    if level_up {
        // `increaseMerchantCareer`: the next level and its offers, then regeneration.
        s.villager.level = lvl + 1;
        let mut offers = s.merchant.offers.take().unwrap_or_default();
        let mut ents = std::mem::take(&mut level.entities);
        let mut random = level.lend_random();
        add_trades(level, &ents, id, pos, &mut offers, &mut random);
        search_next_level(level, &ents, id, &mut random);
        level.restore_random(random);
        if let Some(m) = ents.mob_mut(id) {
            *state_mut(m).merchant.offers = Some(offers);
            resend = update_special_prices(m);
            crate::effect::living::add_to_mob(
                level.game_data(),
                m,
                hybrid_item::effect::EffectInstance::new(
                    hybrid_item::effect::MobEffect::REGENERATION,
                    200,
                    0,
                ),
            );
        }
        level.entities = ents;
        pop += 5;
    }
    if reward {
        pop_orb(level, orb, pop, cause);
    }
    resend
}

/// `addFreshEntity(new ExperienceOrb(level, x, y, z, popXp))`: one orb of the whole value, not
/// split or merged like `ExperienceOrb.award`.
fn pop_orb(level: &mut Level, pos: Vec3, value: i32, cause: crate::output::OrbCause) {
    let seeds = level.seeds.clone();
    level.with_spawn_world(|entities, level, network_ids| {
        entities.with_orb_cause(cause, |entities| {
            Game::experience_orb_spawn(&seeds, entities, level, network_ids, pos, Vec3::ZERO, value)
        });
    });
}

/// The cause of a trade's orbs: the merchant and its trading player.
fn trade_orb_cause(ents: &Entities, id: EntityId) -> crate::output::OrbCause {
    let uuid = |e: EntityId| ents.store.get(e).map_or(0, |e| e.uuid());
    let player = ents
        .mob(id)
        .and_then(|m| state(m).merchant.trading_player)
        .map_or(0, uuid);
    crate::output::orb_cause(
        crate::hooks::codes::xp_orb_reason::VILLAGER_TRADE,
        uuid(id),
        player,
    )
}

// --- Starting a trade ----------------------------------------------------------------------------

/// The title of the trading screen (`getDisplayName`): the custom name, else the profession
/// (`getTypeName`) or the type.
fn title(m: &MobData) -> hybrid_protocol::text::Component {
    if let Some(name) = m
        .custom_name
        .as_deref()
        .and_then(crate::mob::nbt::component_tag)
    {
        return hybrid_protocol::text::Component::from_nbt(&name);
    }
    let key =
        super::villager::type_name_key(m).unwrap_or_else(|| m.kind.translation_key().to_owned());
    hybrid_protocol::text::Component::translatable(key, Vec::new())
}

/// `setUnhappy`: the head of the merchant `id` shakes for two seconds with a no.
pub fn set_unhappy(ents: &mut Entities, env: &mut Env<'_>, id: EntityId) {
    if let Some(m) = ents.mob_mut(id) {
        state_mut(m).merchant.unhappy_counter = 40;
    }
    crate::mob::combat::mob_sound(ents, env, id, names::sound_event::ENTITY_VILLAGER_NO);
}

/// `Villager.mobInteract` / `WanderingTrader.mobInteract`: opens the trading screen.
pub fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
    let target = ix.target;
    let Some(m) = ix.ents.mob(target) else {
        return Interaction::Pass;
    };
    let kind = m.kind;
    let spawn_egg = ix.stack.item == hybrid_data::item::ids::VILLAGER_SPAWN_EGG.0;
    let sleeping = ix
        .ents
        .store
        .get(target)
        .is_some_and(|e| e.pose() == Pose::Sleeping);
    let trading =
        state(m).merchant.trading_player.is_some() || state(m).merchant.remote_trade.is_some();
    if spawn_egg || !m.is_alive() || trading || (kind == Kind::Villager && sleeping) {
        return Interaction::Pass;
    }
    if m.baby {
        if kind == Kind::WanderingTrader {
            return Interaction::Pass;
        }
        set_unhappy(ix.ents, ix.env, ix.target);
        return Interaction::Success;
    }
    ensure_offers_in(ix.level, ix.ents, target, ix.env.random);
    let no_offers = ix.ents.mob(target).is_none_or(|m| {
        state(m)
            .merchant
            .offers
            .as_ref()
            .is_none_or(|o| o.0.is_empty())
    });
    if ix.hand == hybrid_protocol::packets::play::serverbound::Hand::MainHand {
        if no_offers && kind == Kind::Villager {
            set_unhappy(ix.ents, ix.env, ix.target);
        }
        if let Some(p) = ix.ents.player_mut(ix.player) {
            p.stats.award(crate::stats::custom::TALKED_TO_VILLAGER, 1);
        }
    }
    if no_offers {
        return Interaction::Consume;
    }
    // `startTrading`: special prices, the trading player, the screen.
    let player = ix.player;
    let facts = player_facts(ix.ents, player);
    let Some(m) = ix.ents.mob_mut(target) else {
        return Interaction::Pass;
    };
    {
        let s = state_mut(m);
        if let Some((uuid, hero)) = facts {
            s.merchant.trading_uuid = uuid;
            s.merchant.trading_hero = hero;
        }
        s.merchant.trading_player = Some(player);
    }
    update_special_prices(m);
    let title = title(m);
    search_next_level(ix.level, ix.ents, target, ix.env.random);
    let pos = ix
        .ents
        .store
        .get(target)
        .map_or(Vec3::default(), |e| e.pos());
    ix.cx
        .menus
        .push(crate::state::menu::container::MenuRequest {
            player: Some(player),
            menu: crate::state::menu::container::kind::MenuKind::Merchant,
            storage: crate::state::menu::container::Storage::Merchant(target),
            title,
            pos: hybrid_base::BlockPos::containing(pos.x, pos.y, pos.z),
            block: hybrid_data::block::BlockId(0),
        });
    Interaction::Success
}

/// Why [`open_for_plugin`] opened no trading screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenTradeError {
    /// The entity is no villager or wandering trader of the level.
    NotMerchant,
    /// The merchant trades with a player already (and no `force`).
    Trading,
}

/// Paper's `HumanEntity.openMerchant(villager, force)`: the trading screen of the villager or
/// wandering trader `target` opens for `player` with its offers (`setTradingPlayer` and
/// `openTradingScreen` with the villager's level), without the checks, statistics and special
/// prices of the interaction. With `force` the player trading with it now leaves its screen
/// first.
///
/// # Errors
/// [`OpenTradeError`] when the target trades no offers or trades already.
pub fn open_for_plugin(
    level: &mut Level,
    target: EntityId,
    player: EntityId,
    force: bool,
) -> Result<(), OpenTradeError> {
    open_named_trade(level, target, player, force, None)
}

/// Opens a merchant session using a caller-supplied title.
///
/// # Errors
/// Returns the same ownership failures as [`open_for_plugin`].
pub fn open_named_trade(
    level: &mut Level,
    target: EntityId,
    player: EntityId,
    force: bool,
    custom: Option<hybrid_protocol::text::Component>,
) -> Result<(), OpenTradeError> {
    let m = level
        .entities
        .mob(target)
        .filter(|m| m.is_alive() && matches!(m.kind, Kind::Villager | Kind::WanderingTrader))
        .ok_or(OpenTradeError::NotMerchant)?;
    if state(m).merchant.remote_trade.is_some() {
        return Err(OpenTradeError::Trading);
    }
    if let Some(trader) = state(m).merchant.trading_player {
        if !force {
            return Err(OpenTradeError::Trading);
        }
        Game::close_for(level, trader);
        stop_trading_in_level(level, target);
    }
    let _ = offers_in_level(level, target);
    let facts = player_facts(&level.entities, player);
    let Some(m) = level.entities.mob_mut(target) else {
        return Err(OpenTradeError::NotMerchant);
    };
    let s = state_mut(m);
    if let Some((uuid, hero)) = facts {
        s.merchant.trading_uuid = uuid;
        s.merchant.trading_hero = hero;
    }
    s.merchant.trading_player = Some(player);
    update_special_prices(m);
    let title = custom.unwrap_or_else(|| title(m));
    let pos = level
        .entities
        .store
        .get(target)
        .map_or(Vec3::default(), |e| e.pos());
    let request = crate::state::menu::container::MenuRequest {
        player: Some(player),
        menu: crate::state::menu::container::kind::MenuKind::Merchant,
        storage: crate::state::menu::container::Storage::Merchant(target),
        title,
        pos: hybrid_base::BlockPos::containing(pos.x, pos.y, pos.z),
        block: hybrid_data::block::BlockId(0),
    };
    Game::open_requests(level, vec![request]);
    Ok(())
}

/// The sound of the merchant's ambient sound while trading (`getAmbientSound`).
pub fn ambient_sound(m: &MobData) -> &'static str {
    let trading =
        state(m).merchant.trading_player.is_some() || state(m).merchant.remote_trade.is_some();
    match (m.kind, trading) {
        (Kind::WanderingTrader, true) => names::sound_event::ENTITY_WANDERING_TRADER_TRADE,
        (Kind::WanderingTrader, false) => names::sound_event::ENTITY_WANDERING_TRADER_AMBIENT,
        (_, true) => names::sound_event::ENTITY_VILLAGER_TRADE,
        (_, false) => names::sound_event::ENTITY_VILLAGER_AMBIENT,
    }
}

/// Writes merchant offers as the `Offers` tag (`MerchantOffers.CODEC`); zombie villagers keep
/// the offers of the villager they were.
pub fn save_offers(offers: &hybrid_gamedata::trading::MerchantOffers, out: &mut Compound) {
    out.insert(
        "Offers",
        hybrid_gamedata::trading::nbt::offers_to_nbt(offers),
    );
}

/// Reads the `Offers` tag (`None` without one).
pub fn load_offers(tag: &Compound) -> Option<hybrid_gamedata::trading::MerchantOffers> {
    match tag.get("Offers") {
        Some(hybrid_nbt::Tag::Compound(c)) => {
            Some(hybrid_gamedata::trading::nbt::offers_from_nbt(c))
        }
        _ => None,
    }
}
