//! The event bus ([`bus`]) and the typed hook points the server calls.
//!
//! With no subscriber a hook costs one load and branch on the subscription mask.

use std::cell::Cell;
use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{self as abi, Status, status};

use crate::{Inner, PluginHost};

pub(crate) mod bus;
mod chat;
mod game;
mod server_events;

use bus::record;
pub(crate) use bus::{Events, Slot};
pub use chat::{ChatLine, ChatRenderer};
pub use game::GameEvent;
pub use server_events::PingStatus;

fn uuid(v: Option<u128>) -> abi::Uuid {
    v.map_or(abi::Uuid::NIL, abi::Uuid::from_u128)
}

fn block_pos([x, y, z]: [i32; 3]) -> abi::BlockPos {
    abi::BlockPos { x, y, z }
}

fn id(uuid: u128) -> abi::Uuid {
    abi::Uuid::from_u128(uuid)
}

/// The worlds the handlers of a player's input event (chat, command, plugin message, join,
/// quit) may use.
#[allow(
    missing_debug_implementations,
    reason = "holds world trait objects, like the event scopes"
)]
pub enum EventWorlds<'a> {
    /// The player's world, lent by its owner (or none): the other worlds tick meanwhile.
    Own(Option<&'a mut dyn crate::api::World>),
    /// Every loaded world, lent at once by the server's joint input phase while no world
    /// ticks: handlers change any world and move players between worlds at once, as on Paper.
    All {
        /// The lent worlds.
        worlds: &'a mut dyn crate::GlobalWorlds,
        /// The index of the player's world.
        world: u32,
    },
}

impl EventWorlds<'_> {
    /// The index of the player's world, when known.
    fn index(&self) -> Option<u32> {
        match self {
            EventWorlds::Own(world) => world.as_deref().map(|w| w.handle().index),
            EventWorlds::All { world, .. } => Some(*world),
        }
    }
}

impl Inner {
    /// Fires a built-in event of kind `kind`; whether it ended cancelled.
    pub(crate) fn fire_kind(
        &self,
        kind: u32,
        world: Option<&mut dyn crate::api::World>,
        cancelled: bool,
        event: &mut dyn bus::Fire,
    ) -> bool {
        self.fire_kind_in(kind, EventWorlds::Own(world), cancelled, event)
    }

    /// [`Inner::fire_kind`] with the worlds of an input event.
    fn fire_kind_in(
        &self,
        kind: u32,
        worlds: EventWorlds<'_>,
        cancelled: bool,
        event: &mut dyn bus::Fire,
    ) -> bool {
        let Some(list) = Slot::of(kind).and_then(|slot| self.events.list(slot)) else {
            return cancelled;
        };
        let scope = match worlds {
            EventWorlds::Own(world) => bus::Scope::Local(world),
            EventWorlds::All { worlds, .. } => bus::Scope::Global(worlds),
        };
        self.fire_list(&list, kind, scope, None, cancelled, event)
    }
}

impl PluginHost {
    /// A player joined; `world`: the worlds the handlers use, and `message` the join
    /// message as JSON. Returns the message a plugin put in its place.
    pub fn player_join(
        &self,
        world: EventWorlds<'_>,
        player: u128,
        name: &str,
        message: &str,
    ) -> Option<NewText> {
        self.player_presence(event::PLAYER_JOIN, world, player, name, message)
    }

    /// A player left; `world`: the worlds the handlers use, before the player is saved and
    /// removed (as Paper fires `PlayerQuitEvent`), `message` the leave message as JSON. Returns
    /// the message a plugin put in its place.
    pub fn player_leave(
        &self,
        world: EventWorlds<'_>,
        player: u128,
        name: &str,
        message: &str,
    ) -> Option<NewText> {
        self.player_presence(event::PLAYER_LEAVE, world, player, name, message)
    }

