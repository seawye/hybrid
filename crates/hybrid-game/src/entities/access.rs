//! Access to the data of [`Entities`]: kind data by id, sweeps over a kind, riding and
//! leashes, and lending the players' data out.

use hybrid_base::hash::FxHashMap;
use hybrid_data::entity::ids;
use hybrid_world::entity::{Dense, EntityId, EntityStore, NewEntity};

use super::{Entities, KindData, KnotData, PrimedTntData, is_mob_kind};
use crate::experience_orb::ExperienceOrbData;
use crate::item_entity::ItemData;
use crate::mob::boss::special::SpecialData;
use crate::state::MobData;
use crate::state::PlayerData;

/// [`Entities::split_kinds`] with the world's indexes besides.
#[derive(Debug)]
pub struct SplitWorld<'a> {
    /// The store.
    pub store: &'a mut EntityStore,
    /// The kind data and side state.
    pub kinds: &'a mut KindData,
    /// [`Entities::players_by_uuid`].
    pub players_by_uuid: &'a mut FxHashMap<u128, EntityId>,
    /// [`Entities::by_network_id`].
    pub by_network_id: &'a mut FxHashMap<i32, EntityId>,
    /// [`Entities::poi`].
    pub poi: &'a mut crate::poi::PoiManager,
    /// [`Entities::raids`].
    pub raids: &'a mut crate::raid::Raids,
}

pub use crate::state::entities::access::Riding;

impl Riding {
    /// The vehicle `id` rides.
    pub fn vehicle_of(&self, id: EntityId) -> Option<EntityId> {
        self.vehicle.get(&id).copied()
    }

    /// The passengers of `id` in order (the first one controls).
    pub fn passengers_of(&self, id: EntityId) -> &[EntityId] {
        self.passengers.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Whether anything rides anything.
    pub fn is_empty(&self) -> bool {
        self.vehicle.is_empty()
    }
}

/// A player's data out of its level ([`Entities::take_player`]).
#[derive(Debug)]
pub struct TakenPlayer {
    /// The data.
    pub data: PlayerData,
    id: EntityId,
    row: u32,
    moved: Option<EntityId>,
}

impl Entities {
    /// The kind data and side state of all entities.
    #[inline]
    pub fn kinds(&self) -> &KindData {
        &self.kinds
    }

    /// The kind data and side state, if `id` is a live entity.
    #[inline]
    pub fn kinds_of(&self, id: EntityId) -> Option<&KindData> {
        self.store.contains(id).then_some(&self.kinds)
    }

    /// The kind data and side state, mutably, if `id` is a live entity.
    #[inline]
    pub fn kinds_of_mut(&mut self, id: EntityId) -> Option<&mut KindData> {
        self.store.contains(id).then_some(&mut self.kinds)
    }

    /// Adds an entity (`store.spawn`) with its kind data: `kind_row` pushes the data into its
    /// kind store and returns the row.
    #[inline]
    pub fn spawn_with(
        &mut self,
        new: NewEntity,
        kind_row: impl FnOnce(&mut KindData, EntityId) -> u32,
    ) -> EntityId {
        let kinds = &mut self.kinds;
        let id = self.store.spawn(new, |id| kind_row(kinds, id));
        self.entered(id);
        id
    }

    /// The row of player `id` in the player store ([`Entities::lend_players`]), which is also
    /// its index in [`Entities::all_players`] order; `None` for other entities.
    #[inline]
    pub fn player_row(&self, id: EntityId) -> Option<u32> {
        let loc = self.store.loc(id)?;
        (loc.kind == ids::PLAYER).then_some(loc.kind_row)
    }

    /// The player at `row` of the player store ([`Entities::player_row`]).
    pub fn player_at_row(&self, row: u32) -> Option<&PlayerData> {
        self.kinds.players.get(row)
    }

    /// The player at `row` of the player store, mutably.
    #[inline]
    pub fn player_at_row_mut(&mut self, row: u32) -> Option<&mut PlayerData> {
        self.kinds.players.get_mut(row)
    }

    /// Takes the player store out, to change some of it while the rest of the world is lent
    /// elsewhere; give it back with [`Entities::restore_players`].
    pub fn lend_players(&mut self) -> Dense<PlayerData> {
        std::mem::take(&mut self.kinds.players)
    }

    /// Puts the player store taken by [`Entities::lend_players`] back.
    pub fn restore_players(&mut self, players: Dense<PlayerData>) {
        self.kinds.players = players;
    }

