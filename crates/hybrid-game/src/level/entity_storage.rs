//! Entities stored with their chunk (Vanilla's `entities/` records and
//! `PersistentEntitySectionManager`).
//!
//! - When a chunk becomes live its stored entities are created in stored order by the next
//!   tick's entity manager (Vanilla deserializes them on the server's task queue between
//!   ticks; a chunk loaded synchronously during a tick waits for the tick after it); kinds the
//!   game does not model yet stay parked as stored data and are written back unchanged.
//! - Before a chunk unloads and when the world saves, the live entities of the chunk are written
//!   back section by section from the bottom (`getExistingSectionsInChunk`), each in section
//!   order; after the unload they are removed.
//! - An entity ticks only while its chunk is entity ticking (`Visibility.TICKING`): the chunk
//!   runtime reports the changes and the entity store keeps its tick order like Vanilla's
//!   `startTicking` and `stopTicking`.
//!
//! Stored fields the game does not model (custom names, tags, custom data, …) are kept from the
//! loaded data and written back.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{
    DecorationActions, EffectActions, Game, ItemEntityActions, MinecartActions, MobActions,
    MobMissile, MobNbt, MobProjectile, RaidActions, Spawn, VehicleActions,
};

use std::sync::Arc;

use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_nbt::{Budget, Compound, List, Tag};
use hybrid_world::chunks::Visibility;
use hybrid_world::entity::{EntityFlags, EntityId, NetworkIds, NewEntity, Rotation};

use super::Level;
use super::tiles::Fork;
use crate::state::entities::PERSISTENT_DATA;
use crate::state::entities::{FallingBlockData, PrimedTntData};
use crate::state::item_entity::ItemData;

/// A chunk's stored entity list and the entities whose records it holds.
pub(super) type EntityList = (Vec<Arc<[u8]>>, Vec<EntityId>);

impl Level {
    /// Applies the visibility changes of the chunk runtime
    /// (`PersistentEntitySectionManager.updateChunkStatus`): a chunk that becomes visible
    /// queues its stored entities for [`Level::tick_entity_manager`], one that becomes hidden
    /// writes them back and removes them; entity ticking chunks put their entities in the tick
    /// order.
    ///
    /// Vanilla reads the entities on its IO worker and deserializes them on the server's task
    /// queue, which runs between ticks: the next tick's entity manager adds them. The chunk
    /// system's work runs between ticks too, but a synchronous load before a tick's entity manager
    /// (in the tick or the tasks before it, [`VisibilityChange::in_tick`]) has its entities
    /// deserialized only after that tick, so the tick after it adds them.
    ///
    /// [`VisibilityChange::in_tick`]: hybrid_world::chunks::VisibilityChange::in_tick
    pub(super) fn apply_visibility(&mut self) {
        let mut changes = std::mem::take(&mut self.visibility_scratch);
        self.chunks.take_visibility_changes(&mut changes);
        for change in &changes {
            let pos = change.pos;
            let ticking = change.new == Visibility::Ticking;
            if change.new == Visibility::Hidden {
                // A pending load completes before the unload (`storeChunkSections` waits for
                // it), so stored entities are never overwritten. A later queued load of the
                // chunk finds it hidden and does nothing.
                if !self.chunks.entities_loaded(pos) {
                    self.load_entities(pos);
                }
                self.chunk_entities_event(pos, true);
                self.write_entities(pos);
                self.remove_entities(pos);
                self.chunks.set_entities_loaded(pos, false);
                self.write_poi(pos);
                self.entities.poi.unload_chunk(pos);
            }
            self.entities.store.set_chunk_ticking(pos.x, pos.z, ticking);
            if change.old == Visibility::Hidden {
                self.load_poi(pos);
                if change.in_tick {
                    self.entity_loads_next_tick.push(pos);
                } else {
                    self.pending_entity_loads.push(pos);
                }
            }
        }
        changes.clear();
        self.visibility_scratch = changes;
    }

    /// `PersistentEntitySectionManager.tick` at the end of the level tick
    /// (`processPendingLoads`): the chunks that became visible since the last tick's entity
    /// manager create their stored entities, except those of synchronous loads since the last
    /// tick ended, which wait for the next one ([`Level::apply_visibility`]); from then on
    /// their scheduled ticks run (`isPositionTickingWithEntitiesLoaded`). Then `ChunkMap.sendEntityChanges`' effect flags
    /// ([`crate::effect::living::update_dirty_flags`]).
    pub fn tick_entity_manager(&mut self) {
        self.process_entity_loads();
        std::mem::swap(
            &mut self.pending_entity_loads,
            &mut self.entity_loads_next_tick,
        );
        self.chunks.set_sync_loads_in_tick(false);
        Game::update_dirty_flags(&mut self.entities);
    }

    /// Completes every queued entity load at once, those of this tick too: a flushing save
    /// (`PersistentEntitySectionManager.saveAll`) or the settle of the chunk system without a
    /// game tick, where the server's task queue runs the deserialization right away.
    pub fn load_pending_entities(&mut self) {
        self.pending_entity_loads
            .append(&mut self.entity_loads_next_tick);
        self.process_entity_loads();
    }

    /// Creates the stored entities of the chunks in [`Level::pending_entity_loads`] that are
    /// still visible and not loaded. They load by x, then z: Vanilla creates them in the order
    /// their IO completes, which the parity recorder fixes to this order.
    fn process_entity_loads(&mut self) {
        let mut pending = std::mem::take(&mut self.pending_entity_loads);
        pending.sort_by_key(|c| (c.x, c.z));
        for &pos in &pending {
            if self.chunks.visibility(pos) != Visibility::Hidden
                && !self.chunks.entities_loaded(pos)
            {
                self.load_entities(pos);
                self.chunks.set_entities_loaded(pos, true);
                self.chunk_entities_event(pos, false);
            }
        }
        pending.clear();
        self.pending_entity_loads = pending;
    }

