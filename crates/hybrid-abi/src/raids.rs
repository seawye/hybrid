//! `hybrid.raids`: the raids of a world (`ServerLevel.getRaids`).

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Raid states (`Raid.RaidStatus`, [`RaidInfo::status`]).
        pub mod raid_status: u32 {
            /// Under way.
            ONGOING = 0,
            /// The village won.
            VICTORY = 1,
            /// The raiders won.
            LOSS = 2,
            /// Stopped (peaceful difficulty, no village left, timed out).
            STOPPED = 3,
        }
    }
    structs {
        /// One raid (`list`).
        pub struct RaidInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its id in the world.
            pub id: u32,
            /// The center (`getCenter`).
            pub center: BlockPos,
            /// One of [`raid_status`].
            pub status: u32,
            /// `raidOmenLevel`.
            pub bad_omen_level: u32,
            /// `groupsSpawned`.
            pub groups_spawned: u32,
            /// `numGroups` (without the bonus wave).
            pub total_groups: u32,
            /// Whether the first wave has been announced (`isStarted`).
            pub started: Bool,
            /// `ticksActive`.
            pub active_ticks: i64,
            /// `getHealthOfLivingRaiders`.
            pub total_health: f32,
        }
    }
}

interface! {
    /// The raids of a world.
    pub interface Raids = "hybrid.raids" (1, 0), export hybrid_raids {
        /// The raids of a world.
        fn list(ctx: Ctx, world: WorldHandle) -> Each<RaidInfo> [read(world)];
        /// The raiders of a raid, every wave; [`status::NOT_FOUND`] for an unknown raid.
        fn raiders(ctx: Ctx, world: WorldHandle, id: u32) -> Each<Uuid> [read(world)];
        /// The heroes of a raid (players who fought in it); [`status::NOT_FOUND`] for an
        /// unknown raid.
        fn heroes(ctx: Ctx, world: WorldHandle, id: u32) -> Each<Uuid> [read(world)];
        /// Sets a raid's bad omen level (0 to 5); whether the raid exists.
        fn set_bad_omen(ctx: Ctx, world: WorldHandle, id: u32, level: u32) -> Bool [write(world)];
    }
}

unit!(Raids);
