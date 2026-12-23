//! The settings of a level: game rules taken from the configuration, exploit fixes and spawn
//! protection.

use hybrid_base::BlockPos;
use hybrid_data::names;
use hybrid_world::entity::EntityId;

pub use crate::state::level::settings::{
    ExploitSettings, LevelSettings, SpawnProtection, StructureSearchSettings, VoidDamage,
    WritingSettings,
};

impl Default for StructureSearchSettings {
    fn default() -> Self {
        StructureSearchSettings {
            treasure_maps: true,
            trade_maps_find_discovered: false,
            loot_maps_find_discovered: None,
            dolphin_treasure: true,
            in_background: false,
        }
    }
}

impl StructureSearchSettings {
    /// Whether an exploration map skips structures other maps lead to: `table` is the map
    /// function's `skip_existing_chunks`, `trade` tells a cartographer's offer.
    pub fn skip_known(&self, table: bool, trade: bool) -> bool {
        if trade {
            table && !self.trade_maps_find_discovered
        } else {
            self.loot_maps_find_discovered.map_or(table, |find| !find)
        }
    }
}

impl WritingSettings {
    /// Whether these pages stay within the book limits.
    pub fn book_fits(&self, pages: &[String]) -> bool {
        let page_ok =
            |p: &String| self.book_page_max_bytes == 0 || p.len() <= self.book_page_max_bytes;
        let total = pages
            .iter()
            .map(String::len)
            .fold(0usize, usize::saturating_add);
        pages.iter().all(page_ok) && (self.book_max_bytes == 0 || total <= self.book_max_bytes)
    }

    /// `line` cut to the sign line limit.
    pub fn cut_sign_line(&self, line: &mut String) {
        if self.sign_line_max_length == 0 || line.len() <= self.sign_line_max_length {
            return;
        }
        let mut units = 0usize;
        let end = line
            .char_indices()
            .find(|(_, c)| {
                units = units.saturating_add(c.len_utf16());
                units > self.sign_line_max_length
            })
            .map_or(line.len(), |(i, _)| i);
        line.truncate(end);
    }
}

impl Default for ExploitSettings {
    fn default() -> Self {
        ExploitSettings {
            tnt_duplication: true,
            carpet_duplication: true,
            rail_duplication: true,
            headless_pistons: true,
            break_unbreakable_blocks: true,
            string_duplication: true,
            gravity_block_duplication: true,
        }
    }
}

impl Default for VoidDamage {
    fn default() -> Self {
        VoidDamage {
            enabled: true,
            amount: 4.0,
            offset: -64.0,
        }
    }
}

impl VoidDamage {
    /// The damage a living entity at height `y` takes in a world whose lowest block is
    /// `min_y`, `None` above the threshold (`LivingEntity.onBelowWorld` from
    /// `Entity.checkBelowWorld`).
    pub fn damage_at(&self, y: f64, min_y: i32) -> Option<f32> {
        (self.enabled && y < f64::from(min_y) + self.offset).then_some(self.amount)
    }
}

impl SpawnProtection {
    /// Whether `player` may not change the block at `pos`.
    pub fn protects(&self, player: EntityId, pos: BlockPos) -> bool {
        let Some((x, z, radius)) = self.area else {
            return false;
        };
        if self.operators.contains(&player) {
            return false;
        }
        let dx = pos.x.saturating_sub(x).saturating_abs();
        let dz = pos.z.saturating_sub(z).saturating_abs();
        dx.max(dz) <= radius
    }
}

