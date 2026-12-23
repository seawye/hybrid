//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `ENTITY_DAMAGE`.
///
/// The record of [`EntityDamage`](super::super::EntityDamage).
#[derive(Debug)]
pub struct EntityDamageEvent<'a> {
    raw: &'a mut abi::events::EntityDamageEvent,
}

impl<'a> Event<'a> for EntityDamageEvent<'a> {
    type Raw = abi::events::EntityDamageEvent;

    fn wrap(raw: &'a mut abi::events::EntityDamageEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityDamageEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityDamageEvent {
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

    ///  The damage type.
    pub fn damage_type(&self) -> abi::Key {
        self.raw.damage_type
    }

    ///  The damage after armour-independent scaling; changeable.
    pub fn amount(&self) -> f32 {
        self.raw.amount
    }

    /// Changes `amount`.
    pub fn set_amount(&mut self, value: f32) {
        self.raw.amount = value;
    }

    ///  The entity responsible (the shooter of a projectile; `Uuid::NIL` for none).
    pub fn attacker(&self) -> abi::Uuid {
        self.raw.attacker
    }

    ///  The entity that hit directly (the projectile; `Uuid::NIL` for none).
    pub fn direct(&self) -> abi::Uuid {
        self.raw.direct
    }

    ///  Since 1.21. The damage protection of the entity's enchanted equipment against
    ///  this damage (`EnchantmentHelper.getDamageProtection`, before the cap of 20); 0
    ///  for none or damage that bypasses enchantments. Chance conditions of an
    ///  enchantment's effect count as met.
    pub fn protection(&self) -> f32 {
        self.raw.protection
    }

    ///  Since 1.41. The entity's armour (`getArmorValue`) when the event fires: what
    ///  the server reduces the damage with after the event unless the damage type
    ///  bypasses armour. 0 for an entity without armour.
    pub fn armor(&self) -> f32 {
        self.raw.armor
    }

    ///  Since 1.41. Its armour toughness (`ARMOR_TOUGHNESS`) when the event fires.
    pub fn toughness(&self) -> f32 {
        self.raw.toughness
    }

    ///  Since 1.41. The amplifier of its Resistance effect, -1 for none.
    pub fn resistance(&self) -> i32 {
        self.raw.resistance
    }

    ///  Since 1.41. Its absorption (`getAbsorptionAmount`), which takes the damage left
    ///  before its health.
    pub fn absorption(&self) -> f32 {
        self.raw.absorption
    }

    ///  Since 1.41. It wears something on its head: damage of `#damages_helmet` is cut
    ///  to three quarters (Bukkit's `HARD_HAT` modifier).
    pub fn helmet(&self) -> bool {
        self.raw.helmet != 0
    }
}

///  `ENTITY_DEATH`.
///
/// The record of [`EntityDeath`](super::super::EntityDeath).
#[derive(Debug)]
pub struct EntityDeathEvent<'a> {
    raw: &'a mut abi::events::EntityDeathEvent,
}

impl<'a> Event<'a> for EntityDeathEvent<'a> {
    type Raw = abi::events::EntityDeathEvent;

    fn wrap(raw: &'a mut abi::events::EntityDeathEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityDeathEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityDeathEvent {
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

    ///  The damage type that killed it.
    pub fn damage_type(&self) -> abi::Key {
        self.raw.damage_type
    }

    ///  The entity responsible (`Uuid::NIL` for none).
    pub fn killer(&self) -> abi::Uuid {
        self.raw.killer
    }
}

///  `ENTITY_SPAWN`.
///
/// The record of [`EntitySpawn`](super::super::EntitySpawn).
#[derive(Debug)]
pub struct EntitySpawnEvent<'a> {
    raw: &'a mut abi::events::EntitySpawnEvent,
}

impl<'a> Event<'a> for EntitySpawnEvent<'a> {
    type Raw = abi::events::EntitySpawnEvent;

    fn wrap(raw: &'a mut abi::events::EntitySpawnEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntitySpawnEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntitySpawnEvent {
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

    ///  One of `spawn_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }

    ///  Where.
    pub fn at(&self) -> abi::Location {
        self.raw.at
    }

    ///  The parent or spawner entity, `Uuid::NIL` for none.
    pub fn parent(&self) -> abi::Uuid {
        self.raw.parent
    }
}

