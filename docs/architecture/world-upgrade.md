# Upgrading worlds of Minecraft 1.12 to 1.19

Worlds last saved by Minecraft 1.12 to 1.19 (data versions 1139 to 3462) are upgraded by the
server itself, without Java: once, at startup, before anything of the world is read. The result
is the world Vanilla's data fixers make of it. Worlds from 1.20 on keep the path they had
(records are upgraded when they load, `hybrid-datafix`); this page is about the older ones.

The switch is `storage.upgrade-old-worlds` (on by default). While it is off, or for anything
the upgrade cannot convert safely, the world is refused at startup with a message that says
what and where (world, dimension, chunk positions), and nothing is changed.

## Two stages

```mermaid
flowchart LR
    old["1.12–1.19 record<br/>(DataVersion 1139–3462)"] -->|"hybrid-datafix::pre120<br/>Vanilla's fixes 1139 → 3463"| v120["1.20 record<br/>(DataVersion 3463)"]
    v120 -->|"hybrid-datafix (existing)<br/>fixes 3463 → current"| cur["current record"]
```

1. **`pre120`** (module of `hybrid-datafix`) turns a record of any version from 1139 on into
   exactly the record Vanilla's fixers make of it at data version 3463 (1.20). It runs every
   fix of Vanilla's fixer list between those versions that changes world data, in Vanilla's
   order.
2. The record then has data version 3463 and takes the existing path (`upgrade_chunk`,
   `upgrade_entity_chunk`, `upgrade_level`, ...), which is unchanged.

Vanilla's `DataFixerUpper` applies each fix to the whole record before the next one, so
running all fixes below 3463 and then all fixes from 3463 on is exactly Vanilla's result. The
boundary keeps the old fixes out of the code everybody else works on: nothing of 1.20 and later
has to accept pre-1.20 formats.

Inside `pre120` the same walker scheme as in the rest of the crate is used: every kind of object
(chunk, entity, block entity, item stack, block state, text) has one walker that runs the
object's own fixes of every version step that is newer than the record, then walks its nested
objects at their 1.20 places with the same starting version. Nested objects are only walked
where Vanilla's schema of that version declares them (`datafix/schemas/V*.java`). A fix that
reads nested data (the flattening reads block entities to find bed colours, flower pot
contents, note block pitches) reads it in the format of its own version: between 1.12 and 1.20
no fix changes such data before the fix that reads it, which is checked per fix.

## Module layout

| Module (`hybrid-datafix/src/pre120/`) | Contents |
|---|---|
| `mod.rs` | Entry points, the version steps (`STEPS`), `Refusal`. |
| `chunk.rs` | Chunk record steps: proto chunks (1466), heightmaps (1484), statuses (1905, 1911, 3450), light (1961, 3077, 3451), biomes to 3D (2202) and to paletted sections (2832), bit storage alignment (2527), height and below-zero retrogen (2832), tick lists (2841), the field renames out of `Level` (2842), structures (1488, 1492, 1920, 2211, 2701, 2970), blending (3108); POI sections (`poi.rs`: 1946, 2209, 2218, 3097). |
| `flatten.rs` | The 1.13 flattening of chunk sections (1451): numeric block ids with metadata to block state palettes, including the states Vanilla took from block entities (beds, banners, flower pots, note blocks, skulls, doors, double plants, chests, redstone). Uses the extracted `BlockStateData` table. |
| `block.rs` | Block states and block names: renames of every version step, state flattening of named states (falling blocks, endermen, minecart display blocks, structure templates), leaves distance (1496), wall properties (2502), redstone wire connections (2529). |
| `block_entity.rs` | Block entities: ids, trapped chests (1624), keep packed (1500), jukebox records, banners, beds, custom names to components (1458), signs, jigsaws, UUIDs (2514), spawners (2831), sign sides (3439), and their nested items and entities. |
| `entity.rs` | Entities: renames and splits (1483, 1486, 1510, 1904, 2509, ...), item frame and painting directions, custom names (1458), villager data (1918), UUIDs (2514), projectile owners (2501), attributes (2523), variants (3086+), and their nested items, passengers and block states. |
| `item.rs` | Item stacks: the item flattening (1451, ids with damage values to flattened ids, extracted tables), enchantment names (1494), map ids (1451), spawn eggs, lore and names to components (1458, 1803), UUIDs (2514), renames of every step, and nested block entities, entities and items. |
| `text.rs` | Text of 1.12 to 1.19: plain strings to JSON components, sign lines, book pages. |
| `level.rs` | `level.dat` (`Data`): generator options (1506), world generation settings (2550+), UUIDs, dimension ids; refuses customized worlds like Vanilla. |
| `saved_data.rs` | Saved data (`data/*.dat`: maps, raids, scoreboard, structure features). |
| `structures.rs` | `LegacyStructureFileFix` (the file fix of 1493): worlds before 1.13 kept their structures in `data/<Structure>.dat`; they move into the chunks of their starts and the chunks around them. |

