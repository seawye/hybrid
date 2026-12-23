//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  Since 1.44. `PLAYER_CONFIGURE`.
///
/// The record of [`PlayerConfigure`](super::super::PlayerConfigure).
#[derive(Debug)]
pub struct PlayerConfigureEvent<'a> {
    raw: &'a mut abi::events::PlayerConfigureEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PlayerConfigureEvent<'a> {
    type Raw = abi::events::PlayerConfigureEvent;

    fn wrap(raw: &'a mut abi::events::PlayerConfigureEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PlayerConfigureEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PlayerConfigureEvent {
        self.raw
    }

    ///  The player who joins.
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

    ///  The address and port the client connected to, from its handshake
    ///  (e.g. `mc.example.org:25565`); empty when unknown.
    pub fn hostname(&self) -> &'a str {
        self.lent.str(self.raw.hostname)
    }

    ///  The client's language as it sent it (e.g. `en_us`); empty when it has not yet.
    pub fn locale(&self) -> &'a str {
        self.lent.str(self.raw.locale)
    }

    ///  The client's protocol version (its own for an older client, also behind a
    ///  Hybrid proxy; other proxies show theirs).
    pub fn protocol(&self) -> i32 {
        self.raw.protocol
    }

    ///  The number of its connection (`hybrid.network`).
    pub fn connection(&self) -> u64 {
        self.raw.connection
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

///  `PLAYER_TRACK_ENTITY` and `PLAYER_UNTRACK_ENTITY`. Since 1.37.
///
/// The record of [`PlayerTrackEntity`](super::super::PlayerTrackEntity), [`PlayerUntrackEntity`](super::super::PlayerUntrackEntity).
#[derive(Debug)]
pub struct TrackEntityEvent<'a> {
    raw: &'a mut abi::events::TrackEntityEvent,
}

impl<'a> Event<'a> for TrackEntityEvent<'a> {
    type Raw = abi::events::TrackEntityEvent;

    fn wrap(raw: &'a mut abi::events::TrackEntityEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TrackEntityEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TrackEntityEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The entity.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Its type.
    pub fn kind(&self) -> abi::Key {
        self.raw.kind
    }

    ///  `PLAYER_UNTRACK_ENTITY`: the entity left its world (removed, unloaded) and reads
    ///  of it fail; `at` is where it was last.
    pub fn removed(&self) -> bool {
        self.raw.removed != 0
    }

    ///  Where the entity is, or was last.
    pub fn at(&self) -> abi::Location {
        self.raw.at
    }

    ///  Its network id (`Entity.getEntityId`), for a removed entity too.
    pub fn network_id(&self) -> i32 {
        self.raw.network_id
    }
}

///  `BLOCK_COMMAND`. Since 1.39.
///
/// The record of [`BlockCommand`](super::super::BlockCommand).
#[derive(Debug)]
pub struct BlockCommandEvent<'a> {
    raw: &'a mut abi::events::BlockCommandEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for BlockCommandEvent<'a> {
    type Raw = abi::events::BlockCommandEvent;

    fn wrap(raw: &'a mut abi::events::BlockCommandEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BlockCommandEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BlockCommandEvent {
        self.raw
    }

    ///  The command line without `/`.
    pub fn command(&self) -> &'a str {
        self.lent.str(self.raw.command)
    }

    ///  Replaces the command line that runs (plain).
    pub fn set_command(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.command_out, text);
    }

    ///  The command block's world and block corner; a minecart's world and position.
    pub fn location(&self) -> abi::Location {
        self.raw.location
    }

    ///  The command block minecart; nil for a command block.
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }
}

///  `PLAYER_RESPAWN_LOCATION`. Since 1.45. The handlers run with the world the player is
///  still in; items they give the player stay with it, the rest of what a respawn resets
///  (health, food, effects, experience) does not.
///
/// The record of [`PlayerRespawnLocation`](super::super::PlayerRespawnLocation).
#[derive(Debug)]
pub struct RespawnLocationEvent<'a> {
    raw: &'a mut abi::events::RespawnLocationEvent,
}

impl<'a> Event<'a> for RespawnLocationEvent<'a> {
    type Raw = abi::events::RespawnLocationEvent;

    fn wrap(raw: &'a mut abi::events::RespawnLocationEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RespawnLocationEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RespawnLocationEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  One of `respawn_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }

    ///  Whether its bed gives the place.
    pub fn bed(&self) -> bool {
        self.raw.bed != 0
    }

    ///  Whether its respawn anchor gives the place. The anchor loses a charge after a
    ///  death unless a handler changes `location`.
    pub fn anchor(&self) -> bool {
        self.raw.anchor != 0
    }

    ///  Whether its bed or anchor is gone or blocked: the world spawn stands in, the
    ///  player is told and loses its respawn point, also when a handler changes
    ///  `location`.
    pub fn missing(&self) -> bool {
        self.raw.missing != 0
    }

    ///  Where the player respawns; changeable, also to another world. A place that is not
    ///  finite, outside the world's limits or in a world that is not loaded is ignored:
    ///  the player respawns where it would have without the change.
    pub fn location(&self) -> abi::Location {
        self.raw.location
    }

    /// Changes `location`.
    pub fn set_location(&mut self, value: abi::Location) {
        self.raw.location = value;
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
