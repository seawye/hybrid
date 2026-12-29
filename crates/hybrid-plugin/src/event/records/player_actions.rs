//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `PLAYER_CUSTOM_CLICK`. Since 1.1.
///
/// The record of [`PlayerCustomClick`](super::super::PlayerCustomClick).
#[derive(Debug)]
pub struct CustomClickEvent<'a> {
    raw: &'a mut abi::events::CustomClickEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CustomClickEvent<'a> {
    type Raw = abi::events::CustomClickEvent;

    fn wrap(raw: &'a mut abi::events::CustomClickEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CustomClickEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CustomClickEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The action's id, e.g. `myplugin:confirm`.
    pub fn id(&self) -> &'a str {
        self.lent.str(self.raw.id)
    }

    ///  The action's payload as SNBT (a dialog's inputs as a compound); empty without one.
    pub fn payload(&self) -> &'a str {
        self.lent.str(self.raw.payload)
    }
}

///  `PLAYER_ADVANCEMENT_CRITERION`. Since 1.3.
///
/// The record of [`PlayerAdvancementCriterionRevoke`](super::super::PlayerAdvancementCriterionRevoke), [`PlayerAdvancementCriterion`](super::super::PlayerAdvancementCriterion).
#[derive(Debug)]
pub struct AdvancementCriterionEvent<'a> {
    raw: &'a mut abi::events::AdvancementCriterionEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for AdvancementCriterionEvent<'a> {
    type Raw = abi::events::AdvancementCriterionEvent;

    fn wrap(raw: &'a mut abi::events::AdvancementCriterionEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> AdvancementCriterionEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::AdvancementCriterionEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The advancement, e.g. `minecraft:story/mine_stone`.
    pub fn advancement(&self) -> &'a str {
        self.lent.str(self.raw.advancement)
    }

    ///  The criterion's name.
    pub fn criterion(&self) -> &'a str {
        self.lent.str(self.raw.criterion)
    }
}

///  `CONFIG_START`. Since 1.38.
///
/// The record of [`ConfigStart`](super::super::ConfigStart).
#[derive(Debug)]
pub struct ConfigStartEvent<'a> {
    raw: &'a mut abi::events::ConfigStartEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ConfigStartEvent<'a> {
    type Raw = abi::events::ConfigStartEvent;

    fn wrap(raw: &'a mut abi::events::ConfigStartEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ConfigStartEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ConfigStartEvent {
        self.raw
    }

    ///  The connection, unique in this server run.
    pub fn connection(&self) -> u64 {
        self.raw.connection
    }

    ///  The player's authenticated UUID.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The player's name.
    pub fn name(&self) -> &'a str {
        self.lent.str(self.raw.name)
    }

    ///  The client's remote address.
    pub fn address(&self) -> &'a str {
        self.lent.str(self.raw.address)
    }

    ///  The client's protocol version.
    pub fn protocol(&self) -> i32 {
        self.raw.protocol
    }

    ///  Non-zero when the player re-entered configuration from play (`reconfigure`).
    pub fn reconfiguring(&self) -> bool {
        self.raw.reconfiguring != 0
    }
}

///  `CONFIG_PLUGIN_MESSAGE`. Since 1.38.
///
/// The record of [`ConfigPluginMessage`](super::super::ConfigPluginMessage).
#[derive(Debug)]
pub struct ConfigPluginMessageEvent<'a> {
    raw: &'a mut abi::events::ConfigPluginMessageEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ConfigPluginMessageEvent<'a> {
    type Raw = abi::events::ConfigPluginMessageEvent;

    fn wrap(raw: &'a mut abi::events::ConfigPluginMessageEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ConfigPluginMessageEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ConfigPluginMessageEvent {
        self.raw
    }

    ///  The connection, unique in this server run.
    pub fn connection(&self) -> u64 {
        self.raw.connection
    }

    ///  The player's authenticated UUID.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The channel, e.g. `scp:handshake/v1`.
    pub fn channel(&self) -> &'a str {
        self.lent.str(self.raw.channel)
    }

    ///  The payload.
    pub fn data(&self) -> &'a [u8] {
        self.lent.bytes(self.raw.data)
    }
}

