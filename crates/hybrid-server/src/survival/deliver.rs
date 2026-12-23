//! Delivery of survival effects to the players that receive them.

use super::{
    Outgoing, PARALLEL_PAIRS, PARALLEL_RECEIVERS, RECEIVERS_PER_PART, Reach, Receiver,
    WorldSurvival, chunk_of, collect_game_events, drops, send_departed,
};
use crate::compute::Compute;
use crate::global::Global;
use drops::spawn_drops;
use hybrid_base::hash::FxHashMap;
use hybrid_base::random::LegacyRandom;
use hybrid_base::{ChunkPos, Vec3};
use hybrid_data::entity::ids;
use hybrid_game::entities::Entities;
use hybrid_game::player::PacketSink;
use hybrid_game::survival::Effect;
use hybrid_protocol::tap::BatchMark;
use hybrid_world::entity::EntityId;
use std::sync::Arc;

impl WorldSurvival {
    /// The players by row and by chunk for the delivery of effects.
    fn build_grid(&mut self, entities: &Entities) {
        for list in self.grid.values_mut() {
            list.clear();
        }
        self.receivers.clear();
        for ((id, player), row) in entities.all_players().zip(0u32..) {
            let pos = entities.store.get(id).map(|e| e.pos());
            if let Some(pos) = pos {
                self.grid.entry(chunk_of(pos)).or_default().push(row);
            }
            self.receivers.push(Receiver {
                view: hybrid_world::tracking::Viewer {
                    entity: id,
                    view_center: player.chunk_view.center,
                    view_distance: player.chunk_view.view_distance,
                    sent_radius: 0,
                },
                pos,
            });
        }
        self.grid.retain(|_, list| !list.is_empty());
    }

    /// What the effects since the last call do besides their packets, at the end of every
    /// entity's tick of the entity phase (and before every delivery): tracking effects of
    /// entities the tracker has not paired yet wait for it, game events join the queue, and
    /// drops (items, experience orbs, mobs) enter the world. The packets of the settled
    /// effects go out with the next [`Self::deliver`].
    pub(crate) fn settle(
        &mut self,
        world: &mut hybrid_game::level::Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        if !self.unsettled(world) {
            return;
        }
        if !world.tracking_effects.is_empty() {
            self.effects.append(&mut world.tracking_effects);
        }
        if self.settled >= self.effects.len() {
            return;
        }
        let (entities, _, _) = world.entity_parts();
        let mut fresh = self.effects.split_off(self.settled);
        // `addEntity` pairs an entity at once: what it does before the tracker paired it
        // waits for that, so its viewers get it after the entity.
        let tracker = &*self.tracker;
        let later = &mut self.later;
        fresh.retain(|effect| {
            let entity = match effect {
                Effect::Tracking { entity, .. }
                | Effect::Damage { entity, .. }
                | Effect::TrackingAt { entity, .. } => *entity,
                _ => return true,
            };
            // One paired at entry goes to the players it was paired with (`pair_now`).
            let waits = !tracker.tracks(entity)
                && entities.store.get(entity).is_some()
                && !entities.paired_at_entry(entity);
            if waits {
                later.push(effect.clone());
            }
            !waits
        });
        // `ServerPlayer.die` → `tellNeutralMobsThatIDied` before the drops: right after the
        // tick that killed the player ([`super::kills::award_now`]).
        super::kills::award_now(world, global, frame, &self.dimension, &mut fresh);
        collect_game_events(&fresh, &mut self.game_events);
        let seeds = world.seeds.clone();
        let spawn = |world: &mut hybrid_game::level::Level, part: &[Effect]| {
            let mut random = world.lend_random();
            world.with_spawn_world(|entities, level, ids| {
                spawn_drops(
                    &seeds,
                    part,
                    entities,
                    level,
                    ids,
                    &mut random,
                    global,
                    frame,
                );
            });
            world.restore_random(random);
        };
        super::kills::spawn_with_deaths(world, global, frame, &self.dimension, &mut fresh, spawn);
        self.effects.append(&mut fresh);
        self.settled = self.effects.len();
    }

