//! The players the entity tracker sends to this tick ([`Viewer`]s) and what
//! `ServerPlayer.broadcastToPlayer` reads of them.

use hybrid_config::GameMode;
use hybrid_protocol::packets::play::clientbound::RemoveEntities;
use hybrid_world::entity::{EntityFlags, EntityId, LevelChange};
use hybrid_world::tracking::{TrackerInput, Viewer};

use super::ServerWorld;
use crate::compute::Compute;
use crate::global::Global;
use crate::players::WorldPlayers;

impl ServerWorld {
    /// Fills this tick's viewers and the players that moved to another chunk (anew), and
    /// updates the players' spectator flags the tracker reads.
    pub(super) fn collect_viewers(&mut self) {
        self.viewers.clear();
        self.moved_viewers.clear();
        let (store, kinds) = self.level.entities.split_kinds();
        for (entity, player) in kinds.players.iter_mut() {
            // What `ServerPlayer.broadcastToPlayer` reads of the player.
            if let Some(mut e) = store.get_mut(entity) {
                let spectator = player.game_mode == GameMode::Spectator;
                e.set_flags(EntityFlags::SPECTATOR, spectator);
                e.set_flags(
                    EntityFlags::CAMERA_ELSEWHERE,
                    spectator && player.connection.camera.is_some(),
                );
                e.set_flags(
                    EntityFlags::VIEW_FILTERED,
                    player.connection.presence.has_told(),
                );
            }
            // `ChunkMap.removeEntity`: a dead player removed at the end of `tickDeath` sees no
            // entities until it respawns.
            if player.survival.removed {
                continue;
            }
            let view_center = player.chunk_view.center;
            self.viewers.push(Viewer {
                entity,
                view_center,
                view_distance: player.chunk_view.view_distance,
                sent_radius: player.connection.chunks.sent_radius(view_center),
            });
            if std::mem::take(&mut player.connection.movement.chunk_move) {
                self.moved_viewers.push(entity);
            }
        }
    }

    /// [`hybrid_world::tracking::TrackerInput::shown`]: whether a plugin told the player to
    /// see the entity with this UUID (`Player.showEntity` / `hideEntity`).
    pub(super) fn shown(
        entities: hybrid_game::entities::TrackerView<'_>,
        viewer: hybrid_world::entity::EntityId,
        uuid: u128,
    ) -> Option<bool> {
        entities.player(viewer)?.connection.presence.told(uuid)
    }

    /// Bukkit's `hideEntity`: `viewer` stops seeing `entity` now (`TrackedEntity.removePlayer`),
    /// nothing of it goes out to that player any more.
    pub(crate) fn stop_showing(&mut self, viewer: EntityId, entity: EntityId) {
        let entities = &mut self.level.entities;
        let tracker = &mut *self.survival.tracker;
        let Some(network_id) = tracker
            .unpair(entities.tracking_parts().1, entity, viewer)
            .or_else(|| entities.unpair_at_entry(entity, viewer))
        else {
            return;
        };
        super::track_events::untrack_viewers(&self.level, &[viewer], entity);
        if let Some(player) = self.level.entities.player(viewer) {
            player.connection.sink.send(&RemoveEntities {
                ids: hybrid_protocol::types::VarIntList(vec![network_id.0]),
            });
        }
    }

    /// Paper's `CraftPlayer.onEntityRemove`: what plugins told the players about an entity goes
    /// with the entity. A player's goes when it quits
    /// ([`crate::player_list::PlayerList::remove`]), not when it changes worlds.
    fn forget_removed(&self) {
        let entities = &self.level.entities;
        let gone = || {
            (entities.store.changes().iter()).filter_map(|change| match change {
                LevelChange::Left(r) if r.kind != hybrid_data::entity::ids::PLAYER => Some(r.uuid),
                _ => None,
            })
        };
        for (_, player) in entities.all_players() {
            let presence = &player.connection.presence;
            if presence.has_told() {
                for uuid in gone() {
                    presence.forget_told(uuid);
                }
            }
        }
    }
}