///  `PLAYER_FOOD_LEVEL_CHANGE`. Since 1.3.
///
/// The record of [`PlayerFoodLevelChange`](super::super::PlayerFoodLevelChange).
#[derive(Debug)]
pub struct FoodLevelEvent<'a> {
    raw: &'a mut abi::events::FoodLevelEvent,
}

impl<'a> Event<'a> for FoodLevelEvent<'a> {
    type Raw = abi::events::FoodLevelEvent;

    fn wrap(raw: &'a mut abi::events::FoodLevelEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> FoodLevelEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::FoodLevelEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The new food level (may be above 20 when eating; the server clamps it);
    ///  changeable.
    pub fn food_level(&self) -> i32 {
        self.raw.food_level
    }

    /// Changes `food_level`.
    pub fn set_food_level(&mut self, value: i32) {
        self.raw.food_level = value;
    }

    ///  The food item eaten; empty for exhaustion, the Saturation effect and cake.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  `PLAYER_BUCKET`. Since 1.3.
///
/// The record of [`PlayerBucket`](super::super::PlayerBucket).
#[derive(Debug)]
pub struct BucketEvent<'a> {
    raw: &'a mut abi::events::BucketEvent,
}

impl<'a> Event<'a> for BucketEvent<'a> {
    type Raw = abi::events::BucketEvent;

    fn wrap(raw: &'a mut abi::events::BucketEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BucketEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BucketEvent {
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

    ///  One of `bucket_action`.
    pub fn action(&self) -> u32 {
        self.raw.action
    }

    ///  One of `hand`.
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }

    ///  The block the fluid goes into (`EMPTY`) or comes from (`FILL`).
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The block clicked.
    pub fn clicked(&self) -> abi::BlockPos {
        self.raw.clicked
    }

    ///  The face clicked, one of `face`.
    pub fn face(&self) -> u32 {
        self.raw.face
    }

    ///  The bucket in the hand.
    pub fn bucket(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.bucket)
    }

    ///  What the hand holds afterwards; changeable (write another stack, which the
    ///  host copies, or change this one).
    pub fn result(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.result)
    }
}

///  `PLAYER_LOCALE_CHANGE`. Since 1.3.
///
/// The record of [`PlayerLocaleChange`](super::super::PlayerLocaleChange).
#[derive(Debug)]
pub struct LocaleChangeEvent<'a> {
    raw: &'a mut abi::events::LocaleChangeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for LocaleChangeEvent<'a> {
    type Raw = abi::events::LocaleChangeEvent;

    fn wrap(raw: &'a mut abi::events::LocaleChangeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> LocaleChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::LocaleChangeEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The new language, e.g. `en_us`.
    pub fn locale(&self) -> &'a str {
        self.lent.str(self.raw.locale)
    }
}

///  `PLAYER_PICKUP_ARROW`. Since 1.3.
///
/// The record of [`PlayerPickupArrow`](super::super::PlayerPickupArrow).
#[derive(Debug)]
pub struct PickupArrowEvent<'a> {
    raw: &'a mut abi::events::PickupArrowEvent,
}

impl<'a> Event<'a> for PickupArrowEvent<'a> {
    type Raw = abi::events::PickupArrowEvent;

    fn wrap(raw: &'a mut abi::events::PickupArrowEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PickupArrowEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PickupArrowEvent {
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

    ///  The arrow or trident.
    pub fn arrow(&self) -> abi::Uuid {
        self.raw.arrow
    }

    ///  The stack the player gets.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }
}

///  `PLAYER_EGG_THROW`. Since 1.3.
///
/// The record of [`PlayerEggThrow`](super::super::PlayerEggThrow).
#[derive(Debug)]
pub struct EggThrowEvent<'a> {
    raw: &'a mut abi::events::EggThrowEvent,
}

