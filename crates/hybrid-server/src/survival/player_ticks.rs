//! The players' ticks of a world (`ServerPlayer.doTick` in the connection tick).

use hybrid_base::BlockPos;
use hybrid_game::entities::Entities;
use hybrid_game::level::BlockEntity;
use hybrid_game::portal::PortalKind;
use hybrid_game::survival::{self, Effect, Env, TickResult};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::RemoveEntities;
use hybrid_protocol::types::VarIntList;
use hybrid_world::entity::EntityId;

use super::{WorldBlocks, WorldSurvival, raining_at};
use crate::compute::Compute;
use crate::global::Global;

/// What the players' ticks ask of the blocks, worked out ahead into `out` (by player row), in
/// parallel against the blocks as they are now ([`player::PlayerAhead`]); each player's tick
/// takes an answer only for the same question while the blocks are unchanged.
fn work_ahead(
    compute: &Compute,
    entities: &Entities,
    world: survival::AheadWorld<'_>,
    out: &mut Vec<survival::PlayerAhead>,
) {
    let store = &entities.store;
    let (ids, rows) = entities.kinds().players.rows();
    out.resize_with(rows.len(), Default::default);
    compute.parts(out, crate::players::AHEAD_PART, |offset, part| {
        let mut solid = Vec::new();
        for (out, (id, player)) in part
            .iter_mut()
            .zip(ids[offset..].iter().zip(&rows[offset..]))
        {
            let Some(e) = store.get(*id) else {
                out.inside.clear();
                continue;
            };
            survival::server_step_solids(entities, *id, &mut solid);
            out.work_out(world, &e, player, &solid);
        }
    });
}

/// What the players' tick asks of the world's portals.
#[derive(Debug, Default)]
pub(crate) struct PortalRequests {
    /// Players that go through a portal now: the portal and the block it entered.
    pub(crate) travels: Vec<(EntityId, PortalKind, BlockPos)>,
    /// Gateways that took a player this tick and start their cooldown.
    pub(crate) gateways: Vec<BlockPos>,
}

/// The entities between the steps of a player's tick (`env.lend` is set while players tick).
#[allow(clippy::expect_used, reason = "`env.lend` is set while players tick")]
fn lent<R>(env: &mut Env<'_>, f: impl FnOnce(&mut Entities, &mut Env<'_>) -> R) -> R {
    let lend = env.lend.take().expect("the players' world is lent");
    let r = f(lend.entities(), env);
    env.lend = Some(lend);
    r
}

impl WorldSurvival {
    /// `ServerPlayer.doTick` of every player, in the connection tick. Players whose death
    /// animation ended or whose end credits started disappear for the others; players going
    /// through portals and the gateways they entered go to `portals`.
    pub(crate) fn do_tick(
        &mut self,
        level: &mut hybrid_game::level::Level,
        cx: &mut hybrid_game::mob::MobContext,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        portals: &mut PortalRequests,
    ) {
        if level.entities.no_players() {
            self.tick_without_players(level, global, frame);
        } else {
            self.tick_players(level, cx, global, frame, dimension, portals, None);
        }
    }

    /// The rest of the tick of the player `id`, which a portal just brought to this world
    /// (`player::tick_after_portal`).
    pub(crate) fn finish_portal_tick(
        &mut self,
        level: &mut hybrid_game::level::Level,
        cx: &mut hybrid_game::mob::MobContext,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        id: EntityId,
    ) {
        self.tick_players(
            level,
            cx,
            global,
            frame,
            dimension,
            &mut PortalRequests::default(),
            Some(id),
        );
    }

    /// [`Self::tick_players`] of a world without players: no player ticks, and nothing to
    /// work ahead for.
    fn tick_without_players(
        &mut self,
        world: &mut hybrid_game::level::Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
    ) {
        let level_data = world.game_data_arc().cloned();
        self.ticking.clear();
        if !self.ahead.is_empty() {
            self.ahead = Vec::new();
        }
        crate::scoreboard::update_criteria(
            level_data.as_deref(),
            &global.parts(),
            &mut world.entities,
        );
        self.deliver(world, global, frame);
    }

