//! The hand-over step of a change of world (`docs/architecture/travel.md`). The world a player
//! is in keeps its [`Departure`] until the target world has loaded the chunks of the route;
//! then one step with both worlds at hand finds the landing (the source held, so the plugins'
//! calls reach the player there), asks the plugins where a respawn goes (which may point the
//! departure to another world), fires the teleport event against the source, takes the
//! player out and places it in the target. Nothing of the player is copied before the step,
//! and an aborted step (no landing, a cancelled event) leaves it untouched.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hybrid_abi::events::event;
use hybrid_base::{ChunkPos, Vec3};
use hybrid_config::GameMode;
use hybrid_world::chunks::{FULL_LEVEL, TicketId};
use hybrid_world::entity::EntityId;

use super::landing::{Landing, respawn_dimension};
use super::{Route, arrival_area, placement};
use crate::global::Global;
use crate::player_list::Uuid;
use crate::world::{ServerWorld, TickContext, WorldId};

/// How many [`Departure`]s exist in all worlds: the server's travel step runs only while there
/// are any. Changed only by the departures' own guard (created: up, dropped: down).
#[derive(Debug, Default, Clone)]
pub(crate) struct Departures(Arc<AtomicUsize>);

impl Departures {
    /// Whether a departure waits somewhere.
    pub(crate) fn pending(&self) -> bool {
        self.0.load(Ordering::Acquire) != 0
    }

    /// The number of departures alive.
    pub(crate) fn count(&self) -> usize {
        self.0.load(Ordering::Acquire)
    }
}

/// Counts one departure while it lives.
struct Pending(Arc<AtomicUsize>);

impl Pending {
    fn new(departures: &Departures) -> Self {
        departures.0.fetch_add(1, Ordering::AcqRel);
        Pending(Arc::clone(&departures.0))
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A player, or another entity with what rides it, about to leave its world for
/// `target`. Owner: the world it is in ([`ServerWorld::departures`]). It holds nothing of what
/// it moves: until the step the player stays a player of its world like any other.
pub(crate) struct Departure {
    uuid: u128,
    id: EntityId,
    target: WorldId,
    /// The target slot's generation at the request: a world loaded into the slot since is
    /// another world, and the departure goes.
    generation: Option<u32>,
    route: Route,
    /// An entity besides players: its whole passenger stack moves in the step.
    vehicle: bool,
    /// The motion is dropped (`TeleportCommand.performTeleport`, plugin teleports).
    still: bool,
    /// The bed or anchor in another world is gone: `target` is the world of the default spawn.
    missing: bool,
    /// The plugins were asked where the player respawns ([`ServerWorld::respawn_place`]).
    asked: bool,
    /// Where they send it, once `target` is the world of it.
    chosen: Option<Landing>,
    _pending: Pending,
}

impl Departure {
    /// The world it goes to.
    pub(crate) fn target(&self) -> WorldId {
        self.target
    }

    /// The motion is dropped on arrival.
    pub(super) fn drop_motion(mut self) -> Self {
        self.still = true;
        self
    }
}

/// The chunks a waiting departure needs in its target world, with the ticket that loads them.
/// Owner: the target world ([`ServerWorld::travel_areas`]).
pub(crate) struct TravelArea {
    source: WorldId,
    uuid: u128,
    center: ChunkPos,
    radius: i32,
    ticket: TicketId,
    /// The target's tick the step last asked for it: an area no step asks for any more (its
    /// departure went another way, its world unloaded) goes after one tick.
    asked: u64,
}

/// The worlds of a step: the one the player leaves and the one it goes to, or one for both.
pub(crate) enum Pair<'a> {
    One(&'a mut ServerWorld),
    Two {
        source: &'a mut ServerWorld,
        target: &'a mut ServerWorld,
    },
}

impl Pair<'_> {
    fn source(&mut self) -> &mut ServerWorld {
        match self {
            Pair::One(world) | Pair::Two { source: world, .. } => world,
        }
    }

    fn target(&mut self) -> &mut ServerWorld {
        match self {
            Pair::One(world) | Pair::Two { target: world, .. } => world,
        }
    }

    /// Runs `f` on the target; the source waits held meanwhile, so the plugin calls of `f`'s
    /// events reach it.
    fn in_target<R>(&mut self, global: &Global, f: impl FnOnce(&mut ServerWorld) -> R) -> R {
        match self {
            Pair::One(world) => f(world),
            Pair::Two { source, target } => crate::plugins::holding(global, source, || f(target)),
        }
    }

    /// Runs `f` on the source, the target held meanwhile.
    fn in_source<R>(&mut self, global: &Global, f: impl FnOnce(&mut ServerWorld) -> R) -> R {
        match self {
            Pair::One(world) => f(world),
            Pair::Two { source, target } => crate::plugins::holding(global, target, || f(source)),
        }
    }

    /// Links both worlds in the journal: their next commit is a joint one, so a cut never has
    /// what moved in both worlds or in neither.
    fn link(&mut self, global: &Global) {
        if let Pair::Two { source, target } = self
            && let Some(journal) = global.world.level.writer().journal()
        {
            journal.link(source.id.0);
            journal.link(target.id.0);
        }
    }
}

/// What the landing search and the teleport event read of a leaving player in its world.
pub(super) struct Leaver {
    pub(super) uuid: u128,
    pub(super) from: WorldId,
    pub(super) pos: Vec3,
    pub(super) y_rot: f32,
    pub(super) x_rot: f32,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) spectator: bool,
    pub(super) respawn: Option<hybrid_game::survival::RespawnConfig>,
}

