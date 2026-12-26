//! The events of the generic hook kinds: one Rust record ([`GameEvent`]) the server fills per
//! kind, fired as the typed record of the kind.

use super::bus;
use super::{NewText, TextSlot};
use crate::api::events::convert::Conv;
use crate::{Location, PluginHost};

/// An event of the generic hook kinds: the server fills what the kind documents, [`PluginHost::game_event`] writes back what the handlers changed (the
/// server applies what the kind allows).
#[derive(Clone, Debug, Default)]
pub struct GameEvent<'a> {
    /// One of [`hybrid_abi::events::event`].
    pub kind: u32,
    /// Cancelled (in: already cancelled by the server; out: the handlers' decision).
    pub cancelled: bool,
    /// The world.
    pub world: u32,
    /// The entity the event is about (0 for none).
    pub entity: u128,
    /// Its type.
    pub entity_type: &'a str,
    /// A second entity.
    pub other: u128,
    /// Its type.
    pub other_type: &'a str,
    /// A third entity.
    pub source: u128,
    /// The player behind it.
    pub player: u128,
    /// A code of the kind.
    pub cause: u32,
    /// An identifier of the kind.
    pub key: &'a str,
    /// The block state of the kinds that take one in `key`, in place of its text there.
    pub key_state: Option<u32>,
    /// A block.
    pub pos: [i32; 3],
    /// A block state as text.
    pub state: &'a str,
    /// The block state, in place of its text in `state`.
    pub block_state: Option<u32>,
    /// Where from.
    pub from: Location,
    /// Where to.
    pub to: Location,
    /// An item or a list of items as SNBT.
    pub item: &'a str,
    /// A second item as SNBT.
    pub other_item: &'a str,
    /// A text.
    pub text: &'a str,
    /// A number.
    pub amount: f64,
    /// An integer.
    pub value: i64,
    /// A second integer.
    pub extra: i64,
    /// Flags.
    pub flags: u32,
    /// Out: the item (SNBT) a handler put in place of `item`.
    pub item_out: Option<String>,
    /// Out: the text a handler put in place of `text`.
    pub text_out: Option<NewText>,
    /// A list of entities (UUIDs), for the kinds about many.
    pub entities: &'a [u128],
}

impl PluginHost {
    /// Fires an event of the generic hook kinds when a plugin listens; `world` is the event's
    /// world when the caller owns it (handlers may then touch it). Writes the handlers' changes
    /// back into `event`; returns whether it was fired.
    pub fn game_event(
        &self,
        world: Option<&mut dyn crate::api::World>,
        event: &mut GameEvent<'_>,
    ) -> bool {
        self.dispatch_game(bus::Scope::Local(world), event)
    }

    /// [`Self::game_event`] while the global owner holds the worlds (shared menu actions, closed
    /// connections).
    pub fn menu_event(
        &self,
        worlds: &mut dyn crate::GlobalWorlds,
        event: &mut GameEvent<'_>,
    ) -> bool {
        self.dispatch_game(bus::Scope::Global(worlds), event)
    }

    fn dispatch_game(&self, scope: bus::Scope<'_>, event: &mut GameEvent<'_>) -> bool {
        let kind = event.kind;
        if kind == crate::packets::translations::LOCALE_EVENT {
            self.inner
                .packets
                .translations
                .set_locale(event.entity, event.key);
        }
        let removal = removal_of(event);
        if !self.inner.events.wants(kind)
            && !removal.is_some_and(|entity| self.inner.events.removal_watch.watched(entity))
        {
            return false;
        }
        let fired = self.fire_game(scope, event);
        // the watches of the entity end with its removal event, also one made by a handler
        if let Some(entity) = removal {
            self.inner.events.removal_watch.fired(entity);
        }
        fired
    }

