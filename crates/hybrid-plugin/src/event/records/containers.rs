//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  Since 1.5. `PREPARE_RESULT`, since 1.39 `TRADE_RESULT_UPDATE`.
///
/// The record of [`PrepareResult`](super::super::PrepareResult), [`TradeResultUpdate`](super::super::TradeResultUpdate).
#[derive(Debug)]
pub struct ResultPrepareEvent<'a> {
    raw: &'a mut abi::events::ResultPrepareEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ResultPrepareEvent<'a> {
    type Raw = abi::events::ResultPrepareEvent;

    fn wrap(raw: &'a mut abi::events::ResultPrepareEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ResultPrepareEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ResultPrepareEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The menu type, e.g. `minecraft:smithing`.
    pub fn menu_type(&self) -> &'a str {
        self.lent.str(self.raw.menu_type)
    }

    ///  The result; changeable (write another stack, which the host copies, or change
    ///  this one).
    pub fn result(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.result)
    }
}

///  Since 1.5. `ENCHANT_PREPARE`.
///
/// The record of [`EnchantPrepare`](super::super::EnchantPrepare).
#[derive(Debug)]
pub struct EnchantPrepareEvent<'a> {
    raw: &'a mut abi::events::EnchantPrepareEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for EnchantPrepareEvent<'a> {
    type Raw = abi::events::EnchantPrepareEvent;

    fn wrap(raw: &'a mut abi::events::EnchantPrepareEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EnchantPrepareEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EnchantPrepareEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The enchanting table.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The item.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The bookshelves around the table (at most 15).
    pub fn bonus(&self) -> i32 {
        self.raw.bonus
    }

    ///  The three offers; changeable in place.
    pub fn offers(&mut self) -> &mut [abi::events::EnchantOffer] {
        self.lent.items_mut(self.raw.offers)
    }
}

///  Since 1.5. `FURNACE_START_SMELT`, `CAMPFIRE_START` and `BREWING_START`.
///
/// The record of [`FurnaceStartSmelt`](super::super::FurnaceStartSmelt), [`CampfireStart`](super::super::CampfireStart), [`BrewingStart`](super::super::BrewingStart).
#[derive(Debug)]
pub struct CookStartEvent<'a> {
    raw: &'a mut abi::events::CookStartEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CookStartEvent<'a> {
    type Raw = abi::events::CookStartEvent;

    fn wrap(raw: &'a mut abi::events::CookStartEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CookStartEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CookStartEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The item it starts on (a brewing stand's ingredient).
    pub fn input(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.input)
    }

    ///  The recipe, empty for brewing.
    pub fn recipe(&self) -> &'a str {
        self.lent.str(self.raw.recipe)
    }

    ///  The ticks it takes; changeable.
    pub fn ticks(&self) -> i32 {
        self.raw.ticks
    }

    /// Changes `ticks`.
    pub fn set_ticks(&mut self, value: i32) {
        self.raw.ticks = value;
    }
}

///  Since 1.5. `BREWING_FUEL`.
///
/// The record of [`BrewingFuel`](super::super::BrewingFuel).
#[derive(Debug)]
pub struct BrewFuelEvent<'a> {
    raw: &'a mut abi::events::BrewFuelEvent,
}

impl<'a> Event<'a> for BrewFuelEvent<'a> {
    type Raw = abi::events::BrewFuelEvent;

    fn wrap(raw: &'a mut abi::events::BrewFuelEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BrewFuelEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BrewFuelEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The brewing stand.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The fuel.
    pub fn fuel(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.fuel)
    }

    ///  The brews it gives; changeable.
    pub fn power(&self) -> i32 {
        self.raw.power
    }

    /// Changes `power`.
    pub fn set_power(&mut self, value: i32) {
        self.raw.power = value;
    }

    ///  Whether the fuel is used up; changeable.
    pub fn consume(&self) -> bool {
        self.raw.consume != 0
    }

    /// Changes `consume`.
    pub fn set_consume(&mut self, value: bool) {
        self.raw.consume = abi::Bool::from(value);
    }
}

