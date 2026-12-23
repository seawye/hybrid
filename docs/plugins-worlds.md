# Worlds, blocks and entities

[Plugin development](plugins.md) › Worlds, blocks and entities

## Worlds

`World` handles work from any thread: `World::all()`, `World::find("world_nether")`, `time`,
`set_time`, `weather`, `set_weather`, `game_rule`, `set_game_rule`, `info`. `World::create`
creates or loads an extra world with its own folder; `unload` unloads it.

On the world's owner, `ctx.world(world)` reaches its blocks, entities and chunks.

## Blocks

```rust
let stone = BlockState::parse("minecraft:stone")?;     // once, in load
let w = ctx.world(world);
if w.block(pos)? == BlockState::parse("minecraft:dirt")? {
    w.set_block(pos, stone)?;                           // with Vanilla's updates
}
```

- `set_block_quietly` sets a block without updating its neighbours.
- `blocks(area)` and `set_blocks(area, states)` read and write a whole box in one call (x
  fastest, then z, then y); positions outside loaded chunks read as `BlockState::NONE` and are
  skipped when written. Keep boxes moderate and split large edits into slices.
- `block_entity` and `merge_block_entity` read and change a block entity's data as SNBT.
  Since `hybrid.blocks` 1.10 `entity_nbt_bytes` and `merge_entity_nbt_bytes` do the same with
  binary NBT, without formatting and parsing text.
- Since `hybrid.blocks` 1.10 block entities have persistent data as entities and items do,
  saved in `PublicBukkitValues` as Bukkit servers save it: `block_entity_at(pos)` gives the
  block entity as a `DataHolder`.
- Persistent data is the same everywhere: entities, item stacks, block entities
  (`block_entity_at(pos)`), the world (`world_data()`) and loaded chunks (`chunk_data(x, z)`)
  are each a `DataHolder` (in the prelude) with typed values: `get_data::<i32>("kills")`,
  `put_data("kills", 3)`, `has_data`, `remove_data`, `data_keys`, for `i8` to `i64`, `f32`,
  `f64`, `bool`, `String` and `Vec<u8>`/`Vec<i32>`/`Vec<i64>`. Keys without a namespace are the
  plugin's. The world's and chunks' data is Paper's `BukkitValues` and `ChunkBukkitValues`,
  shared with every plugin; its lists and compounds are reached through
  `raw::worlds::plugin_data`.
- `block_entity_at(pos)` also has typed views of the common block entities: `sign_side(front)`
  and `set_sign_side` (lines as `Text`, colour, glow), `sign_waxed`, `contents` and
  `set_contents` of containers (one half of a double chest), `spawner`/`set_spawner` and
  `set_spawned_type` of monster spawners, `skull_profile`/`set_skull_profile` of player heads,
  `banner_patterns`/`set_banner_patterns` and `custom_name`. Each property of
  `abi::blocks::block_prop` is a method (`lid_open`, `set_furnace_cook_speed`, ...) and each
  action of `abi::blocks::block_action` a `BlockAction` for `act`
  (`act(&BlockAction::jukebox_start())`).
- A `BlockState`'s properties: `properties()`, `property("axis")` and
  `with_property("axis", "x")` for the same block with one value changed.
- Since `hybrid.blocks` 1.10 `heights` reads one of Vanilla's four heightmaps
  (`heightmap::WORLD_SURFACE`, `OCEAN_FLOOR`, `MOTION_BLOCKING`, `MOTION_BLOCKING_NO_LEAVES`)
  of a loaded chunk in one call: 256 heights, the first Y above the highest matching block.
- `biome`, `set_biome`, `light`.
- Explosions (`explode`), ray traces (`raytrace`), the border (`border`, `set_border`) and the
  spawn point (`spawn_point`, `set_spawn_point`).

## Chunks

`chunk_state`, `is_chunk_loaded`, `load_chunk` (loads or generates a chunk now),
`set_force_loaded`. Whole chunk sections are read and written in bulk with
`raw::chunks::read` and `write`, on the owner or queued from the plugin's own threads.

