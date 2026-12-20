//! Brain AI mobs: piglins, piglin brutes, hoglins, zoglins, goats, axolotls, frogs, tadpoles,
//! armadillos and sniffers.
//!
//! Each kind builds its brain in `init` (Vanilla's `Brain.Provider` and `XAi.getActivities`)
//! and ticks it in `custom_server_ai_step` (`brain.tick`, then `XAi.updateActivity`). The
//! kind specific behaviours and sensors are the [`Behavior`] and [`Sensor`] values here.

pub mod armadillo;
pub mod axolotl;
pub mod frog;
pub mod goat;
pub mod hoglin;
pub mod piglin;
pub mod sniffer;

use hybrid_base::random::LegacyRandom;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::names;
use hybrid_nbt::Compound;
use hybrid_world::entity::{Dimensions, EntityId};

use super::{FamilyHooks, Hurt, Interact, SpawnContext, SpawnReason};
use crate::entity_data::DataWriter;
use crate::item::ItemStack;
use crate::mob::animal::Interaction;
use crate::mob::brain::behavior::Shape;
use crate::mob::brain::{self, MemoryStatus, MemoryType};
use crate::mob::kinds::DefaultSound;
use crate::mob::{Environment, Kind, MobData, Tick};
use crate::state::Level;
use crate::state::damage::DamageSource;

/// The family's hooks.
#[derive(Debug)]
pub struct Hooks;

pub use crate::state::mob::fam::brainy::{Behavior, Goal, Sensor, State};

/// The ticking mob's family state.
pub fn state(m: &MobData) -> &State {
    static EMPTY: std::sync::OnceLock<State> = std::sync::OnceLock::new();
    match &m.ext {
        super::Ext::Brainy(s) => s,
        _ => EMPTY.get_or_init(State::default),
    }
}

/// The family state, mutably (created on first use).
pub fn state_mut(m: &mut MobData) -> &mut State {
    if !matches!(m.ext, super::Ext::Brainy(_)) {
        m.ext = super::Ext::Brainy(State::default());
    }
    match &mut m.ext {
        super::Ext::Brainy(s) => s,
        _ => unreachable!("set above"),
    }
}

/// Whether an item is in an item tag of the data packs.
pub fn item_in_tag(
    data: Option<&hybrid_gamedata::GameData>,
    item: u16,
    tag: hybrid_data::tags::ItemTag,
) -> bool {
    data.is_some_and(|d| d.tags.item(item, tag))
}

/// Whether a stack is of the named item.
pub fn is_item(stack: &ItemStack, name: &str) -> bool {
    !stack.is_empty() && crate::item::item_id(stack).name() == name
}

/// `makeSound(sound)`: the mob's volume and voice pitch.
pub fn make_sound(t: &mut Tick<'_, '_>, sound: &str) {
    let id = t.id;
    crate::mob::combat::mob_sound(t.ents, t.env, id, sound);
}

/// `level.playSound(null, body, sound, source, volume, pitch)`.
pub fn sound_at(
    t: &mut Tick<'_, '_>,
    sound: &str,
    source: hybrid_protocol::packets::play::clientbound::SoundSource,
    volume: f32,
    pitch: f32,
) {
    if t.mob_ref().silent {
        return;
    }
    let pos = t.pos();
    let seed = crate::output::sound_seed(&t.level.seeds);
    crate::output::play_sound(t.env.out, None, pos, sound, source, volume, pitch, seed);
}

/// `level.playSound(null, mob, sound, source, volume, pitch)`: a sound that follows the mob.
pub fn entity_sound_at(
    t: &mut Tick<'_, '_>,
    sound: &str,
    source: hybrid_protocol::packets::play::clientbound::SoundSource,
    volume: f32,
    pitch: f32,
) {
    crate::survival::play_entity_sound(
        &t.level.seeds,
        t.env.out,
        t.ents,
        None,
        t.id,
        sound,
        source,
        volume,
        pitch,
    );
}

/// `level.broadcastEntityEvent(body, event)`.
pub fn entity_event(t: &mut Tick<'_, '_>, event: i8) {
    let id = t.id;
    crate::mob::living::entity_event(t, id, event);
}

/// A tick context for a hit (`hurtServer` overrides use the brain).
pub fn hurt_tick<'a, 'e>(h: &'a mut Hurt<'_, 'e>) -> Tick<'a, 'e> {
    Tick {
        level: h.level,
        ents: &mut *h.ents,
        env: &mut *h.env,
        cx: &mut *h.cx,
        id: h.target,
    }
}

/// The living entity that caused a damage source.
pub fn living_cause(t: &Tick<'_, '_>, source: &DamageSource) -> Option<EntityId> {
    source
        .cause
        .filter(|&c| t.ents.player(c).is_some() || t.ents.mob(c).is_some())
}

/// `getValue(PIGLINS_ZOMBIFY, position())`: the `gameplay/piglins_zombify` attribute of the
/// biome at the mob, else the dimension type's.
pub fn zombifies(t: &Tick<'_, '_>) -> bool {
    let p = t.pos();
    crate::mob::spawn::biome_at(t.level, hybrid_base::BlockPos::containing(p.x, p.y, p.z))
        .and_then(|b| b.piglins_zombify)
        .unwrap_or(t.level.settings.piglins_zombify)
}

