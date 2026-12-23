//! Which world owns what, for the owner checks of the plugin ABI.

use std::hash::BuildHasher;

use hybrid_abi::WorldHandle;
use hybrid_plugin_host::api::write_behind::{Take, WriteBehind};
use hybrid_plugin_host::api::{BlocksRead, InventoriesRead, Owned, Subject, WorldRead};

use super::{LevelView, PluginWorld, ReadWorld, goals};
use crate::PluginFrame;
use hybrid_game::entities::Entities;
use hybrid_game::hooks::LentPlay;
use hybrid_game::level::Level;

/// Whether a world (its handle, its entities) owns `subject`: today a world owns its blocks
/// and entities; a handle of an earlier load of the world is not its own.
fn owns(world: &impl ReadWorld, handle: WorldHandle, subject: &Subject) -> bool {
    match *subject {
        Subject::World(h) | Subject::Block(h, _) => {
            h.index == handle.index && h.generation == handle.generation
        }
        Subject::Entity(uuid) => world
            .entities()
            .is_ok_and(|e| e.store.by_uuid(uuid.to_u128()).is_some()),
        Subject::Any => true,
    }
}

/// The stamp of what a taking write takes, as `w` has it now: the entity's id with its
/// generation, the contents of the slots, the block's state. `None` when `w` cannot read it.
fn stamp<W: ReadWorld + WorldRead + ?Sized>(
    w: &W,
    stacks: &crate::Stacks,
    take: &Take,
) -> Option<u64> {
    let hash = hybrid_base::hash::FxBuildHasher;
    match take {
        Take::Entity(uuid) => {
            let id = w.entities().ok()?.store.by_uuid(uuid.to_u128())?;
            Some(hash.hash_one(id))
        }
        Take::Block(world, pos) => BlocksRead::get(w, *world, *pos).ok().map(u64::from),
        Take::Slot(holder, name) => {
            let handle = InventoriesRead::slot(w, *holder, name).ok()?;
            stack_stamp(stacks, &[handle])
        }
        Take::Slots(holder, first, count) => {
            let mut handles = vec![hybrid_abi::item_stack::EMPTY; usize::try_from(*count).ok()?];
            InventoriesRead::slots(w, holder, *first, &mut handles).ok()?;
            stack_stamp(stacks, &handles)
        }
    }
}

/// The stamp of the stacks of `handles`, which it releases.
fn stack_stamp(stacks: &crate::Stacks, handles: &[hybrid_abi::ItemStack]) -> Option<u64> {
    let mut stamp = Some(0u64);
    for &handle in handles {
        let one = held_stack_stamp(stacks, handle);
        stamp = stamp.zip(one).map(|(a, b)| a.rotate_left(5) ^ b);
        let _ = stacks.release(handle);
    }
    stamp
}

/// The stamp of the stack of `handle`, which stays held: one slot's stamp ([`stack_stamp`]).
fn held_stack_stamp(stacks: &crate::Stacks, handle: hybrid_abi::ItemStack) -> Option<u64> {
    stacks
        .with(handle, |s| hybrid_base::hash::FxBuildHasher.hash_one(&*s))
        .ok()
}

/// The current handle of the world with index `index`; `None` for no such world.
pub(super) fn handle_of(global: &dyn PluginFrame, index: u32) -> Option<WorldHandle> {
    let id = hybrid_server_state::WorldId(u16::try_from(index).ok()?);
    Some(WorldHandle {
        index,
        generation: global.parts().world.dimensions.generation(id)?,
    })
}

/// The world of a handle when it is current (its world was not unloaded since).
pub(super) fn world_of(
    global: &dyn PluginFrame,
    handle: WorldHandle,
) -> Option<hybrid_server_state::WorldId> {
    let id = hybrid_server_state::WorldId(u16::try_from(handle.index).ok()?);
    (global.parts().world.dimensions.generation(id)? == handle.generation).then_some(id)
}

impl Owned for PluginWorld<'_> {
    fn handle(&self) -> WorldHandle {
        handle_of(self.1, self.world_id()).unwrap_or(WorldHandle {
            index: self.world_id(),
            generation: 0,
        })
    }

    fn owns(&self, subject: &Subject) -> bool {
        owns(self, self.handle(), subject)
    }

    fn last_tick(
        &self,
        subject: &Subject,
        visitor: &mut dyn FnMut(&mut dyn hybrid_plugin_host::api::World),
    ) {
        crate::last_tick::visit(self.0.entities(), subject, visitor);
    }

    fn stamp(&self, take: &Take) -> Option<u64> {
        stamp(self, &self.1.plugin().item_stacks, take)
    }

    fn stack_stamp(&self, stack: hybrid_abi::ItemStack) -> Option<u64> {
        held_stack_stamp(&self.1.plugin().item_stacks, stack)
    }

    fn strike_lightning_as(
        &mut self,
        pos: hybrid_abi::Vec3,
        flags: u32,
        uuid: hybrid_abi::Uuid,
    ) -> hybrid_plugin_host::api::Result<hybrid_abi::Uuid> {
        crate::worlds::strike_lightning(self.0.level_mut(), pos, flags, Some(uuid.to_u128()))
    }
}