`World::request_chunk(x, z, generate, f)` loads a chunk without waiting, from any thread: the
world's parallel chunk pipeline loads it (with `generate` also generates and later saves one that
never was, as Vanilla does) after the chunks its players need, and `f` runs once on the chunk's
owner while the chunk is held loaded (`chunk_state` tells whether it could be loaded).

### Reading chunks on other threads

Work that reads many chunks (rendering, indexing, exports) belongs on the plugin's own threads,
not on a world's owner. A capture is a cheap shared copy of a loaded chunk as it is now, or the
saved record of one that is not loaded; it is completed into Vanilla's chunk NBT (blocks,
biomes, block entities, heightmaps, light) on any thread:

```rust
// On one of the plugin's own threads, never inside a callback:
let captures = world.capture_chunks(&[(0, 0), (0, 1), (1, 0)])?; // one hop to the owner
for capture in captures {
    let nbt = capture.nbt()?; // reads storage when needed; may run in parallel
    // decode with any NBT library
}
```

`World::capture_chunks` captures up to 4096 chunks per call in one task on the world's owner;
`ctx.world(world).capture_chunk(x, z)` captures one inside a callback. A capture dropped
unread is freed. Chunks that were never generated end with `NOT_FOUND`. The region files of a
world lie in its folder (`World::info`), which tells which regions exist.

`event::ChunksSaved` reports, once per tick and world, the chunks that were handed to storage
with changed blocks (autosave, `/save-all`, unloading): what a map or an index needs to bring
up to date. Without a handler the world does not track them.

## Entities

`ctx.entity(uuid)` on the entity's owner: `location`, `kind`, `teleport`, `set_velocity`,
`remove`, properties, names, passengers, attributes and modifiers, effects, persistent data,
equipment slots, and SNBT for import and export.

Every property of `entities::prop` has a named, typed method (`health()`, `set_glowing(true)`,
`set_fire_ticks(100)`): `bool` for flags, `i64` for counts and ticks, `f64` for other numbers,
`Option<Uuid>` and `Option<Vec3>` for entities and positions. The `PLAYER_*` properties are on
`ctx.player(uuid)` without the prefix (`food()`, `set_may_fly(true)`, `set_walk_speed(0.2)`),
which has every entity method too. The world properties of `worlds::world_prop` are on
`ctx.world(world)` (`set_void_damage(false)`, `difficulty()`). The methods are generated from
the ABI's definition, so each new property gets one; `get(prop::X)` and `set(prop::X, &value)`
stay for codes the SDK does not know yet. Entity actions take an `Action` named after the
action, with what it takes: `ctx.entity(goat).act(&Action::goat_ram().target(victim))`.
`damage(amount, &Damage::of(kind).by(attacker))` hurts an entity as any damage does. `ctx.world(world).spawn(kind, pos, yaw, pitch, nbt)` spawns one;
`entities_near` and `entities_in` find them.

Since `hybrid.entities` 1.17 `get_many` reads several properties in one call, and
`nbt_bytes` and `merge_nbt_bytes` read and merge an entity's data as binary NBT. Since 1.25
`load_nbt_bytes` replaces the data as Vanilla's `Entity.load` does: what the NBT leaves out gets
its default, only the UUID and the passengers stay.

Since `hybrid.worlds` 1.17 `particles` and `play_sound` show particles or play a sound to the
players of a world in range (Vanilla's range, or a `Broadcast::range` of the plugin's) in one
call from any thread, as Bukkit's `World.spawnParticle` and `playSound` do.

Players are entities too: `ctx.player(uuid)` adds their movement state, statistics,
advancements, inventories and menus; `Player::new(uuid)` works from any thread for messages,
titles, sounds, particles, kicks, transfers and moves to other worlds (`move_to`).

### Players without a client