///  Since 1.5. `INVENTORY_PICKUP_ITEM`.
///
/// The record of [`InventoryPickupItem`](super::super::InventoryPickupItem).
#[derive(Debug)]
pub struct ContainerPickupEvent<'a> {
    raw: &'a mut abi::events::ContainerPickupEvent,
}

impl<'a> Event<'a> for ContainerPickupEvent<'a> {
    type Raw = abi::events::ContainerPickupEvent;

    fn wrap(raw: &'a mut abi::events::ContainerPickupEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ContainerPickupEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ContainerPickupEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The hopper's centre or the hopper minecart's position.
    pub fn pos(&self) -> abi::Vec3 {
        self.raw.pos
    }

    ///  The hopper minecart (`Uuid::NIL` for a hopper).
    pub fn minecart(&self) -> abi::Uuid {
        self.raw.minecart
    }

    ///  The item entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its stack.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  Since 1.5. `HOPPER_SEARCH`.
///
/// The record of [`HopperSearch`](super::super::HopperSearch).
#[derive(Debug)]
pub struct HopperSearchEvent<'a> {
    raw: &'a mut abi::events::HopperSearchEvent,
}

impl<'a> Event<'a> for HopperSearchEvent<'a> {
    type Raw = abi::events::HopperSearchEvent;

    fn wrap(raw: &'a mut abi::events::HopperSearchEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> HopperSearchEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::HopperSearchEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The hopper.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The block searched; changeable: the container of another block is used.
    pub fn search(&self) -> abi::BlockPos {
        self.raw.search
    }

    /// Changes `search`.
    pub fn set_search(&mut self, value: abi::BlockPos) {
        self.raw.search = value;
    }

    ///  Bits of `hopper_search`; `hopper_search::FOUND` is changeable.
    pub fn flags(&self) -> u32 {
        self.raw.flags
    }

    /// Changes `flags`.
    pub fn set_flags(&mut self, value: u32) {
        self.raw.flags = value;
    }
}

///  Since 1.5. `CRAFTER_CRAFT`.
///
/// The record of [`CrafterCraft`](super::super::CrafterCraft).
#[derive(Debug)]
pub struct CrafterCraftEvent<'a> {
    raw: &'a mut abi::events::CrafterCraftEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CrafterCraftEvent<'a> {
    type Raw = abi::events::CrafterCraftEvent;

    fn wrap(raw: &'a mut abi::events::CrafterCraftEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CrafterCraftEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CrafterCraftEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The crafter.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The recipe.
    pub fn recipe(&self) -> &'a str {
        self.lent.str(self.raw.recipe)
    }

    ///  The result; changeable.
    pub fn result(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.result)
    }
}

///  Since 1.5. `INVENTORY_CREATIVE`.
///
/// The record of [`InventoryCreative`](super::super::InventoryCreative).
#[derive(Debug)]
pub struct CreativeSlotEvent<'a> {
    raw: &'a mut abi::events::CreativeSlotEvent,
}

impl<'a> Event<'a> for CreativeSlotEvent<'a> {
    type Raw = abi::events::CreativeSlotEvent;

    fn wrap(raw: &'a mut abi::events::CreativeSlotEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CreativeSlotEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CreativeSlotEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The slot of the inventory menu (-1 drops the stack).
    pub fn slot(&self) -> i32 {
        self.raw.slot
    }

    ///  The stack; changeable.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  Since 1.5. `TRADE_SELECT`.
///
/// The record of [`TradeSelect`](super::super::TradeSelect).
#[derive(Debug)]
pub struct TradeSelectEvent<'a> {
    raw: &'a mut abi::events::TradeSelectEvent,
}