impl Default for LevelSettings {
    fn default() -> Self {
        LevelSettings {
            uid: 0,
            max_block_ticks: 65536,
            max_fluid_ticks: 65536,
            max_chained_neighbor_updates: 1_000_000,
            random_tick_speed: 3,
            water_source_conversion: true,
            lava_source_conversion: false,
            block_drops: true,
            entity_drops: true,
            max_snow_accumulation_height: 1,
            fire_spread_radius: 128,
            spread_vines: true,
            difficulty: crate::rules::Difficulty::Normal,
            overworld_clock_time: 0,
            moon_brightness: 1.0,
            infiniburn: crate::block::fire::Infiniburn::Overworld,
            fast_lava: false,
            piglins_zombify: true,
            increased_fire_burnout: false,
            tnt_explodes: true,
            tnt_explosion_drop_decay: false,
            spawning_monsters: true,
            has_sky_light: true,
            water_evaporates: false,
            snow_golem_melts: false,
            cloud_height: Some(192.33),
            portal_dimension: true,
            end_stem: false,
            exploits: ExploitSettings::default(),
            item_obfuscation: crate::item_obfuscation::ItemObfuscation::default(),
            writing: WritingSettings::default(),
            structure_searches: StructureSearchSettings::default(),
            hopper_transfer_cooldown: 8,
            hopper_check_cooldown: 1,
            hopper_sleep: true,
            hidden_below: None,
            report_partial_pickups: false,
            invulnerable_heal_exhaustion: true,
            dismount_releases_sneak: false,
            xp_merge_radius: 0.5,
            dragon_arena_in_background: false,
            peaceful: false,
            spawn_wardens: true,
            command_blocks_work: true,
            max_command_sequence_length: 65536,
            send_command_feedback: true,
            mob_griefing: true,
            universal_anger: false,
            projectiles_can_break_blocks: true,
            spawn_protection: SpawnProtection::default(),
            void_damage: VoidDamage::default(),
            block_explosion_drop_decay: true,
            mob_explosion_drop_decay: true,
            players_sleeping_percentage: 100,
            bed_rule: crate::block::bed::BedRule::can_sleep_when_dark(),
            straw_bed_rule: crate::block::bed::BedRule::destroy_on_leave(),
            respawn_anchor_works: false,
            dimension: names::dimension::OVERWORLD.to_owned(),
        }
    }
}

impl LevelSettings {
    /// Takes the simulation's game rules from `rules`.
    pub fn apply_game_rules(&mut self, rules: &crate::rules::GameRules) {
        use crate::rules::Rule;
        // Resolved once: this runs every tick in every world.
        static NAMED: std::sync::OnceLock<[Option<Rule>; 13]> = std::sync::OnceLock::new();
        let named = NAMED.get_or_init(|| {
            [
                "random_tick_speed",
                "water_source_conversion",
                "lava_source_conversion",
                "block_drops",
                "tnt_explodes",
                "tnt_explosion_drop_decay",
                "entity_drops",
                "max_snow_accumulation_height",
                "fire_spread_radius_around_player",
                "spread_vines",
                "mob_griefing",
                "projectiles_can_break_blocks",
                "players_sleeping_percentage",
            ]
            .map(Rule::by_name)
        });
        let [
            random_tick_speed,
            water_source_conversion,
            lava_source_conversion,
            block_drops,
            tnt_explodes,
            tnt_explosion_drop_decay,
            entity_drops,
            max_snow_accumulation_height,
            fire_spread_radius,
            spread_vines,
            mob_griefing,
            projectiles_can_break_blocks,
            players_sleeping_percentage,
        ] = named.map(|rule| rule.map(|r| rules.get(r)));
        if let Some(v) = random_tick_speed {
            self.random_tick_speed = v;
        }
        if let Some(v) = water_source_conversion {
            self.water_source_conversion = v != 0;
        }
        if let Some(v) = lava_source_conversion {
            self.lava_source_conversion = v != 0;
        }
        if let Some(v) = block_drops {
            self.block_drops = v != 0;
        }
        if let Some(v) = tnt_explodes {
            self.tnt_explodes = v != 0;
        }
        if let Some(v) = tnt_explosion_drop_decay {
            self.tnt_explosion_drop_decay = v != 0;
        }
        self.spawning_monsters = rules.bool(Rule::SPAWN_MOBS) && rules.bool(Rule::SPAWN_MONSTERS);
        if let Some(v) = entity_drops {
            self.entity_drops = v != 0;
        }
        if let Some(v) = max_snow_accumulation_height {
            self.max_snow_accumulation_height = v;
        }
        if let Some(v) = fire_spread_radius {
            self.fire_spread_radius = v;
        }
        if let Some(v) = spread_vines {
            self.spread_vines = v != 0;
        }
        self.command_blocks_work = rules.bool(Rule::COMMAND_BLOCKS_WORK);
        self.max_command_sequence_length = rules.get(Rule::MAX_COMMAND_SEQUENCE_LENGTH);
        self.send_command_feedback = rules.bool(Rule::SEND_COMMAND_FEEDBACK);
        if let Some(v) = mob_griefing {
            self.mob_griefing = v != 0;
        }
        self.universal_anger = rules.bool(Rule::UNIVERSAL_ANGER);
        if let Some(v) = projectiles_can_break_blocks {
            self.projectiles_can_break_blocks = v != 0;
        }
        self.block_explosion_drop_decay = rules.bool(Rule::BLOCK_EXPLOSION_DROP_DECAY);
        self.mob_explosion_drop_decay = rules.bool(Rule::MOB_EXPLOSION_DROP_DECAY);
        if let Some(v) = players_sleeping_percentage {
            self.players_sleeping_percentage = v;
        }
    }
}
