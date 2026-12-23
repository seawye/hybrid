//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `CHUNK_LOAD` and `CHUNK_UNLOAD`.
///
/// The record of [`ChunkLoad`](super::super::ChunkLoad), [`ChunkUnload`](super::super::ChunkUnload).
#[derive(Debug)]
pub struct ChunkEvent<'a> {
    raw: &'a mut abi::events::ChunkEvent,
}

impl<'a> Event<'a> for ChunkEvent<'a> {
    type Raw = abi::events::ChunkEvent;

    fn wrap(raw: &'a mut abi::events::ChunkEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ChunkEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ChunkEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  Chunk X.
    pub fn x(&self) -> i32 {
        self.raw.x
    }

    ///  Chunk Z.
    pub fn z(&self) -> i32 {
        self.raw.z
    }

    ///  Whether it was generated now (loading).
    pub fn generated(&self) -> bool {
        self.raw.generated != 0
    }
}

///  `WORLD_SAVE`.
///
/// The record of [`WorldSave`](super::super::WorldSave).
#[derive(Debug)]
pub struct WorldEvent<'a> {
    raw: &'a mut abi::events::WorldEvent,
}

impl<'a> Event<'a> for WorldEvent<'a> {
    type Raw = abi::events::WorldEvent;

    fn wrap(raw: &'a mut abi::events::WorldEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> WorldEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::WorldEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }
}

///  `WEATHER_CHANGE`.
///
/// The record of [`WeatherChange`](super::super::WeatherChange).
#[derive(Debug)]
pub struct WeatherChangeEvent<'a> {
    raw: &'a mut abi::events::WeatherChangeEvent,
}

impl<'a> Event<'a> for WeatherChangeEvent<'a> {
    type Raw = abi::events::WeatherChangeEvent;

    fn wrap(raw: &'a mut abi::events::WeatherChangeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> WeatherChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::WeatherChangeEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The new weather (`worlds::weather`).
    pub fn to(&self) -> u32 {
        self.raw.to
    }

    ///  The old weather.
    pub fn from(&self) -> u32 {
        self.raw.from
    }

    ///  Since 1.17. Why, one of `weather_cause`.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }

    ///  Since 1.17. The thunder flag before and now (`weather_thunder`).
    pub fn thunder(&self) -> u32 {
        self.raw.thunder
    }
}

///  `TIME_SKIP`.
///
/// The record of [`TimeSkip`](super::super::TimeSkip).
#[derive(Debug)]
pub struct TimeSkipEvent<'a> {
    raw: &'a mut abi::events::TimeSkipEvent,
}

impl<'a> Event<'a> for TimeSkipEvent<'a> {
    type Raw = abi::events::TimeSkipEvent;

    fn wrap(raw: &'a mut abi::events::TimeSkipEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TimeSkipEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TimeSkipEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The ticks skipped; changeable.
    pub fn ticks(&self) -> i64 {
        self.raw.ticks
    }

    /// Changes `ticks`.
    pub fn set_ticks(&mut self, value: i64) {
        self.raw.ticks = value;
    }

    ///  Since 1.7. One of `time_skip_reason`.
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }
}

///  `PORTAL_CREATE`.
///
/// The record of [`PortalCreate`](super::super::PortalCreate).
#[derive(Debug)]
pub struct PortalCreateEvent<'a> {
    raw: &'a mut abi::events::PortalCreateEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PortalCreateEvent<'a> {
    type Raw = abi::events::PortalCreateEvent;

    fn wrap(raw: &'a mut abi::events::PortalCreateEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PortalCreateEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PortalCreateEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The portal's lowest corner.
    pub fn pos(&self) -> abi::BlockPos {
        self.raw.pos
    }

    ///  The entity whose travel created it (`Uuid::NIL` when fire lit it).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  Since 1.39. Every block the portal sets (a traveller's exit: its platform, frame
    ///  and portal blocks; fire: the portal blocks), each once, in the order of its last
    ///  change; read it only when the header's size covers it.
    pub fn blocks(&self) -> &'a [abi::BlockPos] {
        self.lent.items(self.raw.blocks)
    }

    ///  Since 1.39. The state each of `Self::blocks` gets.
    pub fn states(&self) -> &'a [abi::BlockState] {
        self.lent.items(self.raw.states)
    }
}