impl ServerWorld {
    /// A departure of the player (or vehicle) `id` of this world to `target` by `route`.
    pub(super) fn departure(&self, id: EntityId, target: WorldId, route: Route) -> Departure {
        let uuid = self.level.entities.store.get(id).map_or(0, |e| e.uuid());
        Departure {
            uuid,
            id,
            target,
            generation: self.frame.global.world.dimensions.generation(target),
            route,
            vehicle: false,
            still: false,
            missing: false,
            asked: false,
            chosen: None,
            _pending: Pending::new(&self.frame.global.departures),
        }
    }

    /// A departure of the entity `id` (not a player) with everything that rides it.
    pub(super) fn vehicle_departure(
        &self,
        id: EntityId,
        target: WorldId,
        route: Route,
    ) -> Departure {
        Departure {
            vehicle: true,
            ..self.departure(id, target, route)
        }
    }

    /// A command's departure of the player `id` to `pos` in `target`.
    #[cfg(test)]
    pub(crate) fn command_departure(&self, id: EntityId, target: WorldId, pos: Vec3) -> Departure {
        let route = Route::Command {
            pos,
            y_rot: 0.0,
            x_rot: 0.0,
            relatives: 0,
        };
        self.departure(id, target, route)
    }

    /// An End portal's departure of the player `id` into the End `target`.
    #[cfg(test)]
    pub(crate) fn end_departure(&self, id: EntityId, target: WorldId) -> Departure {
        self.departure(id, target, Route::EndPlatform)
    }

    /// Keeps `departure` until the server's travel step moves it; a newer departure of the
    /// same player replaces an older one.
    pub(crate) fn add_departure(&mut self, departure: Departure) {
        self.departures.retain(|d| d.uuid != departure.uuid);
        self.departures.push(departure);
    }

    /// Takes the departures for the server's travel step.
    pub(crate) fn take_departures(&mut self) -> Vec<Departure> {
        std::mem::take(&mut self.departures)
    }

    /// Gives back a departure that still waits, unless a newer one of the same player came
    /// meanwhile (a plugin's teleport during the step).
    pub(crate) fn keep_departure(&mut self, departure: Departure) {
        if !self.departures.iter().any(|d| d.uuid == departure.uuid) {
            self.departures.push(departure);
        }
    }

