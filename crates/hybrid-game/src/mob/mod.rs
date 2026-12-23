//! Mobs and animals (`Mob`, `PathfinderMob`, `Monster`, `Animal`): their kind data, the
//! living entity tick in Vanilla's order (`Entity.baseTick`, `LivingEntity.aiStep`,
//! `Mob.serverAiStep`), movement physics, path finding, goals, combat and natural spawning.
//!
//! A mob tick works on the world's [`Entities`] taken out of the [`Level`] (the level stays
//! readable for blocks and light); what changes blocks (explosions, a sheep eating grass) is
//! queued as a [`WorldAction`] and applied by the world right after that mob's tick.

pub(crate) mod activation;
pub(crate) mod age_lock;
pub(crate) mod animal;
pub(crate) mod arrow_pickup;
pub(crate) mod attack;
pub(crate) mod boss;
pub(crate) mod brain;
pub(crate) mod combat;
pub(crate) mod common;
pub(crate) mod consume;
pub(crate) mod conversion;
mod cut_watch;
pub(crate) mod entity_nbt;
pub(crate) mod equipment;
pub(crate) mod fam;
pub(crate) mod goals;
pub(crate) mod golem_build;
pub(crate) mod item_components;
pub(crate) mod kinds;
pub(crate) mod living;
pub(crate) mod missile;
pub(crate) mod movement;
pub(crate) mod nav;
pub(crate) mod nbt;
use crate::actions::{ArmorStand, Game, RidingActions};
use hybrid_data::names;

pub(crate) use crate::nearby;
pub(crate) mod path;
pub(crate) use crate::physics;
pub(crate) mod projectile;
pub(crate) mod randompos;
pub(crate) mod spawn;
pub(crate) mod steps;
pub(crate) mod structures;
pub(crate) mod supporting;
pub use supporting::set_on_ground;
pub(crate) mod tame;
pub(crate) mod teleport;
pub(crate) mod variants;

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};

use hybrid_data::entity::{ATTRIBUTES, EntityTypeId};

use hybrid_world::entity::{EntityId, NetworkIds, NewEntity, Rotation};

use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::damage::DamageKind;
use crate::survival::blocks::FluidContact;

pub use fam::Family;
pub use fam::undead::cubes::Archetypes as SulfurArchetypes;
pub use fam::undead::zombies::is_zombie;
pub use hybrid_world::entity::Dimensions;
pub use kinds::Kind;

mod tick_access;
mod world_action;