///  `WORLD_INIT`, `WORLD_LOAD` and `WORLD_UNLOAD`.
///
/// The record of [`WorldLoad`](super::super::WorldLoad), [`WorldUnload`](super::super::WorldUnload), [`WorldInit`](super::super::WorldInit).
#[derive(Debug)]
pub struct WorldLoadEvent<'a> {
    raw: &'a mut abi::events::WorldLoadEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for WorldLoadEvent<'a> {
    type Raw = abi::events::WorldLoadEvent;

    fn wrap(raw: &'a mut abi::events::WorldLoadEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> WorldLoadEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::WorldLoadEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  Its dimension key.
    pub fn dimension(&self) -> &'a str {
        self.lent.str(self.raw.dimension)
    }

    ///  Its folder.
    pub fn folder(&self) -> &'a str {
        self.lent.str(self.raw.folder)
    }

    ///  Whether its chunks are saved (unloading).
    pub fn save(&self) -> bool {
        self.raw.save != 0
    }
}

///  `WORLD_OVERLOAD`.
///
/// The record of [`WorldOverload`](super::super::WorldOverload).
#[derive(Debug)]
pub struct OverloadEvent<'a> {
    raw: &'a mut abi::events::OverloadEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for OverloadEvent<'a> {
    type Raw = abi::events::OverloadEvent;

    fn wrap(raw: &'a mut abi::events::OverloadEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> OverloadEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::OverloadEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The new level (0: no load shed).
    pub fn level(&self) -> u32 {
        self.raw.level
    }

    ///  The old level.
    pub fn previous(&self) -> u32 {
        self.raw.previous
    }

    ///  The smoothed tick time in milliseconds.
    pub fn mspt(&self) -> f64 {
        self.raw.mspt
    }

    ///  What the level sheds.
    pub fn sheds(&self) -> &'a str {
        self.lent.str(self.raw.sheds)
    }
}

///  `GENERIC_GAME_EVENT`.
///
/// The record of [`GenericGameEvent`](super::super::GenericGameEvent).
#[derive(Debug)]
pub struct GameSignalEvent<'a> {
    raw: &'a mut abi::events::GameSignalEvent,
}

impl<'a> Event<'a> for GameSignalEvent<'a> {
    type Raw = abi::events::GameSignalEvent;

    fn wrap(raw: &'a mut abi::events::GameSignalEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> GameSignalEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::GameSignalEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The game event, e.g. `minecraft:step`.
    pub fn event(&self) -> abi::Key {
        self.raw.event
    }

    ///  Where it happened.
    pub fn at(&self) -> abi::Vec3 {
        self.raw.at
    }

    ///  The entity behind it (`Uuid::NIL` for none).
    pub fn entity(&self) -> abi::Uuid {
        self.raw.entity
    }

    ///  How far it reaches in blocks; changeable (`GENERIC_GAME_EVENT`).
    pub fn radius(&self) -> i32 {
        self.raw.radius
    }

    /// Changes `radius`.
    pub fn set_radius(&mut self, value: i32) {
        self.raw.radius = value;
    }
}

///  `SPAWN_CHANGE`.
///
/// The record of [`SpawnChange`](super::super::SpawnChange).
#[derive(Debug)]
pub struct SpawnChangeEvent<'a> {
    raw: &'a mut abi::events::SpawnChangeEvent,
}

impl<'a> Event<'a> for SpawnChangeEvent<'a> {
    type Raw = abi::events::SpawnChangeEvent;

    fn wrap(raw: &'a mut abi::events::SpawnChangeEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> SpawnChangeEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::SpawnChangeEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The old spawn point.
    pub fn from(&self) -> abi::Location {
        self.raw.from
    }

    ///  The new spawn point.
    pub fn to(&self) -> abi::Location {
        self.raw.to
    }
}

///  `DIFFICULTY_CHANGE`.
///
/// The record of [`DifficultyChange`](super::super::DifficultyChange).
#[derive(Debug)]
pub struct DifficultyEvent<'a> {
    raw: &'a mut abi::events::DifficultyEvent,
}