    /// Marks the players that wait to leave (`on`) for this tick's player ticks, or clears the
    /// marks again: they enter no portals meanwhile (`departing` of their portal state).
    pub(crate) fn mark_departing(&mut self, on: bool) {
        for departure in &self.departures {
            if let Some(player) = self.level.entities.player_mut(departure.id) {
                player.survival.portal.departing = on;
            }
        }
    }

    /// Marks the players of `ids` that went through a portal in this tick and wait to leave:
    /// the rest of their tick runs in the target after the step (`finish_portal_tick`), so
    /// this world's connection tick leaves them out, as Vanilla's teleport inside `doTick`
    /// does. The marks go after the connection tick ([`Self::mark_departing`]).
    pub(crate) fn mark_portal_leavers(&mut self, ids: impl Iterator<Item = EntityId>) {
        for id in ids {
            if self.departures.iter().any(|d| d.id == id)
                && let Some(player) = self.level.entities.player_mut(id)
            {
                player.survival.portal.departing = true;
            }
        }
    }

    /// The number of departures here (the debug check of [`Departures`]).
    pub(crate) fn departure_count(&self) -> usize {
        self.departures.len()
    }

    /// Runs the step of `departure` now when the target is at hand (this world, or another
    /// one the sequential tick reaches), else keeps it for the server's travel step.
    pub(super) fn depart_now(&mut self, ctx: &mut TickContext<'_>, departure: Departure) {
        let global = ctx.global;
        let target = departure.target;
        let waiting = if target == self.id {
            step(global, Pair::One(self), departure)
        } else if let Some(others) = ctx.others
            && others.has(target.index())
        {
            let mut departure = Some(departure);
            let mut waiting = None;
            let time = global.world.level.game_time();
            others.with(target.index(), |world| {
                // On the overworld's time, as `TickContext::in_world` runs it.
                world.level.set_game_time(time);
                if let Some(d) = departure.take() {
                    waiting = step(
                        global,
                        Pair::Two {
                            source: self,
                            target: world,
                        },
                        d,
                    );
                }
            });
            waiting.or(departure)
        } else {
            Some(departure)
        };
        match waiting {
            // The respawn goes to another world: its step runs with that one.
            Some(departure) if departure.target != target => self.depart_now(ctx, departure),
            Some(departure) => self.add_departure(departure),
            None => {}
        }
    }

    /// The world `departure` goes to is not there any more: a respawn is asked for again
    /// (the player would wait on its death screen for good), else the player stays.
    pub(crate) fn target_gone(&mut self, departure: &Departure) {
        if let Route::Respawn { by_plugin, .. } = departure.route {
            self.players.request_respawn(departure.id, by_plugin);
        }
    }

    /// Whether the player `id` may still leave by `route`: alive and connected, or for a
    /// respawn still dead (or past the credits).
    fn may_leave(&self, id: EntityId, route: &Route) -> bool {
        let Some(player) = self.level.entities.player(id) else {
            return false;
        };
        let survival = &player.survival;
        match route {
            Route::Respawn { keep_all: true, .. } => survival.portal.won_game,
            Route::Respawn {
                keep_all: false, ..
            } => survival.is_dead_or_dying(),
            Route::Command { .. } => true,
            _ => {
                !survival.is_dead_or_dying()
                    && !survival.portal.won_game
                    && !player.connection.sink.is_closed()
            }
        }
    }

    /// What the landing search and the teleport event read of the leaving player `id`.
    fn leaver(&self, id: EntityId) -> Option<Leaver> {
        let entity = self.level.entities.store.get(id)?;
        let player = self.level.entities.player(id)?;
        let (width, height) = placement::size(&entity.aabb());
        let rot = entity.rot();
        Some(Leaver {
            uuid: entity.uuid(),
            from: self.id,
            pos: entity.pos(),
            y_rot: rot.y_rot,
            x_rot: rot.x_rot,
            width,
            height,
            spectator: player.game_mode == GameMode::Spectator,
            respawn: player.survival.respawn.clone(),
        })
    }

