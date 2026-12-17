//! `hybrid.structures`: structure templates (Vanilla's `.nbt` structure files) loaded,
//! captured from a world, placed and saved in one call each, as structure blocks and
//! `/place template` do.
//!
//! A template is a handle of the plugin that made it; the host frees the templates of a plugin
//! when it is disabled. Templates never change: capturing or loading makes a new one.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Rotations of a placed template ([`PlaceSpec::rotation`]), clockwise seen from above.
        pub mod rotation: u32 {
            /// As saved.
            NONE = 0,
            /// A quarter turn clockwise.
            CLOCKWISE_90 = 1,
            /// A half turn.
            CLOCKWISE_180 = 2,
            /// A quarter turn counter-clockwise.
            COUNTERCLOCKWISE_90 = 3,
        }
        /// Mirrors of a placed template ([`PlaceSpec::mirror`]).
        pub mod mirror: u32 {
            /// As saved.
            NONE = 0,
            /// Mirrored along the Z axis (Vanilla's `LEFT_RIGHT`).
            LEFT_RIGHT = 1,
            /// Mirrored along the X axis (Vanilla's `FRONT_BACK`).
            FRONT_BACK = 2,
        }
        /// Flags of [`Structures::capture`].
        pub mod capture_flag: u32 {
            /// Also the entities in the area, players excepted.
            ENTITIES = 1,
        }
        /// Flags of [`PlaceSpec::flags`].
        pub mod place_flag: u32 {
            /// Also the template's entities (with new UUIDs).
            ENTITIES = 1,
            /// Strict placement (`/place template ... strict`): the placed blocks keep their
            /// shapes; no shape updates at the edge and no placement side effects.
            STRICT = 2,
        }
        /// Flags of [`Structures::store`].
        pub mod store_flag: u32 {
            /// Also writes it to `generated/<namespace>/structure/<path>.nbt` of the main
            /// world.
            SAVE = 1,
        }
        /// Flags of [`Structures::forget`].
        pub mod forget_flag: u32 {
            /// Also deletes its file in `generated/` of the main world.
            DELETE = 1,
        }
        /// Special palette indices ([`PlaceSpec::palette`]).
        pub mod palette: i32 {
            /// One of the template's palettes, drawn as Vanilla draws it (from the position).
            RANDOM = -1,
        }
    }
    structs {
        /// How to place a template ([`Structures::place`]).
        pub struct PlaceSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The block of the template's origin (its lowest corner before rotating).
            pub pos: BlockPos,
            /// One of [`rotation`], around the origin.
            pub rotation: u32,
            /// One of [`mirror`].
            pub mirror: u32,
            /// The share of blocks placed, 0 to 1 (1: all); below 1 the blocks left out are
            /// drawn from `seed`.
            pub integrity: f32,
            /// The seed of the placement's random (integrity, palette, loot seeds); 0: the
            /// current time, as structure blocks do.
            pub seed: i64,
            /// Bits of [`place_flag`].
            pub flags: u32,
            /// The palette's index, or [`palette::RANDOM`].
            pub palette: i32,
        }
        /// What a template holds ([`Structures::info`]).
        pub struct TemplateInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its size in blocks on each axis.
            pub extent: BlockPos,
            /// The number of its palettes (variants of the same blocks).
            pub palettes: u32,
            /// The blocks of a palette (every palette has as many).
            pub blocks: u32,
            /// The number of its entities.
            pub entities: u32,
        }
    }
}

output_by_pointer!(TemplateInfo);

interface! {
    /// Structure templates: loading, capturing, placing and saving.
    pub interface Structures = "hybrid.structures" (1, 0), export hybrid_structures {
        /// A template from a structure file: binary NBT, gzip compressed (as `.nbt` files
        /// are) or not, of any data version the server can upgrade; writes its handle.
        /// [`status::INVALID`] for data that is no structure file.
        fn load(plugin: PluginId, nbt: Bytes) -> u64 [global];
        /// The structure file of a template, gzip compressed as `.nbt` files are, with the
        /// server's data version.
        fn save(plugin: PluginId, template: u64) -> Bytes [global];
        /// The template the server knows by a key, e.g. `minecraft:igloo/top`: one stored with
        /// [`Structures::store`], one in `generated/` of the main world, then the data packs'
        /// (as `/place template` finds it); writes a new handle of it. [`status::NOT_FOUND`]
        /// for none.
        fn find(plugin: PluginId, key: Str) -> u64 [global];
        /// A template of the blocks (with their block entities' data) of an area of a world,
        /// structure voids left out, and with [`capture_flag::ENTITIES`] of the entities in it
        /// (players excepted), as a structure block saves it; writes its handle. The world is
        /// not changed.
        fn capture(ctx: Ctx, world: WorldHandle, area: BlockBox, flags: u32) -> u64 [read(world)];
        /// Places a template into a world as `/place template` does: blocks with their block
        /// entities' data (what a block there held before is cleared, not dropped), entities
        /// with new UUIDs, neighbours updated. Only loaded chunks change. Writes whether
        /// anything was placed. [`status::INVALID`] for an unknown rotation, mirror or
        /// palette, or an integrity outside 0 to 1.
        fn place(ctx: Ctx, world: WorldHandle, template: u64, spec: In<PlaceSpec>) -> Bool [write(world)];
        /// What a template holds.
        fn info(plugin: PluginId, template: u64) -> TemplateInfo [global];
        /// Frees a template's handle.
        fn release(plugin: PluginId, template: u64) [global];
        /// Makes a template the one the server knows by a key (Bukkit's
        /// `registerStructure`), for [`Structures::find`], `/place template`, structure
        /// blocks and jigsaws, until it is forgotten or the server stops; with
        /// [`store_flag::SAVE`] also writes its file. The handle stays the plugin's.
        fn store(plugin: PluginId, key: Str, template: u64, flags: u32) [global];
        /// The server forgets what it knows by a key (the next `find` reads the files again);
        /// with [`forget_flag::DELETE`] also deletes its file in `generated/`.
        fn forget(plugin: PluginId, key: Str, flags: u32) [global];
    }
}

unit!(Structures);
