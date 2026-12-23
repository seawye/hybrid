//! The vehicle a player rides when it leaves and joins: saved and taken along with the player.

use hybrid_nbt::{Compound, Tag};
use hybrid_world::entity::{EntityFlags, EntityId};

use super::Level;
use crate::actions::{Game, RidingActions};

impl Level {
    /// `ServerPlayer.saveParentVehicle`: a riding player's `RootVehicle` (the vehicle it rides
    /// as `Attach`, the root vehicle with its passengers as `Entity`), when the root vehicle
    /// carries no other player.
    pub fn save_root_vehicle(&self, player: EntityId) -> Option<Compound> {
        let vehicle = self.entities.vehicle_of(player)?;
        let root = self.root_vehicle(vehicle);
        if self.player_passengers(root) != 1 {
            return None;
        }
        let entity = self.save_with_passengers(root)?;
        let mut out = Compound::with_capacity(2);
        out.insert(
            "Attach",
            Tag::uuid(self.entities.store.get(vehicle)?.uuid()),
        );
        out.insert("Entity", Tag::Compound(entity));
        Some(out)
    }

    /// `ServerPlayer.disconnect`: before the plugins see the player quit and before it is saved,
    /// its passengers get off, and it gets off another player.
    pub fn disconnect_riders(&mut self, player: EntityId) {
        if self.entities.riding_is_empty() {
            return;
        }
        self.with_lent_entities(|level, ents| {
            Game::eject_passengers_lent(ents, level, player);
            if (ents.vehicle_of(player)).is_some_and(|v| ents.player(v).is_some()) {
                Game::stop_riding_lent(ents, level, player);
            }
        });
    }

    /// `PlayerList.remove` of a riding player, after it was saved: it gets off; a root vehicle
    /// that carries no other player leaves the world with it, with all its passengers
    /// (`UNLOADED_WITH_PLAYER`), which get off too. What leaves is settled before the exit
    /// events: saved with the player, it may not stay.
    pub fn remove_root_vehicle(&mut self, player: EntityId) {
        if self.entities.riding_is_empty() {
            return;
        }
        let mut stack = Vec::new();
        if let Some(vehicle) = self.entities.vehicle_of(player) {
            let root = self.root_vehicle(vehicle);
            if self.player_passengers(root) == 1 {
                self.stack_without(player, root, &mut stack);
            }
        }
        self.with_lent_entities(|level, ents| {
            if !stack.is_empty() {
                Game::stop_riding_lent(ents, level, player);
                ents.unload_with_player(level, &stack);
            }
            // `player.unRide()`: again those whose exit was cancelled.
            Game::eject_passengers_lent(ents, level, player);
            Game::stop_riding_lent(ents, level, player);
            Game::remove_silently(ents, player);
        });
        for id in &stack {
            self.entity_nbt.remove(id);
        }
    }

    /// `getPassengersAndSelf` of `id`: what rides an entity before it. Without `player` and what
    /// rides it: that is not saved with it and stays.
    fn stack_without(&self, player: EntityId, id: EntityId, out: &mut Vec<EntityId>) {
        for &p in self.entities.passengers_of(id) {
            if p != player {
                self.stack_without(player, p, out);
            }
        }
        out.push(id);
    }

    /// `ServerPlayer.loadAndSpawnParentVehicle`: creates the saved root vehicle with its
    /// passengers and lets the player ride the one it rode; without it the vehicles are
    /// discarded again.
    pub fn spawn_root_vehicle(&mut self, player: EntityId, data: &Compound) {
        let Some(Tag::Compound(entity)) = data.get("Entity") else {
            return;
        };
        let attach = data.get_uuid("Attach");
        let mut loaded = Vec::new();
        let result = self.load_with_passengers(entity.clone(), &mut loaded, false, false);
        // `addWithUUID`: a vehicle that is in the world already is not added again.
        self.discard_duplicate_uuids(&loaded);
        let target = match result {
            Some(Some(_)) => loaded.iter().copied().find(|&id| {
                self.entities
                    .store
                    .get(id)
                    .is_some_and(|e| Some(e.uuid()) == attach)
            }),
            _ => None,
        };
        let Some(vehicle) = target else {
            log::warn!("Couldn't reattach entity to player");
            self.discard_loaded(&loaded);
            return;
        };
        let first = self.entities.player_goes_first(vehicle);
        self.entities.add_passenger(player, vehicle, first);
        if let Some(mut e) = self.entities.store.get_mut(player) {
            e.set_flags(EntityFlags::PASSENGER, true);
        }
        if let Some(p) = self.entities.player_mut(player) {
            p.connection.movement.passenger = true;
        }
    }
}
