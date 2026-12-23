use hybrid_world::entity::EntityId;

/// Vanilla mechanics that are commonly called exploits (decision D1): `true` keeps Vanilla's
/// behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExploitSettings {
    /// TNT duplication with pistons and slime or honey blocks.
    pub tnt_duplication: bool,
    /// Carpet duplication with pistons.
    pub carpet_duplication: bool,
    /// Rail duplication with pistons.
    pub rail_duplication: bool,
    /// Pistons without a head.
    pub headless_pistons: bool,
    /// Bedrock and end portal frames broken with pistons and explosions.
    pub break_unbreakable_blocks: bool,
    /// String duplication with tripwire mechanics.
    pub string_duplication: bool,
    /// Falling block duplication through end portals (`forceTickAfterTeleportToDuplicate`).
    pub gravity_block_duplication: bool,
}

/// Limits of what players write into books and signs (`writing`); 0 keeps Vanilla's limits.
/// Switches of the structure searches in the tick (`performance.structure-searches`). The
/// default is Vanilla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StructureSearchSettings {
    /// Exploration maps search their structure; `false`: as if none were found.
    pub treasure_maps: bool,
    /// Cartographer maps may lead to structures other maps lead to.
    pub trade_maps_find_discovered: bool,
    /// Loot table maps may lead to discovered structures; `None`: as the table says.
    pub loot_maps_find_discovered: Option<bool>,
    /// Fed dolphins search treasure.
    pub dolphin_treasure: bool,
    /// Searches run beside the tick; what needs one waits for it.
    pub in_background: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WritingSettings {
    /// Most UTF-8 bytes of one saved book page.
    pub book_page_max_bytes: usize,
    /// Most UTF-8 bytes of all pages of a saved or signed book.
    pub book_max_bytes: usize,
    /// Most characters (UTF-16 units) of a sign line.
    pub sign_line_max_length: usize,
}

