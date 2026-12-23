//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `BLOCK_PHYSICS`.
///
/// The record of [`BlockPhysics`](super::super::BlockPhysics).
#[derive(Debug)]
pub struct PhysicsEvent<'a> {
    raw: &'a mut abi::events::PhysicsEvent,
}

impl<'a> Event<'a> for PhysicsEvent<'a> {
    type Raw = abi::events::PhysicsEvent;

    fn wrap(raw: &'a mut abi::events::PhysicsEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PhysicsEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PhysicsEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The block that reacts.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The block that changed next to it.
    pub fn source(&self) -> abi::BlockPos {
        self.raw.source
    }

    ///  That block's state.
    pub fn source_state(&self) -> abi::BlockState {
        self.raw.source_state
    }
}

///  `BLOCK_DAMAGE` and `BLOCK_DAMAGE_ABORT`.
///
/// The record of [`BlockDamage`](super::super::BlockDamage), [`BlockDamageAbort`](super::super::BlockDamageAbort).
#[derive(Debug)]
pub struct BlockDamageEvent<'a> {
    raw: &'a mut abi::events::BlockDamageEvent,
}

impl<'a> Event<'a> for BlockDamageEvent<'a> {
    type Raw = abi::events::BlockDamageEvent;

    fn wrap(raw: &'a mut abi::events::BlockDamageEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockDamageEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockDamageEvent {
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

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The side it is hit on, one of `face`.
    pub fn face(&self) -> u32 {
        self.raw.face
    }

    ///  The player's item.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  Whether it breaks at once; changeable (`BLOCK_DAMAGE`).
    pub fn insta_break(&self) -> bool {
        self.raw.insta_break != 0
    }

    /// Changes `insta_break`.
    pub fn set_insta_break(&mut self, value: bool) {
        self.raw.insta_break = abi::Bool::from(value);
    }
}

///  `BLOCK_CAN_BUILD`.
///
/// The record of [`BlockCanBuild`](super::super::BlockCanBuild).
#[derive(Debug)]
pub struct CanBuildEvent<'a> {
    raw: &'a mut abi::events::CanBuildEvent,
}

impl<'a> Event<'a> for CanBuildEvent<'a> {
    type Raw = abi::events::CanBuildEvent;

    fn wrap(raw: &'a mut abi::events::CanBuildEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CanBuildEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CanBuildEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The player (`Uuid::NIL` for none).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The state to place.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The hand, one of `hand`.
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }

    ///  Whether it may be placed; changeable.
    pub fn buildable(&self) -> bool {
        self.raw.buildable != 0
    }

    /// Changes `buildable`.
    pub fn set_buildable(&mut self, value: bool) {
        self.raw.buildable = abi::Bool::from(value);
    }
}

///  `BLOCK_DISPENSE_ARMOR` and `BLOCK_SHEAR_ENTITY`.
///
/// The record of [`BlockDispenseArmor`](super::super::BlockDispenseArmor), [`BlockShearEntity`](super::super::BlockShearEntity).
#[derive(Debug)]
pub struct DispenseEntityEvent<'a> {
    raw: &'a mut abi::events::DispenseEntityEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for DispenseEntityEvent<'a> {
    type Raw = abi::events::DispenseEntityEvent;

    fn wrap(raw: &'a mut abi::events::DispenseEntityEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> DispenseEntityEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::DispenseEntityEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The dispenser.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The armor or the shears.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  What shearing drops.
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the drops.
    pub fn set_drops(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.drops_out, items);
    }
}

///  `BLOCK_DISPENSE_LOOT` and `LOOT_GENERATE`.
///
/// The record of [`BlockDispenseLoot`](super::super::BlockDispenseLoot), [`LootGenerate`](super::super::LootGenerate).
#[derive(Debug)]
pub struct LootEvent<'a> {
    raw: &'a mut abi::events::LootEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for LootEvent<'a> {
    type Raw = abi::events::LootEvent;

    fn wrap(raw: &'a mut abi::events::LootEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> LootEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::LootEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The block (trial spawner, vault, container).
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The container entity, e.g. a chest minecart (`Uuid::NIL` for a block).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The player behind it (`Uuid::NIL` for none).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The loot table, e.g. `minecraft:chests/simple_dungeon`.
    pub fn loot_table(&self) -> &'a str {
        self.lent.str(self.raw.loot_table)
    }

    ///  The loot.
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the loot.
    pub fn set_drops(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.drops_out, items);
    }
}