impl<'a> Event<'a> for EggThrowEvent<'a> {
    type Raw = abi::events::EggThrowEvent;

    fn wrap(raw: &'a mut abi::events::EggThrowEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EggThrowEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EggThrowEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The player who threw it.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The egg.
    pub fn egg(&self) -> abi::Uuid {
        self.raw.egg
    }

    ///  Whether mobs hatch; changeable.
    pub fn hatching(&self) -> bool {
        self.raw.hatching != 0
    }

    /// Changes `hatching`.
    pub fn set_hatching(&mut self, value: bool) {
        self.raw.hatching = abi::Bool::from(value);
    }

    ///  How many hatch; changeable.
    pub fn hatches(&self) -> u32 {
        self.raw.hatches
    }

    /// Changes `hatches`.
    pub fn set_hatches(&mut self, value: u32) {
        self.raw.hatches = value;
    }

    ///  The entity type that hatches, e.g. the key of `minecraft:chicken`; changeable
    ///  (another mob hatches as an adult).
    pub fn hatch_type(&self) -> abi::Key {
        self.raw.hatch_type
    }

    /// Changes `hatch_type`.
    pub fn set_hatch_type(&mut self, value: abi::Key) {
        self.raw.hatch_type = value;
    }
}

///  `PLAYER_RECIPE_BOOK_CLICK`. Since 1.3.
///
/// The record of [`PlayerRecipeBookClick`](super::super::PlayerRecipeBookClick).
#[derive(Debug)]
pub struct RecipeBookClickEvent<'a> {
    raw: &'a mut abi::events::RecipeBookClickEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for RecipeBookClickEvent<'a> {
    type Raw = abi::events::RecipeBookClickEvent;

    fn wrap(raw: &'a mut abi::events::RecipeBookClickEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RecipeBookClickEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RecipeBookClickEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The recipe, e.g. `minecraft:oak_planks`.
    pub fn recipe(&self) -> &'a str {
        self.lent.str(self.raw.recipe)
    }

    ///  Whether as many as possible are placed (shift click); changeable.
    pub fn make_all(&self) -> bool {
        self.raw.make_all != 0
    }

    /// Changes `make_all`.
    pub fn set_make_all(&mut self, value: bool) {
        self.raw.make_all = abi::Bool::from(value);
    }
}

///  `PLAYER_CLIENT_OPTIONS`. Since 1.3.
///
/// The record of [`PlayerClientOptions`](super::super::PlayerClientOptions).
#[derive(Debug)]
pub struct ClientOptionsEvent<'a> {
    raw: &'a mut abi::events::ClientOptionsEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ClientOptionsEvent<'a> {
    type Raw = abi::events::ClientOptionsEvent;

    fn wrap(raw: &'a mut abi::events::ClientOptionsEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ClientOptionsEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ClientOptionsEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The language, e.g. `en_us`.
    pub fn locale(&self) -> &'a str {
        self.lent.str(self.raw.locale)
    }

    ///  The view distance in chunks.
    pub fn view_distance(&self) -> i32 {
        self.raw.view_distance
    }

    ///  The chat visibility, Vanilla's id: 0 full, 1 system messages only, 2 hidden.
    pub fn chat_visibility(&self) -> u32 {
        self.raw.chat_visibility
    }

    ///  Whether chat colors are shown.
    pub fn chat_colors(&self) -> bool {
        self.raw.chat_colors != 0
    }

    ///  The shown skin parts, Vanilla's bit mask (cape 1, jacket 2, left sleeve 4,
    ///  right sleeve 8, left pants 16, right pants 32, hat 64).
    pub fn skin_parts(&self) -> u32 {
        self.raw.skin_parts
    }

    ///  The main hand, Vanilla's id: 0 left, 1 right.
    pub fn main_hand(&self) -> u32 {
        self.raw.main_hand
    }

    ///  Whether text filtering is on.
    pub fn text_filtering(&self) -> bool {
        self.raw.text_filtering != 0
    }

    ///  Whether the player may be listed in the server list's player sample.
    pub fn server_listings(&self) -> bool {
        self.raw.server_listings != 0
    }

    ///  The particle status, Vanilla's id: 0 all, 1 decreased, 2 minimal.
    pub fn particle_status(&self) -> u32 {
        self.raw.particle_status
    }
}