    /// Whether [`Self::settle`] has anything to do.
    #[inline]
    pub(crate) fn unsettled(&self, world: &hybrid_game::level::Level) -> bool {
        !world.tracking_effects.is_empty() || self.settled < self.effects.len()
    }

    /// Sends what the survival logic produced to its receivers ([`Self::settle`] first).
    /// Each receiver lookup visits the players near the source only: all players when there
    /// are few, else the chunks in range.
    pub(crate) fn deliver(
        &mut self,
        world: &mut hybrid_game::level::Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        self.settle(world, global, frame);
        if self.effects.is_empty() {
            return;
        }
        let (entities, _, _) = world.entity_parts();
        let effects = std::mem::take(&mut self.effects);
        self.settled = 0;
        self.build_grid(entities);
        let mut out = std::mem::take(&mut self.outgoing);
        out.begin(entities);
        match self.compute.clone().filter(|c| {
            c.phase_threads() > 1
                && self.receivers.len() >= PARALLEL_RECEIVERS
                && effects.len().saturating_mul(self.receivers.len()) >= PARALLEL_PAIRS
        }) {
            Some(compute) => {
                self.deliver_parts(&effects, entities, global, &mut out, &compute);
            }
            None => self.deliver_serial(&effects, entities, global, &mut out),
        }
        out.flush(entities);
        self.outgoing = out;
    }

    /// [`WorldSurvival::deliver`] to a crowd: the packets are framed once on the tick thread,
    /// then parts of the receivers (contiguous rows) pick the packets they get in effect
    /// order, each into its own batches, and queue them, in parallel. Every receiver gets the
    /// same packets in the same order as from [`WorldSurvival::deliver_serial`]. Effects that
    /// reach beyond the packets (messages, deaths) and packets that cannot be framed run on
    /// the tick thread between the parts.
    fn deliver_parts(
        &self,
        effects: &[Effect],
        entities: &mut Entities,
        global: &Global,
        out: &mut Outgoing,
        compute: &Compute,
    ) {
        let mut reaches: Vec<(Reach, usize, usize)> = Vec::new();
        let (mut rows, mut near) = (Vec::new(), Vec::new());
        out.arena.clear();
        let mut built = None;
        for effect in effects {
            let (reach, packet) = match effect {
                Effect::Tracking { .. } | Effect::Damage { .. } | Effect::TrackingAt { .. } => {
                    let Some((entity, pos, with_self)) = tracking(entities, effect) else {
                        continue;
                    };
                    let start = rows.len();
                    self.tracking_rows(entities, entity, pos, &mut near);
                    rows.extend_from_slice(&near);
                    if with_self
                        && entities
                            .store
                            .get(entity)
                            .is_some_and(|s| s.kind() == ids::PLAYER)
                        && let Some(row) = entities.player_row(entity)
                    {
                        rows.push(row);
                    }
                    if rows.len() == start {
                        continue;
                    }
                    rows[start..].sort_unstable();
                    let reach = Reach::Tracking {
                        start,
                        end: rows.len(),
                    };
                    let Some(packet) = tracked_packet(effect, &mut built) else {
                        continue;
                    };
                    (reach, packet)
                }
                Effect::Nearby {
                    pos,
                    range,
                    except,
                    packet,
                } => {
                    let reach = Reach::Nearby {
                        pos: *pos,
                        range: *range,
                        except: *except,
                    };
                    (reach, packet)
                }
                Effect::To { player, packet } if entities.player(*player).is_some() => {
                    match entities.player_row(*player) {
                        Some(row) => (Reach::Row(row), packet),
                        None => continue,
                    }
                }
                Effect::To { player, packet } => {
                    // Not in this world: sent past the batches, which only this world's
                    // players get.
                    send_departed(entities, global, *player, packet);
                    continue;
                }
                Effect::Broadcast(_) | Effect::Died { .. } => {
                    self.run_parts(&reaches, &rows, entities, out, compute);
                    reaches.clear();
                    rows.clear();
                    out.arena.clear();
                    self.deliver_serial(std::slice::from_ref(effect), entities, global, out);
                    out.flush(entities);
                    continue;
                }
                _ => continue,
            };
            out.packet(packet);
            if out.frame.is_empty() {
                // Not framed: on its own after what is batched, like the serial delivery.
                self.run_parts(&reaches, &rows, entities, out, compute);
                reaches.clear();
                rows.clear();
                out.arena.clear();
                self.deliver_serial(std::slice::from_ref(effect), entities, global, out);
                out.flush(entities);
                continue;
            }
            let start = out.arena.len();
            out.arena.extend_from_slice(&out.frame);
            reaches.push((reach, start, out.arena.len()));
        }
        self.run_parts(&reaches, &rows, entities, out, compute);
        out.arena.clear();
    }

