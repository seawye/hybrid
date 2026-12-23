//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `INVENTORY_OPEN` and `INVENTORY_CLOSE`.
///
/// The record of [`InventoryOpen`](super::super::InventoryOpen), [`InventoryClose`](super::super::InventoryClose).
#[derive(Debug)]
pub struct MenuEvent<'a> {
    raw: &'a mut abi::events::MenuEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for MenuEvent<'a> {
    type Raw = abi::events::MenuEvent;

    fn wrap(raw: &'a mut abi::events::MenuEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> MenuEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::MenuEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The menu type, e.g. `minecraft:generic_9x3`.
    pub fn menu_type(&self) -> &'a str {
        self.lent.str(self.raw.menu_type)
    }

    ///  The container id.
    pub fn container(&self) -> u32 {
        self.raw.container
    }

    ///  The title as a JSON text component.
    pub fn title(&self) -> &'a str {
        self.lent.str(self.raw.title)
    }

    ///  The block that opened it.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Whether a block opened it.
    pub fn has_pos(&self) -> bool {
        self.raw.has_pos != 0
    }

    ///  Bits of `menu_flag`.
    pub fn flags(&self) -> u32 {
        self.raw.flags
    }
}

///  `INVENTORY_CLICK`.
///
/// The record of [`InventoryClick`](super::super::InventoryClick).
#[derive(Debug)]
pub struct ClickEvent<'a> {
    raw: &'a mut abi::events::ClickEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ClickEvent<'a> {
    type Raw = abi::events::ClickEvent;

    fn wrap(raw: &'a mut abi::events::ClickEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ClickEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ClickEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The menu type (`minecraft:inventory` for its own).
    pub fn menu_type(&self) -> &'a str {
        self.lent.str(self.raw.menu_type)
    }

    ///  The slot (`slot::OUTSIDE` outside).
    pub fn slot(&self) -> i32 {
        self.raw.slot
    }

    ///  The button.
    pub fn button(&self) -> i32 {
        self.raw.button
    }

    ///  One of `click`.
    pub fn click(&self) -> u32 {
        self.raw.click
    }

    ///  The slot's stack.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The cursor's stack.
    pub fn cursor(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.cursor)
    }

    ///  Bits of `menu_flag`.
    pub fn flags(&self) -> u32 {
        self.raw.flags
    }
}

///  `INVENTORY_DRAG`: the end of a drag over two slots or more. Since 1.53 a drag over one
///  slot is the click it is run as (`INVENTORY_CLICK`).
///
/// The record of [`InventoryDrag`](super::super::InventoryDrag).
#[derive(Debug)]
pub struct DragEvent<'a> {
    raw: &'a mut abi::events::DragEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for DragEvent<'a> {
    type Raw = abi::events::DragEvent;

    fn wrap(raw: &'a mut abi::events::DragEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> DragEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::DragEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The menu type.
    pub fn menu_type(&self) -> &'a str {
        self.lent.str(self.raw.menu_type)
    }

    ///  The slots; since 1.53 only those that take some of the cursor's stack.
    pub fn slots(&self) -> &'a [i32] {
        self.lent.items(self.raw.slots)
    }

    ///  One of `drag_type`.
    pub fn drag(&self) -> u32 {
        self.raw.drag
    }

    ///  The cursor's stack before the drag.
    pub fn cursor(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.cursor)
    }

    ///  Bits of `menu_flag`.
    pub fn flags(&self) -> u32 {
        self.raw.flags
    }

    ///  Since 1.53. The stack of each of `slots` after the drag.
    pub fn results(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.results).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Since 1.53. What is left on the cursor after the drag; changeable (write another
    ///  stack, which the host copies, or change this one).
    pub fn rest(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.rest)
    }
}