    /// Takes the data of the player `id` out, to act with it while the other players stay in
    /// the level; give it back with [`Entities::return_player`]. Players taken one inside the
    /// other go back in the opposite order. `None` when its data is not here.
    pub fn take_player(&mut self, id: EntityId) -> Option<TakenPlayer> {
        let row = self.player_row(id)?;
        let (data, moved) = self.kinds.players.swap_remove(row)?;
        let last = u32::try_from(self.kinds.players.len()).unwrap_or(u32::MAX);
        if let Some(other) = moved {
            self.store.set_kind_row(other, row);
            self.store.set_kind_row(id, last);
        }
        Some(TakenPlayer {
            data,
            id,
            row,
            moved,
        })
    }

    /// Puts the data taken by [`Entities::take_player`] back, in the row order of before.
    pub fn return_player(&mut self, taken: TakenPlayer) {
        let TakenPlayer {
            data,
            id,
            row,
            moved,
        } = taken;
        self.kinds.players.restore_row(row, id, data);
        if let Some(other) = moved {
            let last = u32::try_from(self.kinds.players.len()).unwrap_or(u32::MAX);
            self.store.set_kind_row(other, last.saturating_sub(1));
            self.store.set_kind_row(id, row);
        }
    }

    /// The leash knot data of an entity.
    #[inline]
    pub fn knot(&self, id: EntityId) -> Option<&KnotData> {
        let loc = self.store.loc(id)?;
        if loc.kind != ids::LEASH_KNOT {
            return None;
        }
        self.kinds.knots.get(loc.kind_row)
    }

    /// The leash knot data of an entity, mutably.
    #[inline]
    pub fn knot_mut(&mut self, id: EntityId) -> Option<&mut KnotData> {
        let loc = self.store.loc(id)?;
        if loc.kind != ids::LEASH_KNOT {
            return None;
        }
        let row = loc.kind_row;
        self.kinds.knots.get_mut(row)
    }

    /// The store and the kind data, borrowed apart (an entity and its kind data at once, or
    /// sweeps over a kind store that read the core columns too).
    #[inline]
    pub fn split_kinds(&mut self) -> (&mut EntityStore, &mut KindData) {
        (&mut self.store, &mut self.kinds)
    }

    /// A player entity and its player data at once; `None` for other entities.
    #[inline]
    pub fn player_entity_mut(
        &mut self,
        id: EntityId,
    ) -> Option<(hybrid_world::entity::EntityMut<'_>, &mut PlayerData)> {
        let entity = self.store.get_mut(id)?;
        if entity.as_ref().kind() != ids::PLAYER {
            return None;
        }
        let row = entity.as_ref().kind_row();
        Some((entity, self.kinds.players.get_mut(row)?))
    }

    /// A mob and its mob data at once; `None` for other entities.
    #[inline]
    pub fn mob_entity_mut(
        &mut self,
        id: EntityId,
    ) -> Option<(hybrid_world::entity::EntityMut<'_>, &mut MobData)> {
        let entity = self.store.get_mut(id)?;
        if !is_mob_kind(entity.as_ref().kind()) {
            return None;
        }
        let row = entity.as_ref().kind_row();
        Some((entity, self.kinds.mobs.get_mut(row)?))
    }

    /// [`Entities::split_kinds`] with the world's indexes besides; `None` if `id` is no live
    /// entity.
    #[inline]
    pub fn split_world(&mut self, id: EntityId) -> Option<SplitWorld<'_>> {
        if !self.store.contains(id) {
            return None;
        }
        Some(SplitWorld {
            store: &mut self.store,
            kinds: &mut self.kinds,
            players_by_uuid: &mut self.players_by_uuid,
            by_network_id: &mut self.by_network_id,
            poi: &mut self.poi,
            raids: &mut self.raids,
        })
    }

    /// Frees the spare capacity of the store and the kind stores (`release-when-empty`).
    pub fn shrink_to_fit(&mut self) {
        self.store.shrink_to_fit();
        let k = &mut self.kinds;
        k.mobs.shrink_to_fit();
        k.items.shrink_to_fit();
        k.players.shrink_to_fit();
        k.falling_blocks.shrink_to_fit();
        k.arrows.shrink_to_fit();
        k.primed_tnts.shrink_to_fit();
        k.stuck_arrows.shrink_to_fit();
        self.by_network_id.shrink_to_fit();
        self.seen_by.release_memory();
    }