///  `BLOCK_REDSTONE`.
///
/// The record of [`BlockRedstone`](super::super::BlockRedstone).
#[derive(Debug)]
pub struct RedstoneEvent<'a> {
    raw: &'a mut abi::events::RedstoneEvent,
}

impl<'a> Event<'a> for RedstoneEvent<'a> {
    type Raw = abi::events::RedstoneEvent;

    fn wrap(raw: &'a mut abi::events::RedstoneEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RedstoneEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RedstoneEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The component.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The power it had (0 to 15).
    pub fn old_power(&self) -> i32 {
        self.raw.old_power
    }

    ///  The power it gets; changeable (0 to 15).
    pub fn new_power(&self) -> i32 {
        self.raw.new_power
    }

    /// Changes `new_power`.
    pub fn set_new_power(&mut self, value: i32) {
        self.raw.new_power = value;
    }
}

///  `ENTITY_BLOCK_FORM`.
///
/// The record of [`EntityBlockForm`](super::super::EntityBlockForm).
#[derive(Debug)]
pub struct EntityBlockFormEvent<'a> {
    raw: &'a mut abi::events::EntityBlockFormEvent,
}

impl<'a> Event<'a> for EntityBlockFormEvent<'a> {
    type Raw = abi::events::EntityBlockFormEvent;

    fn wrap(raw: &'a mut abi::events::EntityBlockFormEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityBlockFormEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityBlockFormEvent {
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

    ///  The state it gets.
    pub fn new_state(&self) -> abi::BlockState {
        self.raw.new_state
    }

    ///  The entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }
}

///  `SCULK_BLOOM`.
///
/// The record of [`SculkBloom`](super::super::SculkBloom).
#[derive(Debug)]
pub struct SculkBloomEvent<'a> {
    raw: &'a mut abi::events::SculkBloomEvent,
}

impl<'a> Event<'a> for SculkBloomEvent<'a> {
    type Raw = abi::events::SculkBloomEvent;

    fn wrap(raw: &'a mut abi::events::SculkBloomEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SculkBloomEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SculkBloomEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The catalyst.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The charge it spreads; changeable.
    pub fn charge(&self) -> i32 {
        self.raw.charge
    }

    /// Changes `charge`.
    pub fn set_charge(&mut self, value: i32) {
        self.raw.charge = value;
    }
}

///  `VAULT_DISPLAY_ITEM`.
///
/// The record of [`VaultDisplayItem`](super::super::VaultDisplayItem).
#[derive(Debug)]
pub struct BlockItemEvent<'a> {
    raw: &'a mut abi::events::BlockItemEvent,
}

impl<'a> Event<'a> for BlockItemEvent<'a> {
    type Raw = abi::events::BlockItemEvent;

    fn wrap(raw: &'a mut abi::events::BlockItemEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockItemEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockItemEvent {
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

    ///  The item; changeable.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  `VAULT_CHANGE_STATE`.
///
/// The record of [`VaultChangeState`](super::super::VaultChangeState).
#[derive(Debug)]
pub struct PlayerBlockChangeEvent<'a> {
    raw: &'a mut abi::events::PlayerBlockChangeEvent,
}

impl<'a> Event<'a> for PlayerBlockChangeEvent<'a> {
    type Raw = abi::events::PlayerBlockChangeEvent;

    fn wrap(raw: &'a mut abi::events::PlayerBlockChangeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PlayerBlockChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PlayerBlockChangeEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The player behind it (`Uuid::NIL` for none).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state now.
    pub fn old_state(&self) -> abi::BlockState {
        self.raw.old_state
    }

    ///  The state it gets.
    pub fn new_state(&self) -> abi::BlockState {
        self.raw.new_state
    }
}

