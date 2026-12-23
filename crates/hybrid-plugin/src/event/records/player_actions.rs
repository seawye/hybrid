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

    ///  Since 1.51. Where the command's output goes, as
    ///  `Sender::answer` (0 for the console); read it
    ///  only when the header's size covers it.
    pub fn answer(&self) -> u64 {
        self.raw.answer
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
