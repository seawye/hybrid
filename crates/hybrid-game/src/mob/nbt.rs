//! Saving and loading mobs and experience orbs in Vanilla's entity NBT (`saveWithoutId` /
//! `load` with the keys of 26.3), as stored in the `entities/` region files.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::Vec3;
use hybrid_base::random::LegacyRandom;
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_data::names;
use hybrid_data::registry::qualify;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::entity::{EntityFlags, EntityRef, Rotation};

use super::{Kind, MobData, entity_nbt};
use crate::state::experience_orb::ExperienceOrbData;

fn doubles(v: Vec3) -> List {
    List(vec![Tag::Double(v.x), Tag::Double(v.y), Tag::Double(v.z)])
}

/// The UUID of an entity compound (`UUID` as four ints).
pub fn uuid_of(tag: &Compound) -> Option<u128> {
    tag.get_uuid("UUID")
}

pub use crate::entity_nbt::component_tag;

pub use crate::entity_nbt::tag_component;

fn vec3_of(tag: &Compound, key: &str) -> Option<Vec3> {
    entity_nbt::vec3(tag.get(key))
}

fn int(tag: &Compound, key: &str) -> Option<i32> {
    entity_nbt::get_int(tag, key)
}

fn double(tag: &Compound, key: &str) -> Option<f64> {
    entity_nbt::get_double(tag, key)
}

fn float(tag: &Compound, key: &str) -> Option<f32> {
    entity_nbt::get_float(tag, key)
}

/// The entity type of a compound (`id`).
pub fn type_of(tag: &Compound) -> Option<EntityTypeId> {
    tag.get("id")
        .and_then(Tag::as_str)
        .and_then(EntityTypeId::by_name)
}

/// The position of an entity compound.
pub fn pos_of(tag: &Compound) -> Option<Vec3> {
    entity_nbt::position(tag)
}

/// `Entity.saveWithoutId` plus the id: the common entity keys.
/// The `Entity` part of entity NBT in a new compound.
pub fn save_entity_base(core: &EntityRef<'_>) -> Compound {
    let mut out = Compound::new();
    save_entity(core, &mut out);
    out
}

/// The `Entity` part of entity NBT.
pub fn load_entity_base(tag: &Compound) -> Option<LoadedEntity> {
    load_entity(tag)
}

fn save_entity(core: &EntityRef<'_>, out: &mut Compound) {
    let name = core.kind().info().name;
    out.insert("id", qualify(name).into_owned());
    out.insert("Pos", doubles(core.pos()));
    out.insert("Motion", doubles(core.velocity()));
    let rot = core.rot();
    out.insert(
        "Rotation",
        List(vec![Tag::Float(rot.y_rot), Tag::Float(rot.x_rot)]),
    );
    out.insert("OnGround", core.flags().contains(EntityFlags::ON_GROUND));
    out.insert("PortalCooldown", 0);
    out.insert("UUID", Tag::uuid(core.uuid()));
    entity_nbt::save_flags(core.flags(), out);
}

/// An area effect cloud as entity NBT.
pub fn save_cloud(core: &EntityRef<'_>, data: &crate::effect::cloud::CloudData) -> Compound {
    let mut out = Compound::new();
    save_entity(core, &mut out);
    data.save(&mut out);
    out
}

/// An area effect cloud loaded from entity NBT: position, UUID and data.
pub fn load_cloud(tag: &Compound) -> Option<(Vec3, u128, crate::effect::cloud::CloudData)> {
    if type_of(tag)? != hybrid_data::entity::ids::AREA_EFFECT_CLOUD {
        return None;
    }
    let pos = entity_nbt::position(tag)?;
    let uuid = uuid_of(tag)?;
    Some((pos, uuid, crate::effect::cloud::CloudData::load(tag)))
}

/// A special entity (see [`super::boss::special`]) as entity NBT; `None` when it is not
/// saved (`shouldBeSaved`).
pub fn save_special(
    core: &EntityRef<'_>,
    data: &super::boss::special::SpecialData,
) -> Option<Compound> {
    let mut out = Compound::new();
    save_entity(core, &mut out);
    super::boss::special::save(data, &mut out)?;
    Some(out)
}

/// A special entity loaded from entity NBT: type, position, motion, rotation, UUID and data.
pub fn load_special(
    tag: &Compound,
    seed: i64,
) -> Option<(
    EntityTypeId,
    Vec3,
    Vec3,
    Rotation,
    u128,
    super::boss::special::SpecialData,
)> {
    let kind = type_of(tag)?;
    let mut data = super::boss::special::load(kind, tag)?;
    super::boss::special::seed(&mut data, seed);
    let pos = entity_nbt::position(tag)?;
    let velocity = entity_nbt::motion(tag.get("Motion")).unwrap_or(Vec3::ZERO);
    let rot = entity_nbt::loaded_rotation(tag);
    // Generated entities (the pillars' crystals) have no UUID yet.
    let uuid = uuid_of(tag).unwrap_or_else(|| {
        let mut r = hybrid_base::random::LegacyRandom::new(seed);
        crate::seeds::random_uuid(&mut r)
    });
    Some((kind, pos, velocity, rot, uuid, data))
}

