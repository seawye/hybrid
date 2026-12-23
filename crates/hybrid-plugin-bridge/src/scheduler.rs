//! `hybrid.scheduler` for plugins: the owner of an entity.

use hybrid_abi::{BlockPos, Owner, Uuid, WorldHandle, owner};
use hybrid_plugin_host::api::{Caller, Error, Result, SchedulerGlobal};

use super::Services;

impl SchedulerGlobal for Services {
    /// The entity owner of `entity`: its world is known for online players; for other entities
    /// it names none, and the scheduler finds them when their task is due (the server keeps no
    /// index of every entity across worlds).
    fn of_entity(&self, _caller: &Caller<'_>, entity: Uuid) -> Result<Owner> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        let world = global
            .parts()
            .roster
            .players
            .world_of(crate::player_list::Uuid(entity.to_u128()))
            .and_then(|w| super::owners::handle_of(&*global, u32::from(w.0)))
            .unwrap_or(WorldHandle::NONE);
        Ok(Owner {
            kind: owner::ENTITY,
            world,
            pos: BlockPos { x: 0, y: 0, z: 0 },
            entity,
        })
    }
}