pub use activation::{
    Activation, ActivationSettings, Decision, Dynamic, WakeUp, age as activation_age,
};
pub use animal::{
    Interaction, can_use_slot, chest_vehicle_opened, held, interact_on, item_picked_up,
};
pub use arrow_pickup::take as arrow_pickup_take;
pub use attack::{
    PacketAttack, SavedPose, attack_strength_delay, attack_strength_scale,
    equipment as attack_equipment, facts as attack_facts, hit_block_effects, player_attack,
    step_player_hurt, survival_attack_strength, with_attack_pose,
};
pub use boss::dragon::crystal::kill_crystal;
pub use boss::dragon::fight::{DragonFight, PluginAct, use_end_crystal};
pub use boss::dragon::{kill as dragon_kill, part_of, podium_origin};
pub use boss::guardian::{GuardianGoal, is_guardian, laser_ticks, set_laser_ticks};
pub use boss::special::{
    SpecialData, apply as special_apply, is_special_kind, tick as special_tick,
};
pub use boss::warden::disturb;
pub use boss::wither::{
    WitherGoal, bar_seed, check_spawn, is_wither_skull, plugin_bar, sweep_boss_bars,
};
pub use brain::behavior::swing as behavior_swing;
pub use brain::{MemValue, MemoryType, brain};
pub use combat::{
    MobHurt, attacker_name, blame_and_die, combat_tracker, custom_name_of, entity_source,
    hurt as combat_hurt, mob_attack, own_type_name_key, source_names,
};
pub use common::{CommonGoal, target_anger_on_load, tell_neutral_mobs_player_died};
pub use entity_nbt::{
    get_float as nbt_get_float, get_int as nbt_get_int, last_hurt_by_mob_uuid, load_base,
    motion as nbt_motion, rotation as nbt_rotation, save_full as nbt_save_full, vec3 as nbt_vec3,
};
pub use equipment::{save_equipment, tracking_update};
pub use fam::brainy::armadillo::{is_scared as armadillo_is_scared, roll_out, roll_up};
pub use fam::brainy::piglin::anger_nearby_piglins;
pub use fam::brainy::sniffer::{
    calculate_dig_position, can_dig_here, explore as sniffer_explore, explored_positions,
    transition_to,
};
pub use fam::brainy::{state as brainy_state, state_mut as brainy_state_mut};
pub use fam::classic::{creeper, creeper_mut, enderman};
pub use fam::companion::llama::leave_caravan;
pub use fam::companion::panda::{PandaState, is_scared as panda_is_scared};
pub use fam::companion::{st as companion_st, st_mut as companion_st_mut};
pub use fam::illager::patrol::{PatrolInput, PatrolSpawner, patrol_spawner_tick};
pub use fam::illager::witch::drink as witch_drink;
pub use fam::illager::{is_raider, st as illager_st, st_mut as illager_st_mut};
pub use fam::mount::allay::{allay, duplicate_allay, force_dancing, set_jukebox_playing};
pub use fam::mount::copper_golem::{GolemState, Weather, golem, golem_mut};
pub use fam::mount::creaking::{
    activate as creaking_activate, creaking, deactivate as creaking_deactivate,
};
pub use fam::mount::wind::explode_now;
pub use fam::plugin_state;
pub use fam::shear::{ready as shear_ready, shear};
pub use fam::undead::cubes::{
    can_explode, ignite as cubes_ignite, set_sulfur_fuse, sulfur_fuse, swallow as cubes_swallow,
};
pub use fam::undead::phantom::{PhantomSpawner, phantom_spawner_tick};
pub use fam::undead::set_baby;
pub use fam::undead::skeletons::powder_snow_ticks;
pub use fam::village::ai::prepare_villager_beds;
pub use fam::village::conversions::zombify as conversions_zombify;
pub use fam::village::merchant::{
    OpenTradeError, offers_of, open_for_plugin, open_named_trade, restock as merchant_restock,
    set_offers_in_level, set_unhappy, update_demand, update_trades,
};
pub use fam::village::state as village_state;
pub use fam::village::trader::spawner::{
    TraderData, TraderInput, TraderSpawner, tick as spawner_tick,
};
pub use fam::village::villager::{
    start_sleeping, stop_sleeping, vs as villager_vs, vs_mut as villager_vs_mut,
};
pub use fam::wildlife::bee::enter_hive;
pub use fam::wildlife::ender_pearl::{
    DIMENSION_TAG, TICKET_RADIUS, TICKET_TICKS, arrived as ender_pearl_arrived,
    land as ender_pearl_land, land_after, spawn_saved, take_owned,
};
pub use fam::wildlife::eye_of_ender::signal_to;
pub use fam::wildlife::fish::max_school_size;
pub use fam::wildlife::{st as wildlife_st, st_mut as wildlife_st_mut};
pub use fam::{FamGoal, SpawnContext, SpawnReason, perform_ranged_attack};
pub use goals::plugin as plugin_goals;
pub use goals::{Goal, MeleeKind, Slot};
pub use item_components::{class_components, entity_component};
pub use kinds::{
    FarmClimate, experience_reward, explode_creeper, finalize_spawn, max_head_x_rot,
    mob_dimensions, teleport_randomly, teleport_towards,
};
pub use living::sun_burn::is_sun_burn_tick;
pub use living::{
    FluidTracking, check_despawn_idle, despawns_in_peaceful, fluid_currents, player_ai_step_end,
    player_touch_area,
};
pub use missile::{
    MissileData, MissileKind, apply as missile_apply, is_missile_kind, resolve_owner,
    tick as missile_tick,
};
pub use movement::{MoveGoal, RemoveSounds};
pub use nav::{create_path_to, move_to_pos};
pub use nbt::{
    apply_arrow, apply_boat, apply_minecart, apply_mob, apply_orb, component_tag, load_mob,
    tag_component, uuid_of,
};
pub use path::{Path, PathType};
pub use physics::{
    Blocks, Collider, block_boxes, border_boxes, clip, collide, collision_offset,
    contains_any_liquid, fluid_shape_height, moved_shape, no_collision, shape_offset,
};
pub use projectile::plugin_hit::{plugin_can_hit, plugin_hit, splash_now};
pub use projectile::{
    StuckArrows, aabb_clip, is_arrow_kind, run_projectile_spawned, skeleton_shoot, tick_arrow,
    try_pickup,
};
#[cfg(feature = "embedding")]
pub use spawn::retire;
pub use spawn::{
    BiomeSpawns, CatSpawner, Category, GeneratedMobs, PreparedMob, SpawnEntry, SpawnInput,
    SpawnLimits, SpawnTable, Spawner, StructureOverride, allowed_in_peaceful, cat_spawner_tick,
    due_categories, install_table, prepare_mob, region_random_factory, spawn_for_chunk_generation,
    tick as spawn_tick, tick_tiled,
};
pub use structures::{StructureIndex, chunk_structures};
pub use tame::{
    bind_player_mobs, drop_leash, knot_interact, leash_holder, new_knot, set_leashed_to,
    tick_leashes,
};
pub use variants::Variants;
pub use world_action::*;

pub use crate::state::callback::Tick;
pub use crate::state::context::MobContext;
pub use crate::state::environment::Environment;
pub use crate::state::mob::{Attrs, MobData, MobSettings};
pub use crate::state::motion::LeashRef;