    fn player_presence(
        &self,
        kind: u32,
        world: EventWorlds<'_>,
        player: u128,
        name: &str,
        message: &str,
    ) -> Option<NewText> {
        if !self.wants(kind) {
            return None;
        }
        let index = world.index().unwrap_or_default();
        let slot = TextSlot::display();
        self.inner.fire_kind_in(
            kind,
            world,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::PlayerJoinEvent {
                        player: id(player),
                        name: abi::Str::new(name),
                        world: conv.world(index),
                        message: abi::Str::new(message),
                        message_out: slot.out(),
                    }
                );
            },
        );
        slot.take()
    }

    /// Whether a plugin registered a plugin message channel (check before copying a payload).
    pub fn wants_channel(&self, channel: &str) -> bool {
        self.wants(event::PLAYER_PLUGIN_MESSAGE)
            && self
                .inner
                .channels
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .any(|(_, c)| c == channel)
    }

    /// A player sent a plugin message on a registered channel; `world`: the worlds the
    /// handlers use.
    pub fn plugin_message(&self, world: EventWorlds<'_>, player: u128, channel: &str, data: &[u8]) {
        if !self.wants_channel(channel) {
            return;
        }
        let kind = event::PLAYER_PLUGIN_MESSAGE;
        self.inner.fire_kind_in(
            kind,
            world,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::PLAYER_PLUGIN_MESSAGE,
                    ev::PluginMessageEvent {
                        player: id(player),
                        channel: abi::Str::new(channel),
                        data: abi::Bytes::new(data),
                    }
                );
            },
        );
    }

    /// Unique registered configuration plugin channels across all enabled plugins.
    pub fn config_channels(&self) -> Vec<String> {
        let channels = self
            .inner
            .config_channels
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let mut out = Vec::with_capacity(channels.len());
        for (local, channel) in channels.iter() {
            if self
                .inner
                .plugin(*local)
                .is_some_and(|p| p.enabled.load(Ordering::Acquire))
                && !out.contains(channel)
            {
                out.push(channel.clone());
            }
        }
        out
    }

    /// Plugin numbers (`abi_id`, matching [`crate::api::Caller::number`]) that hold new
    /// connections in configuration until explicitly released.
    pub fn config_hold_plugins(&self) -> Vec<u32> {
        let mut locals: Vec<u32> = self
            .inner
            .config_channels
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(plugin, _)| *plugin)
            .collect();
        if let Some(slot) = Slot::of(event::CONFIG_PLUGIN_MESSAGE)
            && let Some(list) = self.inner.events.list(slot)
        {
            for sub in list.iter() {
                if !locals.contains(&sub.plugin) {
                    locals.push(sub.plugin);
                }
            }
        }
        let mut abi_ids = Vec::with_capacity(locals.len());
        for local in locals {
            if let Some(plugin) = self.inner.plugin(local)
                && plugin.enabled.load(Ordering::Acquire)
                && !abi_ids.contains(&plugin.abi_id)
            {
                abi_ids.push(plugin.abi_id);
            }
        }
        abi_ids
    }

    /// Whether a plugin listens to [`event::CONFIG_START`].
    pub fn wants_config_start(&self) -> bool {
        self.wants(event::CONFIG_START)
    }

    /// Whether a plugin listens to [`event::CONFIG_PLUGIN_MESSAGE`] on `channel`.
    pub fn wants_config_channel(&self, channel: &str) -> bool {
        self.wants(event::CONFIG_PLUGIN_MESSAGE)
            && self
                .inner
                .config_channels
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .any(|(_, c)| c == channel)
    }

    /// A connection entered or re-entered configuration (`CONFIG_START`).
    pub fn config_start(
        &self,
        connection: u64,
        player: u128,
        name: &str,
        address: &str,
        protocol: i32,
        reconfiguring: bool,
    ) {
        let kind = event::CONFIG_START;
        if !self.wants(kind) {
            return;
        }
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::ConfigStartEvent {
                        connection,
                        player: id(player),
                        name: abi::Str::new(name),
                        address: abi::Str::new(address),
                        protocol,
                        reconfiguring: u32::from(reconfiguring),
                    }
                );
            },
        );
    }

    /// A client sent a configuration-phase plugin message on a registered channel
    /// (`CONFIG_PLUGIN_MESSAGE`).
    pub fn config_plugin_message(&self, connection: u64, player: u128, channel: &str, data: &[u8]) {
        let kind = event::CONFIG_PLUGIN_MESSAGE;
        if !self.wants_config_channel(channel) {
            return;
        }
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::ConfigPluginMessageEvent {
                        connection,
                        player: id(player),
                        channel: abi::Str::new(channel),
                        data: abi::Bytes::new(data),
                    }
                );
            },
        );
    }

    /// A Bedrock player answered (`data` the answer as JSON) or closed (`None`) a form a
    /// plugin sent. Runs on the global owner.
    pub fn bedrock_form_response(&self, player: u128, form: u32, data: Option<&str>) {
        let kind = event::BEDROCK_FORM_RESPONSE;
        if !self.wants(kind) {
            return;
        }
        let closed = u32::from(data.is_none());
        let data = abi::Str::new(data.unwrap_or_default());
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::BEDROCK_FORM_RESPONSE,
                    ev::FormResponseEvent {
                        player: id(player),
                        form,
                        closed,
                        data,
                    }
                );
            },
        );
    }

    /// A player completed an advancement; `message` is its chat announcement as a JSON text
    /// component (empty for none). The announcement a plugin set instead.
    pub fn advancement_done(
        &self,
        player: u128,
        advancement: &str,
        message: &str,
    ) -> Option<NewText> {
        let kind = event::PLAYER_ADVANCEMENT_DONE;
        if !self.wants(kind) {
            return None;
        }
        let advancement = abi::Str::new(advancement);
        let slot = TextSlot::display();
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::PLAYER_ADVANCEMENT_DONE,
                    ev::AdvancementEvent {
                        player: id(player),
                        advancement,
                        message: abi::Str::new(message),
                        message_out: slot.out(),
                    }
                );
            },
        );
        slot.take()
    }

    /// A player sends a chat message to `recipients` (the online players): whether a plugin
    /// cancelled it, the text players see instead (the message's unsigned content), who sees
    /// it and the renderer of its lines ([`Self::render_chat`]). `world`: the worlds the
    /// handlers use.
    pub fn player_chat(
        &self,
        world: EventWorlds<'_>,
        player: u128,
        name: &str,
        message: &str,
        recipients: &[u128],
    ) -> TextDecision {
        self.player_text(
            event::PLAYER_CHAT,
            world,
            player,
            (name, message),
            recipients,
        )
    }

    /// A player runs a command (without `/`): whether a plugin cancelled it, and the command
    /// line to run instead (plain). `world`: the worlds the handlers use.
    pub fn player_command(
        &self,
        world: EventWorlds<'_>,
        player: u128,
        name: &str,
        command: &str,
    ) -> TextDecision {
        self.player_text(event::PLAYER_COMMAND, world, player, (name, command), &[])
    }

    fn player_text(
        &self,
        kind: u32,
        world: EventWorlds<'_>,
        player: u128,
        (name, text): (&str, &str),
        recipients: &[u128],
    ) -> TextDecision {
        if !self.wants(kind) {
            return TextDecision::default();
        }
        // A replaced command runs instead of the recorded one; chat is only shown.
        let slot = if kind == event::PLAYER_COMMAND {
            TextSlot::new()
        } else {
            TextSlot::display()
        };
        let (name, text) = (abi::Str::new(name), abi::Str::new(text));
        let recipient_ids: Vec<abi::Uuid> = recipients.iter().map(|&u| id(u)).collect();
        let mut receives: Vec<abi::Bool> = vec![1; recipients.len()];
        let receives_raw = abi::ItemsMut {
            ptr: receives.as_mut_ptr(),
            len: receives.len(),
        };
        let renderer = chat::RendererSlot::new();
        let renderer_out = if kind == event::PLAYER_CHAT {
            renderer.out()
        } else {
            std::ptr::null()
        };
        let cancelled = self.inner.fire_kind_in(
            kind,
            world,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::PlayerTextEvent {
                        player: id(player),
                        name,
                        text,
                        text_out: slot.out(),
                        recipients: abi::Items::new(&recipient_ids),
                        receives: receives_raw,
                        renderer_out,
                    }
                );
            },
        );
        let (text, line) = slot.take_line();
        let recipients = receives.contains(&0).then(|| {
            recipients
                .iter()
                .zip(&receives)
                .filter(|(_, r)| **r != 0)
                .map(|(u, _)| *u)
                .collect()
        });
        TextDecision {
            cancelled,
            text,
            line,
            recipients,
            renderer: renderer.take(),
        }
    }

    /// The players of a world that moved this tick: `(player, from, to)`.
    pub fn players_moved(
        &self,
        world: &mut dyn crate::api::World,
        moves: &[(u128, [f64; 3], [f64; 3])],
    ) {
        let kind = event::PLAYERS_MOVED;
        if moves.is_empty() || !self.wants(kind) {
            return;
        }
        let v = |[x, y, z]: [f64; 3]| abi::Vec3 { x, y, z };
        let records: Vec<ev::PlayerMove> = moves
            .iter()
            .map(|&(player, from, to)| ev::PlayerMove {
                player: id(player),
                from: v(from),
                to: v(to),
            })
            .collect();
        let index = world.handle().index;
        self.inner.fire_kind(
            kind,
            Some(world),
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::PlayersMovedEvent {
                        world: conv.world(index),
                        moves: abi::Items::new(&records),
                    }
                );
            },
        );
    }

    /// Chunks of a world were handed to storage with changed blocks this tick
    /// (`CHUNKS_SAVED`), each packed as `ChunkPos.toLong`.
    pub fn chunks_saved(&self, world: &mut dyn crate::api::World, chunks: &[i64]) {
        let kind = event::CHUNKS_SAVED;
        if chunks.is_empty() || !self.wants(kind) {
            return;
        }
        let index = world.handle().index;
        self.inner.fire_kind(
            kind,
            Some(world),
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::CHUNKS_SAVED,
                    ev::ChunksSavedEvent {
                        world: conv.world(index),
                        chunks: abi::Items::new(chunks),
                    }
                );
            },
        );
    }

    /// An entity is about to take `amount` damage (`protection`: its enchantments' damage
    /// protection against it). Returns the damage to apply, `None` when a plugin cancelled it.
    #[allow(clippy::too_many_arguments, reason = "one parameter per field")]
    pub fn entity_damage(
        &self,
        access: Option<&mut dyn crate::api::World>,
        world: u32,
        entity: u128,
        entity_type: &str,
        damage_type: &str,
        amount: f32,
        protection: f32,
        attacker: Option<u128>,
        direct: Option<u128>,
    ) -> Option<f32> {
        let kind = event::ENTITY_DAMAGE;
        if !self.wants(kind) {
            return Some(amount);
        }
        let amount = Cell::new(amount);
        let cancelled = self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                let r = record!(
                    h,
                    c,
                    event::ENTITY_DAMAGE,
                    ev::EntityDamageEvent {
                        world: conv.world(world),
                        entity: id(entity),
                        kind: Conv::key(entity_type),
                        damage_type: Conv::key(damage_type),
                        amount: amount.get(),
                        attacker: uuid(attacker),
                        direct: uuid(direct),
                        protection,
                    }
                );
                amount.set(r.amount);
            },
        );
        (!cancelled).then(|| amount.get())
    }

    /// A player event about a block (`PLAYER_BED_ENTER`, `PLAYER_BED_LEAVE`,
    /// `PLAYER_SPAWN_CHANGE`). Returns `false` when a plugin cancelled it.
    pub fn player_block(
        &self,
        kind: u32,
        world: u32,
        player: u128,
        pos: [i32; 3],
        state: &str,
    ) -> bool {
        !self.block_event(kind, None, world, player, pos, state, None)
    }

    /// A player is about to break (`placed` `None`) or place a block. Returns `false` when a
    /// plugin cancelled it.
    pub fn block_change(
        &self,
        access: Option<&mut dyn crate::api::World>,
        placed: Option<&PlaceFacts<'_>>,
        world: u32,
        player: u128,
        pos: [i32; 3],
        state: &str,
    ) -> bool {
        let kind = if placed.is_some() {
            event::BLOCK_PLACE
        } else {
            event::BLOCK_BREAK
        };
        !self.block_event(kind, access, world, player, pos, state, placed)
    }

    /// Fires a [`abi::BlockEvent`]; whether it ended cancelled.
    #[allow(clippy::too_many_arguments, reason = "one parameter per field")]
    fn block_event(
        &self,
        kind: u32,
        access: Option<&mut dyn crate::api::World>,
        world: u32,
        player: u128,
        pos: [i32; 3],
        state: &str,
        placed: Option<&PlaceFacts<'_>>,
    ) -> bool {
        if !self.wants(kind) {
            return false;
        }
        self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::PlayerBlockEvent {
                        world: conv.world(world),
                        player: id(player),
                        pos: block_pos(pos),
                        state: conv.state(state),
                        against: block_pos(placed.map_or(pos, |p| p.against)),
                        hand: placed.map_or(0, |p| p.hand),
                        item: conv.item(placed.map_or("", |p| p.item)),
                        experience: 0,
                        drop_items: 1,
                    }
                );
            },
        )
    }
}