    /// [`Self::do_tick`], or with `arrived` only the rest of that player's tick.
    #[allow(
        clippy::too_many_arguments,
        reason = "shared state and frame are separate parameters"
    )]
    fn tick_players(
        &mut self,
        world_mut: &mut hybrid_game::level::Level,
        cx: &mut hybrid_game::mob::MobContext,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        dimension: &str,
        portals: &mut PortalRequests,
        arrived: Option<EntityId>,
    ) {
        let mut ahead = std::mem::take(&mut self.ahead);
        if arrived.is_none()
            && let Some(compute) = self
                .compute
                .as_ref()
                .filter(|c| crate::players::works_ahead(c, world_mut.entities.player_count()))
        {
            let blocks = WorldBlocks(&world_mut.chunks);
            let world = survival::AheadWorld {
                blocks: &blocks,
                facts: &global.world.level.block_facts,
                border: Some(&world_mut.border),
            };
            work_ahead(compute, &world_mut.entities, world, &mut ahead);
        } else if !ahead.is_empty() {
            ahead = Vec::new();
        }
        let mut ids = std::mem::take(&mut self.ticking);
        ids.clear();
        ids.extend(
            world_mut
                .entities
                .all_players()
                .map(|(id, _)| id)
                .filter(|&id| arrived.is_none_or(|a| a == id)),
        );
        let mut removed = std::mem::take(&mut self.scratch);
        let level = &global.world.level;
        let values = std::sync::Arc::clone(&world_mut.values);
        // The players' `pushEntities` and `touch` see the level without its entities, as the
        // mob ticks do.
        let mut ents = std::mem::take(&mut world_mut.entities);
        let mut random = world_mut.lend_random();
        {
            let world: &hybrid_game::level::Level = world_mut;
            let (chunks, block_entities) = (&world.chunks, &world.block_entities);
            let blocks = WorldBlocks(chunks);
            let (weather, climate) = (self.weather, self.climate.clone());
            let raining = |pos| raining_at(chunks, climate.as_deref(), &weather, pos);
            let hooks = crate::plugins::hooks(global, dimension);
            let names =
                |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
            let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
            // `EndGatewayBlock.entityInside`: a gateway takes a player unless it cools down,
            // then starts its cooldown (applied after the tick, seen at once by the others).
            let gateways = &mut portals.gateways;
            let mut enter_gateway = |pos: BlockPos| {
                let ready = matches!(
                    block_entities.get(pos),
                    Some(BlockEntity::EndGateway(gateway)) if !gateway.is_cooling_down()
                ) && !gateways.contains(&pos);
                if ready {
                    gateways.push(pos);
                }
                ready
            };
            // The plugins' damage and death events of a ticking player see the world.
            let mut spares = self.lend_spares.take();
            {
                let mut lend = survival::PlayerLend::new(
                    world.game_data(),
                    Some(world),
                    &mut ents,
                    &hooks,
                    &mut spares,
                );
                let mut env = self.env(
                    world_mut.game_data(),
                    &world_mut.seeds,
                    &mut random,
                    level,
                    &values,
                    &blocks,
                    &raining,
                    dimension,
                    &mut enter_gateway,
                    &hooks,
                    &names,
                    &teams,
                );
                env.level = Some(world);
                env.border = Some(&world.border);
                env.ahead = &ahead;
                env.lend = Some(&mut lend);
                let mut solids = Vec::new();
                for &id in &ids {
                    match tick_player(&mut env, world, cx, id, arrived.is_some(), &mut solids) {
                        Some(TickResult::Remove | TickResult::Credits) => removed.push(id),
                        Some(TickResult::Portal(kind, entry)) => {
                            portals.travels.push((id, kind, entry));
                        }
                        Some(TickResult::Alive) | None => {}
                    }
                }
            }
            self.lend_spares = spares;
        }
        world_mut.entities = ents;
        world_mut.restore_random(random);
        self.ticking = ids;
        self.ahead = ahead;
        self.finish_player_ticks(world_mut, global, frame, &mut removed);
        self.scratch = removed;
    }

    /// The end of the players' ticks: the players in `removed` leave
    /// the others' view, the scoreboard criteria update and the effects are delivered.
    fn finish_player_ticks(
        &mut self,
        world: &mut hybrid_game::level::Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        removed: &mut Vec<EntityId>,
    ) {
        let level_data = world.game_data_arc().cloned();
        let mut seen = Vec::new();
        for id in removed.drain(..) {
            // `setRemoved(KILLED)`; a player that won the game stays as it is.
            if (world.entities.player(id)).is_some_and(|p| p.survival.removed) {
                world.leave_removed(id);
            }
            // `ChunkMap.removeEntity` → `TrackedEntity.removePlayer`: everything the player saw
            // leaves its view (the viewers drop it without packets from now on).
            seen.clear();
            self.tracker.seen_of(id, &mut seen);
            crate::world::untrack_seen(world, id, &seen);
            if crate::world::untrack_viewers(world, world.entities.seen_by().get(id), id) {
                self.untracked_dead.push(id);
            }
            if !seen.is_empty() {
                self.effects.push(Effect::To {
                    player: id,
                    packet: SharedPacket::of(&RemoveEntities {
                        ids: VarIntList(seen.iter().map(|n| n.0).collect()),
                    }),
                });
            }
            // `remove(KILLED)`: the entity leaves the others' view; the player itself stays
            // until it respawns.
            if let Some(entity) = world.entities.store.get(id) {
                self.effects.push(Effect::Tracking {
                    entity: id,
                    with_self: false,
                    packet: SharedPacket::of(&RemoveEntities {
                        ids: VarIntList(vec![entity.network_id().0]),
                    }),
                });
            }
            // `updatePlayerStatus(false)` → `applyChunkTrackingView(EMPTY)`: the player tracks
            // no chunk until it respawns, so it gets no block, light or block entity updates
            // and no chunks; `dropChunk` sends a dead player no forget packets.
            if let Some(player) = world.entities.player_mut(id) {
                player.connection.chunks.reset();
            }
        }
        crate::scoreboard::update_criteria(
            level_data.as_deref(),
            &global.parts(),
            &mut world.entities,
        );
        self.deliver(world, global, frame);
    }
}

