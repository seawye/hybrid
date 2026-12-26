//! The survival state of a player and its logic: `LivingEntity`/`Player`/`ServerPlayer`'s
//! damage, death, regeneration, air, fire, fall damage, exhaustion and experience.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, MobActions};
use hybrid_data::names;

use crate::hook_events::Combuster;
use crate::hooks::LevelFate;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Vec3};
use hybrid_config::GameMode;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    DamageEvent, EntityEvent, PlayerCombatKill, SetExperience, SetHealth, SoundSource,
};
use hybrid_protocol::text::Component;
use hybrid_world::entity::{EntityFlags, EntityId, EntityMut, Pose};

use super::blocks::{self, BlockAccess, FluidContact, Landing};
use super::combat::{self, CombatEntry, CombatTracker, FallLocation, SourceNames};
use super::damage::{DamageKind, DamageSource, tag};
use super::food::{FoodAction, FoodData, exhaustion};
use super::rules::{Difficulty, Rule};
use super::{Effect, play_sound};
use crate::item::EquipmentSlot;
use crate::scoreboard::CriteriaKind;
use crate::state::PlayerData;
use crate::stats::custom;

use crate::advancements::tracking::reset_fall_distance;

/// `Math.round(damage * 10.0F)` of the damage statistics, for damage above 0 and below
/// `Float.MAX_VALUE / 10`.
pub fn damage_stat(damage: f32) -> Option<i32> {
    (damage > 0.0 && damage < 3.402_823_5e37).then(|| (damage * 10.0).round() as i32)
}

/// `Attributes.MAX_HEALTH` of players.
pub const MAX_HEALTH: f32 = 20.0;
/// `Entity.TOTAL_AIR_SUPPLY`.
pub const MAX_AIR: i32 = 300;
/// `Player.getFireImmuneTicks`.
const FIRE_IMMUNE_TICKS: i32 = 20;
/// The player data key of [`Survival::keep_inventory_override`] (not Vanilla's: Vanilla has no
/// such choice, and it ignores the key).
const KEEP_INVENTORY_TAG: &str = "hybrid:keep_inventory";
/// The player data key of [`Survival::death_levels`]: empty for keeping them, else the level, the
/// total experience and the points of the respawn.
const DEATH_LEVELS_TAG: &str = "hybrid:death_levels";
/// `Attributes.SAFE_FALL_DISTANCE`.
const SAFE_FALL_DISTANCE: f64 = 3.0;
/// `getEyeHeight()` of the player in `pose` with its `minecraft:scale`.
fn player_eye(pose: Pose, player: &PlayerData) -> f64 {
    let scale = crate::player_size::scale_of(&player.survival.effects.modifiers);
    crate::player_size::eye_height(pose, scale)
}

/// Entity event ids (`EntityEvent`).
mod ahead;
pub use ahead::{AheadWorld, PlayerAhead};
mod air;
pub mod client_travel;
mod defaults;
mod freeze;
use client_travel::{handle_on_climbable, server_step, travel_motion};
pub(crate) use freeze::freeze_for_ticks;
use freeze::{player_can_freeze, tick_freezing};
pub(crate) mod lend;
pub use lend::{
    LendSpares, PlayerLend, event_world, forget_last_hurt_by_mob, left_world, lend_player, regain,
    with_player,
};
use lend::{apply_item_damage, exhaust_now, fire_stats, lend_world};
pub(crate) use lend::{event_world_if, item_damage, lend_world as lend_event_world};
mod body;
use body::exhaustion_events;
use body::hurt_armor;
use body::update_swimming;
mod direct_death;
use direct_death::player_sound;
mod enchanted;
pub use enchanted::HitFacts;
use enchanted::{immune_to_damage, protection, protection_preview};
mod hurt;
mod kept;
mod totem;
pub mod velocity;
use hurt::{HurtStage, HurtTail, is_invulnerable_to};
pub use hurt::{
    KillCredit, PlayerHurt, hurt, hurt_with, kill_credit, kill_credit_at, kill_credit_name,
    wants_attackers,
};
mod death;
use death::{DeathDrops, combat_packets, die_drops, die_end, die_start, revive};
mod tick;
pub use tick::{
    TickResult, base_tick_after_portal, do_tick_ai, do_tick_base, do_tick_end, main_hand_changed,
    start_swing, tick_entity,
};
mod surroundings;
pub use surroundings::thunder_hit;
use surroundings::{apply_block_effects, enter_portals, update_fluids};
mod moves;
pub(crate) use moves::passenger_fall;
pub use moves::{apply_moves, shelf_mushroom_bounce};
use moves::{emits_movement, movement_emission};
mod travel;
pub use travel::lift_player;
use travel::{
    MoveBlocks, check_supporting, knockback_resistance, player_gravity,
    pos_below_affecting_movement, simulate_travel,
};

