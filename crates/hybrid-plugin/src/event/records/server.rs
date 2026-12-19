//! Generated from the ABI's definition of the events by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]
#![allow(clippy::elidable_lifetime_names, reason = "generated uniformly for records with and without borrowed fields")]

use hybrid_abi as abi;

use crate::event::Event;

///  `RAID_TRIGGER`, `RAID_SPAWN_WAVE`, `RAID_FINISH` and `RAID_STOP`.
///
/// The record of [`RaidTrigger`](super::super::RaidTrigger), [`RaidSpawnWave`](super::super::RaidSpawnWave), [`RaidFinish`](super::super::RaidFinish), [`RaidStop`](super::super::RaidStop).
#[derive(Debug)]
pub struct RaidEvent<'a> {
    raw: &'a mut abi::events::RaidEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for RaidEvent<'a> {
    type Raw = abi::events::RaidEvent;

    fn wrap(raw: &'a mut abi::events::RaidEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RaidEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RaidEvent {
        self.raw
    }

    ///  The world.
    pub fn world(&self) -> abi::WorldHandle {
        self.raw.world
    }

    ///  The raid's id.
    pub fn raid(&self) -> i32 {
        self.raw.raid
    }

    ///  Its center.
    pub fn center(&self) -> abi::BlockPos {
        self.raw.center
    }

    ///  The player that triggered it (`RAID_TRIGGER`).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The wave's leader (`RAID_SPAWN_WAVE`; `Uuid::NIL` for none).
    pub fn leader(&self) -> abi::Uuid {
        self.raw.leader
    }

    ///  The wave's raiders (`RAID_SPAWN_WAVE`) or the heroes (`RAID_FINISH`).
    pub fn entities(&self) -> &'a [abi::Uuid] {
        self.lent.items(self.raw.entities)
    }

    ///  One of `raid_stop_reason` (`RAID_STOP`).
    pub fn reason(&self) -> u32 {
        self.raw.reason
    }
}

///  `BEDROCK_FORM_RESPONSE`.
///
/// The record of [`BedrockFormResponse`](super::super::BedrockFormResponse).
#[derive(Debug)]
pub struct FormResponseEvent<'a> {
    raw: &'a mut abi::events::FormResponseEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for FormResponseEvent<'a> {
    type Raw = abi::events::FormResponseEvent;

    fn wrap(raw: &'a mut abi::events::FormResponseEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> FormResponseEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::FormResponseEvent {
        self.raw
    }

    ///  The player (its Java UUID).
    pub fn player(&self) -> abi::Uuid {
        self.raw.player
    }

    ///  The form's id from `bedrock.send_form`.
    pub fn form(&self) -> u32 {
        self.raw.form
    }

    ///  Whether the player closed the form without an answer (`data` is empty).
    pub fn closed(&self) -> bool {
        self.raw.closed != 0
    }

    ///  The client's answer as JSON text, as the Bedrock form protocol defines it.
    pub fn data(&self) -> &'a str {
        self.lent.str(self.raw.data)
    }
}

///  Since 1.9. `SERVER_MAINTENANCE`, which never fires (no maintenance mode any more).
///
/// The record of [`ServerMaintenance`](super::super::ServerMaintenance).
#[derive(Debug)]
pub struct MaintenanceEvent<'a> {
    raw: &'a mut abi::events::MaintenanceEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for MaintenanceEvent<'a> {
    type Raw = abi::events::MaintenanceEvent;

    fn wrap(raw: &'a mut abi::events::MaintenanceEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> MaintenanceEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::MaintenanceEvent {
        self.raw
    }

    ///  Whether maintenance mode turns on (off: false).
    pub fn on(&self) -> bool {
        self.raw.on != 0
    }

    ///  The reason (plain text; empty for none).
    pub fn reason(&self) -> &'a str {
        self.lent.str(self.raw.reason)
    }
}

///  Since 1.9. `SERVER_RESTART_SCHEDULE` and `SERVER_RESTART_CANCEL`.
///
/// The record of [`ServerRestartSchedule`](super::super::ServerRestartSchedule), [`ServerRestartCancel`](super::super::ServerRestartCancel).
#[derive(Debug)]
pub struct RestartEvent<'a> {
    raw: &'a mut abi::events::RestartEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for RestartEvent<'a> {
    type Raw = abi::events::RestartEvent;

    fn wrap(raw: &'a mut abi::events::RestartEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> RestartEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::RestartEvent {
        self.raw
    }

    ///  Seconds until the restart (`SERVER_RESTART_CANCEL`: those that were left).
    pub fn seconds(&self) -> u32 {
        self.raw.seconds
    }

    ///  The reason (plain text; empty for none).
    pub fn reason(&self) -> &'a str {
        self.lent.str(self.raw.reason)
    }
}

