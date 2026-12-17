//! `hybrid.loot`: rolling the loot tables of the loaded data packs.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Which optional fields of [`LootParams`] are set ([`LootParams::flags`]).
        pub mod loot_flag: u32 {
            /// `seed` is set: the roll draws from a random seeded with it (else the host
            /// picks a seed).
            SEED = 1,
            /// `entity` is set: entity loot (`LootContextParamSets.ENTITY`), the looted entity
            /// as `this_entity`.
            ENTITY = 2,
            /// `killer` is set: the player who killed the entity (`LAST_DAMAGE_PLAYER` and the
            /// attacker).
            KILLER = 4,
        }
    }
    structs {
        /// The context of a roll (`LootParams`): a chest-like context at `origin`, an entity's
        /// with [`loot_flag::ENTITY`].
        pub struct LootParams {
            /// Size of this record in bytes.
            pub size: u32,
            /// The set fields, from [`loot_flag`].
            pub flags: u32,
            /// `origin`.
            pub origin: Vec3,
            /// The looted entity ([`loot_flag::ENTITY`]).
            pub entity: Uuid,
            /// The killing player ([`loot_flag::KILLER`]).
            pub killer: Uuid,
            /// `LootParams.getLuck`.
            pub luck: f32,
            /// The seed ([`loot_flag::SEED`]); every value is a valid seed.
            pub seed: i64,
        }
    }
}

interface! {
    /// Loot tables of the loaded data packs (Vanilla's and those of other packs).
    pub interface Loot = "hybrid.loot" (1, 0), export hybrid_loot {
        /// `LootTable.getRandomItems`: the stacks of a roll of the table `table` (e.g.
        /// `minecraft:chests/simple_dungeon`) in a world, split by max stack size; the handles
        /// are the plugin's. [`status::NOT_FOUND`] for an unknown table, an entity of
        /// [`loot_flag::ENTITY`] that is not in the world.
        fn roll(ctx: Ctx, world: WorldHandle, table: Key, params: In<LootParams>) -> Each<ItemStack> [read(world)];
    }
}

unit!(Loot);