/// Rules and budgets of a world's simulation.
#[derive(Clone, Debug)]
pub struct LevelSettings {
    /// The UUID plugins know the world by (Bukkit's `World.getUID`).
    pub uid: u128,
    /// Scheduled block ticks run per tick (Vanilla: 65536).
    pub max_block_ticks: usize,
    /// Scheduled fluid ticks run per tick (Vanilla: 65536).
    pub max_fluid_ticks: usize,
    /// Chained neighbour updates before the rest is skipped (`max-chained-neighbor-updates`);
    /// negative means unlimited.
    pub max_chained_neighbor_updates: i32,
    /// `randomTickSpeed` game rule.
    pub random_tick_speed: i32,
    /// `waterSourceConversion` game rule.
    pub water_source_conversion: bool,
    /// `lavaSourceConversion` game rule.
    pub lava_source_conversion: bool,
    /// `doTileDrops` game rule (`BLOCK_DROPS`).
    pub block_drops: bool,
    /// `doEntityDrops` game rule (`ENTITY_DROPS`).
    pub entity_drops: bool,
    /// `max_snow_accumulation_height` game rule.
    pub max_snow_accumulation_height: i32,
    /// `fire_spread_radius_around_player` game rule (-1: everywhere).
    pub fire_spread_radius: i32,
    /// `spread_vines` game rule.
    pub spread_vines: bool,
    /// The server's difficulty (`level.getDifficulty()`).
    pub difficulty: crate::rules::Difficulty,
    /// `getOverworldClockTime` (local difficulty), set by the server every tick.
    pub overworld_clock_time: i64,
    /// `getMoonBrightness` of this dimension (`visual/moon_phase`), set by the server every
    /// tick.
    pub moon_brightness: f32,
    /// The dimension's `infiniburn` tag.
    pub infiniburn: crate::state::block::fire::Infiniburn,
    /// The dimension's `fast_lava` attribute (the Nether).
    pub fast_lava: bool,
    /// The dimension's `gameplay/piglins_zombify` attribute (not in the Nether).
    pub piglins_zombify: bool,
    /// The dimension's `gameplay/increased_fire_burnout` attribute (biomes may set it).
    pub increased_fire_burnout: bool,
    /// `tntExplodes` game rule (`TNT_EXPLODES`).
    pub tnt_explodes: bool,
    /// `tnt_explosion_drop_decay` game rule.
    pub tnt_explosion_drop_decay: bool,
    /// `ServerLevel.isSpawningMonsters`: the `spawn_mobs` and `spawn_monsters` game rules.
    pub spawning_monsters: bool,
    /// The dimension has sky light.
    pub has_sky_light: bool,
    /// The dimension's `water_evaporates` attribute (the Nether).
    pub water_evaporates: bool,
    /// The dimension's `snow_golem_melts` attribute (the Nether); biomes override it.
    pub snow_golem_melts: bool,
    /// The bottom of the dimension's clouds (`visual/cloud_height`) where its
    /// `visual/cloud_color` is not transparent (the Overworld), for `Entity.isInClouds`.
    pub cloud_height: Option<f32>,
    /// Fire lights nether portals here (`BaseFireBlock.inPortalDimension`: a world of the
    /// Overworld's or the Nether's level stem, Bukkit's `getTypeKey`).
    pub portal_dimension: bool,
    /// The world is of the End's level stem (Bukkit's `getTypeKey() == LevelStem.END`): End
    /// gateways without an exit make one (`TheEndGatewayBlockEntity.getPortalPosition`).
    pub end_stem: bool,
    /// Exploit switches (D1).
    pub exploits: ExploitSettings,
    /// What the world hides of the items other players see (`anticheat.obfuscation.items`).
    pub item_obfuscation: crate::item_obfuscation::ItemObfuscation,
    /// Anti-Xray hides covered blocks below this height from clients
    /// ([`Level::hides_block`](crate::level::Level::hides_block)); `None` without Anti-Xray.
    pub hidden_below: Option<i32>,
    /// Book and sign limits.
    pub writing: WritingSettings,
    /// Switches of the structure searches in the tick.
    pub structure_searches: StructureSearchSettings,
    /// Ticks a hopper waits after moving an item (`HopperBlockEntity.MOVE_ITEM_SPEED`, 8).
    pub hopper_transfer_cooldown: i32,
    /// Ticks a hopper waits after finding nothing to move (Vanilla 1: every tick).
    pub hopper_check_cooldown: i32,
    /// `performance.hoppers.sleep`: hoppers whose last attempt moved nothing skip the
    /// attempts until something they read changes (results as in Vanilla).
    pub hopper_sleep: bool,
    /// Report partial player pickups to observers and statistics.
    pub report_partial_pickups: bool,
    /// `hunger.invulnerable-heal-exhaustion`: invulnerable players spend exhaustion when they
    /// heal naturally (Vanilla); `false` skips it like Paper's `causeFoodExhaustion`.
    pub invulnerable_heal_exhaustion: bool,
    /// `movement.dismount-releases-sneak`: a player getting off a vehicle with the sneak key
    /// lets go of it (Paper); `false` keeps it down (Vanilla).
    pub dismount_releases_sneak: bool,
    /// Radius of the experience orb merge scan (Vanilla 0.5).
    pub xp_merge_radius: f64,
    /// `performance.chunks.dragon-arena-in-background`: the dragon fight waits for its arena
    /// chunks instead of loading them while the tick waits (Vanilla's `isArenaLoaded`).
    pub dragon_arena_in_background: bool,
    /// The difficulty is peaceful (set by the server every tick).
    pub peaceful: bool,
    /// `spawnWardens` game rule (set by the server every tick).
    pub spawn_wardens: bool,
    /// `command_blocks_work` game rule (`isCommandBlockEnabled`).
    pub command_blocks_work: bool,
    /// `max_command_sequence_length` game rule (chain command blocks).
    pub max_command_sequence_length: i32,
    /// `send_command_feedback` game rule (new command blocks track their output).
    pub send_command_feedback: bool,
    /// `mobGriefing` game rule (`MOB_GRIEFING`).
    pub mob_griefing: bool,
    /// `universal_anger` game rule.
    pub universal_anger: bool,
    /// `projectiles_can_break_blocks` game rule.
    pub projectiles_can_break_blocks: bool,
    /// `block_explosion_drop_decay` game rule.
    pub block_explosion_drop_decay: bool,
    /// `mob_explosion_drop_decay` game rule.
    pub mob_explosion_drop_decay: bool,
    /// `players_sleeping_percentage` game rule.
    pub players_sleeping_percentage: i32,
    /// The dimension's `gameplay/bed_rule` attribute.
    pub bed_rule: crate::state::block::bed::BedRule,
    /// The dimension's `gameplay/straw_bed_rule` attribute.
    pub straw_bed_rule: crate::state::block::bed::BedRule,
    /// The dimension's `gameplay/respawn_anchor_works` attribute (the Nether).
    pub respawn_anchor_works: bool,
    /// The dimension, e.g. `minecraft:overworld`.
    pub dimension: String,
    /// Spawn protection of this world (set by the server every tick).
    pub spawn_protection: SpawnProtection,
    /// Paper's void damage settings of this world (plugins change them).
    pub void_damage: VoidDamage,
}

/// Paper's void damage of a world (`isVoidDamageEnabled`, `getVoidDamageAmount`,
/// `getVoidDamageMinBuildHeightOffset`): the default is Vanilla's (4 damage per tick from 64
/// blocks below the lowest block).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoidDamage {
    /// Whether living entities below the world take damage.
    pub enabled: bool,
    /// The damage per tick.
    pub amount: f32,
    /// Where it starts, relative to the world's lowest block.
    pub offset: f64,
}

/// `isUnderSpawnProtection` of a world: the square around the world spawn that players other
/// than operators may not change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpawnProtection {
    /// Centre x, centre z and radius in blocks; `None` when it is off in this world.
    pub area: Option<(i32, i32, i32)>,
    /// The operators among the world's players (exempt).
    pub operators: Vec<EntityId>,
}