pub mod entity_event {
    pub const DEATH: i8 = 3;
    pub const POOF: i8 = 60;
    pub const DROWN_PARTICLES: i8 = 67;
    pub const HONEY_SLIDE: i8 = 54;
}

pub use crate::state::context::Env;
pub use crate::state::survival::player::{
    Abilities, Experience, MoveCollision, MoveRecord, PlayerTime, RespawnConfig, Survival,
};
use crate::state::survival::player::{Recorded, Sent};

impl Default for Abilities {
    fn default() -> Self {
        Abilities {
            invulnerable: false,
            mayfly: false,
            instabuild: false,
            may_build: true,
            flying_speed: 0.05,
            walking_speed: 0.1,
        }
    }
}

impl Abilities {
    /// The default abilities of a game mode.
    pub fn of(mode: GameMode) -> Abilities {
        let mut a = Abilities::default();
        a.update_for(mode);
        a
    }

    /// `GameType.updatePlayerAbilities` without the flying state: the flags of `mode`, the
    /// speeds stay.
    pub fn update_for(&mut self, mode: GameMode) {
        let (invulnerable, mayfly, instabuild) = match mode {
            GameMode::Creative => (true, true, true),
            GameMode::Spectator => (true, true, false),
            GameMode::Survival | GameMode::Adventure => (false, false, false),
        };
        self.invulnerable = invulnerable;
        self.mayfly = mayfly;
        self.instabuild = instabuild;
        // `isBlockPlacingRestricted`.
        self.may_build = matches!(mode, GameMode::Survival | GameMode::Creative);
    }

    /// `Abilities.Packed.CODEC` over `out` (the saved compound keeps its unknown keys).
    pub fn save(&self, flying: bool, mut out: Compound) -> Compound {
        out.insert("invulnerable", Tag::Byte(i8::from(self.invulnerable)));
        out.insert("flying", Tag::Byte(i8::from(flying)));
        out.insert("mayfly", Tag::Byte(i8::from(self.mayfly)));
        out.insert("instabuild", Tag::Byte(i8::from(self.instabuild)));
        out.insert("mayBuild", Tag::Byte(i8::from(self.may_build)));
        out.insert("flySpeed", Tag::Float(self.flying_speed));
        out.insert("walkSpeed", Tag::Float(self.walking_speed));
        out
    }

    /// `Abilities.apply` of a saved `abilities` compound, with the flying state.
    pub fn load(tag: &Compound) -> (Abilities, bool) {
        let d = Abilities::default();
        let speed = |key: &str, default: f32| match tag.get(key) {
            Some(Tag::Float(v)) => *v,
            _ => default,
        };
        (
            Abilities {
                invulnerable: tag.get_bool_or("invulnerable", d.invulnerable),
                mayfly: tag.get_bool_or("mayfly", d.mayfly),
                instabuild: tag.get_bool_or("instabuild", d.instabuild),
                may_build: tag.get_bool_or("mayBuild", d.may_build),
                flying_speed: speed("flySpeed", d.flying_speed),
                walking_speed: speed("walkSpeed", d.walking_speed),
            },
            tag.get_bool_or("flying", false),
        )
    }
}

impl PlayerTime {
    /// `getPlayerTime` over the ticks of the world's default clock: a fixed time counts from
    /// the start of the day (`clock - clock % 24000`, Java's remainder, so a negative clock
    /// rounds toward zero). The 24000 is the plugin API's fixed day, not the clock's timeline
    /// period (`ServerPlayer.getPlayerTime` of the plugin servers does the same).
    pub fn ticks(self, clock: i64) -> i64 {
        if self.relative {
            clock.wrapping_add(self.offset)
        } else {
            clock
                .wrapping_sub(clock.wrapping_rem(24_000))
                .wrapping_add(self.offset)
        }
    }

    /// `packet` with this time on the world's default clock `clock`: a fixed time stands still.
    pub fn apply(
        self,
        packet: &hybrid_protocol::packets::play::clientbound::SetTime,
        clock: Option<usize>,
    ) -> hybrid_protocol::packets::play::clientbound::SetTime {
        let mut out = packet.clone();
        for c in &mut out.clocks {
            if usize::try_from(c.clock).ok() == clock {
                c.total_ticks = self.ticks(c.total_ticks);
                if !self.relative {
                    c.rate = 0.0;
                }
            }
        }
        out
    }
}

impl Experience {
    /// `getXpNeededForNextLevel`.
    pub fn needed_for_next_level(&self) -> i32 {
        if self.level >= 30 {
            112 + (self.level - 30) * 9
        } else if self.level >= 15 {
            37 + (self.level - 15) * 5
        } else {
            7 + self.level * 2
        }
    }