impl Attrs {
    /// The default attribute values of an entity type.
    pub fn of(kind: EntityTypeId) -> Attrs {
        let value = |name: &str| type_attribute(kind, name);
        Attrs {
            max_health: value(names::attribute::MAX_HEALTH),
            movement_speed: value(names::attribute::MOVEMENT_SPEED),
            flying_speed: value(names::attribute::FLYING_SPEED),
            follow_range: value(names::attribute::FOLLOW_RANGE),
            attack_damage: value(names::attribute::ATTACK_DAMAGE),
            attack_knockback: value(names::attribute::ATTACK_KNOCKBACK),
            armor: value(names::attribute::ARMOR),
            armor_toughness: value(names::attribute::ARMOR_TOUGHNESS),
            knockback_resistance: value(names::attribute::KNOCKBACK_RESISTANCE),
            step_height: value(names::attribute::STEP_HEIGHT),
            jump_strength: value(names::attribute::JUMP_STRENGTH),
            gravity: value(names::attribute::GRAVITY),
            safe_fall_distance: value(names::attribute::SAFE_FALL_DISTANCE),
            fall_damage_multiplier: value(names::attribute::FALL_DAMAGE_MULTIPLIER),
            water_movement_efficiency: value(names::attribute::WATER_MOVEMENT_EFFICIENCY),
            movement_efficiency: value(names::attribute::MOVEMENT_EFFICIENCY),
            friction_modifier: value(names::attribute::FRICTION_MODIFIER),
            air_drag_modifier: value(names::attribute::AIR_DRAG_MODIFIER),
            explosion_knockback_resistance: value(names::attribute::EXPLOSION_KNOCKBACK_RESISTANCE),
        }
    }
}

/// The default value of the attribute `name` for the entity type `kind` (its
/// `createAttributes`, else the attribute's default; 0 for an unknown attribute).
pub fn type_attribute(kind: EntityTypeId, name: &str) -> f64 {
    let Some(id) = ATTRIBUTES.iter().position(|a| a.name == name) else {
        return 0.0;
    };
    kind.info()
        .attributes
        .iter()
        .find(|(a, _)| usize::from(*a) == id)
        .map_or(ATTRIBUTES[id].default, |&(_, v)| v)
}

/// `getAttributeValue(TEMPT_RANGE)` of a mob of `kind` (10, happy ghasts 16, sulfur cubes 8),
/// read from the type data once.
pub fn tempt_range(kind: EntityTypeId) -> f64 {
    static RANGES: std::sync::OnceLock<Box<[f64]>> = std::sync::OnceLock::new();
    let ranges = RANGES.get_or_init(|| {
        (0..hybrid_data::entity::ENTITY_TYPES.len())
            .map(|i| {
                let id = EntityTypeId(u16::try_from(i).unwrap_or(u16::MAX));
                type_attribute(id, names::attribute::TEMPT_RANGE)
            })
            .collect()
    });
    ranges.get(usize::from(kind.0)).copied().unwrap_or(10.0)
}

/// The `SimpleContainer` of a mob that has one (`InventoryCarrier`), as `getSlot(300 + i)`
/// reaches it: villagers, wandering traders and piglins (8 slots), pillagers (5), allays (1).
pub fn inventory(m: &MobData) -> Option<&[crate::item::ItemStack]> {
    static EMPTY: [crate::item::ItemStack; 8] = [const { crate::item::ItemStack::EMPTY }; 8];
    match m.kind {
        Kind::Villager | Kind::WanderingTrader => {
            Some(&fam::village::state(m).merchant.inventory[..])
        }
        Kind::Allay => match fam::mount::state(m) {
            fam::mount::State::Allay(a) => Some(std::slice::from_ref(&a.inventory)),
            _ => Some(&EMPTY[..1]),
        },
        Kind::Piglin => {
            let items = &fam::brainy::state(m).inventory[..];
            Some(if items.is_empty() { &EMPTY } else { items })
        }
        Kind::Pillager => Some(
            fam::illager::st(m)
                .inventory
                .as_deref()
                .map_or(&EMPTY[..5], |i| &i[..]),
        ),
        _ => None,
    }
}

/// [`inventory`], mutably.
pub fn inventory_mut(m: &mut MobData) -> Option<&mut [crate::item::ItemStack]> {
    match m.kind {
        Kind::Villager | Kind::WanderingTrader => {
            Some(&mut fam::village::state_mut(m).merchant.inventory[..])
        }
        Kind::Allay => Some(std::slice::from_mut(
            &mut fam::mount::allay::allay_mut(m).inventory,
        )),
        Kind::Piglin => {
            let items = &mut fam::brainy::state_mut(m).inventory;
            if items.is_empty() {
                items.resize(8, crate::item::ItemStack::EMPTY);
            }
            Some(&mut items[..])
        }
        Kind::Pillager => Some(
            &mut fam::illager::st_mut(m)
                .inventory
                .get_or_insert_with(Default::default)[..],
        ),
        _ => None,
    }
}

/// `getAttributeValue(TEMPT_RANGE)` of `m`: the type's value with the mob's own base value and
/// modifiers (`/attribute`, NBT).
pub fn mob_tempt_range(m: &MobData) -> f64 {
    let base = tempt_range(m.kind.type_id());
    m.effects
        .attribute(crate::effect::attribute::Attribute::TEMPT_RANGE, base)
}

/// `LivingEntity`'s constructor yaw: `random.nextFloat() * 360.0F` (26.4; radians before).
const CONSTRUCTOR_YAW_SCALE: f32 = 360.0;

/// The yaw (and head yaw) `LivingEntity`'s constructor gives a mob created with `seed`: a
/// mob placed with `snapTo(pos, yRot, xRot)` keeps it as its head yaw.
pub fn constructor_y_rot(seed: i64) -> f32 {
    LegacyRandom::new(seed).next_float() * CONSTRUCTOR_YAW_SCALE
}