    /// `postLoadProtoChunk` of a chunk that became full: the entities generation added (kept
    /// in the chunk's stored tags as `entities`, like Vanilla's proto chunks) join its stored
    /// entities and load with them. Generated entities have no UUID yet and get one here.
    /// Chunks saved full with generation entities still in their tags (earlier builds) are
    /// healed the same way when they load.
    pub(super) fn take_generation_entities(&mut self, chunk: ChunkPos) {
        /// The root key of the list in network NBT: list tag, name length, name.
        const KEY: &[u8] = b"\x09\x00\x08entities";
        let Some(bytes) = self.chunks.chunk(chunk).and_then(|c| c.extra.clone()) else {
            return;
        };
        if !bytes.windows(KEY.len()).any(|w| w == KEY) {
            return;
        }
        let Ok(Some(Tag::Compound(mut tags))) =
            hybrid_nbt::read::read_network(&mut &bytes[..], &mut Budget::record(bytes.len()))
        else {
            return;
        };
        let Some(Tag::List(List(list))) = tags.remove("entities") else {
            return;
        };
        let mut rest = Vec::new();
        if hybrid_nbt::write::write_network_compound(&tags, &mut rest).is_err() {
            return;
        }
        self.chunks.set_stored_extra(chunk, Some(rest.into()));
        let loaded = self.chunks.entities_loaded(chunk);
        let mut stored = self.chunks.stored_entities(chunk).to_vec();
        for tag in list {
            let Tag::Compound(mut nbt) = tag else {
                continue;
            };
            if nbt.get_uuid("UUID").is_none() {
                nbt.insert("UUID", Tag::uuid(crate::seeds::new_uuid(&self.seeds)));
            }
            if loaded {
                let mut created = Vec::new();
                let _ = self.load_with_passengers(nbt, &mut created, false, false);
                self.discard_duplicate_uuids(&created);
                continue;
            }
            let mut out = Vec::new();
            if hybrid_nbt::write::write_network_compound(&nbt, &mut out).is_ok() {
                stored.push(out.into());
            }
        }
        if !loaded {
            self.chunks.set_stored_entities(chunk, stored);
        }
    }

    /// Creates the stored entities of a chunk that became live (`addEntityWithoutEvent` in
    /// stored order).
    pub(super) fn load_entities(&mut self, chunk: ChunkPos) {
        let stored: Vec<Arc<[u8]>> = self.chunks.stored_entities(chunk).to_vec();
        if stored.is_empty() {
            return;
        }
        self.entity_chunks.insert(chunk);
        let mut all = Vec::new();
        let mut parked = Vec::new();
        for data in stored {
            let mut input = &data[..];
            let Ok(Some(Tag::Compound(nbt))) =
                hybrid_nbt::read::read_network(&mut input, &mut Budget::record(data.len()))
            else {
                continue;
            };
            let mut loaded = Vec::new();
            if self
                .load_with_passengers(nbt, &mut loaded, true, false)
                .is_none()
            {
                // A kind the game does not model, the vehicle's or a passenger's: the whole
                // stack stays parked.
                self.discard_loaded(&loaded);
                parked.push(data);
                continue;
            }
            self.discard_duplicate_uuids(&loaded);
            all.append(&mut loaded);
        }
        if !parked.is_empty() {
            self.parked_entities.insert(chunk, parked);
        }
        self.entities.cut_loaded(chunk, &all);
    }

    /// Fires `EventKind::EntitiesLoad` after the entities of a chunk loaded or `EventKind::EntitiesUnload` before
    /// they unload, with the chunk's entities (players left out). One mask test without a
    /// listener.
    fn chunk_entities_event(&self, chunk: ChunkPos, unload: bool) {
        use crate::hooks::EventKind;
        let kind = if unload {
            EventKind::EntitiesUnload
        } else {
            EventKind::EntitiesLoad
        };
        let Some(hooks) = self.hooks_for(kind) else {
            return;
        };
        let store = &self.entities.store;
        let entities = store
            .sections()
            .in_chunk(chunk.x, chunk.z)
            .filter_map(|id| store.get(id))
            .filter(|e| e.kind() != ids::PLAYER)
            .map(|e| e.uuid())
            .collect();
        let mut ev = crate::hooks::Event {
            pos: BlockPos::new(chunk.x, 0, chunk.z),
            entities,
            ..crate::hooks::Event::new(kind)
        };
        hooks.event(crate::hooks::HookWorld::of(self), &mut ev);
    }

    /// Whether the entities of a chunk are in the world (`areEntitiesLoaded`): its stored
    /// entities were loaded, whether it has any or not.
    pub fn entities_loaded(&self, chunk: ChunkPos) -> bool {
        self.chunks.entities_loaded(chunk)
    }

    /// `EntityType.loadEntityRecursive` + `addFreshEntityWithPassengers` of stored entity data
    /// (a modelled kind, passengers of kinds that are not modelled left out); whether it loaded.
    pub fn load_entity(&mut self, nbt: Compound) -> bool {
        let mut loaded = Vec::new();
        let ok = self
            .load_with_passengers(nbt, &mut loaded, false, true)
            .is_some();
        self.discard_duplicate_uuids(&loaded);
        ok
    }

    /// `HANGING_PLACE` or `ENTITY_PLACE` (`action`) of the entity `id` just made from an item
    /// (Bukkit's `HangingPlaceEvent`, `EntityPlaceEvent`), before its spawn event: a cancelled
    /// one is removed again. Whether it stays.
    pub fn place_event(
        &mut self,
        action: u32,
        id: EntityId,
        placing: &crate::gameplay_actions::Placing<'_>,
    ) -> bool {
        let Some(hooks) = self
            .entities
            .hooks_for(crate::gameplay_actions::kind_of(action))
        else {
            return true;
        };
        let Some(a) = crate::gameplay_actions::Action::of(&self.entities, action, id) else {
            return true;
        };
        let fired = a
            .other_of(&self.entities, placing.player)
            .pos(placing.against)
            .cause(placing.face as u32)
            .value(i64::from(placing.hand))
            .item(placing.item)
            .fire(&*hooks, crate::hooks::HookWorld::of(self));
        if fired.cancelled {
            self.entities.despawn_unspawned(id);
        }
        !fired.cancelled
    }

    /// The spawn event of an entity just added to this level's entities
    /// ([`crate::state::Entities::spawned`]); plugins read the whole level. A cancelled spawn
    /// removes the entity again. Returns whether it stays. Without listeners one branch.
    /// As on Paper, the spawn reason and origin are readable in the event already.
    pub fn spawned(&mut self, id: EntityId, reason: u32, parent: u128) -> bool {
        self.entities.record_spawn(id, reason);
        if reason == crate::hooks::codes::spawn_reason::PLUGIN
            && self.entities.mob(id).is_some()
            && let Some(hooks) = self
                .entities
                .hooks_for(crate::hooks::EventKind::EntitySpawn)
        {
            let Some(entity) = self.entities.store.get(id) else {
                return false;
            };
            let mut event = crate::state::Entities::spawn_notification(&entity, reason, parent);
            hooks.event_level(
                &mut crate::hooks::LentLevel::with_entities(self),
                &mut event,
            );
            if self.entities.store.get(id).is_none() {
                return false;
            }
            if event.cancelled {
                self.entities.despawn_unspawned(id);
                return false;
            }
        } else if self.entities.has_hooks() {
            let mut data = self.entities.take_spawn_data(id);
            let keep = self.entities.spawn_event(
                crate::hooks::HookWorld::of(self),
                id,
                reason,
                parent,
                0,
                &mut data,
            );
            if !self.entities.finish_spawn_event(id, data, keep) {
                return false;
            }
        }
        self.entities.added_fresh(id, reason);
        true
    }

