//! What differs between the mob kinds: goals, sounds, experience, spawn setup and the kind
//! specific parts of their tick (creeper fuse, spider climbing, sheep grazing, enderman
//! teleports, animal ageing).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, RidingActions};
use hybrid_data::names;

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::{BlockState, ids};
use hybrid_data::entity::EntityTypeId;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{Dimensions, EntityId};

use super::fam;
use super::fam::classic;
use super::path::{MalusTable, PathType};
use super::{
    Environment, ExplosionRequest, MobContext, MobData, Other, Tick, WorldAction, atan2_deg,
    combat, light_magic_value,
};
use crate::rules::Rule;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::damage::DamageSource;

pub use super::fam::Family;
pub use crate::mob_kind::{DefaultSound, Kind};
mod farm_sounds;
use farm_sounds::farm_sound_set;
mod enderman;
mod setup;
pub use enderman::*;
pub use setup::*;

pub use crate::spawn_data::FarmClimate;
impl Kind {
    fn classic(self) -> bool {
        self.family() == Family::Classic
    }

    /// `AgeableMob`: animals grow up and breed.
    pub fn ageable(self) -> bool {
        if !self.classic() {
            return fam::ageable(self);
        }
        matches!(self, Kind::Cow | Kind::Pig | Kind::Sheep | Kind::Chicken)
    }

    /// A monster (`Monster` or `Enemy`), else an animal.
    /// The kind's class extends `Monster` (its `aiStep` runs `updateNoActionTime`).
    pub fn extends_monster(self) -> bool {
        matches!(
            self,
            Kind::Zombie
                | Kind::Husk
                | Kind::Frostbite
                | Kind::Drowned
                | Kind::ZombieVillager
                | Kind::ZombifiedPiglin
                | Kind::Giant
                | Kind::Skeleton
                | Kind::Stray
                | Kind::Bogged
                | Kind::Parched
                | Kind::WitherSkeleton
                | Kind::Creeper
                | Kind::Spider
                | Kind::CaveSpider
                | Kind::Enderman
                | Kind::Endermite
                | Kind::Silverfish
                | Kind::Blaze
                | Kind::Vex
                | Kind::Breeze
                | Kind::Creaking
                | Kind::Zoglin
                | Kind::Piglin
                | Kind::PiglinBrute
                | Kind::Guardian
                | Kind::ElderGuardian
                | Kind::Wither
                | Kind::Warden
        ) || self.is_raider()
    }

    /// `Raider`: illagers, witches and ravagers.
    pub fn is_raider(self) -> bool {
        matches!(
            self,
            Kind::Pillager
                | Kind::Vindicator
                | Kind::Evoker
                | Kind::Illusioner
                | Kind::Witch
                | Kind::Ravager
        )
    }

    pub fn is_monster(self) -> bool {
        if !self.classic() {
            return fam::is_monster(self);
        }
        matches!(
            self,
            Kind::Zombie | Kind::Skeleton | Kind::Creeper | Kind::Spider | Kind::Enderman
        )
    }

    /// `getHeadRotSpeed`: the head turn speed of `LookControl.setLookAt(x, y, z)`.
    pub fn head_rot_speed(self) -> f32 {
        match self {
            Kind::Frog => 35.0,
            Kind::Breeze => 25.0,
            _ => 10.0,
        }
    }

    /// The bosses (`requiresCustomPersistence`, never despawn): the wither and the ender
    /// dragon.
    pub fn is_boss(self) -> bool {
        matches!(self, Kind::Wither | Kind::EnderDragon)
    }

    /// `getAmbientSoundInterval`.
    pub fn ambient_sound_interval(self) -> i32 {
        if !self.classic() {
            return fam::ambient_sound_interval(self);
        }
        if self.is_monster() { 80 } else { 120 }
    }

    /// `instanceof AbstractHorse` (horses, donkeys, mules, llamas, camels).
    pub fn is_abstract_horse(self) -> bool {
        matches!(
            self,
            Kind::Horse
                | Kind::Donkey
                | Kind::Mule
                | Kind::SkeletonHorse
                | Kind::ZombieHorse
                | Kind::Llama
                | Kind::TraderLlama
                | Kind::Camel
                | Kind::CamelHusk
        )
    }

    /// `#burn_in_daylight` (the built-in lists without data packs).
    pub fn burns_in_daylight(self, game_data: Option<&hybrid_gamedata::GameData>) -> bool {
        use crate::tags::entity_known as has;
        use hybrid_data::tags::entity_type as bit;
        if let Some(b) = has(game_data, self.type_id(), bit::BURN_IN_DAYLIGHT) {
            return b;
        }
        if matches!(self, Kind::ZombieHorse | Kind::ZombieNautilus) {
            return true;
        }
        if !self.classic() {
            return fam::burns_in_daylight(self);
        }
        matches!(self, Kind::Zombie | Kind::Skeleton)
    }

    /// `#can_breathe_under_water` (the built-in lists without data packs).
    pub fn breathes_underwater(self, game_data: Option<&hybrid_gamedata::GameData>) -> bool {
        use crate::tags::entity_known as has;
        use hybrid_data::tags::entity_type as bit;
        if let Some(b) = has(game_data, self.type_id(), bit::CAN_BREATHE_UNDER_WATER) {
            return b;
        }
        if !self.classic() {
            return fam::breathes_underwater(self);
        }
        matches!(self, Kind::Zombie | Kind::Skeleton)
    }

    /// `isSensitiveToWater`.
    pub fn sensitive_to_water(self) -> bool {
        if !self.classic() {
            return fam::sensitive_to_water(self);
        }
        self == Kind::Enderman
    }