impl MobData {
    /// A fresh mob of `kind` (`EntityType.create` without `finalizeSpawn`).
    pub fn new(kind: Kind, seed: i64) -> MobData {
        let attrs = Attrs::of(kind.type_id());
        #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
        let health = attrs.max_health as f32;
        let mut mob = MobData {
            kind,
            constructor_y_rot: 0.0,
            random: LegacyRandom::new(seed),
            attrs,
            health,
            tick_count: 0,
            hurt_time: 0,
            damage_cooldown: 0,
            invulnerable_time: 0,
            last_hurt: 0.0,
            death_time: 0,
            dead: false,
            removed: false,
            despawned: false,
            killed: false,
            no_action_time: 0,
            fall_distance: 0.0,
            fire_ticks: 0,
            extinguish_sound_cooldown: 0,
            air: 300,
            ticks_frozen: 0,
            in_powder_snow: false,
            was_in_powder_snow: false,
            y_body_rot: 0.0,
            speed: 0.0,
            xxa: 0.0,
            yya: 0.0,
            zza: 0.0,
            jumping: false,
            no_jump_delay: 0,
            horizontal_collision: false,
            vertical_collision: false,
            supporting: None,
            ground_no_blocks: false,
            fluids: FluidContact::default(),
            stuck_speed: Vec3::ZERO,
            last_damage: None,
            last_damage_cause: None,
            last_hurt_by_player: None,
            last_hurt_by_player_time: 0,
            last_hurt_by_remote: None,
            last_hurt_by_mob: None,
            last_hurt_by_mob_time: 0,
            last_hurt_mob: None,
            persistent: false,
            no_ai: false,
            silent: false,
            persistent_invisible: false,
            location: None,
            ambient_sound_time: 0,
            target: None,
            aggressive: false,
            goals: goals::GoalSelector::default(),
            targets: goals::GoalSelector::default(),
            nav: nav::Navigation::new(attrs.follow_range),
            move_ctl: nav::MoveControl::default(),
            look: nav::LookControl::default(),
            jump: false,
            body: nav::BodyRotation::default(),
            seen: Vec::new(),
            unseen: Vec::new(),
            age: 0,
            in_love: 0,
            baby: false,
            age_locked: false,
            age_lock_timer: 0,
            using_item: -1,
            last_known_pos: None,
            known_speed: Vec3::ZERO,
            stabbed: Vec::new(),
            sheared: crate::state::cut::Tracked::new(false),
            climbing: false,
            goal_path: None,
            // Chickens, cows and pigs start as the temperate variant (registry index 1).
            variant: i32::from(matches!(kind, Kind::Chicken | Kind::Cow | Kind::Pig)),
            sound_variant: kinds::classic_sound_variant(kind),
            xp_reward: 0,
            effects: crate::effect::ActiveEffects::default(),
            absorption: 0.0,
            base_attrs: None,
            last_pos: BlockPos::new(i32::MIN, i32::MIN, i32::MIN),
            boosting: false,
            boost_time: 0,
            boost_total: 0,
            custom_name: None,
            owner: None,
            tame: false,
            order_to_sit: false,
            in_sitting_pose: false,
            love_cause: None,
            forced_age: 0,
            forced_age_timer: 0,
            pending_leash: None,
            equipment: equipment::Equipment::default(),
            can_pick_up_loot: false,
            left_handed: false,
            spawn_bonus: 0.0,
            restrict_center: BlockPos::new(0, 0, 0),
            restrict_radius: -1,
            brain: None,
            ext: fam::classic::new_ext(kind).unwrap_or_default(),
            can_break_doors: false,
            anger_end: -1,
            anger_target: None,
            discard_friction: false,
            move_dist: 0.0,
            next_step: 1.0,
            fly_dist: 0.0,
            next_flap: 1.0,
            crystal_intensity: 0.0,
            last_crystal_tick: 0,
            boss: boss::new_ext(kind),
            active_until: 0,
            boarding_cooldown: 0,
            follow_water_free: false,
        };
        // `Mob.ambientSoundTime` starts at 0; only playing a sound resets it to `-interval`.
        // `LivingEntity`'s constructor turns the entity to a random yaw (`setYRot(random.nextFloat()
        // * 360)`); spawning sets the real rotation afterwards, but the draw stays, and the
        // cubes' move control keeps a direction from it.
        let y_rot = mob.random.next_float() * CONSTRUCTOR_YAW_SCALE;
        mob.constructor_y_rot = y_rot;
        // The draws of field initializers (`eggTime`, `idleAnimationTimeout`).
        match kind {
            Kind::Chicken => {
                let egg_time = mob.random.next_int_bounded(6000) + 6000;
                fam::classic::chicken_mut(&mut mob).egg_time = egg_time;
            }
            Kind::Rabbit => {
                let _ = mob.random.next_int_bounded(40);
            }
            // `Guardian`: `clientSideTailAnimation = random.nextFloat()`.
            Kind::Guardian | Kind::ElderGuardian => {
                let _ = mob.random.next_float();
            }
            _ => {}
        }
        kinds::register_goals(&mut mob);
        // The `FloatGoal` constructor: `getNavigation().setCanFloat(true)`.
        if mob
            .goals
            .slots
            .iter()
            .any(|s| matches!(s.goal, goals::Goal::Float))
        {
            mob.nav.can_float = true;
        }
        fam::undead::cubes::construct_move_yaw(&mut mob, y_rot);
        mob
    }

