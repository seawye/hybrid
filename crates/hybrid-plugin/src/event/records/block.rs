//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `BLOCK_DROP`.
///
/// The record of [`BlockDrop`](super::super::BlockDrop).
#[derive(Debug)]
pub struct BlockDropEvent<'a> {
    raw: &'a mut abi::events::BlockDropEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for BlockDropEvent<'a> {
    type Raw = abi::events::BlockDropEvent;

    fn wrap(raw: &'a mut abi::events::BlockDropEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockDropEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockDropEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  Who broke it (`Uuid::NIL` for none).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The broken state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The drops.
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the drops.
    pub fn set_drops(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.drops_out, items);
    }

    ///  The experience; changeable.
    pub fn experience(&self) -> i32 {
        self.raw.experience
    }

    /// Changes `experience`.
    pub fn set_experience(&mut self, value: i32) {
        self.raw.experience = value;
    }

    ///  Since 1.34. The block entity before a player removed it, as SNBT, or empty.
    pub fn block_entity(&self) -> &'a str {
        self.lent.str(self.raw.block_entity)
    }

    ///  Since 1.48. The item entity of each entry of `drops`, made but not yet in the
    ///  world: a handler reads and changes them (their stacks too) with the entity
    ///  functions, and one it removes does not drop. Entity queries leave them out. What
    ///  is left joins the world after the event.
    pub fn entities(&self) -> &'a [abi::Uuid] {
        self.lent.items(self.raw.entities)
    }

    ///  Since 1.48. One byte per entry of `entities`, 1 at the start: a handler sets an
    ///  entry to 0 so that item does not drop.
    pub fn add(&mut self) -> &mut [u8] {
        self.lent.items_mut(self.raw.add)
    }
}

///  `BLOCK_GROW`, `BLOCK_FORM`, `BLOCK_SPREAD`, `BLOCK_FADE`, `LEAVES_DECAY` and
///  `BLOCK_BURN`.
///
/// The record of [`BlockGrow`](super::super::BlockGrow), [`BlockForm`](super::super::BlockForm), [`BlockSpread`](super::super::BlockSpread), [`BlockFade`](super::super::BlockFade), [`LeavesDecay`](super::super::LeavesDecay), [`BlockBurn`](super::super::BlockBurn), [`MoistureChange`](super::super::MoistureChange), [`FluidLevelChange`](super::super::FluidLevelChange), [`DragonEggForm`](super::super::DragonEggForm).
#[derive(Debug)]
pub struct BlockChangeEvent<'a> {
    raw: &'a mut abi::events::BlockChangeEvent,
}

impl<'a> Event<'a> for BlockChangeEvent<'a> {
    type Raw = abi::events::BlockChangeEvent;

    fn wrap(raw: &'a mut abi::events::BlockChangeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockChangeEvent {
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

    ///  Its state now.
    pub fn old_state(&self) -> abi::BlockState {
        self.raw.old_state
    }

    ///  The state it gets (`block_state::NONE` for leaves that decay and burnt blocks:
    ///  they become air).
    pub fn new_state(&self) -> abi::BlockState {
        self.raw.new_state
    }
}

///  `BLOCK_FLUID_FLOW`.
///
/// The record of [`BlockFluidFlow`](super::super::BlockFluidFlow).
#[derive(Debug)]
pub struct FluidFlowEvent<'a> {
    raw: &'a mut abi::events::FluidFlowEvent,
}

impl<'a> Event<'a> for FluidFlowEvent<'a> {
    type Raw = abi::events::FluidFlowEvent;

    fn wrap(raw: &'a mut abi::events::FluidFlowEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> FluidFlowEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::FluidFlowEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The block the fluid flows from.
    pub fn from(&self) -> abi::BlockPos {
        self.raw.from
    }

    ///  The block it flows into.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  That block's state now.
    pub fn old_state(&self) -> abi::BlockState {
        self.raw.old_state
    }

    ///  The state it gets.
    pub fn new_state(&self) -> abi::BlockState {
        self.raw.new_state
    }
}

///  `BLOCK_IGNITE`.
///
/// The record of [`BlockIgnite`](super::super::BlockIgnite).
#[derive(Debug)]
pub struct IgniteEvent<'a> {
    raw: &'a mut abi::events::IgniteEvent,
}