    /// `#fall_damage_immune` (the built-in lists without data packs).
    pub fn fall_damage_immune(self, data: Option<&hybrid_gamedata::GameData>) -> bool {
        use crate::tags::entity_known as has;
        use hybrid_data::tags::entity_type as bit;
        if let Some(b) = has(data, self.type_id(), bit::FALL_DAMAGE_IMMUNE) {
            return b;
        }
        if !self.classic() {
            return fam::fall_damage_immune(self);
        }
        self == Kind::Chicken
    }

    /// `EntityType.isAllowedInPeaceful`: all but the types built with `notInPeaceful()`
    /// (shulkers and piglins stay).
    pub fn allowed_in_peaceful(self) -> bool {
        super::spawn::allowed_in_peaceful(self.name())
    }

    /// `removeWhenFarAway`: animals stay.
    pub fn remove_when_far_away(self) -> bool {
        if !self.classic() {
            return fam::remove_when_far_away(self);
        }
        self.is_monster()
    }

    /// `setPathfindingMalus` of the kind.
    pub fn malus(self) -> &'static MalusTable {
        const ANIMAL: &MalusTable = &[(PathType::FireInNeighbor, 16.0), (PathType::Fire, -1.0)];
        const CHICKEN: &MalusTable = &[
            (PathType::FireInNeighbor, 16.0),
            (PathType::Fire, -1.0),
            (PathType::Water, 0.0),
        ];
        const ENDERMAN: &MalusTable = &[(PathType::Water, -1.0)];
        match self {
            Kind::Cow | Kind::Pig | Kind::Sheep => ANIMAL,
            Kind::Chicken => CHICKEN,
            Kind::Enderman => ENDERMAN,
            _ if !self.classic() => fam::malus(self),
            _ => &[],
        }
    }

    /// `getSoundSource`.
    pub fn sound_source(self) -> SoundSource {
        if !self.classic() {
            return fam::sound_source(self);
        }
        if self.is_monster() {
            SoundSource::Hostile
        } else {
            SoundSource::Neutral
        }
    }

    /// `getSoundVolume`.
    pub fn sound_volume(self) -> f32 {
        if !self.classic() {
            return fam::sound_volume(self);
        }
        if self == Kind::Cow { 0.4 } else { 1.0 }
    }

    /// `getAmbientSound` of the kind without state, `None` for silent kinds.
    pub fn ambient_sound(self) -> Option<&'static str> {
        match self {
            Kind::Creeper => None,
            _ => Some(self.default_sound(DefaultSound::Ambient)),
        }
    }

    /// `getHurtSound` of the kind without state.
    pub fn hurt_sound(self) -> &'static str {
        self.default_sound(DefaultSound::Hurt)
    }

    /// `getDeathSound` of the kind without state.
    pub fn death_sound(self) -> &'static str {
        self.default_sound(DefaultSound::Death)
    }

    /// `getFallSounds().small()`.
    pub fn fall_sound_small(self) -> &'static str {
        if self.is_monster() {
            names::sound_event::ENTITY_HOSTILE_SMALL_FALL
        } else {
            names::sound_event::ENTITY_GENERIC_SMALL_FALL
        }
    }

    /// `getFallSounds().big()`.
    pub fn fall_sound_big(self) -> &'static str {
        if self.is_monster() {
            names::sound_event::ENTITY_HOSTILE_BIG_FALL
        } else {
            names::sound_event::ENTITY_GENERIC_BIG_FALL
        }
    }

    /// `getBaseExperienceReward` without equipment: 5 for monsters, 1–3 for animals.
    pub fn base_experience_reward(self, random: &mut LegacyRandom) -> i32 {
        match self {
            _ if self.is_monster() => 5,
            _ => 1 + random.next_int_bounded(3),
        }
    }

    /// `Kind` by its id (`minecraft:zombie`).
    pub fn by_name(name: &str) -> Option<Kind> {
        let ("minecraft", name) = hybrid_data::registry::split_identifier(name) else {
            return None;
        };
        Kind::ALL.iter().copied().find(|k| k.name() == name)
    }
}

/// The state dependent sounds of a mob (`getAmbientSound`, `getHurtSound`, `getDeathSound`).
/// `getMaxHeadXRot`: the pitch limit of `LookControl.setLookAt(x, y, z)`.
pub fn max_head_x_rot(m: &MobData) -> f32 {
    match m.kind {
        Kind::Guardian | Kind::ElderGuardian | Kind::Shulker => 180.0,
        Kind::Axolotl | Kind::Dolphin => 1.0,
        Kind::Slime | Kind::MagmaCube | Kind::SulfurCube => 0.0,
        Kind::Wolf if m.in_sitting_pose => 20.0,
        _ => 40.0,
    }
}

/// `Mob.clampHeadRotationToBody`.
pub fn clamp_head_rotation_to_body(t: &mut Tick<'_, '_>) {
    let limit = max_head_y_rot(t.mob_ref());
    let body = t.mob_ref().y_body_rot;
    let mut rot = t.core().rot();
    let delta = hybrid_base::math::wrap_degrees_f(body - rot.y_head_rot);
    let target = delta.clamp(-limit, limit);
    rot.y_head_rot = rot.y_head_rot + delta - target;
    t.core_mut().set_rot(rot);
}