    /// `getMaxHealth`.
    pub fn max_health(&self) -> f32 {
        #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
        let m = self.attrs.max_health as f32;
        m
    }

    /// `isDeadOrDying`.
    pub fn is_dead_or_dying(&self) -> bool {
        self.health <= 0.0
    }

    /// `hasRestriction`.
    pub fn has_restriction(&self) -> bool {
        self.restrict_radius != -1
    }

    /// `isWithinRestriction(pos)`.
    pub fn is_within_restriction(&self, pos: BlockPos) -> bool {
        if self.restrict_radius == -1 {
            return true;
        }
        let r = f64::from(self.restrict_radius);
        self.restrict_center.dist_sqr(pos) < r * r
    }

    /// `isWithinHome(Vec3)`: measured from the center of the home block.
    pub fn is_within_restriction_at(&self, p: Vec3) -> bool {
        if self.restrict_radius == -1 {
            return true;
        }
        let c = self.restrict_center;
        let dx = f64::from(c.x) + 0.5 - p.x;
        let dy = f64::from(c.y) + 0.5 - p.y;
        let dz = f64::from(c.z) + 0.5 - p.z;
        dx * dx + dy * dy + dz * dz < f64::from(self.restrict_radius * self.restrict_radius)
    }

    /// `getSoundSource`: the kind's, but `HOSTILE` for the killer bunny (`Rabbit`).
    pub fn sound_source(&self) -> hybrid_protocol::packets::play::clientbound::SoundSource {
        if self.kind == Kind::Rabbit && self.variant == fam::companion::rabbit::EVIL {
            return hybrid_protocol::packets::play::clientbound::SoundSource::Hostile;
        }
        self.kind.sound_source()
    }

    /// `isAlive`.
    pub fn is_alive(&self) -> bool {
        !self.removed && self.health > 0.0
    }

    /// `isOnFire` on the server: burning ticks left.
    pub fn is_on_fire(&self) -> bool {
        self.fire_ticks > 0
    }

    /// `getLastDamageSource`: forgotten 40 ticks after the hit.
    pub fn last_damage_source(&self, game_time: i64) -> Option<DamageKind> {
        self.last_damage
            .filter(|&(_, at)| game_time - at <= 40)
            .map(|(k, _)| k)
    }
}

impl Default for Environment {
    fn default() -> Self {
        Environment {
            sky_darken: 0,
            monsters_burn: true,
            thundering: false,
            raining: false,
            has_sky_light: true,
            has_fixed_time: false,
            monster_block_light_limit: 0,
            monster_light_test: (0, 7),
            ambient_light: 0.0,
            has_ceiling: false,
            surface_slime_chance: 0.0,
            day_count: 0,
            world_seed: 0,
            sea_level: 63,
            day_time: 6000,
            bees_stay_in_hive: false,
            creaking_active: false,
            turtle_egg_hatch_chance: 0.002,
            cat_waking_up_gift_chance: 0.0,
            sun_angle: 0.0,
            eyeblossom_open: None,
            nether_portal_spawns_piglins: false,
            can_pillager_patrol_spawn: true,
            positional_attributes: 0,
            varying_attributes: 0,
        }
    }
}

/// `Level.getSeaLevel`: the sea level of the level's generator (63 without one).
pub fn sea_level(level: &crate::state::Level) -> i32 {
    level.climate().map_or(63, |c| c.sea_level)
}

impl Environment {
    /// `updateSkyBrightness` and this tick's dimension values (`getDimensionValue`) of the
    /// attributes the simulation reads, from the installed attribute layers at `inputs`
    /// (unchanged without data): sky darkness, the day timeline's flags and chances, the
    /// weather, and which attributes a biome changes.
    pub fn set_attributes(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        inputs: &crate::level::attributes::LevelEnvironment,
    ) {
        use hybrid_gamedata::environment::attr;
        let (raining, thundering) = inputs.weather.map_or((false, false), |(rain, thunder)| {
            (f64::from(rain) > 0.2, f64::from(thunder) > 0.9)
        });
        self.raining = raining;
        self.thundering = thundering;
        let Some(data) = game_data else {
            return;
        };
        let a = &data.environment;
        inputs.with_sample(None, |at| {
            // `(int)(15.0F - getDimensionValue(SKY_LIGHT_LEVEL))`.
            #[allow(
                clippy::cast_possible_truncation,
                reason = "Java's float to int cast of a value in 0..=15"
            )]
            let sky_darken = (15.0 - a.float_value(attr::SKY_LIGHT_LEVEL, at)) as i32;
            self.sky_darken = sky_darken;
            self.monsters_burn = a.bool_value(attr::MONSTERS_BURN, at);
            self.bees_stay_in_hive = a.bool_value(attr::BEES_STAY_IN_HIVE, at);
            self.creaking_active = a.bool_value(attr::CREAKING_ACTIVE, at);
            self.eyeblossom_open = a.tri_state_value(attr::EYEBLOSSOM_OPEN, at);
            self.nether_portal_spawns_piglins = a.bool_value(attr::NETHER_PORTAL_SPAWNS_PIGLIN, at);
            self.can_pillager_patrol_spawn = a.bool_value(attr::CAN_PILLAGER_PATROL_SPAWN, at);
            self.turtle_egg_hatch_chance = a.float_value(attr::TURTLE_EGG_HATCH_CHANCE, at);
            self.cat_waking_up_gift_chance = a.float_value(attr::CAT_WAKING_UP_GIFT_CHANCE, at);
            self.sun_angle = a.float_value(attr::SUN_ANGLE, at);
            self.surface_slime_chance = a.float_value(attr::SURFACE_SLIME_SPAWN_CHANCE, at);
            self.positional_attributes = a.positional();
            self.varying_attributes = a.positional() | a.time_based();
        });
    }

    /// `Level.isBrightOutside`: never in a dimension with a fixed time.
    pub fn is_bright_outside(&self) -> bool {
        !self.has_fixed_time && self.sky_darken < 4
    }

    /// `Level.isDarkOutside`: false with a fixed time like `isBrightOutside`.
    pub fn is_dark_outside(&self) -> bool {
        !self.has_fixed_time && self.sky_darken >= 4
    }
}