impl<'a> Event<'a> for IgniteEvent<'a> {
    type Raw = abi::events::IgniteEvent;

    fn wrap(raw: &'a mut abi::events::IgniteEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> IgniteEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::IgniteEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The fire's block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  One of `ignite_cause`.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }

    ///  The entity that caused it (`Uuid::NIL` when unknown).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The player that caused it (`Uuid::NIL` when unknown).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }
}

///  `STRUCTURE_GROW`.
///
/// The record of [`StructureGrow`](super::super::StructureGrow).
#[derive(Debug)]
pub struct StructureGrowEvent<'a> {
    raw: &'a mut abi::events::StructureGrowEvent,
}

impl<'a> Event<'a> for StructureGrowEvent<'a> {
    type Raw = abi::events::StructureGrowEvent;

    fn wrap(raw: &'a mut abi::events::StructureGrowEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> StructureGrowEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::StructureGrowEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The sapling or mushroom.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The player when bone meal did it (`Uuid::NIL` otherwise).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }
}

///  `BLOCK_PISTON`.
///
/// The record of [`BlockPiston`](super::super::BlockPiston).
#[derive(Debug)]
pub struct PistonEvent<'a> {
    raw: &'a mut abi::events::PistonEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PistonEvent<'a> {
    type Raw = abi::events::PistonEvent;

    fn wrap(raw: &'a mut abi::events::PistonEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PistonEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PistonEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The piston.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  Whether it extends (else it retracts).
    pub fn extending(&self) -> bool {
        self.raw.extending != 0
    }

    ///  Its facing, one of `face`.
    pub fn facing(&self) -> u32 {
        self.raw.facing
    }

    ///  The blocks it moves.
    pub fn moved(&self) -> &'a [abi::BlockPos] {
        self.lent.items(self.raw.moved)
    }

    ///  The blocks it breaks.
    pub fn broken(&self) -> &'a [abi::BlockPos] {
        self.lent.items(self.raw.broken)
    }
}

///  `SIGN_CHANGE`.
///
/// The record of [`SignChange`](super::super::SignChange).
#[derive(Debug)]
pub struct SignChangeEvent<'a> {
    raw: &'a mut abi::events::SignChangeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for SignChangeEvent<'a> {
    type Raw = abi::events::SignChangeEvent;

    fn wrap(raw: &'a mut abi::events::SignChangeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SignChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SignChangeEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The sign.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Whether the front side changes (else the back).
    pub fn front(&self) -> bool {
        self.raw.front != 0
    }

    ///  The four lines as plain text.
    pub fn lines(&self) -> Vec<&'a str> {
        self.lent.strs(self.raw.lines)
    }

    ///  Replaces the lines: a JSON array of four texts (strings or components).
    pub fn set_lines(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.lines_out, text);
    }
}

///  `BLOCK_DISPENSE`.
///
/// The record of [`BlockDispense`](super::super::BlockDispense).
#[derive(Debug)]
pub struct DispenseEvent<'a> {
    raw: &'a mut abi::events::DispenseEvent,
}

impl<'a> Event<'a> for DispenseEvent<'a> {
    type Raw = abi::events::DispenseEvent;

    fn wrap(raw: &'a mut abi::events::DispenseEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> DispenseEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::DispenseEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The dispenser or dropper.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The stack it dispenses; changeable.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  `BLOCK_RECEIVE_GAME_EVENT`. Since 1.3.
///
/// The record of [`BlockReceiveGameEvent`](super::super::BlockReceiveGameEvent).
#[derive(Debug)]
pub struct BlockGameEvent<'a> {
    raw: &'a mut abi::events::BlockGameEvent,
}

impl<'a> Event<'a> for BlockGameEvent<'a> {
    type Raw = abi::events::BlockGameEvent;

    fn wrap(raw: &'a mut abi::events::BlockGameEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockGameEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockGameEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The listening block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The game event, e.g. the key of `minecraft:step`.
    pub fn event(&self) -> abi::Key {
        self.raw.event
    }

    ///  The entity that caused it (zero for none).
    pub fn source(&self) -> abi::Uuid {
        self.raw.source
    }
}