impl<'a> Event<'a> for DifficultyEvent<'a> {
    type Raw = abi::events::DifficultyEvent;

    fn wrap(raw: &'a mut abi::events::DifficultyEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> DifficultyEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::DifficultyEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The new difficulty (0 peaceful to 3 hard).
    pub fn difficulty(&self) -> u32 {
        self.raw.difficulty
    }

    ///  The old difficulty.
    pub fn previous(&self) -> u32 {
        self.raw.previous
    }

    ///  Since 1.17. Whether a command (`difficulty`) changed it.
    pub fn by_command(&self) -> bool {
        self.raw.by_command != 0
    }

    ///  Since 1.17. The player who ran the command (`Uuid::NIL` for the console and
    ///  others).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }
}

///  `GAME_RULE_CHANGE`.
///
/// The record of [`GameRuleChange`](super::super::GameRuleChange).
#[derive(Debug)]
pub struct GameRuleEvent<'a> {
    raw: &'a mut abi::events::GameRuleEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for GameRuleEvent<'a> {
    type Raw = abi::events::GameRuleEvent;

    fn wrap(raw: &'a mut abi::events::GameRuleEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> GameRuleEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::GameRuleEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The player that changed it (`Uuid::NIL` for the console and others).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The rule, e.g. `minecraft:keep_inventory`.
    pub fn rule(&self) -> &'a str {
        self.lent.str(self.raw.rule)
    }

    ///  The new value as text.
    pub fn value(&self) -> &'a str {
        self.lent.str(self.raw.value)
    }

    ///  Replaces the value (plain text).
    pub fn set_value(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.value_out, text);
    }
}

///  `BORDER_SIZE_CHANGE`, `BORDER_SIZE_FINISH` and `BORDER_CENTER_CHANGE`.
///
/// The record of [`BorderSizeChange`](super::super::BorderSizeChange), [`BorderSizeFinish`](super::super::BorderSizeFinish), [`BorderCenterChange`](super::super::BorderCenterChange).
#[derive(Debug)]
pub struct BorderEvent<'a> {
    raw: &'a mut abi::events::BorderEvent,
}

impl<'a> Event<'a> for BorderEvent<'a> {
    type Raw = abi::events::BorderEvent;

    fn wrap(raw: &'a mut abi::events::BorderEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BorderEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BorderEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The size before.
    pub fn old_size(&self) -> f64 {
        self.raw.old_size
    }

    ///  The size after; changeable (`BORDER_SIZE_CHANGE`).
    pub fn new_size(&self) -> f64 {
        self.raw.new_size
    }

    /// Changes `new_size`.
    pub fn set_new_size(&mut self, value: f64) {
        self.raw.new_size = value;
    }

    ///  How long the change takes in ticks (0: at once); changeable
    ///  (`BORDER_SIZE_CHANGE`).
    pub fn duration(&self) -> i64 {
        self.raw.duration
    }

    /// Changes `duration`.
    pub fn set_duration(&mut self, value: i64) {
        self.raw.duration = value;
    }

    ///  The center before (X).
    pub fn old_x(&self) -> f64 {
        self.raw.old_x
    }

    ///  The center before (Z).
    pub fn old_z(&self) -> f64 {
        self.raw.old_z
    }

    ///  The center after (X); changeable (`BORDER_CENTER_CHANGE`).
    pub fn new_x(&self) -> f64 {
        self.raw.new_x
    }

    /// Changes `new_x`.
    pub fn set_new_x(&mut self, value: f64) {
        self.raw.new_x = value;
    }

    ///  The center after (Z); changeable (`BORDER_CENTER_CHANGE`).
    pub fn new_z(&self) -> f64 {
        self.raw.new_z
    }

    /// Changes `new_z`.
    pub fn set_new_z(&mut self, value: f64) {
        self.raw.new_z = value;
    }
}

///  `LIGHTNING_STRIKE`.
///
/// The record of [`LightningStrike`](super::super::LightningStrike).
#[derive(Debug)]
pub struct LightningEvent<'a> {
    raw: &'a mut abi::events::LightningEvent,
}

