//! `hybrid.events`: subscribing to events, and events plugins define and fire themselves.
//!
//! Every event has its own record ([`event`] names it): an [`EventHeader`] (size, kind,
//! cancelled) and then typed fields. Fields a handler may change say so; texts and lists of
//! stacks are replaced through a [`TextOut`] or [`ItemsOut`]. Item stacks in records are
//! borrowed for the call. Event kinds are `area << 8 | n`; kinds of plugin events (`kind_of`)
//! start at [`event::FIRST_CUSTOM`]. A handler runs on the owner of the event's subject; its
//! context owns that subject (read-only for events fired while the world ticks, which the kind
//! says).

use super::prelude::*;

mod block;
mod client;
mod entity;
mod gameplay;
mod inventory;
mod kinds;
mod player;
mod server;
mod vehicle;
mod world;

pub use block::*;
pub use client::*;
pub use entity::*;
pub use gameplay::*;
pub use inventory::*;
pub use kinds::*;
pub use player::*;
pub use server::*;
pub use vehicle::*;
pub use world::*;

/// The events unit: the interface, its kinds and every event record.
pub(crate) mod declared {
    use crate::layout::{ConstLayout, GroupLayout, StructLayout, TypeLayout, concat};

    macro_rules! joined {
        ($ty:ty, $field:ident) => {{
            const PARTS: &[&[$ty]] = &[
                super::kinds::declared::$field,
                super::player::declared::$field,
                super::entity::declared::$field,
                super::gameplay::declared::$field,
                super::block::declared::$field,
                super::inventory::declared::$field,
                super::vehicle::declared::$field,
                super::world::declared::$field,
                super::client::declared::$field,
                super::server::declared::$field,
            ];
            const N: usize = {
                let (mut n, mut i) = (0, 0);
                while i < PARTS.len() {
                    n += PARTS[i].len();
                    i += 1;
                }
                n
            };
            const ALL: [$ty; N] = concat(PARTS);
            &ALL
        }};
    }

    pub(crate) const TYPES: &[TypeLayout] = joined!(TypeLayout, TYPES);
    pub(crate) const GROUPS: &[GroupLayout] = joined!(GroupLayout, GROUPS);
    pub(crate) const CONSTS: &[ConstLayout] = joined!(ConstLayout, CONSTS);
    pub(crate) const STRUCTS: &[StructLayout] = joined!(StructLayout, STRUCTS);
}

interface! {
    /// Subscribing to events, and plugin events.
    pub interface Events = "hybrid.events" (1, 54), export hybrid_events {
        /// Adds a handler; writes its handle. In `load`, and since 1.14 also while the plugin
        /// is enabled, from any thread: a dispatch that is running keeps its handlers, the
        /// next one of the kind calls the new handler too. Since 1.25
        /// [`crate::status::UNSUPPORTED`] for a built-in kind the server never fires
        /// ([`Events::fired_kinds`]).
        fn subscribe(plugin: PluginId, spec: In<SubscribeSpec>) -> u64 [host];
        /// Removes a handler by its handle, at any time; calls that are running finish first.
        fn unsubscribe(plugin: PluginId, handler: u64) [host];
        /// The event kind of a plugin event name (e.g. `economy:balance_change`): the same kind
        /// for the same name in every plugin, from [`event::FIRST_CUSTOM`] on.
        fn kind_of(plugin: PluginId, name: Str) -> u32 [host];
        /// Fires a plugin event ([`CustomEvent`]) to the handlers of its kind on the calling
        /// thread (not to the firing plugin's own); `ctx` (may be null) is the caller's
        /// context, whose subjects the handlers may touch. Writes whether a handler cancelled
        /// it.
        fn fire(plugin: PluginId, ctx: Ctx, kind: u32, data: Bytes) -> Bool [host];
        /// Since 1.25. The built-in event kinds the server fires, in ascending order; the
        /// others never arrive. Plugin events ([`Events::kind_of`]) always do.
        fn fired_kinds(plugin: PluginId) -> Each<u32> [host];
        /// Since 1.28. In an event handler (`ctx` its context): when no other plugin's handler
        /// runs after it in this dispatch, skips the plugin's own handlers still to come and
        /// writes true; the handler does their work itself, at once (a plugin subscribed once
        /// per priority, so that other plugins' handlers run between its stages, runs all its
        /// stages in one call; it keeps a `MONITOR` stage from changing whether the event is
        /// cancelled itself). Writes false otherwise and changes nothing.
        fn take_stages(plugin: PluginId, ctx: Ctx) -> Bool [host];
        /// Since 1.33. Fires a voice chat event (`kind` one of [`event::VOICE_CONNECTED`],
        /// [`event::VOICE_DISCONNECTED`] and [`event::VOICE_SPEAK`], [`VoiceEvent`]) for
        /// `player` to the handlers of every plugin, on the calling thread and on no owner:
        /// the voice chat plugin tells the others about its players. Writes whether a handler
        /// cancelled it (only `VOICE_SPEAK` may be). Costs one mask check while no plugin
        /// listens. [`crate::status::INVALID_ARGUMENT`] for another kind.
        fn fire_voice(plugin: PluginId, kind: u32, player: Uuid, whispering: Bool) -> Bool [host];
        /// Since 1.40. Arms or rests a handler of the plugin by its handle, at any time: a
        /// handler that rests does not make its kind wanted, so while every handler of a
        /// built-in kind rests the server builds no such event (a dispatch for other
        /// handlers still calls it). A handler is armed when it is added; one that is never
        /// rested behaves as before. For a layer that subscribes for listeners of its own
        /// and has none at the moment: it arms the handler before such a listener may hear
        /// the next event. [`crate::status::NOT_FOUND`] for no handler of the plugin.
        fn set_armed(plugin: PluginId, handler: u64, armed: Bool) [host];
    }
}

unit!(Events);
