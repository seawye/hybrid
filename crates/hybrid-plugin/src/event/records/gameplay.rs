//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  Since 1.8. `EQUIPMENT_CHANGE`.
///
/// The record of [`EquipmentChange`](super::super::EquipmentChange).
#[derive(Debug)]
pub struct EquipmentChangeEvent<'a> {
    raw: &'a mut abi::events::EquipmentChangeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for EquipmentChangeEvent<'a> {
    type Raw = abi::events::EquipmentChangeEvent;

    fn wrap(raw: &'a mut abi::events::EquipmentChangeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EquipmentChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EquipmentChangeEvent {
        self.raw
    }

    ///  The living entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The slots that changed, in `EquipmentSlot` order.
    pub fn changes(&self) -> &'a [abi::events::EquipmentChange] {
        self.lent.items(self.raw.changes)
    }
}

///  `ENTITY_EXHAUSTION`. Since 1.4.
///
/// The record of [`EntityExhaustion`](super::super::EntityExhaustion).
#[derive(Debug)]
pub struct ExhaustionEvent<'a> {
    raw: &'a mut abi::events::ExhaustionEvent,
}

impl<'a> Event<'a> for ExhaustionEvent<'a> {
    type Raw = abi::events::ExhaustionEvent;

    fn wrap(raw: &'a mut abi::events::ExhaustionEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ExhaustionEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ExhaustionEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  One of `exhaustion_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }

    ///  The exhaustion; changeable.
    pub fn amount(&self) -> f32 {
        self.raw.amount
    }

    /// Changes `amount`.
    pub fn set_amount(&mut self, value: f32) {
        self.raw.amount = value;
    }
}

///  `ITEM_DAMAGE`. Since 1.4.
///
/// The record of [`ItemDamage`](super::super::ItemDamage).
#[derive(Debug)]
pub struct ItemDamageEvent<'a> {
    raw: &'a mut abi::events::ItemDamageEvent,
}

impl<'a> Event<'a> for ItemDamageEvent<'a> {
    type Raw = abi::events::ItemDamageEvent;

    fn wrap(raw: &'a mut abi::events::ItemDamageEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ItemDamageEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ItemDamageEvent {
        self.raw
    }

    ///  The entity holding or wearing it.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The item.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The damage after Unbreaking; changeable.
    pub fn damage(&self) -> i32 {
        self.raw.damage
    }

    /// Changes `damage`.
    pub fn set_damage(&mut self, value: i32) {
        self.raw.damage = value;
    }

    ///  The damage before Unbreaking.
    pub fn original(&self) -> i32 {
        self.raw.original
    }
}

///  `ITEM_BREAK`. Since 1.4.
///
/// The record of [`ItemBreak`](super::super::ItemBreak).
#[derive(Debug)]
pub struct EntityItemEvent<'a> {
    raw: &'a mut abi::events::EntityItemEvent,
}

impl<'a> Event<'a> for EntityItemEvent<'a> {
    type Raw = abi::events::EntityItemEvent;

    fn wrap(raw: &'a mut abi::events::EntityItemEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityItemEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityItemEvent {
        self.raw
    }

    ///  The entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The item (before it broke).
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  `PLAYER_ITEM_MEND`. Since 1.4.
///
/// The record of [`PlayerItemMend`](super::super::PlayerItemMend).
#[derive(Debug)]
pub struct ItemMendEvent<'a> {
    raw: &'a mut abi::events::ItemMendEvent,
}

impl<'a> Event<'a> for ItemMendEvent<'a> {
    type Raw = abi::events::ItemMendEvent;

    fn wrap(raw: &'a mut abi::events::ItemMendEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ItemMendEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ItemMendEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The item.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  The equipment slot, one of `players::equipment_slot`.
    pub fn slot(&self) -> u32 {
        self.raw.slot
    }

    ///  The orb.
    pub fn orb(&self) -> abi::Uuid {
        self.raw.orb
    }

    ///  The durability it repairs; changeable.
    pub fn repair(&self) -> i32 {
        self.raw.repair
    }

    /// Changes `repair`.
    pub fn set_repair(&mut self, value: i32) {
        self.raw.repair = value;
    }

    ///  The experience it uses for that.
    pub fn experience(&self) -> i32 {
        self.raw.experience
    }
}