    /// The parallel parts of [`WorldSurvival::deliver_parts`] for `reaches` (framed in
    /// `out.arena`, tracking receivers in `rows`): batches and queues the packets of every
    /// receiver.
    fn run_parts(
        &self,
        reaches: &[(Reach, usize, usize)],
        rows: &[u32],
        entities: &Entities,
        out: &mut Outgoing,
        compute: &Compute,
    ) {
        if reaches.is_empty() {
            return;
        }
        let sinks: Vec<&Arc<dyn PacketSink>> = entities
            .all_players()
            .map(|(_, player)| &player.connection.sink)
            .collect();
        let n = sinks.len().min(out.batches.len());
        let Outgoing {
            threshold,
            arena,
            batches,
            ..
        } = out;
        let (threshold, arena) = (*threshold, &*arena);
        let (grid, receivers, tracking) = (&self.grid, &self.receivers, rows);
        compute.parts(&mut batches[..n], RECEIVERS_PER_PART, |offset, part| {
            let rows = offset..offset + part.len();
            let mut near = Vec::new();
            let mut add = |row: u32, frame: &[u8]| {
                if let Some(batch) = (row as usize)
                    .checked_sub(offset)
                    .and_then(|i| part.get_mut(i))
                {
                    batch.extend_from_slice(frame);
                }
            };
            for &(reach, start, end) in reaches {
                let frame = &arena[start..end];
                match reach {
                    Reach::Tracking { start, end } => {
                        let list = tracking.get(start..end).unwrap_or_default();
                        let from = list.partition_point(|&r| (r as usize) < rows.start);
                        let to = list.partition_point(|&r| (r as usize) < rows.end);
                        for &row in list.get(from..to).unwrap_or_default() {
                            add(row, frame);
                        }
                    }
                    Reach::Nearby { pos, range, except } => {
                        near_rows(grid, receivers.len(), pos, range, &mut near);
                        for &row in &near {
                            if !rows.contains(&(row as usize)) {
                                continue;
                            }
                            let Some(&Receiver {
                                view,
                                pos: Some(at),
                            }) = receivers.get(row as usize)
                            else {
                                continue;
                            };
                            if Some(view.entity) == except {
                                continue;
                            }
                            let d = at - pos;
                            if d.x * d.x + d.y * d.y + d.z * d.z < range * range {
                                add(row, frame);
                            }
                        }
                    }
                    Reach::Row(row) => add(row, frame),
                }
            }
            for (i, batch) in part.iter_mut().enumerate() {
                if batch.is_empty() {
                    continue;
                }
                let frames = std::mem::take(batch);
                if let Some(sink) = sinks.get(offset + i) {
                    sink.send_batch(frames, threshold, BatchMark::UNKNOWN);
                }
            }
        });
    }

