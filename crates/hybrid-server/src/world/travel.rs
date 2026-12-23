//! Players changing places through portals and respawns (`Entity.teleport` with a
//! `TeleportTransition`, `PlayerList.respawn`).
//!
//! A change of world is a [`Departure`] the world the player is in keeps until the new world
//! has loaded the chunks its destination needs (the exit portal search, the End platform);
//! then one step with both worlds at hand ([`step`]) finds or builds the exit, takes the
//! player out of its world and places it in the new one with the packets of a dimension
//! change. Until that step the player stays a player of its world like any other; a player
//! that cannot arrive (a spectator without an exit portal, a cancelled event) stays where it
//! is. End gateways move players and other entities within their world. Ender pearls bring
//! their owners over from other worlds. See `docs/architecture/travel.md`.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::names;

use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_game::block;
use hybrid_game::mob;
use hybrid_game::player::PlayerData;
use hybrid_game::portal::{self, EntryPortal, PearlArrival};

use hybrid_protocol::packets::play::clientbound::relative;
use hybrid_world::chunks::{FULL_LEVEL, TicketId};
use hybrid_world::entity::{Dimensions, EntityId, NetworkId, Pose};

use super::{ServerWorld, WorldId};
use crate::dimensions::Environment;
use crate::global::Global;

mod landing;
mod placement;
mod stop;
use landing::respawn_dimension;
use placement::containing;
pub(crate) use placement::valid_destination;

mod arrival;
mod departure;
mod refused;
pub(crate) mod step;
pub(crate) use refused::Returning;
pub(crate) use step::{Departure, Departures, TravelArea};

/// The overworld: where players respawn and where the End's exit portal leads.
const OVERWORLD: WorldId = WorldId(0);
/// The Nether.
const NETHER: WorldId = WorldId(1);
/// The End.
const END: WorldId = WorldId(2);

/// Whether nether portals of `world` lead to the overworld: the Nether, or an extra world of
/// the nether environment (Bukkit's `getTypeKey() == LevelStem.NETHER`).
fn is_nether(global: &Global, world: WorldId) -> bool {
    global
        .world
        .dimensions
        .extra_environment(world)
        .map_or(world == NETHER, |e| e == Environment::Nether)
}

/// `CraftDimensionUtil.getMainDimensionKey`: an extra world counts as the default world's
/// dimension of its environment (Bukkit's `getTypeKey`), other worlds as their own dimension.
fn main_dimension(global: &Global, world: WorldId) -> Option<&str> {
    let dimensions = &global.world.dimensions;
    match dimensions.extra_environment(world) {
        Some(Environment::Normal) => Some(names::dimension::OVERWORLD),
        Some(Environment::Nether) => Some(names::dimension::THE_NETHER),
        Some(Environment::TheEnd) => Some(names::dimension::THE_END),
        None => dimensions.name(world),
    }
}

/// `TicketType.PORTAL`: ticks a portal ticket keeps the chunks around an arrival loaded.
const PORTAL_TICKET_TICKS: u64 = 300;

/// A portal ticket (load and simulation) with the tick it expires (`TicketType.PORTAL`).
#[derive(Debug)]
pub(crate) struct PortalTicket {
    until: u64,
    pos: ChunkPos,
    level: u8,
    load: TicketId,
    simulation: TicketId,
}

/// `ClientboundRespawnPacket.KEEP_ALL_DATA`: what the client keeps on a dimension change.
const KEEP_ALL_DATA: u8 = 3;

/// `LevelEvent.SOUND_PORTAL_TRAVEL`.
const PORTAL_TRAVEL_SOUND: i32 = 1032;