/// `getMaxHeadYRot`: how far the head turns from the body (`LookControl`,
/// `BodyRotationControl`).
pub fn max_head_y_rot(m: &MobData) -> f32 {
    match m.kind {
        Kind::Axolotl | Kind::Dolphin => 1.0,
        Kind::Armadillo if fam::brainy::armadillo::is_scared(m) => 0.0,
        Kind::Armadillo => 32.0,
        Kind::Camel | Kind::CamelHusk | Kind::Breeze => 30.0,
        Kind::Frog => 5.0,
        Kind::Sniffer => 50.0,
        Kind::Goat => 15.0,
        Kind::Shulker => 180.0,
        Kind::Ravager => 45.0,
        _ => 75.0,
    }
}

/// The entries of the `pig_sound_variant`, `cow_sound_variant` and `chicken_sound_variant`
/// registries in registry (network id) order; empty for other kinds.
pub fn sound_variant_names(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Pig => &["big", "classic", "mini"],
        Kind::Cow => &["classic", "moody"],
        Kind::Chicken => &["classic", "picky"],
        _ => &[],
    }
}

/// The variant and sound variant registries of pigs, cows and chickens.
pub fn farm_registries(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Cow => (
            names::registry::COW_VARIANT,
            names::registry::COW_SOUND_VARIANT,
        ),
        Kind::Chicken => (
            names::registry::CHICKEN_VARIANT,
            names::registry::CHICKEN_SOUND_VARIANT,
        ),
        _ => (
            names::registry::PIG_VARIANT,
            names::registry::PIG_SOUND_VARIANT,
        ),
    }
}

fn farm_variants(kind: Kind) -> (super::variants::Variant, super::variants::SoundVariant) {
    use super::variants::{SoundVariant as S, Variant as V};
    match kind {
        Kind::Cow => (V::Cow, S::Cow),
        Kind::Chicken => (V::Chicken, S::Chicken),
        _ => (V::Pig, S::Pig),
    }
}

/// The registry index of the `classic` sound variant (the entity data default).
pub fn classic_sound_variant(kind: Kind) -> u8 {
    u8::from(kind == Kind::Pig)
}

/// The sound event of a pig, cow or chicken of its sound variant.
pub fn farm_sound(
    data: Option<&hybrid_gamedata::GameData>,
    m: &MobData,
    sound: DefaultSound,
) -> &'static str {
    let set = farm_sound_set(data, m);
    match sound {
        DefaultSound::Ambient => set[0],
        DefaultSound::Hurt => set[1],
        DefaultSound::Death => set[2],
    }
}

/// `playEatingSound` of a pig: the eat sound of its sound variant.
pub fn pig_eat_sound(data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
    farm_sound_set(data, m)[3]
}

pub fn ambient_sound(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
) -> Option<&'static str> {
    if !m.kind.classic() {
        return fam::ambient_sound(data, m);
    }
    if matches!(m.kind, Kind::Pig | Kind::Cow | Kind::Chicken) {
        return Some(farm_sound(data, m, DefaultSound::Ambient));
    }
    if m.kind == Kind::Enderman && classic::enderman(m).creepy {
        return Some(names::sound_event::ENTITY_ENDERMAN_SCREAM);
    }
    m.kind.ambient_sound()
}

/// `getAmbientSound` of a mob outside its tick (`EntityType.spawn`'s `playAmbientSound`): a
/// parrot draws its imitation chance from the level's `random`, the others are
/// [`ambient_sound`].
pub fn ambient_sound_with(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    difficulty: crate::rules::Difficulty,
    random: &mut impl hybrid_base::random::RandomSource,
) -> Option<&'static str> {
    if m.kind == Kind::Parrot {
        return Some(super::fam::companion::parrot::ambient(difficulty, random));
    }
    ambient_sound(data, m)
}

/// `getHurtSound` of a mob.
pub fn hurt_sound(data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
    if matches!(m.kind, Kind::Pig | Kind::Cow | Kind::Chicken) {
        farm_sound(data, m, DefaultSound::Hurt)
    } else if m.kind.classic() {
        m.kind.hurt_sound()
    } else {
        fam::hurt_sound(data, m)
    }
}

/// `getDeathSound` of a mob.
pub fn death_sound(data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
    if matches!(m.kind, Kind::Pig | Kind::Cow | Kind::Chicken) {
        farm_sound(data, m, DefaultSound::Death)
    } else if m.kind.classic() {
        m.kind.death_sound()
    } else {
        fam::death_sound(data, m)
    }
}

/// `getBaseExperienceReward` of a mob.
pub fn experience_reward(m: &mut MobData) -> i32 {
    // `Zombie.getBaseExperienceReward`: babies give 2.5 times, plus the equipment bonus.
    if m.kind == Kind::Zombie {
        return fam::undead::zombies::experience_reward(m);
    }
    if m.kind.classic() {
        if m.kind.is_monster() {
            // `Monster.xpReward` 5 with `Mob.getBaseExperienceReward`'s equipment bonus.
            return fam::undead::zombies::equipment_experience(m, 5);
        }
        // `Chicken.getBaseExperienceReward`: 10 for a chicken jockey.
        if m.kind == Kind::Chicken && fam::classic::chicken(m).jockey {
            return 10;
        }
        let kind = m.kind;
        kind.base_experience_reward(&mut m.random)
    } else {
        fam::experience_reward(m)
    }
}

/// The dimensions of a mob: its family's when they depend on state, else the type's (babies
/// at half size).
/// `getAmbientSoundInterval` of a mob of `kind` that carries passengers or not (a ridden
/// happy ghast waits six times as long).
pub fn ambient_sound_interval(kind: Kind, vehicle: bool) -> i32 {
    let interval = kind.ambient_sound_interval();
    if vehicle && kind == Kind::HappyGhast {
        interval * 6
    } else {
        interval
    }
}