    /// Delivers the tracking effects that waited for the tracker to pair their entities
    /// (after it ran); those of entities it did not pair are dropped like Vanilla's of an
    /// entity nobody tracks.
    pub(crate) fn deliver_later(
        &mut self,
        world: &mut hybrid_game::level::Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        if !self.later.is_empty() {
            let mut later = std::mem::take(&mut self.later);
            let tracker = &*self.tracker;
            later.retain(|effect| match effect {
                Effect::Tracking { entity, .. }
                | Effect::Damage { entity, .. }
                | Effect::TrackingAt { entity, .. } => tracker.tracks(*entity),
                _ => false,
            });
            // They were settled when they started to wait.
            self.settled += later.len();
            later.append(&mut self.effects);
            self.effects = later;
        }
        self.deliver(world, global, frame);
    }

    /// The rows of the players that get a tracking effect of `entity` at `pos` but `entity`
    /// itself (`sendToTrackingPlayers`): those that saw it at the last tracker update, or for
    /// an entity added since (`ChunkMap.addEntity` pairs it at once) the players within its
    /// tracking range whose view holds its chunk.
    fn tracking_rows(&self, entities: &Entities, entity: EntityId, pos: Vec3, out: &mut Vec<u32>) {
        out.clear();
        let seen = entities.seen_by();
        let paired = if seen.tracks(entity) {
            Some(seen.get(entity))
        } else {
            entities.pair_now(entity)
        };
        if let Some(seen_by) = paired {
            out.extend(
                seen_by
                    .iter()
                    .filter(|&&viewer| viewer != entity)
                    .filter_map(|&viewer| entities.player_row(viewer)),
            );
            return;
        }
        let range = match entities.store.get(entity) {
            Some(e) => self.tracker.range(e.kind()),
            None => self.player_range,
        };
        if range <= 0 {
            return;
        }
        let (range, chunk) = (f64::from(range), chunk_of(pos));
        near_rows(&self.grid, self.receivers.len(), pos, range, out);
        out.retain(|&row| {
            self.receivers.get(row as usize).is_some_and(|r| {
                let Some(at) = r.pos else {
                    return false;
                };
                let d = at - pos;
                r.view.entity != entity
                    && r.view.sees_chunk(chunk)
                    && entities.may_see(r.view.entity, entity)
                    && d.x * d.x + d.z * d.z <= range * range
            })
        });
    }

    /// [`WorldSurvival::deliver`] on the tick thread, effect by effect.
    fn deliver_serial(
        &self,
        effects: &[Effect],
        entities: &mut Entities,
        global: &Global,
        out: &mut Outgoing,
    ) {
        let mut receivers = Vec::new();
        let mut built = None;
        for effect in effects {
            match effect {
                Effect::Tracking { .. } | Effect::Damage { .. } | Effect::TrackingAt { .. } => {
                    let Some((entity, pos, with_self)) = tracking(entities, effect) else {
                        continue;
                    };
                    self.tracking_rows(entities, entity, pos, &mut receivers);
                    if receivers.is_empty() && !with_self {
                        continue;
                    }
                    let Some(packet) = tracked_packet(effect, &mut built) else {
                        continue;
                    };
                    out.packet(packet);
                    for &row in &receivers {
                        out.send_row(entities, row, packet);
                    }
                    if with_self {
                        out.send(entities, entity, packet);
                    }
                }
                Effect::Nearby {
                    pos,
                    range,
                    except,
                    packet,
                } => {
                    near_rows(
                        &self.grid,
                        self.receivers.len(),
                        *pos,
                        *range,
                        &mut receivers,
                    );
                    out.packet(packet);
                    for &row in &receivers {
                        let Some(&Receiver {
                            view,
                            pos: Some(at),
                        }) = self.receivers.get(row as usize)
                        else {
                            continue;
                        };
                        if Some(view.entity) == *except {
                            continue;
                        }
                        let d = at - *pos;
                        if d.x * d.x + d.y * d.y + d.z * d.z < range * range {
                            out.send_row(entities, row, packet);
                        }
                    }
                }
                Effect::Broadcast(message) => {
                    out.flush(entities);
                    global
                        .roster
                        .players
                        .broadcast_system((**message).clone(), false, None);
                }
                Effect::Died {
                    victim,
                    removed_victim,
                    killer,
                    killer_kind,
                    message,
                } => {
                    out.flush(entities);
                    // Its world part ran when it settled ([`Self::settle`]).
                    let killed = crate::scoreboard::died(
                        &global.parts(),
                        &|m| log::info!("System chat: {}", global.edge.english(m)),
                        entities,
                        *victim,
                        *removed_victim,
                        (*killer, *killer_kind),
                        message.as_deref(),
                    );
                    if let Some(killed) = killed {
                        crate::scoreboard::award_killed(entities, killed);
                    }
                }
                Effect::To { player, packet } => {
                    if entities.player(*player).is_none() {
                        send_departed(entities, global, *player, packet);
                        continue;
                    }
                    out.packet(packet);
                    out.send(entities, *player, packet);
                }
                Effect::DropItem { .. }
                | Effect::Experience { .. }
                | Effect::SpawnMob { .. }
                | Effect::GameEvent { .. }
                | Effect::PearlsVanish(_)
                | Effect::RespawnShoulder { .. }
                | Effect::DyingPose(_)
                | Effect::DeathStats(_)
                | Effect::DyingVelocity { .. }
                | Effect::RocketElsewhere(_) => {}
            }
        }
    }
}