/// A player taken out of its world inside the hand-over step ([`step`]), placed in the new
/// world in the same step.
pub(crate) struct Traveller {
    uuid: u128,
    network_id: NetworkId,
    data: PlayerData,
    /// The world it left.
    from: WorldId,
    /// The view and simulation distance of the world it left (what its client uses).
    distances: (i32, i32),
    /// Where it was when it left.
    pos: Vec3,
    velocity: Vec3,
    y_rot: f32,
    x_rot: f32,
    sprinting: bool,
    /// Its pose and size, which stay until its next tick (`ServerPlayer.teleport` keeps the
    /// player); none after a respawn, whose player is new, and for a sleeper, who woke.
    pose: Option<(Pose, Dimensions)>,
    route: Route,
    /// The plugins chose where it respawns ([`landing`]): what it does not keep of its
    /// inventory is gone already, what it holds now stays.
    asked: bool,
    /// Its entity tags (`entityTags`), kept like `PlayerList.respawn` and `teleport` do.
    tags: Vec<String>,
    /// The plugins' persistent data.
    persistent: Option<hybrid_nbt::Compound>,
    /// The vehicle (by UUID) it rides again on arrival: it came along with it through a portal
    /// (`teleportCrossDimension`, `startRiding(newEntity, true, false)`).
    mount: Option<u128>,
    /// Network ids the player tracked in `from` (`removePlayerImmediately` → `ChunkMap.removeEntity`
    /// runs after `ClientboundRespawnPacket` on cross-dimension travel).
    removed_entities: Vec<i32>,
    /// Attribute changes not sent yet (`attributesToSync` of the same player); none after a
    /// respawn, whose player is new.
    attributes: Vec<hybrid_protocol::packets::play::clientbound::UpdateAttributes>,
    /// What was sent of its synched data in `from` (none after a respawn, whose player is
    /// new): values not sent there yet go out after the arrival.
    sent_data: Option<hybrid_game::player::SentData>,
}

/// Where a traveller goes in its new world.
enum Route {
    /// Through a nether portal (`NetherPortalBlock.getPortalDestination`): the closest exit
    /// portal to `approx` within the search radius, or a new one.
    NetherPortal {
        /// The entity's position scaled to this world (`getTeleportationScale`).
        scaled: Vec3,
        /// `scaled` clamped to this world's border, set on arrival.
        approx: BlockPos,
        to_nether: bool,
        entry: EntryPortal,
    },
    /// Through an End portal into the End: onto the obsidian platform.
    EndPlatform,
    /// Through the End's exit portal (`findRespawnPositionAndUseSpawnBlock`): the world spawn.
    Spawn,
    /// `PlayerList.respawn` after death, or after the end credits (`keep_all`); `by_plugin`: a
    /// plugin asked for it.
    Respawn { keep_all: bool, by_plugin: bool },
    /// To where its ender pearl landed (`ThrownEnderpearl.onHit` across worlds).
    Pearl(PearlArrival),
    /// `/tp` and `/teleport` into this world (`TeleportCommand.performTeleport`): to an exact
    /// place, without motion. `relatives`: what the client keeps ([`relative`] bits): the
    /// rotation when none was given, the motion a plugin's teleport keeps.
    Command {
        pos: Vec3,
        y_rot: f32,
        x_rot: f32,
        relatives: i32,
    },
    /// As a passenger of a vehicle that went through a portal (`calculatePassengerTransition`):
    /// its own landing next to the vehicle's.
    Passenger(landing::Landing),
}

/// An entity besides players on its way into a world through a portal
/// (`teleportCrossDimension` without passengers).
pub(crate) struct EntityTraveller {
    _transit: Option<hybrid_storage::journal::Transit>,
    /// The world it goes back to when it finds no landing; none when its landing is known, or
    /// when it is gone in its world all the same ([`portal::TravelRequest::Portal`]).
    home: Option<WorldId>,
    /// Its stored data (`restoreFrom`), without passengers.
    nbt: hybrid_nbt::Compound,
    /// Its box size when it left.
    width: f32,
    height: f32,
    /// `portalCooldown`, which `restoreFrom` takes over.
    cooldown: i32,
    route: Route,
    /// The stored data of the other entities riding it or its passengers, the innermost first,
    /// each with the vehicle (by UUID) it rides again: they come along.
    passengers: Vec<(hybrid_nbt::Compound, Option<u128>)>,
    /// The players riding it (or riding its passengers): they come along and ride again.
    riders: Vec<Traveller>,
}

/// An entity waiting for the chunks around its destination.
pub(crate) struct EntityWaiting {
    traveller: EntityTraveller,
    area: Option<(ChunkPos, i32, TicketId)>,
}

