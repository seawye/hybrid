//! What one world sees of the players in the other worlds.

use std::sync::Arc;

use crate::player_list::Uuid;
use crate::world::WorldId;

/// The players one world finds in the other worlds (`getPlayerInAnyDimension`): their
/// presence as published before the world's current tick.
pub(crate) struct WorldElsewhere {
    global: std::sync::Weak<crate::global::Global>,
    world: WorldId,
    tick: std::sync::atomic::AtomicU64,
}

impl WorldElsewhere {
    /// For the world `world`.
    pub(crate) fn new(global: &Arc<crate::global::Global>, world: WorldId) -> WorldElsewhere {
        WorldElsewhere {
            global: Arc::downgrade(global),
            world,
            tick: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

impl hybrid_game::presence::PlayersElsewhere for WorldElsewhere {
    fn find(&self, uuid: u128) -> Option<hybrid_game::presence::RemotePlayer> {
        let global = self.global.upgrade()?;
        let (world, presence) = global.roster.players.presence(Uuid(uuid))?;
        if world == self.world {
            return None;
        }
        presence.read(self.tick.load(std::sync::atomic::Ordering::Relaxed))
    }

    fn values(&self, uuid: u128) -> Option<(hybrid_game::presence::PlayerValues, bool)> {
        let global = self.global.upgrade()?;
        let (world, presence) = global.roster.players.presence(Uuid(uuid))?;
        // A player of this world reads live here; one on its way here is in no world yet.
        let transit = presence.in_transit();
        if world == self.world && !transit {
            return None;
        }
        presence
            .read_values(self.tick.load(std::sync::atomic::Ordering::Relaxed))
            .map(|values| (values, transit))
    }

    fn name(&self, uuid: u128) -> Option<String> {
        let global = self.global.upgrade()?;
        global.roster.players.with(Uuid(uuid), |p| p.name.clone())
    }

    fn set_tick(&self, tick: u64) {
        self.tick.store(tick, std::sync::atomic::Ordering::Relaxed);
    }
}
