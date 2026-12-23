//! What the plugin host itself needs from the server, beyond the plugin API ([`crate::api`]).

use crate::{WorldTask, api};

/// The server as the host uses it: every `[global]` function of the plugin API
/// ([`api::Server`]) plus the services the host needs for its own work.
pub trait ServerHost: api::Server {
    /// Runs a job on a background thread (background tasks).
    fn spawn_background(&self, job: Box<dyn FnOnce() + Send>);
    /// Saves and stops the server (a provider failed).
    fn shutdown(&self, reason: &str);
    /// Queues `task` for a world's owner, run between the world's ticks; `false` for an
    /// unknown or unloaded world. A task that cannot run any more (the world unloads, the
    /// server stops) is dropped unrun.
    fn run_on_world(&self, world: u32, task: WorldTask) -> bool;
    /// A plugin was disabled: the server drops what it holds for it (chunk tickets).
    fn plugin_disabled(&self, plugin: &str);
    /// Whether a player is an operator (the fallback of permission checks).
    fn is_operator(&self, player: u128) -> bool;
    /// The index of an online player's world (task owners that follow a player).
    fn player_world(&self, player: u128) -> Option<u32>;
    /// Queues a plugin's chunk request to its world (`hybrid.chunks` 1.1 `request`); the
    /// world reports it with `token` to [`crate::PluginHost::chunk_requests_done`] once it
    /// ended.
    fn request_chunk(&self, _request: crate::ChunkRequest<'_>) -> Result<(), hybrid_abi::Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }
    /// Takes the oldest packet kept for the online player `player` a plugin placed without a
    /// client (`hybrid.fakeplayers`), from any thread; `None` when none is left,
    /// `NOT_FOUND` for other players.
    fn take_fake_packet(&self, _player: u128) -> Result<Option<Vec<u8>>, hybrid_abi::Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }
    /// How a thread reaches a world it does not own (way H); `None` while the server offers
    /// none (such calls answer `WRONG_OWNER`).
    fn handover(&self) -> Option<&dyn Handover> {
        None
    }
}

/// Hands a world to a thread that does not own it: way H of
/// [plugin world access](../../../docs/architecture/plugin-world-access.md). The calling
/// thread waits; the world's current owner serves it at its next safe point, or at once while
/// it waits itself, so no wait can close a cycle.
pub trait Handover: Send + Sync {
    /// Runs `f` once on world `index`, handed to this thread by its owner at the owner's next
    /// safe point: the whole world, or the view of the step the owner is in (whose writes that
    /// need the world's ports answer `WRONG_OWNER`). `whole`: only the whole world will do.
    /// `f` gets whether the world it got is whole. Runs `f` at once when this thread holds
    /// the world. [`Refused::Closed`] when no such world is loaded; the other reasons when the
    /// owner cannot lend it now without waiting for this thread.
    ///
    /// [`Refused::Closed`]: hybrid_handover::Refused::Closed
    fn with_world(
        &self,
        index: u32,
        whole: bool,
        f: &mut dyn FnMut(&mut dyn api::World, bool),
    ) -> Result<(), hybrid_handover::Refused>;
    /// The index of the loaded world that holds `entity` now, when the server knows it without
    /// asking the worlds (an online player); `None` otherwise. The gate then asks the worlds
    /// themselves ([`Handover::worlds`]) and makes the call in the same handover.
    fn entity_world(&self, entity: u128) -> Option<u32>;
    /// The indices of the loaded worlds.
    fn worlds(&self, out: &mut dyn FnMut(u32));
    /// Runs `f` while this thread holds `world`, its own: the waits inside `f` (for another
    /// world, a plugin's lock) lend it to the threads that wait for it, so no wait cycle can
    /// form.
    fn hold(&self, world: &mut dyn api::World, f: &mut dyn FnMut());
    /// Runs `f`, a turn of a synchronous chunk load of `world`, while this thread holds the
    /// view `world` for generator code only: the generators, populators and structure
    /// listeners in the chunk jobs `f` runs or serves reach it, every other thread waits for
    /// the owner's next safe point ([`hybrid_handover::Slot::hold_for_generators`]).
    fn hold_for_generators(&self, _world: &mut dyn api::World, f: &mut dyn FnMut()) {
        f();
    }
    /// Runs `f`, a callback at a safe point of `world` (a command, a scheduled task), with
    /// `world` open: while the plugin runs its own code in it outside host calls, a thread
    /// that waits for the world takes it for its call
    /// ([`hybrid_handover::Slot::open`]).
    fn open(&self, _world: &mut dyn api::World, f: &mut dyn FnMut()) {
        f();
    }
    /// Runs `visitor` with what the world of `subject` publishes for every thread (its spawn),
    /// read-only: the answer of a read whose owner cannot lend the world now, as Paper reads
    /// that data from any thread. Nothing runs when the server keeps nothing of `subject`.
    fn published(&self, _subject: &api::Subject, _visitor: &mut dyn FnMut(&mut dyn api::World)) {}
    /// Runs `visitor` with what the world of `subject` gives while it is built and cannot be
    /// lent yet (its level data's spawn), read-only: the answer of a spawn read made by a
    /// plugin generator's code then (Paper's `WorldInitEvent`). Nothing runs for other
    /// subjects or outside that window.
    fn building(&self, _subject: &api::Subject, _visitor: &mut dyn FnMut(&mut dyn api::World)) {}
    /// Runs `visitor` with the online player `subject` as its world published it at the end of
    /// its last tick, read-only: the answer of a read made on the thread of the player's own
    /// world while that thread holds the world in a use it cannot lend (a permission check
    /// while it sends a command tree, which Paper builds off its main thread). Nothing runs
    /// for other subjects or before the world published the player.
    fn published_player(
        &self,
        _subject: &api::Subject,
        _visitor: &mut dyn FnMut(&mut dyn api::World),
    ) {
    }
}

impl dyn ServerHost {
    /// The server as the plugin API sees it.
    pub(crate) fn api(&self) -> &dyn api::Server {
        self
    }
}