/// A mob as entity NBT.
pub fn save_mob(
    data: Option<&hybrid_gamedata::GameData>,
    core: &EntityRef<'_>,
    m: &MobData,
) -> Compound {
    let mut out = Compound::new();
    save_entity(core, &mut out);
    out.insert("fall_distance", m.fall_distance);
    {
        out.insert("Fire", m.fire_ticks.clamp(-32768, 32767) as i16);
        out.insert("Air", m.air.clamp(-32768, 32767) as i16);
        if m.ticks_frozen > 0 {
            out.insert("TicksFrozen", m.ticks_frozen);
        }
        out.insert("HurtTime", m.hurt_time as i16);
        if m.invulnerable_time > 0 {
            out.insert("invulnerable_time", m.invulnerable_time);
        }
        out.insert("DeathTime", m.death_time as i16);
    }
    if m.persistent_invisible {
        out.insert("Bukkit.invisible", true);
    }
    if m.silent {
        out.insert("Silent", true);
    }
    out.insert("Health", m.health);
    out.insert("AbsorptionAmount", m.absorption);
    if let Some(list) = m.effects.save() {
        out.insert("active_effects", list);
    }
    out.insert("FallFlying", false);
    out.insert("CanPickUpLoot", m.can_pick_up_loot);
    out.insert("PersistenceRequired", m.persistent);
    out.insert("LeftHanded", m.left_handed);
    if m.has_restriction() {
        out.insert("home_radius", m.restrict_radius);
        let c = m.restrict_center;
        out.insert("home_pos", vec![c.x, c.y, c.z]);
    }
    if m.no_ai {
        out.insert("NoAI", true);
    }
    if let Some(name) = m.custom_name.as_deref()
        && let Some(tag) = component_tag(name)
    {
        out.insert("CustomName", tag);
    }
    super::equipment::save_equipment(&m.equipment, &mut out);
    if let Some(owner) = m.owner {
        out.insert("Owner", Tag::uuid(owner));
    }
    // `TamableAnimal.addAdditionalSaveData`, also without an owner; horses have no `Sitting`.
    if matches!(
        m.kind,
        Kind::Wolf | Kind::Cat | Kind::Parrot | Kind::Nautilus | Kind::ZombieNautilus
    ) {
        out.insert("Sitting", m.order_to_sit);
    }
    if let Some(l) = m.pending_leash {
        match l {
            super::LeashRef::Entity(u) => {
                let mut c = Compound::new();
                c.insert("UUID", Tag::uuid(u));
                out.insert("leash", c);
            }
            super::LeashRef::Knot(p) => out.insert("leash", vec![p.x, p.y, p.z]),
        }
    }
    match m.kind {
        Kind::Zombie => {
            out.insert("IsBaby", m.baby);
            out.insert("CanBreakDoors", m.can_break_doors);
            super::fam::undead::zombies::save_conversion(data, m, &mut out);
            super::fam::undead::zombies::save_attributes(m, &mut out);
        }
        Kind::Creeper => {
            let c = super::fam::classic::creeper(m);
            {
                out.insert("Fuse", c.max_swell as i16);
                out.insert("ExplosionRadius", c.explosion_radius as i8);
            }
            if c.powered {
                out.insert("powered", true);
            }
            out.insert("ignited", c.ignited);
        }
        Kind::Cow | Kind::Pig | Kind::Sheep | Kind::Chicken => {
            out.insert("Age", m.age);
            out.insert("ForcedAge", m.forced_age);
            out.insert("AgeLocked", m.age_locked);
            out.insert("InLove", m.in_love);
            if let Some(cause) = m.love_cause {
                out.insert("LoveCause", Tag::uuid(cause));
            }
            if m.kind == Kind::Sheep {
                out.insert("Color", super::fam::classic::sheep(m).color as i8);
                out.insert("Sheared", *m.sheared);
            } else {
                let (variants, sounds) = super::kinds::farm_registries(m.kind);
                let v = super::variants::entry_name(variants, m.variant, || {
                    variant_name(m.variant).to_owned()
                });
                out.insert("variant", v);
                let sv = super::variants::entry_name(sounds, i32::from(m.sound_variant), || {
                    super::kinds::sound_variant_names(m.kind)
                        .get(usize::from(m.sound_variant))
                        .map_or_else(String::new, |v| qualify(v).into_owned())
                });
                if !sv.is_empty() {
                    out.insert("sound_variant", sv);
                }
                if m.kind == Kind::Chicken {
                    let c = super::fam::classic::chicken(m);
                    out.insert("EggLayTime", c.egg_time);
                    out.insert("IsChickenJockey", c.jockey);
                }
            }
        }
        Kind::Skeleton => super::fam::undead::skeletons::save_conversion(m, &mut out),
        Kind::Enderman => {
            if let Some(state) = *super::fam::classic::enderman(m).carried {
                out.insert(
                    "carriedBlockState",
                    crate::level::block_entity::write_state_codec(state),
                );
            }
            super::common::save_anger(m, &mut out);
        }
        Kind::Spider => {}
        _ => super::fam::save(data, m, &mut out),
    }
    // `LivingEntity.addAdditionalSaveData`: every living entity writes its brain (empty
    // without memories), its attribute instances and the impulse grace time.
    if out.get("Brain").is_none() {
        let mut brain = Compound::new();
        brain.insert("memories", Compound::new());
        out.insert("Brain", brain);
    }
    if out.get("attributes").is_none() {
        out.insert("attributes", hybrid_nbt::List(created_attributes(m)));
    }
    m.effects.save_modifiers(&mut out, |a| {
        let kind = m.kind.type_id();
        let own = || {
            let kept = crate::effect::living::mob_attribute_base(m, a);
            kept.or_else(|| m.effects.modifiers.base(a))
        };
        crate::effect::attribute_map::has_attribute(kind, a)
            .then(|| own().unwrap_or_else(|| a.base_of(kind)))
    });
    out.insert("current_impulse_context_reset_grace_time", 0);
    save_steering(m, &mut out);
    out
}