    /// `giveExperienceLevels` (without the level-up sound).
    pub fn give_levels(&mut self, amount: i32) {
        if amount != 0 {
            self.resend = true;
        }
        self.level = self.level.saturating_add(amount);
        if self.level < 0 {
            self.level = 0;
            self.progress = 0.0;
            self.total = 0;
        }
    }

    /// `giveExperiencePoints`.
    pub fn give_points(&mut self, points: i32) {
        self.give_points_with(points, &mut |_| {});
    }

    /// `giveExperiencePoints` calling `level_up` with the new level of every level gained.
    pub fn give_points_with(&mut self, points: i32, level_up: &mut dyn FnMut(i32)) {
        if points != 0 {
            self.resend = true;
        }
        self.progress += points as f32 / self.needed_for_next_level() as f32;
        self.total = self.total.saturating_add(points).max(0);
        while self.progress < 0.0 {
            let remaining = self.progress * self.needed_for_next_level() as f32;
            if self.level > 0 {
                self.give_levels(-1);
                self.progress = 1.0 + remaining / self.needed_for_next_level() as f32;
            } else {
                self.give_levels(-1);
                self.progress = 0.0;
            }
        }
        while self.progress >= 1.0 {
            self.progress = (self.progress - 1.0) * self.needed_for_next_level() as f32;
            self.give_levels(1);
            level_up(self.level);
            self.progress /= self.needed_for_next_level() as f32;
        }
    }

    /// `onEnchantmentPerformed`: takes `cost` levels and sets the new enchantment seed.
    pub fn enchantment_performed(&mut self, cost: i32, seed: i32) {
        self.level = self.level.saturating_sub(cost);
        if self.level < 0 {
            self.level = 0;
            self.progress = 0.0;
            self.total = 0;
        }
        self.seed = seed;
        self.resend = true;
    }
}

impl Default for Sent {
    fn default() -> Self {
        Sent {
            health: -1.0e8,
            food: -99_999_999,
            saturation_zero: false,
            exp: -99_999_999,
            effects: false,
        }
    }
}

impl Default for Recorded {
    fn default() -> Self {
        Recorded {
            // Java's `Float.MIN_VALUE`.
            health: f32::from_bits(1),
            food: i32::MIN,
            air: i32::MIN,
            armor: i32::MIN,
            experience: i32::MIN,
            level: i32::MIN,
        }
    }
}

impl RespawnConfig {
    /// `RespawnConfig.CODEC`; `None` when a field is missing or out of range.
    pub fn load(data: &Compound) -> Option<RespawnConfig> {
        let (Some(Tag::String(dimension)), Some(Tag::IntArray(pos))) =
            (data.get("dimension"), data.get("pos"))
        else {
            return None;
        };
        let [x, y, z] = pos.as_slice() else {
            return None;
        };
        let yaw = float(data, "yaw").filter(|v| (-180.0..=180.0).contains(v))?;
        let pitch = float(data, "pitch").filter(|v| (-90.0..=90.0).contains(v))?;
        Some(RespawnConfig {
            dimension: dimension.clone(),
            pos: BlockPos::new(*x, *y, *z),
            yaw,
            pitch,
            forced: data.get_bool_or("forced", false),
        })
    }

    /// The saved compound.
    pub fn save(&self) -> Compound {
        let mut out = Compound::with_capacity(5);
        out.insert("dimension", Tag::String(self.dimension.clone()));
        out.insert(
            "pos",
            Tag::IntArray(vec![self.pos.x, self.pos.y, self.pos.z]),
        );
        out.insert("yaw", Tag::Float(self.yaw));
        out.insert("pitch", Tag::Float(self.pitch));
        if self.forced {
            out.insert("forced", Tag::Byte(1));
        }
        out
    }
}

impl Env<'_> {
    /// This environment for a while with `lend` as its lent world ([`lend_player`]).
    pub fn with_lend<'b>(&'b mut self, lend: &'b mut PlayerLend<'b>) -> Env<'b> {
        Env {
            types: self.types,
            data: self.data,
            level: self.level,
            seeds: self.seeds,
            facts: self.facts,
            blocks: self.blocks,
            rules: self.rules,
            difficulty: self.difficulty,
            game_time: self.game_time,
            min_y: self.min_y,
            void_damage: self.void_damage,
            invulnerable_heal_exhaustion: self.invulnerable_heal_exhaustion,
            logical_height: self.logical_height,
            dimension: self.dimension,
            raining_at: self.raining_at,
            border: self.border,
            enter_gateway: &mut *self.enter_gateway,
            random: &mut *self.random,
            out: &mut *self.out,
            hooks: self.hooks,
            hook_world: self.hook_world,
            lend: Some(lend),
            display_name: self.display_name,
            entity_team: self.entity_team,
            ahead: self.ahead,
        }
    }
}