///  `ENTITY_DROPS`.
///
/// The record of [`EntityDrops`](super::super::EntityDrops).
#[derive(Debug)]
pub struct EntityDropsEvent<'a> {
    raw: &'a mut abi::events::EntityDropsEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for EntityDropsEvent<'a> {
    type Raw = abi::events::EntityDropsEvent;

    fn wrap(raw: &'a mut abi::events::EntityDropsEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityDropsEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityDropsEvent {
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

    ///  The killer (`Uuid::NIL` for none).
    pub fn killer(&self) -> abi::Uuid {
        self.raw.killer
    }

    ///  The damage type.
    pub fn damage_type(&self) -> abi::Key {
        self.raw.damage_type
    }

    ///  The drops (a player's: its inventory).
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces the drops (none for no drops).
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
}

///  `ENTITY_TARGET`.
///
/// The record of [`EntityTarget`](super::super::EntityTarget).
#[derive(Debug)]
pub struct EntityTargetEvent<'a> {
    raw: &'a mut abi::events::EntityTargetEvent,
}

impl<'a> Event<'a> for EntityTargetEvent<'a> {
    type Raw = abi::events::EntityTargetEvent;

    fn wrap(raw: &'a mut abi::events::EntityTargetEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityTargetEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityTargetEvent {
        self.raw
    }

    ///  The mob.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The new target, `Uuid::NIL` when it forgets it.
    pub fn target(&self) -> abi::Uuid {
        self.raw.target
    }

    ///  One of `target_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }
}

///  `ENTITY_EXPLODE`.
///
/// The record of [`EntityExplode`](super::super::EntityExplode).
#[derive(Debug)]
pub struct ExplodeEvent<'a> {
    raw: &'a mut abi::events::ExplodeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ExplodeEvent<'a> {
    type Raw = abi::events::ExplodeEvent;

    fn wrap(raw: &'a mut abi::events::ExplodeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ExplodeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ExplodeEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  Its source entity, `Uuid::NIL` for a block.
    pub fn source(&self) -> abi::Uuid {
        self.raw.source
    }

    ///  The block that exploded (a bed or respawn anchor), when the source is no entity.
    pub fn source_pos(&self) -> abi::BlockPos {
        self.raw.source_pos
    }

    ///  That block's state, `block_state::NONE` for an entity source.
    pub fn source_state(&self) -> abi::BlockState {
        self.raw.source_state
    }

    ///  The centre.
    pub fn center(&self) -> abi::Vec3 {
        self.raw.center
    }

    ///  The radius; changeable.
    pub fn radius(&self) -> f32 {
        self.raw.radius
    }

    /// Changes `radius`.
    pub fn set_radius(&mut self, value: f32) {
        self.raw.radius = value;
    }

    ///  Flags from `worlds::explode_flag`; changeable.
    pub fn flags(&self) -> u32 {
        self.raw.flags
    }

    /// Changes `flags`.
    pub fn set_flags(&mut self, value: u32) {
        self.raw.flags = value;
    }

    ///  The blocks (not air) it would blow up.
    pub fn blocks(&self) -> &'a [abi::BlockPos] {
        self.lent.items(self.raw.blocks)
    }

    ///  One byte per entry of `blocks`, 1 at the start: a handler sets an entry to 0 to
    ///  keep that block.
    pub fn destroy(&mut self) -> &mut [u8] {
        self.lent.items_mut(self.raw.destroy)
    }
}

///  `ENTITY_PICKUP_ITEM`.
///
/// The record of [`EntityPickupItem`](super::super::EntityPickupItem).
#[derive(Debug)]
pub struct PickupEvent<'a> {
    raw: &'a mut abi::events::PickupEvent,
}

impl<'a> Event<'a> for PickupEvent<'a> {
    type Raw = abi::events::PickupEvent;

    fn wrap(raw: &'a mut abi::events::PickupEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PickupEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PickupEvent {
        self.raw
    }

    ///  The entity that picks up (a player or a mob).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The item, arrow or trident entity.
    pub fn item_entity(&self) -> abi::Uuid {
        self.raw.item_entity
    }

    ///  The stack.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  How many it takes.
    pub fn count(&self) -> u32 {
        self.raw.count
    }
}

///  `ENTITY_TAME`.
///
/// The record of [`EntityTame`](super::super::EntityTame).
#[derive(Debug)]
pub struct TameEvent<'a> {
    raw: &'a mut abi::events::TameEvent,
}

impl<'a> Event<'a> for TameEvent<'a> {
    type Raw = abi::events::TameEvent;

    fn wrap(raw: &'a mut abi::events::TameEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TameEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TameEvent {
        self.raw
    }

    ///  The animal.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The new owner.
    pub fn owner(&self) -> abi::Uuid {
        self.raw.owner
    }
}