///  `BEACON_APPLY_EFFECT`.
///
/// The record of [`BeaconApplyEffect`](super::super::BeaconApplyEffect).
#[derive(Debug)]
pub struct BeaconApplyEvent<'a> {
    raw: &'a mut abi::events::BeaconApplyEvent,
}

impl<'a> Event<'a> for BeaconApplyEvent<'a> {
    type Raw = abi::events::BeaconApplyEvent;

    fn wrap(raw: &'a mut abi::events::BeaconApplyEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BeaconApplyEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BeaconApplyEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The beacon.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The effect.
    pub fn effect(&self) -> abi::Key {
        self.raw.effect
    }

    ///  Its amplifier; changeable.
    pub fn amplifier(&self) -> i32 {
        self.raw.amplifier
    }

    /// Changes `amplifier`.
    pub fn set_amplifier(&mut self, value: i32) {
        self.raw.amplifier = value;
    }

    ///  Its duration in ticks; changeable.
    pub fn duration(&self) -> i32 {
        self.raw.duration
    }

    /// Changes `duration`.
    pub fn set_duration(&mut self, value: i32) {
        self.raw.duration = value;
    }

    ///  Whether it is the primary effect.
    pub fn primary(&self) -> bool {
        self.raw.primary != 0
    }
}

///  `BLOCK_BREAK_BLOCK`.
///
/// The record of [`BlockBreakBlock`](super::super::BlockBreakBlock).
#[derive(Debug)]
pub struct BlockBreakBlockEvent<'a> {
    raw: &'a mut abi::events::BlockBreakBlockEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for BlockBreakBlockEvent<'a> {
    type Raw = abi::events::BlockBreakBlockEvent;

    fn wrap(raw: &'a mut abi::events::BlockBreakBlockEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockBreakBlockEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockBreakBlockEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The broken block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The block that broke it.
    pub fn source(&self) -> abi::BlockPos {
        self.raw.source
    }

    ///  The drops.
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the drops.
    pub fn set_drops(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.drops_out, items);
    }
}

///  `BLOCK_BREAK_PROGRESS`.
///
/// The record of [`BlockBreakProgress`](super::super::BlockBreakProgress).
#[derive(Debug)]
pub struct BreakProgressEvent<'a> {
    raw: &'a mut abi::events::BreakProgressEvent,
}

impl<'a> Event<'a> for BreakProgressEvent<'a> {
    type Raw = abi::events::BreakProgressEvent;

    fn wrap(raw: &'a mut abi::events::BreakProgressEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BreakProgressEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BreakProgressEvent {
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

    ///  Who breaks it.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The progress (0 to 1).
    pub fn progress(&self) -> f32 {
        self.raw.progress
    }
}

///  `BLOCK_PRE_DISPENSE`.
///
/// The record of [`BlockPreDispense`](super::super::BlockPreDispense).
#[derive(Debug)]
pub struct PreDispenseEvent<'a> {
    raw: &'a mut abi::events::PreDispenseEvent,
}

impl<'a> Event<'a> for PreDispenseEvent<'a> {
    type Raw = abi::events::PreDispenseEvent;

    fn wrap(raw: &'a mut abi::events::PreDispenseEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PreDispenseEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PreDispenseEvent {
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

    ///  The stack in the slot.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The slot.
    pub fn slot(&self) -> i32 {
        self.raw.slot
    }
}

///  `PLAYER_SHEAR_BLOCK`.
///
/// The record of [`PlayerShearBlock`](super::super::PlayerShearBlock).
#[derive(Debug)]
pub struct ShearBlockEvent<'a> {
    raw: &'a mut abi::events::ShearBlockEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ShearBlockEvent<'a> {
    type Raw = abi::events::ShearBlockEvent;

    fn wrap(raw: &'a mut abi::events::ShearBlockEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ShearBlockEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ShearBlockEvent {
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

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The shears.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The hand, one of `hand`.
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }

    ///  The drops.
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the drops.
    pub fn set_drops(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.drops_out, items);
    }
}

///  `TARGET_HIT`.
///
/// The record of [`TargetHit`](super::super::TargetHit).
#[derive(Debug)]
pub struct TargetHitEvent<'a> {
    raw: &'a mut abi::events::TargetHitEvent,
}