impl ServerWorld {
    /// The players `entity` is shown to now: those of the last tracker update, or for an
    /// entity added since (`ChunkMap.addEntity` pairs it with the players at once) the players
    /// within its tracking range whose view holds its chunk.
    pub(crate) fn viewers_now(&self, entity: EntityId) -> Vec<EntityId> {
        let seen = self.level.entities.seen_by();
        if seen.tracks(entity) {
            return seen.get(entity).to_vec();
        }
        let ents = &self.level.entities;
        let Some(e) = ents.store.get(entity) else {
            return Vec::new();
        };
        let range = f64::from(self.survival.tracker.range(e.kind()));
        if range <= 0.0 {
            return Vec::new();
        }
        let pos = e.pos();
        #[allow(clippy::cast_possible_truncation, reason = "block coordinates")]
        let chunk =
            hybrid_base::ChunkPos::new((pos.x.floor() as i32) >> 4, (pos.z.floor() as i32) >> 4);
        ents.all_players()
            .filter(|&(id, player)| {
                let view = Viewer {
                    entity: id,
                    view_center: player.chunk_view.center,
                    view_distance: player.chunk_view.view_distance,
                    sent_radius: 0,
                };
                id != entity
                    && !player.survival.removed
                    && view.sees_chunk(chunk)
                    && ents.may_see(id, entity)
                    && ents.store.get(id).is_some_and(|p| {
                        let (dx, dz) = (p.pos().x - pos.x, p.pos().z - pos.z);
                        dx * dx + dz * dz <= range * range
                    })
            })
            .map(|(id, _)| id)
            .collect()
    }
}

impl ServerWorld {
    /// `ChunkMap.tick`: the entity tracker pairs the entities with the players that see them
    /// now, before the entities tick, and sends the spawns and removals.
    pub(super) fn track_entities(
        &mut self,
        compute: &Compute,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        let adopted = self.take_over_entries(global, frame);
        self.entity_updates.clear();
        self.collect_viewers();
        self.fan_out
            .paired_at_entry(&self.level.entities, adopted.iter().map(|(id, _)| id));
        let (entities, seen) = self.level.entities.tracking_parts();
        let input = TrackerInput {
            entities: entities.store,
            viewers: &self.viewers,
            chunk_pending: &|player, chunk| WorldPlayers::chunk_pending(entities, player, chunk),
            moved_viewers: &self.moved_viewers,
            shown: &|viewer, uuid| Self::shown(entities, viewer, uuid),
            update_scale: self.overload.scale,
            threads: compute.phase_threads(),
            fork: &|n, job| compute.for_each(n, job),
        };
        let tracker = &mut *self.survival.tracker;
        adopt(tracker, &input, seen, &adopted, &mut self.entity_updates);
        tracker.update(&input, seen, &mut self.entity_updates);
        self.tracking_events();
        self.forget_removed();
        self.level.entities.store.clear_changes();
        self.send_tracked(compute, global);
        self.survival.deliver_later(&mut self.level, global, frame);
    }

    /// `ChunkMap.sendEntityChanges` after the entities ticked: what they did this tick
    /// (`ServerEntity.sendChanges`, attributes included), then the per-tick sync state resets.
    pub(super) fn send_entity_changes(&mut self, compute: &Compute, global: &Global) {
        let mobs = std::mem::take(&mut self.mobs.cx_mut().speed_instances);
        self.players
            .mob_speed_instances(&self.level.entities, &mobs);
        self.players
            .update_player_attributes(&mut self.level.entities);
        self.players.sprint_attributes(&mut self.level.entities);
        hybrid_game::survival::velocity_events(&mut self.level);
        self.entity_updates.clear();
        let (entities, seen) = self.level.entities.tracking_parts();
        let input = TrackerInput {
            entities: entities.store,
            viewers: &self.viewers,
            chunk_pending: &|player, chunk| WorldPlayers::chunk_pending(entities, player, chunk),
            moved_viewers: &[],
            shown: &|viewer, uuid| Self::shown(entities, viewer, uuid),
            update_scale: self.overload.scale,
            threads: compute.phase_threads(),
            fork: &|n, job| compute.for_each(n, job),
        };
        self.survival
            .tracker
            .send_changes(&input, seen, &mut self.entity_updates);
        self.level.entities.store.clear_sync_flags();
        self.fan_out.attributes = self.players.take_due_attributes(
            &mut self.level.entities,
            self.entity_updates.attributes_due(),
        );
        self.send_tracked(compute, global);
        self.fan_out.attributes.clear();
        self.level.entities.store.clear_forced_data();
        hybrid_game::minecart::steps_sent(
            &mut self.level.entities,
            self.entity_updates.steps_sent(),
        );
    }