/// The rows of the receivers near `pos`: all of them when there are few, else those of the
/// chunks in range.
fn near_rows(
    grid: &FxHashMap<ChunkPos, Vec<u32>>,
    receivers: usize,
    pos: Vec3,
    range: f64,
    out: &mut Vec<u32>,
) {
    out.clear();
    let r = (range / 16.0).ceil() as i32 + 1;
    let side = usize::try_from(2 * r + 1).unwrap_or(usize::MAX);
    if receivers <= side.saturating_mul(side) {
        out.extend((0u32..).take(receivers));
        return;
    }
    let c = chunk_of(pos);
    for x in c.x - r..=c.x + r {
        for z in c.z - r..=c.z + r {
            if let Some(list) = grid.get(&ChunkPos::new(x, z)) {
                out.extend_from_slice(list);
            }
        }
    }
}

/// The source of a tracking effect: the entity, where it is and whether it gets the packet
/// itself; `None` for an entity gone before the delivery.
fn tracking(entities: &Entities, effect: &Effect) -> Option<(EntityId, Vec3, bool)> {
    match effect {
        Effect::Tracking {
            entity, with_self, ..
        }
        | Effect::Damage {
            entity, with_self, ..
        } => entities
            .store
            .get(*entity)
            .map(|source| (*entity, source.pos(), *with_self)),
        Effect::TrackingAt { entity, pos, .. } => Some((*entity, *pos, false)),
        _ => None,
    }
}

/// The packet of a tracking effect, a hit's `damage_event` encoded into `built` now.
fn tracked_packet<'a>(
    effect: &'a Effect,
    built: &'a mut Option<Arc<hybrid_protocol::SharedPacket>>,
) -> Option<&'a Arc<hybrid_protocol::SharedPacket>> {
    match effect {
        Effect::Tracking { packet, .. } | Effect::TrackingAt { packet, .. } => Some(packet),
        Effect::Damage { packet, .. } => {
            Some(built.insert(hybrid_protocol::SharedPacket::of(packet)))
        }
        _ => None,
    }
}