pub fn mob_dimensions(m: &MobData) -> Dimensions {
    let d = unscaled_dimensions(m);
    // `getDimensions(pose).scale(getScale())` with the `minecraft:scale` attribute.
    let scale = crate::effect::attribute_map::scale_of(&m.effects.modifiers);
    if scale == 1.0 {
        return d;
    }
    let s = scale as f32;
    Dimensions {
        width: d.width * s,
        height: d.height * s,
    }
}

/// [`mob_dimensions`] without the `minecraft:scale` attribute.
fn unscaled_dimensions(m: &MobData) -> Dimensions {
    if m.baby
        && let Some((width, height, _)) = baby_dimensions(m.kind)
    {
        return Dimensions { width, height };
    }
    fam::dimensions(m).unwrap_or_else(|| dimensions(m.kind.type_id(), m.baby))
}

/// The `BABY_DIMENSIONS` (width, height, eye height) of the kinds whose class has its own
/// (extracted from Vanilla); other babies are the type's dimensions at the age scale.
pub fn baby_dimensions(kind: Kind) -> Option<(f32, f32, f32)> {
    kind.type_id()
        .info()
        .baby
        .as_ref()
        .map(|b| (b.width, b.height, b.eye_height))
}

/// The dimensions of a mob type (babies at half size).
pub fn dimensions(kind: EntityTypeId, baby: bool) -> Dimensions {
    let d = Dimensions::of(kind);
    if baby {
        Dimensions {
            width: d.width * 0.5,
            height: d.height * 0.5,
        }
    } else {
        d
    }
}

/// `getWalkTargetValue(pos)` of a kind.
pub fn walk_target_value(kind: Kind, level: &Level, env: &Environment, pos: BlockPos) -> f64 {
    // `Enderman.getWalkTargetValue`: 0 at any light, so it spawns (`checkSpawnRules`) and
    // strolls on the End's sky-lit surface (#696).
    if kind == Kind::Enderman {
        return 0.0;
    }
    fam::walk_target_value(kind, level, env, pos)
}

/// `getWalkTargetValue(pos)` of a mob: [`walk_target_value`], and -1 near a hoglin's
/// nearest repellent (`Hoglin.getWalkTargetValue`).
pub fn mob_walk_target_value(m: &MobData, level: &Level, env: &Environment, pos: BlockPos) -> f64 {
    if m.kind == Kind::Hoglin && fam::brainy::hoglin::is_near_repellent(m, pos) {
        return -1.0;
    }
    walk_target_value(m.kind, level, env, pos)
}

/// `Monster.getWalkTargetValue` (`monster`) or `Animal.getWalkTargetValue`.
pub fn base_walk_target_value(
    monster: bool,
    level: &Level,
    env: &Environment,
    pos: BlockPos,
) -> f64 {
    let cost = f64::from(light_magic_value(level, env, pos) - 0.5);
    if monster {
        -cost
    } else if level.block(BlockPos::new(pos.x, pos.y - 1, pos.z)).block() == ids::GRASS_BLOCK {
        10.0
    } else {
        cost
    }
}

/// Plays a sound of the ticking mob (`playSound(sound, volume, pitch)`).
pub fn play_sound(t: &mut Tick<'_, '_>, sound: &str, volume: f32, pitch: f32) {
    if t.mob_ref().silent {
        return;
    }
    let pos = t.pos();
    let source = t.mob_ref().sound_source();
    let seed = crate::output::sound_seed(&t.level.seeds);
    crate::output::play_sound(t.env.out, None, pos, sound, source, volume, pitch, seed);
}

/// `playAmbientSound`.
pub fn play_ambient_sound(t: &mut Tick<'_, '_>) {
    if t.mob_ref().kind == Kind::Warden {
        super::boss::warden::play_ambient_sound(t);
        return;
    }
    if t.mob_ref().kind == Kind::Fox {
        // `Fox.playAmbientSound`: a screech louder, else `super.playAmbientSound()`, which asks
        // `getAmbientSound` again.
        let fox = super::fam::companion::fox::ambient_sound_at;
        if fox(t) == names::sound_event::ENTITY_FOX_SCREECH {
            let m = t.mob();
            let pitch = (m.random.next_float() - m.random.next_float()) * 0.2
                + if m.baby { 1.5 } else { 1.0 };
            play_sound(t, names::sound_event::ENTITY_FOX_SCREECH, 2.0, pitch);
        } else {
            let sound = fox(t);
            let id = t.id;
            combat::mob_sound(t.ents, t.env, id, sound);
        }
        return;
    }
    if t.mob_ref().kind == Kind::Parrot {
        let sound = super::fam::companion::parrot::ambient_sound(t);
        let id = t.id;
        combat::mob_sound(t.ents, t.env, id, sound);
        return;
    }
    if let Some(sound) = ambient_sound(t.level.game_data(), t.mob()) {
        let id = t.id;
        combat::mob_sound(t.ents, t.env, id, sound);
    }
}