///  `PLAYER_CLIENT_LOADED`. Since 1.3.
///
/// The record of [`PlayerClientLoaded`](super::super::PlayerClientLoaded).
#[derive(Debug)]
pub struct ClientLoadedEvent<'a> {
    raw: &'a mut abi::events::ClientLoadedEvent,
}

impl<'a> Event<'a> for ClientLoadedEvent<'a> {
    type Raw = abi::events::ClientLoadedEvent;

    fn wrap(raw: &'a mut abi::events::ClientLoadedEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ClientLoadedEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ClientLoadedEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }
}

///  `PLAYER_INPUT`. Since 1.3.
///
/// The record of [`PlayerInput`](super::super::PlayerInput).
#[derive(Debug)]
pub struct InputEvent<'a> {
    raw: &'a mut abi::events::InputEvent,
}

impl<'a> Event<'a> for InputEvent<'a> {
    type Raw = abi::events::InputEvent;

    fn wrap(raw: &'a mut abi::events::InputEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> InputEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::InputEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The keys held now (`input_key` bits).
    pub fn keys(&self) -> u32 {
        self.raw.keys
    }
}

///  `PLAYER_ARM_SWING`. Since 1.3.
///
/// The record of [`PlayerArmSwing`](super::super::PlayerArmSwing).
#[derive(Debug)]
pub struct ArmSwingEvent<'a> {
    raw: &'a mut abi::events::ArmSwingEvent,
}

impl<'a> Event<'a> for ArmSwingEvent<'a> {
    type Raw = abi::events::ArmSwingEvent;

    fn wrap(raw: &'a mut abi::events::ArmSwingEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ArmSwingEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ArmSwingEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The hand, one of `hand`.
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }
}

///  `PLAYER_USE_UNKNOWN_ENTITY`. Since 1.3.
///
/// The record of [`PlayerUseUnknownEntity`](super::super::PlayerUseUnknownEntity).
#[derive(Debug)]
pub struct UnknownEntityEvent<'a> {
    raw: &'a mut abi::events::UnknownEntityEvent,
}

impl<'a> Event<'a> for UnknownEntityEvent<'a> {
    type Raw = abi::events::UnknownEntityEvent;

    fn wrap(raw: &'a mut abi::events::UnknownEntityEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> UnknownEntityEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::UnknownEntityEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The entity id the client sent (no entity of the server has it, e.g. one a
    ///  plugin only sent to the client).
    pub fn entity_id(&self) -> i32 {
        self.raw.entity_id
    }

    ///  Whether the player attacked it (else it interacted).
    pub fn attack(&self) -> bool {
        self.raw.attack != 0
    }

    ///  The hand, one of `hand` (the main hand for an attack).
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }

    ///  Where the player clicked, relative to the entity's position; zero for an attack.
    pub fn point(&self) -> abi::Vec3 {
        self.raw.point
    }
}

///  `PLAYER_RECIPE_BOOK_SETTINGS`. Since 1.3.
///
/// The record of [`PlayerRecipeBookSettings`](super::super::PlayerRecipeBookSettings).
#[derive(Debug)]
pub struct RecipeBookSettingsEvent<'a> {
    raw: &'a mut abi::events::RecipeBookSettingsEvent,
}

impl<'a> Event<'a> for RecipeBookSettingsEvent<'a> {
    type Raw = abi::events::RecipeBookSettingsEvent;

    fn wrap(raw: &'a mut abi::events::RecipeBookSettingsEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RecipeBookSettingsEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RecipeBookSettingsEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The book, Vanilla's id: 0 crafting, 1 furnace, 2 blast furnace, 3 smoker.
    pub fn book(&self) -> u32 {
        self.raw.book
    }

    ///  Whether the book is open.
    pub fn open(&self) -> bool {
        self.raw.open != 0
    }

    ///  Whether it shows only craftable recipes.
    pub fn filtering(&self) -> bool {
        self.raw.filtering != 0
    }
}

