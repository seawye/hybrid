//! Sending players and entities through portals, respawns and cross-world teleports.

use super::super::{ServerWorld, TickContext, WorldId};
use super::{
    END, EntityTraveller, EntityWaiting, HandOver, KEEP_MOTION_AND_ROTATION, NETHER, OVERWORLD,
    Route, Traveller, Waiting, arrival_area, is_nether, landing, placement, respawn_dimension,
};
use crate::dimensions::Environment;
use crate::global::Global;
use crate::player_list::Uuid;
use landing::Landing;
use placement::{containing, size, valid_destination};
use hybrid_base::{BlockPos, Vec3};
use hybrid_game::mob;
use hybrid_game::portal::{self, PortalKind, TravelRequest};
use hybrid_game::survival::Rule;
use hybrid_protocol::packets::play::clientbound::{RemoveEntities, relative};
use hybrid_world::chunks::FULL_LEVEL;
use hybrid_world::entity::EntityId;
use std::sync::Arc;

impl ServerWorld {
    /// `handlePortal`'s teleport: the player `id` went through `kind` at `entry`.
    pub(crate) fn enter_portal(
        &mut self,
        ctx: &mut TickContext<'_>,
        id: EntityId,
        kind: PortalKind,
        entry: BlockPos,
    ) {
        if kind == PortalKind::Gateway {
            self.enter_gateway(id, entry);
            return;
        }
        if let Some((target, route)) = self.portal_route(ctx.global, id, kind, entry) {
            let Some((target, route)) = self.portal_event(ctx.global, id, kind, target, route)
            else {
                return;
            };
            // Vanilla handles a player's portal in its connection tick (`ServerPlayer.doTick`),
            // after every level ticked: it arrives after the world phase.
            self.send_away(ctx, id, target, route, true);
        }
    }