/// An entity in an End gateway waiting for the chunks the gateway's exit needs (Vanilla loads
/// them on the spot).
pub(crate) struct GatewayWait {
    entity: EntityId,
    /// The gateway it entered.
    entry: BlockPos,
    /// The chunks requested so far, each with the ticket that loads it.
    tickets: Vec<(ChunkPos, TicketId)>,
}

/// What a plugin made of an End gateway's teleport ([`ServerWorld::gateway_event`]).
enum GatewayExit {
    /// It does not happen.
    Cancelled,
    /// To the gateway's exit.
    Exit,
    /// To this place in the world.
    Elsewhere(Vec3),
}

/// `Relative.union(Relative.DELTA, Relative.ROTATION)`: velocity and rotation are kept.
const KEEP_MOTION_AND_ROTATION: i32 = KEEP_MOTION | relative::Y_ROT | relative::X_ROT;

/// `Relative.DELTA`: the velocity is kept, turned by the rotation change.
pub(super) const KEEP_MOTION: i32 =
    relative::DELTA_X | relative::DELTA_Y | relative::DELTA_Z | relative::ROTATE_DELTA;

impl ServerWorld {
    /// `EndGatewayBlock.getPortalDestination`: the player moves to the gateway's exit once the
    /// chunks it needs are loaded; a gateway in the End without an exit (from the dragon
    /// fight) gets one first.
    pub(super) fn enter_gateway(&mut self, id: EntityId, entry: BlockPos) {
        if self.gateway_waits.iter().any(|w| w.entity == id) {
            return;
        }
        let mut wait = GatewayWait {
            entity: id,
            entry,
            tickets: Vec::new(),
        };
        if !self.use_gateway(&mut wait) {
            self.gateway_waits.push(wait);
        }
    }

    /// `getPortalPosition` and the teleport for `wait`, or tickets for the chunks that are
    /// missing; whether the wait is over.
    fn use_gateway(&mut self, wait: &mut GatewayWait) -> bool {
        let Some(gateway) = block::portal_gateway(&self.level, wait.entry) else {
            return true;
        };
        let exit = gateway.exit;
        let needed = match (exit, gateway.exact) {
            (None, _) if self.level.settings.end_stem => {
                block::gateway_exit_chunks(&self.level, wait.entry)
            }
            (None, _) => return true,
            (Some(_), true) => Vec::new(),
            // `findExitPosition` looks 5 blocks around the exit.
            (Some(exit), false) => {
                let center = exit.chunk();
                (center.x - 1..=center.x + 1)
                    .flat_map(|x| (center.z - 1..=center.z + 1).map(move |z| ChunkPos::new(x, z)))
                    .filter(|&pos| !self.level.chunks.is_loaded_full(pos))
                    .collect()
            }
        };
        if !needed.is_empty() {
            for pos in needed {
                if !wait.tickets.iter().any(|&(p, _)| p == pos) {
                    let ticket = self.level.chunks.add_ticket(pos, FULL_LEVEL);
                    wait.tickets.push((pos, ticket));
                }
            }
            return false;
        }
        if exit.is_none() {
            block::create_gateway_exit(&mut self.level, wait.entry);
        }
        let destination = block::portal_gateway(&self.level, wait.entry)
            .and_then(|gateway| block::gateway_destination(&self.level, gateway));
        if let Some(pos) = destination {
            match self.gateway_event(wait.entity, pos) {
                GatewayExit::Cancelled => {}
                GatewayExit::Exit => self.teleport_through_gateway(wait.entity, pos, None),
                GatewayExit::Elsewhere(to) => {
                    self.teleport_through_gateway(wait.entity, pos, Some(to));
                }
            }
        }
        true
    }