/// `Mob.convertTo(type, ConversionParams.single(this, keepEquipment, preserveLoot))`: the new
/// mob takes the place of this one, which is discarded. `reason` is the plugins'
/// `crate::hooks::codes::transform_reason`; `None` when a plugin cancelled the conversion.
pub fn convert_to(
    t: &mut Tick<'_, '_>,
    kind: Kind,
    keep_equipment: bool,
    preserve_loot: bool,
    reason: u32,
) -> Option<EntityId> {
    let seed = t.mob().random.next_long_seed();
    let mut new = MobData::new(kind, seed);
    crate::mob::conversion::copy_data(
        t.level.game_data(),
        t.mob_ref(),
        &mut new,
        keep_equipment,
        preserve_loot,
    );
    let flags = crate::mob::conversion::copied_flags(t.core().flags(), t.mob_ref());
    let (pos, velocity, rot) = {
        let c = t.core();
        (c.pos(), c.velocity(), c.rot())
    };
    let uuid = crate::seeds::new_uuid(&t.level.seeds);
    if !t.ents.transforming(t.id, kind.type_id(), uuid, reason) {
        return None;
    }
    let id = crate::mob::spawn(t.ents, t.level.network_ids(), uuid, pos, rot, new);
    let old_uuid = t.core().uuid();
    if !t.spawned(id, crate::hooks::codes::spawn_reason::CONVERSION, old_uuid) {
        return None;
    }
    if let Some(mut e) = t.ents.store.get_mut(id) {
        e.set_velocity(velocity);
    }
    crate::mob::conversion::finish(t, id, flags);
    let m = t.mob();
    m.removed = true;
    m.dead = true;
    Some(id)
}

/// Seeds for converted and offspring mobs.
trait NextSeed {
    fn next_long_seed(&mut self) -> i64;
}

impl NextSeed for LegacyRandom {
    fn next_long_seed(&mut self) -> i64 {
        use hybrid_base::random::RandomSource;
        self.next_long()
    }
}

/// `Animal.finalizeSpawnChildFromBreeding` without the child: both parents rest, the love
/// ends and experience drops.
pub fn finalize_child_from_breeding(t: &mut Tick<'_, '_>, partner: EntityId) {
    use hybrid_base::random::RandomSource;
    crate::mob::animal::award_breeding(t.level.game_data(), t.ents, t.id, partner, None);
    for id in [t.id, partner] {
        if let Some(m) = t.ents.mob_mut(id) {
            m.age = 6000;
            m.in_love = 0;
            m.love_cause = None;
        }
    }
    entity_event(t, 18);
    if t.env.rules.bool(crate::rules::Rule::MOB_DROPS) {
        let xp = t.mob().random.next_int_bounded(7) + 1;
        let pos = t.pos();
        crate::mob::combat::award_experience(t.env, pos, xp);
    }
}

/// The family's `spawnChildFromBreeding` overrides (frogs get pregnant, sniffers lay an
/// egg); `false` for the default.
pub fn custom_breed(t: &mut Tick<'_, '_>, partner: EntityId) -> bool {
    match t.mob_ref().kind {
        Kind::Frog => frog::spawn_child_from_breeding(t, partner),
        Kind::Sniffer => sniffer::spawn_child_from_breeding(t, partner),
        _ => return false,
    }
    true
}

/// The family's `canMate` additions (sniffers only mate while idle).
pub fn can_mate(a: &MobData, b: &MobData) -> bool {
    if a.kind == Kind::Sniffer {
        return sniffer::can_mate(a) && sniffer::can_mate(b);
    }
    true
}

/// The items of a gift loot table with the mob as `THIS_ENTITY` (`dropFromGiftLootTable`).
pub fn gift_loot(t: &mut Tick<'_, '_>, table: &str) -> Vec<ItemStack> {
    interaction_loot(
        t.level,
        t.ents,
        t.env.types,
        t.env.random,
        t.id,
        table,
        &InteractionParams::Gift,
    )
}

/// The parameter set of an entity's own loot table besides its death loot.
#[derive(Debug, Clone, Copy)]
pub enum InteractionParams<'a> {
    /// `LootContextParamSets.GIFT`: `ORIGIN`, `THIS_ENTITY`.
    Gift,
    /// `LootContextParamSets.SHEARING`: `ORIGIN`, `THIS_ENTITY`, `TOOL`.
    Shearing(&'a ItemStack),
    /// `LootContextParamSets.ENTITY_INTERACT`: `TARGET_ENTITY`, `INTERACTING_ENTITY` (if
    /// any) and `TOOL`, without `THIS_ENTITY` or `ORIGIN`.
    Interact {
        tool: &'a ItemStack,
        interacting: Option<EntityId>,
    },
}

