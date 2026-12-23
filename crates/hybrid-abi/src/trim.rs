//! `hybrid.trim`: the world storage a plugin needs to remove barely visited chunks with an
//! undo store. The plugin finds the chunks and decides; only the server changes the world:
//! it removes a chunk on the world's owner only when the chunk is not loaded, no player is near
//! and its records are the ones the plugin looked at, after it wrote them durably into the
//! undo store.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Why a chunk stays ([`TrimChunk::keep`], [`TrimArea::keep`]).
        pub mod trim_keep: u32 {
            /// It may be removed.
            NONE = 0,
            /// Players spent more time near it than the limit (`InhabitedTime`).
            INHABITED = 1,
            /// A block entity players made or used (signs, filled containers, ...).
            BLOCK_ENTITY = 2,
            /// An entity players made, named, tamed, leashed or left (items, frames, boats, ...).
            ENTITY = 3,
            /// Near a place of players: a respawn point, last position or death location, a lit
            /// portal, a lodestone.
            PROTECTED = 4,
            /// Near the world spawn.
            SPAWN = 5,
            /// A player is near it, or it is loaded.
            PLAYER = 6,
            /// It holds data the server does not know (plugins, mods, a newer version).
            UNKNOWN_DATA = 7,
            /// A record of it could not be read.
            UNREADABLE = 8,
        }
        /// The record folders of a dimension ([`Trim::regions`]).
        pub mod trim_folder: u32 {
            /// Chunks (`region/`).
            REGION = 0,
            /// Points of interest (`poi/`).
            POI = 1,
        }
        /// World formats ([`TrimWorld::format`]).
        pub mod trim_format: u32 {
            /// Anvil region files (`.mca`).
            ANVIL = 0,
            /// Hybrid's own format.
            HYBRID = 1,
            /// Since 1.1. Original public name, retained for source and native-layer compatibility.
            SOULSHALE = 1,
        }
    }
    structs {
        /// A world as a trim needs it ([`Trim::world`]).
        pub struct TrimWorld {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`trim_format`]: the format of the records in an undo store.
            pub format: u32,
            /// The world's view distance in chunks.
            pub view_distance: i32,
            /// Non-zero when a plugin generator makes its chunks: it may not make removed chunks
            /// the same way again, so the server removes none ([`Trim::generator`]).
            pub plugin_generator: Bool,
            /// Bytes free on the disk of the undo stores; `u64::MAX` when the system does not
            /// tell.
            pub free_bytes: u64,
            /// Non-zero when backups are set up: [`Trim::backup`] makes one.
            pub backups: Bool,
        }
        /// A region of a dimension (32 by 32 chunks).
        pub struct TrimRegion {
            /// Size of this record in bytes.
            pub size: u32,
            /// Region x.
            pub x: i32,
            /// Region z.
            pub z: i32,
        }
        /// A stored chunk as a scan found it ([`Trim::scan_region`]).
        pub struct TrimChunk {
            /// Size of this record in bytes.
            pub size: u32,
            /// Chunk x.
            pub x: i32,
            /// Chunk z.
            pub z: i32,
            /// One of [`trim_keep`]: why the rules keep it, [`trim_keep::NONE`] when they do not.
            pub keep: u32,
            /// The ticks players spent near it (`InhabitedTime`), 0 when unreadable.
            pub inhabited_ticks: i64,
            /// Bytes of its records (chunk, entities, POI).
            pub bytes: u64,
            /// A fingerprint of its records, never 0: [`Trim::remove`] removes the chunk only
            /// while its records still have it (a stamp of 0 there: whatever they hold now,
            /// judged again).
            pub stamp: u64,
        }
        /// Chunks that stay whatever they hold: the square of `radius` chunks around a chunk.
        pub struct TrimArea {
            /// Size of this record in bytes.
            pub size: u32,
            /// Chunk x of the centre.
            pub x: i32,
            /// Chunk z of the centre.
            pub z: i32,
            /// Chebyshev radius in chunks, 0 to 64.
            pub radius: i32,
            /// One of [`trim_keep`]: why they stay.
            pub keep: u32,
        }
        /// What [`Trim::remove`] did.
        pub struct TrimRemoved {
            /// Size of this record in bytes.
            pub size: u32,
            /// Chunks removed (each is in the undo store).
            pub removed: u64,
            /// Bytes the record files shrank by.
            pub freed: u64,
            /// Non-zero when the world's owner is gone (the server stops, the world unloaded):
            /// nothing was removed; the chunks it wrote into the undo store stay in the world as
            /// well.
            pub gone: Bool,
        }
        /// What [`Trim::restore`] did.
        pub struct TrimRestored {
            /// Size of this record in bytes.
            pub size: u32,
            /// Chunks put back.
            pub restored: u64,
            /// Chunks left as they are: generated again meanwhile, loaded or with players near.
            pub present: u64,
            /// Non-zero when the undo file is damaged and was skipped.
            pub damaged: Bool,
            /// Non-zero when the world's owner is gone: nothing was put back.
            pub gone: Bool,
        }
        /// A trim in the undo store of a world ([`Trim::runs`]).
        pub struct TrimRun {
            /// Size of this record in bytes.
            pub size: u32,
            /// When it was made, in seconds since 1970.
            pub created: u64,
            /// Bytes of its undo store.
            pub bytes: u64,
        }
    }
}

output_by_pointer!(TrimWorld, TrimRemoved, TrimRestored, TrimRun);