impl Default for MobSettings {
    fn default() -> Self {
        MobSettings {
            path_nodes_per_tick: 0,
            parallel_pathfinding: false,
            activation: activation::ActivationSettings::default(),
            max_entity_collisions: None,
            arrow_despawn_ticks: 1200,
            hard_despawn_range: None,
            soft_despawn_range: 32.0,
            max_tnt_per_tick: None,
            sensor_interval_scale: 1,
            villager_lobotomy: None,
        }
    }
}

impl MobContext {
    /// `discard` of a projectile that hit something (`onHit`, `onHitEntity`): plugins see the
    /// removal cause `HIT`, as on Paper.
    pub fn discard_hit(&mut self, id: EntityId) {
        self.discarded.push(id);
        self.discard_causes
            .insert(id, crate::gameplay_actions::remove_cause::HIT);
    }

    /// Despawns the entities the tick discarded.
    pub fn despawn_removed(
        &mut self,
        level: Option<&crate::state::Level>,
        ents: &mut crate::state::Entities,
    ) {
        use crate::state::entities::LeftBehind;
        for d in std::mem::take(&mut self.discarded) {
            let cause = self
                .discard_causes
                .remove(&d)
                .unwrap_or(crate::gameplay_actions::remove_cause::DISCARD);
            let killed = ents.store.get(d).filter(|_| self.killed.contains(&d));
            let died = killed.map(|e| LeftBehind::Event {
                event: crate::game_events::events().entity_die,
                source: d,
                uuid: e.uuid(),
                at: e.pos(),
                radius: None,
            });
            ents.despawn_in(level, d, cause);
            ents.left_behind.extend(died);
        }
        self.killed.clear();
    }

    /// `ServerLevel.sendParticles(particle, x, y, z, count, xDist, yDist, zDist, speed)`.
    pub fn send_particles(
        &mut self,
        particle: crate::level::particles::Particle,
        pos: Vec3,
        count: i32,
        dist: Vec3,
        speed: f64,
    ) {
        let packet = crate::level::particles::packet(particle, pos, count, dist, speed);
        self.actions.push(WorldAction::Particles(Box::new(packet)));
    }

    /// Resets the per-tick state.
    pub fn begin_tick(&mut self, env: Environment, settings: MobSettings, has_players: bool) {
        self.env = env;
        self.settings = settings;
        self.has_players = has_players;
        self.path_budget = if settings.path_nodes_per_tick == 0 {
            u64::MAX
        } else {
            let base = u64::from(settings.path_nodes_per_tick);
            base + self.paths.take_carry().min(base)
        };
    }
}

pub use crate::physics::DEG_TO_RAD;

/// `Entity.calculateViewVector(xRot, yRot)` with Vanilla's table sine.
pub fn view_vector(x_rot: f32, y_rot: f32) -> Vec3 {
    use hybrid_base::math::{cos, sin};
    let f = x_rot * DEG_TO_RAD;
    let f1 = -y_rot * DEG_TO_RAD;
    let (f2, f3) = (cos(f64::from(f1)), sin(f64::from(f1)));
    let (f4, f5) = (cos(f64::from(f)), sin(f64::from(f)));
    Vec3::new(f64::from(f3 * f4), f64::from(-f5), f64::from(f2 * f4))
}

/// `getViewYRot(1.0F)`: a mob looks along its head (`LivingEntity.yHeadRot`); a player
/// along its body, which `Player.aiStep` copies into its head, and any other entity too.
pub fn view_y_rot(ents: &Entities, id: EntityId, rot: Rotation) -> f32 {
    if ents.mob(id).is_some() {
        rot.y_head_rot
    } else {
        rot.y_rot
    }
}

/// `-((float) Mth.atan2(x, z)) * Mth.RAD_TO_DEG`: the yaw of a direction as the flying mobs
/// compute it, a float product.
pub fn direction_yaw(x: f64, z: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
    let a = hybrid_base::math::atan2(x, z) as f32;
    -a * (180.0 / std::f32::consts::PI)
}

/// `Mth.atan2(y, x) * Mth.RAD_TO_DEG` (the float `57.295776F` widened to double), as every
/// Vanilla entity rotation computes it.
pub fn atan2_deg(y: f64, x: f64) -> f64 {
    hybrid_base::math::atan2(y, x) * f64::from(57.295_776_f32)
}

pub use crate::physics::{is_lava, is_water};