use crate::api::events::convert::Conv;

/// How a player places a block (`BLOCK_PLACE`).
#[derive(Clone, Copy, Debug)]
pub struct PlaceFacts<'a> {
    /// The block it is placed against.
    pub against: [i32; 3],
    /// The hand (0 main, 1 off).
    pub hand: u32,
    /// The item placed as SNBT.
    pub item: &'a str,
}

/// A text a handler put in place of the server's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewText {
    /// Plain text.
    Plain(String),
    /// A JSON text component.
    Json(String),
}

/// The last text set through a [`TextSlot`], and whether it is a whole chat line
/// ([`ev::chat_format::CHAT_LINE`]).
#[derive(Default)]
struct SlotText {
    text: Option<NewText>,
    line: bool,
    /// Only shown (a message), no change of the simulation.
    display: bool,
}

/// Collects the last text set through a text out record.
pub(crate) struct TextSlot {
    record: abi::TextOut,
    text: Box<SlotText>,
}

impl TextSlot {
    pub(crate) fn new() -> TextSlot {
        Self::with(false)
    }

    /// A slot for a text that is only shown (chat, messages): setting it changes nothing a
    /// session replay compares.
    pub(crate) fn display() -> TextSlot {
        Self::with(true)
    }

    fn with(display: bool) -> TextSlot {
        let mut text = Box::new(SlotText {
            display,
            ..SlotText::default()
        });
        let state = std::ptr::from_mut::<SlotText>(&mut *text).cast();
        TextSlot {
            record: abi::TextOut {
                size: abi::size_of::<abi::TextOut>(),
                state,
                set: set_text,
            },
            text,
        }
    }