///  `ENTITY_BREED`.
///
/// The record of [`EntityBreed`](super::super::EntityBreed).
#[derive(Debug)]
pub struct BreedEvent<'a> {
    raw: &'a mut abi::events::BreedEvent,
}

impl<'a> Event<'a> for BreedEvent<'a> {
    type Raw = abi::events::BreedEvent;

    fn wrap(raw: &'a mut abi::events::BreedEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BreedEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BreedEvent {
        self.raw
    }

    ///  The child (not yet added).
    pub fn child(&self) -> abi::Uuid {
        self.raw.child
    }

    ///  One parent.
    pub fn mother(&self) -> abi::Uuid {
        self.raw.mother
    }

    ///  The other parent.
    pub fn father(&self) -> abi::Uuid {
        self.raw.father
    }

    ///  The player who bred them (`Uuid::NIL` for none).
    pub fn breeder(&self) -> abi::Uuid {
        self.raw.breeder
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

///  `ENTITY_PORTAL`.
///
/// The record of [`EntityPortal`](super::super::EntityPortal), [`EntityPortalEnter`](super::super::EntityPortalEnter), [`EntityPortalReady`](super::super::EntityPortalReady), [`EntityPortalExit`](super::super::EntityPortalExit).
#[derive(Debug)]
pub struct PortalEvent<'a> {
    raw: &'a mut abi::events::PortalEvent,
}

impl<'a> Event<'a> for PortalEvent<'a> {
    type Raw = abi::events::PortalEvent;

    fn wrap(raw: &'a mut abi::events::PortalEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PortalEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PortalEvent {
        self.raw
    }

    ///  The entity (players too).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  One of `portal_kind`.
    pub fn portal(&self) -> u32 {
        self.raw.portal
    }

    ///  Where it is.
    pub fn from(&self) -> abi::Location {
        self.raw.from
    }

    ///  The destination; changeable, also its world.
    pub fn to(&self) -> abi::Location {
        self.raw.to
    }

    /// Changes `to`.
    pub fn set_to(&mut self, value: abi::Location) {
        self.raw.to = value;
    }
}

///  `ENTITY_TRANSFORM`.
///
/// The record of [`EntityTransform`](super::super::EntityTransform).
#[derive(Debug)]
pub struct TransformEvent<'a> {
    raw: &'a mut abi::events::TransformEvent,
}

impl<'a> Event<'a> for TransformEvent<'a> {
    type Raw = abi::events::TransformEvent;

    fn wrap(raw: &'a mut abi::events::TransformEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TransformEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TransformEvent {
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

    ///  The new entity.
    pub fn new_entity(&self) -> abi::Uuid {
        self.raw.new_entity
    }

    ///  The new type.
    pub fn new_kind(&self) -> abi::Key {
        self.raw.new_kind
    }

    ///  One of `transform_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }
}

///  `ENTITY_RESURRECT`.
///
/// The record of [`EntityResurrect`](super::super::EntityResurrect), [`ItemDespawn`](super::super::ItemDespawn).
#[derive(Debug)]
pub struct EntityEvent<'a> {
    raw: &'a mut abi::events::EntityEvent,
}

impl<'a> Event<'a> for EntityEvent<'a> {
    type Raw = abi::events::EntityEvent;

    fn wrap(raw: &'a mut abi::events::EntityEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityEvent {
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
}

///  `SHEEP_DYE_WOOL`.
///
/// The record of [`SheepDyeWool`](super::super::SheepDyeWool).
#[derive(Debug)]
pub struct SheepDyeEvent<'a> {
    raw: &'a mut abi::events::SheepDyeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for SheepDyeEvent<'a> {
    type Raw = abi::events::SheepDyeEvent;

    fn wrap(raw: &'a mut abi::events::SheepDyeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SheepDyeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SheepDyeEvent {
        self.raw
    }

    ///  The sheep.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The dye colour, e.g. `lime`.
    pub fn color(&self) -> &'a str {
        self.lent.str(self.raw.color)
    }
}

///  `ENTITY_DROP_ITEM`.
///
/// The record of [`EntityDropItem`](super::super::EntityDropItem).
#[derive(Debug)]
pub struct EntityDropItemEvent<'a> {
    raw: &'a mut abi::events::EntityDropItemEvent,
}

impl<'a> Event<'a> for EntityDropItemEvent<'a> {
    type Raw = abi::events::EntityDropItemEvent;

    fn wrap(raw: &'a mut abi::events::EntityDropItemEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EntityDropItemEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EntityDropItemEvent {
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

    ///  The item type.
    pub fn item(&self) -> abi::Key {
        self.raw.item
    }

    ///  Since 1.32. The item entity, made but not yet in the world (Bukkit's
    ///  `getItemDrop`; its stack is the drop); cancelled, it goes again.
    pub fn drop(&self) -> abi::Uuid {
        self.raw.drop
    }
}