/// `LivingEntity.dropFromLootTable` of the entity `id`'s gift, shearing or interaction table:
/// the table's random sequence, else `random` (the level random).
pub fn interaction_loot(
    level: &Level,
    ents: &crate::state::Entities,
    types: &crate::state::damage::DamageTypes,
    random: &mut LegacyRandom,
    id: EntityId,
    table: &str,
    params: &InteractionParams<'_>,
) -> Vec<ItemStack> {
    let mut out = Vec::new();
    let Some(data) = level.game_data() else {
        return out;
    };
    if !data.loot.has_table(table) {
        return out;
    }
    let Some(this) = crate::mob::attack::facts(level.game_data(), ents, id) else {
        return out;
    };
    let none_level = |_: &str| 0;
    let entity = crate::loot::EntityLootContext {
        this,
        attacker: None,
        direct_attacker: None,
        last_damage_player: None,
        source: None,
        types,
        tags: data,
        attacker_enchantment_level: &none_level,
        ids: crate::loot::LootEntities::default(),
    };
    let (tool, interact) = match *params {
        InteractionParams::Gift => (None, None),
        InteractionParams::Shearing(tool) => (Some(tool), None),
        InteractionParams::Interact { tool, interacting } => (Some(tool), Some(interacting)),
    };
    let enchantment_level = |name: &str| tool.map_or(0, |t| data.enchantment_level(t, name));
    let in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let holder_set = |registry: &str, entry: &str| data.holder_set(registry, entry);
    let world = crate::loot::LevelLootWorld::of(level, ents, Some(id));
    let base = crate::loot::LootContext {
        tool,
        enchantment_level: &enchantment_level,
        item_in_tag: &in_tag,
        enchanting: Some(&data.enchanting),
        holder_set: &holder_set,
        world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
        ..crate::loot::LootContext::empty()
    };
    let ctx = match interact {
        // `TARGET_ENTITY` is the mob; the entity conditions read the level.
        Some(interacting) => crate::loot::LootContext {
            target_entity: Some(id),
            interacting_entity: interacting,
            ..base
        },
        None => crate::loot::LootContext {
            origin: ents.store.get(id).map(|e| e.pos()),
            this_entity: Some(id),
            this_present: true,
            entity: Some(&entity),
            ..base
        },
    };
    match data.loot.random_sequence(table) {
        Some(key) => level.with_random_sequence(key, |r| {
            data.loot.roll(level.game_data(), table, &ctx, r, &mut out);
        }),
        None => data
            .loot
            .roll(level.game_data(), table, &ctx, random, &mut out),
    }
    out
}

/// `Mob.getTargetFromBrain`: keeps `MobData.target` in sync with `ATTACK_TARGET`.
pub fn sync_target(t: &mut Tick<'_, '_>) {
    let target = brain::brain_ref(t).entity(MemoryType::AttackTarget);
    if !crate::mob::brain::target_changed(t, target) {
        return;
    }
    t.mob().target = target;
}

/// `setAggressive`.
pub fn set_aggressive(t: &mut Tick<'_, '_>, on: bool) {
    if t.mob_ref().aggressive != on {
        t.mob().aggressive = on;
        t.core_mut().mark_data_dirty();
    }
}

impl FamilyHooks for Hooks {
    type Goal = Goal;

    fn ambient_sound_interval(kind: Kind) -> i32 {
        // `Monster`s (piglins, the zoglin) 80; the others are `Animal`s or fish (120), also
        // the hostile hoglin.
        match kind {
            Kind::Piglin | Kind::PiglinBrute | Kind::Zoglin => 80,
            _ => 120,
        }
    }

    fn ageable(kind: Kind) -> bool {
        matches!(
            kind,
            Kind::Hoglin
                | Kind::Goat
                | Kind::Axolotl
                | Kind::Frog
                | Kind::Armadillo
                | Kind::Sniffer
        )
    }

    fn remove_when_far_away(kind: Kind) -> bool {
        // Hoglins (`removeWhenFarAway` true) and the monsters; animals stay.
        matches!(
            kind,
            Kind::Hoglin | Kind::Zoglin | Kind::Piglin | Kind::PiglinBrute | Kind::Tadpole
        )
    }

    fn remove_when_far_away_mob(m: &MobData, _dist_sqr: f64) -> bool {
        match m.kind {
            // `Axolotl.removeWhenFarAway`: wild ones despawn far from players like fish and
            // leave room in the axolotls cap.
            Kind::Axolotl => !state(m).from_bucket && m.custom_name.is_none(),
            kind => Self::remove_when_far_away(kind),
        }
    }

    fn requires_custom_persistence(m: &MobData) -> bool {
        match m.kind {
            Kind::Axolotl | Kind::Tadpole => state(m).from_bucket,
            _ => false,
        }
    }

    fn breathes_underwater(kind: Kind) -> bool {
        matches!(
            kind,
            Kind::Axolotl | Kind::Frog | Kind::Tadpole | Kind::Zoglin
        )
    }

    fn fall_damage_immune(kind: Kind) -> bool {
        // `Goat`, `Frog`: the safe fall distance and fall damage multiplier come from their
        // attributes; none of the family is immune.
        let _ = kind;
        false
    }