///  `PLAYER_LEVEL_CHANGE`. Since 1.4.
///
/// The record of [`PlayerLevelChange`](super::super::PlayerLevelChange).
#[derive(Debug)]
pub struct LevelChangeEvent<'a> {
    raw: &'a mut abi::events::LevelChangeEvent,
}

impl<'a> Event<'a> for LevelChangeEvent<'a> {
    type Raw = abi::events::LevelChangeEvent;

    fn wrap(raw: &'a mut abi::events::LevelChangeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> LevelChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::LevelChangeEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The level before.
    pub fn old_level(&self) -> i32 {
        self.raw.old_level
    }

    ///  The level now.
    pub fn new_level(&self) -> i32 {
        self.raw.new_level
    }
}

///  `ENTITY_TOGGLE`. Since 1.4.
///
/// The record of [`EntityToggle`](super::super::EntityToggle).
#[derive(Debug)]
pub struct EntityToggleEvent<'a> {
    raw: &'a mut abi::events::EntityToggleEvent,
}

impl<'a> Event<'a> for EntityToggleEvent<'a> {
    type Raw = abi::events::EntityToggleEvent;

    fn wrap(raw: &'a mut abi::events::EntityToggleEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityToggleEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityToggleEvent {
        self.raw
    }

    ///  The entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  One of `toggle_kind`.
    pub fn toggle(&self) -> u32 {
        self.raw.toggle
    }

    ///  Whether it starts.
    pub fn on(&self) -> bool {
        self.raw.on != 0
    }
}

///  `ENTITY_MERGE`. Since 1.4.
///
/// The record of [`EntityMerge`](super::super::EntityMerge).
#[derive(Debug)]
pub struct MergeEvent<'a> {
    raw: &'a mut abi::events::MergeEvent,
}

impl<'a> Event<'a> for MergeEvent<'a> {
    type Raw = abi::events::MergeEvent;

    fn wrap(raw: &'a mut abi::events::MergeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> MergeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::MergeEvent {
        self.raw
    }

    ///  The item or orb that merges into the other and goes.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The one that stays.
    pub fn target(&self) -> abi::Uuid {
        self.raw.target
    }
}

///  `PRE_CREATURE_SPAWN`. Since 1.4.
///
/// The record of [`PreCreatureSpawn`](super::super::PreCreatureSpawn).
#[derive(Debug)]
pub struct PreSpawnEvent<'a> {
    raw: &'a mut abi::events::PreSpawnEvent,
}

impl<'a> Event<'a> for PreSpawnEvent<'a> {
    type Raw = abi::events::PreSpawnEvent;

    fn wrap(raw: &'a mut abi::events::PreSpawnEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PreSpawnEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PreSpawnEvent {
        self.raw
    }

    ///  The mob's type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  Where.
    pub fn at(&self) -> abi::Location {
        self.raw.at
    }

    ///  One of `spawn_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }

    ///  The spawner (`spawn_reason::SPAWNER` only).
    pub fn spawner(&self) -> abi::BlockPos {
        self.raw.spawner
    }

    ///  When cancelled: whether the spawner or the spawn cycle stops trying this tick;
    ///  changeable.
    pub fn abort(&self) -> bool {
        self.raw.abort != 0
    }

    /// Changes `abort`.
    pub fn set_abort(&mut self, value: bool) {
        self.raw.abort = abi::Bool::from(value);
    }
}

///  `ENTITY_POTION_EFFECT`. Since 1.4.
///
/// The record of [`EntityPotionEffect`](super::super::EntityPotionEffect).
#[derive(Debug)]
pub struct PotionEffectEvent<'a> {
    raw: &'a mut abi::events::PotionEffectEvent,
}

