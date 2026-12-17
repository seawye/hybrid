//! `hybrid.slots`: providers of replaceable systems: chunk generators, chunk populators, the
//! permission provider and the player data store. Providers see numeric block state and biome ids of the data version
//! they declare in [`PluginInfo::data_version`](crate::PluginInfo::data_version).

use super::prelude::*;

decl! {
    types {
        /// Creates the generator of one world; a null instance keeps the built-in generator (a
        /// named generator: the world does not start).
        pub type GeneratorCreateFn = unsafe extern "C" fn(
            user: *mut c_void,
            world: *const GenWorld,
            instance: *mut *mut c_void,
        ) -> Status;
        /// Destroys a generator instance.
        pub type GeneratorDestroyFn = unsafe extern "C" fn(instance: *mut c_void);
        /// Writes the steps of a generator instance to `out`.
        pub type GeneratorStepsFn =
            unsafe extern "C" fn(instance: *mut c_void, out: *mut GenStepMask) -> Status;
        /// Runs the plugin's part of one generation step (`step`, one of [`gen_step`]) on a
        /// batch of chunks.
        pub type GeneratorStepFn = unsafe extern "C" fn(
            instance: *mut c_void,
            step: u32,
            chunks: Items<GenChunk>,
        ) -> Status;
        /// Since 1.3. Replaces the POPULATE call to `run_step`. Each synchronous sink write
        /// on the calling thread adds one entity as UTF-8 SNBT with id and absolute Pos
        /// inside a supplied area. The sink is valid only during the call.
        pub type GeneratorPopulateFn = unsafe extern "C" fn(
            instance: *mut c_void,
            chunks: Items<GenChunk>,
            entities: *const ByteSink,
        ) -> Status;
        /// Since 1.5. Like `GeneratorPopulateFn`, with the existing block entities of the
        /// supplied areas. The records and their contents are read-only for the duration
        /// of the callback. Reading a record requires no write to the sink.
        pub type GeneratorPopulateDataFn = unsafe extern "C" fn(
            instance: *mut c_void,
            chunks: Items<GenChunk>,
            blocks: Items<GenBlockEntity>,
            entities: *const ByteSink,
        ) -> Status;
        /// Writes the biomes the plugin's biome step gives at `positions` to `out` (one
        /// [`GenWorld::biomes`] id per position; `out` is pre-filled with the world's default
        /// biome). Positions are the lowest corners of 4×4×4 cells, which the built-in
        /// structures check (starts, stronghold rings) as Bukkit's custom biome source answers
        /// them. Called from many threads at once.
        pub type GeneratorBiomesFn = unsafe extern "C" fn(
            instance: *mut c_void,
            positions: Items<BlockPos>,
            out: ItemsMut<u32>,
        ) -> Status;
        /// Populates a batch of generated chunks: their blocks are filled in, changes are kept.
        pub type PopulateFn = unsafe extern "C" fn(
            user: *mut c_void,
            world: *const GenWorld,
            chunks: Items<GenChunk>,
        ) -> Status;
        /// A permission provider: writes one of [`commands::permission`] to `out`.
        pub type PermissionFn =
            unsafe extern "C" fn(user: *mut c_void, player: Uuid, node: Str, out: *mut u32) -> Status;
        /// Since 1.6. Like `PermissionFn`, with the checked player's original location
        /// for a command, or null outside a player command source. Valid only during the call.
        pub type PermissionWithLocationFn = unsafe extern "C" fn(
            user: *mut c_void,
            player: Uuid,
            node: Str,
            location: *const Location,
            out: *mut u32,
        ) -> Status;
        /// Since 1.2. Opens the player data store for the server's world, once at startup
        /// before any other call (again after `close` when the server starts anew in the same
        /// process). A failure stops the start.
        pub type PlayerDataOpenFn =
            unsafe extern "C" fn(user: *mut c_void, world: *const PlayerDataWorld) -> Status;
        /// Since 1.2. Writes the record `record` ([`player_record`]) of `player` to `out`
        /// (in one or more pieces). [`status::OK`] with nothing written: the player has no
        /// such record. Any other status is a failure, never "no record": the player's join is
        /// refused and nothing is written over the record. [`status::UNSUPPORTED`] for a
        /// record kind the store does not know. From any thread, also while a write runs.
        pub type PlayerDataReadFn = unsafe extern "C" fn(
            user: *mut c_void,
            player: Uuid,
            record: u32,
            out: *const ByteSink,
        ) -> Status;
        /// Since 1.2. Replaces the record `record` of `player` with `data` (valid for the
        /// call). Writes come one after another in the server's order, from one thread that is
        /// never a tick's.
        pub type PlayerDataWriteFn = unsafe extern "C" fn(
            user: *mut c_void,
            player: Uuid,
            record: u32,
            data: Bytes,
        ) -> Status;
        /// Since 1.2. Pushes every player with a [`player_record::DATA`] record to `out`. From
        /// any thread.
        pub type PlayerDataKnownFn =
            unsafe extern "C" fn(user: *mut c_void, out: *const ListSink<Uuid>) -> Status;
        /// Since 1.2. The server stops: called once after the last write, which the store
        /// answers until then (also after the plugin's `disable`, which comes first).
        pub type PlayerDataCloseFn = unsafe extern "C" fn(user: *mut c_void);
    }
    consts {
        /// When a chunk populator runs ([`PopulatorSpec::stage`]).
        pub mod gen_stage: u32 {
            /// After the terrain, surface and carvers, before the features.
            AFTER_SURFACE = 1,
            /// After the features (trees, ores, structures' pieces).
            AFTER_FEATURES = 2,
        }
        /// The generation steps of a plugin generator ([`GenStepMask`]): flags of the masks and
        /// the ids `run_step` gets. In each step the built-in part runs first, then the
        /// plugin's.
        pub mod gen_step: u32 {
            /// The terrain shape (noise, aquifers, ore veins).
            NOISE = 1,
            /// The surface rules.
            SURFACE = 2,
            /// The carvers (caves, canyons).
            CAVES = 4,
            /// The features, before the plugin's `POPULATE` (built-in only).
            DECORATIONS = 8,
            /// The structures: starts, and their pieces with the features, so only together
            /// with `DECORATIONS` (as Bukkit; built-in only).
            STRUCTURES = 16,
            /// The first animals of new chunks (built-in only).
            MOBS = 32,
            /// The biomes, before the terrain. Without either part chunks keep the default
            /// biome.
            BIOMES = 64,
            /// The plugin's populators on the 3×3 area of each chunk after the features step
            /// (plugin only).
            POPULATE = 128,
            /// The plugin's bedrock after its surface (plugin only).
            BEDROCK = 256,
        }
        /// Since 1.2. The records of a player in a player data store.
        pub mod player_record: u32 {
            /// Its data: named NBT (uncompressed) in Vanilla's player file layout, in any data
            /// version (the server upgrades what it reads and writes the current one).
            DATA = 1,
            /// Its statistics: UTF-8 JSON (`stats/<uuid>.json`).
            STATS = 2,
            /// Its advancements: UTF-8 JSON (`advancements/<uuid>.json`).
            ADVANCEMENTS = 3,
        }
        /// Flags of [`GeneratorSpec::flags`].
        pub mod generator_flag: u32 {
            /// Fills the `chunk-generator` slot: it generates every world that does not choose
            /// a generator (declare `provides = ["chunk-generator"]`; one per server). Without
            /// it the generator is named and only worlds that choose it with
            /// `generator = "plugin:<name>[:<id>]"` use it.
            REPLACE = 1,
            /// Since 1.4. The populate sink also accepts UTF-8 SNBT records with
            /// integer chunk coordinates `cx`, `cz` of a supplied center and a `block_entity`
            /// compound containing id and absolute integer x, y, z inside that area.
            /// The final block must have the given block entity type.
            BLOCK_ENTITIES = 2,
        }
    }
    structs {
        /// The world a generator is created for.
        pub struct GenWorld {
            /// Size of this record in bytes.
            pub size: u32,
            /// Dimension key, e.g. `minecraft:overworld`.
            pub dimension: Str,
            /// Lowest block Y.
            pub min_y: i32,
            /// Height in blocks.
            pub height: u32,
            /// World seed.
            pub seed: i64,
            /// The world's name: the folder of an extra world, `level-name` for the default
            /// world's dimensions.
            pub name: Str,
            /// The id a world passes to a named generator (`plugin:<name>:<id>`); empty without
            /// one.
            pub generator_id: Str,
            /// The world's biome keys by numeric biome id (registry order).
            pub biomes: Items<Str>,
        }
        /// The steps of a generator instance: [`gen_step`] flags.
        pub struct GenStepMask {
            /// Size of this record in bytes (set by the host).
            pub size: u32,
            /// The built-in parts that run.
            pub built_in: u32,
            /// The plugin's parts `run_step` is called for.
            pub plugin: u32,
        }
        /// One chunk of a generator batch, or with `radius` > 0 the area around it: dense block
        /// and biome arrays, pre-filled with what the chunks hold (air before the terrain).
        /// Generators run on many world generation threads at once; records and arrays are
        /// valid only during the call.
        pub struct GenChunk {
            /// Size of this record in bytes.
            pub size: u32,
            /// Chunk X (the centre with `radius` > 0).
            pub x: i32,
            /// Chunk Z (the centre with `radius` > 0).
            pub z: i32,
            /// Chunks around the centre the arrays cover: 1 in the populate step (the 3×3 area,
            /// the host's write radius: nothing outside it is kept), 0 otherwise.
            pub radius: u32,
            /// Lowest block Y.
            pub min_y: i32,
            /// Height in blocks.
            pub height: u32,
            /// Numeric block state ids, index `((y - min_y) * w + z) * w + x` with
            /// `w = 16 * (2 * radius + 1)` and `x`, `z` in `0..w` from the area's lowest corner;
            /// changed entries are kept, ids that name no block state are ignored. Empty in the
            /// biome step.
            pub blocks: ItemsMut<u32>,
            /// Numeric biome ids ([`GenWorld::biomes`]) of the 4×4×4 cells, index
            /// `((qy * q) + qz) * q + qx` with `q = 4 * (2 * radius + 1)`,
            /// `qy = (y - min_y) / 4`. Changes are kept in the biome step, in terrain steps
            /// without a built-in terrain part and in the populate step. Empty when the call
            /// has none.
            pub biomes: ItemsMut<u32>,
        }
        /// Since 1.5. An existing block entity belonging to one population area.
        pub struct GenBlockEntity {
            /// Record size in bytes.
            pub size: u32,
            /// Zero-based index into the batch of generation chunks.
            pub area: u32,
            /// Absolute position in that area.
            pub pos: BlockPos,
            /// Block entity type key of the block at this position.
            pub kind: Str,
            /// Uncompressed network NBT (compound tag without a root name).
            pub nbt: Bytes,
        }
        /// A chunk generator.
        pub struct GeneratorSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its name (letters, digits, `_`, `-`, `.`); worlds choose it with
            /// `generator = "plugin:<name>[:<id>]"`. Ignored with [`generator_flag::REPLACE`].
            pub name: Str,
            /// Bits of [`generator_flag`].
            pub flags: u32,
            /// Passed to `create`; never freed.
            pub user: *mut c_void,
            /// Creates the generator of a world.
            pub create: GeneratorCreateFn,
            /// Destroys an instance.
            pub destroy: GeneratorDestroyFn,
            /// The steps of an instance, asked once after `create`.
            pub steps: GeneratorStepsFn,
            /// Runs the plugin's part of a step right after its built-in part (in its place
            /// when that does not run). Called from many threads at once.
            pub run_step: GeneratorStepFn,
            /// The biomes of the plugin's biome step at single cells, for the built-in
            /// structures of an instance with its own `BIOMES` part and built-in `STRUCTURES`;
            /// null: those ask the built-in biome source. Records that end before this field
            /// have none.
            pub biomes: Option<GeneratorBiomesFn>,
            /// Since 1.3. Optional population with entities. Older records use `run_step`.
            pub populate: Option<GeneratorPopulateFn>,
            /// Since 1.5. Takes precedence over `populate` when present.
            pub populate_with_data: Option<GeneratorPopulateDataFn>,
        }
        /// A chunk populator: runs on generated chunks after a stage of the built-in
        /// generation, from many threads at once.
        pub struct PopulatorSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`gen_stage`].
            pub stage: u32,
            /// Passed to `populate`; never freed.
            pub user: *mut c_void,
            /// Populates a batch of chunks.
            pub populate: PopulateFn,
        }
        /// Since 1.2. The world whose players a player data store keeps (one per server).
        pub struct PlayerDataWorld {
            /// Size of this record in bytes.
            pub size: u32,
            /// `level-name`.
            pub name: Str,
            /// The world's folder.
            pub dir: Str,
        }
        /// Since 1.2. A player data store: where the server keeps its players' records
        /// ([`player_record`]) instead of its world's files.
        pub struct PlayerDataSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to every function; never freed.
            pub user: *mut c_void,
            /// Opens the store.
            pub open: PlayerDataOpenFn,
            /// Reads a record.
            pub read: PlayerDataReadFn,
            /// Writes a record.
            pub write: PlayerDataWriteFn,
            /// Lists the players with data.
            pub known: PlayerDataKnownFn,
            /// Closes the store; null: nothing to do.
            pub close: Option<PlayerDataCloseFn>,
        }
    }
}

interface! {
    /// Providers of replaceable systems.
    pub interface Slots = "hybrid.slots" (1, 6), export hybrid_slots {
        /// Adds a chunk generator (`load` only); [`status::ERROR`] when the name or the slot is
        /// taken.
        fn generator(plugin: PluginId, spec: In<GeneratorSpec>) [host];
        /// Adds a chunk populator (`load` only; several per server, in load order).
        fn populator(plugin: PluginId, spec: In<PopulatorSpec>) [host];
        /// Becomes the permission provider (`load` only; one per server).
        fn permissions(plugin: PluginId, provider: PermissionFn, user: Ptr) [host];
        /// Since 1.2. Becomes the server's player data store (`load` only; declare
        /// `provides = ["player-data"]`; one per server): the players' data, statistics and
        /// advancements are read and written through it instead of the world's files.
        /// [`status::ERROR`] when the slot is taken.
        fn player_data(plugin: PluginId, spec: In<PlayerDataSpec>) [host];
        /// Since 1.6. Registers a location-aware provider in the same slot as `permissions`.
        fn permissions_with_location(plugin: PluginId, provider: PermissionWithLocationFn, user: Ptr) [host];
    }
}

unit!(Slots);