    /// Takes the entities out of the level for code that needs them next to the level it
    /// only reads; the level holds an empty set until [`Level::return_entities`]. Moves two
    /// pointers: the empty set is kept for the next time.
    pub fn lend_entities(&mut self) -> Box<crate::state::Entities> {
        let spare = self.spare_entities.take().unwrap_or_default();
        std::mem::replace(&mut self.entities, spare)
    }

    /// Puts back the entities of [`Level::lend_entities`]. The level was only read while
    /// they were out, so the stand-in is still empty and is kept for the next time.
    pub fn return_entities(&mut self, entities: Box<crate::state::Entities>) {
        self.spare_entities = Some(std::mem::replace(&mut self.entities, entities));
    }

    /// Runs `f` with this level's entities and their network ids. While a plugin listens to
    /// spawn or launch events the entities are taken out and `f` gets the level for the
    /// plugins' reads ([`crate::state::Entities::spawned`]); else `None`, at no cost.
    pub fn with_spawn_world<R>(
        &mut self,
        f: impl FnOnce(&mut crate::state::Entities, Option<&Level>, &NetworkIds) -> R,
    ) -> R {
        let ents = &self.entities;
        if ents
            .hooks_for(crate::hooks::EventKind::EntitySpawn)
            .is_none()
            && ents
                .hooks_for(crate::hooks::EventKind::ProjectileLaunch)
                .is_none()
            && ents
                .hooks_for(crate::hooks::EventKind::VehicleCreate)
                .is_none()
        {
            return f(&mut self.entities, None, &self.network_ids);
        }
        let mut ents = self.lend_entities();
        let r = f(&mut ents, Some(self), &self.network_ids);
        self.return_entities(ents);
        r
    }

    /// [`Self::load_entity`] of an entity new to the world (placed with a structure): the
    /// plugins' spawn event fires for it and its passengers with `reason`
    /// (`crate::hooks::codes::spawn_reason`); the ones a plugin cancels are not added.
    pub fn load_new_entity(&mut self, nbt: Compound, reason: u32) -> bool {
        let mut loaded = Vec::new();
        let ok = self
            .load_with_passengers(nbt, &mut loaded, false, true)
            .is_some();
        if self
            .entities
            .hooks_for(crate::hooks::EventKind::EntitySpawn)
            .is_some()
            || self
                .entities
                .hooks_for(crate::hooks::EventKind::VehicleCreate)
                .is_some()
        {
            for id in loaded {
                if !self.spawned(id, reason, 0) {
                    self.entity_nbt.remove(&id);
                }
            }
        } else {
            for id in loaded {
                self.entities.added_fresh(id, reason);
            }
        }
        ok
    }

    /// [`Self::load_entity`] of an entity whose constructor already took `seed` from the
    /// entity seed stream (`/summon`): a projectile's own random starts from it instead of taking
    /// another seed.
    pub fn load_entity_seeded(&mut self, nbt: Compound, seed: Option<i64>) -> bool {
        self.next_entity_seed = seed;
        let loaded = self.load_entity(nbt);
        self.next_entity_seed = None;
        loaded
    }

    /// Load a single plugin display before its spawn event. The constructor runs
    /// before base NBT is applied. Avoid encoding that incomplete pairing because
    /// `added_fresh` builds the entry again after the event.
    pub fn load_plugin_display(&mut self, nbt: Compound, seed: Option<i64>) -> bool {
        let paused = self.entities.pairing_paused();
        self.entities.pause_pairing(true);
        // The command path already rejected duplicate UUIDs and checked for
        // passengers. Avoid the temporary recursive load list for this one id.
        debug_assert!(nbt.get("Passengers").is_none());
        let loaded = self.load_single(nbt, seed, true);
        self.entities.pause_pairing(paused);
        if let Some(Some(id)) = loaded {
            self.discard_duplicate_uuids(&[id]);
        }
        loaded.is_some()
    }

    /// `EntityType.loadEntityRecursive` + `tryAddFreshEntityWithPassengers` of a new entity
    /// (a spawner's entity besides mobs) whose constructor took `seed` from the entity seed
    /// stream and whose data has its `UUID`: the plugins' spawn event fires with `reason`.
    /// Returns the new entity unless it is not modelled or a plugin cancelled it.
    pub fn add_fresh_entity(&mut self, nbt: Compound, seed: i64, reason: u32) -> Option<EntityId> {
        let uuid = nbt.get_uuid("UUID")?;
        self.next_entity_seed = Some(seed);
        let ok = self.load_new_entity(nbt, reason);
        self.next_entity_seed = None;
        if !ok {
            return None;
        }
        self.entities.store.last_with_uuid(uuid)
    }

    /// `teleportCrossDimension` into this level of an entity saved in another one, without its
    /// passengers: `EntityType.create` (a new entity: its random takes the next entity seed)
    /// and `restoreFrom` the stored data. Returns the new entity.
    pub fn load_travelled_entity(&mut self, nbt: Compound) -> Option<EntityId> {
        let uuid = nbt.get_uuid("UUID")?;
        self.next_entity_seed = Some(crate::seeds::new_entity_seed(&self.seeds));
        let loaded = self.load_entity(nbt);
        self.next_entity_seed = None;
        if !loaded {
            return None;
        }
        self.entities.store.last_with_uuid(uuid)
    }

    /// Writes the live entities of a chunk and its parked ones back into the chunk's stored
    /// entities (`storeChunkSections`).
    pub(super) fn write_entities(&mut self, chunk: ChunkPos) {
        if let Some((list, written)) = self.entity_list(chunk) {
            self.put_entities(chunk, list);
            self.entities.cut_written(chunk, &written);
        }
    }

    /// Writes the entity lists of `chunks`, worked out on `fork`'s threads, and marks what
    /// they hold as written for the journal cut.
    pub(super) fn write_entity_chunks(&mut self, fork: &Fork<'_>, chunks: &[ChunkPos]) {
        let lists = super::block_entity::fork_map(fork, chunks, |chunk| self.entity_list(chunk));
        for (&chunk, list) in chunks.iter().zip(lists) {
            if let Some((list, written)) = list {
                self.put_entities(chunk, list);
                self.entities.cut_written(chunk, &written);
            }
        }
    }