/// One player's `doTick` (with `after_portal`, the rest of it after a portal brought the
/// player here): the base tick with the effects, `updatingUsingItem`, `aiStep` with
/// `pushEntities` and `touch`, and the end of the tick. `None` when the player is gone.
fn tick_player(
    env: &mut Env<'_>,
    world: &hybrid_game::level::Level,
    cx: &mut hybrid_game::mob::MobContext,
    id: EntityId,
    after_portal: bool,
    solids: &mut Vec<hybrid_base::Aabb>,
) -> Option<TickResult> {
    if let Some(lend) = env.lend.as_deref_mut() {
        survival::forget_last_hurt_by_mob(lend.entities(), id, !after_portal);
    }
    // The base tick with the effects.
    let base = survival::with_player(env, id, |entity, data, env| {
        if after_portal {
            std::ops::ControlFlow::Continue(survival::base_tick_after_portal(entity, data, env))
        } else {
            survival::do_tick_base(entity, data, env)
        }
    })?;
    let result = match base {
        std::ops::ControlFlow::Break(result) => result,
        std::ops::ControlFlow::Continue(result) => {
            // `updatingUsingItem`, then `aiStep` and the rest of the tick.
            lent(env, |entities, env| {
                hybrid_game::player::using::tick(entities, env, id);
                survival::server_step_solids(entities, id, solids);
                survival::note_vehicle_movement(entities, id);
            });
            let result = survival::with_player(env, id, |entity, data, env| {
                survival::do_tick_ai(entity, data, env, result, solids)
            })?;
            // `pushEntities` and `touch` at the end of the player's `aiStep`; the world picks
            // up items, arrows and orbs in the connection tick.
            let riptide = lent(env, |entities, env| {
                hybrid_game::mob::player_ai_step_end(world, entities, env, cx, id, |_, _| {});
                entities.plugin_riptide(id)
            });
            survival::with_player(env, id, |entity, data, env| {
                tick_end(entity, data, env, result, riptide)
            })?
        }
    };
    // A death protection used in the tick teleports (`teleport_randomly`).
    lent(env, |entities, env| {
        hybrid_game::player::apply_pending_teleports(entities, env, id);
    });
    Some(result)
}

/// `player::do_tick_end` with Bukkit's `EntityPoseChangeEvent` when the player's pose changed.
fn tick_end(
    entity: &mut hybrid_world::entity::EntityMut<'_>,
    data: &mut hybrid_game::player::PlayerData,
    env: &mut Env<'_>,
    result: TickResult,
    riptide: bool,
) -> TickResult {
    let before = entity.as_ref().pose();
    let result = survival::do_tick_end(entity, data, env, result, riptide);
    let pose = entity.as_ref().pose();
    let action = hybrid_game::gameplay_actions::action::POSE_CHANGE;
    if pose != before && hybrid_game::gameplay_actions::wants(env.hooks, action) {
        let uuid = entity.as_ref().uuid();
        survival::event_world(env, entity, data, |hooks, world| {
            hybrid_game::gameplay_actions::player_pose_changed(hooks, world, uuid, pose);
        });
    }
    result
}