    /// The record handlers set the text through.
    pub(crate) fn out(&self) -> *const abi::TextOut {
        &raw const self.record
    }

    pub(crate) fn take(self) -> Option<NewText> {
        self.take_line().0
    }

    /// The text and whether it is a whole chat line.
    fn take_line(self) -> (Option<NewText>, bool) {
        let TextSlot { text, .. } = self;
        (text.text, text.line)
    }

    /// Sets the text as a handler would.
    pub(crate) fn set(&mut self, text: NewText) {
        self.text.text = Some(text);
        self.text.line = false;
    }
}

/// The text set function of a [`TextSlot`].
unsafe extern "C" fn set_text(state: *mut c_void, text: abi::Str, format: u32) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the host passes its own slot as state for the dispatch.
        let Some(slot) = (unsafe { state.cast::<SlotText>().as_mut() }) else {
            return;
        };
        // SAFETY: the plugin's string is valid for the call.
        let Some(text) = (unsafe { text.to_str() }) else {
            return;
        };
        let text = match format {
            abi::text_format::PLAIN => NewText::Plain(text.to_owned()),
            abi::text_format::JSON | ev::chat_format::CHAT_LINE => NewText::Json(text.to_owned()),
            _ => return,
        };
        if !slot.display {
            bus::note_out_write();
        }
        slot.text = Some(text);
        slot.line = format == ev::chat_format::CHAT_LINE;
    }));
}