///  Since 1.9. `SERVER_BACKUP_START` and `SERVER_BACKUP_FINISH`.
///
/// The record of [`ServerBackupStart`](super::super::ServerBackupStart), [`ServerBackupFinish`](super::super::ServerBackupFinish).
#[derive(Debug)]
pub struct BackupEvent<'a> {
    raw: &'a mut abi::events::BackupEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for BackupEvent<'a> {
    type Raw = abi::events::BackupEvent;

    fn wrap(raw: &'a mut abi::events::BackupEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> BackupEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::BackupEvent {
        self.raw
    }

    ///  The archive (`SERVER_BACKUP_FINISH`); empty until then and when it failed.
    pub fn path(&self) -> &'a str {
        self.lent.str(self.raw.path)
    }

    ///  Whether the archive was written (`SERVER_BACKUP_FINISH`).
    pub fn ok(&self) -> bool {
        self.raw.ok != 0
    }
}

///  `SERVER_LIST_PING`. Since 1.30.
///
/// The record of [`ServerListPing`](super::super::ServerListPing).
#[derive(Debug)]
pub struct ServerListPingEvent<'a> {
    raw: &'a mut abi::events::ServerListPingEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for ServerListPingEvent<'a> {
    type Raw = abi::events::ServerListPingEvent;

    fn wrap(raw: &'a mut abi::events::ServerListPingEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ServerListPingEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ServerListPingEvent {
        self.raw
    }

    ///  The client's address.
    pub fn address(&self) -> &'a str {
        self.lent.str(self.raw.address)
    }

    ///  The host name and port the client connected to.
    pub fn hostname(&self) -> &'a str {
        self.lent.str(self.raw.hostname)
    }

    ///  The client's protocol version.
    pub fn client_protocol(&self) -> i32 {
        self.raw.client_protocol
    }

    ///  The message of the day as a JSON text component.
    pub fn motd(&self) -> &'a str {
        self.lent.str(self.raw.motd)
    }

    ///  Replaces the message of the day.
    pub fn set_motd(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.motd_out, text);
    }

    ///  The number of players shown online; changeable.
    pub fn online(&self) -> i32 {
        self.raw.online
    }

    /// Changes `online`.
    pub fn set_online(&mut self, value: i32) {
        self.raw.online = value;
    }

    ///  The player limit shown; changeable.
    pub fn max(&self) -> i32 {
        self.raw.max
    }

    /// Changes `max`.
    pub fn set_max(&mut self, value: i32) {
        self.raw.max = value;
    }

    ///  Whether the client sees no player numbers and names; changeable.
    pub fn hide_players(&self) -> bool {
        self.raw.hide_players != 0
    }

    /// Changes `hide_players`.
    pub fn set_hide_players(&mut self, value: bool) {
        self.raw.hide_players = abi::Bool::from(value);
    }

    ///  The players shown when hovering, as a JSON array of `{"name": ..., "id": ...}`.
    pub fn sample(&self) -> &'a str {
        self.lent.str(self.raw.sample)
    }

    ///  Replaces the players shown (the same form).
    pub fn set_sample(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.sample_out, text);
    }

    ///  The icon as a `data:image/png;base64,` URL; empty for none.
    pub fn favicon(&self) -> &'a str {
        self.lent.str(self.raw.favicon)
    }

    ///  Replaces the icon (an empty text: none).
    pub fn set_favicon(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.favicon_out, text);
    }

    ///  The version name shown.
    pub fn version(&self) -> &'a str {
        self.lent.str(self.raw.version)
    }

    ///  Replaces the version name.
    pub fn set_version(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.version_out, text);
    }

    ///  The protocol version the client compares with its own; changeable.
    pub fn protocol(&self) -> i32 {
        self.raw.protocol
    }

    /// Changes `protocol`.
    pub fn set_protocol(&mut self, value: i32) {
        self.raw.protocol = value;
    }
}

///  `TICK_START` and `TICK_END`. Since 1.30.
///
/// The record of [`TickStart`](super::super::TickStart), [`TickEnd`](super::super::TickEnd).
#[derive(Debug)]
pub struct TickEvent<'a> {
    raw: &'a mut abi::events::TickEvent,
}