impl<'a> Event<'a> for LightningEvent<'a> {
    type Raw = abi::events::LightningEvent;

    fn wrap(raw: &'a mut abi::events::LightningEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> LightningEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::LightningEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The bolt (not in the world yet).
    pub fn bolt(&self) -> abi::Uuid {
        self.raw.bolt
    }

    ///  Where it strikes.
    pub fn pos(&self) -> abi::Vec3 {
        self.raw.pos
    }

    ///  Whether it is only an effect (no fire, no damage).
    pub fn visual(&self) -> bool {
        self.raw.visual != 0
    }

    ///  One of `lightning_cause`.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }
}

///  Since 1.9. `WORLD_PREGEN_START` and `WORLD_PREGEN_FINISH`.
///
/// The record of [`WorldPregenStart`](super::super::WorldPregenStart), [`WorldPregenFinish`](super::super::WorldPregenFinish).
#[derive(Debug)]
pub struct PregenEvent<'a> {
    raw: &'a mut abi::events::PregenEvent,
}

impl<'a> Event<'a> for PregenEvent<'a> {
    type Raw = abi::events::PregenEvent;

    fn wrap(raw: &'a mut abi::events::PregenEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PregenEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PregenEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  Chunk X of the center.
    pub fn center_x(&self) -> i32 {
        self.raw.center_x
    }

    ///  Chunk Z of the center.
    pub fn center_z(&self) -> i32 {
        self.raw.center_z
    }

    ///  Radius in chunks: the square of `2 * radius + 1` chunks on each side.
    pub fn radius(&self) -> i32 {
        self.raw.radius
    }

    ///  Chunks done (`WORLD_PREGEN_FINISH`; at the start those done before a restart).
    pub fn chunks(&self) -> u64 {
        self.raw.chunks
    }

    ///  Whether every chunk is done (`WORLD_PREGEN_FINISH`; false when cancelled).
    pub fn finished(&self) -> bool {
        self.raw.finished != 0
    }
}

///  `CHUNKS_SAVED`. Since 1.12.
///
/// The record of [`ChunksSaved`](super::super::ChunksSaved).
#[derive(Debug)]
pub struct ChunksSavedEvent<'a> {
    raw: &'a mut abi::events::ChunksSavedEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ChunksSavedEvent<'a> {
    type Raw = abi::events::ChunksSavedEvent;

    fn wrap(raw: &'a mut abi::events::ChunksSavedEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ChunksSavedEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ChunksSavedEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The chunks, each packed as `x & 0xffffffff | z << 32` (Vanilla's
    ///  `ChunkPos.toLong`). A capture (`chunks.capture`) taken in the handler reads
    ///  them at least as new as they were saved.
    pub fn chunks(&self) -> &'a [i64] {
        self.lent.items(self.raw.chunks)
    }
}

///  `STRUCTURE_GENERATE`. Since 1.24.
///
/// The record of [`StructureGenerate`](super::super::StructureGenerate).
#[derive(Debug)]
pub struct StructureGenerateEvent<'a> {
    raw: &'a mut abi::events::StructureGenerateEvent,
}

impl<'a> Event<'a> for StructureGenerateEvent<'a> {
    type Raw = abi::events::StructureGenerateEvent;

    fn wrap(raw: &'a mut abi::events::StructureGenerateEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> StructureGenerateEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::StructureGenerateEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The structure, e.g. `minecraft:village_plains`.
    pub fn structure(&self) -> abi::Key {
        self.raw.structure
    }

    ///  X of the chunk being generated.
    pub fn chunk_x(&self) -> i32 {
        self.raw.chunk_x
    }

    ///  Z of the chunk being generated.
    pub fn chunk_z(&self) -> i32 {
        self.raw.chunk_z
    }

    ///  The box of the whole structure.
    pub fn bounds(&self) -> abi::BlockBox {
        self.raw.bounds
    }
}