/// What the plugins decided about a chat message or command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextDecision {
    /// A plugin cancelled it.
    pub cancelled: bool,
    /// The text a plugin put in its place; `None` keeps it.
    pub text: Option<NewText>,
    /// Chat only: `text` is the whole chat line
    /// ([`chat_format::CHAT_LINE`](ev::chat_format::CHAT_LINE)).
    pub line: bool,
    /// Chat only: the players who see the message when a handler hid it from some; `None`:
    /// every recipient.
    pub recipients: Option<Vec<u128>>,
    /// Chat only: the renderer a handler set ([`PluginHost::render_chat`]).
    pub renderer: Option<ChatRenderer>,
}

/// What the plugins decided about a login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginOutcome {
    /// Whether the login is refused.
    pub refused: bool,
    /// The refusal message a plugin set; `None` keeps the server's.
    pub message: Option<NewText>,
    /// The profile a pre-login handler put in place of the player's (the session server's
    /// JSON object); `None` keeps it.
    pub profile: Option<String>,
}

/// What the plugins changed of a player's death.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerDeath {
    /// The death message a plugin set (an empty one shows none); `None` keeps the server's.
    pub message: Option<NewText>,
    /// Whether the player keeps its inventory and experience.
    pub keep_inventory: bool,
}

/// The block of an interaction on a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InteractTarget<'a> {
    /// The block.
    pub pos: [i32; 3],
    /// The clicked face (0 down, 1 up, 2 north, 3 south, 4 west, 5 east).
    pub face: u32,
    /// Its state, e.g. `minecraft:oak_door[...]`.
    pub state: &'a str,
    /// Where the cursor is on it for a use, relative to its corner.
    pub cursor: Option<[f64; 3]>,
}