/// `getEyeHeight` of a mob: the type's eye height, scaled for babies; a sleeper's is that of
/// `SLEEPING_DIMENSIONS` (not scaled).
pub fn eye_height(mob: &MobData) -> f64 {
    if mob.kind == Kind::Villager && fam::village::villager::is_sleeping(mob) {
        return f64::from(0.2_f32);
    }
    let eye = unscaled_eye_height(mob);
    // The `minecraft:scale` attribute scales the eye height with the dimensions.
    let scale = crate::effect::attribute_map::scale_of(&mob.effects.modifiers);
    if scale == 1.0 {
        return eye;
    }
    #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
    f64::from(eye as f32 * scale as f32)
}

fn unscaled_eye_height(mob: &MobData) -> f64 {
    if let Some(eye) = fam::mount::camel::eye_height(mob) {
        return f64::from(eye);
    }
    if mob.baby
        && let Some((_, _, eye)) = kinds::baby_dimensions(mob.kind)
    {
        return f64::from(eye);
    }
    let info = mob.kind.type_id().info();
    let scale = fam::size_scale(mob).unwrap_or(if mob.baby { 0.5 } else { 1.0 });
    f64::from(info.eye_height * scale)
}

/// Adds a mob to the entities (`addFreshEntity` without `finalizeSpawn`).
pub fn spawn(
    entities: &mut Entities,
    network_ids: &NetworkIds,
    uuid: u128,
    pos: Vec3,
    rot: Rotation,
    mut mob: MobData,
) -> EntityId {
    fam::created(&mut mob, entities.game_time, entities.day_time);
    // The dragon's eight parts take the ids after its own.
    let network_id = if mob.kind == Kind::EnderDragon {
        network_ids.next_block(9)
    } else {
        network_ids.next()
    };
    let mut new = NewEntity::new(mob.kind.type_id(), network_id, uuid, pos);
    if mob.persistent_invisible {
        new.flags
            .set(hybrid_world::entity::EntityFlags::INVISIBLE, true);
    }
    new.rot = rot;
    let dims = kinds::mob_dimensions(&mob);
    let decor = mob.kind.family() == Family::Decor;
    let id = entities.spawn_mob(new, mob);
    if let Some(mut e) = entities.store.get_mut(id)
        && e.as_ref().dims() != dims
    {
        e.set_dims(dims);
    }
    if decor {
        Game::after_spawn(entities, id);
    }
    id
}

impl std::fmt::Debug for Tick<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tick")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// `Mob.getControllingPassenger` for mob riders: the first passenger of a mob with AI when it
/// is a mob that can control vehicles (not in `#non_controlling_rider`). Player controllers
/// (saddled horses, pigs, striders) are not mobs and never steer through the AI.
pub fn controlling_mob_passenger(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    vehicle: EntityId,
) -> Option<EntityId> {
    let &first = ents.passengers_of(vehicle).first()?;
    if ents.mob(vehicle)?.no_ai {
        return None;
    }
    let rider = ents.mob(first)?;
    let passive = crate::tags::entity_known(
        data,
        rider.kind.type_id(),
        hybrid_data::tags::entity_type::NON_CONTROLLING_RIDER,
    )
    .unwrap_or(matches!(
        rider.kind,
        Kind::Slime | Kind::MagmaCube | Kind::SulfurCube
    ));
    (!passive).then_some(first)
}

/// `hasControllingPassenger`: a player steers `vehicle` or a mob rider does.
pub fn has_controlling_passenger(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    vehicle: EntityId,
) -> bool {
    ents.passengers_of(vehicle)
        .first()
        .is_some_and(|&p| Game::riding_controls(ents, p, vehicle))
        || controlling_mob_passenger(data, ents, vehicle).is_some()
}

/// `getControlledVehicle() instanceof Mob`: the mob vehicle `id` steers.
pub fn controlled_mob_vehicle(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    id: EntityId,
) -> Option<EntityId> {
    let vehicle = ents.vehicle_of(id)?;
    (controlling_mob_passenger(data, ents, vehicle) == Some(id)).then_some(vehicle)
}

/// `getRootVehicle`: the lowest vehicle under `id`, or `id` itself.
pub fn root_vehicle(ents: &Entities, id: EntityId) -> EntityId {
    let mut root = id;
    while let Some(v) = ents.vehicle_of(root) {
        root = v;
    }
    root
}

/// The end of the [`controlled_mob_vehicle`] chain from `id` (`getNavigation` recurses).
pub fn nav_owner(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    id: EntityId,
) -> EntityId {
    let mut owner = id;
    while let Some(v) = controlled_mob_vehicle(data, ents, owner) {
        if v == id {
            break;
        }
        owner = v;
    }
    owner
}

/// Another living entity as a mob sees it.
#[derive(Clone, Copy, Debug)]
pub struct Other {
    pub pos: Vec3,
    pub eye_y: f64,
    pub aabb: Aabb,
    /// `getBbHeight()`.
    pub height: f32,
    pub is_player: bool,
}

/// `getMaxLocalRawBrightness(pos)` with the sky darkened by the time of day and the weather.
pub fn max_local_raw_brightness(level: &Level, env: &Environment, pos: BlockPos) -> i32 {
    let (sky, block) = level.light(pos);
    (sky - env.sky_darken).max(block)
}