///  `ENTITY_ATTRIBUTE_CHANGE` (not for the transient modifiers of effects and
///  equipment).
///
/// The record of [`EntityAttributeChange`](super::super::EntityAttributeChange).
#[derive(Debug)]
pub struct AttributeChangeEvent<'a> {
    raw: &'a mut abi::events::AttributeChangeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for AttributeChangeEvent<'a> {
    type Raw = abi::events::AttributeChangeEvent;

    fn wrap(raw: &'a mut abi::events::AttributeChangeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> AttributeChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::AttributeChangeEvent {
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

    ///  The attribute.
    pub fn attribute(&self) -> abi::Key {
        self.raw.attribute
    }

    ///  One of `attribute_change`.
    pub fn change(&self) -> u32 {
        self.raw.change
    }

    ///  The modifier id (empty for the base value).
    pub fn modifier(&self) -> &'a str {
        self.lent.str(self.raw.modifier)
    }

    ///  The new base value or the modifier's amount.
    pub fn amount(&self) -> f64 {
        self.raw.amount
    }

    ///  The modifier's operation (`entities::attribute_op`).
    pub fn operation(&self) -> u32 {
        self.raw.operation
    }
}

///  `ENTITY_REGAIN_HEALTH`. Since 1.3.
///
/// The record of [`EntityRegainHealth`](super::super::EntityRegainHealth).
#[derive(Debug)]
pub struct RegainHealthEvent<'a> {
    raw: &'a mut abi::events::RegainHealthEvent,
}

impl<'a> Event<'a> for RegainHealthEvent<'a> {
    type Raw = abi::events::RegainHealthEvent;

    fn wrap(raw: &'a mut abi::events::RegainHealthEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RegainHealthEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RegainHealthEvent {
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

    ///  The health regained; changeable.
    pub fn amount(&self) -> f32 {
        self.raw.amount
    }

    /// Changes `amount`.
    pub fn set_amount(&mut self, value: f32) {
        self.raw.amount = value;
    }

    ///  One of `regain_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }

    ///  Since 1.18. `SATIATED`: the fast regeneration of a full food bar with saturation.
    pub fn fast(&self) -> bool {
        self.raw.fast != 0
    }
}

///  `ENTITY_COMBUST`. Since 1.3.
///
/// The record of [`EntityCombust`](super::super::EntityCombust).
#[derive(Debug)]
pub struct CombustEvent<'a> {
    raw: &'a mut abi::events::CombustEvent,
}

impl<'a> Event<'a> for CombustEvent<'a> {
    type Raw = abi::events::CombustEvent;

    fn wrap(raw: &'a mut abi::events::CombustEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CombustEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CombustEvent {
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

    ///  How long it burns, in seconds; changeable.
    pub fn seconds(&self) -> f32 {
        self.raw.seconds
    }

    /// Changes `seconds`.
    pub fn set_seconds(&mut self, value: f32) {
        self.raw.seconds = value;
    }

    ///  One of `combust_cause`.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }

    ///  The entity that sets it on fire (`Uuid::NIL` unless the cause is an entity).
    pub fn combuster(&self) -> abi::Uuid {
        self.raw.combuster
    }

    ///  The block that sets it on fire (for the cause block).
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }
}

///  `ENTITY_SHOOT_BOW`. Since 1.3.
///
/// The record of [`EntityShootBow`](super::super::EntityShootBow).
#[derive(Debug)]
pub struct ShootBowEvent<'a> {
    raw: &'a mut abi::events::ShootBowEvent,
}

impl<'a> Event<'a> for ShootBowEvent<'a> {
    type Raw = abi::events::ShootBowEvent;

    fn wrap(raw: &'a mut abi::events::ShootBowEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ShootBowEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ShootBowEvent {
        self.raw
    }

    ///  The shooter.
    pub fn shooter(&self) -> abi::Uuid {
        self.raw.shooter
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  The bow or crossbow.
    pub fn bow(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.bow)
    }

    ///  The ammunition shot.
    pub fn consumable(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.consumable)
    }

    ///  The projectile (not in the world yet). Since 1.49 handlers read and write it like
    ///  any entity, and it is changeable: another entity's UUID (or `Uuid::NIL`) takes
    ///  its place. It does not fly then, but the shot counts: the ammunition is used up
    ///  and the weapon wears.
    pub fn projectile(&self) -> abi::Uuid {
        self.raw.projectile
    }

    /// Changes `projectile`.
    pub fn set_projectile(&mut self, value: abi::Uuid) {
        self.raw.projectile = value;
    }

    ///  Its type.
    pub fn projectile_kind(&self) -> abi::Key {
        self.raw.projectile_kind
    }

    ///  The hand holding the bow (`hand`).
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }

    ///  The force: a bow's draw (0 to 1), a crossbow's projectile speed. Before 1.48 a
    ///  bow's was the arrow's speed: three times the draw of a player, 1.6 of a mob.
    pub fn force(&self) -> f32 {
        self.raw.force
    }
}