impl<'a> Event<'a> for TradeSelectEvent<'a> {
    type Raw = abi::events::TradeSelectEvent;

    fn wrap(raw: &'a mut abi::events::TradeSelectEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TradeSelectEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TradeSelectEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The merchant (`Uuid::NIL` for a plugin's merchant).
    pub fn merchant(&self) -> abi::Uuid {
        self.raw.merchant
    }

    ///  The trade's index.
    pub fn index(&self) -> i32 {
        self.raw.index
    }
}

///  Since 1.5. `PLAYER_TRADE`.
///
/// The record of [`PlayerTrade`](super::super::PlayerTrade).
#[derive(Debug)]
pub struct PlayerTradeEvent<'a> {
    raw: &'a mut abi::events::PlayerTradeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PlayerTradeEvent<'a> {
    type Raw = abi::events::PlayerTradeEvent;

    fn wrap(raw: &'a mut abi::events::PlayerTradeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PlayerTradeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PlayerTradeEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The merchant.
    pub fn merchant(&self) -> abi::Uuid {
        self.raw.merchant
    }

    ///  The trade's index.
    pub fn index(&self) -> i32 {
        self.raw.index
    }

    ///  The trade as Vanilla's offer SNBT (`buy`, `buyB`, `sell`, `uses`, `maxUses`,
    ///  `rewardExp`, `xp`, `priceMultiplier`, `specialPrice`, `demand`).
    pub fn trade(&self) -> &'a str {
        self.lent.str(self.raw.trade)
    }

    ///  Whether the trade gives experience; changeable.
    pub fn reward_exp(&self) -> bool {
        self.raw.reward_exp != 0
    }

    /// Changes `reward_exp`.
    pub fn set_reward_exp(&mut self, value: bool) {
        self.raw.reward_exp = abi::Bool::from(value);
    }

    ///  Whether the trade counts as a use; changeable.
    pub fn increase_uses(&self) -> bool {
        self.raw.increase_uses != 0
    }

    /// Changes `increase_uses`.
    pub fn set_increase_uses(&mut self, value: bool) {
        self.raw.increase_uses = abi::Bool::from(value);
    }
}

///  Since 1.5. `VILLAGER_ACQUIRE_TRADE` and `VILLAGER_REPLENISH_TRADE`.
///
/// The record of [`VillagerAcquireTrade`](super::super::VillagerAcquireTrade), [`VillagerReplenishTrade`](super::super::VillagerReplenishTrade).
#[derive(Debug)]
pub struct TradeEvent<'a> {
    raw: &'a mut abi::events::TradeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for TradeEvent<'a> {
    type Raw = abi::events::TradeEvent;

    fn wrap(raw: &'a mut abi::events::TradeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TradeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TradeEvent {
        self.raw
    }

    ///  The merchant.
    pub fn merchant(&self) -> abi::Uuid {
        self.raw.merchant
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The trade's index (the next one for a new trade).
    pub fn index(&self) -> i32 {
        self.raw.index
    }

    ///  The trade as Vanilla's offer SNBT (`PlayerTradeEvent::trade`).
    pub fn trade(&self) -> &'a str {
        self.lent.str(self.raw.trade)
    }

    ///  Replaces the trade (offer SNBT).
    pub fn set_trade(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.trade_out, text);
    }
}

///  Since 1.5. `INVENTORY_SLOT_CHANGE` and `ARMOR_CHANGE`.
///
/// The record of [`InventorySlotChange`](super::super::InventorySlotChange), [`ArmorChange`](super::super::ArmorChange).
#[derive(Debug)]
pub struct SlotChangeEvent<'a> {
    raw: &'a mut abi::events::SlotChangeEvent,
}

impl<'a> Event<'a> for SlotChangeEvent<'a> {
    type Raw = abi::events::SlotChangeEvent;

    fn wrap(raw: &'a mut abi::events::SlotChangeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SlotChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SlotChangeEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The slot of the inventory menu (armour: 5 head to 8 feet).
    pub fn slot(&self) -> i32 {
        self.raw.slot
    }

    ///  The stack before.
    pub fn old_item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.old_item)
    }

    ///  The stack now.
    pub fn new_item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.new_item)
    }

    ///  Whether the change triggers advancements (`INVENTORY_SLOT_CHANGE`); changeable.
    pub fn advancements(&self) -> bool {
        self.raw.advancements != 0
    }

    /// Changes `advancements`.
    pub fn set_advancements(&mut self, value: bool) {
        self.raw.advancements = abi::Bool::from(value);
    }
}