/// 26.4 `ItemBasedSteering.save` of pigs and striders.
fn save_steering(m: &MobData, out: &mut Compound) {
    if matches!(m.kind, Kind::Pig | Kind::Strider) {
        let mut steering = Compound::new();
        steering.insert("boosting", m.boosting);
        steering.insert("boost_time", m.boost_time);
        steering.insert(
            "boost_time_total",
            if m.boosting { m.boost_total } else { 0 },
        );
        out.insert("item_based_steering", steering);
    }
}

/// 26.4 `ItemBasedSteering.load` of pigs and striders.
fn load_steering(m: &mut MobData, tag: &Compound) {
    if !matches!(m.kind, Kind::Pig | Kind::Strider) {
        return;
    }
    let empty = Compound::new();
    let steering = tag
        .get("item_based_steering")
        .and_then(Tag::as_compound)
        .unwrap_or(&empty);
    m.boosting = steering.get_bool_or("boosting", false);
    m.boost_time = int(steering, "boost_time").unwrap_or(0);
    m.boost_total = if m.boosting {
        int(steering, "boost_time_total").unwrap_or(0)
    } else {
        0
    };
}

/// The attribute instances `AttributeMap.pack` has of a mob that nothing else touched: the
/// follow range `Mob.finalizeSpawn` gave its `random_spawn_bonus` and the movement speed
/// `LivingEntity.aiStep`'s `removeFrost` looks up from the first tick on.
fn created_attributes(m: &MobData) -> Vec<Tag> {
    let mut list = Vec::new();
    if m.spawn_bonus != 0.0 {
        let mut bonus = Compound::new();
        bonus.insert("id", "minecraft:random_spawn_bonus");
        bonus.insert("amount", m.spawn_bonus);
        bonus.insert("operation", "add_multiplied_base");
        let mut c = Compound::new();
        c.insert("id", names::attribute::FOLLOW_RANGE);
        c.insert("base", super::Attrs::of(m.kind.type_id()).follow_range);
        c.insert("modifiers", hybrid_nbt::List(vec![Tag::Compound(bonus)]));
        list.push(Tag::Compound(c));
    }
    // `Shulker.COVERED_ARMOR_MODIFIER` of a closed shulker.
    if m.kind == Kind::Shulker
        && let Some(x) = m
            .effects
            .modifiers
            .of(crate::effect::attribute::Attribute::ARMOR)
            .find(|x| &*x.id == super::fam::illager::shulker::COVERED_ARMOR)
    {
        let mut modifier = Compound::new();
        modifier.insert("id", super::fam::illager::shulker::COVERED_ARMOR);
        modifier.insert("amount", x.amount);
        modifier.insert("operation", "add_value");
        let mut c = Compound::new();
        c.insert("id", names::attribute::ARMOR);
        c.insert("base", super::Attrs::of(m.kind.type_id()).armor);
        c.insert("modifiers", hybrid_nbt::List(vec![Tag::Compound(modifier)]));
        list.push(Tag::Compound(c));
    }
    if m.tick_count > 0 {
        let base = crate::effect::living::mob_attribute_base(
            m,
            crate::effect::attribute::Attribute::MOVEMENT_SPEED,
        );
        if let Some(base) = base {
            let mut c = Compound::new();
            c.insert("id", names::attribute::MOVEMENT_SPEED);
            c.insert("base", base);
            list.push(Tag::Compound(c));
        }
    }
    list
}

fn variant_name(v: i32) -> &'static str {
    match v {
        0 => names::chicken_variant::COLD,
        2 => names::chicken_variant::WARM,
        _ => names::chicken_variant::TEMPERATE,
    }
}

pub use crate::state::mob::entity_nbt::LoadedMob;

/// `Entity.load` of a mob of a kind with behaviour; `None` for other types or broken data.
pub fn load_mob(tag: &Compound, seed: i64) -> Option<LoadedMob> {
    let kind = Kind::of(type_of(tag)?)?;
    let pos = entity_nbt::position(tag)?;
    let velocity = entity_nbt::motion(tag.get("Motion")).unwrap_or(Vec3::ZERO);
    let rot = entity_nbt::loaded_rotation(tag);
    let uuid = uuid_of(tag).unwrap_or_else(|| {
        let mut r = hybrid_base::random::LegacyRandom::new(seed);
        crate::seeds::random_uuid(&mut r)
    });
    let mut m = MobData::new(kind, seed);
    read_mob(&mut m, tag);
    // `setYBodyRot(getYRot())`: an armor stand's override (`snapToYRot`) turns its body too.
    m.y_body_rot = rot.y_head_rot;
    Some(LoadedMob {
        pos,
        velocity,
        rot,
        uuid,
        on_ground: tag.get_bool_or("OnGround", false),
        data: m,
    })
}

/// `Entity.load` on a living mob (`/data merge entity`, `/data modify entity`): the saved
/// state is read again from `tag`; what is not saved (its random, running goals, path) stays.
pub fn apply_mob(m: &mut MobData, tag: &Compound, game_time: i64, day_time: i64) {
    read_mob(m, tag);
    // `Villager.registerBrainGoals` of the brain the load made: the scheduled activity.
    if m.kind == Kind::Villager
        && tag.get("Brain").is_some()
        && let Some(b) = m.brain.as_deref_mut()
    {
        b.update_activity_from_schedule(game_time, day_time);
    }
    // `Entity.load` ends with `reapplyPosition`: the known speed starts over.
    m.last_known_pos = None;
}