impl<'a> Event<'a> for TickEvent<'a> {
    type Raw = abi::events::TickEvent;

    fn wrap(raw: &'a mut abi::events::TickEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> TickEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::TickEvent {
        self.raw
    }

    ///  The number of the tick (counting from the server's start).
    pub fn tick(&self) -> u64 {
        self.raw.tick
    }

    ///  `TICK_END`: how long the tick took, in nanoseconds (0 at the start).
    pub fn duration(&self) -> u64 {
        self.raw.duration
    }

    ///  `TICK_END`: the nanoseconds left until the next tick is due (negative when
    ///  behind; 0 at the start).
    pub fn remaining(&self) -> i64 {
        self.raw.remaining
    }
}

///  `PLUGIN_ENABLE` and `PLUGIN_DISABLE`. Since 1.30.
///
/// The record of [`PluginEnable`](super::super::PluginEnable), [`PluginDisable`](super::super::PluginDisable).
#[derive(Debug)]
pub struct PluginStateEvent<'a> {
    raw: &'a mut abi::events::PluginStateEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for PluginStateEvent<'a> {
    type Raw = abi::events::PluginStateEvent;

    fn wrap(raw: &'a mut abi::events::PluginStateEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> PluginStateEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::PluginStateEvent {
        self.raw
    }

    ///  The plugin's id.
    pub fn plugin(&self) -> &'a str {
        self.lent.str(self.raw.plugin)
    }

    ///  Its version.
    pub fn version(&self) -> &'a str {
        self.lent.str(self.raw.version)
    }
}

///  `RESOURCES_RELOADED`. Since 1.30.
///
/// The record of [`ResourcesReloaded`](super::super::ResourcesReloaded).
#[derive(Debug)]
pub struct ReloadEvent<'a> {
    raw: &'a mut abi::events::ReloadEvent,
}

impl<'a> Event<'a> for ReloadEvent<'a> {
    type Raw = abi::events::ReloadEvent;

    fn wrap(raw: &'a mut abi::events::ReloadEvent, _lent: crate::event::Lent) -> Self {
        Self { raw }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> ReloadEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::ReloadEvent {
        self.raw
    }

    ///  One of `reload_cause`.
    pub fn cause(&self) -> u32 {
        self.raw.cause
    }
}

///  `PAPER_COMMAND_REGISTERED`. Since 1.35.
///
/// The record of [`PaperCommandRegistered`](super::super::PaperCommandRegistered).
#[derive(Debug)]
pub struct CommandRegisteredEvent<'a> {
    raw: &'a mut abi::events::CommandRegisteredEvent,
    lent: crate::event::Lent,
}

impl<'a> Event<'a> for CommandRegisteredEvent<'a> {
    type Raw = abi::events::CommandRegisteredEvent;

    fn wrap(raw: &'a mut abi::events::CommandRegisteredEvent, lent: crate::event::Lent) -> Self {
        Self { raw, lent }
    }

    fn header(&self) -> &abi::EventHeader {
        &self.raw.header
    }

    fn header_mut(&mut self) -> &mut abi::EventHeader {
        &mut self.raw.header
    }
}

impl<'a> CommandRegisteredEvent<'a> {
    /// The record as the ABI passes it.
    pub fn raw(&self) -> &abi::events::CommandRegisteredEvent {
        self.raw
    }

    ///  The command name.
    pub fn command(&self) -> &'a str {
        self.lent.str(self.raw.command)
    }

    ///  The registered command label.
    pub fn label(&self) -> &'a str {
        self.lent.str(self.raw.label)
    }

    ///  The command's aliases.
    pub fn aliases(&self) -> Vec<&'a str> {
        self.lent.strs(self.raw.aliases)
    }

    ///  The Brigadier root literal name or node payload.
    pub fn literal(&self) -> &'a str {
        self.lent.str(self.raw.literal)
    }

    ///  Replaces the Brigadier root literal or node JSON payload.
    pub fn set_literal(&mut self, text: &crate::Text) {
        self.lent.set_text(self.raw.literal_out, text);
    }

    ///  Serialized Brigadier node and argument descriptor JSON.
    pub fn brigadier_json(&self) -> &'a str {
        self.lent.str(self.raw.brigadier_json)
    }

    ///  Non-zero when raw arguments are used.
    pub fn raw_args(&self) -> bool {
        self.raw.raw_args != 0
    }
}