impl std::fmt::Debug for Env<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Env")
            .field("difficulty", &self.difficulty)
            .field("game_time", &self.game_time)
            .field("dimension", &self.dimension)
            .finish_non_exhaustive()
    }
}

pub(crate) fn block_pos(v: Vec3) -> BlockPos {
    BlockPos::new(
        hybrid_base::math::floor(v.x),
        hybrid_base::math::floor(v.y),
        hybrid_base::math::floor(v.z),
    )
}

fn float(data: &Compound, key: &str) -> Option<f32> {
    match data.get(key) {
        Some(Tag::Float(v)) if v.is_finite() => Some(*v),
        _ => None,
    }
}

fn int(data: &Compound, key: &str) -> Option<i32> {
    data.get(key)
        .and_then(Tag::as_i64)
        .and_then(|v| i32::try_from(v).ok())
}

impl Survival {
    /// Recover the box for item and orb pickup after the pose update.
    pub fn touch_box(&self, mut aabb: hybrid_base::Aabb) -> hybrid_base::Aabb {
        if self.touch_height > 0.0 {
            aabb.max_y = aabb.min_y + f64::from(self.touch_height);
        }
        let step = self.server_step;
        aabb.offset(step.x, step.y, step.z)
    }

    /// `isDeadOrDying`.
    pub fn is_dead_or_dying(&self) -> bool {
        self.health <= 0.0
    }

    /// `Player.setRemainingFireTicks`: an invulnerable player burns for one tick at most.
    pub fn set_fire_ticks(&mut self, ticks: i32) {
        self.fire_ticks = if self.abilities.invulnerable {
            ticks.min(1)
        } else {
            ticks
        };
    }

    /// `isHurt`.
    pub fn is_hurt(&self) -> bool {
        self.health > 0.0 && self.health < self.max_health()
    }

    /// `getMaxHealth`: the base maximum with the effect modifiers (Health Boost).
    pub fn max_health(&self) -> f32 {
        if self.effects.modifiers.is_empty() {
            return MAX_HEALTH;
        }
        self.effects.attribute(
            crate::status::attribute::Attribute::MAX_HEALTH,
            f64::from(MAX_HEALTH),
        ) as f32
    }

    /// `getMaxAbsorption`.
    pub fn max_absorption(&self) -> f32 {
        self.effects
            .attribute(crate::status::attribute::Attribute::MAX_ABSORPTION, 0.0) as f32
    }