impl<'a> Event<'a> for TargetHitEvent<'a> {
    type Raw = abi::events::TargetHitEvent;

    fn wrap(raw: &'a mut abi::events::TargetHitEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TargetHitEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TargetHitEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The target block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The projectile.
    pub fn projectile(&self) -> abi::Uuid {
        self.raw.projectile
    }

    ///  The side it hit, one of `face`.
    pub fn face(&self) -> u32 {
        self.raw.face
    }

    ///  The signal strength (1 to 15); changeable.
    pub fn signal(&self) -> i32 {
        self.raw.signal
    }

    /// Changes `signal`.
    pub fn set_signal(&mut self, value: i32) {
        self.raw.signal = value;
    }
}

///  `BLOCK_DESTROY`.
///
/// The record of [`BlockDestroy`](super::super::BlockDestroy).
#[derive(Debug)]
pub struct BlockDestroyEvent<'a> {
    raw: &'a mut abi::events::BlockDestroyEvent,
}

impl<'a> Event<'a> for BlockDestroyEvent<'a> {
    type Raw = abi::events::BlockDestroyEvent;

    fn wrap(raw: &'a mut abi::events::BlockDestroyEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockDestroyEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockDestroyEvent {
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
    pub fn old_state(&self) -> abi::BlockState {
        self.raw.old_state
    }

    ///  The state it gets.
    pub fn new_state(&self) -> abi::BlockState {
        self.raw.new_state
    }

    ///  Whether it drops; changeable.
    pub fn drops(&self) -> bool {
        self.raw.drops != 0
    }

    /// Changes `drops`.
    pub fn set_drops(&mut self, value: bool) {
        self.raw.drops = abi::Bool::from(value);
    }

    ///  Whether the break effect plays; changeable.
    pub fn effect(&self) -> bool {
        self.raw.effect != 0
    }

    /// Changes `effect`.
    pub fn set_effect(&mut self, value: bool) {
        self.raw.effect = abi::Bool::from(value);
    }
}

///  `COMPOST_ITEM`.
///
/// The record of [`CompostItem`](super::super::CompostItem).
#[derive(Debug)]
pub struct CompostEvent<'a> {
    raw: &'a mut abi::events::CompostEvent,
}

impl<'a> Event<'a> for CompostEvent<'a> {
    type Raw = abi::events::CompostEvent;

    fn wrap(raw: &'a mut abi::events::CompostEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CompostEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CompostEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The composter.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The villager or player (`Uuid::NIL` for a hopper).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The item.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  Whether the level rises; changeable. Before 1.52 it was set for every item.
    pub fn raise(&self) -> bool {
        self.raw.raise != 0
    }

    /// Changes `raise`.
    pub fn set_raise(&mut self, value: bool) {
        self.raw.raise = abi::Bool::from(value);
    }

    ///  Since 1.52. By how many levels it rises, 0 for none; changeable.
    pub fn levels(&self) -> i32 {
        self.raw.levels
    }

    /// Changes `levels`.
    pub fn set_levels(&mut self, value: i32) {
        self.raw.levels = value;
    }
}

///  `BLOCK_PHYSICS_BATCH`. Since 1.29. The `BLOCK_PHYSICS` events of one block change's
///  neighbours, in the order the single events would fire, for a handler with
///  `subscribe_flag::BATCH`. Each entry is one
///  event; the world does not change between them.
///
/// The record of [`BlockPhysicsBatch`](super::super::BlockPhysicsBatch).
#[derive(Debug)]
pub struct PhysicsBatchEvent<'a> {
    raw: &'a mut abi::events::PhysicsBatchEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PhysicsBatchEvent<'a> {
    type Raw = abi::events::PhysicsBatchEvent;

    fn wrap(raw: &'a mut abi::events::PhysicsBatchEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PhysicsBatchEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PhysicsBatchEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The state of the block that changed (the `source_state` of every entry).
    pub fn source_state(&self) -> abi::BlockState {
        self.raw.source_state
    }

    ///  The events (at least 2); valid only during the call.
    pub fn entries(&mut self) -> &mut [abi::events::PhysicsEntry] {
        self.lent.items_mut(self.raw.entries)
    }
}
