//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `NOTE_PLAY`.
///
/// The record of [`NotePlay`](super::super::NotePlay).
#[derive(Debug)]
pub struct NotePlayEvent<'a> {
    raw: &'a mut abi::events::NotePlayEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for NotePlayEvent<'a> {
    type Raw = abi::events::NotePlayEvent;

    fn wrap(raw: &'a mut abi::events::NotePlayEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> NotePlayEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::NotePlayEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The note block.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its instrument as the block state names it, e.g. `harp`.
    pub fn instrument(&self) -> &'a str {
        self.lent.str(self.raw.instrument)
    }

    ///  The note (0 to 24); changeable.
    pub fn note(&self) -> i32 {
        self.raw.note
    }

    /// Changes `note`.
    pub fn set_note(&mut self, value: i32) {
        self.raw.note = value;
    }
}

///  `BELL_RING`.
///
/// The record of [`BellRing`](super::super::BellRing).
#[derive(Debug)]
pub struct BellRingEvent<'a> {
    raw: &'a mut abi::events::BellRingEvent,
}

impl<'a> Event<'a> for BellRingEvent<'a> {
    type Raw = abi::events::BellRingEvent;

    fn wrap(raw: &'a mut abi::events::BellRingEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BellRingEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BellRingEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The bell.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The side it was hit on, one of `face`.
    pub fn face(&self) -> u32 {
        self.raw.face
    }

    ///  Who rang it (`Uuid::NIL` for redstone).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }
}

///  `BELL_RESONATE`.
///
/// The record of [`BellResonate`](super::super::BellResonate).
#[derive(Debug)]
pub struct BellResonateEvent<'a> {
    raw: &'a mut abi::events::BellResonateEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for BellResonateEvent<'a> {
    type Raw = abi::events::BellResonateEvent;

    fn wrap(raw: &'a mut abi::events::BellResonateEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BellResonateEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BellResonateEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The bell.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The raiders it reveals.
    pub fn raiders(&self) -> &'a [abi::Uuid] {
        self.lent.items(self.raw.raiders)
    }

    ///  Per raider: 1 reveals it; a handler sets 0 to keep it hidden.
    pub fn reveal(&mut self) -> &mut [abi::Bool] {
        self.lent.items_mut(self.raw.reveal)
    }
}

///  `TNT_PRIME`.
///
/// The record of [`TntPrime`](super::super::TntPrime).
#[derive(Debug)]
pub struct TntPrimeEvent<'a> {
    raw: &'a mut abi::events::TntPrimeEvent,
}

impl<'a> Event<'a> for TntPrimeEvent<'a> {
    type Raw = abi::events::TntPrimeEvent;

    fn wrap(raw: &'a mut abi::events::TntPrimeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TntPrimeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TntPrimeEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The TNT.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  One of `tnt_cause`.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }

    ///  The entity that primed it (`Uuid::NIL` for none).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Whether `source` is set.
    pub fn has_source(&self) -> bool {
        self.raw.has_source != 0
    }

    ///  The block that primed it: the fire, the redstone source or the dispenser.
    pub fn source(&self) -> abi::BlockPos {
        self.raw.source
    }
}

///  `SPONGE_ABSORB`.
///
/// The record of [`SpongeAbsorb`](super::super::SpongeAbsorb).
#[derive(Debug)]
pub struct SpongeAbsorbEvent<'a> {
    raw: &'a mut abi::events::SpongeAbsorbEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for SpongeAbsorbEvent<'a> {
    type Raw = abi::events::SpongeAbsorbEvent;

    fn wrap(raw: &'a mut abi::events::SpongeAbsorbEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SpongeAbsorbEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SpongeAbsorbEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The sponge.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The water blocks it takes.
    pub fn blocks(&self) -> &'a [abi::BlockPos] {
        self.lent.items(self.raw.blocks)
    }

    ///  Per block: 1 takes it; a handler sets 0 to leave it.
    pub fn keep(&mut self) -> &mut [abi::Bool] {
        self.lent.items_mut(self.raw.keep)
    }
}

///  `CAULDRON_LEVEL_CHANGE`.
///
/// The record of [`CauldronLevelChange`](super::super::CauldronLevelChange).
#[derive(Debug)]
pub struct CauldronEvent<'a> {
    raw: &'a mut abi::events::CauldronEvent,
}

impl<'a> Event<'a> for CauldronEvent<'a> {
    type Raw = abi::events::CauldronEvent;

    fn wrap(raw: &'a mut abi::events::CauldronEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CauldronEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CauldronEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The cauldron.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  Its state now.
    pub fn old_state(&self) -> abi::BlockState {
        self.raw.old_state
    }

    ///  The state it gets; changeable.
    pub fn new_state(&self) -> abi::BlockState {
        self.raw.new_state
    }

    /// Changes `new_state`.
    pub fn set_new_state(&mut self, value: abi::BlockState) {
        self.raw.new_state = value;
    }

    ///  The entity behind it (`Uuid::NIL` for none).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  One of `cauldron_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }
}
