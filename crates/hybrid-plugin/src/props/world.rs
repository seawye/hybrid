//! Generated from the ABI's definition of the world properties by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]

#[allow(unused_imports, reason = "only some properties take them")]
use hybrid_abi::{Uuid, Vec3};
use hybrid_abi::worlds::world_prop;

use crate::world::WorldMut;

crate::props::prop_methods! {
    impl WorldMut;
    /// Whether entities below the world take void damage (Paper's
    /// `isVoidDamageEnabled`, on by default). Not saved.
    get void_damage: bool = world_prop::VOID_DAMAGE;
    /// Sets [`void_damage`](Self::void_damage).
    set set_void_damage: bool = world_prop::VOID_DAMAGE;
    /// The void damage per tick (`value_tag::FLOAT`, 4 by default). Not saved.
    get void_damage_amount: f64 = world_prop::VOID_DAMAGE_AMOUNT;
    /// Sets [`void_damage_amount`](Self::void_damage_amount).
    set set_void_damage_amount: f64 = world_prop::VOID_DAMAGE_AMOUNT;
    /// Where void damage starts, relative to the world's lowest block
    /// (`value_tag::FLOAT`, -64 by default). Not saved.
    get void_damage_offset: f64 = world_prop::VOID_DAMAGE_OFFSET;
    /// Sets [`void_damage_offset`](Self::void_damage_offset).
    set set_void_damage_offset: f64 = world_prop::VOID_DAMAGE_OFFSET;
    /// The block entities in the world's loaded chunks, read only.
    get block_entities: i64 = world_prop::BLOCK_ENTITIES;
    /// The ticking block entities among them, read only.
    get ticking_block_entities: i64 = world_prop::TICKING_BLOCK_ENTITIES;
    /// Since 1.10. Whether the world is hardcore (`LevelData.isHardcore`; Bukkit's
    /// `World.setHardcore`): players who join or respawn see it, a hardcore death
    /// respawns as a spectator. Not saved: after a restart the server's `hardcore`
    /// setting applies again.
    get hardcore: bool = world_prop::HARDCORE;
    /// Sets [`hardcore`](Self::hardcore).
    set set_hardcore: bool = world_prop::HARDCORE;
    /// Since 1.11. The difficulty (`value_tag::INT`, 0 peaceful to 3 hard; Bukkit's
    /// `World.setDifficulty`): set, it changes without a command and plugins get
    /// `DIFFICULTY_CHANGE` of this world.
    get difficulty: i64 = world_prop::DIFFICULTY;
    /// Sets [`difficulty`](Self::difficulty).
    set set_difficulty: i64 = world_prop::DIFFICULTY;
    /// Since 1.12. The rain flag alone (`isRaining`; Bukkit's `World.hasStorm`):
    /// set, it changes without an event, keeps the thunder flag and starts the rain
    /// and clear weather durations at 0 (Bukkit's `setStorm`). The weather is the
    /// server's, as the overworld's.
    get raining: bool = world_prop::RAINING;
    /// Sets [`raining`](Self::raining).
    set set_raining: bool = world_prop::RAINING;
    /// Since 1.12. The thunder flag alone (`isThundering`, also while it does not
    /// rain; Bukkit's `World.isThundering`): set, it changes without an event, keeps
    /// the rain flag and starts the thunder and clear weather durations at 0 (Bukkit's
    /// `setThundering`).
    get thundering: bool = world_prop::THUNDERING;
    /// Sets [`thundering`](Self::thundering).
    set set_thundering: bool = world_prop::THUNDERING;
    /// Since 1.13. How many primed TNT the world ticks per tick (`value_tag::INT`;
    /// Spigot's `maxTntTicksPerTick`, the world rule
    /// `performance.explosions.max-tnt-per-tick`): the rest waits for a later tick.
    /// 0 is no limit, which `prop` also reads while the rule is off (the `vanilla`
    /// profile); a negative value is `status::INVALID_ARGUMENT`. Set, it applies to
    /// this world from its next tick. Not saved: a config reload sets the rule's
    /// value again.
    get max_tnt_per_tick: i64 = world_prop::MAX_TNT_PER_TICK;
    /// Sets [`max_tnt_per_tick`](Self::max_tnt_per_tick).
    set set_max_tnt_per_tick: i64 = world_prop::MAX_TNT_PER_TICK;
}
