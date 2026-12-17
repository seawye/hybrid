/// The parts of the time of day and the weather mobs react to, for one world tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    /// `Level.getSkyDarken()`.
    pub sky_darken: i32,
    /// `EnvironmentAttributes.MONSTERS_BURN`.
    pub monsters_burn: bool,
    /// `isThundering`.
    pub thundering: bool,
    /// `isRaining`.
    pub raining: bool,
    /// The dimension has sky light.
    pub has_sky_light: bool,
    /// `DimensionType.hasFixedTime`.
    pub has_fixed_time: bool,
    /// `monster_spawn_block_light_limit` of the dimension type.
    pub monster_block_light_limit: i32,
    /// `monster_spawn_light_level` of the dimension type as an inclusive range.
    pub monster_light_test: (i32, i32),
    /// `DimensionType.ambientLight`.
    pub ambient_light: f32,
    /// `DimensionType.hasCeiling`.
    pub has_ceiling: bool,
    /// `EnvironmentAttributes.SURFACE_SLIME_SPAWN_CHANCE` (the moon's brightness / 2 in the
    /// overworld).
    pub surface_slime_chance: f32,
    /// The world seed (slime chunks).
    pub world_seed: i64,
    /// The days of the overworld clock (`Timelines.OVERWORLD_DAY` period count).
    pub day_count: i64,
    /// `getSeaLevel`.
    pub sea_level: i32,
    /// The time of the overworld day (ticks into the `minecraft:overworld` clock's day): the
    /// universal timelines (the villager schedules) follow it in every dimension.
    pub day_time: i64,
    /// `EnvironmentAttributes.BEES_STAY_IN_HIVE`.
    pub bees_stay_in_hive: bool,
    /// `EnvironmentAttributes.CREAKING_ACTIVE`.
    pub creaking_active: bool,
    /// `EnvironmentAttributes.TURTLE_EGG_HATCH_CHANCE`.
    pub turtle_egg_hatch_chance: f32,
    /// `EnvironmentAttributes.CAT_WAKING_UP_GIFT_CHANCE`.
    pub cat_waking_up_gift_chance: f32,
    /// `EnvironmentAttributes.SUN_ANGLE` in degrees (the `day` timeline in the overworld, 0
    /// elsewhere).
    pub sun_angle: f32,
    /// `EnvironmentAttributes.EYEBLOSSOM_OPEN`: `None` where no timeline sets it (eyeblossoms
    /// keep their state).
    pub eyeblossom_open: Option<bool>,
    /// `EnvironmentAttributes.NETHER_PORTAL_SPAWNS_PIGLINS` (the overworld's dimension type).
    pub nether_portal_spawns_piglins: bool,
    /// `EnvironmentAttributes.CAN_PILLAGER_PATROL_SPAWN` (false in the `early_game`).
    pub can_pillager_patrol_spawn: bool,
    /// The attributes a biome changes ([`hybrid_gamedata::environment::EnvironmentAttributes::positional`]):
    /// the others have the dimension values above at every position.
    pub positional_attributes: u64,
    /// The attributes a biome, a timeline or the weather changes: the others have the
    /// dimension type's constant value everywhere.
    pub varying_attributes: u64,
}