    /// The plugins' portal event (`hybrid_abi::events::event::ENTITY_PORTAL`) of an entity about to
    /// go through an End gateway to `exit`.
    fn gateway_event(&self, id: EntityId, exit: BlockPos) -> GatewayExit {
        let Some(hooks) = self
            .level
            .hooks_for(hybrid_game::hooks::EventKind::EntityPortal)
        else {
            return GatewayExit::Exit;
        };
        let Some(entity) = self.level.entities.store.get(id) else {
            return GatewayExit::Cancelled;
        };
        let rot = entity.rot();
        let to = Vec3::new(
            f64::from(exit.x) + 0.5,
            f64::from(exit.y),
            f64::from(exit.z) + 0.5,
        );
        let mut ev = hybrid_game::hooks::Event {
            entity: entity.uuid(),
            entity_type: entity.kind().name().to_owned(),
            cause: hybrid_abi::events::portal_kind::END_GATEWAY,
            from: hybrid_game::hooks::Place::looking(entity.pos(), rot.y_rot, rot.x_rot),
            to: hybrid_game::hooks::Place::at(to),
            ..hybrid_game::hooks::Event::new(hybrid_game::hooks::EventKind::EntityPortal)
        };
        hooks.event(hybrid_game::hooks::HookWorld::of(&self.level), &mut ev);
        let new = ev.to.vec();
        if ev.cancelled {
            GatewayExit::Cancelled
        } else if new == to || !valid_destination(new) {
            GatewayExit::Exit
        } else {
            GatewayExit::Elsewhere(new)
        }
    }

    /// The gateway's teleport within this world: to the bottom centre of `exit` (or where a
    /// plugin sent it, `elsewhere`), players keeping velocity and rotation, then
    /// `PLACE_PORTAL_TICKET`.
    /// The gateway's teleport within this world: to the bottom centre of `exit` (or where a
    /// plugin sent it, `elsewhere`), players keeping velocity and rotation, then
    /// `PLACE_PORTAL_TICKET`.
    fn teleport_through_gateway(&mut self, id: EntityId, exit: BlockPos, elsewhere: Option<Vec3>) {
        let hooks = self
            .level
            .hooks_for(hybrid_game::hooks::EventKind::PlayerTeleport);
        let pos = if self.level.entities.player(id).is_some() {
            let mut pos = elsewhere.unwrap_or(Vec3::new(
                f64::from(exit.x) + 0.5,
                f64::from(exit.y),
                f64::from(exit.z) + 0.5,
            ));
            // Bukkit's `PlayerTeleportEvent` (`END_GATEWAY`): cancelled, the player stays; a
            // handler may move the exit within this world.
            let mut turn = (0.0, 0.0);
            if let Some(hooks) = &hooks
                && let Some(rot) = self.level.entities.store.get(id).map(|e| e.rot())
            {
                let hooks: &dyn hybrid_game::hooks::GameHooks = &**hooks;
                let to = hybrid_game::hooks::Place::looking(pos, rot.y_rot, rot.x_rot);
                let Some(place) = hybrid_game::player::teleport_event(
                    Some(hooks),
                    hybrid_game::hooks::HookWorld::of(&self.level),
                    id,
                    hybrid_abi::events::teleport_cause::END_GATEWAY,
                    to,
                ) else {
                    return;
                };
                if place.world.is_none() {
                    pos = place.vec();
                    turn = (place.yaw - rot.y_rot, place.pitch - rot.x_rot);
                }
            }
            let Some(pos) = hybrid_game::player::teleport_within_world(
                &mut self.level.entities,
                id,
                pos,
                turn.0,
                turn.1,
                KEEP_MOTION_AND_ROTATION,
            ) else {
                return;
            };
            pos
        } else {
            let entities = &mut self.level.entities;
            let pos = portal::teleport_through_gateway(entities, id, exit);
            match elsewhere {
                Some(to) => {
                    if let Some(mut e) = entities.store.get_mut(id) {
                        e.set_pos(to);
                        e.set_old_pos();
                    }
                    to
                }
                None => pos,
            }
        };
        self.place_portal_ticket(containing(pos));
    }