/// The saved state of a mob (`readAdditionalSaveData` of the entity classes) from `tag`.
fn read_mob(m: &mut MobData, tag: &Compound) {
    let kind = m.kind;
    // `LivingEntity.readAdditionalSaveData`: the attributes and effects first, their values
    // and modifiers (Health Boost) set the maximum health.
    if super::fam::undead::zombies::is_zombie(kind) {
        super::fam::undead::zombies::load_attributes(m, tag);
    } else {
        entity_nbt::load_attributes(m, tag.get("attributes"));
    }
    let effects = entity_nbt::load_effects(m, tag);
    load_steering(m, tag);
    if effects {
        let dirty = m.effects.modifiers.take_dirty();
        crate::effect::living::apply_mob_modifiers(m, &dirty);
        m.absorption = float(tag, "AbsorptionAmount").unwrap_or(0.0).max(0.0);
        crate::effect::living::apply_mob_modifiers(m, &[]);
    }
    let health = float(tag, "Health");
    if let Some(h) = health {
        m.health = h.clamp(0.0, m.max_health());
    }
    m.fire_ticks = int(tag, "Fire").unwrap_or(0);
    m.air = int(tag, "Air").unwrap_or(300);
    m.ticks_frozen = int(tag, "TicksFrozen").unwrap_or(0);
    m.fall_distance = double(tag, "fall_distance")
        .or_else(|| double(tag, "FallDistance"))
        .unwrap_or(0.0);
    m.hurt_time = int(tag, "HurtTime").unwrap_or(0);
    m.invulnerable_time = int(tag, "invulnerable_time").unwrap_or(0);
    m.death_time = int(tag, "DeathTime").unwrap_or(0);
    // Elder guardians are persistent from birth (`setPersistenceRequired`), also when
    // generated monuments store them without the key.
    m.persistent = tag.get_bool_or("PersistenceRequired", false)
        || kind == Kind::ElderGuardian && tag.get("PersistenceRequired").is_none();
    m.no_ai = tag.get_bool_or("NoAI", false);
    m.silent = tag.get_bool_or("Silent", false);
    m.persistent_invisible = tag.get_bool_or("Bukkit.invisible", false);
    m.custom_name = tag.get("CustomName").and_then(tag_component);
    super::fam::reload_brain(m, tag);
    super::equipment::load(m, tag);
    // Pigs saved before their saddle lived in the slot kept it as a flag that always dropped
    // it: a saddle without a saved drop chance stays a guaranteed drop.
    if m.kind == Kind::Pig
        && super::equipment::is_saddled(m)
        && !matches!(tag.get("drop_chances"), Some(Tag::Compound(c)) if c.get("saddle").is_some())
    {
        m.equipment
            .set_guaranteed_drop(crate::item::EquipmentSlot::Saddle);
    }
    m.can_pick_up_loot = tag.get_bool_or("CanPickUpLoot", false);
    m.left_handed = tag.get_bool_or("LeftHanded", false);
    if let Some(r) = int(tag, "home_radius")
        && r >= 0
        && let Some(Tag::IntArray(v)) = tag.get("home_pos")
        && v.len() == 3
    {
        m.restrict_radius = r;
        m.restrict_center = hybrid_base::BlockPos::new(v[0], v[1], v[2]);
    }
    m.owner = tag.get_uuid("Owner");
    m.tame = m.owner.is_some();
    m.order_to_sit = tag.get_bool_or("Sitting", false);
    m.in_sitting_pose = m.order_to_sit;
    m.pending_leash = leash_ref(tag);
    match kind {
        Kind::Zombie => {
            super::fam::undead::set_baby(m, tag.get_bool_or("IsBaby", false));
            super::movement::set_can_break_doors(m, tag.get_bool_or("CanBreakDoors", false));
            super::fam::undead::zombies::load_conversion(m, tag);
        }
        Kind::Creeper => {
            let c = super::fam::classic::creeper_mut(m);
            c.max_swell = int(tag, "Fuse").unwrap_or(30);
            c.explosion_radius = int(tag, "ExplosionRadius").unwrap_or(3);
            c.powered = tag.get_bool_or("powered", false);
            c.ignited = tag.get_bool_or("ignited", false);
            if !c.ignited {
                c.set_igniter(0);
            }
        }
        Kind::Cow | Kind::Pig | Kind::Sheep | Kind::Chicken => {
            m.age = int(tag, "Age").unwrap_or(0);
            m.baby = m.age < 0;
            m.in_love = int(tag, "InLove").unwrap_or(0);
            m.love_cause = tag.get_uuid("LoveCause");
            m.forced_age = int(tag, "ForcedAge").unwrap_or(0);
            m.age_locked = tag.get_bool_or("AgeLocked", false);
            if kind == Kind::Sheep {
                super::fam::classic::sheep_mut(m).color =
                    u8::try_from(int(tag, "Color").unwrap_or(0) & 15).unwrap_or(0);
                *m.sheared = tag.get_bool_or("Sheared", false);
            } else {
                let (variants, sounds) = super::kinds::farm_registries(kind);
                let id = |name: &str| {
                    super::variants::entry_id(variants, name, |v| match v {
                        "cold" => Some(0),
                        "temperate" => Some(1),
                        "warm" => Some(2),
                        _ => None,
                    })
                };
                // An unknown or missing key keeps the default (`temperate`).
                m.variant = tag
                    .get("variant")
                    .and_then(Tag::as_str)
                    .and_then(id)
                    .or_else(|| id("temperate"))
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(1);
                // An unknown or missing key keeps the default (`classic`), like Vanilla.
                if let Some(v) = tag.get("sound_variant").and_then(Tag::as_str)
                    && let Some(i) = super::variants::entry_id(sounds, v, |v| {
                        super::kinds::sound_variant_names(kind)
                            .iter()
                            .position(|n| *n == v)
                    })
                {
                    m.sound_variant = u8::try_from(i).unwrap_or(0);
                }
                if kind == Kind::Chicken {
                    let c = super::fam::classic::chicken_mut(m);
                    if let Some(t) = int(tag, "EggLayTime") {
                        c.egg_time = t;
                    }
                    c.jockey = tag.get_bool_or("IsChickenJockey", false);
                }
            }
        }
        Kind::Skeleton => super::fam::undead::skeletons::load_conversion(m, tag),
        Kind::Enderman => {
            let carried = tag
                .get("carriedBlockState")
                .and_then(crate::level::block_entity::read_state_codec)
                .filter(|s| !s.is_air());
            *super::fam::classic::enderman_mut(m).carried = carried;
            super::common::load_anger(m, tag, 0);
        }
        Kind::Spider => {}
        _ => super::fam::load(m, tag),
    }
    // `AbstractCubeMob` sets its size before `super` reads the attributes and health.
    let cube = matches!(kind, Kind::Slime | Kind::MagmaCube | Kind::SulfurCube);
    if cube {
        entity_nbt::load_attributes(m, tag.get("attributes"));
    }
    // Without `Health` the mob has its full health, of the maximum its kind data set.
    match health {
        None => m.health = m.max_health(),
        Some(h) if cube => m.health = h.clamp(0.0, m.max_health()),
        Some(_) => {}
    }
}