/// `LevelReader.getLightLevelDependentMagicValue(pos)`.
pub fn light_magic_value(level: &Level, env: &Environment, pos: BlockPos) -> f32 {
    #[allow(clippy::cast_precision_loss, reason = "Java's primitive cast")]
    let v = max_local_raw_brightness(level, env, pos) as f32 / 15.0;
    let curved = v / (4.0 - 3.0 * v);
    env.ambient_light + (1.0 - env.ambient_light) * curved
}

/// `canSeeSky(pos)`: the sky light at `pos` is at full strength (it passes glass and leaves,
/// unlike the motion blocking heightmap).
pub fn can_see_sky(level: &Level, pos: BlockPos) -> bool {
    level.light(pos).0 >= 15
}

/// One mob tick (`ServerLevel.tickNonPassenger`: `tickCount++`, then `Mob.tick`), with the
/// despawn check before it. `level.entities` is empty during the call; the entities are in `ents`.
pub fn tick(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    let watch = cut_watch::TickWatch::start(ents, env.out, &cx.actions);
    ents.with_ticking_mob(id, |ents| tick_inner(level, ents, env, cx, id));
    watch.finish(ents, env.out, &cx.actions, id);
}

fn tick_inner(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    let mut t = Tick {
        level,
        ents,
        env,
        cx,
        id,
    };
    if !t.exists() {
        return;
    }
    living::check_despawn(&mut t);
    if t.mob_ref().removed || frozen_stand(&mut t) {
        return;
    }
    nav::take_moved_path(&mut t);
    // `commonTick`.
    let m = t.mob();
    if m.invulnerable_time > 0 {
        m.invulnerable_time -= 1;
    }
    m.tick_count += 1;
    // `Entity.rideTick` of a passenger: no motion of its own before the tick, and
    // `LivingEntity.rideTick` resets the fall distance after it.
    let passenger = t.ents.vehicle_of(id).is_some();
    if passenger {
        t.set_velocity(Vec3::ZERO);
    }
    living::tick(&mut t);
    if passenger && t.exists() && t.ents.vehicle_of(id).is_some() {
        t.mob().fall_distance = 0.0;
        // `AbstractSkeleton.rideTick`: a skeleton steering a `PathfinderMob` turns its body
        // with it.
        let kind = t.mob_ref().kind;
        let skeleton = kind == Kind::Skeleton || fam::undead::skeletons::is_skeleton(kind);
        if skeleton
            && let Some(body) = controlled_mob_vehicle(t.level.game_data(), t.ents, id)
                .and_then(|v| t.ents.mob(v))
                .filter(|v| is_pathfinder_mob(v.kind))
                .map(|v| v.y_body_rot)
        {
            t.mob().y_body_rot = body;
        }
    }
}

/// Whether mobs of `kind` are `PathfinderMob`s (every mob but the ghast, the slimes and
/// cubes, the phantom, the bat and the ender dragon).
pub fn is_pathfinder_mob(kind: Kind) -> bool {
    !matches!(
        kind,
        Kind::Ghast
            | Kind::Slime
            | Kind::MagmaCube
            | Kind::SulfurCube
            | Kind::Phantom
            | Kind::Bat
            | Kind::EnderDragon
    )
}

/// The tick of an inactive mob that thinks (`performance.activation-range`, the goal
/// selector throttle): [`activation::age`], then the goal and target selectors choose and tick
/// their goals. Navigation and movement wait for the mob's next full tick. Mobs with a brain
/// only age.
pub fn think(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    let watch = cut_watch::TickWatch::start(ents, env.out, &cx.actions);
    ents.with_ticking_mob(id, |ents| think_inner(level, ents, env, cx, id));
    watch.finish(ents, env.out, &cx.actions, id);
}

fn think_inner(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    let mut t = Tick {
        level,
        ents,
        env,
        cx,
        id,
    };
    if !t.exists() || t.mob_ref().removed {
        return;
    }
    activation::age(t.mob());
    let m = t.mob();
    if m.no_ai || m.brain.is_some() || !m.is_alive() {
        return;
    }
    m.seen.clear();
    m.unseen.clear();
    goals::tick_selector(&mut t, goals::Which::Targets);
    if !t.exists() || t.mob_ref().removed {
        return;
    }
    goals::tick_selector(&mut t, goals::Which::Goals);
}

/// The tick of an armor stand a plugin stopped (`canTick` false): it only counts and dies.
/// False for any other entity, whose tick then runs.
fn frozen_stand(t: &mut Tick<'_, '_>) -> bool {
    if t.ents.paper(t.id).is_none_or(|p| p.ticks) {
        return false;
    }
    t.mob().tick_count += 1;
    if t.mob_ref().is_dead_or_dying() {
        crate::mob::living::tick_death(t);
    }
    true
}

#[cfg(test)]
mod size_tests {
    /// The record every mob carries must not grow unnoticed: state of one kind or family goes
    /// into `MobData::ext` (see [`super::MobData`]). Raise the limit only for state every mob
    /// needs.
    #[test]
    fn mob_data_size() {
        let size = std::mem::size_of::<super::MobData>();
        assert!(
            size <= LIMIT,
            "MobData grew to {size} bytes (limit {LIMIT})"
        );
    }

    /// With the journal cut's change bits of the equipment and `sheared` (every mob's).
    const LIMIT: usize = 1888;
}
