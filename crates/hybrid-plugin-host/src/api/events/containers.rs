//! The typed records of the events of vehicles, menus, crafting and containers
//! (`hybrid.events` 1.5) that the server fires as a [`GameEvent`] named by its kind:
//! which field of the generic record goes where, and which changes of the handlers go back.
//!
//! The fields per kind (out: what the hook point reads back):
//! - `VEHICLE_CREATE`: `entity` the vehicle, `player` the placing player (0 for none).
//! - `VEHICLE_DAMAGE`, `VEHICLE_DESTROY`: `entity` the vehicle, `other` the attacker, `key` the
//!   damage type, `amount` the damage (out for `VEHICLE_DAMAGE`).
//! - `VEHICLE_MOVE`: `entity` the vehicle, `from` and `to`.
//! - `VEHICLE_UPDATE`: `entity` the vehicle.
//! - `VEHICLE_BLOCK_COLLISION`: `entity` the vehicle, `pos` the block, `to.pos` the velocity.
//! - `VEHICLE_ENTITY_COLLISION`: `entity` the vehicle, `other` the entity, `flags` the
//!   `vehicle_collision` bits (out).
//! - `PREPARE_RESULT`: `entity` the player, `key` the menu type, `item` the result (`item_out`).
//! - `TRADE_RESULT_UPDATE`: `entity` the player, `key` `minecraft:merchant`, `item` the result.
//! - `ENCHANT_PREPARE`: `entity` the player, `pos` the table, `item` the item, `value` the
//!   bookshelves, `text` the offers as `enchantment level cost;...` (an empty enchantment for
//!   none; a changed list goes back as the text in the same form).
//! - `FURNACE_START_SMELT`, `CAMPFIRE_START`, `BREWING_START`: `pos`, `state`, `item` the
//!   input, `key` the recipe, `value` the ticks (out).
//! - `CAMPFIRE_COOK`: `pos`, `state`, `other_item` the input, `item` the result (`item_out`).
//! - `BREWING_FUEL`: `pos`, `item` the fuel, `value` the power (out), `flags` 1 consume (out).
//! - `INVENTORY_PICKUP_ITEM`: `from.pos` the hopper's centre or minecart's position, `entity`
//!   the hopper minecart (0 for a hopper), `other` the item entity, `item` its stack.
//! - `HOPPER_SEARCH`: `pos` the hopper, `to.pos` the block searched (out), `flags` the
//!   `hopper_search` bits (out).
//! - `MENU_LOCK`: `entity` the player, `pos` the block, `flags` 1 allowed, 2 notify (out).
//! - `CRAFTER_CRAFT`: `pos`, `key` the recipe, `item` the result (`item_out`).
//! - `INVENTORY_CREATIVE`: `entity` the player, `value` the slot, `item` the stack
//!   (`item_out`).
//! - `TRADE_SELECT`: `entity` the player, `other` the merchant, `value` the index.
//! - `PLAYER_TRADE`: `entity` the player, `other` the merchant, `value` the index, `text` the
//!   offer SNBT, `flags` 1 reward experience, 2 increase uses (out).
//! - `VILLAGER_ACQUIRE_TRADE`, `VILLAGER_REPLENISH_TRADE`: `entity` the merchant,
//!   `entity_type` its type, `value` the index, `text` the offer SNBT (a replaced one goes back
//!   as the text).
//! - `INVENTORY_SLOT_CHANGE`, `ARMOR_CHANGE`: `entity` the player, `value` the slot,
//!   `other_item` the old stack, `item` the new one, `flags` 1 advancements (out).
//! - `RECIPE_DISCOVER`: `entity` the player, `key` the recipe, `flags` 1 notify (out).
//! - `MENU_SELECT`: `entity` the player, `key` the menu type, `value` the index, `text` the
//!   recipe or pattern (a replaced one goes back as the text).
//! - `BEACON_EFFECT`: `entity` the player, `pos`, `text` `primary;secondary` (effect ids, empty
//!   for none; changed ones go back as the text in the same form), `flags` 1 consume (out).
//! - `BUNDLE_SELECT`: `entity` the player, `cause` the slot, `item` the bundle, `extra` the
//!   previous index, `value` the selected index (out).
//! - `ANVIL_DAMAGE`: `entity` the player, `pos`, `state`, `value` the damage (out).
//! - `LECTERN_TAKE`, `LECTERN_INSERT`, `LECTERN_PAGE`: `entity` the player, `pos`, `item` the
//!   book (`item_out` for `LECTERN_INSERT`), `extra` the page, `value` the new page (out).