///  `PLAYER_CONNECTION_CLOSE`. Since 1.3.
///
/// The record of [`PlayerConnectionClose`](super::super::PlayerConnectionClose).
#[derive(Debug)]
pub struct ConnectionCloseEvent<'a> {
    raw: &'a mut abi::events::ConnectionCloseEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ConnectionCloseEvent<'a> {
    type Raw = abi::events::ConnectionCloseEvent;

    fn wrap(raw: &'a mut abi::events::ConnectionCloseEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ConnectionCloseEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ConnectionCloseEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  Its name.
    pub fn name(&self) -> &'a str {
        self.lent.str(self.raw.name)
    }

    ///  Its IP address.
    pub fn address(&self) -> &'a str {
        self.lent.str(self.raw.address)
    }
}

///  `PLAYER_SPAWN_LOCATION`. Since 1.3.
///
/// The record of [`PlayerSpawnLocation`](super::super::PlayerSpawnLocation).
#[derive(Debug)]
pub struct SpawnLocationEvent<'a> {
    raw: &'a mut abi::events::SpawnLocationEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for SpawnLocationEvent<'a> {
    type Raw = abi::events::SpawnLocationEvent;

    fn wrap(raw: &'a mut abi::events::SpawnLocationEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SpawnLocationEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SpawnLocationEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  Its name.
    pub fn name(&self) -> &'a str {
        self.lent.str(self.raw.name)
    }

    ///  Whether the server has no saved data of the player (its first join).
    pub fn new_player(&self) -> bool {
        self.raw.new_player != 0
    }

    ///  Where the player appears: its saved place, else the world spawn (a new player
    ///  then lands around it); changeable (a new player lands exactly there).
    pub fn location(&self) -> abi::Location {
        self.raw.location
    }

    /// Changes `location`.
    pub fn set_location(&mut self, value: abi::Location) {
        self.raw.location = value;
    }
}

///  `SERVER_COMMAND`. Since 1.3.
///
/// The record of [`ServerCommand`](super::super::ServerCommand).
#[derive(Debug)]
pub struct ServerCommandEvent<'a> {
    raw: &'a mut abi::events::ServerCommandEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ServerCommandEvent<'a> {
    type Raw = abi::events::ServerCommandEvent;

    fn wrap(raw: &'a mut abi::events::ServerCommandEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ServerCommandEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ServerCommandEvent {
        self.raw
    }

    ///  Who runs it, one of `command_sender`.
    pub fn sender(&self) -> u32 {
        self.raw.sender
    }

    ///  The command line without `/`.
    pub fn command(&self) -> &'a str {
        self.lent.str(self.raw.command)
    }

    ///  Replaces the command line that runs (plain).
    pub fn set_command(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.command_out, text);
    }

    ///  Since 1.15. The address of the RCON client (`host:port`), empty for the console;
    ///  read it only when the header's size covers it.
    pub fn address(&self) -> &'a str {
        self.lent.str(self.raw.address)
    }
}

///  `UNKNOWN_COMMAND`. Since 1.3.
///
/// The record of [`UnknownCommand`](super::super::UnknownCommand).
#[derive(Debug)]
pub struct UnknownCommandEvent<'a> {
    raw: &'a mut abi::events::UnknownCommandEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for UnknownCommandEvent<'a> {
    type Raw = abi::events::UnknownCommandEvent;

    fn wrap(raw: &'a mut abi::events::UnknownCommandEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> UnknownCommandEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::UnknownCommandEvent {
        self.raw
    }

    ///  The player who ran it; nil for the console.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The command line without `/`.
    pub fn command(&self) -> &'a str {
        self.lent.str(self.raw.command)
    }

    ///  The error message as a JSON text component.
    pub fn message(&self) -> &'a str {
        self.lent.str(self.raw.message)
    }

    ///  Replaces the error message; an empty text sends none.
    pub fn set_message(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.message_out, text);
    }
}

///  `VOICE_CONNECTED`, `VOICE_DISCONNECTED` and `VOICE_SPEAK`. Since 1.13.
///
/// The record of [`VoiceConnected`](super::super::VoiceConnected), [`VoiceDisconnected`](super::super::VoiceDisconnected), [`VoiceSpeak`](super::super::VoiceSpeak).
#[derive(Debug)]
pub struct VoiceEvent<'a> {
    raw: &'a mut abi::events::VoiceEvent,
}

