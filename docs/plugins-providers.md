# Providers and services

[Plugin development](plugins.md) › Providers and services

## Chunk generators

`slots::generator(name, replace, create)` registers a generator; worlds choose it with
`generator = "plugin:<name>[:<id>]"` ([Worlds](worlds.md#world-generators)), and `replace`
makes it the generator of worlds that name none. `create` makes one `ChunkGenerator` per world
from its `GenWorldView` (name, seed, height, biomes, and the `<id>` as `generator_id()`);
its `steps` say which of the server's own steps still run (biomes, caves, decorations,
structures, mobs) and which the plugin does. Generators run on many threads at once and get
whole chunks as arrays of numeric block state ids (`BlockState::parse(..).0`).

```rust
slots::generator("flat", false, |_world| {
    Ok(Box::new(Flat { layers: vec![BlockState::parse("bedrock")?.0] }) as Box<dyn ChunkGenerator>)
})?;
```

`slots::Generator::named(name)` registers one with optional calls, which its `ChunkGenerator`
answers through default methods; each is made only when chosen:

- `.replace()`: as `replace` above.
- `.biomes_at()`: a generator with its own biome step answers `biomes_at` for single 4×4×4
  cells. The server's structures (villages, monuments, strongholds), carvers and
  `/locate biome` then follow the plugin's biomes instead of the built-in biome source. It is
  called from many threads at once; an error stops the world's generation.
- `.population()`: `populate` gets the 3×3 areas of the populate step (blocks as in `step`) and
  a `Population` that adds entities as SNBT with `id` and an absolute `Pos` inside an area.
  Without it, `populate` runs `step(gen_step::POPULATE, ..)`.
- `.block_entities()`: `Population::block_entity(cx, cz, snbt)` also adds block entities (with
  `id` and absolute `x`, `y`, `z`) to the area of chunk `cx`, `cz`; the block there must have
  that type.
- `.existing_block_entities()`: `Population::existing()` lists the block entities the areas hold
  (type, position, network NBT); the server copies them out for every call.
- `.spawn()`: `spawn` names the column where the spawn search of a new world starts (Vanilla's
  generator origin, the role of Bukkit's `getFixedSpawnLocation`), for example dry land the
  generator knows of. The server searches that chunk first, then the chunks around it, for a
  column a player can spawn on. Without it, or when `spawn` returns `None`, the search starts
  at chunk 0, 0.

In the populate step, `GenChunkView::structures()` lists the boxes (lowest and highest block) of
the structure pieces that reach the area, also in its chunks whose structures the server
places later, so a generator can keep its trees and rocks out of villages and outposts
(`hybrid.slots` 1.12). A piece that settles on the ground only when it is placed (a temple,
an igloo, a shipwreck, a buried treasure) reaches over the world's whole height until then. In
the terrain steps (noise, surface, bedrock, caves) it lists the pieces that reach the chunk, so
a generator shaping caves or riverbeds there can keep its distance too (`hybrid.slots` 1.13).
It is empty in the biome step and without the built-in structures.

```rust
slots::Generator::named("lands").biomes_at().population().register(|world| {
    Ok(Box::new(Lands::new(world)?) as Box<dyn ChunkGenerator>)
})?;
```

A record the server cannot place (outside the call's areas, a block entity on the wrong block)
stops the world's generation.

### Density functions

A generator that keeps the server's terrain steps can still shape the terrain and the climate:
`slots::density_function(name, create)` registers the density function type
`<plugin>:<name>`, and a generator registered with `.densities()` names in
`ChunkGenerator::densities` which density functions of the world's noise settings its types
replace, as (target, type) pairs. A target is a noise router field (`final_density`, `depth`,
`continents`, `erosion`, `ridges`, `temperature`, `vegetation`, `chunk_surface_level`), a field
of the aquifers (`barrier`, `fluid_level_floodedness`, `fluid_level_spread`, `lava`,
`exclusion`, `surface_level`: where caves fill with water or lava and how high;
`hybrid.slots` 1.13) or a
`worldgen/density_function` entry (`minecraft:overworld/sloped_cheese`, the caves'
`minecraft:overworld/caves/noodle`, the ore veins' `minecraft:overworld/ore_vein/toggle`), which
is then replaced wherever the settings use it. Everything else of the built-in generator follows: biomes, noise
caves, aquifers, ore veins, surface rules, carvers, structure heights and their terrain
adaptation, `/locate` and the spawn search.

`create` makes one `DensityFunction` per world, with the least and greatest value it can have
(`Density::new(f, min, max)`; the server skips sampling where these bounds show the result
cannot change, so values outside them generate wrong terrain) and, with `.columns()`, that it
does not depend on Y. `sample(grid, out)` gets regular grids of block positions (the corners of
the interpolation cells, one point per column for column functions; single points where the
server looks values up one by one) and writes one value per point, Y fastest, then X, then Z.
It runs on many threads at once, must give the same value for the same position every time,
and an error stops the world's generation.

```rust
slots::density_function("height", |world| {
    Ok(Density::new(Height::new(world.seed()), -1.0, 1.0).columns())
})?;
slots::Generator::named("lands").densities().register(|world| {
    Ok(Box::new(Lands::new(world)?) as Box<dyn ChunkGenerator>)
})?;
// In Lands: fn densities(&self) -> Vec<(String, String)> {
//     vec![("minecraft:overworld/continents".into(), "lands:height".into())]
// }
```

Where strongholds lie depends on the climate, and the server searches it once per world, in the
background: with an expensive density function that takes minutes. It keeps the result for the
next start if every density function of the world names what its values depend on besides the
plugin's library and the world (`hybrid.slots` 1.14):

```rust
Ok(Density::new(f, min, max).keyed(config.to_string()))
```

Pass everything that changes a value: the configuration in effect, the content of other files the
function reads; an empty text if there is nothing. The server adds the seed, the data packs, its
own version and the plugin's version and library, so a new build searches again by itself.
Without `keyed` the server searches at every start. While it searches, `/locate structure
minecraft:stronghold` says so, eyes of ender find nothing and chunks generate as always.

A density function can also wrap the function it replaces instead of computing it anew
(`Density::new(f, min, max).wrapping()`, `hybrid.slots` 1.13): `sample` then finds the
replaced function's values at the grid's points in `out` and writes its own in their place.
Returning them unchanged keeps the built-in terrain block for block; taking the minimum with
its own value carves (`minecraft:overworld/caves/entrances`), the maximum fills
(`minecraft:overworld/caves/pillars`), a factor scales noodle or spaghetti caves where the
generator wants more or fewer of them. `min` and `max` then bound only the values it writes in
place of its input: the server widens them by the replaced function's bounds and adds that
function's axes to its own.

```rust
slots::density_function("caverns", |world| {
    Ok(Density::new(Caverns::new(world.seed()), -1.0, -1.0).wrapping())
})?;
// In Caverns::sample: out[i] = out[i].min(self.carve(point)) where a cavern lies.
// In Lands::densities: ("minecraft:overworld/caves/entrances".into(), "lands:caverns".into())
```

### Feature rules

A generator that keeps the server's features step can change how often it places single
placed features: registered with `.feature_rules()`, it returns from
`ChunkGenerator::feature_rules` (feature, scale) rules for its world. The feature is a
`worldgen/placed_feature` key as the biomes list it (`minecraft:ore_diamond`,
`minecraft:trees_plains`) or `#` and a tag of them; the scale is 0 (skipped) to 64: 1 keeps
Vanilla's placements, 0.5 places each with probability one half, 2.5 runs the placement twice
and a third time at half the positions. A later rule overrides an earlier one, so a tag can be
scaled and single features of it set apart. Every other feature keeps its Vanilla random, and an
unknown key or tag or a scale out of range stops the world from starting (`hybrid.slots`
1.9).

```rust
slots::Generator::named("lands").feature_rules().register(|world| {
    Ok(Box::new(Lands::new(world)?) as Box<dyn ChunkGenerator>)
})?;
// In Lands: fn feature_rules(&self) -> Vec<(String, f32)> {
//     vec![("minecraft:ore_diamond".into(), 0.5), ("minecraft:trees_plains".into(), 0.0)]
// }
```

A rule can also change from chunk to chunk, for regions richer in some features than others:
`ChunkGenerator::regional_feature_rules` returns (feature, scale, factor) rules, applied after
the others, whose scale is multiplied in each decorated chunk by the factor at that index (below
64) that `ChunkGenerator::feature_factors` writes for the chunk. Factors must be a pure function
of the chunk; the call comes once per decorated chunk from many threads at once, and an error
stops the world's generation like a failed step (`hybrid.slots` 1.11).

```rust
// In Lands: richer in coal where the ground is low, poorer elsewhere.
fn regional_feature_rules(&self) -> Vec<(String, f32, u32)> {
    vec![("minecraft:ore_coal_upper".into(), 1.0, 0)]
}
fn feature_factors(&self, chunk_x: i32, chunk_z: i32, out: &mut [f32]) -> Result<()> {
    out[0] = if self.lowland(chunk_x, chunk_z) { 2.0 } else { 0.5 };
    Ok(())
}
```

### Carver rules

A generator that keeps the server's carvers step can change how often its carvers start
(`hybrid.slots` 1.13): registered with `.carver_rules()`, it returns from
`ChunkGenerator::carver_rules` (carver, scale, factor) rules for its world. The carver is a
`worldgen/carver` key as the biomes list it (`minecraft:cave`, `minecraft:canyon`) or `#` and
a tag of them; its start probability in a chunk is multiplied by the scale, 0 to 64 (0 never,
1 keeps Vanilla's carving block for block, 2 twice as often). With a factor index, the scale is
also multiplied by that factor of `ChunkGenerator::feature_factors` for the chunk the carver
starts in, so a whole tunnel or ravine follows the region it starts in; the factors are asked
once per such chunk. A later rule overrides an earlier one; an unknown key or tag or a scale
out of range stops the world from starting.

```rust
// In Lands: no ravines, and caves only where the region wants them.
fn carver_rules(&self) -> Vec<(String, f32, Option<u32>)> {
    vec![
        ("minecraft:canyon".into(), 0.0, None),
        ("minecraft:cave".into(), 1.0, Some(1)),
    ]
}
```

`slots::populator(stage, f)` adds blocks after a stage of every world's generation.
Declare `provides = ["chunk-generator"]` in `plugin.toml`.

Blocks a generator writes are stored as they are. Water or lava it places next to air would
stay still, and fences, walls or vines would keep the shape they were written with, so
`GenChunkView::mark_post_processing(&positions)` marks them, as Vanilla's generation does: when
the chunk becomes full, a marked fluid flows and a marked block takes its shape from its
neighbours. It accepts absolute positions in the view's area, in its terrain steps and in
population, not in the biome step (`hybrid.slots` 1.7).

## Permission provider

`slots::permission_provider(|player, node| Permission::Allow)` answers every permission check
of the server; `Permission::Undefined` leaves the decision to the node's default. One plugin
provides it.

## Player data store

`slots::player_data(store)` makes the server keep its players' records in the plugin's store
instead of the world's files in `players/`, e.g. in a database shared by several servers.
Declare `provides = ["player-data"]` in `plugin.toml`; one plugin provides it. A
`PlayerDataStore` reads and writes whole records per player: `PlayerRecord::Data` (named NBT,
uncompressed, in Vanilla's player file layout; the server upgrades old versions) and the
statistics and advancements (UTF-8 JSON).

- `open` comes once at startup with the world's name and folder; an error stops the start.
- Writes come one after another, in the server's order, from one thread that is never a tick's.
  Reads come from any thread, also while a write runs, and see every write made before them.
- `Ok(None)` is "no such record"; every failure is an `Err`: the player's join is refused and
  nothing is written over its record. A join waits for `read`, so answer fast or from a cache.
- At shutdown the plugins' `disable` comes first, then the players are saved; the store keeps
  answering until `close`, which comes once after the last write.

## Standard contracts

`hybrid.services` 1.0 has four contracts plugins provide and use without knowing each other:
placeholders, an economy, groups with their meta, and protection. The SDK's
`hybrid_plugin::services` wraps them. Each provider registers with a `ServicePriority`
(`Lowest` to `Highest`); a consumer asks the host, which asks the provider of the highest
priority, of equal priorities the later registration (as Bukkit's services manager). A provider
registered in `load` answers from then on, so plugins can use it in their `enable` whatever the
order; a plugin's providers and listeners go away when it is disabled. The contracts are passive: nothing runs
until a plugin asks, and they never keep a sleeping server awake.

Providers answer from their own data, from any thread and several at once, and read no world:
a provider that is slow to answer slows the caller, which may be a tick. Every consumer call
answers `NotFound` when no plugin provides the contract.

| Contract | Provide | Use |
|---|---|---|
| Placeholders | `register_placeholders(namespace, priority, \|player, params\| ...)` | `resolve_placeholders(player, text)`, `placeholder(namespace, params, player)` |
| Economy | `register_economy(priority, impl EconomyProvider)` | `Economy::balance`, `deposit`, `withdraw`, `transfer`, `format`, `currency_name`, `has_account`, `create_account` |
| Groups | `register_groups(priority, impl GroupsProvider)`, `groups_changed(holder)` | `Groups::of`, `all`, `primary`, `prefix`, `suffix`, `meta`, `value`; `on_groups_changed` |
| Protection | `register_protection(priority, impl ProtectionProvider)` | `may(player, action, world, pos)` |

```rust
use hybrid_plugin::services::{self, Action, Economy, ServicePriority};

services::register_placeholders("coins", ServicePriority::Normal, |player, params| {
    if params != "balance" {
        return None;
    }
    Economy::balance(player?, "").ok().map(|b| b.to_string())
})?;
let line = services::resolve_placeholders(Some(player), "You have %coins_balance% coins")?;
if services::may(Some(player), Action::Break, world, pos)? { /* ... */ }
```

- **Placeholders** are written `%<namespace>_<params>%` (or `%<namespace>%`; with
  `resolve_bracket_placeholders`, `{<namespace>_<params>}`). The namespace has ASCII letters,
  digits, `-` and `.` and is compared without case. A placeholder nobody resolves stays in the
  text as it is.
- **Economy**: accounts by player UUID, amounts as `f64`, the default currency is the empty
  name. A change answers an `Outcome`: done, or refused with a `Refusal` (insufficient funds,
  no account, invalid amount, limit, failed), with the balance afterwards when known. Negative
  and non-finite amounts are refused before the provider is asked. A provider without its own
  `transfer` gets a withdrawal and a deposit; when the deposit fails, the withdrawal is paid
  back.
- **Groups**: a player's groups (primary first), every group, and prefix, suffix and meta values
  of players and groups, per world (empty: everywhere). It adds to the
  [permission provider](#permission-provider), which still answers permission checks. A groups
  provider reports changes with `groups_changed`; listeners registered with
  `on_groups_changed` hear them on the reporting thread.
- **Protection**: `may` asks the providers by priority until one allows or denies; without an
  answer (and without providers) the action is allowed, and a provider that fails denies. The
  actions are placing, breaking, using a block, damaging an entity and entering a position.
  Providers only answer; protecting the blocks (cancelling events) stays their own work.

With the Open Bukkit Layer, the contracts connect to Paper plugins in both directions: a native
economy, groups provider and placeholders serve Vault and PlaceholderAPI users, and Vault
economies and groups, PlaceholderAPI expansions and WorldGuard regions answer native plugins.
Without a native provider, Paper plugins behave exactly as on Paper.

## Audio

`hybrid.audio` 1.0 lets plugins play audio to the players of the
[voice chat](voice.md): music from a jukebox, a voice line of an NPC, an announcement. The voice
chat plugin provides it (`hybrid_plugin::audio::register_provider`); every other plugin opens
channels with `hybrid_plugin::audio`. Without the voice chat plugin every call answers
`NotFound`; while no channel is open nothing runs.

A channel is heard by the players with a voice chat mod (Simple Voice Chat or Plasmo Voice) who
did not turn it off, quieter with distance, like a player's voice:

| Channel | Heard | Open with |
|---|---|---|
| Locational | around a fixed point | `ChannelSpec::locational(world, [x, y, z])` |
| Entity | around an entity; a player is followed by the voice chat, any other entity is moved with `update` | `ChannelSpec::entity(world, entity, [x, y, z])` |
| Static | by its targets only, at full volume | `ChannelSpec::targets()`, then `add_target(player)` |

`.distance(blocks)` sets how far it is heard (default: the voice chat's `max-distance`,
`audio::distance()`), `.category(id)` puts it into a volume category that players turn up or
down in their voice chat settings (`audio::add_category`; ids are 1 to 16 of `a`-`z` and `_`).

Frames are 20 ms of 48 kHz mono audio: one Opus packet (`send_opus`, `queue_opus`) or 960
samples of 16-bit PCM (`send_pcm`, `queue_pcm`), which the voice chat encodes on the calling
thread. `send_*` sends at once (call it every 20 ms from your own thread); `queue_*` hands the
frame to the voice chat, which plays queued frames one every 20 ms, so a plugin can queue up to a
minute at once from a scheduler task and top it up later (`Limit` when the queue is full).
`end()` ends a sound. Dropping a `Channel` stops it; the host closes the channels, codecs and
categories of a disabled plugin. `Encoder` and `Decoder` are the voice chat's Opus codecs, for
plugins that keep Opus themselves; `voice_state(player)` says whether a player has the mod, is
connected, turned the voice chat off, and its group. Every call works from any thread; encode
PCM off the world's tick (a scheduler task off the main thread or your own thread).

```rust
use hybrid_plugin::audio::{self, Category, Channel, ChannelSpec};

audio::add_category(&Category {
    id: "music_discs".into(),
    name: "Music Discs".into(),
    ..Category::default()
})?;
let channel = Channel::open(
    &ChannelSpec::locational(world, [10.5, 64.5, 20.5]).distance(64.0).category("music_discs"),
)?;
for frame in song.chunks_exact(audio::FRAME_SAMPLES) {
    channel.queue_pcm(frame)?; // a minute at most; `Limit`: try again later
}
// keep `channel` until the song has played
```

Plugins of other languages use the same functions through the C ABI (the `SoulAudio` table of
`hybrid.h`) and WASM plugins through their generated bindings. With the Open Bukkit
Layer, Paper plugins written for Simple Voice Chat's API (custom music discs, audio players)
play through it when the Simple Voice Chat plugin is not installed.

## Services

Besides the standard contracts, plugins offer each other their own C tables:

```rust
#[repr(C)]
pub struct Greeter { pub greet: unsafe extern "C" fn(name: Str, out: *mut u8, len: usize) -> usize }
static GREETER: Greeter = Greeter { greet };

hybrid_plugin::provide_service("greeter", 1, &GREETER)?;
// in another plugin:
if let Some((greeter, 1)) = unsafe { hybrid_plugin::find_service::<Greeter>("greeter") }? { /* ... */ }
```

A service has a name and a version its provider chooses; consumers check the version before
they use the table. List `depends` or `soft-depends` in `plugin.toml` so the provider loads first.