impl<'a> Event<'a> for PotionEffectEvent<'a> {
    type Raw = abi::events::PotionEffectEvent;

    fn wrap(raw: &'a mut abi::events::PotionEffectEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PotionEffectEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PotionEffectEvent {
        self.raw
    }

    ///  The living entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The effect, e.g. the key of `minecraft:speed`.
    pub fn effect(&self) -> abi::Key {
        self.raw.effect
    }

    ///  One of `effect_action`.
    pub fn action(&self) -> u32 {
        self.raw.action
    }

    ///  One of `effect_cause`.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }

    ///  The entity that applies it (`Uuid::NIL` for none).
    pub fn source(&self) -> abi::Uuid {
        self.raw.source
    }

    ///  Whether there was an effect before; the `old_` fields are 0 otherwise.
    pub fn had_old(&self) -> bool {
        self.raw.had_old != 0
    }

    ///  Its amplifier (0 is level I).
    pub fn old_amplifier(&self) -> i32 {
        self.raw.old_amplifier
    }

    ///  Its duration in ticks (-1: infinite).
    pub fn old_duration(&self) -> i32 {
        self.raw.old_duration
    }

    ///  Its bits of `effect_flag`.
    pub fn old_flags(&self) -> u32 {
        self.raw.old_flags
    }

    ///  Whether there is an effect after; the `new_` fields are 0 otherwise.
    pub fn has_new(&self) -> bool {
        self.raw.has_new != 0
    }

    ///  Its amplifier.
    pub fn new_amplifier(&self) -> i32 {
        self.raw.new_amplifier
    }

    ///  Its duration in ticks.
    pub fn new_duration(&self) -> i32 {
        self.raw.new_duration
    }

    ///  Its bits of `effect_flag`.
    pub fn new_flags(&self) -> u32 {
        self.raw.new_flags
    }

    ///  `effect_action::CHANGED`: whether the new effect replaces the old one;
    ///  changeable.
    pub fn replace(&self) -> bool {
        self.raw.replace != 0
    }

    /// Changes `replace`.
    pub fn set_replace(&mut self, value: bool) {
        self.raw.replace = abi::Bool::from(value);
    }
}

///  `GAMEPLAY_ACTION`, `ENTITY_AIR_CHANGE`, `ENTITY_WORLD_CHANGE`. Since 1.4. One record for the smaller actions of entities;
///  `Self::action` says which and which fields it fills (the others are empty).
///
/// The record of [`GameplayAction`](super::super::GameplayAction), [`EntityAirChange`](super::super::EntityAirChange), [`EntityWorldChange`](super::super::EntityWorldChange), [`ClientTickEnd`](super::super::ClientTickEnd), [`EntityMove`](super::super::EntityMove), [`PlayerChunkSend`](super::super::PlayerChunkSend), [`EntityCollide`](super::super::EntityCollide), [`EntityEffectTick`](super::super::EntityEffectTick), [`EntityJump`](super::super::EntityJump), [`EntityPathfind`](super::super::EntityPathfind), [`EndermanAttackPlayer`](super::super::EndermanAttackPlayer), [`EntityInsideBlock`](super::super::EntityInsideBlock), [`SlimePathfind`](super::super::SlimePathfind), [`PlayerNaturalSpawn`](super::super::PlayerNaturalSpawn).
#[derive(Debug)]
pub struct ActionEvent<'a> {
    raw: &'a mut abi::events::ActionEvent,
}

impl<'a> Event<'a> for ActionEvent<'a> {
    type Raw = abi::events::ActionEvent;

    fn wrap(raw: &'a mut abi::events::ActionEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ActionEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ActionEvent {
        self.raw
    }

    ///  One of `gameplay_action`.
    pub fn action(&self) -> u32 {
        self.raw.action
    }

    ///  The entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  A second entity (`Uuid::NIL` for none).
    pub fn other(&self) -> abi::Uuid {
        self.raw.other
    }

    ///  Its type.
    pub fn other_kind(&self) -> abi::Key {
        self.raw.other_kind
    }

    ///  A third entity (`Uuid::NIL` for none).
    pub fn holder(&self) -> abi::Uuid {
        self.raw.holder
    }

    ///  A code of the action.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }

    ///  An identifier of the action.
    pub fn key(&self) -> abi::Key {
        self.raw.key
    }

    ///  An item.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  A second item.
    pub fn other_item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.other_item)
    }

    ///  A block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Where from.
    pub fn from(&self) -> abi::Location {
        self.raw.from
    }

    ///  Where to, or a vector as its position; changeable where the action says so.
    pub fn to(&self) -> abi::Location {
        self.raw.to
    }

    /// Changes `to`.
    pub fn set_to(&mut self, value: abi::Location) {
        self.raw.to = value;
    }

    ///  A number; changeable where the action says so.
    pub fn amount(&self) -> f64 {
        self.raw.amount
    }

    /// Changes `amount`.
    pub fn set_amount(&mut self, value: f64) {
        self.raw.amount = value;
    }

    ///  An integer; changeable where the action says so.
    pub fn value(&self) -> i32 {
        self.raw.value
    }

    /// Changes `value`.
    pub fn set_value(&mut self, value: i32) {
        self.raw.value = value;
    }

    ///  A second integer.
    pub fn extra(&self) -> i32 {
        self.raw.extra
    }

    ///  Flags; changeable where the action says so.
    pub fn flags(&self) -> u32 {
        self.raw.flags
    }

    /// Changes `flags`.
    pub fn set_flags(&mut self, value: u32) {
        self.raw.flags = value;
    }
}