    /// Reads the survival fields of a player data file.
    pub fn load(data: &Compound) -> Survival {
        let mut s = Survival {
            food: FoodData::load(data),
            ..Survival::default()
        };
        // The effects (with their modifiers) first: Health Boost raises the maximum.
        s.effects.load(data.get("active_effects"));
        s.effects.resend_all();
        s.load_attributes(data.get("attributes"));
        let max = s.max_health();
        s.health = float(data, "Health").unwrap_or(max).clamp(0.0, max);
        s.absorption = float(data, "AbsorptionAmount")
            .unwrap_or(0.0)
            .clamp(0.0, s.max_absorption());
        s.air = int(data, "Air").unwrap_or(MAX_AIR);
        s.max_air = air::load_max(data);
        s.fire_ticks = int(data, "Fire").unwrap_or(0);
        s.fall_distance = match data.get("fall_distance") {
            Some(Tag::Double(v)) if v.is_finite() => *v,
            _ => 0.0,
        };
        s.hurt_time = int(data, "HurtTime").unwrap_or(0);
        s.death_time = int(data, "DeathTime").unwrap_or(0);
        s.xp = Experience {
            level: int(data, "XpLevel").unwrap_or(0),
            progress: float(data, "XpP").unwrap_or(0.0),
            total: int(data, "XpTotal").unwrap_or(0),
            seed: int(data, "XpSeed").unwrap_or(0),
            resend: false,
        };
        // `Player.readAdditionalSaveData`: a seed of 0 is drawn anew from the player's random.
        if s.xp.seed == 0 {
            s.xp.seed = s.random.next_int();
        }
        s.score = int(data, "Score").unwrap_or(0);
        s.origin = crate::state::plugin_state::load_origin(data);
        if let Some(Tag::Compound(abilities)) = data.get("abilities") {
            (s.abilities, s.flying) = Abilities::load(abilities);
            // `Player.readAdditionalSaveData`: the walking speed is the movement speed base.
            s.set_movement_speed_base(s.abilities.walking_speed);
        }
        s.warden_spawn_tracker = crate::block::sculk_shrieker::WardenSpawnTracker::load(
            data.get("warden_spawn_tracker"),
        );
        s.portal = crate::state::portal::PortalState::load(data);
        if let Some(Tag::IntArray(v)) = data.get("raid_omen_position")
            && let [x, y, z] = v.as_slice()
        {
            s.raid_omen.position = Some(BlockPos::new(*x, *y, *z));
        }
        s.tracking = crate::advancements::tracking::Tracking::load(data);
        s.spawn_extra_particles_on_fall = data.get_bool_or("spawn_extra_particles_on_fall", false);
        if let Some(Tag::Compound(loc)) = data.get("LastDeathLocation")
            && let (Some(Tag::String(dim)), Some(Tag::IntArray(pos))) =
                (loc.get("dimension"), loc.get("pos"))
            && let [x, y, z] = pos.as_slice()
        {
            s.last_death = Some((dim.clone(), BlockPos::new(*x, *y, *z)));
        }
        if let Some(Tag::Compound(respawn)) = data.get("respawn") {
            s.respawn = RespawnConfig::load(respawn);
        }
        // `readAdditionalSaveData`: a player saved asleep wakes at once (`stopSleeping` with
        // its bed's chunk not loaded yet), which resets the timer.
        s.sleep_timer = int(data, "SleepTimer").unwrap_or(0);
        if matches!(data.get("sleeping_pos"), Some(Tag::IntArray(p)) if p.len() == 3) {
            s.sleep_timer = 0;
        }
        s.shoulders = super::shoulder::Shoulders::load(data);
        if let Some(Tag::Byte(keep)) = data.get(KEEP_INVENTORY_TAG) {
            s.keep_inventory_override = Some(*keep != 0);
        }
        s.death_levels = match data.get(DEATH_LEVELS_TAG) {
            Some(Tag::IntArray(v)) => match v[..] {
                [level, total, points] => LevelFate::Reset {
                    level,
                    total,
                    points,
                },
                _ => LevelFate::Keep,
            },
            _ => LevelFate::WithInventory,
        };
        s.invulnerable = data.get_bool_or("Invulnerable", false);
        s.silent = data.get_bool_or("Silent", false);
        s
    }

    /// Reads the survival fields of a player data file over this live state (`Entity.load` of
    /// an online player, Paper's `Player.loadData`): what [`Survival::load`] reads replaces
    /// the live value, the rest (cooldowns, the item in use, what clients were last sent, ...)
    /// stays. The equipment's attribute modifiers count as not applied, as after a join.
    pub fn reload(&mut self, data: &Compound) {
        let l = Survival::load(data);
        self.food = l.food;
        self.effects = l.effects;
        self.attributes = l.attributes;
        self.equipment_modifiers = l.equipment_modifiers;
        self.equipment_dirty = true;
        self.health = l.health;
        self.absorption = l.absorption;
        self.air = l.air;
        self.max_air = l.max_air;
        self.fire_ticks = l.fire_ticks;
        self.fall_distance = l.fall_distance;
        self.hurt_time = l.hurt_time;
        self.death_time = l.death_time;
        self.xp = l.xp;
        self.score = l.score;
        self.origin = l.origin;
        self.abilities = l.abilities;
        self.flying = l.flying;
        self.warden_spawn_tracker = l.warden_spawn_tracker;
        self.portal = l.portal;
        self.raid_omen.position = l.raid_omen.position;
        self.tracking = l.tracking;
        self.spawn_extra_particles_on_fall = l.spawn_extra_particles_on_fall;
        self.last_death = l.last_death;
        self.respawn = l.respawn;
        self.sleep_timer = l.sleep_timer;
        self.shoulders = l.shoulders;
        self.keep_inventory_override = l.keep_inventory_override;
        self.death_levels = l.death_levels;
        self.invulnerable = l.invulnerable;
        self.silent = l.silent;
    }