`raw::fakeplayers::place` (`hybrid.fakeplayers` 1.0) joins a player that has no client, as
bot plugins do with `PlayerList.placeNewPlayer` on Paper: a real player in every respect (saved
data, join and quit events, tab list, player count, chunk loading and ticking, mobs and
redstone see them) without the login checks. It works from every context: global events and
tasks, world tasks and other threads place the player before it returns (`OK`: it is in its
world; another world's owner hands it over). An event in the middle of its world's step (a
player's interaction, a block event) cannot have the whole world before it returns: there `OK`
means the world places the player at the next phase boundary of the same tick, in order with
the event's other writes, and its join event comes then; until then the player is not online,
and writes to it wait behind its placement. On Paper the join event comes inside the call
(known deviation, #1975). It returns
`DENIED` while a player with that id is online and `NOT_LOADED` if the spawn chunks cannot
load. A later real login with the same
id takes the normal duplicate path (the placed player leaves first).

The player's input is client packets: `network::receive` handles them with the same checks as
a real client's (movement, interactions, chat). The only thing the server answers on its own is
a teleport confirmation, so a teleport of the server (or a plugin) lands at once. The plugin
moves the player itself, so the server keeps the motion it gives the player's own entity (the
`set_entity_motion` of a hit, knockback or `setVelocity`, the `add_entity_motion` of an
explosion) for it: `raw::fakeplayers::take_packet` (1.1, from any context) returns the
oldest of these packet bodies, nothing when none is left (at most 64 are kept).
`raw::fakeplayers::remove` lets the player quit (saved, quit event, out of the tab list), in a
world's step at the next phase boundary of its tick, and returns `NOT_FOUND` for players that were not placed this way.

## Loot and raids

`raw::loot::roll` rolls a loot table of the loaded data packs in a world: a chest-like context
at an origin with luck, or an entity's with the looted entity and its killer; a seed makes the
roll reproducible. The stacks are item stack handles of the plugin. `raw::raids` lists a
world's raids (center, state, waves, bad omen level, health of the raiders), their raiders
and heroes, and sets a raid's bad omen level.

## Structure templates

`raw::structures` (`hybrid.structures` 1.0) works with structure templates, the format of
structure blocks and Vanilla's `.nbt` files, each step in one call: `load` reads template NBT
(gzip or not), `capture` copies an area of a world (up to 512×384×512 blocks, with its
entities on request), `find` takes one of the data packs or the world's `generated` folder,
`store` registers one under a key (and saves it with `store_flag::SAVE`), `forget` drops it
again. `place` puts a template into a world like a structure block does: rotation, mirror,
integrity with a seed, a palette and the entities. Block entities placed get the template's
data, entities a new UUID each; what stood there before is replaced without dropping its
contents. `info` tells the size, palettes, blocks and entities, `save` the template's NBT.
A template handle belongs to the plugin until `release`.

## Maps

`raw::maps` reads and changes a map by its id (scale, centre, dimension, tracking, lock),
creates maps, reads their colours and the players their updates go to. A plugin that draws a
map itself (Bukkit's `MapRenderer`s) sets `set_plugin_drawn`: the server then sends no
colours of its own for that map, and the plugin sends its pixels and cursors with
`raw::client::map_update` ([Client views](plugins-packets.md#client-views)).

## Trimming chunks

`raw::trim` (`hybrid.trim` 1.0) is the world storage side of removing barely visited
chunks; the trim plugin (`hybrid-trim`) is its user. A plugin never writes region
files: `scan_region` judges the stored chunks of a region (time players spent near them, block
entities and entities of players, unknown or unreadable data) and gives each a fingerprint of
its records; `places` and `poi_places` name the chunks that stay around places of players, the
spawn and online players. `remove` takes the chunks of one region with their fingerprints:
the server reads them again, keeps every chunk whose records changed since the scan or that
the rules keep now, writes the others into the undo store (`trim/` in the server folder) and
syncs it, and only then deletes, on the world's thread, those that are not loaded, have no
player near and were not saved meanwhile. `restore` puts an undo file back where the world
holds no chunk now; `run_create`, `runs`, `run_read`, `run_write` and `run_remove` keep a
trim's state (`run.json`), `backup` makes a named backup, `busy` tells when ticks are slow.
Worlds of plugin generators are refused.

## AI

Mobs follow goals: `ctx.entity(mob).add_goal(Goal::new(priority, flags, can_use, tick))` adds
one that reads the mob's state each tick and answers with actions (move, look, jump, target).
`set_target`, `navigate`, `move_to`, `attack` and `clear_goals` steer a mob directly;
`raw::ai::spawn_npc` spawns a player-like NPC. See the example `npc`.