/// Kind specific work before `LivingEntity.tick` (`Creeper.tick`'s fuse, using a bow).
pub fn before_tick(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().kind.classic() {
        fam::before_tick(t);
        return;
    }
    match t.mob_ref().kind {
        Kind::Creeper if t.mob_ref().is_alive() => {
            let c = classic::creeper_mut(t.mob());
            c.old_swell = c.swell;
            if c.ignited {
                c.swell_dir = 1;
            }
            let (dir, swell) = (c.swell_dir, c.swell);
            if dir > 0 && swell == 0 {
                play_sound(t, names::sound_event::ENTITY_CREEPER_PRIMED, 1.0, 0.5);
                // `gameEvent(GameEvent.PRIME_FUSE)`.
                let (event, pos) = (crate::game_events::events().prime_fuse, t.pos());
                super::living::post_game_event(t, event, pos, None);
            }
            let c = classic::creeper_mut(t.mob());
            c.swell = (c.swell + dir).max(0);
            if c.swell >= c.max_swell {
                c.swell = c.max_swell;
                explode_creeper(t);
            }
        }
        Kind::Skeleton => {
            // `Skeleton.tick`: the powder snow conversion into a stray first.
            fam::undead::skeletons::freezing_tick(t);
            if t.mob_ref().removed {
                return;
            }
            fam::undead::skeletons::reassess_if_due(t);
            let m = t.mob();
            if m.using_item >= 0 {
                m.using_item += 1;
            }
        }
        _ => {}
    }
}

/// `Creeper.explodeCreeper`.
pub fn explode_creeper(t: &mut Tick<'_, '_>) {
    let m = t.mob();
    let c = classic::creeper(m);
    let multiplier = if c.powered { 2.0 } else { 1.0 };
    let radius = c.explosion_radius as f32 * multiplier;
    // Bukkit's `ExplosionPrimeEvent`: cancelled, the creeper calms down.
    let Some((radius, fire)) =
        crate::gameplay_actions::explosion_prime(t.ents, t.id, radius, false)
    else {
        classic::creeper_mut(t.mob()).swell = 0;
        return;
    };
    let m = t.mob();
    m.dead = true;
    m.removed = true;
    let pos = t.pos();
    let id = t.id;
    t.cx.actions.push(WorldAction::Explode(ExplosionRequest {
        source: Some(id),
        indirect: None,
        pos,
        radius,
        mob: true,
        resistance: crate::level::explosion::BlockResistance::Default,
        fire,
    }));
    // `spawnLingeringCloud`: a cloud with a copy of every active effect.
    let effects: Vec<_> = t.mob_ref().effects.iter().cloned().collect();
    if !effects.is_empty() {
        let (radius, duration) = (2.5_f32, 300);
        let data = crate::effect::cloud::CloudData {
            radius,
            radius_on_use: -0.5,
            wait_time: 10,
            duration,
            duration_scale: 0.25,
            radius_per_tick: -radius / duration as f32,
            contents: crate::effect::potion::PotionContents {
                custom_effects: effects,
                ..Default::default()
            },
            ..Default::default()
        };
        t.cx.actions
            .push(WorldAction::SpawnCloud(pos, Box::new(data)));
    }
    // `triggerOnDeathMobEffects(KILLED)`.
    crate::effect::living::on_mob_killed(t);
}

/// Kind specific work after `LivingEntity.tick` (`Spider.tick`'s climbing flag).
pub fn after_tick(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().kind.classic() {
        fam::after_tick(t);
        return;
    }
    if t.mob_ref().kind == Kind::Spider {
        let climbing = t.mob_ref().horizontal_collision;
        if climbing != t.mob_ref().climbing {
            t.mob().climbing = climbing;
            t.core_mut().mark_data_dirty();
        }
    }
    if t.mob_ref().kind == Kind::Zombie {
        // `Zombie.tick`: the drowning and freezing conversions.
        fam::undead::zombies::conversion_tick(t);
    }
}

/// `Chicken.aiStep`: the egg timer of an adult that is no jockey; the egg comes from the gift
/// loot table `gameplay/chicken_lay` (by the chicken's variant).
fn lay_egg(t: &mut Tick<'_, '_>) {
    let m = t.mob_ref();
    if !m.is_alive() || m.baby || fam::classic::chicken(m).jockey {
        return;
    }
    let c = fam::classic::chicken_mut(t.mob());
    c.egg_time -= 1;
    if c.egg_time > 0 {
        return;
    }
    let items = fam::brainy::gift_loot(t, names::loot_table::GAMEPLAY_CHICKEN_LAY);
    if !items.is_empty() {
        for stack in items {
            super::equipment::spawn_at_location(t, stack, 0.0);
        }
        let r = &mut t.mob().random;
        let pitch = (r.next_float() - r.next_float()) * 0.2 + 1.0;
        play_sound(t, names::sound_event::ENTITY_CHICKEN_EGG, 1.0, pitch);
        let event = crate::game_events::events().entity_place;
        let pos = t.pos();
        crate::output::game_event(t.env.out, event, pos, Some(t.id));
    }
    let egg_time = t.mob().random.next_int_bounded(6000) + 6000;
    fam::classic::chicken_mut(t.mob()).egg_time = egg_time;
}

