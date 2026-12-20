//! Synched data and NBT of the zombie family.

use super::{Affliction, set_can_break_doors, zs, zs_mut};
use crate::entity_data::DataWriter;
use crate::entity_data::serializer;
use crate::mob::common;
use crate::mob::{Kind, MobData};
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};

pub fn encode_data(w: &mut DataWriter<'_>, m: &MobData) {
    if m.kind == Kind::Giant {
        return;
    }
    let z = zs(m);
    w.boolean(16, m.baby, false);
    w.int(17, 0, 0);
    w.boolean(18, z.is_some_and(|z| z.drowning.converting), false);
    w.boolean(19, z.is_some_and(|z| z.freezing.converting), false);
    if m.kind == Kind::ZombieVillager {
        let z = z.cloned().unwrap_or_default();
        w.boolean(20, z.curing, false);
        w.raw(21, serializer::VILLAGER_DATA, false, |o| {
            hybrid_protocol::codec::write_varint(o, i32::from(z.villager_type));
            hybrid_protocol::codec::write_varint(o, i32::from(z.profession));
            hybrid_protocol::codec::write_varint(o, z.villager_level.max(1));
        });
        w.boolean(22, z.data_finalized, false);
    }
}

/// The conversion data of a zombie: each tracker of its kind
/// (`ConversionTracker.addAdditionalSaveData`).
pub fn save_conversion(
    data: Option<&hybrid_gamedata::GameData>,
    m: &MobData,
    out: &mut Compound,
) {
    let z = zs(m).cloned().unwrap_or_default();
    for which in [Affliction::Drowning, Affliction::Freezing] {
        if !which.applies(m.kind) {
            continue;
        }
        let c = which.state(&z);
        let (affliction, conversion) = which.tags();
        out.insert(conversion, if c.converting { c.time } else { -1 });
        out.insert(
            affliction,
            if which.afflicted(data, m) {
                c.affliction
            } else {
                -1
            },
        );
    }
}

/// Reads the conversion data of a zombie (`ConversionTracker.readAdditionalSaveData`).
pub fn load_conversion(m: &mut MobData, tag: &Compound) {
    let int = |k: &str| crate::mob::entity_nbt::get_int(tag, k);
    let kind = m.kind;
    let z = zs_mut(m);
    for which in [Affliction::Drowning, Affliction::Freezing] {
        if !which.applies(kind) {
            continue;
        }
        let (affliction, conversion) = which.tags();
        let c = match which {
            Affliction::Drowning => &mut z.drowning,
            Affliction::Freezing => &mut z.freezing,
        };
        c.affliction = int(affliction).unwrap_or(0);
        match int(conversion) {
            Some(t) if t != -1 => {
                c.time = t;
                c.converting = true;
            }
            _ => c.converting = false,
        }
    }
}

pub fn save(game_data: Option<&hybrid_gamedata::GameData>, m: &MobData, out: &mut Compound) {
    if m.kind == Kind::Giant {
        return;
    }
    out.insert("IsBaby", m.baby);
    out.insert("CanBreakDoors", m.can_break_doors);
    save_conversion(game_data, m, out);
    save_attributes(m, out);
    let z = zs(m).cloned().unwrap_or_default();
    match m.kind {
        Kind::ZombieVillager => {
            let mut data = Compound::new();
            let name = |r: &hybrid_data::registry::Registry, i: u16| {
                r.entries
                    .get(usize::from(i))
                    .copied()
                    .unwrap_or(names::villager_profession::NONE)
            };
            data.insert(
                "type",
                name(&hybrid_data::registry::VILLAGER_TYPE, z.villager_type),
            );
            data.insert(
                "profession",
                name(&hybrid_data::registry::VILLAGER_PROFESSION, z.profession),
            );
            data.insert("level", z.villager_level.max(1));
            out.insert("VillagerData", data);
            out.insert("VillagerDataFinalized", z.data_finalized);
            out.insert("ConversionTime", if z.curing { z.cure_time } else { -1 });
            if let Some(u) = z.cure_starter {
                out.insert("ConversionPlayer", Tag::uuid(u));
            }
            out.insert("Xp", z.villager_xp);
            if let Some(g) = &z.gossips {
                out.insert("Gossips", g.save());
            }
            if let Some(o) = &*z.offers {
                crate::mob::fam::village::merchant::save_offers(o, out);
            }
        }
        Kind::ZombifiedPiglin => common::save_anger(m, out),
        _ => {}
    }
}

