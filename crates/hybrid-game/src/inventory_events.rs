//! Hook points of the vehicle, menu, crafting and container events
//!. The hooks name them by their kind and fill the generic
//! [`Event`] as the plugin host's `containers` documents per kind. Each helper asks
//! [`GameHooks::wants`] first, so nothing is built while no plugin listens: on hot paths
//! (vehicle ticks, hoppers) check `wants_*` (or `Level::hooks_for`) before gathering anything.

use crate::hooks::EventKind;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;

use crate::hooks::{Event, GameHooks, HookWorld, Place, item_snbt, parse_item};
use crate::item::ItemStack;

/// A stack a handler put in place of the event's (`None`: unchanged or bad SNBT).
fn item_out(ev: &Event) -> Option<ItemStack> {
    ev.item_out.as_deref().and_then(parse_item)
}

fn clamp_i32(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

// Vehicles.

/// Whether a plugin listens to `kind`; for hot paths before anything is gathered.
pub fn wants(hooks: &dyn GameHooks, kind: crate::hooks::EventKind) -> bool {
    hooks.wants(kind)
}

/// `VehicleCreateEvent`: the boat or minecart `vehicle` is about to enter the world, placed
/// by `player` (0 for none). `false` cancels it (it is not added, an item stays).
pub fn vehicle_create(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    vehicle: u128,
    vehicle_type: &str,
    player: u128,
    data: &mut hybrid_nbt::Compound,
) -> bool {
    if !hooks.wants(EventKind::VehicleCreate) {
        return true;
    }
    let mut event = Event {
        entity: vehicle,
        entity_type: vehicle_type.to_owned(),
        player,
        ..Event::new(EventKind::VehicleCreate)
    };
    hooks.event_spawn(world, &mut event, data);
    !event.cancelled
}

/// `VehicleDamageEvent`: `vehicle` is about to take `damage` of `damage_type` from `attacker`
/// by `direct` (its projectile or itself; 0 for none). The damage to apply, `None` when cancelled.
pub fn vehicle_damage(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    vehicle: u128,
    vehicle_type: &str,
    (attacker, direct): (u128, u128),
    damage_type: &str,
    damage: f32,
) -> Option<f32> {
    if !hooks.wants(EventKind::VehicleDamage) {
        return Some(damage);
    }
    let mut ev = Event {
        entity: vehicle,
        entity_type: vehicle_type.to_owned(),
        other: attacker,
        source: direct,
        key: damage_type.to_owned(),
        amount: f64::from(damage),
        ..Event::new(EventKind::VehicleDamage)
    };
    hooks.event(world, &mut ev);
    #[allow(clippy::cast_possible_truncation, reason = "damage is f32 in Vanilla")]
    (!ev.cancelled).then_some(ev.amount as f32)
}

/// `VehicleDestroyEvent`: `vehicle` is about to break from `damage` of `damage_type` by
/// `attacker` and `direct`, as in [`vehicle_damage`]. `false` cancels it: it stays.
pub fn vehicle_destroy(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    vehicle: u128,
    vehicle_type: &str,
    (attacker, direct): (u128, u128),
    damage_type: &str,
    damage: f32,
) -> bool {
    if !hooks.wants(EventKind::VehicleDestroy) {
        return true;
    }
    hooks.cancellable(
        world,
        Event {
            entity: vehicle,
            entity_type: vehicle_type.to_owned(),
            other: attacker,
            source: direct,
            key: damage_type.to_owned(),
            amount: f64::from(damage),
            ..Event::new(EventKind::VehicleDestroy)
        },
    )
}

/// `VehicleMoveEvent`: `vehicle` moved from `from` to `to` this tick (check
/// `wants(hooks, VEHICLE_MOVE)` before building the places).
pub fn vehicle_move(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    vehicle: u128,
    vehicle_type: &str,
    from: Place,
    to: Place,
) {
    if !hooks.wants(EventKind::VehicleMove) {
        return;
    }
    let mut ev = Event {
        entity: vehicle,
        entity_type: vehicle_type.to_owned(),
        from,
        to,
        ..Event::new(EventKind::VehicleMove)
    };
    hooks.event(world, &mut ev);
}

/// `VehicleUpdateEvent`: `vehicle` ticks.
pub fn vehicle_update(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    vehicle: u128,
    vehicle_type: &str,
) {
    if !hooks.wants(EventKind::VehicleUpdate) {
        return;
    }
    let mut ev = Event {
        entity: vehicle,
        entity_type: vehicle_type.to_owned(),
        ..Event::new(EventKind::VehicleUpdate)
    };
    hooks.event(world, &mut ev);
}

/// `VehicleBlockCollisionEvent`: `vehicle` ran into the block at `pos` with `velocity`.
pub fn vehicle_block_collision(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    vehicle: u128,
    vehicle_type: &str,
    pos: BlockPos,
    velocity: Vec3,
) {
    if !hooks.wants(EventKind::VehicleBlockCollision) {
        return;
    }
    let mut ev = Event {
        entity: vehicle,
        entity_type: vehicle_type.to_owned(),
        pos,
        to: Place::at(velocity),
        ..Event::new(EventKind::VehicleBlockCollision)
    };
    hooks.event(world, &mut ev);
}

/// `VehicleEntityCollisionEvent`: `vehicle` is about to push or pick up `entity`. The
/// `vehicle_collision` bits to apply, `None` when cancelled (neither happens).
pub fn vehicle_entity_collision(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    vehicle: u128,
    vehicle_type: &str,
    entity: u128,
) -> Option<u32> {
    if !hooks.wants(EventKind::VehicleEntityCollision) {
        return Some(0);
    }
    let mut ev = Event {
        entity: vehicle,
        entity_type: vehicle_type.to_owned(),
        other: entity,
        ..Event::new(EventKind::VehicleEntityCollision)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then_some(ev.flags)
}

// Block entities.

/// `FurnaceStartSmeltEvent`, `CampfireStartEvent` or `BrewingStartEvent` (`kind`): the block
/// `state` at `pos` starts on `input` (`recipe` empty for brewing) for `ticks`. The ticks to
/// take.
#[allow(clippy::too_many_arguments, reason = "one parameter per field")]
pub fn cook_start(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    kind: crate::hooks::EventKind,
    pos: BlockPos,
    state: BlockState,
    input: &ItemStack,
    recipe: &str,
    ticks: i32,
) -> i32 {
    if !hooks.wants(kind) {
        return ticks;
    }
    let mut ev = Event {
        pos,
        state: Some(state),
        item: item_snbt(input),
        key: recipe.to_owned(),
        value: i64::from(ticks),
        ..Event::new(kind)
    };
    hooks.event(world, &mut ev);
    clamp_i32(ev.value).max(1)
}

/// `BlockCookEvent` of a campfire: it finishes cooking `input` into `result`. The result to
/// drop, `None` when cancelled (the item stays).
pub fn campfire_cook(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    pos: BlockPos,
    state: BlockState,
    input: &ItemStack,
    result: ItemStack,
) -> Option<ItemStack> {
    if !hooks.wants(EventKind::CampfireCook) {
        return Some(result);
    }
    let mut ev = Event {
        pos,
        state: Some(state),
        other_item: item_snbt(input),
        item: item_snbt(&result),
        ..Event::new(EventKind::CampfireCook)
    };
    hooks.event(world, &mut ev);
    if ev.cancelled {
        return None;
    }
    Some(item_out(&ev).unwrap_or(result))
}

/// `BrewingStandFuelEvent`: the brewing stand at `pos` is about to take `fuel` for `power`
/// brews. The power and whether the fuel is used up, `None` when cancelled.
pub fn brewing_fuel(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    pos: BlockPos,
    fuel: &ItemStack,
    power: i32,
) -> Option<(i32, bool)> {
    if !hooks.wants(EventKind::BrewingFuel) {
        return Some((power, true));
    }
    let mut ev = Event {
        pos,
        item: item_snbt(fuel),
        value: i64::from(power),
        flags: 1,
        ..Event::new(EventKind::BrewingFuel)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then(|| (clamp_i32(ev.value).max(0), ev.flags & 1 != 0))
}

/// `InventoryPickupItemEvent`: the hopper (centre `at`) or hopper minecart `minecart` is about
/// to pick up the item entity `item_entity` holding `stack`. `false` cancels it.
pub fn container_pickup(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    at: Vec3,
    minecart: u128,
    item_entity: u128,
    stack: &ItemStack,
) -> bool {
    if !hooks.wants(EventKind::InventoryPickupItem) {
        return true;
    }
    hooks.cancellable(
        world,
        Event {
            entity: minecart,
            other: item_entity,
            from: Place::at(at),
            item: item_snbt(stack),
            ..Event::new(EventKind::InventoryPickupItem)
        },
    )
}

/// `HopperInventorySearchEvent`: the hopper at `hopper` looks for its source (or `destination`)
/// container at `search`, `found` telling whether one is there. The block to use and whether
/// a container is used at all.
pub fn hopper_search(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    hopper: BlockPos,
    search: BlockPos,
    destination: bool,
    found: bool,
) -> (BlockPos, bool) {
    use crate::hooks::codes::hopper_search as f;
    if !hooks.wants(EventKind::HopperSearch) {
        return (search, found);
    }
    let flags = if destination { f::DESTINATION } else { 0 } | if found { f::FOUND } else { 0 };
    let mut ev = Event {
        pos: hopper,
        to: Place::at(Vec3::new(
            f64::from(search.x),
            f64::from(search.y),
            f64::from(search.z),
        )),
        flags,
        ..Event::new(EventKind::HopperSearch)
    };
    hooks.event(world, &mut ev);
    #[allow(clippy::cast_possible_truncation, reason = "block coordinates")]
    let at = BlockPos::new(
        ev.to.pos[0].floor() as i32,
        ev.to.pos[1].floor() as i32,
        ev.to.pos[2].floor() as i32,
    );
    (at, ev.flags & f::FOUND != 0)
}

/// `CrafterCraftEvent`: the crafter at `pos` is about to craft `result` by `recipe`. The result,
/// `None` when cancelled.
pub fn crafter_craft(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    pos: BlockPos,
    recipe: &str,
    result: ItemStack,
) -> Option<ItemStack> {
    if !hooks.wants(EventKind::CrafterCraft) {
        return Some(result);
    }
    let mut ev = Event {
        pos,
        key: recipe.to_owned(),
        item: item_snbt(&result),
        ..Event::new(EventKind::CrafterCraft)
    };
    hooks.event(world, &mut ev);
    if ev.cancelled {
        return None;
    }
    Some(item_out(&ev).unwrap_or(result))
}

/// `PlayerTakeLecternBookEvent`, `PlayerInsertLecternBookEvent` or
/// `PlayerLecternPageChangeEvent` (`kind`): `player` at the lectern `pos` with `book` on
/// `page`, turning to `new_page`. The new page and the book to insert (`LECTERN_INSERT`,
/// changed or not), `None` when cancelled.
#[allow(clippy::too_many_arguments, reason = "one parameter per field")]
pub fn lectern(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    kind: crate::hooks::EventKind,
    player: u128,
    pos: BlockPos,
    book: &ItemStack,
    page: i32,
    new_page: i32,
) -> Option<(i32, Option<ItemStack>)> {
    if !hooks.wants(kind) {
        return Some((new_page, None));
    }
    let mut ev = Event {
        entity: player,
        pos,
        item: item_snbt(book),
        extra: i64::from(page),
        value: i64::from(new_page),
        ..Event::new(kind)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then(|| (clamp_i32(ev.value), item_out(&ev)))
}

// Menus and players.

/// `PrepareSmithingEvent`, `PrepareGrindstoneEvent` and Paper's `PrepareResultEvent`: the menu
/// `menu_type` of `player` computed `result`. The handlers get the menu `lent` (its inventory
/// and the world it holds). The result as plugins changed it (`None`: unchanged).
pub fn prepare_result(
    hooks: &dyn GameHooks,
    (player, lent): (u128, &mut dyn crate::hooks::LentMenu),
    menu_type: &str,
    result: &ItemStack,
) -> Option<ItemStack> {
    if !hooks.wants(EventKind::PrepareResult) {
        return None;
    }
    let mut ev = Event {
        entity: player,
        key: menu_type.to_owned(),
        item: item_snbt(result),
        ..Event::new(EventKind::PrepareResult)
    };
    hooks.event_lent(HookWorld::NONE, &mut ev, player, lent);
    item_out(&ev)
}

/// Paper's `TradeResultUpdateEvent`: the merchant menu (`menu_type`) computed `result`, which
/// the handlers only read.
pub fn trade_result_update(
    hooks: &dyn GameHooks,
    (player, lent): (u128, &mut dyn crate::hooks::LentMenu),
    menu_type: &str,
    result: &ItemStack,
) {
    if !hooks.wants(EventKind::TradeResultUpdate) {
        return;
    }
    let mut ev = Event {
        entity: player,
        key: menu_type.to_owned(),
        item: item_snbt(result),
        ..Event::new(EventKind::TradeResultUpdate)
    };
    hooks.event_lent(HookWorld::NONE, &mut ev, player, lent);
}

/// One enchanting table offer: the enchantment shown (`None`: no offer), its level, the cost.
pub type EnchantOffer = (Option<String>, i32, i32);

/// `PrepareItemEnchantEvent`: the enchanting table at `pos` computed `offers` for `item` with
/// `bonus` bookshelves. `false` when cancelled (no offers); the offers as plugins changed
/// them otherwise. The handlers read and write the table's menu `lent` and its world.
pub fn enchant_prepare(
    hooks: &dyn GameHooks,
    player: u128,
    pos: BlockPos,
    item: &ItemStack,
    bonus: i32,
    offers: &mut [EnchantOffer; 3],
    lent: &mut dyn crate::hooks::LentMenu,
) -> bool {
    use std::fmt::Write as _;
    if !hooks.wants(EventKind::EnchantPrepare) {
        return true;
    }
    let mut text = String::new();
    for (i, (name, level, cost)) in offers.iter().enumerate() {
        if i > 0 {
            text.push(';');
        }
        let _ = write!(text, "{} {level} {cost}", name.as_deref().unwrap_or(""));
    }
    let mut ev = Event {
        entity: player,
        pos,
        item: item_snbt(item),
        value: i64::from(bonus),
        text,
        ..Event::new(EventKind::EnchantPrepare)
    };
    hooks.event_lent(HookWorld::NONE, &mut ev, player, lent);
    if ev.cancelled {
        return false;
    }
    if let Some(out) = ev.text_out {
        for (offer, part) in offers.iter_mut().zip(out.as_str().split(';')) {
            let mut it = part.split(' ');
            let name = it.next().unwrap_or("");
            let mut n = || it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            let (level, cost) = (n(), n());
            *offer = (
                (!name.is_empty()).then(|| name.to_owned()),
                level,
                cost.max(0),
            );
        }
    }
    true
}

/// `InventoryCreativeEvent`: creative `player` sets `slot` (-1 drops) to `stack`. The stack to
/// set, `None` when cancelled (the client is corrected).
pub fn creative_slot(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    player: u128,
    slot: i32,
    stack: ItemStack,
) -> Option<ItemStack> {
    if !hooks.wants(EventKind::InventoryCreative) {
        return Some(stack);
    }
    let mut ev = Event {
        entity: player,
        value: i64::from(slot),
        item: item_snbt(&stack),
        ..Event::new(EventKind::InventoryCreative)
    };
    hooks.event(world, &mut ev);
    if ev.cancelled {
        return None;
    }
    Some(item_out(&ev).unwrap_or(stack))
}

/// `TradeSelectEvent`: `player` selects trade `index` of `merchant` (0 for a plugin's
/// merchant). `false` cancels it.
pub fn trade_select(hooks: &dyn GameHooks, player: u128, merchant: u128, index: i32) -> bool {
    if !hooks.wants(EventKind::TradeSelect) {
        return true;
    }
    hooks.cancellable(
        HookWorld::NONE,
        Event {
            entity: player,
            other: merchant,
            value: i64::from(index),
            ..Event::new(EventKind::TradeSelect)
        },
    )
}

/// Paper's `PlayerTradeEvent`: `player` is about to take trade `index` (`offer`: Vanilla's
/// offer SNBT) of `merchant`. Whether it rewards experience and counts as a use, `None` when
/// cancelled.
#[allow(clippy::too_many_arguments, reason = "one parameter per field")]
pub fn player_trade(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    player: u128,
    merchant: u128,
    index: i32,
    offer: &str,
    reward_exp: bool,
    increase_uses: bool,
) -> Option<(bool, bool)> {
    if !hooks.wants(EventKind::PlayerTrade) {
        return Some((reward_exp, increase_uses));
    }
    let mut ev = Event {
        entity: player,
        other: merchant,
        value: i64::from(index),
        text: offer.to_owned(),
        flags: u32::from(reward_exp) | u32::from(increase_uses) << 1,
        ..Event::new(EventKind::PlayerTrade)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then_some((ev.flags & 1 != 0, ev.flags & 2 != 0))
}

/// `VillagerAcquireTradeEvent` or `VillagerReplenishTradeEvent` (`kind`): `merchant` of
/// `merchant_type` is about to get or restock trade `index` (`offer`: Vanilla's offer SNBT).
/// `None` when cancelled; else the replaced offer SNBT, if a plugin replaced it.
pub fn villager_trade(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    kind: crate::hooks::EventKind,
    merchant: u128,
    merchant_type: &str,
    index: i32,
    offer: &str,
) -> Option<Option<String>> {
    if !hooks.wants(kind) {
        return Some(None);
    }
    let mut ev = Event {
        entity: merchant,
        entity_type: merchant_type.to_owned(),
        value: i64::from(index),
        text: offer.to_owned(),
        ..Event::new(kind)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then(|| ev.text_out.map(|t| t.as_str().to_owned()))
}

/// The hooks and the UUID of the player a hook point fires for, and the world its handlers read
/// (the player's own inventory comes with the event).
pub type PlayerHooks<'a> = (&'a dyn GameHooks, u128, HookWorld<'a>);

/// Paper's `PlayerInventorySlotChangeEvent` or `PlayerArmorChangeEvent` (`kind`): `slot` of
/// `player`'s inventory menu changed from `old` to `new`. Whether the change triggers
/// advancements.
pub fn slot_change(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    kind: crate::hooks::EventKind,
    player: u128,
    slot: i32,
    old: &ItemStack,
    new: &ItemStack,
) -> bool {
    if !hooks.wants(kind) {
        return true;
    }
    let mut ev = Event {
        entity: player,
        value: i64::from(slot),
        other_item: item_snbt(old),
        item: item_snbt(new),
        flags: 1,
        ..Event::new(kind)
    };
    hooks.event(world, &mut ev);
    ev.flags & 1 != 0
}

/// One changed equipment slot: its `EquipmentSlot` ordinal, the stack before and the one now.
pub type EquipmentChange = (u8, ItemStack, ItemStack);

/// Paper's `EntityEquipmentChangedEvent` (`EQUIPMENT_CHANGE`): the equipment of `entity` (of
/// type `kind`) changed in `changes`, in `EquipmentSlot` order.
pub fn equipment_changed(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    entity: u128,
    kind: &str,
    changes: &[EquipmentChange],
) {
    if changes.is_empty() || !hooks.wants(EventKind::EquipmentChange) {
        return;
    }
    let list = |pick: fn(&EquipmentChange) -> &ItemStack| {
        let items: Vec<String> = changes.iter().map(|c| item_snbt(pick(c))).collect();
        format!("[{}]", items.join(","))
    };
    let slots: Vec<String> = changes.iter().map(|c| c.0.to_string()).collect();
    let mut ev = Event {
        entity,
        entity_type: kind.to_owned(),
        text: slots.join(" "),
        other_item: list(|c| &c.1),
        item: list(|c| &c.2),
        ..Event::new(EventKind::EquipmentChange)
    };
    hooks.event(world, &mut ev);
}

/// `PlayerRecipeDiscoverEvent`: `player` is about to unlock `recipe`. Whether the client shows
/// a toast, `None` when cancelled (it stays locked).
pub fn recipe_discover(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    player: u128,
    recipe: &str,
    notify: bool,
) -> Option<bool> {
    if !hooks.wants(EventKind::RecipeDiscover) {
        return Some(notify);
    }
    let mut ev = Event {
        entity: player,
        key: recipe.to_owned(),
        flags: u32::from(notify),
        ..Event::new(EventKind::RecipeDiscover)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then_some(ev.flags & 1 != 0)
}

/// Paper's `PlayerStonecutterRecipeSelectEvent` or `PlayerLoomPatternSelectEvent`: `player`
/// selects `index` (`key`: the recipe or pattern) in `menu_type`. `None` when cancelled; else
/// the recipe or pattern a plugin selected instead, if any.
pub fn menu_select(
    hooks: &dyn GameHooks,
    player: u128,
    menu_type: &str,
    index: i32,
    key: &str,
) -> Option<Option<String>> {
    if !hooks.wants(EventKind::MenuSelect) {
        return Some(None);
    }
    let mut ev = Event {
        entity: player,
        key: menu_type.to_owned(),
        value: i64::from(index),
        text: key.to_owned(),
        ..Event::new(EventKind::MenuSelect)
    };
    hooks.event(HookWorld::NONE, &mut ev);
    (!ev.cancelled).then(|| ev.text_out.map(|t| t.as_str().to_owned()))
}

/// The effects of a beacon: primary, secondary (effect ids) and whether the payment is used up.
pub type BeaconChoice = (Option<String>, Option<String>, bool);

/// Paper's `PlayerChangeBeaconEffectEvent`: `player` confirms `primary` and `secondary` at the
/// beacon `pos`. The effects to set and whether the payment is used up, `None` when cancelled.
pub fn beacon_effect(
    hooks: &dyn GameHooks,
    player: u128,
    pos: BlockPos,
    primary: Option<&str>,
    secondary: Option<&str>,
) -> Option<BeaconChoice> {
    let keep = || {
        (
            primary.map(str::to_owned),
            secondary.map(str::to_owned),
            true,
        )
    };
    if !hooks.wants(EventKind::BeaconEffect) {
        return Some(keep());
    }
    let mut ev = Event {
        entity: player,
        pos,
        text: format!("{};{}", primary.unwrap_or(""), secondary.unwrap_or("")),
        flags: 1,
        ..Event::new(EventKind::BeaconEffect)
    };
    hooks.event(HookWorld::NONE, &mut ev);
    if ev.cancelled {
        return None;
    }
    let consume = ev.flags & 1 != 0;
    let Some(out) = ev.text_out else {
        let (p, s, _) = keep();
        return Some((p, s, consume));
    };
    let (p, s) = out.as_str().split_once(';').unwrap_or((out.as_str(), ""));
    let name = |n: &str| (!n.is_empty()).then(|| n.to_owned());
    Some((name(p), name(s), consume))
}

/// Paper's `PlayerBundleItemSelectEvent`: `player` selects `selected` (-1 none) in the bundle in
/// `slot` of its open menu, `previous` selected before. The index to select.
pub fn bundle_select(
    hooks: &dyn GameHooks,
    player: u128,
    slot: i32,
    bundle: &ItemStack,
    previous: i32,
    selected: i32,
) -> i32 {
    if !hooks.wants(EventKind::BundleSelect) {
        return selected;
    }
    let mut ev = Event {
        entity: player,
        cause: u32::try_from(slot).unwrap_or(u32::MAX),
        item: item_snbt(bundle),
        extra: i64::from(previous),
        value: i64::from(selected),
        ..Event::new(EventKind::BundleSelect)
    };
    hooks.event(HookWorld::NONE, &mut ev);
    clamp_i32(ev.value).max(-1)
}

/// Paper's `AnvilDamagedEvent`: using the anvil `state` at `pos` is about to turn it into
/// `damage` (0 undamaged, 1 chipped, 2 damaged, 3 breaks). The state to set, `None` when
/// cancelled.
pub fn anvil_damage(
    hooks: &dyn GameHooks,
    world: HookWorld<'_>,
    player: u128,
    pos: BlockPos,
    state: BlockState,
    damage: i32,
) -> Option<i32> {
    if !hooks.wants(EventKind::AnvilDamage) {
        return Some(damage);
    }
    let mut ev = Event {
        entity: player,
        pos,
        state: Some(state),
        value: i64::from(damage),
        ..Event::new(EventKind::AnvilDamage)
    };
    hooks.event(world, &mut ev);
    (!ev.cancelled).then(|| clamp_i32(ev.value).clamp(0, 3))
}