Large tables Vanilla keeps in its fixer classes (`BlockStateData`, the item flattening maps,
`ItemIdFix`, `EntityBlockStateFix`) are not copied into the repository: the extractor reads
them from the pinned server jar like the rest of the Vanilla data, and `hybrid-data`
generates them into `hybrid_data::datafix`. Short rename lists stay in the code, as in the
rest of the crate.

## Driver (`hybrid-storage::old_world`)

The upgrade runs at startup in `hybrid-server` right before the file fixes of 26.1
(`world_fix`), only for a world whose `level.dat` says 1139 ≤ `DataVersion` < 3463.

```mermaid
flowchart TD
    start["level.dat DataVersion 1139–3462"] --> sw{"storage.upgrade-old-worlds?"}
    sw -->|off| refuse["refuse: nothing changed"]
    sw -->|on| stage["stage: every file into &lt;folder&gt;.upgrading/<br/>chunk by chunk, original only read"]
    stage --> ok{"anything refused?"}
    ok -->|yes| clean["delete the staging folders;<br/>refuse with every position"] 
    ok -->|no| swap["rename &lt;folder&gt; → &lt;folder&gt;-before-upgrade-&lt;version&gt;<br/>rename &lt;folder&gt;.upgrading → &lt;folder&gt;"]
    swap --> next["file fixes of 26.1, then the normal start"]
```

- **Original never changed.** The upgrade reads the world folder and writes a complete upgraded
  copy next to it (`<level>.upgrading/`, and the `_nether`/`_the_end` folders of Spigot
  worlds). Only when every record converted, the original folder is renamed into
  `<level>-before-upgrade-<data version>/` (the backup: byte for byte the old world) and the copy
  takes its name. A start that stopped between the renames finishes them (a marker file in the
  copy says it is complete); a start that stopped while staging begins the staging again.
- **Refused, never guessed.** A record is refused when it does not have the form of its version:
  data version older than 1139 or newer than the server, damaged NBT, a section without the
  arrays of its format, a block id or metadata `BlockStateData` does not know (a modded
  world), a customized world (Vanilla refuses those too). Every upgraded chunk is also decoded
  by the chunk codec; a block state the server does not know is refused there. All refusals of
  the world are collected (positions, reason) and reported together.
- **Streaming, low RAM.** One region file is open at a time for reading and one for writing; one
  chunk record is in memory at a time. Regions are processed by a small worker pool sized from
  the cores the server may use.
- **What is upgraded.** Region, entity (1.17+) and POI (1.14+) files of every dimension
  folder, `level.dat` (to its 1.20 form, the rest is done by `world_fix`), player data
  (`playerdata/`) and saved data (`data/*.dat`); for worlds before 1.13 the structures of the
  legacy structure files move into the chunks first, like Vanilla's file fix of 1493 (villages
  are dropped there, as in Vanilla). Other files are copied unchanged. Statistics and
  advancements are not upgraded.

The driver writes a 1.20 world: every record leaves it at data version 3463 and is upgraded
further like any 1.20 world. For the codec check, a copy of each chunk is carried through the
existing fixers to the current version first.

## Verification

`scripts/reference-worlds.sh` makes, for one release of every version from 1.12 to 1.19
(1.12.2, 1.13.2, 1.14.4, 1.15.2, 1.16.5, 1.17.1, 1.18.2, 1.19.4), a world with that release's
server jar (downloaded from Mojang at test time, nothing of it in the repository):

- generated terrain around the spawn (from 1.14 on also forceloaded areas in the nether and the
  end);
- a fixture area set up by commands (`scripts/reference-worlds/fixtures-<release>.txt`): every
  legacy block id and metadata (1.12), signs, books, maps, banners, beds, skulls, flower pots,
  note blocks, shulker boxes, spawners, containers with named and enchanted items, armor
  stands, item frames, paintings, villagers with trades, horses, llamas, cats, wolves, parrots,
  zombie villagers, projectiles.

The pinned Vanilla server upgrades a copy (`--forceUpgrade`). The ignored test
`hybrid-storage::datafix_tests::matches_vanilla_force_upgrade` upgrades the original with
Hybrid and compares every region, entity and POI record with Vanilla's, value by value:
block states of every position, block entities, entities and their items. Every difference
fails the test, except those registered in
`crates/hybrid-test/scenarios/divergences/world-upgrade.toml` with owner and cause. The
nightly workflow runs it with the other ignored tests; the switch is on by default since it is
green for every release above.
