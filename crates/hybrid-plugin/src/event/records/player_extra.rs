//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS`. Since 1.35.
///
/// The record of [`PaperAsyncPlayerSendSuggestions`](super::super::PaperAsyncPlayerSendSuggestions).
#[derive(Debug)]
pub struct AsyncPlayerSendSuggestionsEvent<'a> {
    raw: &'a mut abi::events::AsyncPlayerSendSuggestionsEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for AsyncPlayerSendSuggestionsEvent<'a> {
    type Raw = abi::events::AsyncPlayerSendSuggestionsEvent;

    fn wrap(raw: &'a mut abi::events::AsyncPlayerSendSuggestionsEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> AsyncPlayerSendSuggestionsEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::AsyncPlayerSendSuggestionsEvent {
        self.raw
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The command input buffer sent by the client.
    pub fn buffer(&self) -> &'a str {
        self.lent.str(self.raw.buffer)
    }

    ///  Start offset of the Brigadier `StringRange`; changeable.
    pub fn start(&self) -> u32 {
        self.raw.start
    }

    /// Changes `start`.
    pub fn set_start(&mut self, value: u32) {
        self.raw.start = value;
    }

    ///  Length of the Brigadier `StringRange`; changeable.
    pub fn length(&self) -> u32 {
        self.raw.length
    }

    /// Changes `length`.
    pub fn set_length(&mut self, value: u32) {
        self.raw.length = value;
    }

    ///  The initial `(text, tooltip)` entries.
    pub fn entries(&self) -> &'a [abi::events::SuggestionEntry] {
        self.lent.items(self.raw.entries)
    }

    ///  Replaces the suggestions: a JSON array of strings or of
    ///  `{"text": ..., "tooltip": <text component>}`.
    pub fn set_suggestions(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.suggestions_out, text);
    }
}

///  `PAPER_PLAYER_FLOWER_POT_MANIPULATE`. Since 1.35.
///
/// The record of [`PaperPlayerFlowerPotManipulate`](super::super::PaperPlayerFlowerPotManipulate).
#[derive(Debug)]
pub struct PlayerFlowerPotManipulateEvent<'a> {
    raw: &'a mut abi::events::PlayerFlowerPotManipulateEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PlayerFlowerPotManipulateEvent<'a> {
    type Raw = abi::events::PlayerFlowerPotManipulateEvent;

    fn wrap(raw: &'a mut abi::events::PlayerFlowerPotManipulateEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PlayerFlowerPotManipulateEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PlayerFlowerPotManipulateEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The flower pot block position.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The player.
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The item put into or taken out of the pot, as SNBT.
    pub fn item_snbt(&self) -> &'a str {
        self.lent.str(self.raw.item_snbt)
    }

    ///  Non-zero when placing an item into the pot, zero when taking one out.
    pub fn placing(&self) -> bool {
        self.raw.placing != 0
    }
}