///  `CRAFT_PREPARE`.
///
/// The record of [`CraftPrepare`](super::super::CraftPrepare).
#[derive(Debug)]
pub struct CraftPrepareEvent<'a> {
    raw: &'a mut abi::events::CraftPrepareEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CraftPrepareEvent<'a> {
    type Raw = abi::events::CraftPrepareEvent;

    fn wrap(raw: &'a mut abi::events::CraftPrepareEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CraftPrepareEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CraftPrepareEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The recipe, empty for none.
    pub fn recipe(&self) -> &'a str {
        self.lent.str(self.raw.recipe)
    }

    ///  The result; changeable (write another stack, which the host copies, or change
    ///  this one).
    pub fn result(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.result)
    }

    ///  Since 1.43. Bits of `craft_prepare`.
    pub fn flags(&self) -> u32 {
        self.raw.flags
    }
}

///  `CRAFT_ITEM`.
///
/// The record of [`CraftItem`](super::super::CraftItem).
#[derive(Debug)]
pub struct CraftEvent<'a> {
    raw: &'a mut abi::events::CraftEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CraftEvent<'a> {
    type Raw = abi::events::CraftEvent;

    fn wrap(raw: &'a mut abi::events::CraftEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CraftEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CraftEvent {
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

    ///  The result.
    pub fn result(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.result)
    }

    ///  The click that takes it.
    pub fn click(&self) -> u32 {
        self.raw.click
    }

    ///  The click's button.
    pub fn button(&self) -> i32 {
        self.raw.button
    }
}

///  `ANVIL_PREPARE`.
///
/// The record of [`AnvilPrepare`](super::super::AnvilPrepare).
#[derive(Debug)]
pub struct AnvilPrepareEvent<'a> {
    raw: &'a mut abi::events::AnvilPrepareEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for AnvilPrepareEvent<'a> {
    type Raw = abi::events::AnvilPrepareEvent;

    fn wrap(raw: &'a mut abi::events::AnvilPrepareEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> AnvilPrepareEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::AnvilPrepareEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The result; changeable.
    pub fn result(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.result)
    }

    ///  The level cost; changeable.
    pub fn cost(&self) -> i32 {
        self.raw.cost
    }

    /// Changes `cost`.
    pub fn set_cost(&mut self, value: i32) {
        self.raw.cost = value;
    }

    ///  The new name.
    pub fn name(&self) -> &'a str {
        self.lent.str(self.raw.name)
    }
}

///  `FURNACE_SMELT`.
///
/// The record of [`FurnaceSmelt`](super::super::FurnaceSmelt), [`CampfireCook`](super::super::CampfireCook).
#[derive(Debug)]
pub struct SmeltEvent<'a> {
    raw: &'a mut abi::events::SmeltEvent,
}

impl<'a> Event<'a> for SmeltEvent<'a> {
    type Raw = abi::events::SmeltEvent;

    fn wrap(raw: &'a mut abi::events::SmeltEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SmeltEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SmeltEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The furnace.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The input.
    pub fn input(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.input)
    }

    ///  The result; changeable.
    pub fn result(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.result)
    }
}

///  `FURNACE_BURN`.
///
/// The record of [`FurnaceBurn`](super::super::FurnaceBurn).
#[derive(Debug)]
pub struct FuelBurnEvent<'a> {
    raw: &'a mut abi::events::FuelBurnEvent,
}

impl<'a> Event<'a> for FuelBurnEvent<'a> {
    type Raw = abi::events::FuelBurnEvent;

    fn wrap(raw: &'a mut abi::events::FuelBurnEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> FuelBurnEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::FuelBurnEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The furnace.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The fuel.
    pub fn fuel(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.fuel)
    }

    ///  The burn time in ticks; changeable.
    pub fn burn_ticks(&self) -> i32 {
        self.raw.burn_ticks
    }

    /// Changes `burn_ticks`.
    pub fn set_burn_ticks(&mut self, value: i32) {
        self.raw.burn_ticks = value;
    }
}