    /// The specials (end crystals, eyes of ender, …) with their data.
    pub fn all_specials(&self) -> impl Iterator<Item = (EntityId, &SpecialData)> {
        self.kinds.specials.iter()
    }

    /// The missiles with their data.
    pub fn all_missiles(
        &self,
    ) -> impl Iterator<Item = (EntityId, &crate::mob::missile::MissileData)> {
        self.kinds.missiles.iter()
    }

    /// The players of the world with their data, in the order of the player store.
    pub fn all_players(&self) -> impl Iterator<Item = (EntityId, &PlayerData)> {
        self.kinds.players.iter()
    }

    /// The players of the world with their data, mutably.
    pub fn all_players_mut(&mut self) -> impl Iterator<Item = (EntityId, &mut PlayerData)> {
        self.kinds.players.iter_mut()
    }

    /// Number of players of the world.
    pub fn player_count(&self) -> usize {
        self.kinds.players.len()
    }

    /// Whether the world has no players.
    pub fn no_players(&self) -> bool {
        self.player_count() == 0
    }

    /// The item entities with their data.
    pub fn all_items(&self) -> impl Iterator<Item = (EntityId, &ItemData)> {
        self.kinds.items.iter()
    }

    /// Number of item entities.
    pub fn item_count(&self) -> usize {
        self.kinds.items.len()
    }

    /// The mobs with their data.
    pub fn all_mobs(&self) -> impl Iterator<Item = (EntityId, &MobData)> {
        self.kinds.mobs.iter()
    }

    /// The mobs that were given a path since they last had none or finished one
    /// ([`KindData::pathing`]), in no particular order ([`crate::mob::nav::block_shape_changed`]
    /// sorts what it takes).
    pub fn pathing_mobs(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.kinds.pathing.iter().copied()
    }

    /// Notes that the mob `id` was given a path ([`Self::pathing_mobs`]).
    pub(crate) fn note_pathing(&mut self, id: EntityId) {
        if self.store.contains(id) {
            self.kinds.pathing.insert(id);
        }
    }

    /// Notes that the brain of `mob` remembers the item entity `item`
    /// ([`KindData::wanted_items`]).
    pub(crate) fn note_wanted_item(&mut self, item: EntityId, mob: EntityId) {
        let mobs = self.kinds.wanted_items.entry(item).or_default();
        if !mobs.contains(&mob) {
            mobs.push(mob);
        }
    }

    /// The brains that remember the item entity `item` keep its position now that it leaves.
    pub(super) fn wanted_item_leaves(&mut self, item: EntityId) {
        if self.kinds.wanted_items.is_empty() {
            return;
        }
        let Some(mobs) = self.kinds.wanted_items.remove(&item) else {
            return;
        };
        let Some(pos) = self.store.get(item).map(|e| e.pos()) else {
            return;
        };
        for mob in mobs {
            if let Some(brain) = self.mob_mut(mob).and_then(|m| m.brain.as_deref_mut()) {
                brain.item_left(item, pos);
            }
        }
    }

    /// Forgets mobs of [`Self::pathing_mobs`] that are gone or have no path any more.
    pub(crate) fn forget_pathing(&mut self, ids: &[EntityId]) {
        for id in ids {
            self.kinds.pathing.remove(id);
        }
    }

    /// The mobs with their data, mutably.
    pub fn all_mobs_mut(&mut self) -> impl Iterator<Item = (EntityId, &mut MobData)> {
        self.kinds.mobs.iter_mut()
    }

    /// The experience orbs with their data.
    pub fn all_orbs(&self) -> impl Iterator<Item = (EntityId, &ExperienceOrbData)> {
        self.kinds.experience_orbs.iter()
    }

    /// The leash knots with their data.
    pub fn all_knots(&self) -> impl Iterator<Item = (EntityId, &KnotData)> {
        self.kinds.knots.iter()
    }

    /// The leash knots with their data, mutably.
    pub fn all_knots_mut(&mut self) -> impl Iterator<Item = (EntityId, &mut KnotData)> {
        self.kinds.knots.iter_mut()
    }

    /// Number of leash knots.
    pub fn knot_count(&self) -> usize {
        self.kinds.knots.len()
    }

    /// The primed TNT with their data.
    pub fn all_tnts(&self) -> impl Iterator<Item = (EntityId, &PrimedTntData)> {
        self.kinds.primed_tnts.iter()
    }