/// Kind specific parts of `aiStep` (chicken flapping, animal ageing).
pub fn ai_step(t: &mut Tick<'_, '_>) {
    let kind = t.mob_ref().kind;
    if kind == Kind::Chicken {
        let delta = if t.on_ground() { -1.0 } else { 4.0 } * 0.3;
        let c = fam::classic::chicken_mut(t.mob());
        c.flap_speed = (c.flap_speed + delta).clamp(0.0, 1.0);
        let v = t.velocity();
        if !t.on_ground() && v.y < 0.0 {
            t.set_velocity(v.multiply(1.0, 0.6, 1.0));
        }
        lay_egg(t);
    }
    if kind.ageable() && t.mob_ref().forced_age_timer > 0 {
        // `AgeableMob.aiStep`: a happy villager particle at a random spot every 4 ticks.
        if t.mob_ref().forced_age_timer % 4 == 0 {
            let (pos, dims) = (t.pos(), t.core().dims());
            let (width, height) = (f64::from(dims.width), f64::from(dims.height));
            let r = &mut t.mob().random;
            let at = Vec3::new(
                pos.x + width * (2.0 * r.next_double() - 1.0),
                pos.y + height * r.next_double() + 0.5,
                pos.z + width * (2.0 * r.next_double() - 1.0),
            );
            let particle = crate::level::particles::simple(names::particle_type::HAPPY_VILLAGER);
            t.cx.send_particles(particle, at, 1, Vec3::ZERO, 0.0);
        }
        t.mob().forced_age_timer -= 1;
    }
    if kind.ageable() && t.mob_ref().is_alive() {
        // `AgeableMob.aiStep` (`canAgeUp`: not age locked) and `Animal.aiStep`.
        let m = t.mob();
        // `ZombieHorse` and `SkeletonHorse.canAgeUp` are false.
        let grows = !matches!(m.kind, Kind::ZombieHorse | Kind::SkeletonHorse);
        if m.age < 0 && !m.age_locked && grows {
            m.age += 1;
        } else if m.age > 0 {
            m.age -= 1;
        }
        super::age_lock::tick(t);
        let m = t.mob();
        if m.age != 0 {
            m.in_love = 0;
        }
        if m.in_love > 0 {
            m.in_love -= 1;
            if m.in_love % 10 == 0 {
                // `Animal.aiStep`: the heart particle is the client's, but its speed and
                // position are drawn on the server too.
                let r = &mut m.random;
                let _ = (r.next_gaussian(), r.next_gaussian(), r.next_gaussian());
                let _ = (r.next_double(), r.next_double(), r.next_double());
            }
        }
        // `ItemBasedSteering.tickBoost`.
        if m.boosting {
            m.boost_time += 1;
            if m.boost_time > m.boost_total {
                m.boosting = false;
            }
        }
        let baby = m.age < 0;
        if baby != m.baby {
            m.baby = baby;
            let dims = mob_dimensions(t.mob_ref());
            t.core_mut().set_dims(dims);
            t.core_mut().mark_data_dirty();
            // `AgeableMob.ageBoundaryReached`: grown up in a boat without room for it
            // (`hasEnoughSpaceFor`: narrower than the boat), it gets off.
            let id = t.id;
            if !baby
                && let Some(v) = t.ents.vehicle_of(id)
                && t.ents.boat(v).is_some()
                && t.ents
                    .store
                    .get(v)
                    .is_some_and(|e| dims.width >= e.dims().width)
            {
                Game::stop_riding(t.ents, t.env, id);
            }
        }
    }
    if !kind.classic() {
        fam::ai_step(t);
    }
}

/// `customServerAiStep` (enderman teleports in daylight).
pub fn custom_server_ai_step(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().kind.classic() {
        fam::custom_server_ai_step(t);
        return;
    }
    if t.mob_ref().kind != Kind::Enderman {
        return;
    }
    if t.cx.env.is_bright_outside()
        && t.mob_ref().tick_count >= classic::enderman(t.mob_ref()).target_change_time + 600
    {
        let br = t.light_magic_value();
        let sky = super::can_see_sky(t.level, t.block_pos());
        let roll = t.mob().random.next_float() * 30.0;
        if br > 0.5 && sky && roll < (br - 0.4) * 2.0 {
            t.mob().target = None;
            super::goals::enderman_set_target(t, None);
            let id = t.id;
            if crate::gameplay_actions::enderman_escape(
                t.ents,
                id,
                crate::gameplay_actions::escape_reason::RUNAWAY,
            ) {
                teleport_randomly(t.level, t.ents, t.env, t.cx, id);
            }
        }
    }
}

/// `Creeper.causeFallDamage`: a fall shortens the fuse.
pub fn on_fall_damage(t: &mut Tick<'_, '_>, distance: f64) {
    if !t.mob_ref().kind.classic() {
        fam::on_fall_damage(t, distance);
        return;
    }
    if t.mob_ref().kind == Kind::Creeper {
        let c = classic::creeper_mut(t.mob());
        let add = (distance * 1.5) as i32;
        c.swell += add;
        if c.swell > c.max_swell - 5 {
            c.swell = c.max_swell - 5;
        }
    }
}

/// `Zombie.doHurtTarget`: a burning zombie sets its target on fire.
pub fn after_attack(t: &mut Tick<'_, '_>, target: EntityId) {
    if !t.mob_ref().kind.classic() {
        fam::after_attack(t, target);
        return;
    }
    if t.mob_ref().kind != Kind::Zombie {
        return;
    }
    // `Zombie.doHurtTarget`: a burning zombie with an empty main hand sets its target on fire
    // (chance and seconds from the local effective difficulty).
    let empty = t
        .mob_ref()
        .equipment
        .get(crate::item::EquipmentSlot::MainHand)
        .is_empty();
    if !empty || !t.mob_ref().is_on_fire() {
        return;
    }
    let diff = crate::level::difficulty::at(t.level, t.block_pos()).effective;
    if t.mob().random.next_float() < diff * 0.3 {
        super::living::ignite_by(
            t.level.game_data(),
            t.ents,
            target,
            2 * diff as i32 * 20,
            Some(t.id),
        );
    }
}

/// `#edible_for_sheep`.
pub fn edible_for_sheep(data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
    crate::block::place::tags::EDIBLE_FOR_SHEEP.has(data, state)
}