///  Since 1.5. `RECIPE_DISCOVER`.
///
/// The record of [`RecipeDiscover`](super::super::RecipeDiscover).
#[derive(Debug)]
pub struct RecipeDiscoverEvent<'a> {
    raw: &'a mut abi::events::RecipeDiscoverEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for RecipeDiscoverEvent<'a> {
    type Raw = abi::events::RecipeDiscoverEvent;

    fn wrap(raw: &'a mut abi::events::RecipeDiscoverEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RecipeDiscoverEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RecipeDiscoverEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The recipe.
    pub fn recipe(&self) -> &'a str {
        self.lent.str(self.raw.recipe)
    }

    ///  Whether the client shows a toast; changeable.
    pub fn notify(&self) -> bool {
        self.raw.notify != 0
    }

    /// Changes `notify`.
    pub fn set_notify(&mut self, value: bool) {
        self.raw.notify = abi::Bool::from(value);
    }
}

///  Since 1.5. `MENU_SELECT`.
///
/// The record of [`MenuSelect`](super::super::MenuSelect).
#[derive(Debug)]
pub struct MenuSelectEvent<'a> {
    raw: &'a mut abi::events::MenuSelectEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for MenuSelectEvent<'a> {
    type Raw = abi::events::MenuSelectEvent;

    fn wrap(raw: &'a mut abi::events::MenuSelectEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> MenuSelectEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::MenuSelectEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The menu type (`minecraft:stonecutter` or `minecraft:loom`).
    pub fn menu_type(&self) -> &'a str {
        self.lent.str(self.raw.menu_type)
    }

    ///  The index selected.
    pub fn index(&self) -> i32 {
        self.raw.index
    }

    ///  The recipe or banner pattern selected.
    pub fn key(&self) -> &'a str {
        self.lent.str(self.raw.key)
    }

    ///  Replaces the selection with another recipe or pattern of the menu's list.
    pub fn set_key(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.key_out, text);
    }
}

///  Since 1.5. `BEACON_EFFECT`.
///
/// The record of [`BeaconEffect`](super::super::BeaconEffect).
#[derive(Debug)]
pub struct BeaconEffectEvent<'a> {
    raw: &'a mut abi::events::BeaconEffectEvent,
}

impl<'a> Event<'a> for BeaconEffectEvent<'a> {
    type Raw = abi::events::BeaconEffectEvent;

    fn wrap(raw: &'a mut abi::events::BeaconEffectEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BeaconEffectEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BeaconEffectEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The beacon.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The primary effect (`key::NONE` for none); changeable.
    pub fn primary(&self) -> abi::Key {
        self.raw.primary
    }

    /// Changes `primary`.
    pub fn set_primary(&mut self, value: abi::Key) {
        self.raw.primary = value;
    }

    ///  The secondary effect; changeable.
    pub fn secondary(&self) -> abi::Key {
        self.raw.secondary
    }

    /// Changes `secondary`.
    pub fn set_secondary(&mut self, value: abi::Key) {
        self.raw.secondary = value;
    }

    ///  Whether the payment item is used up; changeable.
    pub fn consume(&self) -> bool {
        self.raw.consume != 0
    }

    /// Changes `consume`.
    pub fn set_consume(&mut self, value: bool) {
        self.raw.consume = abi::Bool::from(value);
    }
}

///  Since 1.5. `BUNDLE_SELECT`.
///
/// The record of [`BundleSelect`](super::super::BundleSelect).
#[derive(Debug)]
pub struct BundleSelectEvent<'a> {
    raw: &'a mut abi::events::BundleSelectEvent,
}