mod player;

impl Inner {
    /// Fires a plugin event (`index` of its name) to every plugin except the firing plugin
    /// (`source.0`, `u32::MAX` for none); returns whether it ended cancelled.
    pub(crate) fn fire_custom(
        &self,
        index: usize,
        source: (u32, &str),
        data: &[u8],
        world: Option<&mut dyn crate::api::World>,
        cancelled: bool,
    ) -> Result<bool, Status> {
        let name = self
            .events
            .custom_name(index)
            .ok_or(status::INVALID_ARGUMENT)?;
        let index32 = u32::try_from(index).map_err(|_| status::INVALID_ARGUMENT)?;
        let kind = event::FIRST_CUSTOM.saturating_add(index32);
        let except = (source.0 != u32::MAX).then_some(source.0);
        Ok(self.fire(
            Slot::Custom(index),
            kind,
            world,
            except,
            cancelled,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::CustomEvent {
                        name: abi::Str::new(&name),
                        source: abi::Str::new(source.1),
                        data: abi::Bytes::new(data),
                    }
                );
            },
        ))
    }
}

impl PluginHost {
    /// Fires a plugin event by name to the plugins' handlers (`source` names the firing
    /// side, e.g. a bridge to other plugin APIs); returns whether it ended cancelled, `None`
    /// when no plugin registered the name.
    pub fn fire_event(
        &self,
        name: &str,
        source: &str,
        data: &[u8],
        cancelled: bool,
    ) -> Option<bool> {
        let Slot::Custom(index) = self.inner.events.custom_slot_of(name)? else {
            return None;
        };
        self.inner
            .fire_custom(index, (u32::MAX, source), data, None, cancelled)
            .ok()
    }

    /// The newest service table offered under a name, with its version (for bridges to other
    /// plugin APIs).
    pub fn service(&self, name: &str) -> Option<(u32, *const std::ffi::c_void)> {
        self.inner
            .services
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .rev()
            .find(|s| {
                s.name == name
                    && self
                        .inner
                        .plugin(s.plugin)
                        .is_some_and(|p| p.enabled.load(std::sync::atomic::Ordering::Acquire))
            })
            .map(|s| (s.version, s.table.0.cast_const()))
    }
}
