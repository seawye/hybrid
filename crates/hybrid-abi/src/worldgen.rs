//! `hybrid.worldgen`: a plugin's callbacks while chunks generate: the block and entity
//! transformers of a structure's part in a chunk (Bukkit's `AsyncStructureGenerateEvent`).
//!
//! They run on the world generation threads, on many at once, with no world: they must not
//! call world, chunk, block or entity functions (those are refused there). Records and texts
//! are valid only during a call.

use super::prelude::*;

decl! {
    types {
        /// A block transformer: the block `current` (the structure's, or what an earlier
        /// transformer made of it) is about to be placed at `pos`, where `world` is now; writes
        /// the block to place to `out` (pre-filled with `current`).
        pub type TransformBlockFn = unsafe extern "C" fn(
            user: *mut c_void,
            pos: BlockPos,
            current: BlockState,
            world: BlockState,
            out: *mut BlockState,
        ) -> Status;
        /// An entity transformer: the structure is about to add an entity, `data` its SNBT
        /// with `id` and `Pos`; writes to `keep` (pre-filled with true) whether it is added,
        /// and may replace its SNBT through `data_out` (an unreadable one keeps the old).
        pub type TransformEntityFn = unsafe extern "C" fn(
            user: *mut c_void,
            data: Str,
            data_out: *const TextOut,
            keep: *mut Bool,
        ) -> Status;
    }
    consts {}
    structs {
        /// Transformers of one structure part ([`Worldgen`]'s `transform`).
        pub struct StructureTransformer {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to the functions.
            pub user: *mut c_void,
            /// The block transformer; none: blocks are placed as they are.
            pub block: Option<TransformBlockFn>,
            /// The entity transformer; none: entities are added as they are.
            pub entity: Option<TransformEntityFn>,
            /// Called once with `user` when the part is placed or its placing is given up.
            pub drop: Option<DropFn>,
        }
    }
}

interface! {
    /// Callbacks into a plugin while chunks generate.
    pub interface Worldgen = "hybrid.worldgen" (1, 0), export hybrid_worldgen {
        /// Adds transformers to the structure part whose `STRUCTURE_GENERATE` event the
        /// calling handler runs for, after those added before (each gets what the earlier
        /// made); [`status::WRONG_PHASE`] outside such a handler. The part is placed with them
        /// unless the event ends cancelled; `drop` is called either way.
        fn transform(plugin: PluginId, spec: In<StructureTransformer>) [host];
    }
}

unit!(Worldgen);
