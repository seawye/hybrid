//! [`Ctx`]: the context of one callback, and the owners that run callbacks.

use std::marker::PhantomData;

use hybrid_abi::{self as abi, BlockPos, Uuid, WorldHandle, owner};

use crate::error::Result;
use crate::raw;

/// The context of one callback: what its owner may touch. Valid only during the callback.
///
/// World state (blocks, entities, players' inventories) is reached through it and only on the
/// owner of that state: [`Ctx::entity`], [`Ctx::player`], [`Ctx::world`]. A call on state of
/// another owner fails with [`ErrorCode::WrongOwner`](crate::ErrorCode::WrongOwner); schedule
/// a task on its owner instead ([`crate::scheduler::run_on`]).
#[derive(Debug)]
pub struct Ctx<'a> {
    raw: abi::Ctx,
    _call: PhantomData<&'a mut ()>,
}

impl Ctx<'_> {
    /// The context the host passed.
    pub(crate) fn new(raw: abi::Ctx) -> Self {
        Ctx {
            raw,
            _call: PhantomData,
        }
    }

    /// The context as the ABI passes it.
    pub fn raw(&self) -> abi::Ctx {
        self.raw
    }

    /// The owner this callback runs on.
    pub fn owner(&self) -> Result<Owner> {
        raw::scheduler::current(self).map(Owner::from_raw)
    }

    /// An entity (players too) on this owner.
    pub fn entity(&self, entity: Uuid) -> crate::entity::EntityMut<'_> {
        crate::entity::EntityMut::new(self, entity)
    }

    /// A player on this owner.
    pub fn player(&self, player: Uuid) -> crate::player::PlayerMut<'_> {
        crate::player::PlayerMut::new(self, player)
    }

    /// A world on this owner.
    pub fn world(&self, world: WorldHandle) -> crate::world::WorldMut<'_> {
        crate::world::WorldMut::new(self, world)
    }

    /// Fires a plugin event ([`crate::Load::event_kind`]) with its data to every handler;
    /// whether a handler cancelled it.
    pub fn fire(&self, kind: u32, data: &[u8]) -> Result<bool> {
        raw::events::fire(self, kind, data)
    }
}

/// Who runs a callback. Contracts name owners of subjects, never threads: today a world owns
/// its blocks and entities; regions of a world may own them later without a change here.
#[derive(Clone, Copy, Debug)]
pub enum Owner {
    /// Server-wide state (players list, scoreboards, config); owns no world.
    Global,
    /// Every world while no world ticks (stop-the-world, measured and logged). Only for what
    /// needs it, such as hosting another plugin API.
    Exclusive,
    /// One world.
    World(WorldHandle),
    /// The owner of a block of a world (its world today).
    Region(WorldHandle, BlockPos),
    /// The owner of an entity (a player, mob, display, item ...), wherever it goes. A task on it
    /// is dropped without running when no loaded world has the entity once it is due (removed,
    /// unloaded, a player offline).
    Entity(Uuid),
    /// A background thread: nothing of the game.
    Background,
}

impl Owner {
    /// The owner of an entity.
    pub fn of_entity(entity: Uuid) -> Owner {
        Owner::Entity(entity)
    }

    /// The owner of a block.
    pub fn of_block(world: WorldHandle, pos: BlockPos) -> Owner {
        Owner::Region(world, pos)
    }

    /// The owner as the ABI passes it.
    pub fn to_raw(self) -> abi::Owner {
        let mut raw = abi::Owner {
            kind: owner::GLOBAL,
            world: WorldHandle::NONE,
            pos: BlockPos { x: 0, y: 0, z: 0 },
            entity: Uuid::from_u128(0),
        };
        match self {
            Owner::Global => {}
            Owner::Exclusive => raw.kind = owner::EXCLUSIVE,
            Owner::World(world) => {
                raw.kind = owner::WORLD;
                raw.world = world;
            }
            Owner::Region(world, pos) => {
                raw.kind = owner::REGION;
                raw.world = world;
                raw.pos = pos;
            }
            Owner::Entity(entity) => {
                raw.kind = owner::ENTITY;
                raw.entity = entity;
            }
            Owner::Background => raw.kind = owner::BACKGROUND,
        }
        raw
    }

    /// The owner of an ABI record.
    pub fn from_raw(raw: abi::Owner) -> Owner {
        match raw.kind {
            owner::EXCLUSIVE => Owner::Exclusive,
            owner::WORLD => Owner::World(raw.world),
            owner::REGION => Owner::Region(raw.world, raw.pos),
            owner::ENTITY => Owner::Entity(raw.entity),
            owner::BACKGROUND => Owner::Background,
            _ => Owner::Global,
        }
    }
}