    fn malus(kind: Kind) -> &'static crate::mob::path::MalusTable {
        match kind {
            Kind::Piglin | Kind::PiglinBrute => piglin::MALUS,
            Kind::Goat => goat::MALUS,
            Kind::Axolotl => axolotl::MALUS,
            Kind::Frog => frog::MALUS,
            Kind::Sniffer => sniffer::MALUS,
            // `WaterAnimal`'s constructor.
            Kind::Tadpole => &[(crate::mob::path::PathType::Water, 0.0)],
            _ => &[],
        }
    }

    fn sound_source(kind: Kind) -> hybrid_protocol::packets::play::clientbound::SoundSource {
        use hybrid_protocol::packets::play::clientbound::SoundSource;
        match kind {
            Kind::Piglin | Kind::PiglinBrute | Kind::Hoglin | Kind::Zoglin => SoundSource::Hostile,
            _ => SoundSource::Neutral,
        }
    }

    fn sound_volume(kind: Kind) -> f32 {
        match kind {
            Kind::Sniffer => 2.0,
            _ => 1.0,
        }
    }

    fn ambient_sound(
        _data: Option<&hybrid_gamedata::GameData>,
        m: &mut MobData,
    ) -> Option<&'static str> {
        match m.kind {
            Kind::Piglin => piglin::ambient_sound(m),
            Kind::PiglinBrute => piglin::brute_ambient_sound(m),
            Kind::Hoglin => hoglin::ambient_sound(m),
            Kind::Zoglin => Some(hoglin::zoglin_ambient_sound(m)),
            Kind::Goat => Some(goat::sound(m, "ambient")),
            Kind::Axolotl => Some(axolotl::ambient_sound(m)),
            Kind::Frog => Some(names::sound_event::ENTITY_FROG_AMBIENT),
            Kind::Tadpole => None,
            Kind::Armadillo => armadillo::ambient_sound(m),
            Kind::Sniffer => sniffer::ambient_sound(m),
            _ => Some(m.kind.default_sound(DefaultSound::Ambient)),
        }
    }

    fn hurt_sound(_data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
        match m.kind {
            Kind::Goat => goat::sound(m, "hurt"),
            Kind::Tadpole => names::sound_event::ENTITY_TADPOLE_HURT,
            Kind::Armadillo => armadillo::hurt_sound(m),
            _ => m.kind.default_sound(DefaultSound::Hurt),
        }
    }

    fn death_sound(_data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> &'static str {
        match m.kind {
            Kind::Goat => goat::sound(m, "death"),
            _ => m.kind.default_sound(DefaultSound::Death),
        }
    }

    fn experience_reward(m: &mut MobData) -> i32 {
        use hybrid_base::random::RandomSource;
        match m.kind {
            // `Piglin.getBaseExperienceReward`: only `xpReward`; the brute has the equipment bonus
            // of `Mob.getBaseExperienceReward`.
            Kind::Piglin => 5,
            Kind::PiglinBrute => crate::mob::fam::undead::zombies::equipment_experience(m, 20),
            Kind::Hoglin => {
                if m.baby {
                    3
                } else {
                    5
                }
            }
            Kind::Zoglin => 5,
            Kind::Tadpole => 0,
            _ => 1 + m.random.next_int_bounded(3),
        }
    }

    fn dimensions(m: &MobData) -> Option<Dimensions> {
        if !m.baby {
            return None;
        }
        match m.kind {
            Kind::Hoglin | Kind::Zoglin => Some(Dimensions {
                width: 0.75,
                height: 0.85,
            }),
            Kind::Piglin => Some(Dimensions {
                width: 0.49,
                height: 0.98,
            }),
            Kind::Goat => Some(Dimensions {
                width: 0.9 * 0.5,
                height: 1.3 * 0.5,
            }),
            Kind::Armadillo => Some(Dimensions {
                width: 0.7 * 0.6,
                height: 0.65 * 0.6,
            }),
            Kind::Sniffer => Some(Dimensions {
                width: 1.9 * 0.5,
                height: 1.75 * 0.5,
            }),
            _ => None,
        }
    }

    fn walk_target_value(kind: Kind, level: &Level, env: &Environment, pos: BlockPos) -> f64 {
        match kind {
            Kind::Hoglin
            | Kind::Zoglin
            | Kind::Goat
            | Kind::Frog
            | Kind::Armadillo
            | Kind::Sniffer => {
                // Brain mobs walk by memories; their `getWalkTargetValue` only matters for
                // random positions.
                match kind {
                    Kind::Hoglin => hoglin::walk_target_value(level, pos),
                    Kind::Armadillo => armadillo::walk_target_value(level, env, pos),
                    _ => crate::mob::kinds::base_walk_target_value(
                        kind.is_monster(),
                        level,
                        env,
                        pos,
                    ),
                }
            }
            Kind::Axolotl | Kind::Tadpole => 0.0,
            _ => crate::mob::kinds::base_walk_target_value(kind.is_monster(), level, env, pos),
        }
    }

    fn check_spawn_rules(
        kind: Kind,
        level: &Level,
        env: &Environment,
        pos: BlockPos,
        random: &mut LegacyRandom,
        reason: SpawnReason,
    ) -> bool {
        let below = level.block(BlockPos::new(pos.x, pos.y - 1, pos.z));
        let tags = crate::block::block_tags();
        match kind {
            // `checkPiglinSpawnRules`, `checkHoglinSpawnRules`.
            Kind::Piglin | Kind::Hoglin => below.block().name() != names::block::NETHER_WART_BLOCK,
            Kind::PiglinBrute | Kind::Zoglin => {
                crate::mob::spawn::default_spawn_rules(kind, level, env, pos, random, reason)
            }
            // `Goat.checkGoatSpawnRules`.
            Kind::Goat => {
                tags.goats_spawnable_on.contains(below) && animal_bright(level, pos, reason)
            }
            // `Axolotl.checkAxolotlSpawnRules`.
            Kind::Axolotl => tags.axolotls_spawnable_on.contains(below),
            // `Frog.checkFrogSpawnRules`.
            Kind::Frog => {
                tags.frogs_spawnable_on.contains(below) && animal_bright(level, pos, reason)
            }
            // `Armadillo.checkArmadilloSpawnRules`.
            Kind::Armadillo => {
                tags.armadillo_spawnable_on.contains(below) && animal_bright(level, pos, reason)
            }
            Kind::Tadpole => true,
            _ => crate::mob::spawn::default_spawn_rules(kind, level, env, pos, random, reason),
        }
    }

    fn is_food(game_data: Option<&hybrid_gamedata::GameData>, kind: Kind, item: u16) -> bool {
        let tag = match kind {
            Kind::Hoglin => hybrid_data::tags::item::HOGLIN_FOOD,
            Kind::Goat => hybrid_data::tags::item::GOAT_FOOD,
            Kind::Axolotl => hybrid_data::tags::item::AXOLOTL_FOOD,
            Kind::Frog => hybrid_data::tags::item::FROG_FOOD,
            Kind::Armadillo => hybrid_data::tags::item::ARMADILLO_FOOD,
            Kind::Sniffer => hybrid_data::tags::item::SNIFFER_FOOD,
            _ => return false,
        };
        item_in_tag(game_data, item, tag)
    }

    fn init(m: &mut MobData) {
        state_mut(m);
        match m.kind {
            Kind::Piglin | Kind::PiglinBrute => piglin::init(m),
            Kind::Hoglin | Kind::Zoglin => hoglin::init(m),
            Kind::Goat => goat::init(m),
            Kind::Axolotl => axolotl::init(m),
            Kind::Frog | Kind::Tadpole => frog::init(m),
            Kind::Armadillo => armadillo::init(m),
            Kind::Sniffer => sniffer::init(m),
            _ => {}
        }
    }

    fn finalize_spawn(
        game_data: Option<&hybrid_gamedata::GameData>,
        m: &mut MobData,
        ctx: &mut SpawnContext<'_>,
    ) {
        match m.kind {
            Kind::Piglin | Kind::PiglinBrute => piglin::finalize_spawn(game_data, m, ctx),
            Kind::Hoglin | Kind::Zoglin => hoglin::finalize_spawn(m, ctx),
            Kind::Goat => goat::finalize_spawn(m, ctx),
            Kind::Axolotl => axolotl::finalize_spawn(m, ctx),
            Kind::Frog => frog::finalize_spawn(game_data, m, ctx),
            Kind::Armadillo | Kind::Sniffer => animal_group_baby(m, ctx),
            _ => {}
        }
    }

    fn ai_step_start(t: &mut Tick<'_, '_>) {
        if t.mob_ref().kind == Kind::Tadpole {
            frog::tadpole_flop(t);
        }
    }

    fn ai_step(t: &mut Tick<'_, '_>) {
        match t.mob_ref().kind {
            Kind::Hoglin | Kind::Zoglin => hoglin::ai_step(t),
            Kind::Goat => goat::ai_step(t),
            Kind::Tadpole => frog::tadpole_ai_step(t),
            Kind::Armadillo => armadillo::ai_step(t),
            _ => {}
        }
    }

    fn before_tick(t: &mut Tick<'_, '_>) {
        match t.mob_ref().kind {
            Kind::Axolotl => axolotl::before_tick(t),
            Kind::Armadillo => armadillo::before_tick(t),
            Kind::Sniffer => sniffer::before_tick(t),
            Kind::Piglin => piglin::before_tick(t),
            _ => {}
        }
    }

    fn after_tick(t: &mut Tick<'_, '_>) {
        if t.mob_ref().kind == Kind::Armadillo {
            armadillo::after_tick(t);
        }
    }

    fn register_goals(m: &mut MobData) {
        // A tadpole is an `AbstractFish`: the fish goals besides its brain.
        if m.kind == Kind::Tadpole {
            super::wildlife::fish::register_goals(m);
        }
    }

    fn travel(t: &mut Tick<'_, '_>, input: Vec3) -> bool {
        // `travelInWater` of axolotls and frogs (their own speed, no sinking) and of tadpoles
        // (`AbstractFish`: slow, sinking without a target).
        let kind = t.mob_ref().kind;
        if !t.mob_ref().fluids.in_water() {
            return false;
        }
        match kind {
            Kind::Axolotl | Kind::Frog => {
                let speed = t.mob_ref().speed;
                super::wildlife::water_travel(t, input, speed, false);
                true
            }
            Kind::Tadpole => {
                super::wildlife::water_travel(t, input, 0.01, true);
                true
            }
            _ => false,
        }
    }

    fn custom_server_ai_step(t: &mut Tick<'_, '_>) {
        brain::tick(t);
        if !t.exists() || t.mob_ref().removed {
            return;
        }
        match t.mob_ref().kind {
            Kind::Piglin | Kind::PiglinBrute => piglin::update_activity(t),
            Kind::Hoglin | Kind::Zoglin => hoglin::update_activity(t),
            Kind::Goat => goat::update_activity(t),
            Kind::Axolotl => axolotl::update_activity(t),
            Kind::Frog | Kind::Tadpole => frog::update_activity(t),
            Kind::Armadillo => armadillo::update_activity(t),
            Kind::Sniffer => sniffer::update_activity(t),
            _ => {}
        }
        if !t.exists() || t.mob_ref().removed {
            return;
        }
        sync_target(t);
    }

    fn do_hurt_target(t: &mut Tick<'_, '_>, target: EntityId) -> Option<bool> {
        match t.mob_ref().kind {
            Kind::Hoglin | Kind::Zoglin => Some(hoglin::do_hurt_target(t, target)),
            Kind::PiglinBrute | Kind::Piglin => None,
            _ => None,
        }
    }

    fn after_attack(t: &mut Tick<'_, '_>, target: EntityId) {
        if t.mob_ref().kind == Kind::Axolotl {
            axolotl::after_attack(t, target);
        }
    }

    fn perform_ranged_attack(t: &mut Tick<'_, '_>, target: EntityId, power: f32) {
        if t.mob_ref().kind == Kind::Piglin {
            piglin::shoot_crossbow(t, target, power);
        }
    }

    fn hurt_filter(h: &mut Hurt<'_, '_>, amount: f32) -> Option<f32> {
        let kind = h.ents.mob(h.target).map(|m| m.kind)?;
        match kind {
            Kind::Axolotl => axolotl::hurt_filter(h, amount),
            Kind::Armadillo => armadillo::hurt_filter(h, amount),
            Kind::Goat => Some(amount),
            _ => Some(amount),
        }
    }

    fn actually_hurt(h: &mut Hurt<'_, '_>) {
        if h.ents
            .mob(h.target)
            .is_some_and(|m| m.kind == Kind::Armadillo)
        {
            let source = h.source;
            let mut t = hurt_tick(h);
            let living = living_cause(&t, &source).is_some();
            armadillo::actually_hurt(&mut t, living, source.kind);
        }
    }

    fn after_hurt(h: &mut Hurt<'_, '_>, amount: f32) {
        let Some(kind) = h.ents.mob(h.target).map(|m| m.kind) else {
            return;
        };
        let source = h.source;
        let mut t = hurt_tick(h);
        let Some(cause) = living_cause(&t, &source) else {
            if kind == Kind::Axolotl {
                axolotl::after_hurt(&mut t, None, amount);
            }
            return;
        };
        match kind {
            Kind::Piglin => piglin::was_hurt_by(&mut t, cause),
            Kind::PiglinBrute => piglin::brute_was_hurt_by(&mut t, cause),
            Kind::Hoglin => hoglin::was_hurt_by(&mut t, cause),
            Kind::Zoglin => hoglin::zoglin_was_hurt_by(&mut t, cause),
            Kind::Axolotl => axolotl::after_hurt(&mut t, Some(cause), amount),
            Kind::Sniffer | Kind::Goat | Kind::Frog => {}
            _ => {}
        }
    }

    fn on_die(h: &mut Hurt<'_, '_>) {
        let Some(kind) = h.ents.mob(h.target).map(|m| m.kind) else {
            return;
        };
        if kind == Kind::Piglin {
            let mut t = hurt_tick(h);
            piglin::drop_inventory(&mut t);
        }
    }

    fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
        let Some(kind) = ix.ents.mob(ix.target).map(|m| m.kind) else {
            return Interaction::Pass;
        };
        match kind {
            Kind::Piglin => piglin::interact(ix),
            Kind::Hoglin => hoglin::interact(ix),
            Kind::Goat => goat::interact(ix),
            Kind::Axolotl | Kind::Tadpole => axolotl::bucket_or_feed(ix),
            Kind::Frog => crate::mob::animal::animal_interact_pub(ix),
            Kind::Armadillo => armadillo::interact(ix),
            Kind::Sniffer => sniffer::interact(ix),
            _ => Interaction::Pass,
        }
    }

    fn breed_offspring(
        _data: Option<&hybrid_gamedata::GameData>,
        parent: &MobData,
        partner: &MobData,
        child: &mut MobData,
        random: &mut LegacyRandom,
    ) {
        match parent.kind {
            Kind::Hoglin => child.persistent = true,
            Kind::Goat => goat::breed_offspring(parent, partner, child, random),
            Kind::Axolotl => axolotl::breed_offspring(parent, partner, child, random),
            _ => {}
        }
    }

    fn encode_data(w: &mut DataWriter<'_>, m: &MobData) {
        match m.kind {
            Kind::Piglin | Kind::PiglinBrute => piglin::encode(w, m),
            Kind::Hoglin | Kind::Zoglin => hoglin::encode(w, m),
            Kind::Goat => goat::encode(w, m),
            Kind::Axolotl => axolotl::encode(w, m),
            Kind::Frog | Kind::Tadpole => frog::encode(w, m),
            Kind::Armadillo => armadillo::encode(w, m),
            Kind::Sniffer => sniffer::encode(w, m),
            _ => {}
        }
    }

    fn living_flags(m: &MobData) -> u8 {
        u8::from(m.using_item >= 0)
    }

    fn wants_to_pick_up(t: &Tick<'_, '_>, stack: &ItemStack) -> bool {
        match t.mob_ref().kind {
            Kind::Piglin => piglin::wants_to_pick_up(t, stack),
            _ => false,
        }
    }

    fn pick_up_items(t: &mut Tick<'_, '_>) {
        match t.mob_ref().kind {
            Kind::Piglin => piglin::pick_up_items(t),
            // `PiglinBrute.wantsToPickUp`: golden axes only.
            Kind::PiglinBrute => {
                let rules = crate::mob::equipment::PickupRules {
                    wants: |_, _, s| is_item(s, names::item::GOLDEN_AXE),
                    preferred_weapon: None,
                };
                crate::mob::equipment::pick_up_items(t, &rules, None, (1.0, 0.0, 1.0));
            }
            // The other brain mobs do not pick up loot.
            _ => {}
        }
    }

    fn save(_data: Option<&hybrid_gamedata::GameData>, m: &MobData, out: &mut Compound) {
        if let Some(b) = m.brain.as_deref() {
            brain::save(b, out);
        }
        if Self::ageable(m.kind) {
            save_ageable(m, out);
        }
        match m.kind {
            Kind::Piglin | Kind::PiglinBrute => piglin::save(m, out),
            Kind::Hoglin | Kind::Zoglin => hoglin::save(m, out),
            Kind::Goat => goat::save(m, out),
            Kind::Axolotl => axolotl::save(m, out),
            Kind::Frog | Kind::Tadpole => frog::save(m, out),
            Kind::Armadillo => armadillo::save(m, out),
            Kind::Sniffer => {}
            _ => {}
        }
    }

    fn load(m: &mut MobData, tag: &Compound) {
        if Self::ageable(m.kind) {
            load_ageable(m, tag);
        }
        match m.kind {
            Kind::Piglin | Kind::PiglinBrute => piglin::load(m, tag),
            Kind::Hoglin | Kind::Zoglin => hoglin::load(m, tag),
            Kind::Goat => goat::load(m, tag),
            Kind::Axolotl => axolotl::load(m, tag),
            Kind::Frog | Kind::Tadpole => frog::load(m, tag),
            Kind::Armadillo => armadillo::load(m, tag),
            _ => {}
        }
        if let Some(b) = m.brain.as_deref_mut() {
            brain::load(b, tag);
        }
    }
}