///  Since 1.50. `ENTITY_DYING`: before anything of the death happens. The handlers run with
///  the entity still in the world and what it carries still on it; it loses that after the
///  event, whatever they put there.
///
/// The record of [`EntityDying`](super::super::EntityDying).
#[derive(Debug)]
pub struct EntityDyingEvent<'a> {
    raw: &'a mut abi::events::EntityDyingEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for EntityDyingEvent<'a> {
    type Raw = abi::events::EntityDyingEvent;

    fn wrap(raw: &'a mut abi::events::EntityDyingEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityDyingEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityDyingEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The entity responsible (`Uuid::NIL` for none).
    pub fn killer(&self) -> abi::Uuid {
        self.raw.killer
    }

    ///  The damage type that kills it.
    pub fn damage_type(&self) -> abi::Key {
        self.raw.damage_type
    }

    ///  What it drops.
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the drops (none for no drops).
    pub fn set_drops(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.drops_out, items);
    }

    ///  The experience it drops; changeable.
    pub fn experience(&self) -> i32 {
        self.raw.experience
    }

    /// Changes `experience`.
    pub fn set_experience(&mut self, value: i32) {
        self.raw.experience = value;
    }

    ///  The sound of the death; changeable, `key::NONE`
    ///  for none.
    pub fn sound(&self) -> abi::Key {
        self.raw.sound
    }

    /// Changes `sound`.
    pub fn set_sound(&mut self, value: abi::Key) {
        self.raw.sound = value;
    }

    ///  Its category, one of
    ///  `sound_source`; changeable.
    pub fn sound_source(&self) -> u32 {
        self.raw.sound_source
    }

    /// Changes `sound_source`.
    pub fn set_sound_source(&mut self, value: u32) {
        self.raw.sound_source = value;
    }

    ///  Its volume; changeable.
    pub fn sound_volume(&self) -> f32 {
        self.raw.sound_volume
    }

    /// Changes `sound_volume`.
    pub fn set_sound_volume(&mut self, value: f32) {
        self.raw.sound_volume = value;
    }

    ///  Its pitch; changeable.
    pub fn sound_pitch(&self) -> f32 {
        self.raw.sound_pitch
    }

    /// Changes `sound_pitch`.
    pub fn set_sound_pitch(&mut self, value: f32) {
        self.raw.sound_pitch = value;
    }

    ///  Whether it plays; changeable.
    pub fn play_sound(&self) -> bool {
        self.raw.play_sound != 0
    }

    /// Changes `play_sound`.
    pub fn set_play_sound(&mut self, value: bool) {
        self.raw.play_sound = abi::Bool::from(value);
    }

    ///  The health it lives on with when a handler cancels the event (its maximum health);
    ///  changeable.
    pub fn revive_health(&self) -> f64 {
        self.raw.revive_health
    }

    /// Changes `revive_health`.
    pub fn set_revive_health(&mut self, value: f64) {
        self.raw.revive_health = value;
    }
}

///  `ENTITY_LOAD_CROSSBOW`. Since 1.52.
///
/// The record of [`EntityLoadCrossbow`](super::super::EntityLoadCrossbow).
#[derive(Debug)]
pub struct LoadCrossbowEvent<'a> {
    raw: &'a mut abi::events::LoadCrossbowEvent,
}

impl<'a> Event<'a> for LoadCrossbowEvent<'a> {
    type Raw = abi::events::LoadCrossbowEvent;

    fn wrap(raw: &'a mut abi::events::LoadCrossbowEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> LoadCrossbowEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::LoadCrossbowEvent {
        self.raw
    }

    ///  Who loads it.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The crossbow, not loaded yet.
    pub fn crossbow(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.crossbow)
    }

    ///  The hand holding it (`hand`).
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }

    ///  Whether the load uses up the arrow or rocket; changeable. A projectile that cost
    ///  nothing cannot be picked up, except in creative mode.
    pub fn consume(&self) -> bool {
        self.raw.consume != 0
    }

    /// Changes `consume`.
    pub fn set_consume(&mut self, value: bool) {
        self.raw.consume = abi::Bool::from(value);
    }
}