/// `EatBlockGoal.tick` at the bite: grass becomes dirt, tall grass disappears.
pub fn eat_block(t: &mut Tick<'_, '_>) {
    let pos = t.block_pos();
    let griefing = t.env.rules.bool(Rule::MOB_GRIEFING);
    if edible_for_sheep(t.level.game_data(), t.level.block(pos)) {
        if griefing && t.may_change_block(pos, BlockState::AIR) {
            t.cx.actions.push(WorldAction::DestroyBlock(pos, false));
        }
    } else {
        let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
        if t.level.block(below).block() != ids::GRASS_BLOCK {
            return;
        }
        if griefing && t.may_change_block(below, ids::DIRT.default_state()) {
            let grass = i32::from(ids::GRASS_BLOCK.default_state().0);
            t.cx.actions
                .push(WorldAction::LevelEvent(2001, below, grass));
            t.cx.actions
                .push(WorldAction::SetBlock(below, ids::DIRT.default_state(), 2));
        }
    }
    // `Sheep.ate`: `Mob.ate` (the eat game event), the wool grows back, babies grow up.
    let at = t.pos();
    super::living::post_game_event(t, crate::game_events::events().eat, at, None);
    // Bukkit's `SheepRegrowWoolEvent`: cancelled, the wool stays off.
    let regrow = !*t.mob_ref().sheared
        || crate::gameplay_actions::allowed_split(
            t.level,
            t.ents,
            crate::gameplay_actions::action::SHEEP_REGROW_WOOL,
            t.id,
            |a| a,
        );
    let m = t.mob();
    if regrow {
        *m.sheared = false;
    }
    if m.baby && !m.age_locked {
        m.age = (m.age + 60 * 20).min(0);
    }
    t.core_mut().mark_data_dirty();
}

/// `Mob.lookAt(entity, yMax, xMax)`: turns the body.
pub fn look_at_entity(t: &mut Tick<'_, '_>, o: Other, y_max: f32, x_max: f32) {
    let p = t.pos();
    let xd = o.pos.x - p.x;
    let zd = o.pos.z - p.z;
    let yd = o.eye_y - t.eye_y();
    let sd = (xd * xd + zd * zd).sqrt();
    let y_rot_d = atan2_deg(zd, xd) as f32 - 90.0;
    let x_rot_d = -(atan2_deg(yd, sd) as f32);
    let mut rot = t.core().rot();
    let lerp =
        |a: f32, b: f32, max: f32| a + hybrid_base::math::wrap_degrees_f(b - a).clamp(-max, max);
    rot.x_rot = lerp(rot.x_rot, x_rot_d, x_max);
    rot.y_rot = lerp(rot.y_rot, y_rot_d, y_max);
    t.core_mut().set_rot(rot);
}

/// `Mob.lookAt(entity, yMax, xMax)` of another mob `who` (a rider turning its vehicle).
pub fn look_at_entity_as(t: &mut Tick<'_, '_>, who: EntityId, o: Other, y_max: f32, x_max: f32) {
    let Some(me) = t.other(who) else {
        return;
    };
    let xd = o.pos.x - me.pos.x;
    let zd = o.pos.z - me.pos.z;
    let yd = o.eye_y - me.eye_y;
    let sd = (xd * xd + zd * zd).sqrt();
    let y_rot_d = atan2_deg(zd, xd) as f32 - 90.0;
    let x_rot_d = -(atan2_deg(yd, sd) as f32);
    let Some(mut rot) = t.ents.store.get(who).map(|e| e.rot()) else {
        return;
    };
    let lerp =
        |a: f32, b: f32, max: f32| a + hybrid_base::math::wrap_degrees_f(b - a).clamp(-max, max);
    rot.x_rot = lerp(rot.x_rot, x_rot_d, x_max);
    rot.y_rot = lerp(rot.y_rot, y_rot_d, y_max);
    if let Some(mut e) = t.ents.store.get_mut(who) {
        e.set_rot(rot);
    }
}

/// `Creeper.setSwellDir`.
pub fn set_swell_dir(t: &mut Tick<'_, '_>, dir: i32) {
    if classic::creeper(t.mob_ref()).swell_dir != dir {
        classic::creeper_mut(t.mob()).swell_dir = dir;
        t.core_mut().mark_data_dirty();
    }
}

/// `DATA_CREEPY` of the ticking enderman (open mouth, screaming).
pub fn set_creepy(t: &mut Tick<'_, '_>, on: bool) {
    if classic::enderman(t.mob_ref()).creepy != on {
        classic::enderman_mut(t.mob()).creepy = on;
        t.core_mut().mark_data_dirty();
    }
}

/// `EnderMan.setBeingStaredAt` / `DATA_STARED_AT` of the ticking enderman.
pub fn set_stared_at(t: &mut Tick<'_, '_>, on: bool) {
    if classic::enderman(t.mob_ref()).stared_at != on {
        classic::enderman_mut(t.mob()).stared_at = on;
        t.core_mut().mark_data_dirty();
    }
}

/// `EnderMan.hurtServer`: other damage than from a living entity makes it teleport (9 in
/// 10).
pub fn after_hurt(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    source: DamageSource,
) {
    let living_cause = source
        .cause
        .is_some_and(|c| ents.mob(c).is_some() || ents.player(c).is_some());
    let Some(m) = ents.mob_mut(id) else {
        return;
    };
    if m.kind != Kind::Enderman {
        return;
    }
    // `teleport()` does nothing for a dead enderman.
    if !living_cause
        && m.random.next_int_bounded(10) != 0
        && m.is_alive()
        && crate::gameplay_actions::enderman_escape(
            ents,
            id,
            crate::gameplay_actions::escape_reason::INDIRECT,
        )
    {
        teleport_randomly(level, ents, env, cx, id);
    }
}

/// Whether the ticking mob has its living flag "using item" (skeletons drawing their bow).
pub fn living_flags(m: &MobData) -> u8 {
    fam::living_flags(m)
}