/// `makeBrain(packed)` of the brain kinds of this family: a new brain from the kind's spec.
pub(crate) fn make_brain(m: &mut MobData) {
    let spec = match m.kind {
        Kind::Armadillo => armadillo::brain_spec(),
        Kind::Piglin => piglin::piglin_brain(),
        Kind::PiglinBrute => piglin::brute_brain(),
        Kind::Axolotl => axolotl::brain_spec(),
        Kind::Sniffer => sniffer::brain_spec(),
        Kind::Hoglin => hoglin::hoglin_brain(),
        Kind::Zoglin => hoglin::zoglin_brain(),
        Kind::Frog => frog::frog_brain(),
        Kind::Tadpole => frog::tadpole_brain(),
        Kind::Goat => goat::brain_spec(),
        _ => return,
    };
    m.brain = Some(Box::new(brain::Brain::new(spec, &mut m.random)));
}

/// `Animal.checkAnimalSpawnRules`' light part: bright enough (natural spawns).
fn animal_bright(level: &Level, pos: BlockPos, reason: SpawnReason) -> bool {
    if reason == SpawnReason::ChunkGeneration {
        return true;
    }
    let (sky, block) = level.light(pos);
    sky.max(block) > 8
}

/// `AgeableMob.finalizeSpawn`: later group members may be babies (5 %).
fn animal_group_baby(m: &mut MobData, ctx: &mut SpawnContext<'_>) {
    use hybrid_base::random::RandomSource;
    if ctx.group_index > 0 && m.random.next_float() <= 0.05 {
        m.age = crate::mob::age_lock::baby_start_age(m.kind);
        m.baby = true;
    }
}