    /// Whether the area `route` needs here is full; else its ticket is asked for (once per
    /// departure, kept while the step asks for it every tick).
    fn prepared(&mut self, route: &mut Route, source: WorldId, uuid: u128) -> bool {
        if let Route::NetherPortal { scaled, approx, .. } = route {
            // `newWorldBorder.clampToBounds`.
            *approx = self
                .level
                .border
                .clamp_to_bounds(scaled.x, scaled.y, scaled.z);
        }
        let area = arrival_area(route);
        let index = self
            .travel_areas
            .iter()
            .position(|a| a.source == source && a.uuid == uuid);
        let full = area.is_none_or(|(center, radius)| self.area_loaded(center, radius));
        let same = |a: &TravelArea| area == Some((a.center, a.radius));
        if let Some(i) = index
            && (full || !self.travel_areas.get(i).is_some_and(same))
        {
            let old = self.travel_areas.swap_remove(i);
            self.level.chunks.remove_ticket(old.ticket);
            self.update_urgent_spawns();
        }
        if full {
            return true;
        }
        let now = self.ticks;
        if let Some(a) = self
            .travel_areas
            .iter_mut()
            .find(|a| a.source == source && a.uuid == uuid)
        {
            a.asked = now;
            return false;
        }
        if let Some((center, radius)) = area {
            let level = FULL_LEVEL.saturating_sub(u8::try_from(radius).unwrap_or(u8::MAX));
            let ticket = self.level.chunks.add_ticket(center, level);
            // The ticket makes chunks this world still holds full at once.
            if self.area_loaded(center, radius) {
                self.level.chunks.remove_ticket(ticket);
                return true;
            }
            self.travel_areas.push(TravelArea {
                source,
                uuid,
                center,
                radius,
                ticket,
                asked: now,
            });
            self.update_urgent_spawns();
        }
        false
    }

    /// Drops the areas no step asked for since the last tick.
    pub(super) fn expire_travel_areas(&mut self) {
        let now = self.ticks;
        let before = self.travel_areas.len();
        let chunks = &mut self.level.chunks;
        self.travel_areas.retain(|a| {
            let keep = now <= a.asked + 1;
            if !keep {
                chunks.remove_ticket(a.ticket);
            }
            keep
        });
        if self.travel_areas.len() != before {
            self.update_urgent_spawns();
        }
    }

    /// The areas waiting departures need full here (centre, radius): they go before the other
    /// chunk work like a join's ([`ServerWorld::update_urgent_spawns`]).
    pub(in crate::world) fn arrival_areas(&self) -> impl Iterator<Item = (ChunkPos, u8)> + '_ {
        self.travel_areas
            .iter()
            .map(|a| (a.center, u8::try_from(a.radius).unwrap_or(u8::MAX)))
    }

    /// Drops the waiting departures and the areas asked for here (the world stops).
    pub(super) fn drop_travel(&mut self) {
        self.departures.clear();
        for area in std::mem::take(&mut self.travel_areas) {
            self.level.chunks.remove_ticket(area.ticket);
        }
    }
}