    /// The entity list [`Level::write_entities`] writes into `chunk`, with the entities whose
    /// record it is (root vehicles in the chunk and their passengers, also those a player's
    /// data holds): `None` if it is not loaded full. Reads only, so a save point works it out
    /// on several threads.
    pub(super) fn entity_list(&self, chunk: ChunkPos) -> Option<EntityList> {
        if !self.chunks.is_loaded_full(chunk) {
            return None;
        }
        let ids: Vec<EntityId> = self
            .entities
            .store
            .sections()
            .in_chunk(chunk.x, chunk.z)
            .collect();
        let mut list: Vec<Arc<[u8]>> = Vec::with_capacity(ids.len());
        let mut written = Vec::with_capacity(ids.len());
        for id in ids {
            // `shouldBeSaved`: passengers go with their root vehicle, a root vehicle with
            // exactly one player aboard goes with that player's data.
            if self.entities.vehicle_of(id).is_some() {
                continue;
            }
            self.record_members(id, &mut written);
            if self.player_passengers(id) == 1 {
                continue;
            }
            let Some(nbt) = self.save_with_passengers(id) else {
                continue;
            };
            let mut bytes = Vec::new();
            if hybrid_nbt::write::write_network_compound(&nbt, &mut bytes).is_ok() {
                list.push(bytes.into());
            }
        }
        if let Some(parked) = self.parked_entities.get(&chunk) {
            list.extend(parked.iter().cloned());
        }
        Some((list, written))
    }

    /// A root vehicle and all its passengers, the entities of its record.
    fn record_members(&self, root: EntityId, out: &mut Vec<EntityId>) {
        let start = out.len();
        out.push(root);
        let mut i = start;
        while i < out.len() {
            out.extend_from_slice(self.entities.passengers_of(out[i]));
            i += 1;
        }
    }

    pub(super) fn put_entities(&mut self, chunk: ChunkPos, list: Vec<Arc<[u8]>>) {
        if list.is_empty() {
            self.entity_chunks.remove(&chunk);
        } else {
            self.entity_chunks.insert(chunk);
        }
        self.chunks.set_stored_entities(chunk, list);
    }

    /// [`Level::write_entities`] of a chunk whose entities are loaded; one whose entities are
    /// not loaded yet keeps its stored entities instead of only those that moved in.
    pub(super) fn write_loaded_entities(&mut self, chunk: ChunkPos) {
        if self.chunks.entities_loaded(chunk) {
            self.write_entities(chunk);
        }
    }