/// `LivingEntity.addAdditionalSaveData`'s `attributes` of the zombies: the instances
/// `finalizeSpawn` and `handleAttributes` create, with the type's base values and the spawn
/// bonuses as Vanilla's permanent modifiers (effect modifiers are transient and not saved).
/// A base a command changed is written as it is.
pub fn save_attributes(m: &MobData, out: &mut Compound) {
    let a = m.base_attrs.as_deref().unwrap_or(&m.attrs);
    let d = crate::mob::Attrs::of(m.kind.type_id());
    let z = zs(m).cloned().unwrap_or_default();
    // The base `attrs` keeps with a bonus folded in: the type's when it is untouched.
    let unbake = |current: f64, default: f64, baked: f64| {
        if current.to_bits() == baked.to_bits() {
            default
        } else {
            current
        }
    };
    let mut list = Vec::new();
    let mut follow = d.follow_range * (1.0 + m.spawn_bonus);
    if z.follow_bonus != 0.0 {
        follow *= 1.0 + z.follow_bonus;
    }
    let mut mods = Vec::new();
    if m.spawn_bonus != 0.0 {
        mods.push((
            "minecraft:random_spawn_bonus",
            m.spawn_bonus,
            "add_multiplied_base",
        ));
    }
    if z.follow_bonus != 0.0 {
        mods.push((
            "minecraft:zombie_random_spawn_bonus",
            z.follow_bonus,
            "add_multiplied_total",
        ));
    }
    let base = unbake(a.follow_range, d.follow_range, follow);
    list.push(attribute_tag(names::attribute::FOLLOW_RANGE, base, &mods));
    let base = unbake(
        a.knockback_resistance,
        d.knockback_resistance,
        d.knockback_resistance + z.knockback_bonus,
    );
    let mods = [(
        "minecraft:random_spawn_bonus",
        z.knockback_bonus,
        "add_value",
    )];
    list.push(attribute_tag(
        names::attribute::KNOCKBACK_RESISTANCE,
        base,
        if z.knockback_bonus == 0.0 { &[] } else { &mods },
    ));
    let leader = "minecraft:leader_zombie_bonus";
    let base = unbake(
        a.max_health,
        d.max_health,
        d.max_health * (1.0 + z.leader_health),
    );
    if z.leader_health != 0.0 || base.to_bits() != d.max_health.to_bits() {
        let mods = [(leader, z.leader_health, "add_multiplied_total")];
        let mods: &[_] = if z.leader_health == 0.0 { &[] } else { &mods };
        list.push(attribute_tag(names::attribute::MAX_HEALTH, base, mods));
    }
    // `LivingEntity.aiStep`'s `removeFrost` from the first tick on, `setBaby` at once.
    if m.tick_count > 0 || m.baby || z.speed_instance {
        let baked = d.movement_speed + d.movement_speed * 0.5;
        let base = if m.baby {
            unbake(a.movement_speed, d.movement_speed, baked)
        } else {
            a.movement_speed
        };
        list.push(attribute_tag(names::attribute::MOVEMENT_SPEED, base, &[]));
    }
    let charge = -f64::from(0.05_f32);
    let mut mods = Vec::new();
    if z.leader_reinforcement != 0.0 {
        mods.push((leader, z.leader_reinforcement, "add_value"));
    }
    if z.caller_charge {
        mods.push(("minecraft:reinforcement_caller_charge", charge, "add_value"));
    }
    if z.callee_charge {
        mods.push(("minecraft:reinforcement_callee_charge", charge, "add_value"));
    }
    list.push(attribute_tag(
        names::attribute::SPAWN_REINFORCEMENTS,
        z.reinforcement_base,
        &mods,
    ));
    out.insert("attributes", hybrid_nbt::List(list));
}

/// One saved attribute instance: its id, base and permanent modifiers.
fn attribute_tag(id: &str, base: f64, mods: &[(&str, f64, &str)]) -> Tag {
    let mut c = Compound::new();
    c.insert("id", id);
    c.insert("base", base);
    if !mods.is_empty() {
        let list = mods
            .iter()
            .map(|&(id, amount, operation)| {
                let mut x = Compound::new();
                x.insert("id", id);
                x.insert("amount", amount);
                x.insert("operation", operation);
                Tag::Compound(x)
            })
            .collect();
        c.insert("modifiers", hybrid_nbt::List(list));
    }
    Tag::Compound(c)
}