    /// `mainSupportingBlockPos` of a mob or player on the ground.
    pub(crate) fn supporting(&self, id: EntityId) -> Option<hybrid_base::BlockPos> {
        self.store.get(id).filter(|e| {
            e.flags()
                .contains(hybrid_world::entity::EntityFlags::ON_GROUND)
        })?;
        self.player(id).map_or_else(
            || self.mob(id).and_then(|m| m.supporting),
            |p| p.survival.supporting.pos,
        )
    }

    /// The vehicle `id` rides (`getVehicle`).
    #[inline]
    pub fn vehicle_of(&self, id: EntityId) -> Option<EntityId> {
        if self.riding.is_empty() {
            return None;
        }
        self.riding.vehicle_of(id)
    }

    /// The passengers of `id` in order (the first one controls).
    #[inline]
    pub fn passengers_of(&self, id: EntityId) -> &[EntityId] {
        if self.riding.passengers.is_empty() {
            return &[];
        }
        self.riding.passengers_of(id)
    }

    /// Whether nothing rides anything.
    #[inline]
    pub fn riding_is_empty(&self) -> bool {
        self.riding.is_empty()
    }

    /// Adds `passenger` to `vehicle` (`addPassenger`), in front with `first` (a player while
    /// the first passenger is no player, see [`Entities::player_goes_first`]).
    pub fn add_passenger(&mut self, passenger: EntityId, vehicle: EntityId, first: bool) {
        // The passenger moves from its own record into its new root vehicle's.
        self.cut_mark_record(passenger);
        self.cut_mark_record(vehicle);
        self.riding.vehicle.insert(passenger, vehicle);
        let list = self.riding.passengers.entry(vehicle).or_default();
        if first {
            list.insert(0, passenger);
        } else {
            list.push(passenger);
        }
    }

    /// `addPassenger` puts a player in front unless the first passenger is a player already.
    pub fn player_goes_first(&self, vehicle: EntityId) -> bool {
        self.passengers_of(vehicle)
            .first()
            .is_none_or(|&p| self.store.loc(p).is_none_or(|l| l.kind != ids::PLAYER))
    }

    /// Removes `passenger` from its vehicle (`removeVehicle`); returns the vehicle.
    pub fn remove_passenger(&mut self, passenger: EntityId) -> Option<EntityId> {
        // The passenger moves from its root vehicle's record into its own.
        self.vehicle_of(passenger)?;
        self.cut_mark_record(passenger);
        let vehicle = self.riding.vehicle.remove(&passenger)?;
        let passengers = &mut self.riding.passengers;
        if let Some(list) = passengers.get_mut(&vehicle) {
            list.retain(|&p| p != passenger);
            if list.is_empty() {
                passengers.remove(&vehicle);
            }
        }
        self.cut_mark_record(passenger);
        Some(vehicle)
    }

    /// The vehicles that have passengers, sorted (never in the map's order, which depends on
    /// its history).
    pub fn vehicles(&self) -> Vec<EntityId> {
        let mut vehicles: Vec<EntityId> = self.riding.passengers.keys().copied().collect();
        vehicles.sort_unstable();
        vehicles
    }

    /// What holds `id` on a leash (`getLeashHolder`).
    #[inline]
    pub fn leash_holder(&self, id: EntityId) -> Option<EntityId> {
        if self.leashes.is_empty() {
            return None;
        }
        self.leashes.get(&id).copied()
    }

    /// Whether `id` is leashed.
    #[inline]
    pub fn is_leashed(&self, id: EntityId) -> bool {
        self.leash_holder(id).is_some()
    }

    /// Leashes `id` to `holder` (`setLeashedTo`'s link).
    pub fn set_leash(&mut self, id: EntityId, holder: EntityId) {
        self.leashes.insert(id, holder);
    }

    /// Drops the leash link of `id`; returns the holder.
    pub fn remove_leash(&mut self, id: EntityId) -> Option<EntityId> {
        self.leashes.remove(&id)
    }

    /// Whether any entity is leashed.
    #[inline]
    pub fn any_leashes(&self) -> bool {
        !self.leashes.is_empty()
    }

    /// The leashed entities and their holders, sorted by the leashed entity (never in the
    /// map's order, which depends on its history).
    pub fn all_leashes(&self) -> impl Iterator<Item = (EntityId, EntityId)> + '_ {
        let mut leashes: Vec<(EntityId, EntityId)> =
            self.leashes.iter().map(|(&l, &h)| (l, h)).collect();
        leashes.sort_unstable();
        leashes.into_iter()
    }
}
