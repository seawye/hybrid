# Players changing worlds

How a player moves into another world through a portal, a respawn, an ender pearl, `/tp` or a
plugin teleport (`world/travel`). The goal is Paper's behaviour: the player stays a normal
player of the world it leaves until its place in the new world is ready, then leaves that world
and is placed in the new one in one step. There is no state "between two worlds": every plugin
call that names the player (writes, `getTrackedBy`, inventory reads from events of a third
world) reaches the world it is in, like any other player's.

## State and owners

| State | Owner | What it is |
| --- | --- | --- |
| The player entity and its data | the world it is in (source until the step, target after) | unchanged: no copy, no buffer |
| `Departure` (uuid, entity id, target world and generation, route, the target's ticket) | the source world (`ServerWorld::departures`) | the request; it holds no player data |
| The target's chunk ticket for the route's area | the target world (`ServerWorld::travel_areas`) | loads the area with a join's urgency (`arrival_areas`); one no step asked for since the last tick goes |
| The number of departures (`Departures` in `Global`) | the departures' drop guard (created: up, dropped: down) | gates the server's travel step; checked against the worlds' lists in debug builds |

## Flow

1. **Request** (source world, its tick or a task sent to it): the route and the plugins' event
   that may redirect or cancel it (`EntityPortalEvent`, `PlayerTeleportEvent` of commands and
   pearls) as today. The source records a `Departure`; a newer request for the same player
   replaces it (its ticket goes). Requests from another world (a pearl landing there) go to the
   source as a task.
2. **Wait** (target): the area of the route gets a ticket. Meanwhile the player is ticked,
   saved, tracked and reachable in the source like any player, except that it enters no
   portal (no `EntityPortalEnterEvent`: Vanilla's teleport takes no time).
3. **Hand-over step**, with both worlds at hand (`&mut` source and target):
   - *Where it runs:* a respawn, and a pearl's owner, where `TickContext::in_world` reaches the
     target (sequential dimensions: at once in the requesting tick); a departure within one
     world at once; everything else (portals, commands, parallel dimensions, waits for chunks)
     in the server's travel step after the world phase's outboxes and in the global phase after
     its tasks (commands, plugin tasks between ticks). The step lends the
     pair like `LentWorlds::move_player_now` and `tick_menus` (`pair_and_idle`, other worlds
     idle). It runs only while a departure exists (the counter in `Global`, no lending
     otherwise).
   - *Check:* the player is still in the source with the same entity id, connected, and fits
     its route (alive for portals and pearls, dead or past the credits for a respawn); the
     target is the same generation; the area is full. Not yet full: wait; stale: drop the
     departure and its ticket.
   - *Landing* in the target while the source is held (`plugins::holding`): exit portal search
     or build (`PortalCreateEvent`), End platform, respawn anchor charge, using the player's
     data read in the source. `None` (no space, spectator without exit): **aborted**, the
     player stays where it is, nothing taken.
   - *`PLAYER_RESPAWN_LOCATION`* (Paper's `PlayerRespawnEvent`) of a respawn, also out of the
     End's exit portal, fires against the source once the landing is known, before the player is
     taken. A handler may send it elsewhere: within the target it lands there, into another world
     the departure's target changes and the step runs again at once with that world. An anchor's
     charge is used only when nobody moved the player; what a death does not leave the player goes
     before the handlers, so it keeps what they give it. An unusable place counts as unchanged; a
     world that goes between the choice and the step makes the player ask again
     (`ServerWorld::target_gone`). A bed or anchor that is gone in another world than the default
     spawn's sends the departure to that one the same way, before the plugins are asked. Nobody
     listening costs one mask check.
   - *`PlayerTeleportEvent`* of portals fires against the source (the player is there), the
     target held. Cancelled: aborted as above.
   - *Take and place:* `take_player` in the source (menu close, bed, untrack events while it is
     still there), then `place` in the target at once. No plugin event runs between the two.
     Events after placement run in the target, the source held: `PlayerChangedWorldEvent`
     first, then the rest of a portal's player tick (its portal events in the target). A
     command tree held back for plugins goes out in the next server tick, as on Paper.
4. Same-world departures (`target == source`) run the same step on one world.

`move_player_now` (a plugin task with both worlds lent) is a call of the same step after its
synchronous chunk loads.

## What goes away

`ServerWorld::arrivals`, `Waiting`, `HandOver`, `Route::Back` with `send_back`/`place_back`,
the transit flag of players (`PlayerPresence::set_transit` is no longer called; the bridge's
`between_worlds` stays, always false), the inventory view `HookWorld::with_player` for a
portal's creation, and the journal `Transit` of players (their data is never outside a
world). Single entities (no passengers, no lead) keep their own travel
(`EntityTraveller`, `entity_arrivals`, journal `Transit`): no plugin call can name them in a
way that differs from Paper today, and moving them on the server thread would cost a lend per
tick in portal farms. Where the target is at hand with its chunks loaded (sequential
dimensions) they take the step at once instead, as Vanilla does. A vehicle with passengers and
an entity on a lead always depart by the step: vehicle, its passengers and its players (also
those riding its passengers) are taken and placed together. A plugin's teleport of an entity to another world
(`entities.move_now`) takes and places the stack the same way, at once with both worlds lent;
what rides a passenger comes along too and rides it again.

## Dupes and losses

- Player data, inventory and ender chest move exactly once, inside the step, by moving the
  `PlayerData` from the source's store to the target's; before the step nothing is copied,
  after an abort nothing was taken.
- Who writes what when: the player's file (with its dimension, and its root vehicle when that
  carries exactly this one player) is written by the world it is in, at that world's saves and
  the joint cuts (`checkpoint`), and once by `take_player` in the step (still the source's
  state). Chunks with the vehicle stack's entities are written by their world's saves and cuts.
  The step links both worlds in the journal (`Journal::link`): until the next joint cut neither
  world saves or commits alone (`independent` refuses, in either order), so a crash after the
  step recovers the last joint cut, where the player (and its stack) is once, in the source;
  the joint cut has it once, in the target
  (`a_vehicle_stack_with_a_player_travels_whole_and_saves_jointly`). Players need no journal
  `Transit` any more; entities travelling on their own keep theirs.
- Writes during the wait apply to the live player in the source, as on Paper (Architect
  decision: no buffering).
- Disconnect, death (portal routes), a world unload or a newer request during the wait make the
  departure stale; it is dropped without touching the player.
- No spawn: an arriving entity fires no spawn or vehicle create event (`Level::travelled`), so
  no plugin can cancel its arrival and lose it.
- Vehicles and passengers: taken at the step as they are then; a rider that dismounted during
  the wait stays. A vehicle gone during the wait drops the departure.
- Ender pearls: the pearl has landed and is gone before the request (as today); the owner
  follows by the step, endermite and cooldown on placement as today. The owner's other pearls
  move with `add_pearls_of` on placement as today.
- Leashed mobs and items the player drops during the wait stay in the source; leashes break on
  the step like on Vanilla's level change.
- An entity that travels on its own and finds no landing (no exit portal and none may be built)
  goes back to where it was (`travel/refused.rs`). It is once in one owner's hands all the
  time: the target's `entity_arrivals`, then a task queued on its world, then that world. Its
  journal `Transit` lives until it is back, so no save point is made without it; its world is
  not unloaded while it waits elsewhere (`may_send_back_to`) or its way back is queued (the
  task pins the world's route); a stop places the waiting entities first and runs the ways back
  before any world saves. A falling block that also landed here
  (`TravelRequest::Portal::removed_here`) does not come back, its block is placed already.
- Repeated portal requests while waiting: the portal cooldown Vanilla sets stops them; a
  second request replaces the first, never runs twice. The cooldown runs on meanwhile; the step
  sets it again, so the player does not go straight back through the portal it arrives in.

## Worlds and lending rules

Nether, End and plugin worlds keep their routes (`portal_route`, `main_dimension`, extra
environments). The step follows the lending rules of plugin world access (#1931, #1937): it
runs only with the pair borrowed by the thread that runs it and the other worlds idle; events of
one world run while the other is held, so their plugin calls reach it; no routed world read
under layer locks. Parallel and sequential dimensions differ only in when the step runs, never
in what it does.

## Timing

Portal travel lands where it lands today (after the world phase). A respawn or pearl into
another world with parallel dimensions lands after the world phase as today; with sequential
dimensions at once as today. A player waiting for chunks keeps playing in the source meanwhile
(Paper blocks its tick on a synchronous load instead); the route stays the one of its request.
