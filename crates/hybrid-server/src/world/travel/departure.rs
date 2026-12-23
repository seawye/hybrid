//! Sending players and entities through portals, respawns and cross-world teleports.

use super::super::{ServerWorld, TickContext, WorldId};
use super::{
    Departure, END, EntityTraveller, EntityWaiting, KEEP_MOTION_AND_ROTATION, NETHER, OVERWORLD,
    Route, Traveller, arrival_area, is_nether, landing, placement, respawn_dimension,
};
use crate::dimensions::Environment;
use crate::global::Global;
use crate::player_list::Uuid;
use hybrid_base::{BlockPos, Vec3};
use hybrid_game::mob;
use hybrid_game::portal::{self, PortalKind, TravelRequest};
use hybrid_game::survival::Rule;
use hybrid_protocol::packets::play::clientbound::{RemoveEntities, relative};
use hybrid_world::chunks::FULL_LEVEL;
use hybrid_world::entity::{EntityId, Pose};
use landing::Landing;
use placement::{containing, size, valid_destination};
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
            let departure = self.departure(id, target, route);
            self.depart(ctx.global, departure);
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
                    relatives: 0,
                },
                // Entities keep their motion and rotation (see `place_entity`).
                _ => Route::Command {
                    pos: new,
                    y_rot: 0.0,
                    x_rot: 0.0,
                    relatives: 0,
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
                    && !self
                        .level
                        .values
                        .rules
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
    /// passengers, and arrives in the other one; without a landing there it stays
    /// ([`super::refused`]). `removed_here`: it is gone in this world all the same.
    fn send_entity(
        &mut self,
        ctx: &mut TickContext<'_>,
        id: EntityId,
        kind: PortalKind,
        entry: BlockPos,
        removed_here: bool,
    ) {
        let Some((target, route)) = self.portal_route(ctx.global, id, kind, entry) else {
            return;
        };
        // `ThrownEnderpearl.canTeleport`: out of the End to the overworld (Bukkit's
        // `getTypeKey`) only once its player owner has seen the credits.
        if super::main_dimension(ctx.global, self.id)
            == Some(hybrid_data::names::dimension::THE_END)
            && super::main_dimension(ctx.global, target)
                == Some(hybrid_data::names::dimension::OVERWORLD)
        {
            let entities = &self.level.entities;
            if entities.missile(id).is_some_and(|d| {
                d.kind == hybrid_game::mob::MissileKind::EnderPearl
                    && hybrid_game::mob::resolve_owner(entities, d.owner, d.owner_uuid)
                        .and_then(|o| entities.player(o))
                        .is_some_and(|p| !p.survival.portal.seen_credits)
            }) {
                return;
            }
        }
        let Some((target, route)) = self.portal_event(ctx.global, id, kind, target, route) else {
            return;
        };
        // A stack, and what hangs on a lead, leaves in the hand-over step, all of it at once
        // and only when its landing is known: getting off and dropping the lead cannot be taken
        // back. So does everything whose landing can be looked up now (sequential dimensions):
        // it ticks there in this tick as on Vanilla.
        let entities = &self.level.entities;
        let bound = !entities.passengers_of(id).is_empty() || entities.is_leashed(id);
        if bound || self.lands_at_once(ctx, target, &route) {
            let departure = self.vehicle_departure(id, target, route);
            self.depart_now(ctx, departure);
            return;
        }
        let Some(global) = ctx.global.arc() else {
            return;
        };
        let Some(mut traveller) = self.take_vehicle(&global, id, target, route) else {
            return;
        };
        traveller.home = (!removed_here).then_some(self.id);
        if target == self.id {
            self.arrive_entity(&global, traveller);
            return;
        }
        ctx.in_world(target, move |world: &mut ServerWorld| {
            world.arrive_entity(&global, traveller);
        });
    }

    /// `teleportCrossDimension` of the entity `id` to `target`: `ejectPassengers` first, then
    /// it leaves this world with its stored data, without its passengers, which come along
    /// (players taken out like by their own teleport, also those riding its passengers) and
    /// ride it again in the new world.
    pub(super) fn take_vehicle(
        &mut self,
        global: &Global,
        id: EntityId,
        target: WorldId,
        route: Route,
    ) -> Option<EntityTraveller> {
        let entity = self.level.entities.store.get(id)?;
        let (width, height) = size(&entity.aabb());
        // `teleportCrossDimension`: `ejectPassengers` first. In the portal they stay where
        // they are (`dismountVehicle`), a player by a teleport its client still sees in this
        // world; their offset to the vehicle from there carries over.
        let old_passengers = self.level.entities.passengers_of(id).to_vec();
        if !old_passengers.is_empty() || self.level.entities.is_leashed(id) {
            let dimension = self.dimension.clone();
            let frame = Arc::clone(&self.frame);
            crate::survival::WorldSurvival::with_entities(
                &mut self.level,
                global,
                &frame,
                &dimension,
                |_, ents, env, _| {
                    hybrid_game::riding::eject_travellers(ents, env, id);
                    // `Leashable.dropLeash`: the lead stays in this world.
                    hybrid_game::mob::drop_leash(ents, env, id, true);
                },
            );
        }
        let mut nbt = self.level.save_entity(id)?;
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
        let vehicle_uuid = hybrid_game::mob::uuid_of(&nbt);
        self.take_passengers(
            global,
            target,
            old_passengers,
            vehicle_uuid,
            &mut passengers,
            &mut riders,
        );
        self.level.entities.despawn_kept(id);
        Some(EntityTraveller {
            _transit: global
                .world
                .level
                .writer()
                .journal()
                .map(|j| j.travelling(self.id.0, target.0)),
            home: None,
            nbt,
            width,
            height,
            cooldown,
            route,
            passengers,
            riders,
        })
    }

    /// Takes `list`, which rode `mount`, and everything that rides them, the innermost first
    /// (each `teleport`s its own passengers before itself).
    fn take_passengers(
        &mut self,
        global: &Global,
        target: WorldId,
        list: Vec<EntityId>,
        mount: Option<u128>,
        passengers: &mut Vec<(hybrid_nbt::Compound, Option<u128>)>,
        riders: &mut Vec<Traveller>,
    ) {
        for p in list {
            if !self.level.entities.store.contains(p) {
                continue;
            }
            if self.level.entities.player(p).is_some() {
                riders.extend(self.take_rider(global, p, mount, target));
                continue;
            }
            let uuid = self.level.entities.store.get(p).map(|e| e.uuid());
            let on_it = self.level.entities.passengers_of(p).to_vec();
            if let Some(mut tag) = self.level.save_entity(p) {
                self.take_passengers(global, target, on_it, uuid, passengers, riders);
                tag.remove("Passengers");
                self.level.entities.despawn_kept(p);
                passengers.push((tag, mount));
            }
        }
    }

    /// Takes the player `id` riding along with a vehicle to `target`; it rides `mount` again.
    fn take_rider(
        &mut self,
        global: &Global,
        id: EntityId,
        mount: Option<u128>,
        target: WorldId,
    ) -> Option<Traveller> {
        // Its own landing is set once the vehicle's is known (`calculatePassengerTransition`).
        let route = Route::Command {
            pos: Vec3::new(0.0, 0.0, 0.0),
            y_rot: 0.0,
            x_rot: 0.0,
            relatives: 0,
        };
        let mut rider = self.take_player(id, route)?;
        rider.mount = mount;
        global.roster.players.set_world(Uuid(rider.uuid), target);
        Some(rider)
    }

    /// Whether `entity`, or what comes along with it, left another world and waits here for the
    /// chunks of its destination.
    pub(crate) fn awaits_entity(&self, entity: u128) -> bool {
        self.entity_arrivals.iter().any(|wait| {
            let t = &wait.traveller;
            std::iter::once(&t.nbt)
                .chain(t.passengers.iter().map(|(nbt, _)| nbt))
                .any(|nbt| hybrid_game::mob::uuid_of(nbt) == Some(entity))
                || t.riders.iter().any(|r| r.uuid == entity)
        })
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

    /// Finds or builds the destination of an entity and adds it there; when there is no place
    /// for it, it goes back to its world (Vanilla looks before the entity leaves).
    pub(super) fn place_entity(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        traveller: EntityTraveller,
    ) {
        let uuid = hybrid_game::mob::uuid_of(&traveller.nbt).unwrap_or(0);
        let landing = self.entity_landing(
            global,
            &traveller.route,
            uuid,
            traveller.width,
            traveller.height,
        );
        match landing {
            Some(landing) => self.place_entity_at(global, frame, traveller, landing),
            None => self.send_back(global, traveller),
        }
    }

    /// Adds an entity (with its passengers and riding players) at `landing`.
    pub(super) fn place_entity_at(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        traveller: EntityTraveller,
        mut landing: Landing,
    ) {
        let EntityTraveller {
            _transit,
            mut nbt,
            cooldown,
            route,
            passengers,
            riders,
            ..
        } = traveller;
        // A plugin's teleport ([`Route::Passenger`]) leaves no portal.
        if !matches!(route, Route::Passenger(_)) {
            self.portal_exit(&nbt, &mut landing);
        }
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
        for (mut tag, mount) in passengers {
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
            self.level.travelled(p);
            arrived.push((p, mount));
        }
        let Some(id) = self.level.load_travelled_entity(nbt) else {
            // The vehicle did not come in: its players land where they would have ridden it.
            for rider in riders {
                let at = passenger_landing(
                    &landing,
                    old_pos,
                    vehicle_rot,
                    rider.pos,
                    (rider.y_rot, rider.x_rot),
                );
                self.place_rider(global, frame, rider, at, None);
            }
            return;
        };
        self.level.travelled(id);
        // `PrimedTnt.teleport`: `setUsedPortal(true)`.
        for e in arrived.iter().map(|&(p, _)| p).chain(std::iter::once(id)) {
            if let Some(tnt) = self.level.entities.primed_tnt_mut(e) {
                tnt.used_portal = true;
            }
        }
        mob::ender_pearl_arrived(&mut self.level.entities, id, |uuid| {
            global.roster.players.contains(Uuid(uuid))
        });
        self.set_portal_cooldown(id, cooldown);
        crate::blocks::merge_after_teleport(
            &mut self.level,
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
        let arrived: Vec<_> = arrived
            .into_iter()
            .filter_map(|(p, mount)| Some((p, self.level.entities.store.by_uuid(mount?)?)))
            .collect();
        for &(p, vehicle) in &arrived {
            let dimension = self.dimension.clone();
            crate::survival::WorldSurvival::with_entities(
                &mut self.level,
                global,
                frame,
                &dimension,
                |_, ents, env, _| hybrid_game::riding::start_riding(ents, env, p, vehicle, true),
            );
        }
        // They mounted from the top of the stack down: seat them from the vehicle up.
        let data = self.level.game_data_arc().cloned();
        for &(p, vehicle) in arrived.iter().rev() {
            hybrid_game::riding::position_rider(
                data.as_deref(),
                &mut self.level.entities,
                vehicle,
                p,
            );
        }
        for rider in riders {
            let at = passenger_landing(
                &landing,
                old_pos,
                vehicle_rot,
                rider.pos,
                (rider.y_rot, rider.x_rot),
            );
            let mount = rider.mount.or(vehicle_uuid);
            self.place_rider(global, frame, rider, at, Some(mount).flatten());
        }
    }

    /// `setPortalCooldown` of an entity that keeps what it had left.
    pub(super) fn set_portal_cooldown(&mut self, id: EntityId, cooldown: i32) {
        if cooldown > 0
            && let Some(kinds) = self.level.entities.kinds_of_mut(id)
        {
            kinds.portals.entry(id).or_default().cooldown = cooldown;
        }
    }

    /// Places a player that came along with a vehicle at its own landing next to the
    /// vehicle's (`calculatePassengerTransition`); it rides `mount` again.
    fn place_rider(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        mut rider: Traveller,
        at: Landing,
        mount: Option<u128>,
    ) {
        rider.mount = mount;
        rider.route = Route::Passenger(at);
        self.place(global, frame, rider, at);
    }

    /// Where an entity lands here (`teleport`'s `TeleportTransition`), by its route.
    pub(super) fn entity_landing(
        &mut self,
        global: &Global,
        route: &Route,
        uuid: u128,
        width: f32,
        height: f32,
    ) -> Option<Landing> {
        match route {
            Route::NetherPortal {
                approx,
                to_nether,
                entry,
                ..
            } => self.nether_landing(
                global, *approx, *to_nether, entry, width, height, false, uuid,
            ),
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

    /// `PlayerList.respawn` for a player that asked for it: dead, or back from the end
    /// credits; `by_plugin`: a plugin asked for it. Players respawn in the overworld.
    pub(crate) fn respawn(&mut self, ctx: &mut TickContext<'_>, id: EntityId, by_plugin: bool) {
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
            let cramming = self.level.values.rules.get(Rule::MAX_ENTITY_CRAMMING);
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
            super::super::track_events::untrack_seen(&self.level, id, &seen);
        }
        if !seen.is_empty()
            && let Some(player) = self.level.entities.player(id)
        {
            player.connection.sink.send(&RemoveEntities {
                ids: hybrid_protocol::types::VarIntList(seen.into_iter().map(|n| n.0).collect()),
            });
        }
        let route = Route::Respawn {
            keep_all,
            by_plugin,
        };
        let departure = self.departure(id, target, route);
        self.depart_now(ctx, departure);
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
            // `ServerPlayer.teleportTo`: `resetFlyingTicks`, the motion dropped (in the step).
            let route = Route::Command {
                pos,
                y_rot,
                x_rot,
                relatives: if keep_rotation {
                    relative::Y_ROT | relative::X_ROT
                } else {
                    0
                },
            };
            let departure = self.departure(id, target, route).drop_motion();
            self.depart(global, departure);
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
        // `Entity.teleport`: `stopRiding`, then `ejectPassengers`.
        level.leave_removed(id);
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

    /// Loads an entity [`Self::take_entity`] took out of another world into `level`.
    pub(crate) fn load_moved(level: &mut hybrid_game::level::Level, nbt: hybrid_nbt::Compound) {
        if level.load_entity(nbt) {
            // The entity just loaded is the last one.
            if let Some(id) = level.entities.store.last_row() {
                level.travelled(id);
            }
        }
    }

    /// Runs the step of `departure` within this world now, or keeps it for the server's
    /// travel step (another world, or chunks still loading).
    pub(super) fn depart(&mut self, global: &Global, departure: Departure) {
        let waiting = if departure.target() == self.id {
            super::step::step(global, super::step::Pair::One(self), departure)
        } else {
            Some(departure)
        };
        if let Some(departure) = waiting {
            self.add_departure(departure);
        }
    }

    /// Paper's untrack events of `ChunkMap.removeEntity` for a player leaving the world, while
    /// it is still in it (its handlers read the player): what it saw (`seen`) leaves its view,
    /// then it leaves its viewers', whose removal the tracker then does not announce again.
    fn untrack_leaving(&mut self, id: EntityId, seen: &[hybrid_world::entity::NetworkId]) {
        crate::world::untrack_seen(&self.level, id, seen);
        let viewers = self.level.entities.seen_by().get(id);
        if !viewers.is_empty() && crate::world::untrack_viewers(&self.level, viewers, id) {
            self.survival.untracked_dead.push(id);
        }
    }

    /// `removePlayerImmediately`: the player entity leaves; its data travels.
    pub(super) fn take_player(&mut self, id: EntityId, route: Route) -> Option<Traveller> {
        // `Player.remove`: the open menu closes (`doCloseContainer`) before the player leaves,
        // so it is never checked against the other world.
        let why = hybrid_game::hooks::codes::menu_flag::WORLD_LEFT;
        hybrid_game::menu::close_for_as(&mut self.level, id, why);
        // `removeVehicle` before the teleport or in `setRemoved` of the old player.
        self.level.leave_removed(id);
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
            self.untrack_leaving(id, &seen);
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
        let sprinting = !matches!(route, Route::Respawn { .. })
            && entity
                .flags()
                .contains(hybrid_world::entity::EntityFlags::SPRINTING);
        let pose = Some((entity.pose(), entity.dims())).filter(|(pose, _)| {
            !matches!(route, Route::Respawn { .. }) && !matches!(pose, Pose::Sleeping | Pose::Dying)
        });
        let tags = self.level.entities.tags_of(id).to_vec();
        let persistent = self.level.entities.persistent_data(id).cloned();
        let (removed, mut data) = self.level.entities.despawn_player(id)?;
        // `PlayerList.respawn` makes a new player with its own `ServerPlayerGameMode`: no dig
        // carries over. With one of the digging checks no dig carries into another world either.
        let play = &mut data.connection.play;
        if matches!(route, Route::Respawn { .. })
            || play.fast_break_check
            || play.delayed_break_check
        {
            play.reset_game_mode();
        }
        // The camera entity stays behind (`setCamera(this)` of the transition).
        data.connection.camera = None;
        Some(Traveller {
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
            pose,
            route,
            asked: false,
            tags,
            persistent,
            mount: None,
            removed_entities,
            attributes,
            sent_data,
        })
    }

    /// Places the entities whose destination is loaded, moves players through gateways whose
    /// exit is loaded and lets portal tickets and unasked travel areas expire.
    pub(crate) fn tick_travel(&mut self, global: &Global) {
        self.place_arrivals(global, &std::sync::Arc::clone(&self.frame));
        self.expire_travel_areas();
        self.send_deferred_trees(global);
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
                    self.send_entity(ctx, entity, kind, entry, removed_here);
                    // Still here when it did not go, or waits to: it is gone all the same.
                    if removed_here && self.level.entities.store.contains(entity) {
                        self.level.despawn(entity);
                    }
                }
                TravelRequest::PearlOwner { owner, arrival } => {
                    let Some(world) = ctx.global.roster.players.world_of(Uuid(owner)) else {
                        continue;
                    };
                    let target = self.id;
                    if world == target {
                        // The owner came here meanwhile; it travels like from another world.
                        if let Some(departure) = self.follow_pearl(owner, target, arrival) {
                            self.depart(ctx.global, departure);
                        }
                        continue;
                    }
                    // With the other worlds at hand (sequential), the owner leaves its world at
                    // once and lands in this tick, like Vanilla's; else its world keeps the
                    // departure for the server's travel step.
                    let global = ctx.global;
                    if let Some(others) = ctx.others
                        && others.has(world.index())
                    {
                        let time = global.world.level.game_time();
                        others.with(world.index(), |w| {
                            w.level.set_game_time(time);
                            let Some(departure) = w.follow_pearl(owner, target, arrival) else {
                                return;
                            };
                            let pair = super::step::Pair::Two {
                                source: w,
                                target: self,
                            };
                            if let Some(departure) = super::step::step(global, pair, departure) {
                                w.add_departure(departure);
                            }
                        });
                        continue;
                    }
                    ctx.in_world(world, move |w: &mut ServerWorld| {
                        if let Some(departure) = w.follow_pearl(owner, target, arrival) {
                            w.add_departure(departure);
                        }
                    });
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