/// The value of a saved attribute: its base with the modifiers applied (`AttributeInstance`
/// order: add, multiply base, multiply total).
fn attribute_value(c: &Compound) -> Option<f64> {
    let base = crate::mob::entity_nbt::get_double(c, "base")?;
    let mut mods = Vec::new();
    if let Some(Tag::List(l)) = c.get("modifiers") {
        for t in &l.0 {
            if let Tag::Compound(m) = t
                && let Some(amount) = crate::mob::entity_nbt::get_double(m, "amount")
            {
                mods.push((
                    m.get("operation").and_then(Tag::as_str).unwrap_or(""),
                    amount,
                ));
            }
        }
    }
    let mut v = base;
    for (op, a) in &mods {
        if *op == "add_value" {
            v += a;
        }
    }
    let mut r = v;
    for (op, a) in &mods {
        if *op == "add_multiplied_base" {
            r += v * a;
        }
    }
    for (op, a) in &mods {
        if *op == "add_multiplied_total" {
            r *= 1.0 + a;
        }
    }
    Some(r)
}

/// Reads the zombie attributes [`save_attributes`] writes (before the health, like
/// `LivingEntity.readAdditionalSaveData`): the shared attributes, and the reinforcement
/// chance, which only zombies keep.
pub fn load_attributes(m: &mut MobData, tag: &Compound) {
    crate::mob::entity_nbt::load_attributes(m, tag.get("attributes"));
    let Some(Tag::List(l)) = tag.get("attributes") else {
        return;
    };
    for t in &l.0 {
        if let Tag::Compound(c) = t
            && c.get("id").and_then(Tag::as_str) == Some(names::attribute::SPAWN_REINFORCEMENTS)
            && let Some(v) = attribute_value(c)
        {
            let z = zs_mut(m);
            z.reinforcement = v;
            z.reinforcement_base = crate::mob::entity_nbt::get_double(c, "base").unwrap_or(0.0);
            z.leader_reinforcement = 0.0;
            if let Some(Tag::List(l)) = c.get("modifiers") {
                for t in &l.0 {
                    let Tag::Compound(x) = t else { continue };
                    let amount = crate::mob::entity_nbt::get_double(x, "amount").unwrap_or(0.0);
                    match x.get("id").and_then(Tag::as_str) {
                        Some("minecraft:leader_zombie_bonus") => z.leader_reinforcement = amount,
                        Some("minecraft:reinforcement_caller_charge") => z.caller_charge = true,
                        Some("minecraft:reinforcement_callee_charge") => z.callee_charge = true,
                        _ => {}
                    }
                }
            }
        }
    }
}

pub fn load(m: &mut MobData, tag: &Compound) {
    if m.kind == Kind::Giant {
        return;
    }
    super::super::set_baby(m, tag.get_bool_or("IsBaby", false));
    set_can_break_doors(m, tag.get_bool_or("CanBreakDoors", false));
    load_conversion(m, tag);
    match m.kind {
        Kind::ZombieVillager => {
            let int = |k: &str| crate::mob::entity_nbt::get_int(tag, k);
            let finalized = tag.get_bool_or("VillagerDataFinalized", false);
            let data = match tag.get("VillagerData") {
                Some(Tag::Compound(c)) => Some(c.clone()),
                _ => None,
            };
            let z = zs_mut(m);
            if finalized || data.is_some() {
                z.data_finalized = true;
                if let Some(d) = data {
                    let id = |r: &hybrid_data::registry::Registry, k: &str, def: &str| {
                        let name = d.get(k).and_then(Tag::as_str).unwrap_or(def);
                        r.id(name).unwrap_or(0)
                    };
                    z.villager_type = id(
                        &hybrid_data::registry::VILLAGER_TYPE,
                        "type",
                        names::villager_type::PLAINS,
                    );
                    z.profession = id(
                        &hybrid_data::registry::VILLAGER_PROFESSION,
                        "profession",
                        names::villager_profession::NONE,
                    );
                    z.villager_level =
                        crate::mob::entity_nbt::get_int(&d, "level").map_or(1, |v| v.max(1));
                }
            }
            z.villager_xp = int("Xp").unwrap_or(0);
            if tag.get("Gossips").is_some() {
                z.gossips = Some(crate::mob::fam::village::gossip::Gossips::load(
                    tag.get("Gossips"),
                ));
            }
            *z.offers = crate::mob::fam::village::merchant::load_offers(tag);
            match int("ConversionTime") {
                Some(t) if t != -1 => {
                    z.curing = true;
                    z.cure_time = t;
                    z.cure_starter = tag.get_uuid("ConversionPlayer");
                }
                _ => {
                    z.curing = false;
                    z.cure_time = -1;
                }
            }
        }
        Kind::ZombifiedPiglin => common::load_anger(m, tag, 0),
        _ => {}
    }
}

// --- Goals --------------------------------------------------------------------------------