/// `AgeableMob`/`Animal` NBT: `Age`, `ForcedAge`, `InLove`, `LoveCause`.
pub fn save_ageable(m: &MobData, out: &mut Compound) {
    // `AgeableMob.addAdditionalSaveData`: only kinds that `canBeABaby`.
    if m.kind != Kind::Frog {
        out.insert("Age", m.age);
        out.insert("ForcedAge", m.forced_age);
        out.insert("AgeLocked", m.age_locked);
    }
    out.insert("InLove", m.in_love);
}

/// Reads `Age`, `ForcedAge`, `InLove`.
pub fn load_ageable(m: &mut MobData, tag: &Compound) {
    let int = |k: &str| crate::mob::entity_nbt::get_int(tag, k);
    m.age = int("Age").unwrap_or(0);
    m.baby = m.age < 0;
    m.forced_age = int("ForcedAge").unwrap_or(0);
    m.age_locked = tag.get_bool_or("AgeLocked", false);
    m.in_love = int("InLove").unwrap_or(0);
}

/// An int NBT key.
pub fn nbt_int(tag: &Compound, key: &str, default: i32) -> i32 {
    crate::mob::entity_nbt::get_int(tag, key).unwrap_or(default)
}

/// The bottom centre of a block.
pub fn bottom_center(p: BlockPos) -> Vec3 {
    crate::mob::randompos::bottom_center(p)
}

