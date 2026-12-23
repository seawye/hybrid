//! The worlds the server lends the global owner's callbacks.

use hybrid_abi::Status;

#[allow(unused_imports, reason = "named by the docs")]
use crate::Handover;
use crate::{FakePlayer, Text, WorldCreator};

/// Every loaded world, for callbacks of the global owner (`enable`, global tasks): the server
/// thread between ticks, while no world ticks. Such a callback may read and change any world,
/// as Bukkit's main thread can.
pub trait GlobalWorlds {
    /// Borrows every loaded world from its owner. The host calls it before the first callback
    /// that may use them and outside of every plugin call, so an owner that is in a plugin call
    /// finishes it first. The server gets the worlds back when it drops this value.
    fn lend(&mut self);
    /// End exactly one cross-world session and release its owner.
    fn close_remote(&mut self, _player: u128, _session: u64) -> bool {
        false
    }

    /// Open a menu with a viewer and slot owner in distinct lent worlds.
    fn open_remote(
        &mut self,
        _player: u128,
        _target: &hybrid_abi::menu_targets::MenuTarget,
        _name: &str,
        _title: Text<'_>,
    ) -> Result<u32, Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Runs `f` with a loaded world (after [`GlobalWorlds::lend`]);
    /// [`hybrid_abi::status::NOT_FOUND`] when there is none with that index.
    fn with_world(
        &mut self,
        world: u32,
        f: &mut dyn FnMut(&mut dyn crate::api::World) -> Status,
    ) -> Status;

    /// Save a loaded generation, optionally waiting for its writes.
    fn save_now(&mut self, _world: hybrid_abi::WorldHandle, _flush: bool) -> Result<(), Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Remove an idle extra generation, optionally after a confirmed save.
    fn unload_now(&mut self, _world: hybrid_abi::WorldHandle, _save: bool) -> Result<(), Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Fire a mode change before borrowing the player's world for the write.
    fn change_mode(
        &mut self,
        _player: u128,
        _value: &hybrid_abi::Value,
    ) -> Option<Result<(), Status>> {
        None
    }

    /// Transfer a player between two lent worlds before returning.
    fn move_player_now(&mut self, _player: u128, _to: &hybrid_abi::Location) -> Result<(), Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Transfer an entity and what rides it between two lent worlds before returning; `flags`
    /// are [`hybrid_abi::entities::teleport_flag`] bits.
    fn move_entity_now(
        &mut self,
        _entity: u128,
        _to: &hybrid_abi::Location,
        _flags: u32,
    ) -> Result<(), Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Confirm the records of all online sessions.
    fn save_players_now(&mut self) -> Result<(), Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Places a player a plugin made without a client (`hybrid.fakeplayers`): online and in
    /// its world when this returns.
    fn place_fake(&mut self, _player: &FakePlayer) -> Result<(), Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Lets a player [`GlobalWorlds::place_fake`] placed quit at once.
    fn remove_fake(&mut self, _player: u128) -> Result<(), Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Takes the oldest packet kept for a player [`GlobalWorlds::place_fake`] placed (the
    /// motion of its own entity); `None` when none is left.
    fn take_fake_packet(&mut self, _player: u128) -> Result<Option<Vec<u8>>, Status> {
        Err(hybrid_abi::status::UNSUPPORTED)
    }

    /// Opens an extra world now, created from `creator` when its folder holds none and
    /// `create`, and lends it as well; its world index (`world_open`). Its
    /// [`hybrid_abi::events::event::WORLD_LOAD`] follows in the next global phase.
    fn open_world(&mut self, creator: &WorldCreator<'_>, create: bool) -> Result<u32, Status>;

    /// The index of the loaded world that holds an entity (after [`GlobalWorlds::lend`]).
    fn entity_world(&mut self, entity: u128) -> Option<u32>;

    /// Whether an entity left its world and waits to be placed in another loaded one (after
    /// [`GlobalWorlds::lend`]): no world holds it, but it is not gone.
    fn travelling(&mut self, _entity: u128) -> bool {
        false
    }

    /// Runs `f` while this thread holds the worlds lent to it: the waits inside `f` lend them
    /// to the threads that wait for them ([`Handover::hold`]).
    fn hold(&mut self, f: &mut dyn FnMut()) {
        f();
    }

    /// Runs `f`, a callback of the global owner at a safe point (a scheduled task, a plugin's
    /// enable or disable), with the worlds lent to this thread open: while the plugin runs its
    /// own code outside host calls, a thread that waits for one of them takes it for its call
    /// ([`hybrid_handover::Slot::open`]).
    fn open(&mut self, f: &mut dyn FnMut()) {
        f();
    }
}