    /// The player `uuid` of this world goes to `target`, where its ender pearl landed
    /// (`isAllowedToTeleportOwner`: alive; `isAcceptingMessages`): its departure, `None` when
    /// it may not or a plugin cancelled its teleport.
    fn follow_pearl(
        &mut self,
        uuid: u128,
        target: WorldId,
        arrival: PearlArrival,
    ) -> Option<Departure> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        let allowed = self.level.entities.player(id).is_some_and(|p| {
            !p.survival.is_dead_or_dying()
                && !p.survival.portal.won_game
                && !p.connection.sink.is_closed()
        });
        if !allowed {
            return None;
        }
        // Bukkit's `PlayerTeleportEvent` (`ENDER_PEARL`): cancelled, the owner stays; a
        // handler may move the landing within the pearl's world.
        let mut arrival = arrival;
        if let Some(hooks) = self
            .level
            .hooks_for(hybrid_game::hooks::EventKind::PlayerTeleport)
            && let Some(rot) = self.level.entities.store.get(id).map(|e| e.rot())
        {
            let to = hybrid_game::hooks::Place {
                world: (target != self.id).then_some(u32::from(target.0)),
                ..hybrid_game::hooks::Place::looking(arrival.pos, rot.y_rot, rot.x_rot)
            };
            let hooks: &dyn hybrid_game::hooks::GameHooks = &*hooks;
            let place = hybrid_game::player::teleport_event(
                Some(hooks),
                hybrid_game::hooks::HookWorld::of(&self.level),
                id,
                hybrid_abi::events::teleport_cause::ENDER_PEARL,
                to,
            )?;
            if place.world == to.world {
                arrival.pos = place.vec();
            }
        }
        Some(self.departure(id, target, Route::Pearl(arrival)))
    }

    /// The end of a player's trip to its ender pearl: the endermite where it was (in this
    /// world, as Vanilla adds it to the pearl's level), the portal cooldown, then
    /// [`ender_pearl::land`].
    fn pearl_landed(
        &mut self,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        id: EntityId,
        arrival: PearlArrival,
        from: (Vec3, f32),
    ) {
        let state = &global.world.level;
        let values = std::sync::Arc::clone(&self.level.values);
        let hooks = crate::plugins::hooks(global, &self.dimension);
        let mut random = self.level.lend_random();
        let chunks = &self.level.chunks;
        let blocks = crate::survival::WorldBlocks(chunks);
        let (weather, climate) = (self.survival.weather, self.survival.climate().cloned());
        let raining =
            move |pos| crate::survival::raining_at(chunks, climate.as_deref(), &weather, pos);
        let mut no_gateway = |_| false;
        let dimension = self.dimension.clone();
        let names = |name: &str, uuid| crate::scoreboard::display_name(&global.parts(), name, uuid);
        let teams = |holder: &str| crate::scoreboard::entity_team(&global.parts(), holder);
        let game = global.world.game();
        let mut env = self.survival.env(
            Some(&*game),
            &self.level.seeds,
            &mut random,
            state,
            &values,
            &blocks,
            &raining,
            &dimension,
            &mut no_gateway,
            &hooks,
            &names,
            &teams,
        );
        let mut taken = std::mem::take(&mut self.level.entities);
        let entities = &mut taken;
        env.level = Some(&self.level);
        if arrival.endermite {
            env.out.push(hybrid_game::survival::Effect::SpawnMob {
                kind: hybrid_data::entity::ids::ENDERMITE,
                pos: from.0,
                y_rot: from.1,
                velocity: Vec3::ZERO,
            });
        }
        if arrival.cooldown
            && let Some(p) = entities.player_mut(id)
        {
            p.survival.portal.cooldown = portal::PLAYER_PORTAL_COOLDOWN;
        }
        mob::ender_pearl_land(entities, &mut env, id);
        self.level.entities = taken;
        self.level.restore_random(random);
        self.survival.deliver(&mut self.level, global, frame);
    }
}

/// The chunks a traveller's destination needs before it can be placed: the exit portal search,
/// the End platform, the place of a teleport command.
fn arrival_area(route: &Route) -> Option<(ChunkPos, i32)> {
    match route {
        Route::NetherPortal {
            approx, to_nether, ..
        } => Some((approx.chunk(), portal::search_chunk_radius(*to_nether))),
        Route::EndPlatform => Some((
            portal::END_SPAWN_POINT.chunk(),
            portal::PORTAL_TICKET_RADIUS,
        )),
        Route::Command { pos, .. } | Route::Passenger(landing::Landing { pos, .. }) => Some((
            ChunkPos::new(
                hybrid_base::math::floor(pos.x) >> 4,
                hybrid_base::math::floor(pos.z) >> 4,
            ),
            1,
        )),
        Route::Spawn | Route::Respawn { .. } | Route::Pearl(_) => None,
    }
}