/// The hand-over step of `departure` with its worlds at hand: `Some` while it waits for the
/// target's chunks or goes on to another world ([`Departure::target`] changed: a plugin sent
/// the respawn there, or the bed or anchor in this one is gone), `None` once it is done, aborted
/// (the player stays untouched) or stale.
pub(crate) fn step(
    global: &Global,
    mut pair: Pair<'_>,
    mut departure: Departure,
) -> Option<Departure> {
    // The target's world was unloaded since the request (another may use its slot now).
    if global.world.dimensions.generation(departure.target) != departure.generation {
        pair.source().target_gone(&departure);
        return None;
    }
    if departure.vehicle {
        return step_vehicle(global, pair, departure);
    }
    let source = pair.source();
    let from = source.id;
    let id = source
        .level
        .entities
        .player_by_uuid(departure.uuid)
        // Once asked, a respawn happens whatever the handlers made of the player.
        .filter(|&id| {
            id == departure.id && (departure.asked || source.may_leave(id, &departure.route))
        })?;
    let leaver = source.leaver(id)?;
    if !pair
        .target()
        .prepared(&mut departure.route, from, departure.uuid)
    {
        return Some(departure);
    }
    let target = pair.target().id;
    let mut landing = if let Some(landing) = departure.chosen.take() {
        landing
    } else {
        let ask = departure.route.respawn_reason().is_some()
            && global.plugin.plugins.wants(event::PLAYER_RESPAWN_LOCATION);
        let mut landing = pair.in_target(global, |t| {
            t.landing(global, &departure.route, &leaver, !ask)
        })?;
        // `TeleportTransition.missingRespawnBlock` is in `findRespawnDimension`.
        let fallback = respawn_dimension(global).0;
        if landing.missing && fallback != target {
            departure.missing = true;
            departure.target = fallback;
            departure.generation = global.world.dimensions.generation(fallback);
            return Some(departure);
        }
        landing.missing |= departure.missing;
        departure.asked = ask;
        if ask {
            ask_respawn(global, &mut pair, &mut departure, &leaver, landing)?
        } else {
            landing
        }
    };
    if departure.target != target {
        departure.chosen = Some(landing);
        return Some(departure);
    }
    let moved = pair.in_source(global, |s| {
        s.portal_teleport(&departure.route, &leaver, target, &mut landing)
    })?;
    let Departure {
        route,
        still,
        asked,
        ..
    } = departure;
    let through_portal = matches!(
        route,
        Route::NetherPortal { .. } | Route::EndPlatform | Route::Spawn
    );
    pair.link(global);
    let mut traveller = pair.in_source(global, |s| s.take_player(id, route))?;
    traveller.asked = asked;
    let portal = &mut traveller.data.survival.portal;
    portal.departing = false;
    if through_portal {
        // `handlePortal` sets it right before the teleport: it ran on while the player waited
        // for the target's chunks, and the portal there would send the player back.
        portal.cooldown = hybrid_game::portal::PLAYER_PORTAL_COOLDOWN;
    }
    // A plugin's teleport may keep the motion (`landing.relatives`).
    if moved || still && landing.relatives & super::KEEP_MOTION == 0 {
        traveller.velocity = Vec3::new(0.0, 0.0, 0.0);
    }
    if still {
        traveller.data.connection.movement.floating.reset_ticks();
    }
    global
        .roster
        .players
        .set_world(Uuid(traveller.uuid), target);
    pair.in_target(global, |t| {
        let frame = Arc::clone(&t.frame);
        t.place(global, &frame, traveller, landing);
    });
    None
}

/// Asks the plugins where the player respawns and points `departure` to the world they chose;
/// the landing there. An anchor that gives the place uses its charge only when nobody moved the
/// player (Paper's `consumeAnchorCharge`). `None` when the player is not here any more.
fn ask_respawn(
    global: &Global,
    pair: &mut Pair<'_>,
    departure: &mut Departure,
    leaver: &Leaver,
    landing: Landing,
) -> Option<Landing> {
    let place = pair
        .target()
        .respawn_place(&departure.route, leaver, &landing);
    let chosen = pair.in_source(global, |s| {
        s.ask_respawn_place(global, departure.id, &departure.route, &place)
    })?;
    if let Some((world, pos, [y_rot, x_rot])) = chosen {
        departure.target = world;
        departure.generation = global.world.dimensions.generation(world);
        return Some(Landing {
            pos,
            y_rot,
            x_rot,
            ..landing
        });
    }
    if place.anchor
        && matches!(
            departure.route,
            Route::Respawn {
                keep_all: false,
                ..
            }
        )
        && let Some(config) = &leaver.respawn
    {
        pair.in_target(global, |t| {
            hybrid_game::survival::use_anchor_charge(&mut t.level, config);
        });
    }
    Some(landing)
}