impl<'a> Event<'a> for VoiceEvent<'a> {
    type Raw = abi::events::VoiceEvent;

    fn wrap(raw: &'a mut abi::events::VoiceEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> VoiceEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::VoiceEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  `VOICE_SPEAK`: whether the player whispers (the shorter whisper distance).
    pub fn whispering(&self) -> bool {
        self.raw.whispering != 0
    }
}

///  `TAB_COMPLETE`. Since 1.30.
///
/// The record of [`TabComplete`](super::super::TabComplete).
#[derive(Debug)]
pub struct TabCompleteEvent<'a> {
    raw: &'a mut abi::events::TabCompleteEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for TabCompleteEvent<'a> {
    type Raw = abi::events::TabCompleteEvent;

    fn wrap(raw: &'a mut abi::events::TabCompleteEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TabCompleteEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TabCompleteEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The whole line as typed, with its `/` for a command.
    pub fn line(&self) -> &'a str {
        self.lent.str(self.raw.line)
    }

    ///  Where in `line` (a byte offset) the range starts that the suggestions replace;
    ///  changeable.
    pub fn start(&self) -> u32 {
        self.raw.start
    }

    /// Changes `start`.
    pub fn set_start(&mut self, value: u32) {
        self.raw.start = value;
    }

    ///  The suggestions of the server's command tree (with those of the plugins'
    ///  providers), as plain text.
    pub fn suggestions(&self) -> Vec<&'a str> {
        self.lent.strs(self.raw.suggestions)
    }

    ///  Replaces the suggestions: a JSON array of strings or of
    ///  `{"text": ..., "tooltip": <text component>}`.
    pub fn set_suggestions(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.suggestions_out, text);
    }
}

///  `PLAYER_EDIT_BOOK`. Since 1.30.
///
/// The record of [`PlayerEditBook`](super::super::PlayerEditBook).
#[derive(Debug)]
pub struct EditBookEvent<'a> {
    raw: &'a mut abi::events::EditBookEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for EditBookEvent<'a> {
    type Raw = abi::events::EditBookEvent;

    fn wrap(raw: &'a mut abi::events::EditBookEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> EditBookEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::EditBookEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The inventory slot of the book (0 to 8 the hotbar, 40 the off hand).
    pub fn slot(&self) -> u32 {
        self.raw.slot
    }

    ///  The book before.
    pub fn previous(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.previous)
    }

    ///  The book as it will be (a written book when signing).
    pub fn book(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.book)
    }

    ///  Whether the player signs it; changeable (false: it stays a writable book with
    ///  the new pages).
    pub fn signing(&self) -> bool {
        self.raw.signing != 0
    }

    /// Changes `signing`.
    pub fn set_signing(&mut self, value: bool) {
        self.raw.signing = abi::Bool::from(value);
    }

    ///  Replaces the new book (one stack: its pages and title count; its item type is
    ///  kept).
    pub fn set_book(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.book_out, items);
    }
}

///  `PLAYER_HARVEST_BLOCK`. Since 1.30.
///
/// The record of [`PlayerHarvestBlock`](super::super::PlayerHarvestBlock).
#[derive(Debug)]
pub struct HarvestBlockEvent<'a> {
    raw: &'a mut abi::events::HarvestBlockEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for HarvestBlockEvent<'a> {
    type Raw = abi::events::HarvestBlockEvent;

    fn wrap(raw: &'a mut abi::events::HarvestBlockEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> HarvestBlockEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::HarvestBlockEvent {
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

    ///  The block harvested (a sweet berry bush, cave vines with glow berries).
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The hand used, one of `hand`.
    pub fn hand(&self) -> u32 {
        self.raw.hand
    }

    ///  What the player harvests.
    pub fn drops(&self) -> Vec<crate::event::ItemRef<'a>> {
        self.lent.items(self.raw.drops).iter().map(|&h| crate::event::ItemRef::new(h)).collect()
    }

    ///  Replaces what is harvested.
    pub fn set_drops(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.drops_out, items);
    }
}