///  `STRUCTURES_LOCATE`. Since 1.27.
///
/// The record of [`StructuresLocate`](super::super::StructuresLocate).
#[derive(Debug)]
pub struct StructuresLocateEvent<'a> {
    raw: &'a mut abi::events::StructuresLocateEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for StructuresLocateEvent<'a> {
    type Raw = abi::events::StructuresLocateEvent;

    fn wrap(raw: &'a mut abi::events::StructuresLocateEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> StructuresLocateEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::StructuresLocateEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  Where the search starts.
    pub fn origin(&self) -> abi::BlockPos {
        self.raw.origin
    }

    ///  The structures searched, e.g. `minecraft:stronghold`.
    pub fn structures(&self) -> &'a [abi::Key] {
        self.lent.items(self.raw.structures)
    }

    ///  Replaces the structures searched: their names separated by spaces (plain text;
    ///  names of no structure of the world are left out).
    pub fn set_structures(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.structures_out, text);
    }

    ///  How far to search, in chunks (in placement spacings for spread structures);
    ///  changeable.
    pub fn radius(&self) -> i32 {
        self.raw.radius
    }

    /// Changes `radius`.
    pub fn set_radius(&mut self, value: i32) {
        self.raw.radius = value;
    }

    ///  Whether only structures no exploration map leads to yet are found (the one
    ///  found is then marked as found); changeable.
    pub fn find_unexplored(&self) -> bool {
        self.raw.find_unexplored != 0
    }

    /// Changes `find_unexplored`.
    pub fn set_find_unexplored(&mut self, value: bool) {
        self.raw.find_unexplored = abi::Bool::from(value);
    }

    ///  Whether `result` and `result_structure` are the result: a handler that sets it
    ///  ends the search with them, unless the event ends cancelled; changeable.
    pub fn found(&self) -> bool {
        self.raw.found != 0
    }

    /// Changes `found`.
    pub fn set_found(&mut self, value: bool) {
        self.raw.found = abi::Bool::from(value);
    }

    ///  The result's position; changeable.
    pub fn result(&self) -> abi::BlockPos {
        self.raw.result
    }

    /// Changes `result`.
    pub fn set_result(&mut self, value: abi::BlockPos) {
        self.raw.result = value;
    }

    ///  The result's structure; changeable. A result without a known key is left out.
    pub fn result_structure(&self) -> abi::Key {
        self.raw.result_structure
    }

    /// Changes `result_structure`.
    pub fn set_result_structure(&mut self, value: abi::Key) {
        self.raw.result_structure = value;
    }
}

///  `ENTITIES_LOAD` and `ENTITIES_UNLOAD`. Since 1.30.
///
/// The record of [`EntitiesLoad`](super::super::EntitiesLoad), [`EntitiesUnload`](super::super::EntitiesUnload).
#[derive(Debug)]
pub struct ChunkEntitiesEvent<'a> {
    raw: &'a mut abi::events::ChunkEntitiesEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ChunkEntitiesEvent<'a> {
    type Raw = abi::events::ChunkEntitiesEvent;

    fn wrap(raw: &'a mut abi::events::ChunkEntitiesEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ChunkEntitiesEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ChunkEntitiesEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  Chunk X.
    pub fn x(&self) -> i32 {
        self.raw.x
    }

    ///  Chunk Z.
    pub fn z(&self) -> i32 {
        self.raw.z
    }

    ///  The chunk's entities (players excepted).
    pub fn entities(&self) -> &'a [abi::Uuid] {
        self.lent.items(self.raw.entities)
    }
}

///  An event of a kind from `kind_of`, fired by a plugin with `fire`.
///
/// The record of plugin events ([`Custom`](super::super::Custom)).
#[derive(Debug)]
pub struct CustomEvent<'a> {
    raw: &'a mut abi::events::CustomEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CustomEvent<'a> {
    type Raw = abi::events::CustomEvent;

    fn wrap(raw: &'a mut abi::events::CustomEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CustomEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CustomEvent {
        self.raw
    }

    ///  The name the kind was registered with.
    pub fn name(&self) -> &'a str {
        self.lent.str(self.raw.name)
    }

    ///  The id of the plugin that fired it.
    pub fn source(&self) -> &'a str {
        self.lent.str(self.raw.source)
    }

    ///  The payload, in a format the plugins agree on.
    pub fn data(&self) -> &'a [u8] {
        self.lent.bytes(self.raw.data)
    }
}