    /// The plugins' portal event (`hybrid_abi::events::event::ENTITY_PORTAL`) of `id` about to go
    /// through `kind` into `target` by `route`: `None` when a plugin cancelled it, else the
    /// world and route, which a handler may point elsewhere, also into another world (the exit
    /// portal search starts there, or the entity lands there). Without listeners one branch.
    fn portal_event(
        &self,
        global: &Global,
        id: EntityId,
        kind: PortalKind,
        target: WorldId,
        route: Route,
    ) -> Option<(WorldId, Route)> {
        let Some(hooks) = self
            .level
            .hooks_for(hybrid_game::hooks::EventKind::EntityPortal)
        else {
            return Some((target, route));
        };
        let entity = self.level.entities.store.get(id)?;
        let rot = entity.rot();
        let to = match &route {
            // `getExitPortal`: the block of the scaled position, where the search starts.
            Route::NetherPortal { scaled, .. } => {
                let p = containing(*scaled);
                Vec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z))
            }
            Route::EndPlatform => {
                let p = portal::END_SPAWN_POINT;
                Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5)
            }
            Route::Spawn => {
                let p = containing(self.players.level.spawn.0);
                Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5)
            }
            _ => return Some((target, route)),
        };
        let code = match kind {
            PortalKind::Nether => hybrid_abi::events::portal_kind::NETHER,
            PortalKind::End => hybrid_abi::events::portal_kind::END,
            PortalKind::Gateway => hybrid_abi::events::portal_kind::END_GATEWAY,
        };
        let mut ev = hybrid_game::hooks::Event {
            entity: entity.uuid(),
            entity_type: entity.kind().name().to_owned(),
            cause: code,
            from: hybrid_game::hooks::Place::looking(entity.pos(), rot.y_rot, rot.x_rot),
            to: hybrid_game::hooks::Place {
                world: (target != self.id).then_some(u32::from(target.0)),
                ..hybrid_game::hooks::Place::at(to)
            },
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::EntityPortal)
        };
        hooks.event(hybrid_game::hooks::HookWorld::of(&self.level), &mut ev);
        if ev.cancelled {
            return None;
        }
        let new_target = match ev.to.world {
            None => self.id,
            Some(w) => crate::commands::exec::plugin_world(&global.parts(), w).unwrap_or(target),
        };
        let new = ev.to.vec();
        if (new == to && new_target == target) || !valid_destination(new) {
            return Some((target, route));
        }
        Some((
            new_target,
            match route {
                Route::NetherPortal { approx, entry, .. } => Route::NetherPortal {
                    scaled: new,
                    approx,
                    to_nether: is_nether(global, new_target),
                    entry,
                },
                _ if entity.kind() == hybrid_data::entity::ids::PLAYER => Route::Command {
                    pos: new,
                    y_rot: rot.y_rot,
                    x_rot: rot.x_rot,
                    keep_rotation: false,
                },
                // Entities keep their motion and rotation (see `place_entity`).
                _ => Route::Command {
                    pos: new,
                    y_rot: 0.0,
                    x_rot: 0.0,
                    keep_rotation: false,
                },
            },
        ))
    }

    /// Where the entity `id` goes through the nether or end portal `kind` at `entry`
    /// (`getPortalDestination` up to the new world): `None` if it may not.
    fn portal_route(
        &self,
        global: &Global,
        id: EntityId,
        kind: PortalKind,
        entry: BlockPos,
    ) -> Option<(WorldId, Route)> {
        match kind {
            PortalKind::Nether => {
                let target = if is_nether(global, self.id) {
                    OVERWORLD
                } else {
                    NETHER
                };
                // `isAllowedToEnterPortal`.
                if target == NETHER
                    && !global
                        .world
                        .level
                        .rules()
                        .bool(Rule::ALLOW_ENTERING_NETHER_USING_PORTALS)
                {
                    return None;
                }
                let entity = self.level.entities.store.get(id)?;
                let (pos, (width, height)) = (entity.pos(), size(&entity.aabb()));
                let mut entry = portal::entry_portal(&self.level, entry, pos, width, height);
                // `getRelativePortalPosition` of living entities, minecarts and boats: they
                // arrive in the middle of the exit portal's depth
                // (`resetForwardDirectionOfRelativePortalPosition`).
                let kind = entity.kind();
                if hybrid_game::block::is_living(kind)
                    || hybrid_game::block::is_minecart(kind)
                    || hybrid_game::vehicle::BoatKind::of(kind).is_some()
                {
                    entry.offset.z = 0.0;
                }
                let types = &global.world.dimensions;
                let (from, to) = (types.facts(self.id)?, types.facts(target)?);
                // `DimensionType.getTeleportationScale`.
                let scale = from.coordinate_scale / to.coordinate_scale;
                let route = Route::NetherPortal {
                    scaled: Vec3::new(pos.x * scale, pos.y, pos.z * scale),
                    approx: BlockPos::new(0, 0, 0),
                    to_nether: target == NETHER,
                    entry,
                };
                Some((target, route))
            }
            // `EndPortalBlock.getPortalDestination`: out of the End to the respawn dimension,
            // else into the End. Extra worlds lead to the default world's dimensions by their
            // environment (Bukkit's `getTypeKey`).
            PortalKind::End
                if global
                    .world
                    .dimensions
                    .extra_environment(self.id)
                    .map_or(self.id == END, |e| e == Environment::TheEnd) =>
            {
                // `ServerPlayer.findRespawnPositionAndUseSpawnBlock`: a player goes to the world
                // of its respawn position; others (and players without one) to the dimension of
                // the world's respawn data (`findRespawnDimension`).
                let target = self
                    .level
                    .entities
                    .player(id)
                    .and_then(|p| p.survival.respawn.as_ref())
                    .and_then(|r| global.world.dimensions.world(&r.dimension))
                    .unwrap_or_else(|| respawn_dimension(global).0);
                Some((target, Route::Spawn))
            }
            PortalKind::End => Some((END, Route::EndPlatform)),
            PortalKind::Gateway => None,
        }
    }

    /// `handlePortal`'s teleport of an entity besides players through a nether or end portal
    /// (`teleportCrossDimension`): it leaves this world with its stored data, without its
    /// passengers, and arrives in the other one. Returns whether it went.
    fn send_entity(
        &mut self,
        ctx: &mut TickContext<'_>,
        id: EntityId,
        kind: PortalKind,
        entry: BlockPos,
    ) -> bool {
        let Some((target, route)) = self.portal_route(ctx.global, id, kind, entry) else {
            return false;
        };
        // `ThrownEnderpearl.canTeleport`: out of the End to the overworld only once its
        // player owner has seen the credits.
        if self.id == END && target == OVERWORLD {
            let entities = &self.level.entities;
            if entities.missile(id).is_some_and(|d| {
                d.kind == hybrid_game::mob::MissileKind::EnderPearl
                    && hybrid_game::mob::resolve_owner(entities, d.owner, d.owner_uuid)
                        .and_then(|o| entities.player(o))
                        .is_some_and(|p| !p.survival.portal.seen_credits)
            }) {
                return false;
            }
        }
        let Some((target, route)) = self.portal_event(ctx.global, id, kind, target, route) else {
            return false;
        };
        let Some(entity) = self.level.entities.store.get(id) else {
            return false;
        };
        let (width, height) = size(&entity.aabb());
        // `teleportCrossDimension`: `ejectPassengers` first. In the portal they stay where
        // they are (`dismountVehicle`), a player by a teleport its client still sees in this
        // world; their offset to the vehicle from there carries over.
        let old_passengers = self.level.entities.passengers_of(id).to_vec();
        if !old_passengers.is_empty() {
            let dimension = self.dimension.clone();
            crate::survival::WorldSurvival::with_entities(
                &mut self.level,
                ctx.global,
                ctx.frame,
                &dimension,
                |_, ents, env, _| hybrid_game::riding::eject_passengers(ents, env, id),
            );
        }
        let Some(mut nbt) = self.level.save_entity(id) else {
            return false;
        };
        nbt.remove("Passengers");
        let cooldown = self
            .level
            .entities
            .kinds_of(id)
            .and_then(|p| p.portals.get(&id))
            .map_or(0, |p| p.cooldown);
        // The passengers come along (players by their own teleport), then ride the new
        // entity again.
        let mut passengers = Vec::new();
        let mut riders = Vec::new();
        for p in old_passengers {
            if !self.level.entities.store.contains(p) {
                continue;
            }
            if self.level.entities.player(p).is_some() {
                if let Some(mut rider) = self.take_player(p, Route::Back, target) {
                    rider.mount = hybrid_game::mob::uuid_of(&nbt);
                    ctx.global
                        .roster
                        .players
                        .set_world(Uuid(rider.uuid), target);
                    riders.push(rider);
                }
            } else if let Some(mut tag) = self.level.save_entity(p) {
                tag.remove("Passengers");
                self.level.entities.despawn_kept(p);
                passengers.push(tag);
            }
        }
        self.level.entities.despawn_kept(id);
        let traveller = EntityTraveller {
            _transit: ctx
                .global
                .world
                .level
                .writer()
                .journal()
                .map(|j| j.travelling(self.id.0, target.0)),
            nbt,
            width,
            height,
            cooldown,
            route,
            passengers,
            riders,
        };
        let Some(global) = ctx.global.arc() else {
            return true;
        };
        if target == self.id {
            self.arrive_entity(&global, traveller);
            return true;
        }
        ctx.in_world(target, move |world: &mut ServerWorld| {
            world.arrive_entity(&global, traveller);
        });
        true
    }

    /// An entity reached this world through a portal: it waits here until the chunks its
    /// destination needs are loaded.
    pub(crate) fn arrive_entity(&mut self, global: &Global, mut traveller: EntityTraveller) {
        if let Route::NetherPortal { scaled, approx, .. } = &mut traveller.route {
            *approx = self
                .level
                .border
                .clamp_to_bounds(scaled.x, scaled.y, scaled.z);
        }
        let area = arrival_area(&traveller.route).map(|(center, radius)| {
            let level = FULL_LEVEL.saturating_sub(u8::try_from(radius).unwrap_or(u8::MAX));
            (center, radius, self.level.chunks.add_ticket(center, level))
        });
        self.entity_arrivals.push(EntityWaiting { traveller, area });
        self.place_arrivals(global, &std::sync::Arc::clone(&self.frame));
    }

    /// Finds or builds the destination of an entity and adds it there; it is lost when there
    /// is no place for it (Vanilla's `teleport` returns `null`).
    pub(super) fn place_entity(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        traveller: EntityTraveller,
    ) {
        let EntityTraveller {
            _transit,
            mut nbt,
            width,
            height,
            cooldown,
            route,
            passengers,
            riders,
        } = traveller;
        let landing = self.entity_landing(global, &route, &nbt, width, height);
        let Some(mut landing) = landing else {
            // No place for the vehicle: its riders go back where they came from.
            for rider in riders {
                self.send_back(global, &std::sync::Arc::clone(&self.frame), rider);
            }
            return;
        };
        self.portal_exit(&nbt, &mut landing);
        let vehicle_rot = stored_rotation(&nbt);
        // `teleportSetPosition` (`PositionMoveRotation.calculateAbsolute`).
        let old_pos = teleport_set_position(&mut nbt, &landing);
        let old_pos = Vec3::new(
            old_pos.first().copied().unwrap_or(0.0),
            old_pos.get(1).copied().unwrap_or(0.0),
            old_pos.get(2).copied().unwrap_or(0.0),
        );
        let vehicle_uuid = hybrid_game::mob::uuid_of(&nbt);
        // `teleportCrossDimension`: the passengers arrive first, each by its own transition
        // (`calculatePassengerTransition`), then the vehicle.
        let mut arrived = Vec::new();
        for mut tag in passengers {
            let own = nbt_doubles(tag.get("Pos"));
            let own = Vec3::new(
                own.first().copied().unwrap_or(0.0),
                own.get(1).copied().unwrap_or(0.0),
                own.get(2).copied().unwrap_or(0.0),
            );
            let at = passenger_landing(&landing, old_pos, vehicle_rot, own, stored_rotation(&tag));
            teleport_set_position(&mut tag, &at);
            // `PLACE_PORTAL_TICKET` of the passenger's own transition.
            if at.ticket.is_some() {
                self.place_portal_ticket(containing(at.pos));
            }
            let Some(p) = self.level.load_travelled_entity(tag) else {
                continue;
            };
            if self
                .level
                .spawned(p, hybrid_abi::events::spawn_reason::DIMENSION_TRAVEL, 0)
            {
                arrived.push(p);
            }
        }
        let placed = self.level.load_travelled_entity(nbt).filter(|&id| {
            self.level
                .spawned(id, hybrid_abi::events::spawn_reason::DIMENSION_TRAVEL, 0)
        });
        let Some(id) = placed else {
            for rider in riders {
                self.send_back(global, &std::sync::Arc::clone(&self.frame), rider);
            }
            return;
        };
        // `PrimedTnt.teleport`: `setUsedPortal(true)`.
        for &e in arrived.iter().chain(std::iter::once(&id)) {
            if let Some(tnt) = self.level.entities.primed_tnt_mut(e) {
                tnt.used_portal = true;
            }
        }
        mob::ender_pearl_arrived(&mut self.level.entities, id, |uuid| {
            global.roster.players.contains(Uuid(uuid))
        });
        if cooldown > 0
            && let Some(kinds) = self.level.entities.kinds_of_mut(id)
        {
            kinds.portals.entry(id).or_default().cooldown = cooldown;
        }
        crate::blocks::merge_after_teleport(
            &mut self.level.entities,
            id,
            crate::blocks::ItemSettings {
                lifetime: i16::try_from(self.rules.items.despawn_ticks).unwrap_or(i16::MAX),
                merge_radius: self.rules.items.merge_radius,
                idle_interval: self.rules.items.idle_interval,
            },
        );
        if let Some(pos) = landing.ticket {
            self.place_portal_ticket(pos);
        }
        // The passengers ride the new vehicle again (`startRiding(newEntity, true, false)`).
        for p in arrived {
            let dimension = self.dimension.clone();
            crate::survival::WorldSurvival::with_entities(
                &mut self.level,
                global,
                frame,
                &dimension,
                |_, ents, env, _| hybrid_game::riding::start_riding(ents, env, p, id, true),
            );
        }
        for mut rider in riders {
            rider.mount = vehicle_uuid;
            let at = passenger_landing(
                &landing,
                old_pos,
                vehicle_rot,
                rider.pos,
                (rider.y_rot, rider.x_rot),
            );
            rider.route = Route::Passenger(at);
            self.arrive(global, rider);
        }
    }

    /// Where an entity lands here (`teleport`'s `TeleportTransition`), by its route.
    fn entity_landing(
        &mut self,
        global: &Global,
        route: &Route,
        nbt: &hybrid_nbt::Compound,
        width: f32,
        height: f32,
    ) -> Option<Landing> {
        match route {
            Route::NetherPortal {
                approx,
                to_nether,
                entry,
                ..
            } => {
                let uuid = hybrid_game::mob::uuid_of(nbt).unwrap_or(0);
                self.nether_landing(
                    global, *approx, *to_nether, entry, width, height, false, uuid,
                )
            }
            Route::EndPlatform => {
                let spawn = portal::END_SPAWN_POINT;
                portal::create_end_platform(&mut self.level, spawn.offset(0, -1, 0));
                let pos = Vec3::new(
                    f64::from(spawn.x) + 0.5,
                    f64::from(spawn.y),
                    f64::from(spawn.z) + 0.5,
                );
                Some(Landing {
                    pos,
                    // `Direction.WEST.toYRot()`.
                    y_rot: 90.0,
                    x_rot: 0.0,
                    relatives: super::KEEP_MOTION | relative::X_ROT,
                    sound: true,
                    ticket: Some(containing(pos)),
                    missing: false,
                })
            }
            // `adjustSpawnLocation`: on top of the spawn column, turned by the spawn angle.
            Route::Spawn => {
                let (spawn, yaw) = self.players.level.spawn;
                let block = containing(spawn);
                let y = portal::height_at(
                    &self.level,
                    hybrid_chunk::HeightmapKind::MotionBlockingNoLeaves,
                    block.x,
                    block.z,
                );
                Some(Landing {
                    pos: Vec3::new(
                        f64::from(block.x) + 0.5,
                        f64::from(y),
                        f64::from(block.z) + 0.5,
                    ),
                    y_rot: yaw,
                    x_rot: respawn_dimension(global).1,
                    relatives: KEEP_MOTION_AND_ROTATION,
                    sound: true,
                    ticket: Some(containing(spawn)),
                    missing: false,
                })
            }
            // A plugin pointed the portal elsewhere (`portal_event`): there, with the motion and
            // rotation.
            &Route::Command { pos, .. } => Some(Landing {
                pos,
                y_rot: 0.0,
                x_rot: 0.0,
                relatives: KEEP_MOTION_AND_ROTATION,
                sound: true,
                ticket: Some(containing(pos)),
                missing: false,
            }),
            _ => None,
        }
    }

    /// Sends a traveller back to the world it left (its destination had no place for it).
    fn send_back(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        mut traveller: Traveller,
    ) {
        traveller.route = Route::Back;
        traveller.mount = None;
        let target = traveller.from;
        if target == self.id {
            self.place_back(traveller);
            return;
        }
        global
            .roster
            .players
            .set_world(Uuid(traveller.uuid), target);
        if let Some(global_arc) = global.arc() {
            frame.run_in_world(target, move |world: &mut ServerWorld| {
                world.arrive(&global_arc, traveller);
            });
        }
    }

    /// `PlayerList.respawn` for a player that asked for it: dead, or back from the end
    /// credits. Players respawn in the overworld.
    pub(crate) fn respawn(&mut self, ctx: &mut TickContext<'_>, id: EntityId) {
        let Some(player) = self.level.entities.player(id) else {
            return;
        };
        let keep_all = player.survival.portal.won_game;
        let removed = player.survival.removed;
        if !keep_all && !player.survival.is_dead_or_dying() {
            return;
        }
        // `findRespawnPositionAndUseSpawnBlock`: the world of the player's respawn position.
        let target = player
            .survival
            .respawn
            .as_ref()
            .and_then(|r| ctx.global.world.dimensions.world(&r.dimension))
            .unwrap_or(OVERWORLD);
        // `removePlayerImmediately(KILLED)` → `triggerOnDeathMobEffects` of a player that
        // respawns before `tickDeath` removed it.
        if !keep_all && !removed {
            let cramming = ctx
                .global
                .world
                .level
                .rules()
                .get(Rule::MAX_ENTITY_CRAMMING);
            hybrid_game::effect::player_death_effects(&mut self.level, id, cramming);
        }
        // `Player.remove(KILLED)`: the open menu closes; the carried stack and the crafting grid
        // of the dead player drop (also with keepInventory), after `setRemoved` took it out of
        // the tracking: the drops pair with the others only.
        if !keep_all {
            if let Some(player) = self.level.entities.player_mut(id) {
                player.survival.removed = true;
            }
            crate::players::drop_menus_on_leave(&mut self.level, id);
        }
        // `removePlayerImmediately` → `ChunkMap.removeEntity`: the client keeps its entities
        // when the dimension stays, so everything the old player saw leaves it before the
        // respawn packet (else items out of range after the respawn stay as ghosts). A player
        // `tickDeath` removed already got them then.
        let mut seen = Vec::new();
        if !removed {
            self.survival.tracker.seen_of(id, &mut seen);
        }
        if !seen.is_empty()
            && let Some(player) = self.level.entities.player(id)
        {
            player.connection.sink.send(&RemoveEntities {
                ids: hybrid_protocol::types::VarIntList(seen.into_iter().map(|n| n.0).collect()),
            });
        }
        self.send_away(ctx, id, target, Route::Respawn { keep_all }, false);
    }

    /// `Entity.teleportTo(level, ...)` of `/tp` and `/teleport` into another world: a player
    /// travels like through a portal, another entity moves as its saved data (without its
    /// passengers) and is added there. `rotation` `None` keeps the entity's own. The motion is
    /// dropped, like `TeleportCommand.performTeleport` does. A player fires the plugins'
    /// teleport event with `cause` first (`None`: it already did); a handler may send it
    /// elsewhere, another world too.
    #[allow(
        clippy::too_many_arguments,
        reason = "shared state and frame are separate parameters"
    )]
    pub(crate) fn teleport_to_world(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        uuid: u128,
        target: WorldId,
        pos: Vec3,
        rotation: Option<(f32, f32)>,
        cause: Option<u32>,
    ) {
        let entities = &mut self.level.entities;
        let Some(id) = crate::commands::find_uuid(entities, uuid) else {
            return;
        };
        let Some(entity) = entities.store.get(id) else {
            return;
        };
        let rot = entity.rot();
        let (y_rot, x_rot) = rotation.unwrap_or((rot.y_rot, rot.x_rot));
        let (y_rot, x_rot) = (
            hybrid_base::math::wrap_degrees_f(y_rot),
            hybrid_base::math::wrap_degrees_f(x_rot),
        );
        if entity.kind() == hybrid_data::entity::ids::PLAYER {
            let (mut target, mut pos, mut y_rot, mut x_rot) = (target, pos, y_rot, x_rot);
            let mut keep_rotation = rotation.is_none();
            if let Some(cause) = cause
                && let Some(hooks) = self
                    .level
                    .hooks_for(hybrid_game::hooks::EventKind::PlayerTeleport)
            {
                let to = hybrid_game::hooks::Place {
                    world: (target != self.id).then_some(u32::from(target.0)),
                    ..hybrid_game::hooks::Place::looking(pos, y_rot, x_rot)
                };
                let hooks: &dyn hybrid_game::hooks::GameHooks = &*hooks;
                let Some(place) = hybrid_game::player::teleport_event(
                    Some(hooks),
                    hybrid_game::hooks::HookWorld::of(&self.level),
                    id,
                    cause,
                    to,
                ) else {
                    return;
                };
                target = match place.world {
                    None => self.id,
                    Some(w) => {
                        crate::commands::exec::plugin_world(&global.parts(), w).unwrap_or(target)
                    }
                };
                keep_rotation &= (place.yaw, place.pitch) == (y_rot, x_rot);
                (pos, y_rot, x_rot) = (place.vec(), place.yaw, place.pitch);
            }
            // `ServerPlayer.teleportTo`: `resetFlyingTicks`.
            if let Some(p) = self.level.entities.player_mut(id) {
                p.connection.movement.floating.reset_ticks();
            }
            let route = Route::Command {
                pos,
                y_rot,
                x_rot,
                keep_rotation,
            };
            let Some(mut traveller) = self.take_player(id, route, target) else {
                return;
            };
            traveller.velocity = Vec3::new(0.0, 0.0, 0.0);
            if target == self.id {
                self.arrive(global, traveller);
                return;
            }
            global
                .roster
                .players
                .set_world(Uuid(traveller.uuid), target);
            if let Some(global_arc) = global.arc() {
                frame.run_in_world(target, move |world: &mut ServerWorld| {
                    world.arrive(&global_arc, traveller);
                });
            }
            return;
        }
        let Some(nbt) = Self::take_entity(&mut self.level, id, pos, y_rot, x_rot) else {
            return;
        };
        let transit = global
            .world
            .level
            .writer()
            .journal()
            .map(|j| j.travelling(self.id.0, target.0));
        frame.run_in_world(target, move |world: &mut ServerWorld| {
            Self::load_moved(&mut world.level, nbt);
            drop(transit);
        });
    }

    /// Takes the entity `id` (not a player) out of `level` for a teleport to another world:
    /// its data at the destination, for [`Level::load_entity`] there.
    pub(crate) fn take_entity(
        level: &mut hybrid_game::level::Level,
        id: EntityId,
        pos: Vec3,
        y_rot: f32,
        x_rot: f32,
    ) -> Option<hybrid_nbt::Compound> {
        use hybrid_nbt::{List, Tag};
        let mut nbt = level.save_entity(id)?;
        level.entities.despawn_kept(id);
        nbt.insert(
            "Pos",
            Tag::List(List(vec![
                Tag::Double(pos.x),
                Tag::Double(pos.y),
                Tag::Double(pos.z),
            ])),
        );
        nbt.insert("Motion", Tag::List(List(vec![Tag::Double(0.0); 3])));
        nbt.insert(
            "Rotation",
            Tag::List(List(vec![Tag::Float(y_rot), Tag::Float(x_rot)])),
        );
        nbt.insert("OnGround", Tag::Byte(1));
        nbt.remove("Passengers");
        Some(nbt)
    }

    /// Loads an entity [`Self::take_entity`] took out of another world into `level` and fires
    /// the plugins' spawn event with the dimension travel reason.
    pub(crate) fn load_moved(
        level: &mut hybrid_game::level::Level,
        nbt: hybrid_nbt::Compound,
    ) {
        if level.load_entity(nbt) {
            // The entity just loaded is the last one.
            if let Some(id) = level.entities.store.last_row() {
                level.spawned(id, hybrid_abi::events::spawn_reason::DIMENSION_TRAVEL, 0);
            }
        }
    }

    /// Removes the player `id` from this world and hands it to `target` (this world too): at
    /// once, or after the world phase (`after_worlds`).
    fn send_away(
        &mut self,
        ctx: &mut TickContext<'_>,
        id: EntityId,
        target: WorldId,
        route: Route,
        after_worlds: bool,
    ) {
        let Some(traveller) = self.take_player(id, route, target) else {
            return;
        };
        if target == self.id {
            self.arrive(ctx.global, traveller);
            return;
        }
        ctx.global
            .roster
            .players
            .set_world(Uuid(traveller.uuid), target);
        let Some(global) = ctx.global.arc() else {
            return;
        };
        let arrive = move |world: &mut ServerWorld| world.arrive(&global, traveller);
        if after_worlds {
            ctx.after_world_phase(target, arrive);
        } else {
            ctx.in_world(target, arrive);
        }
    }

    /// `removePlayerImmediately`: the player entity leaves; its data travels.
    pub(super) fn take_player(
        &mut self,
        id: EntityId,
        route: Route,
        target: WorldId,
    ) -> Option<Traveller> {
        // `Player.remove`: the open menu closes (`doCloseContainer`) before the player leaves,
        // so it is never checked against the other world.
        hybrid_game::menu::close_for(&mut self.level, id);
        // Out of bed before leaving the world.
        hybrid_game::survival::stop_sleep_in_bed(
            &mut self.level,
            id,
            true,
            true,
            &hybrid_game::hooks::NoHooks,
        );
        // On cross-dimension travel (`ServerPlayer.teleportCrossDimension`), `removePlayerImmediately`
        // runs after `ClientboundRespawnPacket`, so carry the tracked ids to send after `Respawn`.
        // `respawn` already sent them before `Respawn` (`PlayerList.respawn`).
        let removed_entities = if matches!(route, Route::Respawn { .. }) {
            Vec::new()
        } else {
            let mut seen = Vec::new();
            self.survival.tracker.seen_of(id, &mut seen);
            seen.into_iter().map(|n| n.0).collect()
        };
        let attributes = self.players.take_dirty_attributes(id);
        let attributes = if matches!(route, Route::Respawn { .. }) {
            Vec::new()
        } else {
            attributes
        };
        let sent_data = self
            .fan_out
            .take_sent(id)
            .filter(|_| !matches!(route, Route::Respawn { .. }));
        // No world saves it until it arrives: a stop meanwhile must not restore older data.
        self.players.save_player(&self.level, None, id);
        let entity = self.level.entities.store.get(id)?;
        let (uuid, pos, velocity, rot) =
            (entity.uuid(), entity.pos(), entity.velocity(), entity.rot());
        let (width, height) = size(&entity.aabb());
        let sprinting = !matches!(route, Route::Respawn { .. })
            && entity
                .flags()
                .contains(hybrid_world::entity::EntityFlags::SPRINTING);
        let tags = self.level.entities.tags_of(id).to_vec();
        let persistent = self.level.entities.persistent_data(id).cloned();
        let (removed, mut data) = self.level.entities.despawn_player(id)?;
        // `PlayerList.respawn` makes a new player with its own `ServerPlayerGameMode`: no dig
        // carries over. With the fast-break check no dig carries into another world either.
        if matches!(route, Route::Respawn { .. }) || data.connection.play.fast_break_check {
            data.connection.play.reset_game_mode();
        }
        // The camera entity stays behind (`setCamera(this)` of the transition).
        data.connection.camera = None;
        Some(Traveller {
            _transit: self
                .frame
                .global
                .world
                .level
                .writer()
                .journal()
                .map(|j| j.travelling(self.id.0, target.0)),
            uuid,
            network_id: removed.network_id,
            data,
            from: self.id,
            distances: (
                self.players.level.view_distance,
                self.players.level.simulation_distance,
            ),
            pos,
            velocity,
            y_rot: rot.y_rot,
            x_rot: rot.x_rot,
            sprinting,
            width,
            height,
            route,
            tags,
            persistent,
            mount: None,
            removed_entities,
            attributes,
            sent_data,
        })
    }

    /// A traveller reached this world: it waits here until the chunks its destination needs
    /// are loaded.
    pub(crate) fn arrive(&mut self, global: &Global, mut traveller: Traveller) {
        if let Route::NetherPortal { scaled, approx, .. } = &mut traveller.route {
            // `newWorldBorder.clampToBounds`.
            *approx = self
                .level
                .border
                .clamp_to_bounds(scaled.x, scaled.y, scaled.z);
        }
        let area = arrival_area(&traveller.route).map(|(center, radius)| {
            let level = FULL_LEVEL.saturating_sub(u8::try_from(radius).unwrap_or(u8::MAX));
            (center, radius, self.level.chunks.add_ticket(center, level))
        });
        let urgent = area.is_some();
        self.arrivals.push(Waiting { traveller, area });
        if urgent {
            self.update_urgent_spawns();
        }
        self.place_arrivals(global, &std::sync::Arc::clone(&self.frame));
    }

    /// Places the travellers whose destination is loaded, moves players through gateways
    /// whose exit is loaded and lets portal tickets expire.
    pub(crate) fn tick_travel(&mut self, global: &Global) {
        self.place_arrivals(global, &std::sync::Arc::clone(&self.frame));
        let mut waits = std::mem::take(&mut self.gateway_waits);
        waits.retain_mut(|wait| {
            let done =
                self.level.entities.store.get(wait.entity).is_none() || self.use_gateway(wait);
            if done {
                for (_, ticket) in wait.tickets.drain(..) {
                    self.level.chunks.remove_ticket(ticket);
                }
            }
            !done
        });
        self.gateway_waits = waits;
        let now = self.ticks;
        let chunks = &mut self.level.chunks;
        let before = self.portal_tickets.len();
        self.portal_tickets.retain(|t| {
            let keep = now < t.until;
            if !keep {
                chunks.remove_ticket(t.load);
                chunks.remove_simulation_ticket(t.simulation);
            }
            keep
        });
        self.tickets_dirty |= self.portal_tickets.len() != before;
        self.pearl_tickets
            .retain(|_, &mut (until, ticket, simulation)| {
                let keep = now < until;
                if !keep {
                    chunks.remove_ticket(ticket);
                    chunks.remove_simulation_ticket(simulation);
                }
                keep
            });
    }

    /// What the entities' tick asked of this world: portal and ender pearl tickets, gateway
    /// exits to load, and pearl owners in other worlds.
    pub(crate) fn entity_travel(&mut self, ctx: &mut TickContext<'_>) {
        for request in self.mobs.take_travel() {
            match request {
                TravelRequest::PortalTicket(pos) => self.place_portal_ticket(pos),
                TravelRequest::PearlTicket(chunk) => self.place_pearl_ticket(chunk),
                TravelRequest::Gateway { entity, entry } => self.enter_gateway(entity, entry),
                TravelRequest::Portal {
                    entity,
                    kind,
                    entry,
                    removed_here,
                } => {
                    if !self.send_entity(ctx, entity, kind, entry) && removed_here {
                        self.level.entities.despawn(entity);
                    }
                }
                TravelRequest::PearlOwner { owner, arrival } => {
                    let Some(world) = ctx.global.roster.players.world_of(Uuid(owner)) else {
                        continue;
                    };
                    let Some(global) = ctx.global.arc() else {
                        continue;
                    };
                    let target = self.id;
                    if world == target {
                        // The owner came here meanwhile; it travels like from another world.
                        self.follow_pearl(&global, owner, target, arrival, None);
                        continue;
                    }
                    // With the other worlds at hand (sequential), the owner's world hands the
                    // player back at once and it lands in this tick, like Vanilla's; else its
                    // world sends it over.
                    let handed = Arc::new(HandOver::waiting());
                    let back = Arc::clone(&handed);
                    let global_owner = Arc::clone(&global);
                    ctx.in_world(world, move |w: &mut ServerWorld| {
                        w.follow_pearl(&global_owner, owner, target, arrival, Some(&back));
                    });
                    if let Some(traveller) = handed.close() {
                        self.arrive(&global, traveller);
                    }
                }
            }
        }
    }
}