use std::fmt::Write as _;

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{BlockPos, ItemsMut, Key, Location, Uuid, Vec3, key};

use super::convert::Conv;
use crate::events::bus::{Handlers, record};
use crate::events::{GameEvent, NewText, TextSlot};

fn u(id: u128) -> Uuid {
    Uuid::from_u128(id)
}

fn pos([x, y, z]: [i32; 3]) -> BlockPos {
    BlockPos { x, y, z }
}

fn v3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3 { x, y, z }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "block coordinates written as floats"
)]
fn block_of([x, y, z]: [f64; 3]) -> BlockPos {
    BlockPos {
        x: x.floor() as i32,
        y: y.floor() as i32,
        z: z.floor() as i32,
    }
}

fn int(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

fn bool_of(flags: u32, bit: u32) -> u32 {
    u32::from(flags & bit != 0)
}

fn with_bit(flags: u32, bit: u32, on: u32) -> u32 {
    if on != 0 { flags | bit } else { flags & !bit }
}

fn s(text: &str) -> hybrid_abi::Str {
    hybrid_abi::Str::new(text)
}

/// Takes back a stack a handler replaced or changed.
fn take_item(
    e: &mut GameEvent<'_>,
    conv: &Conv,
    before: Option<&str>,
    after: hybrid_abi::ItemStack,
) {
    let now = conv.snbt(after);
    if now.as_deref() != before {
        e.item_out = Some(now.unwrap_or_else(|| "{}".to_owned()));
    }
}

/// Builds the record of `e.kind` (a vehicle or inventory event), runs `h`
/// on it and takes back the handlers' changes.
pub(crate) fn fire(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    if e.kind >> 8 == 4 {
        vehicle(e, c, conv, h);
        return;
    }
    match e.kind {
        event::PREPARE_RESULT => {
            let result = conv.item(e.item);
            let before = conv.snbt(result);
            let r = record!(
                h,
                c,
                event::PREPARE_RESULT,
                ev::ResultPrepareEvent {
                    player: u(e.entity),
                    menu_type: s(e.key),
                    result
                }
            );
            take_item(e, conv, before.as_deref(), r.result);
        }
        event::TRADE_RESULT_UPDATE => {
            let result = conv.item(e.item);
            record!(
                h,
                c,
                event::TRADE_RESULT_UPDATE,
                ev::ResultPrepareEvent {
                    player: u(e.entity),
                    menu_type: s(e.key),
                    result
                }
            );
        }
        event::ENCHANT_PREPARE => enchant_prepare(e, text, c, conv, h),
        event::FURNACE_START_SMELT | event::CAMPFIRE_START | event::BREWING_START => {
            let (state, input) = (conv.state_or(e.block_state, e.state), conv.item(e.item));
            let world = conv.world(e.world);
            let r = record!(
                h,
                c,
                e.kind,
                ev::CookStartEvent {
                    world,
                    pos: pos(e.pos),
                    state,
                    input,
                    recipe: s(e.key),
                    ticks: int(e.value)
                }
            );
            e.value = i64::from(r.ticks);
        }
        event::CAMPFIRE_COOK => {
            let (state, input, result) = (
                conv.state_or(e.block_state, e.state),
                conv.item(e.other_item),
                conv.item(e.item),
            );
            let (world, before) = (conv.world(e.world), conv.snbt(result));
            let r = record!(
                h,
                c,
                event::CAMPFIRE_COOK,
                ev::SmeltEvent {
                    world,
                    pos: pos(e.pos),
                    state,
                    input,
                    result
                }
            );
            take_item(e, conv, before.as_deref(), r.result);
        }
        event::BREWING_FUEL => {
            let (world, fuel) = (conv.world(e.world), conv.item(e.item));
            let r = record!(
                h,
                c,
                event::BREWING_FUEL,
                ev::BrewFuelEvent {
                    world,
                    pos: pos(e.pos),
                    fuel,
                    power: int(e.value),
                    consume: bool_of(e.flags, 1)
                }
            );
            e.value = i64::from(r.power);
            e.flags = with_bit(e.flags, 1, r.consume);
        }
        _ => containers(e, text, c, conv, h),
    }
}

fn vehicle(e: &mut GameEvent<'_>, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) {
    let vehicle = u(e.entity);
    match e.kind {
        event::VEHICLE_CREATE | event::VEHICLE_UPDATE => {
            let passenger = if e.kind == event::VEHICLE_CREATE {
                u(e.player)
            } else {
                Uuid::NIL
            };
            record!(h, c, e.kind, ev::VehicleEvent { passenger, vehicle });
        }
        event::VEHICLE_DAMAGE | event::VEHICLE_DESTROY => {
            let r = record!(
                h,
                c,
                e.kind,
                ev::VehicleDamageEvent {
                    vehicle,
                    attacker: u(e.other),
                    damage_type: Conv::key(e.key),
                    damage: e.amount,
                    direct: u(e.source)
                }
            );
            if e.kind == event::VEHICLE_DAMAGE && r.damage.is_finite() {
                e.amount = r.damage.max(0.0);
            }
        }
        event::VEHICLE_MOVE => {
            let (from, to): (Location, Location) = (conv.location(e.from), conv.location(e.to));
            record!(
                h,
                c,
                event::VEHICLE_MOVE,
                ev::VehicleMoveEvent { vehicle, from, to }
            );
        }
        event::VEHICLE_BLOCK_COLLISION => {
            record!(
                h,
                c,
                event::VEHICLE_BLOCK_COLLISION,
                ev::VehicleBlockEvent {
                    vehicle,
                    pos: pos(e.pos),
                    velocity: v3(e.to.pos)
                }
            );
        }
        event::VEHICLE_ENTITY_COLLISION => {
            let r = record!(
                h,
                c,
                event::VEHICLE_ENTITY_COLLISION,
                ev::VehicleCollisionEvent {
                    vehicle,
                    entity: u(e.other),
                    flags: e.flags
                }
            );
            e.flags = r.flags;
        }
        _ => {}
    }
}

fn containers(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    match e.kind {
        event::INVENTORY_PICKUP_ITEM => {
            let (world, item) = (conv.world(e.world), conv.item(e.item));
            record!(
                h,
                c,
                event::INVENTORY_PICKUP_ITEM,
                ev::ContainerPickupEvent {
                    world,
                    pos: v3(e.from.pos),
                    minecart: u(e.entity),
                    entity: u(e.other),
                    item
                }
            );
        }
        event::HOPPER_SEARCH => {
            let world = conv.world(e.world);
            let r = record!(
                h,
                c,
                event::HOPPER_SEARCH,
                ev::HopperSearchEvent {
                    world,
                    pos: pos(e.pos),
                    search: block_of(e.to.pos),
                    flags: e.flags
                }
            );
            e.to.pos = [
                f64::from(r.search.x),
                f64::from(r.search.y),
                f64::from(r.search.z),
            ];
            e.flags = r.flags;
        }
        event::MENU_LOCK => {
            let world = conv.world(e.world);
            let r = record!(
                h,
                c,
                event::MENU_LOCK,
                ev::MenuLockEvent {
                    player: u(e.entity),
                    world,
                    pos: pos(e.pos),
                    allowed: bool_of(e.flags, 1),
                    notify: bool_of(e.flags, 2)
                }
            );
            e.flags = with_bit(with_bit(0, 1, r.allowed), 2, r.notify);
        }
        event::CRAFTER_CRAFT => {
            let (world, result) = (conv.world(e.world), conv.item(e.item));
            let before = conv.snbt(result);
            let r = record!(
                h,
                c,
                event::CRAFTER_CRAFT,
                ev::CrafterCraftEvent {
                    world,
                    pos: pos(e.pos),
                    recipe: s(e.key),
                    result
                }
            );
            take_item(e, conv, before.as_deref(), r.result);
        }
        event::INVENTORY_CREATIVE => {
            let item = conv.item(e.item);
            let before = conv.snbt(item);
            let r = record!(
                h,
                c,
                event::INVENTORY_CREATIVE,
                ev::CreativeSlotEvent {
                    player: u(e.entity),
                    slot: int(e.value),
                    item
                }
            );
            take_item(e, conv, before.as_deref(), r.item);
        }
        event::TRADE_SELECT => {
            record!(
                h,
                c,
                event::TRADE_SELECT,
                ev::TradeSelectEvent {
                    player: u(e.entity),
                    merchant: u(e.other),
                    index: int(e.value)
                }
            );
        }
        _ => trades(e, text, c, conv, h),
    }
}

fn trades(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    match e.kind {
        event::PLAYER_TRADE => {
            let r = record!(
                h,
                c,
                event::PLAYER_TRADE,
                ev::PlayerTradeEvent {
                    player: u(e.entity),
                    merchant: u(e.other),
                    index: int(e.value),
                    trade: s(e.text),
                    reward_exp: bool_of(e.flags, 1),
                    increase_uses: bool_of(e.flags, 2)
                }
            );
            e.flags = with_bit(with_bit(e.flags, 1, r.reward_exp), 2, r.increase_uses);
        }
        event::VILLAGER_ACQUIRE_TRADE | event::VILLAGER_REPLENISH_TRADE => {
            record!(
                h,
                c,
                e.kind,
                ev::TradeEvent {
                    merchant: u(e.entity),
                    kind: Conv::key(e.entity_type),
                    index: int(e.value),
                    trade: s(e.text),
                    trade_out: text.out()
                }
            );
        }
        event::INVENTORY_SLOT_CHANGE | event::ARMOR_CHANGE => {
            let (old_item, new_item) = (conv.item(e.other_item), conv.item(e.item));
            let r = record!(
                h,
                c,
                e.kind,
                ev::SlotChangeEvent {
                    player: u(e.entity),
                    slot: int(e.value),
                    old_item,
                    new_item,
                    advancements: bool_of(e.flags, 1)
                }
            );
            e.flags = with_bit(e.flags, 1, r.advancements);
        }
        event::RECIPE_DISCOVER => {
            let r = record!(
                h,
                c,
                event::RECIPE_DISCOVER,
                ev::RecipeDiscoverEvent {
                    player: u(e.entity),
                    recipe: s(e.key),
                    notify: bool_of(e.flags, 1)
                }
            );
            e.flags = with_bit(e.flags, 1, r.notify);
        }
        _ => menus(e, text, c, conv, h),
    }
}

fn menus(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let player = u(e.entity);
    match e.kind {
        event::MENU_SELECT => {
            record!(
                h,
                c,
                event::MENU_SELECT,
                ev::MenuSelectEvent {
                    player,
                    menu_type: s(e.key),
                    index: int(e.value),
                    key: s(e.text),
                    key_out: text.out()
                }
            );
        }
        event::BEACON_EFFECT => beacon(e, text, c, h),
        event::BUNDLE_SELECT => {
            let bundle = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::BUNDLE_SELECT,
                ev::BundleSelectEvent {
                    player,
                    slot: i32::try_from(e.cause).unwrap_or(-1),
                    bundle,
                    previous: int(e.extra),
                    selected: int(e.value)
                }
            );
            e.value = i64::from(r.selected);
        }
        event::ANVIL_DAMAGE => {
            let state = conv.state_or(e.block_state, e.state);
            let r = record!(
                h,
                c,
                event::ANVIL_DAMAGE,
                ev::AnvilDamageEvent {
                    player,
                    pos: pos(e.pos),
                    state,
                    damage: int(e.value)
                }
            );
            e.value = i64::from(r.damage.clamp(0, 3));
        }
        event::LECTERN_TAKE | event::LECTERN_INSERT | event::LECTERN_PAGE => {
            let book = conv.item(e.item);
            let before = conv.snbt(book);
            let r = record!(
                h,
                c,
                e.kind,
                ev::LecternEvent {
                    player,
                    pos: pos(e.pos),
                    book,
                    page: int(e.extra),
                    new_page: int(e.value)
                }
            );
            e.value = i64::from(r.new_page);
            if e.kind == event::LECTERN_INSERT {
                take_item(e, conv, before.as_deref(), r.book);
            }
        }
        _ => {}
    }
}