/// An experience orb as entity NBT.
pub fn save_orb(core: &EntityRef<'_>, o: &ExperienceOrbData) -> Compound {
    let mut out = Compound::new();
    save_entity(core, &mut out);
    out.insert("fall_distance", o.fall_distance);
    out.insert("Fire", o.fire_ticks.clamp(-32768, 32767) as i16);
    out.insert("Air", 300_i16);
    out.insert("Health", o.health.clamp(0, 32767) as i16);
    out.insert("Age", o.age.min(32767) as i16);
    out.insert("Value", o.value.clamp(0, 32767) as i16);
    out.insert("Count", o.count);
    out
}

/// An experience orb from entity NBT.
pub fn load_orb(
    seeds: &crate::seeds::Seeds,
    tag: &Compound,
) -> Option<(Vec3, Vec3, u128, ExperienceOrbData)> {
    if type_of(tag)? != ids::EXPERIENCE_ORB {
        return None;
    }
    let pos = entity_nbt::position(tag)?;
    let velocity = vec3_of(tag, "Motion").unwrap_or(Vec3::ZERO);
    let uuid = uuid_of(tag)?;
    Some((
        pos,
        velocity,
        uuid,
        ExperienceOrbData {
            value: int(tag, "Value").unwrap_or(0),
            count: int(tag, "Count").unwrap_or(1).max(1),
            age: int(tag, "Age").unwrap_or(0),
            health: int(tag, "Health").unwrap_or(5),
            following: None,
            tick_count: 0,
            fire_ticks: int(tag, "Fire").unwrap_or(0),
            // A summon replaces it with the seed its constructor took.
            random_state: hybrid_base::random::LegacyRandom::new(crate::seeds::new_unique_seed(
                seeds,
            ))
            .state(),
            fall_distance: double(tag, "fall_distance").unwrap_or(0.0),
            fluid_tracked: false,
            fresh: false,
            stuck: Vec3::ZERO,
            supporting: crate::mob::supporting::SupportingBlock::default(),
        },
    ))
}

/// `ExperienceOrb.readAdditionalSaveData` into a live orb (`/data merge`, plugins): what
/// [`save_orb`] writes; who it follows, its random and its movement state stay.
pub fn apply_orb(o: &mut ExperienceOrbData, tag: &Compound) {
    o.value = int(tag, "Value").unwrap_or(0);
    o.count = int(tag, "Count").unwrap_or(1).max(1);
    o.age = int(tag, "Age").unwrap_or(0);
    o.health = int(tag, "Health").unwrap_or(5);
    o.fire_ticks = int(tag, "Fire").unwrap_or(0);
    o.fall_distance = double(tag, "fall_distance").unwrap_or(0.0);
}

pub use crate::state::mob::entity_nbt::LoadedEntity;

fn load_entity(tag: &Compound) -> Option<LoadedEntity> {
    let pos = entity_nbt::position(tag)?;
    Some(LoadedEntity {
        pos,
        velocity: entity_nbt::motion(tag.get("Motion")).unwrap_or(Vec3::ZERO),
        rot: entity_nbt::loaded_rotation(tag),
        uuid: uuid_of(tag)?,
        on_ground: tag.get_bool_or("OnGround", false),
    })
}