/// The doubles of an NBT list (`0.0` for other tags), empty for anything else.
fn nbt_doubles(list: Option<&hybrid_nbt::Tag>) -> Vec<f64> {
    use hybrid_nbt::{List, Tag};
    match list {
        Some(Tag::List(List(v))) => v
            .iter()
            .map(|t| match t {
                Tag::Double(d) => *d,
                _ => 0.0,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The floats of an NBT list (`0.0` for other tags), empty for anything else.
fn nbt_floats(list: Option<&hybrid_nbt::Tag>) -> Vec<f32> {
    use hybrid_nbt::{List, Tag};
    match list {
        Some(Tag::List(List(v))) => v
            .iter()
            .map(|t| match t {
                Tag::Float(f) => *f,
                _ => 0.0,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The rotation (`yRot`, `xRot`) of an entity's stored data.
fn stored_rotation(nbt: &hybrid_nbt::Compound) -> (f32, f32) {
    let r = nbt_floats(nbt.get("Rotation"));
    (
        r.first().copied().unwrap_or(0.0),
        r.get(1).copied().unwrap_or(0.0),
    )
}

/// `calculatePassengerTransition`: a passenger of a vehicle landing at `vehicle` goes along
/// with its offset to the vehicle (`from`) and its rotation relative to the vehicle's
/// (`vehicle_rot`), except for what the transition sets relative; the rest of the transition
/// (relatives, portal sound, portal ticket) is the vehicle's.
fn passenger_landing(
    vehicle: &Landing,
    from: Vec3,
    vehicle_rot: (f32, f32),
    pos: Vec3,
    rot: (f32, f32),
) -> Landing {
    let relatives = vehicle.relatives;
    let offset = |flag: i32, own: f64, of: f64| {
        if relatives & flag != 0 { 0.0 } else { own - of }
    };
    let turn = |flag: i32, own: f32, of: f32| {
        if relatives & flag != 0 { 0.0 } else { own - of }
    };
    let pos = Vec3::new(
        vehicle.pos.x + offset(relative::X, pos.x, from.x),
        vehicle.pos.y + offset(relative::Y, pos.y, from.y),
        vehicle.pos.z + offset(relative::Z, pos.z, from.z),
    );
    Landing {
        pos,
        y_rot: vehicle.y_rot + turn(relative::Y_ROT, rot.0, vehicle_rot.0),
        x_rot: vehicle.x_rot + turn(relative::X_ROT, rot.1, vehicle_rot.1),
        relatives,
        sound: vehicle.sound,
        ticket: vehicle.ticket.map(|_| containing(pos)),
        missing: false,
    }
}

/// `teleportSetPosition` (`PositionMoveRotation.calculateAbsolute`) of an entity's stored
/// data at `landing`; returns the position it had.
fn teleport_set_position(nbt: &mut hybrid_nbt::Compound, landing: &Landing) -> Vec<f64> {
    use hybrid_nbt::{List, Tag};
    let old_pos: Vec<f64> = nbt_doubles(nbt.get("Pos"));
    let motion: Vec<f64> = nbt_doubles(nbt.get("Motion"));
    let rotation: Vec<f32> = nbt_floats(nbt.get("Rotation"));
    let old = |i: usize| rotation.get(i).copied().unwrap_or(0.0);
    // An absolute value is added to an offset of 0 as well, which turns -0.0 into 0.0.
    let turn = |flag: i32, i: usize, value: f32| {
        (if landing.relatives & flag != 0 {
            old(i)
        } else {
            0.0
        }) + value
    };
    let (y_rot, x_rot) = (
        turn(relative::Y_ROT, 0, landing.y_rot),
        turn(relative::X_ROT, 1, landing.x_rot).clamp(-90.0, 90.0),
    );
    let mut current = Vec3::new(
        motion.first().copied().unwrap_or(0.0),
        motion.get(1).copied().unwrap_or(0.0),
        motion.get(2).copied().unwrap_or(0.0),
    );
    if landing.relatives & relative::ROTATE_DELTA != 0 {
        current = hybrid_game::player::rotate_delta(current, old(0) - y_rot, old(1) - x_rot);
    }
    let keep = |flag: i32, value: f64| {
        if landing.relatives & flag != 0 {
            value
        } else {
            0.0
        }
    };
    let motion = [
        keep(relative::DELTA_X, current.x),
        keep(relative::DELTA_Y, current.y),
        keep(relative::DELTA_Z, current.z),
    ];
    nbt.insert(
        "Pos",
        Tag::List(List(vec![
            Tag::Double(landing.pos.x),
            Tag::Double(landing.pos.y),
            Tag::Double(landing.pos.z),
        ])),
    );
    nbt.insert(
        "Motion",
        Tag::List(List(motion.iter().map(|&m| Tag::Double(m)).collect())),
    );
    nbt.insert(
        "Rotation",
        Tag::List(List(vec![Tag::Float(y_rot), Tag::Float(x_rot)])),
    );
    old_pos
}
