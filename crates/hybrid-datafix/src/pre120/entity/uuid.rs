//! The UUID fixes of 1.16 (2511 to 2516): owners of projectiles and UUIDs as int arrays.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's `(int)` casts of the UUID's halves and Java's long arithmetic"
)]

use hybrid_nbt::{Compound, Tag};

use crate::pre120::level::uuid_tag;
use crate::{compound_mut, list_mut, rename};

/// `ABSTRACT_HORSES` and `TAMEABLE_ANIMALS` of `EntityUUIDFix`: animals with an owner.
const OWNED: &[&str] = &[
    "minecraft:donkey",
    "minecraft:horse",
    "minecraft:llama",
    "minecraft:mule",
    "minecraft:skeleton_horse",
    "minecraft:trader_llama",
    "minecraft:zombie_horse",
    "minecraft:cat",
    "minecraft:parrot",
    "minecraft:wolf",
];

/// `ANIMALS` of `EntityUUIDFix`.
const ANIMALS: &[&str] = &[
    "minecraft:bee",
    "minecraft:chicken",
    "minecraft:cow",
    "minecraft:fox",
    "minecraft:mooshroom",
    "minecraft:ocelot",
    "minecraft:panda",
    "minecraft:pig",
    "minecraft:polar_bear",
    "minecraft:rabbit",
    "minecraft:sheep",
    "minecraft:turtle",
    "minecraft:hoglin",
];

/// `MOBS` of `EntityUUIDFix`.
const MOBS: &[&str] = &[
    "minecraft:bat",
    "minecraft:blaze",
    "minecraft:cave_spider",
    "minecraft:cod",
    "minecraft:creeper",
    "minecraft:dolphin",
    "minecraft:drowned",
    "minecraft:elder_guardian",
    "minecraft:ender_dragon",
    "minecraft:enderman",
    "minecraft:endermite",
    "minecraft:evoker",
    "minecraft:ghast",
    "minecraft:giant",
    "minecraft:guardian",
    "minecraft:husk",
    "minecraft:illusioner",
    "minecraft:magma_cube",
    "minecraft:pufferfish",
    "minecraft:zombified_piglin",
    "minecraft:salmon",
    "minecraft:shulker",
    "minecraft:silverfish",
    "minecraft:skeleton",
    "minecraft:slime",
    "minecraft:snow_golem",
    "minecraft:spider",
    "minecraft:squid",
    "minecraft:stray",
    "minecraft:tropical_fish",
    "minecraft:vex",
    "minecraft:villager",
    "minecraft:iron_golem",
    "minecraft:vindicator",
    "minecraft:pillager",
    "minecraft:wandering_trader",
    "minecraft:witch",
    "minecraft:wither",
    "minecraft:wither_skeleton",
    "minecraft:zombie",
    "minecraft:zombie_villager",
    "minecraft:phantom",
    "minecraft:ravager",
    "minecraft:piglin",
];

/// `PROJECTILES` of `EntityUUIDFix`.
const PROJECTILES: &[&str] = &[
    "minecraft:arrow",
    "minecraft:dragon_fireball",
    "minecraft:firework_rocket",
    "minecraft:fireball",
    "minecraft:llama_spit",
    "minecraft:small_fireball",
    "minecraft:snowball",
    "minecraft:spectral_arrow",
    "minecraft:egg",
    "minecraft:ender_pearl",
    "minecraft:experience_bottle",
    "minecraft:potion",
    "minecraft:trident",
    "minecraft:wither_skull",
];

/// `Dynamic.asLong(0)`.
fn long(c: &Compound, key: &str) -> i64 {
    c.get(key).and_then(Tag::as_i64).unwrap_or(0)
}

/// `AbstractUUIDFix.createUUIDFromLongs`: nothing unless both halves are non-zero.
fn from_longs(c: &Compound, most: &str, least: &str) -> Option<Tag> {
    let (most, least) = (long(c, most), long(c, least));
    (most != 0 && least != 0).then(|| uuid_tag(most, least))
}

/// `AbstractUUIDFix.replaceUUIDLeastMost`: `<old>Most` and `<old>Least` become `new`.
pub(super) fn replace_least_most(c: &mut Compound, old: &str, new: &str) {
    let (most, least) = (format!("{old}Most"), format!("{old}Least"));
    if let Some(uuid) = from_longs(c, &most, &least) {
        c.remove(&most);
        c.remove(&least);
        c.insert(new, uuid);
    }
}

/// `AbstractUUIDFix.replaceUUIDMLTag`: the `{M, L}` compound of `old` becomes `new`.
pub(in crate::pre120) fn replace_ml(c: &mut Compound, old: &str, new: &str) {
    if let Some(Tag::Compound(ml)) = c.get(old)
        && let Some(uuid) = from_longs(ml, "M", "L")
    {
        c.remove(old);
        c.insert(new, uuid);
    }
}

/// `AbstractUUIDFix.replaceUUIDString`: the UUID string of `old` becomes `new`.
pub(in crate::pre120) fn replace_string(c: &mut Compound, old: &str, new: &str) {
    if let Some(Tag::String(text)) = c.get(old)
        && let Some((most, least)) = java_uuid(text)
    {
        c.remove(old);
        c.insert(new, uuid_tag(most, least));
    }
}

/// Java's `UUID.fromString`: five dash-separated hexadecimal numbers (`Long.parseLong` with
/// radix 16 each, a leading `+` allowed), masked to their field widths.
fn java_uuid(text: &str) -> Option<(i64, i64)> {
    if text.encode_utf16().count() > 36 {
        return None;
    }
    let parts: Vec<&str> = text.split('-').collect();
    let [a, b, c, d, e] = parts.as_slice() else {
        return None;
    };
    let field = |s: &str, mask: u64| parse_hex_long(s).map(|v| v as u64 & mask);
    let most = (field(a, 0xffff_ffff)? << 32) | (field(b, 0xffff)? << 16) | field(c, 0xffff)?;
    let least = (field(d, 0xffff)? << 48) | field(e, 0xffff_ffff_ffff)?;
    Some((most as i64, least as i64))
}