    /// Pairs the entities added since the tracker last ran with their viewers and removes
    /// those that left (`ChunkMap.addEntity` and `removeEntity` pair at once), then delivers
    /// what waited for them.
    pub(super) fn pair_entities(
        &mut self,
        compute: &Compute,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        self.pair_changes(compute, global, frame);
        self.survival.deliver_later(&mut self.level, global, frame);
    }

    /// `ChunkMap.addEntity` and `removeEntity` pair at once: the entities the players'
    /// packets and the commands added or removed so far pair before what comes after them.
    pub(crate) fn pair_added(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        if let Some(compute) = self.survival.compute.clone() {
            self.pair_changes(&compute, global, frame);
        }
    }

    /// Pairs the entities added since the tracker last ran and removes those that left (the
    /// store's change log). A tracker that does not pair at once keeps the log for its next
    /// update.
    fn pair_changes(
        &mut self,
        compute: &Compute,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        let adopted = self.take_over_entries(global, frame);
        if !self.level.entities.store.changes().is_empty() && self.survival.tracker.pairs_at_once()
        {
            self.entity_updates.clear();
            self.fan_out
                .paired_at_entry(&self.level.entities, adopted.iter().map(|(id, _)| id));
            let (entities, seen) = self.level.entities.tracking_parts();
            // The players `tickDeath` removed since the viewers were collected.
            self.viewers.retain(|v| {
                entities
                    .player(v.entity)
                    .is_none_or(|p| !p.survival.removed)
            });
            let input = TrackerInput {
                entities: entities.store,
                viewers: &self.viewers,
                chunk_pending: &|player, chunk| {
                    WorldPlayers::chunk_pending(entities, player, chunk)
                },
                moved_viewers: &[],
                shown: &|viewer, uuid| Self::shown(entities, viewer, uuid),
                update_scale: self.overload.scale,
                threads: compute.phase_threads(),
                fork: &|n, job| compute.for_each(n, job),
            };
            let tracker = &mut *self.survival.tracker;
            adopt(tracker, &input, seen, &adopted, &mut self.entity_updates);
            tracker.pair_changes(&input, seen, &mut self.entity_updates);
            self.tracking_events();
            self.forget_removed();
            self.level.entities.store.clear_changes();
            self.send_tracked(compute, global);
        }
    }

    /// Sends the tracker's updates to their viewers.
    fn send_tracked(&mut self, compute: &Compute, global: &Global) {
        WorldPlayers::send_entity_updates(
            &self.level.entities,
            &self.entity_updates,
            compute,
            &mut self.fan_out,
            &global.plugin.packet_tap,
        );
    }
}

/// Lets `tracker` take over the entities whose spawn went out when they entered.
fn adopt(
    tracker: &mut dyn hybrid_world::tracking::EntityTracker,
    input: &TrackerInput<'_>,
    seen: &mut hybrid_world::tracking::SeenBy,
    adopted: &[(EntityId, hybrid_game::entities::Pairing)],
    out: &mut hybrid_world::tracking::TrackerOutput,
) {
    for (id, pairing) in adopted {
        tracker.adopt(input, seen, (*id, &pairing.viewers, &pairing.spawn), out);
    }
}