impl<'a> Event<'a> for BundleSelectEvent<'a> {
    type Raw = abi::events::BundleSelectEvent;

    fn wrap(raw: &'a mut abi::events::BundleSelectEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BundleSelectEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BundleSelectEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The slot of the open menu holding the bundle.
    pub fn slot(&self) -> i32 {
        self.raw.slot
    }

    ///  The bundle.
    pub fn bundle(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.bundle)
    }

    ///  The index selected before (-1 for none).
    pub fn previous(&self) -> i32 {
        self.raw.previous
    }

    ///  The index selected (-1 for none); changeable.
    pub fn selected(&self) -> i32 {
        self.raw.selected
    }

    /// Changes `selected`.
    pub fn set_selected(&mut self, value: i32) {
        self.raw.selected = value;
    }
}

///  Since 1.5. `ANVIL_DAMAGE`.
///
/// The record of [`AnvilDamage`](super::super::AnvilDamage).
#[derive(Debug)]
pub struct AnvilDamageEvent<'a> {
    raw: &'a mut abi::events::AnvilDamageEvent,
}

impl<'a> Event<'a> for AnvilDamageEvent<'a> {
    type Raw = abi::events::AnvilDamageEvent;

    fn wrap(raw: &'a mut abi::events::AnvilDamageEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> AnvilDamageEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::AnvilDamageEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The anvil.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The state it gets: 0 undamaged, 1 chipped, 2 damaged, 3 breaks; changeable.
    pub fn damage(&self) -> i32 {
        self.raw.damage
    }

    /// Changes `damage`.
    pub fn set_damage(&mut self, value: i32) {
        self.raw.damage = value;
    }
}

///  Since 1.5. `LECTERN_TAKE`, `LECTERN_INSERT` and `LECTERN_PAGE`.
///
/// The record of [`LecternTake`](super::super::LecternTake), [`LecternInsert`](super::super::LecternInsert), [`LecternPage`](super::super::LecternPage).
#[derive(Debug)]
pub struct LecternEvent<'a> {
    raw: &'a mut abi::events::LecternEvent,
}

impl<'a> Event<'a> for LecternEvent<'a> {
    type Raw = abi::events::LecternEvent;

    fn wrap(raw: &'a mut abi::events::LecternEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> LecternEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::LecternEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The lectern.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The book; changeable for `LECTERN_INSERT`.
    pub fn book(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.book)
    }

    ///  The page shown.
    pub fn page(&self) -> i32 {
        self.raw.page
    }

    ///  The page turned to (`LECTERN_PAGE`); changeable.
    pub fn new_page(&self) -> i32 {
        self.raw.new_page
    }

    /// Changes `new_page`.
    pub fn set_new_page(&mut self, value: i32) {
        self.raw.new_page = value;
    }
}

///  Since 1.43. `MENU_LOCK`.
///
/// The record of [`MenuLock`](super::super::MenuLock).
#[derive(Debug)]
pub struct MenuLockEvent<'a> {
    raw: &'a mut abi::events::MenuLockEvent,
}

impl<'a> Event<'a> for MenuLockEvent<'a> {
    type Raw = abi::events::MenuLockEvent;

    fn wrap(raw: &'a mut abi::events::MenuLockEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> MenuLockEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::MenuLockEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Whether the menu opens: the block has no lock, the main-hand item unlocks it or
    ///  the player is a spectator; changeable.
    pub fn allowed(&self) -> bool {
        self.raw.allowed != 0
    }

    /// Changes `allowed`.
    pub fn set_allowed(&mut self, value: bool) {
        self.raw.allowed = abi::Bool::from(value);
    }

    ///  Whether a menu that stays shut sends the player the locked message and sound;
    ///  changeable, for handlers that tell the player themselves.
    pub fn notify(&self) -> bool {
        self.raw.notify != 0
    }

    /// Changes `notify`.
    pub fn set_notify(&mut self, value: bool) {
        self.raw.notify = abi::Bool::from(value);
    }
}