///  `ENTITY_CHANGE_BLOCK`. Since 1.3.
///
/// The record of [`EntityChangeBlock`](super::super::EntityChangeBlock).
#[derive(Debug)]
pub struct ChangeBlockEvent<'a> {
    raw: &'a mut abi::events::ChangeBlockEvent,
}

impl<'a> Event<'a> for ChangeBlockEvent<'a> {
    type Raw = abi::events::ChangeBlockEvent;

    fn wrap(raw: &'a mut abi::events::ChangeBlockEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ChangeBlockEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ChangeBlockEvent {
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

    ///  The block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The state the block is about to get.
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }
}

///  `PROJECTILE_LAUNCH`.
///
/// The record of [`ProjectileLaunch`](super::super::ProjectileLaunch).
#[derive(Debug)]
pub struct ProjectileLaunchEvent<'a> {
    raw: &'a mut abi::events::ProjectileLaunchEvent,
}

impl<'a> Event<'a> for ProjectileLaunchEvent<'a> {
    type Raw = abi::events::ProjectileLaunchEvent;

    fn wrap(raw: &'a mut abi::events::ProjectileLaunchEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ProjectileLaunchEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ProjectileLaunchEvent {
        self.raw
    }

    ///  The projectile.
    pub fn projectile(&self) -> abi::Uuid {
        self.raw.projectile
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  Its shooter (`Uuid::NIL` for none).
    pub fn shooter(&self) -> abi::Uuid {
        self.raw.shooter
    }
}

///  `PROJECTILE_HIT`.
///
/// The record of [`ProjectileHit`](super::super::ProjectileHit).
#[derive(Debug)]
pub struct ProjectileHitEvent<'a> {
    raw: &'a mut abi::events::ProjectileHitEvent,
}

impl<'a> Event<'a> for ProjectileHitEvent<'a> {
    type Raw = abi::events::ProjectileHitEvent;

    fn wrap(raw: &'a mut abi::events::ProjectileHitEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ProjectileHitEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ProjectileHitEvent {
        self.raw
    }

    ///  The projectile.
    pub fn projectile(&self) -> abi::Uuid {
        self.raw.projectile
    }

    ///  Its shooter (`Uuid::NIL` for none).
    pub fn shooter(&self) -> abi::Uuid {
        self.raw.shooter
    }

    ///  The entity hit (`Uuid::NIL` for a block).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The block hit.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state (`block_state::NONE` for an entity hit).
    pub fn state(&self) -> abi::BlockState {
        self.raw.state
    }

    ///  The face hit, one of `face`.
    pub fn face(&self) -> u32 {
        self.raw.face
    }
}

///  `POTION_SPLASH`. Since 1.3.
///
/// The record of [`PotionSplash`](super::super::PotionSplash), [`AreaEffectCloudApply`](super::super::AreaEffectCloudApply).
#[derive(Debug)]
pub struct PotionSplashEvent<'a> {
    raw: &'a mut abi::events::PotionSplashEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PotionSplashEvent<'a> {
    type Raw = abi::events::PotionSplashEvent;

    fn wrap(raw: &'a mut abi::events::PotionSplashEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PotionSplashEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PotionSplashEvent {
        self.raw
    }

    ///  The potion.
    pub fn potion(&self) -> abi::Uuid {
        self.raw.potion
    }

    ///  Its thrower (`Uuid::NIL` for none).
    pub fn shooter(&self) -> abi::Uuid {
        self.raw.shooter
    }

    ///  The entities in reach.
    pub fn entities(&self) -> &'a [abi::Uuid] {
        self.lent.items(self.raw.entities)
    }

    ///  Their intensities (0 to 1) in the order of `entities`; changeable (0 leaves the
    ///  entity out).
    pub fn intensities(&mut self) -> &mut [f64] {
        self.lent.items_mut(self.raw.intensities)
    }
}