/// The wool of each sheep colour (`DyeColor` order).
pub const SHEEP_WOOL: [&str; 16] = [
    names::item::WHITE_WOOL,
    names::item::ORANGE_WOOL,
    names::item::MAGENTA_WOOL,
    names::item::LIGHT_BLUE_WOOL,
    names::item::YELLOW_WOOL,
    names::item::LIME_WOOL,
    names::item::PINK_WOOL,
    names::item::GRAY_WOOL,
    names::item::LIGHT_GRAY_WOOL,
    names::item::CYAN_WOOL,
    names::item::PURPLE_WOOL,
    names::item::BLUE_WOOL,
    names::item::BROWN_WOOL,
    names::item::GREEN_WOOL,
    names::item::RED_WOOL,
    names::item::BLACK_WOOL,
];

/// One loot entry: an item with a uniform count, smelted when the mob burns.
struct Drop {
    item: &'static str,
    min: i32,
    max: i32,
    smelted: Option<&'static str>,
    player_kill: bool,
}

const fn drop(item: &'static str, min: i32, max: i32) -> Drop {
    Drop {
        item,
        min,
        max,
        smelted: None,
        player_kill: false,
    }
}

const fn meat(item: &'static str, min: i32, max: i32, smelted: &'static str) -> Drop {
    Drop {
        item,
        min,
        max,
        smelted: Some(smelted),
        player_kill: false,
    }
}

/// The items of `entities/<kind>` of the 26.3 loot tables without looting: one pool per
/// entry. `killed_by_player`, `on_fire` and the sheep's wool decide the conditional parts.
pub fn death_loot(m: &mut MobData, killed_by_player: bool) -> Vec<crate::item::ItemStack> {
    if m.kind.family() == fam::Family::Boss {
        return super::boss::death_loot(m, killed_by_player);
    }
    let pools: &[Drop] = match m.kind {
        Kind::Zombie => &[drop(names::item::ROTTEN_FLESH, 0, 2)],
        Kind::Skeleton => &[
            drop(names::entity_type::ARROW, 0, 2),
            drop(names::item::BONE, 0, 2),
        ],
        Kind::Creeper => &[drop(names::item::GUNPOWDER, 0, 2)],
        Kind::Spider => &[
            drop(names::item::STRING, 0, 2),
            Drop {
                item: names::item::SPIDER_EYE,
                min: -1,
                max: 1,
                smelted: None,
                player_kill: true,
            },
        ],
        Kind::Enderman => &[drop(names::entity_type::ENDER_PEARL, 0, 1)],
        Kind::Cow => &[
            drop(names::item::LEATHER, 0, 2),
            meat(names::item::BEEF, 1, 3, names::item::COOKED_BEEF),
        ],
        Kind::Pig => &[meat(
            names::item::PORKCHOP,
            1,
            3,
            names::item::COOKED_PORKCHOP,
        )],
        Kind::Chicken => &[
            drop(names::item::FEATHER, 0, 2),
            meat(names::item::CHICKEN, 1, 1, names::item::COOKED_CHICKEN),
        ],
        Kind::Sheep => &[meat(names::item::MUTTON, 1, 2, names::item::COOKED_MUTTON)],
        _ => &[],
    };
    let on_fire = m.is_on_fire();
    let mut out = Vec::new();
    let push = |name: &str, count: i32, out: &mut Vec<crate::item::ItemStack>| {
        if count > 0
            && let Some(id) = hybrid_data::registry::ITEM.id(name)
        {
            out.push(crate::item::ItemStack::new(id, count));
        }
    };
    for d in pools {
        if d.player_kill && !killed_by_player {
            continue;
        }
        let count = m.random.next_int_between_inclusive(d.min, d.max);
        let name = match d.smelted {
            Some(cooked) if on_fire => cooked,
            _ => d.item,
        };
        push(name, count, &mut out);
    }
    match m.kind {
        Kind::Zombie => {
            // The rare drop: `killed_by_player` and a 2.5 % chance.
            if killed_by_player && m.random.next_float() < 0.025 {
                let rare = [
                    names::item::IRON_INGOT,
                    names::item::CARROT,
                    names::item::POTATO,
                ];
                let i = usize::try_from(m.random.next_int_bounded(3)).unwrap_or(0);
                push(rare[i], 1, &mut out);
            }
        }
        Kind::Sheep if !*m.sheared => {
            push(
                SHEEP_WOOL[usize::from(classic::sheep(m).color & 15)],
                1,
                &mut out,
            );
        }
        _ => {}
    }
    out
}

/// The malus table while the mob looks for a path (between `onPathfindingStart` and
/// `onPathfindingDone`).
pub fn pathfinding_malus(m: &MobData) -> &'static MalusTable {
    if m.kind == Kind::Sniffer && (m.is_on_fire() || m.fluids.in_water()) {
        fam::brainy::sniffer::MALUS_IN_WATER
    } else {
        mob_malus(m)
    }
}

/// The path costs of a mob: its kind's, or those a creaking gets from its heart
/// (`Creaking.setTransient`).
pub fn mob_malus(m: &MobData) -> &'static MalusTable {
    if fam::mount::creaking::heart_bound(m) {
        fam::mount::creaking::HEART_BOUND_MALUS
    } else if m.kind == Kind::Frog && fam::brainy::state(m).water_malus_cleared {
        fam::brainy::frog::MALUS_WATER_CLEARED
    } else if m.follow_water_free {
        fam::companion::following_owner_malus(m.kind)
    } else {
        m.kind.malus()
    }
}