/// An arrow as entity NBT (`AbstractArrow.addAdditionalSaveData`); `owner` is the owner's
/// UUID.
pub fn save_arrow(
    core: &EntityRef<'_>,
    a: &super::projectile::ArrowData,
    owner: Option<u128>,
) -> Compound {
    let mut out = Compound::new();
    save_entity(core, &mut out);
    out.insert("fall_distance", 0.0_f64);
    out.insert(
        "Fire",
        if a.fire > 0 {
            a.fire.min(i32::from(i16::MAX)) as i16
        } else {
            -1_i16
        },
    );
    out.insert("Air", 300_i16);
    {
        out.insert("life", a.life.clamp(-32768, 32767) as i16);
        out.insert("shake", a.shake.clamp(0, 127) as i8);
    }
    out.insert("inGround", a.in_ground);
    out.insert("pickup", a.pickup as i8);
    out.insert("damage", a.base_damage);
    out.insert("crit", a.crit);
    out.insert("PierceLevel", a.pierce_level as i8);
    out.insert("SoundEvent", hit_sound(a));
    if let Some(o) = owner.or(a.owner_uuid) {
        out.insert("Owner", Tag::uuid(o));
    }
    out.insert("HasBeenShot", a.has_been_shot);
    out.insert("LeftOwner", a.left_owner);
    out.insert("item", hybrid_item::item_nbt::stack_to_nbt(&a.item));
    if let Some(w) = a.weapon.as_ref().filter(|w| !w.is_empty()) {
        out.insert("weapon", hybrid_item::item_nbt::stack_to_nbt(w));
    }
    if core.kind() == ids::SPECTRAL_ARROW {
        out.insert("Duration", a.spectral_duration);
    }
    out
}

/// The sound an arrow makes when it hits (`soundEvent`).
fn hit_sound(a: &super::projectile::ArrowData) -> &'static str {
    if a.crossbow_sound {
        names::sound_event::ITEM_CROSSBOW_HIT
    } else {
        names::sound_event::ENTITY_ARROW_HIT
    }
}

/// An arrow from entity NBT (its owner is not resolved). Its own random starts from `seed`,
/// the seed its constructor already took, or else from the next entity seed.
pub fn load_arrow(
    seeds: &crate::seeds::Seeds,
    tag: &Compound,
    seed: Option<i64>,
) -> Option<(LoadedEntity, super::projectile::ArrowData)> {
    let kind = type_of(tag)?;
    if !super::projectile::is_arrow_kind(kind) {
        return None;
    }
    let item = arrow_item(kind, tag);
    let e = load_entity(tag)?;
    let damage = double(tag, "damage").unwrap_or(2.0);
    Some((
        e,
        super::projectile::ArrowData {
            owner: None,
            owner_uuid: tag.get_uuid("Owner"),
            base_damage: damage,
            in_ground: tag.get_bool_or("inGround", false),
            life: int(tag, "life").unwrap_or(0),
            shake: int(tag, "shake").unwrap_or(0),
            crit: tag.get_bool_or("crit", false),
            left_owner: tag.get_bool_or("LeftOwner", false),
            last_state: None,
            tick_count: 0,
            pickup: u8::try_from(int(tag, "pickup").unwrap_or(0).clamp(0, 2)).unwrap_or(0),
            random_state: LegacyRandom::new(seed.unwrap_or_else(|| seeds.entity_seed())).state(),
            knockback: 0.0,
            fire: int(tag, "Fire").unwrap_or(0).max(0),
            fluids: crate::state::motion::FluidTracking::default(),
            item: crate::state::cut::Tracked::new(item),
            in_ground_time: 0,
            spectral_duration: int(tag, "Duration").unwrap_or(200),
            has_been_shot: tag.get_bool_or("HasBeenShot", false),
            pierce_level: u8::try_from(int(tag, "PierceLevel").unwrap_or(0).clamp(0, 127))
                .unwrap_or(0),
            pierced: Vec::new(),
            pierced_killed: Vec::new(),
            crossbow_sound: matches!(
                tag.get("SoundEvent"),
                Some(Tag::String(s)) if s.as_str() == names::sound_event::ITEM_CROSSBOW_HIT
            ),
            weapon: crate::state::cut::Tracked::new(match tag.get("weapon") {
                Some(Tag::Compound(c)) => Some(hybrid_item::item_nbt::stack_from_nbt(c)),
                _ => None,
            }),
            last_deflected: None,
        },
    ))
}

/// The pickup item of an arrow's NBT; a missing one is the kind's default item.
fn arrow_item(kind: EntityTypeId, tag: &Compound) -> crate::item::ItemStack {
    let item = match tag.get("item") {
        Some(Tag::Compound(c)) => hybrid_item::item_nbt::stack_from_nbt(c),
        _ => crate::item::ItemStack::default(),
    };
    if !item.is_empty() {
        return item;
    }
    let name = if kind == ids::SPECTRAL_ARROW {
        names::item::SPECTRAL_ARROW
    } else {
        names::item::ARROW
    };
    crate::item::ItemStack::new(hybrid_data::registry::ITEM.id(name).unwrap_or(0), 1)
}

