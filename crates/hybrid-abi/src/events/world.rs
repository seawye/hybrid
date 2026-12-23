//! Event records of worlds, chunks and Bedrock forms.

use crate::prelude::*;

decl! {
    types {}
    consts {
        /// What caused lightning ([`LightningEvent::cause`]).
        pub mod lightning_cause: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// A thunderstorm.
            WEATHER = 1,
            /// A trident with channeling.
            TRIDENT = 2,
            /// A command.
            COMMAND = 3,
            /// A skeleton trap.
            TRAP = 4,
            /// A plugin.
            CUSTOM = 5,
        }
        /// Since 1.17. Why the weather changes ([`WeatherChangeEvent::cause`]).
        pub mod weather_cause: u32 {
            /// The weather cycle.
            NATURAL = 0,
            /// A command (`weather`).
            COMMAND = 1,
        }
        /// Since 1.17. Bits of [`WeatherChangeEvent::thunder`]: the thunder flag, also while it
        /// does not rain.
        pub mod weather_thunder: u32 {
            /// It thundered before.
            BEFORE = 1,
            /// It thunders now.
            NOW = 2,
        }
        /// Why a raid stopped ([`RaidEvent::reason`] of `RAID_STOP`).
        pub mod raid_stop_reason: u32 {
            /// The difficulty became peaceful.
            PEACE = 0,
            /// It ran out of time.
            TIMEOUT = 1,
            /// It was won or lost.
            FINISHED = 2,
            /// Its raiders could not spawn.
            UNSPAWNABLE = 3,
            /// Its center is no village any more.
            NOT_IN_VILLAGE = 4,
        }
        /// Why time skips ([`TimeSkipEvent::reason`]).
        pub mod time_skip_reason: u32 {
            /// Players slept through the night.
            NIGHT_SKIP = 0,
            /// A command (`time set`, `time add`).
            COMMAND = 1,
            /// A plugin.
            CUSTOM = 2,
        }
    }
    structs {
        /// `CHUNK_LOAD` and `CHUNK_UNLOAD`.
        pub struct ChunkEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// Chunk X.
            pub x: i32,
            /// Chunk Z.
            pub z: i32,
            /// Whether it was generated now (loading).
            pub generated: Bool,
        }
        /// `STRUCTURE_GENERATE`. Since 1.24.
        pub struct StructureGenerateEvent {
            /// Header; cancellable: the structure leaves this chunk out.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The structure, e.g. `minecraft:village_plains`.
            pub structure: Key,
            /// X of the chunk being generated.
            pub chunk_x: i32,
            /// Z of the chunk being generated.
            pub chunk_z: i32,
            /// The box of the whole structure.
            pub bounds: BlockBox,
        }
        /// `STRUCTURES_LOCATE`. Since 1.27.
        pub struct StructuresLocateEvent {
            /// Header; cancellable: the search finds nothing.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// Where the search starts.
            pub origin: BlockPos,
            /// The structures searched, e.g. `minecraft:stronghold`.
            pub structures: Items<Key>,
            /// Replaces the structures searched: their names separated by spaces (plain text;
            /// names of no structure of the world are left out).
            pub structures_out: *const TextOut,
            /// How far to search, in chunks (in placement spacings for spread structures);
            /// changeable.
            pub radius: i32,
            /// Whether only structures no exploration map leads to yet are found (the one
            /// found is then marked as found); changeable.
            pub find_unexplored: Bool,
            /// Whether `result` and `result_structure` are the result: a handler that sets it
            /// ends the search with them, unless the event ends cancelled; changeable.
            pub found: Bool,
            /// The result's position; changeable.
            pub result: BlockPos,
            /// The result's structure; changeable. A result without a known key is left out.
            pub result_structure: Key,
        }
        /// `CHUNKS_SAVED`. Since 1.12.
        pub struct ChunksSavedEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The chunks, each packed as `x & 0xffffffff | z << 32` (Vanilla's
            /// `ChunkPos.toLong`). A capture (`chunks.capture`) taken in the handler reads
            /// them at least as new as they were saved.
            pub chunks: Items<i64>,
        }
        /// `WORLD_SAVE`.
        pub struct WorldEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
        }
        /// `WEATHER_CHANGE`.
        pub struct WeatherChangeEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The new weather ([`worlds::weather`]).
            pub to: u32,
            /// The old weather.
            pub from: u32,
            /// Since 1.17. Why, one of [`weather_cause`].
            pub cause: u32,
            /// Since 1.17. The thunder flag before and now ([`weather_thunder`]).
            pub thunder: u32,
        }
        /// `TIME_SKIP`.
        pub struct TimeSkipEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The ticks skipped; changeable.
            pub ticks: i64,
            /// Since 1.7. One of [`time_skip_reason`].
            pub reason: u32,
        }
        /// `PORTAL_CREATE`.
        pub struct PortalCreateEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The portal's lowest corner.
            pub pos: BlockPos,
            /// The entity whose travel created it ([`Uuid::NIL`] when fire lit it).
            pub entity: Uuid,
            /// Since 1.39. Every block the portal sets (a traveller's exit: its platform, frame
            /// and portal blocks; fire: the portal blocks), each once, in the order of its last
            /// change; read it only when the header's size covers it.
            pub blocks: Items<BlockPos>,
            /// Since 1.39. The state each of [`Self::blocks`] gets.
            pub states: Items<BlockState>,
        }
        /// `WORLD_INIT`, `WORLD_LOAD` and `WORLD_UNLOAD`.
        pub struct WorldLoadEvent {
            /// Header; cancellable for unloading: it stays loaded.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// Its dimension key.
            pub dimension: Str,
            /// Its folder.
            pub folder: Str,
            /// Whether its chunks are saved (unloading).
            pub save: Bool,
        }
        /// `WORLD_OVERLOAD`.
        pub struct OverloadEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The new level (0: no load shed).
            pub level: u32,
            /// The old level.
            pub previous: u32,
            /// The smoothed tick time in milliseconds.
            pub mspt: f64,
            /// What the level sheds.
            pub sheds: Str,
        }
        /// `SPAWN_CHANGE`.
        pub struct SpawnChangeEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The old spawn point.
            pub from: Location,
            /// The new spawn point.
            pub to: Location,
        }
        /// `DIFFICULTY_CHANGE`.
        pub struct DifficultyEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The new difficulty (0 peaceful to 3 hard).
            pub difficulty: u32,
            /// The old difficulty.
            pub previous: u32,
            /// Since 1.17. Whether a command (`difficulty`) changed it.
            pub by_command: Bool,
            /// Since 1.17. The player who ran the command ([`Uuid::NIL`] for the console and
            /// others).
            pub player: Uuid,
        }
        /// `GAME_RULE_CHANGE`.
        pub struct GameRuleEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player that changed it ([`Uuid::NIL`] for the console and others).
            pub player: Uuid,
            /// The rule, e.g. `minecraft:keep_inventory`.
            pub rule: Str,
            /// The new value as text.
            pub value: Str,
            /// Replaces the value (plain text).
            pub value_out: *const TextOut,
        }
        /// `BORDER_SIZE_CHANGE`, `BORDER_SIZE_FINISH` and `BORDER_CENTER_CHANGE`.
        pub struct BorderEvent {
            /// Header; cancellable where the kind says so.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The size before.
            pub old_size: f64,
            /// The size after; changeable (`BORDER_SIZE_CHANGE`).
            pub new_size: f64,
            /// How long the change takes in ticks (0: at once); changeable
            /// (`BORDER_SIZE_CHANGE`).
            pub duration: i64,
            /// The center before (X).
            pub old_x: f64,
            /// The center before (Z).
            pub old_z: f64,
            /// The center after (X); changeable (`BORDER_CENTER_CHANGE`).
            pub new_x: f64,
            /// The center after (Z); changeable (`BORDER_CENTER_CHANGE`).
            pub new_z: f64,
        }
        /// `LIGHTNING_STRIKE`.
        pub struct LightningEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The bolt (not in the world yet).
            pub bolt: Uuid,
            /// Where it strikes.
            pub pos: Vec3,
            /// Whether it is only an effect (no fire, no damage).
            pub visual: Bool,
            /// One of [`lightning_cause`].
            pub cause: u32,
        }
        /// `RAID_TRIGGER`, `RAID_SPAWN_WAVE`, `RAID_FINISH` and `RAID_STOP`.
        pub struct RaidEvent {
            /// Header; cancellable for `RAID_TRIGGER`.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The raid's id.
            pub raid: i32,
            /// Its center.
            pub center: BlockPos,
            /// The player that triggered it (`RAID_TRIGGER`).
            pub player: Uuid,
            /// The wave's leader (`RAID_SPAWN_WAVE`; [`Uuid::NIL`] for none).
            pub leader: Uuid,
            /// The wave's raiders (`RAID_SPAWN_WAVE`) or the heroes (`RAID_FINISH`).
            pub entities: Items<Uuid>,
            /// One of [`raid_stop_reason`] (`RAID_STOP`).
            pub reason: u32,
        }
        /// `BEDROCK_FORM_RESPONSE`.
        pub struct FormResponseEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The player (its Java UUID).
            pub player: Uuid,
            /// The form's id from `bedrock.send_form`.
            pub form: u32,
            /// Whether the player closed the form without an answer (`data` is empty).
            pub closed: Bool,
            /// The client's answer as JSON text, as the Bedrock form protocol defines it.
            pub data: Str,
        }
        /// `ENTITIES_LOAD` and `ENTITIES_UNLOAD`. Since 1.30.
        pub struct ChunkEntitiesEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// Chunk X.
            pub x: i32,
            /// Chunk Z.
            pub z: i32,
            /// The chunk's entities (players excepted).
            pub entities: Items<Uuid>,
        }
    }
}