    /// Writes the survival fields into a player data file (Vanilla's names and types).
    pub fn save(&self, out: &mut Compound) {
        out.insert("Health", Tag::Float(self.health));
        out.insert("AbsorptionAmount", Tag::Float(self.absorption));
        out.insert(
            "Air",
            Tag::Short(i16::try_from(self.air).unwrap_or(i16::MAX)),
        );
        air::save_max(self.max_air, out);
        out.insert(
            "Fire",
            Tag::Short(i16::try_from(self.fire_ticks).unwrap_or(i16::MAX)),
        );
        out.insert("fall_distance", Tag::Double(self.fall_distance));
        out.insert(
            "HurtTime",
            Tag::Short(i16::try_from(self.hurt_time).unwrap_or(0)),
        );
        out.insert(
            "DeathTime",
            Tag::Short(i16::try_from(self.death_time).unwrap_or(0)),
        );
        out.insert("XpLevel", Tag::Int(self.xp.level));
        out.insert("XpP", Tag::Float(self.xp.progress));
        out.insert("XpTotal", Tag::Int(self.xp.total));
        out.insert("XpSeed", Tag::Int(self.xp.seed));
        out.insert("Score", Tag::Int(self.score));
        crate::state::plugin_state::save_origin(self.origin, out);
        out.insert(
            "warden_spawn_tracker",
            Tag::Compound(self.warden_spawn_tracker.save()),
        );
        match self.effects.save() {
            Some(list) => out.insert("active_effects", list),
            None => {
                out.remove("active_effects");
            }
        }
        out.insert("attributes", self.attributes.to_list());
        self.effects.save_modifiers(out, |a| {
            let own = self.effects.modifiers.base(a);
            Some(own.unwrap_or_else(|| a.base_of(hybrid_data::entity::ids::PLAYER)))
        });
        self.portal.save(out);
        self.tracking.save(out);
        self.food.save(out);
        out.insert(
            "spawn_extra_particles_on_fall",
            Tag::Byte(i8::from(self.spawn_extra_particles_on_fall)),
        );
        out.remove("raid_omen_position");
        if let Some(p) = self.raid_omen.position {
            out.insert("raid_omen_position", Tag::IntArray(vec![p.x, p.y, p.z]));
        }
        out.remove("LastDeathLocation");
        if let Some((dim, pos)) = &self.last_death {
            let mut loc = Compound::with_capacity(2);
            loc.insert("dimension", Tag::String(dim.clone()));
            loc.insert("pos", Tag::IntArray(vec![pos.x, pos.y, pos.z]));
            out.insert("LastDeathLocation", Tag::Compound(loc));
        }
        out.remove("respawn");
        if let Some(respawn) = &self.respawn {
            out.insert("respawn", Tag::Compound(respawn.save()));
        }
        out.insert(
            "SleepTimer",
            Tag::Short(i16::try_from(self.sleep_timer).unwrap_or(0)),
        );
        out.remove("sleeping_pos");
        if let Some(p) = self.sleeping_pos {
            out.insert("sleeping_pos", Tag::IntArray(vec![p.x, p.y, p.z]));
        }
        self.shoulders.save(out);
        // A player who leaves on the death screen respawns with the plugin's choice.
        out.remove(KEEP_INVENTORY_TAG);
        if let Some(keep) = self.keep_inventory_override {
            out.insert(KEEP_INVENTORY_TAG, Tag::Byte(i8::from(keep)));
        }
        out.remove(DEATH_LEVELS_TAG);
        let levels = match self.death_levels {
            LevelFate::WithInventory => None,
            LevelFate::Keep => Some(Vec::new()),
            LevelFate::Reset {
                level,
                total,
                points,
            } => Some(vec![level, total, points]),
        };
        if let Some(levels) = levels {
            out.insert(DEATH_LEVELS_TAG, Tag::IntArray(levels));
        }
        // `Entity.saveWithoutId`: `Invulnerable` always, `Silent` when set.
        out.insert("Invulnerable", Tag::Byte(i8::from(self.invulnerable)));
        if self.silent {
            out.insert("Silent", Tag::Byte(1));
        }
    }

    /// `restoreFrom` for a respawn after death: health, food and air start over; experience,
    /// score and the death location survive only as Vanilla keeps them.
    /// `keep_inventory` is the game rule or a spectator dying.
    #[must_use]
    pub fn respawned(&self, keep_inventory: bool) -> Survival {
        // `restoreFrom`: the portal state and the credits carry over.
        let mut s = Survival {
            last_death: self.last_death.clone(),
            respawn: self.respawn.clone(),
            warden_spawn_tracker: self.warden_spawn_tracker,
            portal: self.portal.clone(),
            shoulders: self.shoulders.clone(),
            tracking: self.tracking.respawned(),
            own_time: self.own_time,
            own_weather: self.own_weather,
            // Paper keeps `getLastDamage`; a new hit sets it before it counts.
            last_hurt: self.last_hurt,
            // Only plugins set these on a player; Paper keeps them.
            max_damage_cooldown: self.max_damage_cooldown,
            max_air: self.max_air,
            invulnerable: self.invulnerable,
            silent: self.silent,
            origin: self.origin,
            // The level change event of the respawned player tells the level it died with.
            old_level: self.old_level,
            ..Survival::default()
        };
        match self.death_levels {
            LevelFate::WithInventory if !keep_inventory => {}
            LevelFate::WithInventory | LevelFate::Keep => {
                s.xp = self.xp;
                s.score = self.score;
            }
            // Paper's `ServerPlayer.reset`, which goes on with the same player.
            LevelFate::Reset {
                level,
                total,
                points,
            } => {
                s.score = self.score.wrapping_add(points);
                s.xp.level = level.max(0);
                s.xp.total = total.max(0);
                s.xp.give_points(points);
            }
        }
        s.xp.seed = self.xp.seed;
        // `assignBaseValues`: the base values carry over, the permanent modifiers do not.
        s.attributes = self.attributes.clone();
        for a in &mut s.attributes.0 {
            a.modifiers.clear();
        }
        for (a, v) in self.effects.modifiers.bases() {
            s.effects.modifiers.set_base(a, v);
        }
        s.effects.modifiers.take_dirty();
        s.health = s.max_health();
        s
    }