/// Effects of a command, delivered by looking at all players of the world.
/// `random` is the level random.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(super) fn deliver_simple(
    seeds: &hybrid_game::seeds::Seeds,
    effects: &[Effect],
    entities: &mut Entities,
    level: Option<&hybrid_game::level::Level>,
    network_ids: &hybrid_world::entity::NetworkIds,
    random: &mut LegacyRandom,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
) {
    let mut built = None;
    for effect in effects {
        match effect {
            Effect::Tracking { .. } | Effect::Damage { .. } | Effect::TrackingAt { .. } => {
                let Some((entity, pos, with_self)) = tracking(entities, effect) else {
                    continue;
                };
                let Some(packet) = tracked_packet(effect, &mut built) else {
                    continue;
                };
                let chunk = chunk_of(pos);
                // Those the tracker paired it with, else those whose view holds its chunk.
                let seen = entities.seen_by();
                let paired = if seen.tracks(entity) {
                    Some(seen.get(entity))
                } else {
                    entities.pair_now(entity)
                };
                for (id, p) in entities.all_players() {
                    let sees = paired.map(|viewers| viewers.contains(&id));
                    let sees = sees.unwrap_or_else(|| {
                        hybrid_world::tracking::Viewer {
                            entity: id,
                            view_center: p.chunk_view.center,
                            view_distance: p.chunk_view.view_distance,
                            sent_radius: 0,
                        }
                        .sees_chunk(chunk)
                    });
                    if (id == entity && with_self) || (id != entity && sees) {
                        p.connection.sink.send_shared(packet);
                    }
                }
            }
            Effect::Nearby {
                pos,
                range,
                except,
                packet,
            } => {
                for (id, p) in entities.all_players() {
                    if Some(id) == *except {
                        continue;
                    }
                    if let Some(e) = entities.store.get(id) {
                        let d = e.pos() - *pos;
                        if d.x * d.x + d.y * d.y + d.z * d.z < range * range {
                            p.connection.sink.send_shared(packet);
                        }
                    }
                }
            }
            Effect::Broadcast(message) => {
                global
                    .roster
                    .players
                    .broadcast_system((**message).clone(), false, None);
            }
            Effect::Died {
                victim,
                removed_victim,
                killer,
                killer_kind,
                message,
            } => {
                let killed = crate::scoreboard::died(
                    &global.parts(),
                    &|m| log::info!("System chat: {}", global.edge.english(m)),
                    entities,
                    *victim,
                    *removed_victim,
                    (*killer, *killer_kind),
                    message.as_deref(),
                );
                if let Some(killed) = killed {
                    crate::scoreboard::award_killed(entities, killed);
                }
            }
            Effect::To { player, packet } => {
                if let Some(p) = entities.player(*player) {
                    p.connection.sink.send_shared(packet);
                } else {
                    send_departed(entities, global, *player, packet);
                }
            }
            Effect::DropItem { .. }
            | Effect::Experience { .. }
            | Effect::SpawnMob { .. }
            | Effect::GameEvent { .. }
            | Effect::PearlsVanish(_)
            | Effect::RespawnShoulder { .. }
            | Effect::DyingPose(_)
            | Effect::DeathStats(_)
            | Effect::DyingVelocity { .. }
            | Effect::RocketElsewhere(_) => {}
        }
    }
    spawn_drops(
        seeds,
        effects,
        entities,
        level,
        network_ids,
        random,
        global,
        frame,
    );
}

#[cfg(test)]
mod tests {
    use hybrid_base::slot_map::{RawKey, SlotKey};
    use hybrid_protocol::packets::play::clientbound::DamageEvent;
    use hybrid_protocol::sets::ClientboundPlay;

    /// A hit's `damage_event` kept unencoded until the delivery goes out byte for byte as
    /// Vanilla's (`cargo xtask vectors`), with the fields of the hit.
    #[test]
    fn a_damage_effect_is_delivered_as_vanillas_packet() {
        let vanilla: &[u8] =
            include_bytes!("../../../hybrid-protocol/tests/vectors/play/damage_event.bin");
        let Ok(ClientboundPlay::DamageEvent(packet)) = ClientboundPlay::decode(vanilla) else {
            panic!("vector is no damage_event");
        };
        let entity = hybrid_world::entity::EntityId::from_raw(
            RawKey::from_bits(1 << 32 | 1).expect("live key"),
        );
        let effect = super::Effect::Damage {
            entity,
            with_self: false,
            packet: DamageEvent { ..packet },
        };
        let mut built = None;
        let sent = super::tracked_packet(&effect, &mut built).expect("a tracking effect");
        assert_eq!(sent.body(), vanilla);
    }
}