/// `ENCHANT_PREPARE`: the offers as an array handlers change in place.
fn enchant_prepare(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let mut offers = enchant_offers(e.text);
    let before = offers.clone();
    let item = conv.item(e.item);
    record!(
        h,
        c,
        event::ENCHANT_PREPARE,
        ev::EnchantPrepareEvent {
            player: u(e.entity),
            pos: pos(e.pos),
            item,
            bonus: int(e.value),
            offers: ItemsMut {
                ptr: offers.as_mut_ptr(),
                len: offers.len()
            },
        }
    );
    let same = offers
        .iter()
        .zip(&before)
        .all(|(a, b)| a.enchantment == b.enchantment && a.level == b.level && a.cost == b.cost);
    if !same {
        let mut out = String::new();
        for (i, o) in offers.iter().enumerate() {
            if i > 0 {
                out.push(';');
            }
            let name = crate::api::keys::name(o.enchantment).unwrap_or("");
            let _ = write!(out, "{name} {} {}", o.level, o.cost);
        }
        text.set(NewText::Plain(out));
    }
}

/// The offers of `enchantment level cost;...` (three; missing ones are no offer).
fn enchant_offers(text: &str) -> Vec<ev::EnchantOffer> {
    let mut offers: Vec<ev::EnchantOffer> = text
        .split(';')
        .take(3)
        .map(|o| {
            let mut it = o.split(' ');
            let name = it.next().unwrap_or("");
            let mut n = || it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let (level, cost) = (n(), n());
            ev::EnchantOffer {
                enchantment: if name.is_empty() {
                    key::NONE
                } else {
                    Conv::key(name)
                },
                level,
                cost,
            }
        })
        .collect();
    while offers.len() < 3 {
        offers.push(ev::EnchantOffer {
            enchantment: key::NONE,
            level: 0,
            cost: 0,
        });
    }
    offers
}

/// `BEACON_EFFECT`: the effects from `primary;secondary`; changed ones go back as the text.
fn beacon(e: &mut GameEvent<'_>, text: &mut TextSlot, c: &mut bool, h: Handlers<'_>) {
    let (primary, secondary) = e.text.split_once(';').unwrap_or((e.text, ""));
    let key_of = |n: &str| -> Key {
        if n.is_empty() {
            key::NONE
        } else {
            Conv::key(n)
        }
    };
    let (p0, s0) = (key_of(primary), key_of(secondary));
    let r = record!(
        h,
        c,
        event::BEACON_EFFECT,
        ev::BeaconEffectEvent {
            player: u(e.entity),
            pos: pos(e.pos),
            primary: p0,
            secondary: s0,
            consume: bool_of(e.flags, 1)
        }
    );
    e.flags = with_bit(e.flags, 1, r.consume);
    if r.primary != p0 || r.secondary != s0 {
        let name = |k: Key| crate::api::keys::name(k).unwrap_or("");
        text.set(NewText::Plain(format!(
            "{};{}",
            name(r.primary),
            name(r.secondary)
        )));
    }
}