    /// `GameType.updatePlayerAbilities`: the abilities and the flying state of `mode`.
    pub fn update_abilities(&mut self, mode: GameMode) {
        self.abilities.update_for(mode);
        match mode {
            GameMode::Spectator => self.flying = true,
            GameMode::Survival | GameMode::Adventure => self.flying = false,
            GameMode::Creative => {}
        }
    }

    /// `getAttribute(MOVEMENT_SPEED).setBaseValue(speed)` of a loaded player.
    fn set_movement_speed_base(&mut self, speed: f32) {
        use crate::status::attribute::Attribute;
        use hybrid_data::entity::ids;
        let a = Attribute::MOVEMENT_SPEED;
        let base = a.sanitize(f64::from(speed));
        let default = base.to_bits() == a.base_of(ids::PLAYER).to_bits();
        if default {
            self.effects.modifiers.clear_base(a);
        } else {
            self.effects.modifiers.set_base(a, base);
        }
        match self.attributes.0.iter_mut().find(|e| e.attribute == a) {
            Some(e) => e.base = base,
            None if !default => self.attributes.entry(a, base).base = base,
            None => {}
        }
    }

    /// `AttributeMap.apply` of a player's `attributes` list: base values and permanent
    /// modifiers, kept for the save.
    fn load_attributes(&mut self, tag: Option<&Tag>) {
        use hybrid_data::entity::ids;
        for a in Game::entity_nbt_read_attributes(ids::PLAYER, tag) {
            let base = a.attribute.sanitize(a.base);
            if base.to_bits() != a.attribute.base_of(ids::PLAYER).to_bits() {
                self.effects.modifiers.set_base(a.attribute, base);
            }
            for x in &a.modifiers {
                self.effects
                    .modifiers
                    .set(a.attribute, &x.id, x.amount, x.operation);
            }
            self.attributes.0.push(a);
        }
    }

    /// The player was moved without walking (teleport, portal): the blocks it touches next
    /// tick are only those at its new place.
    pub fn teleported(&mut self) {
        self.last_box = None;
    }

    /// `Player.giveExperiencePoints`: the score grows by the points too. Returns the volume of
    /// the level-up sound (`entity.player.levelup`) to play at the player, if one plays: every
    /// fifth level, at most once per 100 ticks.
    pub fn give_experience_points(&mut self, points: i32) -> Option<f32> {
        self.score = self.score.wrapping_add(points);
        let tick = self.tick_count;
        let last = &mut self.last_level_up_time;
        let mut volume = None;
        self.xp.give_points_with(points, &mut |level| {
            if level % 5 == 0 && (*last as f32) < tick as f32 - 100.0 {
                let v = if level > 30 { 1.0 } else { level as f32 / 30.0 };
                volume = Some(v * 0.75);
                *last = tick;
            }
        });
        volume
    }

    /// Forces the next [`sync`](Self::sync) to send health, food and experience
    /// (`resetSentInfo`).
    pub fn reset_sent(&mut self) {
        self.sent = Sent::default();
    }

    /// Forces the next [`sync`](Self::sync) to send the experience (`lastSentExp = -1`).
    pub fn resend_experience(&mut self) {
        self.xp.resend = true;
    }

    /// `Entity.firstTick`: the player has not ticked yet.
    pub fn first_tick(&self) -> bool {
        self.first_tick
    }