/// The step of an entity besides players: its landing, then the vehicle, its
/// other passengers and its players leave together and arrive together
/// (`teleportCrossDimension`).
fn step_vehicle(
    global: &Global,
    mut pair: Pair<'_>,
    mut departure: Departure,
) -> Option<Departure> {
    let source = pair.source();
    let from = source.id;
    let entity = source
        .level
        .entities
        .store
        .get(departure.id)
        .filter(|e| e.uuid() == departure.uuid)?;
    let (width, height) = placement::size(&entity.aabb());
    if !pair
        .target()
        .prepared(&mut departure.route, from, departure.uuid)
    {
        return Some(departure);
    }
    let Departure {
        uuid, id, route, ..
    } = departure;
    let landing: Landing = pair.in_target(global, |t| {
        t.entity_landing(global, &route, uuid, width, height)
    })?;
    move_stack(global, &mut pair, id, route, landing);
    None
}

/// Moves the entity `id` with what rides it from the source to `landing` in the target.
fn move_stack(
    global: &Global,
    pair: &mut Pair<'_>,
    id: EntityId,
    route: Route,
    landing: Landing,
) -> Option<()> {
    pair.link(global);
    let target = pair.target().id;
    let traveller = pair.in_source(global, |s| s.take_vehicle(global, id, target, route))?;
    pair.in_target(global, |t| {
        let frame = Arc::clone(&t.frame);
        t.place_entity_at(global, &frame, traveller, landing);
    });
    Some(())
}

impl ServerWorld {
    /// `Entity.teleport` of a plugin across worlds, both lent: the entity `uuid` (not a player)
    /// gets off its vehicle and is in `target` with what rides it when this returns; an error
    /// before it leaves changes nothing.
    pub(crate) fn move_entity_now(
        &mut self,
        global: &Global,
        uuid: u128,
        target: &mut Self,
        to: &hybrid_abi::Location,
        relatives: i32,
    ) -> Result<(), hybrid_abi::Status> {
        use hybrid_abi::status;
        let entities = &self.level.entities;
        let id = crate::commands::find_uuid(entities, uuid).ok_or(status::NOT_FOUND)?;
        let taken = |id| {
            let uuid = entities.store.get(id).map(|e| e.uuid());
            uuid.is_some_and(|u| crate::commands::find_uuid(&target.level.entities, u).is_some())
        };
        if entities.store.detached(id) || stack(entities, id).into_iter().any(taken) {
            return Err(status::DENIED);
        }
        let pos = Vec3::new(to.pos.x, to.pos.y, to.pos.z);
        if !placement::valid_destination(pos) || !to.yaw.is_finite() || !to.pitch.is_finite() {
            return Err(status::INVALID_ARGUMENT);
        }
        let landing = Landing {
            pos,
            y_rot: hybrid_base::math::wrap_degrees_f(to.yaw),
            x_rot: hybrid_base::math::wrap_degrees_f(to.pitch),
            relatives: relatives & super::KEEP_MOTION,
            sound: false,
            ticket: None,
            missing: false,
        };
        let route = Route::Passenger(landing);
        self.load_destination(global, target, &route)?;
        // `stopRiding`.
        if self.level.entities.vehicle_of(id).is_some() {
            hybrid_game::riding::stop_riding_in_level(&mut self.level, id);
        }
        let mut pair = Pair::Two {
            source: self,
            target,
        };
        // The handlers of the exit events may have removed it.
        move_stack(global, &mut pair, id, route, landing).ok_or(status::DENIED)
    }
}

/// `id` and everything that rides it.
fn stack(entities: &hybrid_game::entities::Entities, id: EntityId) -> Vec<EntityId> {
    let mut all = vec![id];
    let mut i = 0;
    while let Some(&vehicle) = all.get(i) {
        all.extend_from_slice(entities.passengers_of(vehicle));
        i += 1;
    }
    all
}