    /// `EntityType.loadEntityRecursive`: an entity with its `Tags` and the passengers stored in
    /// its `Passengers`, each riding it. The created entities are added to `loaded`; `None` if the
    /// entity's kind is not modelled, or with `strict` a passenger's (the caller discards what
    /// was created). Without `strict` such passengers are left out, as Vanilla drops entities
    /// it cannot load. Without `fresh` the data comes from storage (`EntitySpawnReason.LOAD`):
    /// its entities take their seeds from their UUIDs and the game time and draw none from the
    /// entity seed stream; with it, a new entity's constructor draws one where none was taken.
    #[allow(
        clippy::option_option,
        reason = "None: absent; Some(None): present but empty, like Vanilla's optional of an optional"
    )]
    fn load_with_passengers(
        &mut self,
        mut nbt: Compound,
        loaded: &mut Vec<EntityId>,
        strict: bool,
        fresh: bool,
    ) -> Option<Option<EntityId>> {
        let passengers = match nbt.remove("Passengers") {
            Some(Tag::List(list)) => list.0,
            _ => Vec::new(),
        };
        let next = self.next_entity_seed.take();
        let Some(vehicle) = self.load_single(nbt, next, fresh)? else {
            return Some(None);
        };
        loaded.push(vehicle);
        for tag in passengers {
            let Tag::Compound(c) = tag else {
                continue;
            };
            let passenger = match self.load_with_passengers(c, loaded, strict, fresh) {
                Some(passenger) => passenger,
                None if strict => return None,
                None => None,
            };
            if let Some(passenger) = passenger {
                self.entities.add_passenger(passenger, vehicle, false);
                if let Some(mut e) = self.entities.store.get_mut(passenger) {
                    e.set_flags(EntityFlags::PASSENGER, true);
                }
            }
        }
        Some(Some(vehicle))
    }

    /// Shared constructor for a root or passenger. An unsupported type fails the
    /// load, while an intentionally skipped entity has no id.
    #[allow(
        clippy::option_option,
        reason = "same three outcomes as load_with_passengers"
    )]
    fn load_single(
        &mut self,
        nbt: Compound,
        next: Option<i64>,
        fresh: bool,
    ) -> Option<Option<EntityId>> {
        let seed = next.unwrap_or_else(|| {
            nbt.get_uuid("UUID").map_or(0, |uuid| uuid as i64) ^ self.game_time()
        });
        // A stored entity's random starts from `seed`, never from a new stream seed.
        let next = next.or((!fresh).then_some(seed));
        let network_ids = Arc::clone(self.network_ids_arc());
        let data = self.game_data_arc().cloned();
        let mut raw = None;
        let Some(vehicle) = load_one(
            &self.seeds,
            data.as_deref(),
            &mut self.entities,
            &network_ids,
            nbt,
            seed,
            next,
            &mut raw,
        )?
        else {
            return Some(None);
        };
        if let Some(raw) = raw {
            self.entity_nbt.insert(vehicle, raw);
        }
        Some(Some(vehicle))
    }

    /// Removes entities created by a load that is given up.
    /// `PersistentEntitySectionManager.addEntityUuid`: a loaded entity whose UUID a live
    /// entity already has is not added ("UUID of added entity already exists"), so an entity
    /// stored twice cannot come back twice.
    /// Discards the loaded entities whose UUID another entity has.
    fn discard_duplicate_uuids(&mut self, loaded: &[EntityId]) {
        let store = &self.entities.store;
        let duplicates: Vec<EntityId> = loaded
            .iter()
            .copied()
            .filter(|&id| {
                store
                    .get(id)
                    .is_some_and(|e| store.by_uuid(e.uuid()) != Some(id))
            })
            .collect();
        for &id in &duplicates {
            if let Some(e) = self.entities.store.get(id) {
                log::warn!("UUID of added entity already exists: {:032x}", e.uuid());
            }
        }
        self.discard_loaded(&duplicates);
    }

    fn discard_loaded(&mut self, loaded: &[EntityId]) {
        for &id in loaded {
            self.entities.despawn_kept(id);
            self.entity_nbt.remove(&id);
        }
    }

    /// `getRootVehicle`.
    fn root_vehicle(&self, mut id: EntityId) -> EntityId {
        while let Some(vehicle) = self.entities.vehicle_of(id) {
            id = vehicle;
        }
        id
    }

    /// `countPlayerPassengers`: the players among the direct and indirect passengers.
    fn player_passengers(&self, id: EntityId) -> usize {
        self.entities
            .passengers_of(id)
            .iter()
            .map(|&p| usize::from(self.entities.player(p).is_some()) + self.player_passengers(p))
            .sum()
    }

    /// `Entity.saveWithoutId` with `Tags` and `Passengers`: the entity and the entities riding
    /// it; players and kinds that are not saved are left out.
    fn save_with_passengers(&self, id: EntityId) -> Option<Compound> {
        // A plugin's NPC is never saved: the plugin spawns it again; nor is an entity a plugin
        // made not persistent (`Entity.setPersistent(false)`).
        if self.entities.npc(id).is_some() || !self.entities.saved(id) {
            return None;
        }
        let mut nbt = self.save_entity(id)?;
        // `Entity.tags`, as `/tag` left them.
        match self.entities.tags_nbt(id) {
            Some(tags) => nbt.insert("Tags", tags),
            None => {
                nbt.remove("Tags");
            }
        }
        let passengers: Vec<Tag> = self
            .entities
            .passengers_of(id)
            .iter()
            .filter_map(|&p| self.save_with_passengers(p))
            .map(Tag::Compound)
            .collect();
        if passengers.is_empty() {
            nbt.remove("Passengers");
        } else {
            nbt.insert("Passengers", Tag::List(List(passengers)));
        }
        Some(nbt)
    }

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

    /// `PlayerList.remove` of a riding player: a root vehicle that carries no other player
    /// leaves the world with it, with all its passengers (`UNLOADED_WITH_PLAYER`).
    pub fn remove_root_vehicle(&mut self, player: EntityId) {
        let Some(vehicle) = self.entities.vehicle_of(player) else {
            return;
        };
        let root = self.root_vehicle(vehicle);
        if self.player_passengers(root) != 1 {
            return;
        }
        self.entities.remove_passenger(player);
        if let Some(mut e) = self.entities.store.get_mut(player) {
            e.set_flags(EntityFlags::PASSENGER, false);
        }
        let mut stack = vec![root];
        let mut all = Vec::new();
        while let Some(id) = stack.pop() {
            stack.extend_from_slice(self.entities.passengers_of(id));
            all.push(id);
        }
        self.discard_loaded(&all);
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

    /// `Entity.save`: the stored data of a live entity of a modelled kind, `None` for players
    /// and kinds that are not saved. Its tags are saved with it.
    pub fn save_entity(&self, id: EntityId) -> Option<Compound> {
        let mut nbt = self.save_entity_kind(id)?;
        crate::entity_nbt::save_base(&self.entities, id, &mut nbt);
        match self.entities.tags_nbt(id) {
            Some(tags) => nbt.insert("Tags", tags),
            None => {
                nbt.remove("Tags");
            }
        }
        match self.entities.persistent_data(id) {
            Some(data) => nbt.insert(PERSISTENT_DATA, data.clone()),
            None => {
                nbt.remove(PERSISTENT_DATA);
            }
        }
        if let Some(foreign) = self.entities.foreign_data(id) {
            for (key, value) in foreign.iter() {
                nbt.insert(key, value.clone());
            }
        }
        self.entities.save_spawn_info(id, &mut nbt);
        Some(nbt)
    }

    /// [`Level::save_entity`] without the tags.
    fn save_entity_kind(&self, id: EntityId) -> Option<Compound> {
        let entity = self.entities.store.get(id)?;
        let kind = entity.kind();
        let ents = &self.entities;
        if crate::mob_kind::is_mob_kind(kind) {
            let leash = self.leash_of(id);
            return ents.mob(id).filter(|m| m.is_alive()).map(|m| {
                if leash.is_some() {
                    let mut m = m.clone();
                    m.pending_leash = leash;
                    Game::save_mob(self.game_data(), &entity, &m)
                } else {
                    Game::save_mob(self.game_data(), &entity, m)
                }
            });
        }
        if let Some(b) = ents.boat(id) {
            let leash = self.leash_of(id).or(b.pending_leash);
            return Some(Game::save_boat(&entity, b, leash));
        }
        if let Some(m) = ents.minecart(id) {
            return Some(Game::save_minecart(&entity, m));
        }
        if Game::is_arrow_kind(kind) {
            return ents.arrow(id).map(|a| {
                let owner = a.owner.and_then(|o| ents.store.get(o)).map(|o| o.uuid());
                Game::save_arrow(&entity, a, owner)
            });
        }
        if let Some(d) = ents.missile(id) {
            let owner = d.owner.and_then(|o| ents.store.get(o)).map(|o| o.uuid());
            return Some(Game::missile_save(&entity, d, owner));
        }
        if kind == ids::EXPERIENCE_ORB {
            return self
                .entities
                .experience_orb(id)
                .map(|o| Game::save_orb(&entity, o));
        }
        if let Some(s) = ents.special(id) {
            return Game::save_special(&entity, s);
        }
        if let Some(c) = ents.cloud(id) {
            return Some(Game::save_cloud(&entity, c));
        }
        if ents.decor(id).is_some() {
            return Game::decoration_save(ents, id);
        }
        if kind != ids::ITEM && kind != ids::FALLING_BLOCK && kind != ids::TNT {
            return None;
        }
        if entity.flags().contains(EntityFlags::PASSENGER) {
            return None;
        }
        let mut nbt = self.entity_nbt.get(&id).cloned().unwrap_or_default();
        nbt.insert("id", kind.name());
        let pos = entity.pos();
        let motion = entity.velocity();
        let rot = entity.rot();
        nbt.insert("Pos", doubles(pos));
        nbt.insert("Motion", doubles(motion));
        nbt.insert(
            "Rotation",
            List(vec![Tag::Float(rot.y_rot), Tag::Float(rot.x_rot)]),
        );
        nbt.insert("OnGround", entity.flags().contains(EntityFlags::ON_GROUND));
        if entity.flags().contains(EntityFlags::NO_GRAVITY) {
            nbt.insert("NoGravity", true);
        } else {
            nbt.remove("NoGravity");
        }
        nbt.insert("UUID", Tag::uuid(entity.uuid()));
        // Fields the game does not model keep their loaded value, else Vanilla's default.
        or_default(&mut nbt, "fall_distance", Tag::Double(0.0));
        or_default(&mut nbt, "Fire", Tag::Short(0));
        or_default(&mut nbt, "Air", Tag::Short(300));
        or_default(&mut nbt, "Invulnerable", Tag::Byte(0));
        or_default(&mut nbt, "PortalCooldown", Tag::Int(0));
        if kind == ids::ITEM {
            let data = self.entities.item(id)?;
            nbt.insert("Health", data.health);
            nbt.insert("Fire", data.fire_ticks.clamp(0, 32767) as i16);
            nbt.insert("Age", data.age);
            nbt.insert("PickupDelay", data.pickup_delay);
            nbt.insert("fall_distance", Tag::Double(data.fall_distance));
            match data
                .custom_name
                .as_deref()
                .and_then(crate::entity_nbt::component_tag)
            {
                Some(name) => nbt.insert("CustomName", name),
                None => {
                    nbt.remove("CustomName");
                }
            }
            match data.thrower {
                Some(thrower) => nbt.insert("Thrower", Tag::uuid(thrower)),
                None => {
                    nbt.remove("Thrower");
                }
            }
            match data.target {
                Some(target) => nbt.insert("Owner", Tag::uuid(target)),
                None => {
                    nbt.remove("Owner");
                }
            }
            if data.stack.is_empty() {
                nbt.remove("Item");
            } else {
                nbt.insert("Item", crate::inventory::stack_to_nbt(&data.stack));
            }
        } else if kind == ids::FALLING_BLOCK {
            crate::block::falling::save_data(self.entities.falling_block(id)?, &mut nbt);
        } else {
            let data = self.entities.primed_tnt(id)?;
            nbt.insert("fuse", data.fuse as i16);
            nbt.insert("fall_distance", Tag::Double(data.fall_distance));
            nbt.insert(
                "block_state",
                super::block_entity::write_state_codec(data.state),
            );
            if data.explosion_power == 4.0 {
                nbt.remove("explosion_power");
            } else {
                nbt.insert("explosion_power", data.explosion_power);
            }
            if let Some(owner) = data.owner.and_then(|o| self.entities.store.get(o)) {
                nbt.insert("owner", Tag::uuid(owner.uuid()));
            }
        }
        Some(nbt)
    }

    /// The leash holder of a mob or boat as stored: a knot by its block, else the holder's UUID.
    fn leash_of(&self, id: EntityId) -> Option<crate::state::motion::LeashRef> {
        let ents = &self.entities;
        let holder_id = ents.leash_holder(id)?;
        if let Some(k) = ents.knot(holder_id) {
            return Some(crate::state::motion::LeashRef::Knot(k.pos));
        }
        Some(crate::state::motion::LeashRef::Entity(
            ents.store.get(holder_id)?.uuid(),
        ))
    }

    /// Removes the entities of a chunk that unloaded (they were written back before):
    /// `processChunkUnload` unloads each root vehicle with all its passengers
    /// (`getPassengersAndSelf`), also those sitting in another chunk, as they were saved with
    /// it. A passenger of a vehicle in another chunk stays: it is saved with that vehicle.
    pub(super) fn remove_entities(&mut self, chunk: ChunkPos) {
        let store = &self.entities.store;
        let roots: Vec<EntityId> = store
            .sections()
            .in_chunk(chunk.x, chunk.z)
            .filter(|&id| {
                store.get(id).is_some_and(|e| e.kind() != ids::PLAYER)
                    && self.entities.vehicle_of(id).is_none()
            })
            .collect();
        let mut ids = Vec::with_capacity(roots.len());
        for root in roots {
            let start = ids.len();
            ids.push(root);
            let mut i = start;
            while i < ids.len() {
                for &p in self.entities.passengers_of(ids[i]) {
                    if store.get(p).is_some_and(|e| e.kind() != ids::PLAYER) {
                        ids.push(p);
                    }
                }
                i += 1;
            }
        }
        // Passengers before their vehicles: none of them gets off on the way out.
        for &id in ids.iter().rev() {
            self.entities.despawn_kept(id);
            self.entity_nbt.remove(&id);
        }
        self.parked_entities.remove(&chunk);
        self.entity_chunks.remove(&chunk);
        self.entities.cut_written(chunk, &[]);
    }

    /// Loads the POI of a chunk that became live and checks them against its blocks
    /// (`PoiManager.checkConsistencyWithBlocks` of every section).
    pub(crate) fn load_poi(&mut self, chunk: ChunkPos) {
        self.flush_poi_changes();
        if self.entities.poi.is_loaded(chunk) {
            return;
        }
        let Some(c) = self.chunks.chunk(chunk) else {
            return;
        };
        let stored = c
            .poi
            .as_deref()
            .and_then(|bytes| crate::poi::decode(chunk, bytes));
        let min = c.chunk.min_section();
        let blocks: Vec<SectionBlocks<'_>> = c
            .chunk
            .sections()
            .iter()
            .map(|s| SectionBlocks(s))
            .collect();
        let mut iter = blocks.iter().enumerate().map(|(i, s)| {
            let y = min + i as i32;
            (y, s as &dyn crate::poi::ChunkSectionBlocks)
        });
        self.entities.poi.load_chunk(chunk, stored, &mut iter);
    }

    /// Writes the POI of a live chunk back into its stored record if they changed.
    pub(super) fn write_poi(&mut self, chunk: ChunkPos) {
        if !self.entities.poi.is_dirty(chunk) {
            return;
        }
        let bytes = self.entities.poi.save_chunk(chunk).and_then(|root| {
            let mut bytes = Vec::new();
            hybrid_nbt::write::write_network_compound(&root, &mut bytes).ok()?;
            Some(Arc::<[u8]>::from(bytes))
        });
        self.chunks.set_stored_poi(chunk, bytes);
    }

    /// Writes the changed POI of every live chunk back (before a save).
    pub(super) fn write_all_poi(&mut self) {
        self.flush_poi_changes();
        for chunk in self.entities.poi.dirty_chunks() {
            self.write_poi(chunk);
        }
    }

    /// Writes the entities of every chunk that has or had entities back (before a save).
    pub(super) fn write_all_entities(&mut self, fork: &Fork<'_>) {
        let mut chunks: Vec<ChunkPos> = self.entity_chunks.iter().copied().collect();
        chunks.extend(
            self.entities
                .store
                .sections()
                .chunks()
                .map(|(x, z)| ChunkPos::new(x, z)),
        );
        chunks.sort_unstable_by_key(|c| (c.x, c.z));
        chunks.dedup();
        // Hidden chunks first: unloading their entities can load chunks.
        chunks.retain(|&chunk| {
            if self.chunks.visibility(chunk) == Visibility::Hidden {
                self.unload_hidden_entities(chunk);
                return false;
            }
            // Chunks whose entities are still loading keep their stored entities
            // (`storeChunkSections` of a pending chunk).
            self.chunks.entities_loaded(chunk)
        });
        self.write_entity_chunks(fork, &chunks);
        self.entities.cut_prune();
        let store = &self.entities.store;
        self.entity_nbt.retain(|&id, _| store.contains(id));
    }

    /// `processChunkUnload` of a hidden chunk at a save: entities moved into it (a teleport, a
    /// plugin) join its stored entities, which load first like Vanilla's `requestChunkLoad`
    /// of a fresh chunk, and are written back and removed with them. A chunk that is not
    /// loaded loads here (Vanilla reads only its entity record); one that cannot load keeps
    /// them live.
    pub(crate) fn unload_hidden_entities(&mut self, chunk: ChunkPos) {
        let store = &self.entities.store;
        let any = store
            .sections()
            .in_chunk(chunk.x, chunk.z)
            .any(|id| store.get(id).is_some_and(|e| e.kind() != ids::PLAYER));
        if !any {
            return;
        }
        if !self.chunks.is_loaded_full(chunk) {
            self.load_chunk(chunk);
            if !self.chunks.is_loaded_full(chunk) {
                return;
            }
        }
        if !self.chunks.entities_loaded(chunk) {
            self.load_entities(chunk);
        }
        self.write_entities(chunk);
        self.remove_entities(chunk);
        self.chunks.set_entities_loaded(chunk, false);
    }
}