/// `AbstractArrow.readAdditionalSaveData` into a live arrow of `kind` (`/data merge`,
/// plugins): what [`save_arrow`] writes, as [`load_arrow`] reads it. Its random, the
/// entities it pierced and its flight state stay; a new `Owner` is looked up by its UUID.
pub fn apply_arrow(a: &mut super::projectile::ArrowData, kind: EntityTypeId, tag: &Compound) {
    let owner_uuid = tag.get_uuid("Owner");
    if owner_uuid != a.owner_uuid {
        a.owner = None;
    }
    a.owner_uuid = owner_uuid;
    a.base_damage = double(tag, "damage").unwrap_or(2.0);
    a.in_ground = tag.get_bool_or("inGround", false);
    a.life = int(tag, "life").unwrap_or(0);
    a.shake = int(tag, "shake").unwrap_or(0);
    a.crit = tag.get_bool_or("crit", false);
    a.left_owner = tag.get_bool_or("LeftOwner", false);
    a.pickup = u8::try_from(int(tag, "pickup").unwrap_or(0).clamp(0, 2)).unwrap_or(0);
    a.fire = int(tag, "Fire").unwrap_or(0).max(0);
    *a.item = arrow_item(kind, tag);
    a.spectral_duration = int(tag, "Duration").unwrap_or(200);
    a.has_been_shot = tag.get_bool_or("HasBeenShot", false);
    a.pierce_level = u8::try_from(int(tag, "PierceLevel").unwrap_or(0).clamp(0, 127)).unwrap_or(0);
    a.crossbow_sound = matches!(
        tag.get("SoundEvent"),
        Some(Tag::String(s)) if s.as_str() == names::sound_event::ITEM_CROSSBOW_HIT
    );
    *a.weapon = match tag.get("weapon") {
        Some(Tag::Compound(c)) => Some(hybrid_item::item_nbt::stack_from_nbt(c)),
        _ => None,
    };
}

/// A boat as entity NBT.
pub fn save_boat(
    core: &EntityRef<'_>,
    b: &crate::state::vehicle::BoatData,
    leash: Option<super::LeashRef>,
) -> Compound {
    let mut out = Compound::new();
    save_entity(core, &mut out);
    out.insert("fall_distance", b.fall_distance);
    out.insert("Fire", b.fire_ticks.clamp(-32768, 32767) as i16);
    out.insert("Air", 300_i16);
    if let Some(name) = b.custom_name.as_deref()
        && let Some(tag) = component_tag(name)
    {
        out.insert("CustomName", tag);
    }
    if b.kind.chest {
        save_chest_vehicle(&b.items, b.loot_table.as_ref(), &mut out);
    }
    match leash {
        Some(super::LeashRef::Entity(u)) => {
            let mut c = Compound::new();
            c.insert("UUID", Tag::uuid(u));
            out.insert("leash", c);
        }
        Some(super::LeashRef::Knot(p)) => out.insert("leash", vec![p.x, p.y, p.z]),
        None => {}
    }
    out
}

/// The `leash` of entity NBT: a holder UUID or a knot position.
fn leash_ref(tag: &Compound) -> Option<super::LeashRef> {
    match tag.get("leash") {
        Some(Tag::Compound(c)) => uuid_of(c).map(super::LeashRef::Entity),
        Some(Tag::IntArray(v)) if v.len() == 3 => Some(super::LeashRef::Knot(
            hybrid_base::BlockPos::new(v[0], v[1], v[2]),
        )),
        _ => None,
    }
}

/// A boat from entity NBT.
pub fn load_boat(
    tag: &Compound,
    seed: i64,
) -> Option<(LoadedEntity, crate::state::vehicle::BoatData)> {
    let kind = crate::state::vehicle::BoatKind::of(type_of(tag)?)?;
    let e = load_entity(tag)?;
    let mut b = crate::state::vehicle::BoatData::new(kind, seed);
    b.custom_name = tag.get("CustomName").and_then(tag_component);
    b.fire_ticks = int(tag, "Fire").unwrap_or(0);
    b.pending_leash = leash_ref(tag);
    if kind.chest {
        *b.loot_table = load_chest_vehicle(tag, &mut b.items);
    }
    Some((e, b))
}

/// `Entity.load` on a boat (`/data`, `entity_data`): its name and chest contents from `tag`.
pub fn apply_boat(b: &mut crate::state::vehicle::BoatData, tag: &Compound) {
    b.custom_name = tag.get("CustomName").and_then(tag_component);
    b.fire_ticks = int(tag, "Fire").unwrap_or(0);
    if b.kind.chest {
        b.items
            .iter_mut()
            .for_each(|s| *s = crate::item::ItemStack::EMPTY);
        *b.loot_table = load_chest_vehicle(tag, &mut b.items);
    }
}

/// `ContainerEntity.addChestVehicleSaveData`: the loot table with the stacks next to it (like
/// Paper, see `chest_loot::load`), or the items.
fn save_chest_vehicle(
    items: &[crate::item::ItemStack],
    loot_table: Option<&(String, i64)>,
    out: &mut Compound,
) {
    match loot_table {
        Some((table, seed)) => {
            out.insert("LootTable", table.clone());
            if *seed != 0 {
                out.insert("LootTableSeed", *seed);
            }
            crate::block::container::save_items(items, out);
        }
        None => crate::block::container::save_items_always(items, out),
    }
}

/// `ContainerEntity.readChestVehicleSaveData`.
fn load_chest_vehicle(
    tag: &Compound,
    items: &mut [crate::item::ItemStack],
) -> Option<(String, i64)> {
    // The stacks also next to a table, like Paper (`chest_loot::load`).
    crate::block::container::load_items(tag, items);
    let Some(Tag::String(table)) = tag.get("LootTable") else {
        return None;
    };
    let seed = tag.get("LootTableSeed").and_then(Tag::as_i64).unwrap_or(0);
    Some((table.clone(), seed))
}