    fn fire_game(&self, scope: bus::Scope<'_>, event: &mut GameEvent<'_>) -> bool {
        let kind = event.kind;
        let Some(slot) = bus::Slot::of(kind) else {
            return false;
        };
        self.inner
            .events
            .with_list(slot, |list| {
                let cancelled = event.cancelled;
                let mut text = TextSlot::new();
                let cancelled = self.inner.fire_list(
                    list,
                    kind,
                    scope,
                    None,
                    cancelled,
                    &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                        crate::api::events::game::fire(event, &mut text, c, conv, h);
                    },
                );
                event.cancelled = cancelled;
                event.text_out = text.take();
                true
            })
            .unwrap_or(false)
    }
}

/// The entity of a `REMOVE_FROM_WORLD` event, whose removal a plugin may watch
/// (`entities.watch_removal`).
fn removal_of(event: &GameEvent<'_>) -> Option<u128> {
    use hybrid_abi::events::{event, gameplay_action};
    (event.kind == event::ENTITY_WORLD_CHANGE
        && event.flags >> 24 == gameplay_action::REMOVE_FROM_WORLD)
        .then_some(event.entity)
}

impl PluginHost {
    /// [`crate::Handover::hold_for_generators`] of the server; just runs `f` without one.
    pub fn hold_for_generators(&self, world: &mut dyn crate::api::World, f: &mut dyn FnMut()) {
        match self.inner.server().and_then(|server| server.handover()) {
            Some(handover) => handover.hold_for_generators(world, f),
            None => f(),
        }
    }

    /// Whether a plugin watches the removal of `entity` (`entities.watch_removal`): its
    /// `REMOVE_FROM_WORLD` event is fired while no handler of its kind is armed.
    #[inline]
    pub fn removal_watched(&self, entity: u128) -> bool {
        self.inner.events.removal_watch.watched(entity)
    }

    /// Whether a plugin listens to the kind of the game event `kind` of `entity` with `flags`,
    /// or watches the removal it is about (`entities.watch_removal`).
    #[inline]
    pub fn wants_game_event(&self, kind: u32, entity: u128, flags: u32) -> bool {
        use hybrid_abi::events::{event, gameplay_action};
        self.inner.events.wants(kind)
            || kind == crate::packets::translations::LOCALE_EVENT
            || kind == event::ENTITY_WORLD_CHANGE
                && flags >> 24 == gameplay_action::REMOVE_FROM_WORLD
                && self.inner.events.removal_watch.watched(entity)
    }
}

impl PluginHost {
    /// Fires the `BLOCK_PHYSICS` events of one block change's neighbours (`entries`, in their
    /// order; `source_state` the changed block's state) in one call when every handler of the
    /// kind takes batches ([`hybrid_abi::events::subscribe_flag::BATCH`]); `world` as in
    /// [`PluginHost::game_event`]. Writes each entry's outcome to its `cancelled` (0 when it comes in); `false` when
    /// nothing was fired (the caller fires the single events).
    pub fn physics_batch(
        &self,
        world: Option<&mut dyn crate::api::World>,
        world_index: u32,
        source_state: u32,
        entries: &mut [hybrid_abi::events::PhysicsEntry],
    ) -> bool {
        use hybrid_abi::events::{self as ev, event};
        let kind = event::BLOCK_PHYSICS;
        if entries.len() < 2 || !self.inner.events.wants(kind) {
            return false;
        }
        let Some(slot) = bus::Slot::of(kind) else {
            return false;
        };
        self.inner.fire_batch(
            slot,
            event::BLOCK_PHYSICS_BATCH,
            world,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                bus::record!(
                    h,
                    c,
                    event::BLOCK_PHYSICS_BATCH,
                    ev::PhysicsBatchEvent {
                        world: conv.world(world_index),
                        source_state,
                        entries: hybrid_abi::ItemsMut {
                            ptr: entries.as_mut_ptr(),
                            len: entries.len(),
                        },
                    }
                );
                // The entries are outside the record: a cancel counts as its change.
                let mut changed = false;
                for e in entries.iter_mut() {
                    changed |= e.cancelled != 0;
                    e.cancelled = u32::from(e.cancelled != 0);
                }
                if changed {
                    bus::note_out_write();
                }
            },
        )
    }
}
