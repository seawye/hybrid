//! Which world owns what, for the owner checks of the plugin ABI.

use hybrid_abi::WorldHandle;
use hybrid_plugin_host::api::{Owned, Subject};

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
    fn region_filter(
        &self,
        anchor: hybrid_abi::BlockPos,
    ) -> Option<hybrid_plugin_host::api::RegionFilter> {
        let regions = self.0.region_partition()?;
        let chunk =
            |pos: hybrid_abi::BlockPos| hybrid_base::BlockPos::new(pos.x, pos.y, pos.z).chunk();
        let target = regions.owner(chunk(anchor));
        Some(Box::new(move |pos| {
            target.is_some() && regions.owner(chunk(pos)) == target
        }))
    }

    fn entity_position(&self, id: hybrid_abi::Uuid) -> Option<hybrid_abi::BlockPos> {
        let store = &self.0.entities().store;
        let pos = hybrid_base::block_pos_of(store.get(store.by_uuid(id.to_u128())?)?.pos());
        Some(hybrid_abi::BlockPos {
            x: pos.x,
            y: pos.y,
            z: pos.z,
        })
    }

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
}

impl ReadWorld for LevelView<'_> {
    fn lent_play(&self, player: u128) -> Option<&dyn LentPlay> {
        self.play
            .as_deref()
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
            .filter(|a| a.uuid == player)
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
