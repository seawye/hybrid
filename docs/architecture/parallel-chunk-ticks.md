# Parallel chunk ticks: one world's chunk-tick phase on several cores

Crates: `hybrid-game` (`level::tiles`, `mob::spawn`), `hybrid-server` (`world`, `compute`),
`hybrid-config` (`performance.parallel-chunk-ticks`).

A world ticks on one thread. With players spread out, most of that tick is work per simulated
chunk: natural mob spawning and random ticks (Vanilla's `tickChunks` phase). Parallel chunk
ticks spread this work over the compute pool, tile by tile, and apply the results serially;
everything else in the tick stays on the world's thread. It is a rule because it cannot be
tick-exact with Vanilla: Vanilla draws one random stream in one world-wide order, and any
parallel split changes who draws which number.
It is on in the `balanced` profile (the default) and in `performance` and `crowd`; `vanilla`
and `spigot` keep it off. A `hybrid.toml` that sets the key keeps its value
whatever the profile says. The former name `[performance.region-threading]` (and its
`HYBRID_PERFORMANCE__REGION_THREADING__*` variables) is still read: the server rewrites
it to the new name in `hybrid.toml` on start, with a note in the log.

```toml
[performance.parallel-chunk-ticks]
enabled = true   # on in balanced, performance and crowd; off in vanilla, spigot
tile-size = 16   # edge of a tile in chunks, 8 to 32
```

Both keys can be set per world and are applied on `hybrid reload config`. Off, the world
ticks in Vanilla's serial order with the code path it always had.

## How it works

- **Tiles.** The world is cut into fixed squares of `tile-size × tile-size` chunks, aligned to
  the chunk grid. Tiles never merge or split, so many players cannot collapse them into one
  region. A tile is busy when it has chunks the phase works on; other tiles cost nothing.
- **Propose, in parallel.** The busy tiles are worked out on the compute pool. The tiles share
  the level read-only (`&Level`; nothing writes meanwhile) and return what they want to
  change. Each has its own random stream, seeded from a key of the level, the game time, the
  tile and the phase (`tiles::tile_seed`). The key is random and new at every start; only
  scenarios take the world seed instead, so that they repeat.
- **Adaptive jobs.** Each round plans its jobs from the tiles' cost, a moving average of how
  long each busy tile took in earlier rounds of the phase (`tiles::TileCosts`, kept only for busy
  tiles). A hot tile (at least a quarter of one thread's share of the round) runs alone, and
  the jobs start longest first; adjacent cold tiles of the same colour (tile x and z parity)
  share one job. This is only a scheduling decision: no data moves between tiles, a tile
  computes the same whichever job runs it, and the replies are applied in tile order.
- **Commit, serially.** The world's owner applies the proposals tile by tile in tile order
  (x, then z) with the whole world writable.
- No job writes shared state, so there are no locks, and the result depends only on the world
  state: one thread or sixteen give the same world (tests
  `tiled_random_ticks_do_not_depend_on_threads`, `tiled_spawns_do_not_depend_on_threads`).
- **Serial fallback.** A phase runs in Vanilla's exact serial order, with the level's own
  random, in a tick where its chunks lie in one tile or are fewer than 512 (one player's
  simulation distance 10 is 441 chunks). A single player or one crowd therefore plays exactly
  as without the rule. With one thread for the tick phases (one core, or
  `performance.threads.tick-phases = 1`) tiles cannot run in parallel: the world then ticks
  serially in every tick, as if the rule were off (`world.rs`). A spawn round with fewer
  players than 512 chunks need (one player's spawning area is at most 17 × 17 chunks) does not
  collect its chunks before falling back, and the random tick fallback filters the candidates
  it already has, so the fallback costs nothing over the serial phases.

## What runs per tile

| Phase | Per tile, in parallel | Serial commit |
|---|---|---|
| Natural spawning (`NaturalSpawner`, `spawn::tick_tiled`) | the tile's spawning chunks, their shuffle, every spawn attempt with all position and spawn rule checks, `finalizeSpawn` | adding the mobs; inhabited time and `tickThunder` of the chunks |
| Random ticks (`ServerLevel.tickChunk`, `Level::tick_chunks_tiled`) | picking the positions of every chunk and keeping those whose block or fluid ticks randomly, and the precipitation rolls | the random tick of each kept position (the block is read again), `tickPrecipitation` |

Everything else ticks serially as before: the players' packets, scheduled block and fluid
ticks, block events, block entities and chunk loading. Per-player work (chunk sending, and what
the packets and the players' ticks ask of the blocks) runs on the compute pool in every
profile, rule on or off, because it is exact (see "Per-player work" below).

## What is never tiled

These rules hold for this mode now and for any later extension of it:

- **Scheduled block and fluid ticks, block events and neighbour and shape updates never run per
  tile**, in any profile. They run in Vanilla's serial order with the whole world writable, so
  redstone (repeaters, comparators, observers, pistons, dust, of any size and across any tile
  border) behaves exactly as in Vanilla with the rule on. Their share of a tick is small (a few
  percent with many spread players), so little is given up for it.
- **Entities never run per tile.** The entity phase walks the world's tick order serially, in
  every profile.
- Parallel chunk ticks stay opt-in and off in the `vanilla` profile.

## Deviations from Vanilla

They apply only in ticks where a phase runs tiled.

| # | Deviation | Observable |
|---|---|---|
| T1 | Random tick positions (`randValue`), the precipitation roll, the shuffle of the spawning chunks and the spawn attempts (positions, mob choice, pack size, `finalizeSpawn`) draw from a random stream per tile, tick and phase. The world's `level.random` is not advanced by them, so everything that draws from it later sees other numbers than a seeded Vanilla run. | Same rates and distributions; a seeded trace differs. |
| T2 | Tiles work in tile order, and inside a tile the chunks in x/z order (random ticks) or shuffled per tile (spawning), instead of the world-wide chunk order and one world-wide shuffle. | Only the order of effects within one tick. |
| T3 | Random tick positions are chosen on the world as it is when the phase starts. A section that starts or stops ticking randomly through another random tick of the same tick counts with its state at the start; a chosen position whose block only became randomly ticking in this tick is not ticked. The block is read again when its tick runs, so no tick runs on a stale block. | None in practice. |
| T4 | Spawn attempts read the world as it is when the round starts. A tile does not see what other tiles spawn in the same tick, so a pre-pass (`natural::split_headroom`) gives each tile a share of every close player's room below the local mob cap per category: the room is handed out in lots of 4 mobs (`Mob.getMaxSpawnClusterSize` of most mobs), each tile gets lots in proportion to the player's spawning chunks in it, and the shares add up to the room exactly (which tile gets a rounded-up number of lots turns with the game time). The pre-pass runs as a parallel phase. A tile spawns while any close player still has share left in it; it counts its own spawns against the spawn cost budget, not the other tiles'. | Vanilla can exceed a player's cap by its last pack; here by up to one pack per tile that got a share, at most one tile per 4 mobs of room and at most the tiles the player's 17 × 17 spawning chunks touch (4 to 6). A share a tile cannot use (no valid place this tick) is not passed on: that room fills in the next ticks. |
| T5 | Mobs spawned in the same tick are not in the world for later attempts of that tick: a jockey looks for its mount among the mobs of the tick's start, and a mount two jockeys chose is taken by the first (the second spawns on foot). | A chicken jockey slightly less often. |
| T6 | Inhabited time and `tickThunder` of a tile's chunks run after the spawn attempts of all tiles instead of before each chunk's attempts. Lightning still draws from `level.random`. | None in practice. |
| T7 | A naturally spawned mob's own random is seeded from the tile's stream (Vanilla: unseeded). | None. |

Not deviations: effects across a tile border are not delayed. The commit writes the whole
world, so a random tick at the edge of a tile changes the block in the next tile in the same
tick (test `random_ticks_spread_across_a_tile_border`), a pack that wanders over the border
spawns there (test `tiled_spawns_cross_tile_borders_and_stay_in_ticking_chunks`), and entities,
block updates, redstone, fluids and scheduled ticks at tile borders run in the serial phases
exactly as without the rule. Positions in chunks that are not loaded or do not tick are
rejected like in the serial round.

## Owners: the seam for tiles on other servers

A tile is worked out by its owner (`tiles::OwnerId`), not by "a thread". Today every tile's
owner is this process (`OwnerId::LOCAL`, `TileRun::owner`) and its job runs on the compute pool.
The contract is already the one a remote owner needs:

- What goes to the owner is the tile, its chunks and the inputs of the phase; what comes back
  is a `TileReply`: the tile, its owner and its changes as plain data (block positions, new
  mobs), with no references into the level.
- Tiles share nothing with each other and never call each other. Everything that crosses a
  tile border goes through the world's owner, which applies the replies in tile order.
- The random stream of a tile depends only on the level's key, game time, tile and phase, so the
  result is the same wherever the tile is worked out.

Not there yet for tiles on other servers: the jobs read the shared `&Level`, so a remote owner
needs its own copy of the tile's chunks and entities plus a halo, kept current; replies and
requests need a wire format (mobs have their NBT form, positions are trivial); the phases that
write in place (entities, scheduled ticks, block events, block entities) must become tile
owned first; players, packets and the server-wide state (player list, scoreboard, the level
random, game rules) need an owner and routing of their own.

## Measurements

Test server (4 cores), vanilla profile, one server process per run, bots spread over a new
world within 1 500 blocks (`spread:1500`, the world is still being generated while measured).
The rule was switched by `hybrid reload config` every 40 s in the order off, on, on, off,
off, on; the table has the median of the three windows per setting (MSPT from the tick log).

| Players | Rule | MSPT p50 | p95 | Server CPU per tick | RSS |
|---:|---|---:|---:|---:|---:|
| 250 | off | 187 ms | 323 ms | 666 ms | 1 257 MiB |
| 250 | on | 106 ms | 165 ms | 386 ms | 1 136 MiB |
| 500 | off | 621 ms | 828 ms | 1 620 ms | 2 157 MiB |
| 500 | on | 278 ms | 543 ms | 1 110 ms | 2 114 MiB |
| 1 000 | off | 1 013 ms | 1 465 ms | 2 227 ms | 3 244 MiB |
| 1 000 | on | 427 ms | 585 ms | 1 364 ms | 3 197 MiB |

A crowd in one place gains nothing, as designed: 2 000 bots walking around the spawn (same
server and method, 45 s windows, median of three per setting, host under load) tick at p50
151 ms / p95 280 ms with the rule off and p50 150 ms / p95 347 ms with it on, with 378 ms of
server CPU per tick both times.

Where the tick goes with 200 spread players (phase timers, rule off): natural spawning 52 %,
random ticks 21 %, entities 16 %. With the rule on, spawning takes about a quarter of its
serial time on 4 cores and the entity tick becomes the largest part.

## Cost with the rule off

None: off, the world ticks through the serial code it had before the mode, and the shared
spawn logic compiles to the same work for the world round. Checked by instruction counts
(callgrind, `release` profile) of the same seeded runs on the commit before the mode and with
it: eight parity scenarios through the server tick 20 177.6 M to 20 173.7 M instructions
(-0.02 %), 60 serial spawn rounds with one player 23.31 M to 23.07 M (-1.0 %). Two things
keep it that way: the tracked chunk read (`Chunks::mark_read`, only while a synchronous
load's `unknown` ticket was not read yet this tick) stays out of line so block reads do not pay for it, and the
world round draws from the level's random in place (`Round::with_level_random` swaps it out
only around `finalizeSpawn`).

## Per-player work

Exact parallelism needs no tiles where the work is per player and only reads the world. It
runs in every profile, because it gives the same result as one thread. Below 16 players
(`players::works_ahead`) or with one phase thread the players are served one after the other,
without any hand-off.

### Work ahead: propose in parallel, take serially

A phase that runs player by player in Vanilla's order (packets, the players' ticks) first works
out, for all players at once on the pool, the answers to the pure questions each player will
ask of the world: what a function of the blocks gives for this player's state now. Each answer
is kept in the player's own slot (by player row) together with its exact question (bit-equal
inputs) and the world's change stamp (`BlockAccess::stamp`, `Chunks::change_epoch`). Then the
phase runs serially in Vanilla's order as before; where a player asks a question, it takes the
answer worked out ahead only if the question is the same and the stamp did not move, and asks
the world itself otherwise. The serial pass and the work ahead call the same function, so one
code path holds the game logic, and a miss costs only the work ahead that was thrown away.

| Phase | Worked out ahead per player | Owner (where) |
|---|---|---|
| Packets (`WorldPlayers::handle_packets`) | the collisions of the queued moves | `MovesAhead`, `collide_ahead` |
| Blocks the players stand in after their moves | the cells of the walk | `plate::plates_ahead` |
| Players' ticks (`WorldSurvival::do_tick`) | the walk through the blocks (`applyEffectsFromBlocks`), the fluid contact (`updateFluidHeightAndDoFluidPushing`), the server's own step (`Entity.move` of `Player.travel`, against the blocks and the entity boxes in its way) and whether the desired pose fits (`updatePlayerPose`) | `survival::player::PlayerAhead` |
| Advancement triggers of the connection tick | each player's triggers and criteria (writes only that player's progress); the rewards run serially in player order | `progress::tick_location` |

Why the answers hold: the players' ticks get the level shared (`&Level`) and write the world
only after the last player ticked (their effects are applied then), so the stamp cannot move
within the phase; a player's own state can (a fluid push, a step, a new pose), and then its
question differs and it asks the world itself. The work ahead does the same block reads as the
serial pass would, in the same tick and before the next ticket purge, so the `unknown` tickets
of synchronous loads come out the same (see "Sharing the level between threads").

### Chunk sending

The chunk sending after the world tick (`ChunkPackets::send`, `ChunkMap.tick`'s `sendNextChunks`)
runs in three steps when a world has enough players and more than one phase thread:

1. Each player chooses its batch on the pool (`PlayerChunks::choose_next_chunks`): it reads the
   chunk map and changes only its own chunk state.
2. The chunk packets that no player has yet are encoded once each on the pool, then cached in
   the order the players asked for them; the cache's bookkeeping (light stamps, packets asked
   for again) runs for the requests in the players' order.
3. Each connection gets its batch on the pool (`PlayerChunks::send_chosen_chunks`).

Each connection gets the same packets in the same order and tick as with one thread (test
`parallel_chunk_sending_sends_what_one_thread_sends`), so it runs in every profile. Packet
listeners of plugins see a connection's packets on the writer of that connection as before;
nothing here calls a plugin. The flush at the end of the tick stays serial: waking
the connections' writers from several threads at once was slower than from one.

## Seams for more parallelism

One thread owns a world and runs its tick in Vanilla's order; there is no region threading and
none is planned. More cores help through the two patterns above only. Where the rest of a busy
tick goes (500 spread players, balanced profile): the entity walk, the players' ticks, the chunk
system's bookkeeping, scheduled ticks and the commit of random ticks. The seams for each:

- **Players' packets.** Each player's queue is handled in connection order; the read part (the
  collisions of its moves) is worked out ahead. Splitting the read part per tile instead of per
  player needs no change of the commit, which stays in player order.
- **Visibility.** The entity tracker is a slot (`EntityTracker`) that gets the compute pool
  (`TrackerInput::fork`); pairing and the per-viewer fan-out of the updates already run on the
  pool. A tracker that pairs per viewer in parallel fits behind the same trait.
- **Entities.** The entity walk stays serial and is never cut into tiles or lanes. Pure
  questions of a mob's tick (is it in a wall, which fluids push it) could be worked out ahead
  like the players', but the walk writes blocks (a sheep eats grass) and the world-wide stamp
  would then void every answer after the first change. This needs a change stamp per chunk
  first (`hybrid-world`), so that an answer only depends on the chunks it read.
- **Never.** Scheduled block and fluid ticks, block events and neighbour updates stay serial in
  every profile (see "What is never tiled").

## Sharing the level between threads

`Level` is `Sync` (checked at compile time). Reads through `&Level` are pure except that the
tick view keeps a synchronous chunk load's `unknown` ticket alive (`world-access.md`). That
effect is a per-ticket "read since the last purge" flag set atomically, so it is the same
from any thread and in any order: code that runs per tile can use the tick view
(`Level::block`) with or without such tickets. Only code that skips reads it knows the
answer of (memos, palette checks) asks `Chunks::reads_are_pure` first.

## Adding a tiled phase

1. Split the phase into what it decides (reads, random draws) and what it writes. The first
   part gets `&Level`, a tile's chunks and a `LegacyRandom` from `tile_seed`; it returns its
   writes as data.
2. Keep one code path for the game logic: the serial phase and the tile job call the same
   function (`spawn_category_for_chunk` over `Round`, `Level::random_tick_at`).
3. Use `TileRun::applies`, `group` and `map`, apply the results in the order `map` returns
   them, and add a test that compares `inline_fork` with a fork on threads.
4. Add the deviations to the table above and to the rule's doc comment in
   `hybrid-config/src/catalogue.rs`.