/// A brain behaviour spec of the family.
pub fn spec(b: Behavior) -> brain::Spec {
    brain::Spec::fam(brain::behavior::FamBehavior::Brainy(b))
}

/// A sensor of the family.
pub fn sensor(s: Sensor) -> brain::SensorKind {
    brain::SensorKind::Fam(brain::sensor::FamSensor::Brainy(s))
}

pub fn sensor_scan_rate(_s: Sensor) -> i32 {
    20
}

pub fn sensor_requires(s: &Sensor) -> &'static [MemoryType] {
    match s {
        Sensor::PiglinSpecific => piglin::SPECIFIC_SENSOR_MEMORIES,
        Sensor::PiglinBruteSpecific => piglin::BRUTE_SENSOR_MEMORIES,
        Sensor::HoglinSpecific => hoglin::SENSOR_MEMORIES,
        Sensor::AxolotlAttackables => axolotl::SENSOR_MEMORIES,
        Sensor::FrogAttackables => frog::SENSOR_MEMORIES,
    }
}

pub fn sensor_tick(t: &mut Tick<'_, '_>, s: Sensor) {
    match s {
        Sensor::PiglinSpecific => piglin::specific_sensor(t),
        Sensor::PiglinBruteSpecific => piglin::brute_sensor(t),
        Sensor::HoglinSpecific => hoglin::specific_sensor(t),
        Sensor::AxolotlAttackables => axolotl::attackables_sensor(t),
        Sensor::FrogAttackables => frog::attackables_sensor(t),
    }
}