///  `FURNACE_EXTRACT`.
///
/// The record of [`FurnaceExtract`](super::super::FurnaceExtract).
#[derive(Debug)]
pub struct FurnaceExtractEvent<'a> {
    raw: &'a mut abi::events::FurnaceExtractEvent,
}

impl<'a> Event<'a> for FurnaceExtractEvent<'a> {
    type Raw = abi::events::FurnaceExtractEvent;

    fn wrap(raw: &'a mut abi::events::FurnaceExtractEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> FurnaceExtractEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::FurnaceExtractEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The furnace.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The stack taken.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The experience; changeable.
    pub fn experience(&self) -> i32 {
        self.raw.experience
    }

    /// Changes `experience`.
    pub fn set_experience(&mut self, value: i32) {
        self.raw.experience = value;
    }
}

///  `INVENTORY_MOVE_ITEM`.
///
/// The record of [`InventoryMoveItem`](super::super::InventoryMoveItem).
#[derive(Debug)]
pub struct ItemMoveEvent<'a> {
    raw: &'a mut abi::events::ItemMoveEvent,
}

impl<'a> Event<'a> for ItemMoveEvent<'a> {
    type Raw = abi::events::ItemMoveEvent;

    fn wrap(raw: &'a mut abi::events::ItemMoveEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ItemMoveEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ItemMoveEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The source container's centre.
    pub fn from(&self) -> abi::Vec3 {
        self.raw.from
    }

    ///  The target container's centre.
    pub fn to(&self) -> abi::Vec3 {
        self.raw.to
    }

    ///  The hopper minecart (`Uuid::NIL` for a hopper).
    pub fn minecart(&self) -> abi::Uuid {
        self.raw.minecart
    }

    ///  The stack moved. Since 1.53 changeable: write another stack, which the host
    ///  copies and puts into the target. A hopper gives one item for it; a dropper keeps
    ///  its item then.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  `ENCHANT_ITEM`.
///
/// The record of [`EnchantItem`](super::super::EnchantItem).
#[derive(Debug)]
pub struct EnchantEvent<'a> {
    raw: &'a mut abi::events::EnchantEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for EnchantEvent<'a> {
    type Raw = abi::events::EnchantEvent;

    fn wrap(raw: &'a mut abi::events::EnchantEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EnchantEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EnchantEvent {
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

    ///  The item. Since 1.53 changeable (write another stack, which the host copies, or
    ///  change this one); a changed item is put into its slot even when the event is
    ///  cancelled.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The level cost: the levels the player must have (the button takes 1 to 3 of them).
    ///  Since 1.53 changeable; above the player's level nothing is enchanted.
    pub fn cost(&self) -> i32 {
        self.raw.cost
    }

    /// Changes `cost`.
    pub fn set_cost(&mut self, value: i32) {
        self.raw.cost = value;
    }

    ///  The enchantments as SNBT.
    pub fn enchantments(&self) -> &'a str {
        self.lent.str(self.raw.enchantments)
    }

    ///  Since 1.53. The button (0 to 2).
    pub fn button(&self) -> i32 {
        self.raw.button
    }

    ///  Since 1.53. Replaces the enchantments, as SNBT like `enchantments`; with none
    ///  nothing is enchanted. Since 1.53 the event also fires with no `enchantments`
    ///  (plugins changed the offers), so that handlers can add some.
    pub fn set_enchantments(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.enchantments_out, text);
    }
}

///  `BREW`.
///
/// The record of [`Brew`](super::super::Brew).
#[derive(Debug)]
pub struct BrewEvent<'a> {
    raw: &'a mut abi::events::BrewEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for BrewEvent<'a> {
    type Raw = abi::events::BrewEvent;

    fn wrap(raw: &'a mut abi::events::BrewEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BrewEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BrewEvent {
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

    ///  The results.
    pub fn results(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.results).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the results.
    pub fn set_results(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.results_out, items);
    }
}