/// `Long.parseLong(s, 16)` for ASCII digits; `None` where Java throws.
fn parse_hex_long(s: &str) -> Option<i64> {
    let (negative, digits) = match s.as_bytes().first() {
        Some(b'+') => (false, &s[1..]),
        Some(b'-') => (true, &s[1..]),
        _ => (false, s),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: i128 = 0;
    for c in digits.chars() {
        value = value * 16 + i128::from(c.to_digit(16)?);
        if value > i128::from(i64::MAX) + 1 {
            return None;
        }
    }
    let value = if negative { -value } else { value };
    i64::try_from(value).ok()
}

/// `EntityProjectileOwnerFix` (2511): the owner's UUID of projectiles as `OwnerUUID`.
pub(super) fn projectile_owner(c: &mut Compound, id: &str) {
    let (most, least) = match id {
        "minecraft:egg"
        | "minecraft:ender_pearl"
        | "minecraft:experience_bottle"
        | "minecraft:snowball"
        | "minecraft:potion" => {
            let halves = match c.get("owner") {
                Some(Tag::Compound(owner)) => (long(owner, "M"), long(owner, "L")),
                _ => (0, 0),
            };
            c.remove("owner");
            halves
        }
        "minecraft:llama_spit" => {
            let halves = match c.get("Owner") {
                Some(Tag::Compound(owner)) => {
                    (long(owner, "OwnerUUIDMost"), long(owner, "OwnerUUIDLeast"))
                }
                _ => (0, 0),
            };
            c.remove("Owner");
            halves
        }
        "minecraft:arrow" | "minecraft:spectral_arrow" | "minecraft:trident" => {
            let halves = (long(c, "OwnerUUIDMost"), long(c, "OwnerUUIDLeast"));
            c.remove("OwnerUUIDMost");
            c.remove("OwnerUUIDLeast");
            halves
        }
        _ => return,
    };
    if most != 0 && least != 0 {
        c.insert("OwnerUUID", uuid_tag(most, least));
    }
}

/// `EntityUUIDFix` (2514).
pub(super) fn entity(c: &mut Compound, id: &str) {
    replace_least_most(c, "UUID", "UUID");
    if OWNED.contains(&id) {
        animal(c);
        replace_string(c, "OwnerUUID", "Owner");
    } else if ANIMALS.contains(&id) {
        animal(c);
    } else if MOBS.contains(&id) {
        mob(c);
    } else if id == "minecraft:armor_stand" {
        living(c);
    } else if PROJECTILES.contains(&id) {
        rename(c, "OwnerUUID", "Owner");
    }
    match id {
        "minecraft:bee" | "minecraft:zombified_piglin" => replace_string(c, "HurtBy", "HurtBy"),
        "minecraft:fox" => {
            if let Some(trusted) = c.remove("TrustedUUIDs") {
                let entries = match trusted {
                    Tag::List(list) => list.0,
                    _ => Vec::new(),
                };
                let entries = entries
                    .into_iter()
                    .map(|entry| match &entry {
                        Tag::Compound(ml) => from_longs(ml, "M", "L").unwrap_or(entry),
                        _ => entry,
                    })
                    .collect();
                c.insert("Trusted", crate::list_of(entries));
            }
        }
        "minecraft:item" => {
            replace_ml(c, "Owner", "Owner");
            replace_ml(c, "Thrower", "Thrower");
        }
        "minecraft:shulker_bullet" => {
            replace_ml(c, "Owner", "Owner");
            replace_ml(c, "Target", "Target");
        }
        "minecraft:area_effect_cloud" | "minecraft:evoker_fangs" => {
            replace_least_most(c, "OwnerUUID", "Owner");
        }
        "minecraft:zombie_villager" => {
            replace_least_most(c, "ConversionPlayer", "ConversionPlayer");
        }
        "minecraft:piglin" => {
            if let Some(brain) = compound_mut(c, "Brain")
                && let Some(memories) = compound_mut(brain, "memories")
                && let Some(angry_at) = compound_mut(memories, "minecraft:angry_at")
            {
                replace_string(angry_at, "value", "value");
            }
        }
        _ => {}
    }
}

/// `PlayerUUIDFix` (2514).
pub(super) fn player(root: &mut Compound) {
    if let Some(vehicle) = compound_mut(root, "RootVehicle") {
        replace_least_most(vehicle, "Attach", "Attach");
    }
    living(root);
    replace_least_most(root, "UUID", "UUID");
}

/// `EntityUUIDFix.updateAnimal`.
fn animal(c: &mut Compound) {
    mob(c);
    replace_least_most(c, "LoveCause", "LoveCause");
}

/// `EntityUUIDFix.updateMob`.
fn mob(c: &mut Compound) {
    living(c);
    if let Some(leash) = compound_mut(c, "Leash") {
        replace_least_most(leash, "UUID", "UUID");
    }
}

/// `EntityUUIDFix.updateLivingEntity`: the UUIDs of attribute modifiers.
fn living(c: &mut Compound) {
    for attribute in list_mut(c, "Attributes").into_iter().flatten() {
        let Tag::Compound(attribute) = attribute else {
            continue;
        };
        for modifier in list_mut(attribute, "Modifiers").into_iter().flatten() {
            if let Tag::Compound(modifier) = modifier {
                replace_least_most(modifier, "UUID", "UUID");
            }
        }
    }
}