/// The fields of `Entity.load` the game models.
struct Base {
    pos: Vec3,
    motion: Vec3,
    rot: Rotation,
    on_ground: bool,
    no_gravity: bool,
    uuid: Option<u128>,
}

impl Base {
    fn load(nbt: &Compound) -> Base {
        let list = |name: &str| -> Vec<f64> {
            match nbt.get(name) {
                Some(Tag::List(list)) => list
                    .0
                    .iter()
                    .map(|t| match t {
                        Tag::Double(_) | Tag::Float(_) => {
                            crate::entity_nbt::number(t).unwrap_or_default()
                        }
                        _ => 0.0,
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };
        let vec = |v: Vec<f64>| {
            if v.len() == 3 {
                Vec3::new(v[0], v[1], v[2])
            } else {
                Vec3::ZERO
            }
        };
        let pos = vec(list("Pos"));
        let motion = vec(list("Motion"));
        // Motion above 10 blocks per tick is dropped per axis.
        let clamp = |v: f64| if v.abs() > 10.0 { 0.0 } else { v };
        let rotation = list("Rotation");
        let (y_rot, x_rot) = match rotation[..] {
            [y, x] => (y as f32, x as f32),
            _ => (0.0, 0.0),
        };
        let y_rot = if y_rot.is_finite() {
            y_rot % 360.0
        } else {
            0.0
        };
        let x_rot = if x_rot.is_finite() {
            x_rot.clamp(-90.0, 90.0) % 360.0
        } else {
            0.0
        };
        Base {
            pos: Vec3::new(
                pos.x.clamp(-3.000_051_2e7, 3.000_051_2e7),
                pos.y.clamp(-2.0e7, 2.0e7),
                pos.z.clamp(-3.000_051_2e7, 3.000_051_2e7),
            ),
            motion: Vec3::new(clamp(motion.x), clamp(motion.y), clamp(motion.z)),
            rot: Rotation {
                y_rot,
                x_rot,
                y_head_rot: y_rot,
            },
            on_ground: nbt.get_bool_or("OnGround", false),
            no_gravity: nbt.get_bool_or("NoGravity", false),
            uuid: nbt.get_uuid("UUID"),
        }
    }
}

/// `EntityType.create` of stored data and `Entity.load` of one entity without its passengers:
/// `None` for kinds the game does not model, `Some(None)` for data that makes no entity. The
/// data of the kinds whose stored fields are kept as they are comes back in `raw`.
#[allow(
    clippy::option_option,
    reason = "three outcomes like `EntityType.create`: not modelled, no entity, an entity"
)]
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn load_one(
    seeds: &crate::seeds::Seeds,
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut crate::state::Entities,
    network_ids: &NetworkIds,
    nbt: Compound,
    seed: i64,
    next: Option<i64>,
    raw: &mut Option<Compound>,
) -> Option<Option<EntityId>> {
    let tags: Vec<String> = match nbt.get("Tags") {
        Some(Tag::List(list)) => list
            .0
            .iter()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    let persistent = match nbt.get(PERSISTENT_DATA) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    };
    let foreign = crate::state::entities::foreign_entity_data(&nbt);
    let base = crate::entity_nbt::base_keys(&nbt);
    let Some(vehicle) = create_entity_in(seeds, data, ents, network_ids, nbt, seed, next, raw)?
    else {
        return Some(None);
    };
    crate::entity_nbt::load_base(ents, vehicle, &base, false);
    ents.set_tags(vehicle, tags);
    ents.set_persistent_data(vehicle, persistent);
    ents.set_foreign_data(vehicle, foreign);
    Some(Some(vehicle))
}

/// `EntityType.create` + `Entity.load` of a new entity from `nbt` (without passengers) straight
/// into `ents`, for callers that hold the entities without their level (spawn eggs of any
/// type). Its constructor takes the next entity seed. `None` when the kind is not modelled or
/// the data makes no entity.
pub fn load_detached(
    seeds: &crate::seeds::Seeds,
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut crate::state::Entities,
    network_ids: &NetworkIds,
    nbt: Compound,
) -> Option<EntityId> {
    let seed = crate::seeds::new_entity_seed(seeds);
    load_one(
        seeds,
        data,
        ents,
        network_ids,
        nbt,
        seed,
        Some(seed),
        &mut None,
    )
    .flatten()
}

/// `EntityType.create` of a stored entity: `None` for kinds the game does not model,
/// `Some(None)` for data that makes no entity (leash knots, empty items).
#[allow(
    clippy::too_many_lines,
    reason = "one branch per stored entity family, in Vanilla's type order"
)]
#[allow(
    clippy::option_option,
    reason = "None: absent; Some(None): present but empty, like Vanilla's optional of an optional"
)]
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn create_entity_in(
    seeds: &crate::seeds::Seeds,
    game_data: Option<&hybrid_gamedata::GameData>,
    ents: &mut crate::state::Entities,
    network_ids: &NetworkIds,
    nbt: Compound,
    seed: i64,
    next: Option<i64>,
    raw: &mut Option<Compound>,
) -> Option<Option<EntityId>> {
    if let Some(loaded) = Game::load_mob(&nbt, seed) {
        let id = Game::spawn_mob(
            ents,
            network_ids,
            loaded.uuid,
            loaded.pos,
            loaded.rot,
            loaded.data,
        );
        if let Some(mut e) = ents.store.get_mut(id) {
            e.set_velocity(loaded.velocity);
            e.set_flags(EntityFlags::ON_GROUND, loaded.on_ground);
        }
        // `Raider.readAdditionalSaveData`: back into its raid.
        Game::rejoin_loaded(ents, id);
        Game::target_anger_on_load(ents, id);
        return Some(Some(id));
    }
    if let Some((kind, pos, velocity, rot, uuid, data)) = Game::load_special(&nbt, seed) {
        let mut new = NewEntity::new(kind, network_ids.next(), uuid, pos);
        new.velocity = velocity;
        new.rot = rot;
        return Some(Some(ents.spawn_special(new, data)));
    }
    if let Some((kind, base, decor, flags)) = Game::decoration_load(seeds, &nbt, next) {
        let id = Game::decoration_spawn(
            game_data,
            ents,
            network_ids,
            kind,
            base.uuid,
            base.pos,
            base.rot,
            decor,
        );
        if let Some(mut e) = ents.store.get_mut(id) {
            e.set_velocity(base.velocity);
            for f in [
                EntityFlags::INVISIBLE,
                EntityFlags::GLOWING,
                EntityFlags::NO_GRAVITY,
                EntityFlags::ON_GROUND,
            ] {
                e.set_flags(f, flags.contains(f));
            }
        }
        return Some(Some(id));
    }
    if let Some((pos, uuid, cloud)) = Game::load_cloud(&nbt) {
        let radius = cloud.radius;
        let new = NewEntity::new(ids::AREA_EFFECT_CLOUD, network_ids.next(), uuid, pos);
        let id = ents.spawn_cloud(new, cloud);
        if let Some(mut e) = ents.store.get_mut(id) {
            e.set_dims(hybrid_world::entity::Dimensions {
                width: radius * 2.0,
                height: 0.5,
            });
        }
        return Some(Some(id));
    }
    if let Some((pos, velocity, uuid, orb)) = Game::load_orb(seeds, &nbt) {
        let mut new = NewEntity::new(ids::EXPERIENCE_ORB, network_ids.next(), uuid, pos);
        new.velocity = velocity;
        return Some(Some(ents.spawn_experience_orb(new, orb)));
    }
    if let Some((e, data)) = Game::load_arrow(seeds, &nbt, next) {
        let kind = Game::arrow_of(&data.item).0;
        let mut new = NewEntity::new(kind, network_ids.next(), e.uuid, e.pos);
        new.velocity = e.velocity;
        new.rot = e.rot;
        return Some(Some(ents.spawn_arrow(new, data)));
    }
    if let Some((e, mut data)) = Game::missile_load(seeds, game_data, &nbt) {
        data.random_state = hybrid_base::random::LegacyRandom::new(seed).state();
        let mut new = NewEntity::new(data.kind.type_id(), network_ids.next(), e.uuid, e.pos);
        new.velocity = e.velocity;
        new.rot = e.rot;
        return Some(Some(ents.spawn_missile(new, data)));
    }
    if let Some((e, data)) = Game::load_boat(&nbt, seed) {
        let id = Game::spawn_boat(ents, network_ids, e.uuid, e.pos, e.rot.y_rot, data);
        if let Some(mut ent) = ents.store.get_mut(id) {
            ent.set_velocity(e.velocity);
        }
        return Some(Some(id));
    }
    if let Some((e, data)) = Game::load_minecart(&nbt, seed) {
        let id = Game::minecart_spawn(ents, network_ids, e.uuid, e.pos, e.rot, data);
        if let Some(mut ent) = ents.store.get_mut(id) {
            ent.set_velocity(e.velocity);
            ent.set_flags(EntityFlags::ON_GROUND, e.on_ground);
        }
        return Some(Some(id));
    }
    let kind = nbt
        .get("id")
        .and_then(Tag::as_str)
        .and_then(EntityTypeId::by_name)?;
    if kind == ids::LEASH_KNOT {
        // Knots come back with the leashes of their mobs.
        return Some(None);
    }
    if kind != ids::ITEM && kind != ids::FALLING_BLOCK && kind != ids::TNT {
        return None;
    }
    let base = Base::load(&nbt);
    let network_id = network_ids.next();
    // The constructor's seed: the one taken already or the stored entity's, else a new one.
    let mut own = next;
    let uuid = base.uuid.unwrap_or_else(|| {
        own = Some(own.unwrap_or_else(|| crate::seeds::new_entity_seed(seeds)));
        crate::seeds::new_uuid(seeds)
    });
    let mut new = NewEntity::new(kind, network_id, uuid, base.pos);
    new.velocity = base.motion;
    new.rot = base.rot;
    new.flags.set(EntityFlags::ON_GROUND, base.on_ground);
    new.flags.set(EntityFlags::NO_GRAVITY, base.no_gravity);
    let short = |name: &str, default: i16| {
        crate::entity_nbt::get_int(&nbt, name).map_or(default, |v| v as i16)
    };
    let id = if kind == ids::ITEM {
        let stack = match nbt.get("Item") {
            Some(Tag::Compound(c)) => crate::inventory::stack_from_nbt(c),
            _ => crate::item::ItemStack::EMPTY,
        };
        // `readAdditionalSaveData`: an item entity without an item is discarded.
        if stack.is_empty() {
            return Some(None);
        }
        let mut data = ItemData::new(
            stack,
            short("PickupDelay", 0),
            nbt.get_uuid("Thrower"),
            Game::loaded_random(seed),
        );
        data.age = short("Age", 0);
        data.health = short("Health", 5);
        data.fire_ticks = i32::from(short("Fire", 0)).max(0);
        data.target = nbt.get_uuid("Owner");
        data.custom_name = nbt
            .get("CustomName")
            .and_then(crate::entity_nbt::tag_component);
        data.fall_distance = crate::entity_nbt::get_double(&nbt, "fall_distance").unwrap_or(0.0);
        ents.spawn_with(new, |kinds, id| kinds.items.push(id, data))
    } else if kind == ids::FALLING_BLOCK {
        let state = nbt
            .get("BlockState")
            .and_then(super::block_entity::read_state_codec)
            .unwrap_or_else(|| hybrid_data::block::ids::SAND.default_state());
        let mut data = FallingBlockData::new(
            state,
            true,
            BlockPos::containing(base.pos.x, base.pos.y, base.pos.z),
            own.unwrap_or_else(|| crate::seeds::new_entity_seed(seeds)),
        );
        crate::block::falling::load_data(game_data, &mut data, &nbt);
        ents.spawn_falling_block(new, data)
    } else {
        let state = nbt
            .get("block_state")
            .and_then(super::block_entity::read_state_codec)
            .unwrap_or_else(|| hybrid_data::block::ids::TNT.default_state());
        let power = crate::entity_nbt::get_float(&nbt, "explosion_power")
            .map_or(4.0, |v| v.clamp(0.0, 128.0));
        let data = PrimedTntData {
            fuse: i32::from(short("fuse", 80)),
            state,
            owner: None,
            explosion_power: power,
            fall_distance: crate::entity_nbt::get_double(&nbt, "fall_distance").unwrap_or(0.0),
            fluid_tracked: false,
            stuck: hybrid_base::Vec3::ZERO,
            used_portal: false,
            tick_count: 0,
        };
        ents.spawn_primed_tnt(new, data)
    };
    *raw = Some(nbt);
    Some(Some(id))
}

/// Inserts `value` unless the compound has `name`.
fn or_default(nbt: &mut Compound, name: &str, value: Tag) {
    if nbt.get(name).is_none() {
        nbt.insert(name, value);
    }
}

fn doubles(v: Vec3) -> List {
    List(vec![Tag::Double(v.x), Tag::Double(v.y), Tag::Double(v.z)])
}

/// A chunk section as the POI manager scans it.
struct SectionBlocks<'a>(&'a hybrid_chunk::Section);

impl crate::poi::ChunkSectionBlocks for SectionBlocks<'_> {
    fn may_have_poi(&self) -> bool {
        self.0
            .blocks()
            .may_contain(|v| crate::poi::PoiType::has_poi(hybrid_data::block::BlockState(v)))
    }

    fn state(&self, x: u32, y: u32, z: u32) -> hybrid_data::block::BlockState {
        hybrid_data::block::BlockState(self.0.block(x, y, z))
    }
}