interface! {
    /// The world storage of trims: region index, chunk records with their inhabited time,
    /// removal by the world's owner after the undo store has the chunks, the undo store, and
    /// the backup before a first trim.
    ///
    /// Every function is `[global]` and may block for a long time (it reads and writes files
    /// and waits for the world's owner): call it from a thread of the plugin's own, never from
    /// a callback. The undo stores are `trim/` in the server folder, one folder per trim with
    /// the plugin's `run.json` (written through [`Trim::run_write`]) and the records the
    /// server wrote. Worlds whose chunks a plugin generator makes are refused with
    /// [`status::UNSUPPORTED`].
    pub interface Trim = "hybrid.trim" (1, 1), export hybrid_trim {
        /// Facts about a world for a trim.
        fn world(plugin: PluginId, world: WorldHandle) -> TrimWorld [global];
        /// The id of the plugin generator that makes the world's chunks; empty for the
        /// server's own generation.
        fn generator(plugin: PluginId, world: WorldHandle) -> Str [global];
        /// The world's dimension key, e.g. `minecraft:overworld` (it names the world's undo
        /// stores).
        fn dimension(plugin: PluginId, world: WorldHandle) -> Str [global];
        /// The regions of the world with a file in `folder` ([`trim_folder`]), sorted.
        fn regions(plugin: PluginId, world: WorldHandle, folder: u32) -> Each<TrimRegion> [global];
        /// Every stored chunk of a region with what the rules say about it: chunks players
        /// spent more than `max_inhabited_ticks` near, and chunks with block entities or
        /// entities of players, unknown or unreadable data are kept. Changes nothing.
        fn scan_region(plugin: PluginId, world: WorldHandle, x: i32, z: i32, max_inhabited_ticks: i64) -> Each<TrimChunk> [global];
        /// The chunks that stay around places of players and the spawn: the last positions,
        /// respawn points and death locations of the player files (`protect_radius`), the world
        /// spawn (`spawn_radius`; in the End 0 0) and the players in the world now (the view
        /// distance and two chunks).
        fn places(plugin: PluginId, world: WorldHandle, protect_radius: i32, spawn_radius: i32) -> Each<TrimArea> [global];
        /// The chunks that stay around the lit portals and lodestones of a POI region
        /// (`protect_radius`), and POI chunks that cannot be read (radius 0).
        fn poi_places(plugin: PluginId, world: WorldHandle, x: i32, z: i32, protect_radius: i32) -> Each<TrimArea> [global];
        /// Makes a new trim in the world's undo store and writes its id.
        fn run_create(plugin: PluginId, world: WorldHandle) -> Str [global];
        /// The ids of the trims in the world's undo store, oldest first, one per line (an id
        /// sorts by its start).
        fn runs(plugin: PluginId, world: WorldHandle) -> Str [global];
        /// When trim `run` was made and the size of its undo store.
        fn run_info(plugin: PluginId, world: WorldHandle, run: Str) -> TrimRun [global];
        /// A trim's `run.json` (UTF-8 JSON); [`status::NOT_FOUND`] for an unknown trim.
        fn run_read(plugin: PluginId, world: WorldHandle, run: Str) -> Bytes [global];
        /// Replaces a trim's `run.json` atomically with a JSON object (at most 64 MiB); the
        /// server keeps its own keys in it (`format`). [`status::INVALID_ARGUMENT`] for anything
        /// but a JSON object.
        fn run_write(plugin: PluginId, world: WorldHandle, run: Str, json: Bytes) [global];
        /// Deletes a trim's undo store: its chunks can no longer be put back.
        fn run_remove(plugin: PluginId, world: WorldHandle, run: Str) [global];
        /// Removes `chunks` (all of one region, each packed as Vanilla's `ChunkPos.toLong`: x in
        /// the low 32 bits, z in the high ones) of the world into trim `run`: reads their
        /// records again and keeps every chunk whose fingerprint differs from its entry in
        /// `stamps` (the same length; [`TrimChunk::stamp`] of the scan) or that the rules keep
        /// now (`max_inhabited_ticks`), writes the others into the undo store and syncs it, then,
        /// on the world's owner, deletes those that are not loaded, have no player within the
        /// view distance and two chunks and that nobody wrote since they were read; then it
        /// compacts the region's files. [`status::INVALID_ARGUMENT`] for chunks of more than one
        /// region, more than 1024 chunks or `stamps` of another length.
        fn remove(plugin: PluginId, world: WorldHandle, run: Str, chunks: Items<i64>, stamps: Items<u64>, max_inhabited_ticks: i64) -> TrimRemoved [global];
        /// The number of undo files of trim `run` (one per region it removed chunks of).
        fn undo_files(plugin: PluginId, world: WorldHandle, run: Str) -> u32 [global];
        /// Puts back the chunks of undo file `index` of trim `run` where the world holds none
        /// now, on the world's owner, where they are not loaded and have no player near.
        /// [`status::ERROR`] when the world's format changed since the trim.
        fn restore(plugin: PluginId, world: WorldHandle, run: Str, index: u32) -> TrimRestored [global];
        /// Makes a named backup (`label`: `a-z`, `0-9`, `-`, at most 32 bytes) and returns once
        /// it is written; when a backup runs already, waits for that one instead.
        /// [`status::UNSUPPORTED`] when backups are not set up (`backup.interval`),
        /// [`status::ERROR`] when it failed or a plugin cancelled it.
        fn backup(plugin: PluginId, label: Str) [global];
        /// Whether the last ticks used most of their time: a trim waits then.
        fn busy(plugin: PluginId) -> Bool [global];
    }
}

unit!(Trim);