/// A minecart as entity NBT (`AbstractMinecart.addAdditionalSaveData` and the kinds').
pub fn save_minecart(core: &EntityRef<'_>, m: &crate::state::minecart::MinecartData) -> Compound {
    use crate::state::minecart::MinecartKind;
    let mut out = Compound::new();
    save_entity(core, &mut out);
    out.insert("fall_distance", m.fall_distance);
    out.insert("Fire", m.fire_ticks.clamp(-32768, 32767) as i16);
    out.insert("Air", 300_i16);
    if let Some(name) = m.custom_name.as_deref()
        && let Some(tag) = component_tag(name)
    {
        out.insert("CustomName", tag);
    }
    if let Some(state) = m.display_state {
        out.insert(
            "DisplayState",
            crate::level::block_entity::write_state_codec(state),
        );
    }
    if m.display_offset != m.kind.default_display_offset() {
        out.insert("DisplayOffset", m.display_offset);
    }
    out.insert("FlippedRotation", m.flipped);
    out.insert("HasTicked", m.first_tick);
    match m.kind {
        MinecartKind::Chest | MinecartKind::Hopper => {
            save_chest_vehicle(&m.items, m.loot_table.as_ref(), &mut out);
            if m.kind == MinecartKind::Hopper {
                out.insert("Enabled", m.enabled);
            }
        }
        MinecartKind::Furnace => {
            out.insert("PushX", m.push.x);
            out.insert("PushZ", m.push.z);
            out.insert("Fuel", m.fuel as i16);
        }
        MinecartKind::Tnt => {
            out.insert("fuse", m.fuse);
            if m.explosion_power != 4.0 {
                out.insert("explosion_power", m.explosion_power);
            }
            if m.explosion_speed_factor != 1.0 {
                out.insert("explosion_speed_factor", m.explosion_speed_factor);
            }
        }
        MinecartKind::CommandBlock => {
            let mut base = Compound::new();
            m.command.save(&mut base);
            out.insert_all(&base);
        }
        MinecartKind::Spawner => {
            if let Some(spawner) = &m.spawner {
                spawner.save(&mut out, true);
            }
        }
        MinecartKind::Plain => {}
    }
    let extra = m.extra.filtered(|key, _| out.get(key).is_none());
    out.insert_all(&extra);
    out
}

/// A minecart from entity NBT.
pub fn load_minecart(
    tag: &Compound,
    seed: i64,
) -> Option<(LoadedEntity, crate::state::minecart::MinecartData)> {
    use crate::state::minecart::MinecartData;
    use crate::state::minecart::MinecartKind;
    let kind = MinecartKind::of(type_of(tag)?)?;
    let e = load_entity(tag)?;
    let mut m = MinecartData::new(kind, seed);
    apply_minecart(&mut m, tag);
    Some((e, m))
}

/// `Entity.load` on a minecart (also `/data merge entity`): its saved state from `tag`.
pub fn apply_minecart(m: &mut crate::state::minecart::MinecartData, tag: &Compound) {
    use crate::state::minecart::MinecartKind;
    let kind = m.kind;
    m.custom_name = tag.get("CustomName").and_then(tag_component);
    m.fall_distance = double(tag, "fall_distance").unwrap_or(0.0);
    m.fire_ticks = int(tag, "Fire").unwrap_or(0);
    if let Some(state) = tag
        .get("DisplayState")
        .and_then(crate::level::block_entity::read_state_codec)
    {
        m.display_state = Some(state);
    }
    m.display_offset = int(tag, "DisplayOffset").unwrap_or(kind.default_display_offset());
    m.flipped = tag.get_bool_or("FlippedRotation", false);
    m.first_tick = tag.get_bool_or("HasTicked", false);
    match kind {
        MinecartKind::Chest | MinecartKind::Hopper => {
            *m.loot_table = load_chest_vehicle(tag, &mut m.items);
            if kind == MinecartKind::Hopper {
                m.enabled = tag.get_bool_or("Enabled", true);
            }
        }
        MinecartKind::Furnace => {
            let x = double(tag, "PushX").unwrap_or(0.0);
            let z = double(tag, "PushZ").unwrap_or(0.0);
            m.push = Vec3::new(x, 0.0, z);
            m.fuel = int(tag, "Fuel").unwrap_or(0);
            m.has_fuel = m.fuel > 0;
        }
        MinecartKind::Tnt => {
            m.fuse = int(tag, "fuse").unwrap_or(-1);
            m.explosion_power = float(tag, "explosion_power")
                .unwrap_or(4.0)
                .clamp(0.0, 128.0);
            m.explosion_speed_factor = float(tag, "explosion_speed_factor")
                .unwrap_or(1.0)
                .clamp(0.0, 128.0);
        }
        MinecartKind::CommandBlock => m.command.load(tag),
        MinecartKind::Spawner => {
            m.spawner = Some(Box::new(crate::block::spawner::MobSpawner::load(tag)));
        }
        MinecartKind::Plain => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `AbstractArrow` keeps its owner as an `EntityReference`: a loaded arrow knows the
    /// owner's UUID (`Owner`) and saves it again even while the owner is not here (#272, I3-19).
    #[test]
    fn arrow_owner_uuid_round_trip() {
        let owner = 0x5641_4e49_0000_0001_0000_0000_0000_0007_u128;
        let mut tag = Compound::new();
        tag.insert("id", "minecraft:arrow");
        tag.insert(
            "Pos",
            Tag::List(hybrid_nbt::List(vec![
                Tag::Double(0.5),
                Tag::Double(64.0),
                Tag::Double(0.5),
            ])),
        );
        tag.insert("Owner", Tag::uuid(owner));
        tag.insert("UUID", Tag::uuid(9));
        let (_, arrow) = load_arrow(&crate::seeds::Seeds::default(), &tag, Some(1))
            .unwrap_or_else(|| panic!("arrow"));
        assert_eq!(arrow.owner, None);
        assert_eq!(arrow.owner_uuid, Some(owner));
    }
}