    /// `doTick`'s `updateScoreForCriteria`: the built-in criteria whose values changed since
    /// the last call, with the new values (`Mth.ceil` of health with absorption, food, air,
    /// armour, total experience and level). `equipment`: the modifiers of equipment that
    /// changed since [`Self::equipment_modifiers`] took it in (`detectEquipmentUpdates` runs
    /// before in `LivingEntity.tick`).
    pub fn changed_criteria(
        &mut self,
        equipment: Option<&crate::status::attribute::Modifiers>,
    ) -> Vec<(CriteriaKind, i32)> {
        let mut out = Vec::new();
        let r = &mut self.recorded;
        let health = self.health + self.absorption;
        if health != r.health {
            r.health = health;
            // `Mth.ceil`: the float's ceiling as an int, saturating like Java's cast.
            out.push((CriteriaKind::Health, health.ceil() as i32));
        }
        // `getArmorValue`: `Mth.floor` of the armour attribute with the equipment's modifiers.
        let base =
            crate::status::attribute::Attribute::ARMOR.base_of(hybrid_data::entity::ids::PLAYER);
        let armor = self
            .effects
            .modifiers
            .value_with(
                equipment.unwrap_or(&self.equipment_modifiers),
                crate::status::attribute::Attribute::ARMOR,
                base,
            )
            .floor() as i32;
        for (kind, value, last) in [
            (CriteriaKind::Food, self.food.food_level, &mut r.food),
            (CriteriaKind::Air, self.air, &mut r.air),
            (CriteriaKind::Armor, armor, &mut r.armor),
        ] {
            if value != *last {
                *last = value;
                out.push((kind, value));
            }
        }
        self.changed_experience_criteria(&mut out);
        out
    }

    /// The experience part of [`Self::changed_criteria`]: total experience and level. Also
    /// after the experience orbs the player touched (`touch` runs before it in `doTick`).
    pub fn changed_experience_criteria(&mut self, out: &mut Vec<(CriteriaKind, i32)>) {
        let r = &mut self.recorded;
        for (kind, value, last) in [
            (CriteriaKind::Experience, self.xp.total, &mut r.experience),
            (CriteriaKind::Level, self.xp.level, &mut r.level),
        ] {
            if value != *last {
                *last = value;
                out.push((kind, value));
            }
        }
    }

    /// `sendHealthUpdate`: the next [`Self::sync`] sends health and food even if unchanged.
    pub fn resend_health(&mut self) {
        self.sent.saturation_zero = self.food.saturation != 0.0;
    }

    /// `doTick`'s packets: `set_health` and `set_experience` when they changed.
    pub fn sync(&mut self, sink: &dyn crate::sink::PacketSink) {
        let saturation_zero = self.food.saturation == 0.0;
        if self.health != self.sent.health
            || self.sent.food != self.food.food_level
            || saturation_zero != self.sent.saturation_zero
        {
            sink.send(&SetHealth {
                health: self.health,
                food: self.food.food_level,
                saturation: self.food.saturation,
            });
            self.sent.health = self.health;
            self.sent.food = self.food.food_level;
            self.sent.saturation_zero = saturation_zero;
        }
        self.sync_experience(sink);
    }

    /// `doTick`'s `set_experience` when the total experience changed or a change forced it.
    pub fn sync_experience(&mut self, sink: &dyn crate::sink::PacketSink) {
        if std::mem::take(&mut self.xp.resend) || self.xp.total != self.sent.exp {
            self.sent.exp = self.xp.total;
            sink.send(&SetExperience {
                progress: self.xp.progress,
                level: self.xp.level,
                total: self.xp.total,
            });
        }
    }
}

/// `setHealth`: clamped to `[0, max]`; marks the entity data dirty when it changed.
fn set_health(entity: &mut EntityMut<'_>, s: &mut Survival, health: f32) {
    let health = health.clamp(0.0, s.max_health());
    if health != s.health {
        s.health = health;
        entity.mark_data_dirty();
    }
}

/// `setAirSupply`, with Bukkit's `EntityAirChangeEvent` on a change (the world lent with it,
/// [`event_world`]).
fn set_air(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>, air: i32) {
    use crate::gameplay_actions::{Action, action, kind_of};
    if air == player.survival.air {
        return;
    }
    let uuid = entity.as_ref().uuid();
    let kind = kind_of(action::AIR_CHANGE);
    let air = event_world_if(env, entity, player, kind, Some(air), |hooks, world| {
        let f = Action::new(action::AIR_CHANGE, uuid, names::entity_type::PLAYER)
            .value(i64::from(air))
            .fire(hooks, world);
        (!f.cancelled).then(|| i32::try_from(f.value).unwrap_or(air))
    });
    if let Some(air) = air {
        player.survival.air = air;
        entity.mark_data_dirty();
    }
}

/// `heal`.
pub fn heal(entity: &mut EntityMut<'_>, player: &mut PlayerData, amount: f32) {
    let s = &mut player.survival;
    if s.health > 0.0 {
        let health = s.health + amount;
        set_health(entity, s, health);
    }
}

/// `causeFoodExhaustion` with Bukkit's reason (`gameplay_events::exhaustion_reason`).
pub fn cause_food_exhaustion(player: &mut PlayerData, amount: f32, reason: u32) {
    if !player.survival.abilities.invulnerable {
        player.survival.food.exhaust(reason, amount);
    }
}

#[cfg(test)]
mod tests;