impl ReadWorld for LevelView<'_> {
    fn held(&self, entity: u128) -> Option<&hybrid_game::hooks::HeldEntity> {
        self.world.held.filter(|h| h.uuid == entity)
    }

    fn lent_play(&self, player: u128) -> Option<&dyn LentPlay> {
        self.play()
            .filter(|p| p.world().player.is_some_and(|(id, _)| id == player))
    }

    fn world_id(&self) -> u32 {
        self.id
    }

    fn lent_attributes(&self, player: u128) -> Option<hybrid_game::hooks::LentAttributes<'_>> {
        self.play
            .as_ref()
            .map_or(self.world, |p| p.world())
            .attributes
            .or_else(|| {
                // The acting player's, where its level has them.
                let entities = ReadWorld::entities(self).ok()?;
                hybrid_game::hooks::HookWorld::entities(entities).attributes
            })
            .filter(|a| a.uuid == player)
    }

    fn lent_inventory(&self, player: u128) -> Option<&hybrid_game::inventory::PlayerInventory> {
        self.player_inventory(player)
    }

    fn entities(&self) -> Result<&Entities, i32> {
        let world = self
            .tick
            .as_deref()
            .map_or(self.world, goals::MobTick::world);
        self.damage
            .as_ref()
            .and_then(|d| d.read().entities)
            .or(self.lent_entities.as_deref())
            .or(world.entities)
            .or(world.level.map(|l| &*l.entities))
            .or(self.lent_level().map(|l| &*l.entities))
            .ok_or(hybrid_abi::status::WRONG_OWNER)
    }

    fn level(&self) -> Result<&Level, i32> {
        let world = self
            .tick
            .as_deref()
            .map_or(self.world, goals::MobTick::world);
        world
            .level
            .or(self.lent_level())
            .ok_or(hybrid_abi::status::WRONG_OWNER)
    }
}

impl Owned for LevelView<'_> {
    fn handle(&self) -> WorldHandle {
        WorldHandle {
            index: self.world_id(),
            generation: self.generation,
        }
    }

    fn missing_write(&self) -> hybrid_plugin_host::api::Error {
        // A read-only view: writes it does not answer belong to the world's own turn.
        hybrid_plugin_host::api::Error::wrong_owner()
    }

    fn owns(&self, subject: &Subject) -> bool {
        // The acting player lent with its inventory (an event without its level) is its own.
        matches!(*subject, Subject::Entity(uuid) if self.player_inventory(uuid.to_u128()).is_some())
            || owns(self, self.handle(), subject)
    }

    fn owns_inventory_only(&self, subject: &Subject) -> bool {
        // A player between worlds whose landing lends its inventory: these entities do not
        // have it.
        matches!(*subject, Subject::Entity(uuid) if self.player_inventory(uuid.to_u128()).is_some())
            && self.entities().is_ok()
            && !owns(self, self.handle(), subject)
    }

    fn write_behind(&self) -> Option<&WriteBehind> {
        // Only a view of the world's own step: one that reads its entities.
        self.behind.filter(|_| self.entities().is_ok())
    }

    fn stamp(&self, take: &Take) -> Option<u64> {
        stamp(self, self.stacks, take)
    }

    fn stack_stamp(&self, stack: hybrid_abi::ItemStack) -> Option<u64> {
        held_stack_stamp(self.stacks, stack)
    }

    fn dispenses(&self, state: hybrid_abi::BlockState) -> Option<bool> {
        use hybrid_data::block::ids;
        let block = crate::blocks::plugin_state(state)?.block();
        Some(block == ids::DISPENSER || block == ids::DROPPER)
    }

    fn destroyed(&self, state: hybrid_abi::BlockState) -> Option<hybrid_abi::BlockState> {
        let state = crate::blocks::plugin_state(state)?;
        Some(u32::from(state.fluid_state().block_state().0))
    }

    fn new_uuid(&self) -> Option<hybrid_abi::Uuid> {
        let seeds = crate::seeds_of(self);
        Some(hybrid_abi::Uuid::from_u128(hybrid_game::seeds::new_uuid(
            &seeds,
        )))
    }

    fn last_tick(
        &self,
        subject: &Subject,
        visitor: &mut dyn FnMut(&mut dyn hybrid_plugin_host::api::World),
    ) {
        if let Ok(entities) = self.entities() {
            crate::last_tick::visit(entities, subject, visitor);
        }
    }
}

impl hybrid_plugin_host::api::WorldHandles for super::Services {
    fn current_handle(&self, index: u32) -> Option<WorldHandle> {
        handle_of(&*self.frame.upgrade()?, index)
    }
}