macro_rules! by_behavior {
    ($b:expr, $f:ident($($arg:expr),*)) => {
        match $b {
            Behavior::Piglin(b) => piglin::$f(b $($arg)*),
            Behavior::Goat(b) => goat::$f(b $($arg)*),
            Behavior::Axolotl(b) => axolotl::$f(b $($arg)*),
            Behavior::Frog(b) => frog::$f(b $($arg)*),
            Behavior::Armadillo(b) => armadillo::$f(b $($arg)*),
            Behavior::Sniffer(b) => sniffer::$f(b $($arg)*),
        }
    };
}

pub fn behavior_duration(b: &Behavior) -> (i32, i32) {
    by_behavior!(b, duration())
}
pub fn behavior_shape(b: &Behavior) -> Shape {
    by_behavior!(b, shape())
}
pub fn behavior_requirements(b: &Behavior) -> &'static [(MemoryType, MemoryStatus)] {
    by_behavior!(b, requirements())
}
pub fn behavior_no_timeout(b: &Behavior) -> bool {
    by_behavior!(b, no_timeout())
}
pub fn behavior_check(t: &mut Tick<'_, '_>, b: &mut Behavior) -> bool {
    match b {
        Behavior::Piglin(b) => piglin::check(b, t),
        Behavior::Goat(b) => goat::check(b, t),
        Behavior::Axolotl(b) => axolotl::check(b, t),
        Behavior::Frog(b) => frog::check(b, t),
        Behavior::Armadillo(b) => armadillo::check(b, t),
        Behavior::Sniffer(b) => sniffer::check(b, t),
    }
}
pub fn behavior_can_still_use(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::Piglin(b) => piglin::can_still_use(b, t, now),
        Behavior::Goat(b) => goat::can_still_use(b, t, now),
        Behavior::Axolotl(b) => axolotl::can_still_use(b, t, now),
        Behavior::Frog(b) => frog::can_still_use(b, t, now),
        Behavior::Armadillo(b) => armadillo::can_still_use(b, t, now),
        Behavior::Sniffer(b) => sniffer::can_still_use(b, t, now),
    }
}
pub fn behavior_start(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::Piglin(b) => piglin::start(b, t, now),
        Behavior::Goat(b) => goat::start(b, t, now),
        Behavior::Axolotl(b) => axolotl::start(b, t, now),
        Behavior::Frog(b) => frog::start(b, t, now),
        Behavior::Armadillo(b) => armadillo::start(b, t, now),
        Behavior::Sniffer(b) => sniffer::start(b, t, now),
    }
}
pub fn behavior_tick(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::Piglin(b) => piglin::tick(b, t, now),
        Behavior::Goat(b) => goat::tick(b, t, now),
        Behavior::Axolotl(b) => axolotl::tick(b, t, now),
        Behavior::Frog(b) => frog::tick(b, t, now),
        Behavior::Armadillo(b) => armadillo::tick(b, t, now),
        Behavior::Sniffer(b) => sniffer::tick(b, t, now),
    }
}
pub fn behavior_stop(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::Piglin(b) => piglin::stop(b, t, now),
        Behavior::Goat(b) => goat::stop(b, t, now),
        Behavior::Axolotl(b) => axolotl::stop(b, t, now),
        Behavior::Frog(b) => frog::stop(b, t, now),
        Behavior::Armadillo(b) => armadillo::stop(b, t, now),
        Behavior::Sniffer(b) => sniffer::stop(b, t, now),
    }
}
pub fn behavior_trigger(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) -> bool {
    match b {
        Behavior::Piglin(b) => piglin::trigger(b, t, now),
        Behavior::Goat(b) => goat::trigger(b, t, now),
        Behavior::Axolotl(b) => axolotl::trigger(b, t, now),
        Behavior::Frog(b) => frog::trigger(b, t, now),
        Behavior::Armadillo(b) => armadillo::trigger(b, t, now),
        Behavior::Sniffer(b) => sniffer::trigger(b, t, now),
    }
}

#[cfg(test)]
mod tests;