///  `PLAYER_ITEM_FRAME_CHANGE`. Since 1.30.
///
/// The record of [`PlayerItemFrameChange`](super::super::PlayerItemFrameChange).
#[derive(Debug)]
pub struct ItemFrameChangeEvent<'a> {
    raw: &'a mut abi::events::ItemFrameChangeEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ItemFrameChangeEvent<'a> {
    type Raw = abi::events::ItemFrameChangeEvent;

    fn wrap(raw: &'a mut abi::events::ItemFrameChangeEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ItemFrameChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ItemFrameChangeEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The item frame.
    pub fn frame(&self) -> abi::Uuid {
        self.raw.frame
    }

    ///  One of `item_frame_action`.
    pub fn action(&self) -> u32 {
        self.raw.action
    }

    ///  The item put in, taken out or turned.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  Replaces the item put in (`item_frame_action::PLACE`; one stack).
    pub fn set_item(&mut self, items: &[abi::ItemStack]) {
        self.lent.set_items(self.raw.item_out, items);
    }
}

///  `COOKIE_RESPONSE`. Since 1.30.
///
/// The record of [`CookieResponse`](super::super::CookieResponse).
#[derive(Debug)]
pub struct CookieEvent<'a> {
    raw: &'a mut abi::events::CookieEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CookieEvent<'a> {
    type Raw = abi::events::CookieEvent;

    fn wrap(raw: &'a mut abi::events::CookieEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CookieEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CookieEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The cookie's key, e.g. `myplugin:session`.
    pub fn key(&self) -> &'a str {
        self.lent.str(self.raw.key)
    }

    ///  Whether the client has the cookie.
    pub fn present(&self) -> bool {
        self.raw.present != 0
    }

    ///  Its value (empty when not present).
    pub fn value(&self) -> &'a [u8] {
        self.lent.bytes(self.raw.value)
    }
}

///  `PERMISSIONS_CHANGED`. Since 1.30.
///
/// The record of [`PermissionsChanged`](super::super::PermissionsChanged).
#[derive(Debug)]
pub struct PermissionsEvent<'a> {
    raw: &'a mut abi::events::PermissionsEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PermissionsEvent<'a> {
    type Raw = abi::events::PermissionsEvent;

    fn wrap(raw: &'a mut abi::events::PermissionsEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PermissionsEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PermissionsEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The node that changed.
    pub fn node(&self) -> &'a str {
        self.lent.str(self.raw.node)
    }

    ///  One of `permission_change`.
    pub fn change(&self) -> u32 {
        self.raw.change
    }
}

///  `PLAYER_PICK_BLOCK` and `PLAYER_PICK_ENTITY`. Since 1.32.
///
/// The record of [`PlayerPickBlock`](super::super::PlayerPickBlock), [`PlayerPickEntity`](super::super::PlayerPickEntity).
#[derive(Debug)]
pub struct PickItemEvent<'a> {
    raw: &'a mut abi::events::PickItemEvent,
}

impl<'a> Event<'a> for PickItemEvent<'a> {
    type Raw = abi::events::PickItemEvent;

    fn wrap(raw: &'a mut abi::events::PickItemEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PickItemEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PickItemEvent {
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

    ///  `PLAYER_PICK_BLOCK`: the block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  `PLAYER_PICK_ENTITY`: the entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  The stack the player picks.
    pub fn item(&self) -> crate::event::ItemRef<'a> {
        crate::event::ItemRef::new(self.raw.item)
    }

    ///  Whether the client asked for the block's or entity's data with it.
    pub fn include_data(&self) -> bool {
        self.raw.include_data != 0
    }

    ///  The hotbar slot (0 to 8) the stack goes to and that is selected; changeable.
    pub fn target_slot(&self) -> i32 {
        self.raw.target_slot
    }

    /// Changes `target_slot`.
    pub fn set_target_slot(&mut self, value: i32) {
        self.raw.target_slot = value;
    }

    ///  The inventory slot (0 to 35) that holds the stack, -1 for none (a player with
    ///  infinite materials gets a new one); changeable.
    pub fn source_slot(&self) -> i32 {
        self.raw.source_slot
    }

    /// Changes `source_slot`.
    pub fn set_source_slot(&mut self, value: i32) {
        self.raw.source_slot = value;
    }
}
