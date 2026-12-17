//! The own fixes of an item stack between 1.12 and 2679 (the later ones are shared with
//! structure templates in `legacy`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates like Java's primitive conversions"
)]

use hybrid_nbt::{Compound, List, Tag};

use super::ensure_namespaced;
use crate::pre120::level::uuid_tag;
use crate::pre120::tables::{flattened_item, is_damageable_item};
use crate::pre120::text::plain_json;
use crate::{compound_mut, get_str, int_or, list_mut};

/// The namespaced item id, if the stack has one.
fn item_id(c: &Compound) -> Option<String> {
    get_str(c, "id").map(|id| ensure_namespaced(id).into_owned())
}

/// `Typed.getOrCreateTyped` of the stack's `tag`.
fn tag_or_create(c: &mut Compound) -> Option<&mut Compound> {
    if c.get("tag").is_none() {
        c.insert("tag", Compound::new());
    }
    compound_mut(c, "tag")
}

/// `tag.display` of the stack.
fn display(c: &mut Compound) -> Option<&mut Compound> {
    compound_mut(compound_mut(c, "tag")?, "display")
}

/// `ItemStackMapIdFix` (`1451_3`): the damage of a filled map is its map id.
pub(super) fn map_id(c: &mut Compound) {
    if item_id(c).as_deref() == Some("minecraft:filled_map") {
        let damage = int_or(c.get("Damage"), 0);
        if let Some(tag) = tag_or_create(c) {
            tag.insert("map", damage);
        }
    }
}

/// `ItemStackTheFlatteningFix` (`1451_4`): the id with the damage value becomes the 1.13 id; the
/// damage of damageable items moves into `tag.Damage`, every other is dropped.
pub(super) fn flatten(c: &mut Compound) {
    let Some(id) = item_id(c) else {
        return;
    };
    let damage = int_or(c.get("Damage"), 0);
    if let Some(new) = flattened_item(&id, damage) {
        c.insert("id", new);
    }
    if is_damageable_item(&id)
        && let Some(tag) = tag_or_create(c)
    {
        tag.insert("Damage", damage);
    }
    c.remove("Damage");
}

/// `RemoveBlockEntityTagFix` of `1451_5` on items: note blocks and flower pots keep no block
/// entity data.
pub(super) fn remove_block_entity(c: &mut Compound) {
    if let Some(tag) = compound_mut(c, "tag")
        && tag
            .get("BlockEntityTag")
            .and_then(Tag::as_compound)
            .and_then(|data| get_str(data, "id"))
            .is_some_and(|id| {
                matches!(
                    ensure_namespaced(id).as_ref(),
                    "minecraft:noteblock" | "minecraft:flower_pot"
                )
            })
    {
        tag.remove("BlockEntityTag");
    }
}

/// `ItemStackSpawnEggFix` (`1451_5`): the spawn egg of the entity in `tag.EntityTag`, a pig's
/// for entity types without one. Vanilla reads the entity as a typed choice of 1.12's entity
/// types; without one it creates the choice type's default, which is the wither.
pub(super) fn spawn_egg(c: &mut Compound) {
    if item_id(c).as_deref() != Some("minecraft:spawn_egg") {
        return;
    }
    let entity = match c.get("tag") {
        Some(Tag::Compound(tag)) => match tag.get("EntityTag") {
            Some(Tag::Compound(entity)) => get_str(entity, "id").map(ensure_namespaced),
            _ => None,
        },
        _ => None,
    };
    let egg = match entity
        .as_deref()
        .and_then(|id| id.strip_prefix("minecraft:"))
    {
        Some(name) if ENTITY_TYPES_1_12.contains(&name) => {
            if crate::legacy::SPAWN_EGGS.contains(&name) {
                format!("minecraft:{name}_spawn_egg")
            } else {
                "minecraft:pig_spawn_egg".to_owned()
            }
        }
        _ => "minecraft:wither_spawn_egg".to_owned(),
    };
    c.insert("id", egg);
}

/// The entity types of 1.12 (schema 705), the choices an item's `EntityTag` is read as.
const ENTITY_TYPES_1_12: &[&str] = &[
    "area_effect_cloud",
    "armor_stand",
    "arrow",
    "bat",
    "blaze",
    "boat",
    "cave_spider",
    "chest_minecart",
    "chicken",
    "commandblock_minecart",
    "cow",
    "creeper",
    "donkey",
    "dragon_fireball",
    "egg",
    "elder_guardian",
    "ender_crystal",
    "ender_dragon",
    "ender_pearl",
    "enderman",
    "endermite",
    "evocation_fangs",
    "evocation_illager",
    "eye_of_ender_signal",
    "falling_block",
    "fireball",
    "fireworks_rocket",
    "furnace_minecart",
    "ghast",
    "giant",
    "guardian",
    "hopper_minecart",
    "horse",
    "husk",
    "illusion_illager",
    "item",
    "item_frame",
    "leash_knot",
    "llama",
    "llama_spit",
    "magma_cube",
    "minecart",
    "mooshroom",
    "mule",
    "ocelot",
    "painting",
    "parrot",
    "pig",
    "polar_bear",
    "potion",
    "rabbit",
    "sheep",
    "shulker",
    "shulker_bullet",
    "silverfish",
    "skeleton",
    "skeleton_horse",
    "slime",
    "small_fireball",
    "snowball",
    "snowman",
    "spawner_minecart",
    "spectral_arrow",
    "spider",
    "squid",
    "stray",
    "tnt",
    "tnt_minecart",
    "vex",
    "villager",
    "villager_golem",
    "vindication_illager",
    "witch",
    "wither",
    "wither_skeleton",
    "wither_skull",
    "wolf",
    "xp_bottle",
    "xp_orb",
    "zombie",
    "zombie_horse",
    "zombie_pigman",
    "zombie_villager",
];

/// `ItemCustomNameToComponentFix` (1458): the plain custom name becomes a text component.
pub(super) fn custom_name(c: &mut Compound) {
    if let Some(display) = display(c)
        && let Some(Tag::String(name)) = display.get_mut("Name")
    {
        *name = plain_json(name);
    }
}

/// `ItemLoreFix` (1803): every plain lore line becomes a text component.
pub(super) fn lore(c: &mut Compound) {
    if let Some(display) = display(c)
        && let Some(lines) = list_mut(display, "Lore")
        && lines.iter().all(|line| matches!(line, Tag::String(_)))
    {
        for line in lines {
            if let Tag::String(text) = line {
                *text = plain_json(text);
            }
        }
    }
}

/// `OminousBannerRenameFix` (1948).
pub(super) fn ominous_banner(c: &mut Compound) {
    if item_id(c).as_deref() == Some("minecraft:white_banner")
        && let Some(display) = display(c)
        && let Some(Tag::String(name)) = display.get_mut("Name")
    {
        *name = name.replace(
            "\"translate\":\"block.minecraft.illager_banner\"",
            "\"translate\":\"block.minecraft.ominous_banner\"",
        );
    }
}

/// `ItemStackEnchantmentNamesFix.MAP`.
const ENCHANTMENTS: &[(i32, &str)] = &[
    (0, "minecraft:protection"),
    (1, "minecraft:fire_protection"),
    (2, "minecraft:feather_falling"),
    (3, "minecraft:blast_protection"),
    (4, "minecraft:projectile_protection"),
    (5, "minecraft:respiration"),
    (6, "minecraft:aqua_affinity"),
    (7, "minecraft:thorns"),
    (8, "minecraft:depth_strider"),
    (9, "minecraft:frost_walker"),
    (10, "minecraft:binding_curse"),
    (16, "minecraft:sharpness"),
    (17, "minecraft:smite"),
    (18, "minecraft:bane_of_arthropods"),
    (19, "minecraft:knockback"),
    (20, "minecraft:fire_aspect"),
    (21, "minecraft:looting"),
    (22, "minecraft:sweeping"),
    (32, "minecraft:efficiency"),
    (33, "minecraft:silk_touch"),
    (34, "minecraft:unbreaking"),
    (35, "minecraft:fortune"),
    (48, "minecraft:power"),
    (49, "minecraft:punch"),
    (50, "minecraft:flame"),
    (51, "minecraft:infinity"),
    (61, "minecraft:luck_of_the_sea"),
    (62, "minecraft:lure"),
    (65, "minecraft:loyalty"),
    (66, "minecraft:impaling"),
    (67, "minecraft:riptide"),
    (68, "minecraft:channeling"),
    (70, "minecraft:mending"),
    (71, "minecraft:vanishing_curse"),
];

/// `ItemStackEnchantmentNamesFix` (1494): numeric enchantment ids to names (`"null"` for
/// unknown ones); `ench` becomes `Enchantments`.
pub(super) fn enchantment_names(c: &mut Compound) {
    let Some(tag) = compound_mut(c, "tag") else {
        return;
    };
    let name_ids = |list: &mut List| {
        for entry in &mut list.0 {
            if let Tag::Compound(entry) = entry {
                let id = int_or(entry.get("id"), 0);
                let name = ENCHANTMENTS
                    .iter()
                    .find(|(numeric, _)| *numeric == id)
                    .map_or("null", |(_, name)| *name);
                entry.insert("id", name);
            }
        }
    };
    if let Some(Tag::List(_)) = tag.get("ench")
        && let Some(Tag::List(mut list)) = tag.remove("ench")
    {
        name_ids(&mut list);
        tag.insert("Enchantments", list);
    }
    if let Some(Tag::List(list)) = tag.get_mut("StoredEnchantments") {
        name_ids(list);
    }
}

/// `ItemStackUUIDFix` (2514): attribute modifier UUIDs and the id of a player head's owner as
/// int arrays.
pub(super) fn uuids(c: &mut Compound) {
    let head = item_id(c).as_deref() == Some("minecraft:player_head");
    let Some(tag) = compound_mut(c, "tag") else {
        return;
    };
    match tag.get_mut("AttributeModifiers") {
        Some(Tag::List(list)) => {
            for modifier in &mut list.0 {
                if let Tag::Compound(modifier) = modifier {
                    uuid_from_most_least(modifier, "UUID");
                }
            }
        }
        // Numbers stream and are written back as they were.
        Some(Tag::ByteArray(_) | Tag::IntArray(_) | Tag::LongArray(_)) | None => {}
        // `Dynamic.asStream` of anything else is empty.
        Some(other) => *other = Tag::List(List::new()),
    }
    if head
        && let Some(owner) = compound_mut(tag, "SkullOwner")
        && let Some(uuid) = get_str(owner, "Id").and_then(java_uuid)
    {
        owner.insert("Id", uuid_tag(uuid.0, uuid.1));
    }
}

/// `AbstractUUIDFix.replaceUUIDLeastMost`: `<key>Most` and `<key>Least` (both non-zero) become
/// the int array `<key>`.
pub(super) fn uuid_from_most_least(c: &mut Compound, key: &str) {
    let most_key = format!("{key}Most");
    let least_key = format!("{key}Least");
    let long = |name: &str| c.get(name).and_then(Tag::as_i64).unwrap_or(0);
    let (most, least) = (long(&most_key), long(&least_key));
    if most != 0 && least != 0 {
        c.remove(&most_key);
        c.remove(&least_key);
        c.insert(key, uuid_tag(most, least));
    }
}

/// `UUID.fromString`: five dash separated hexadecimal numbers (`Long.parseLong` with radix
/// 16, so signs and any length up to 36 characters are taken), as most and least bits.
fn java_uuid(s: &str) -> Option<(i64, i64)> {
    if s.encode_utf16().count() > 36 {
        return None;
    }
    let parts: Vec<&str> = s.split('-').collect();
    let [a, b, c, d, e] = parts.as_slice() else {
        return None;
    };
    let most = (hex_long(a)? & 0xffff_ffff) << 32
        | (hex_long(b)? & 0xffff) << 16
        | (hex_long(c)? & 0xffff);
    let least = (hex_long(d)? & 0xffff) << 48 | (hex_long(e)? & 0xffff_ffff_ffff);
    Some((most, least))
}

/// `Long.parseLong(s, 16)`.
fn hex_long(s: &str) -> Option<i64> {
    let (negative, digits) = match s.as_bytes().first()? {
        b'-' => (true, &s[1..]),
        b'+' => (false, &s[1..]),
        _ => (false, s),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: i128 = 0;
    for digit in digits.chars() {
        value = value * 16 + i128::from(digit.to_digit(16)?);
        if value > i128::from(i64::MAX) + 1 {
            return None;
        }
    }
    let value = if negative { -value } else { value };
    i64::try_from(value).ok()
}

/// The `AttributesRenameLegacy` table of 2523.
const ATTRIBUTES: &[(&str, &str)] = &[
    ("generic.maxHealth", "minecraft:generic.max_health"),
    ("Max Health", "minecraft:generic.max_health"),
    (
        "zombie.spawnReinforcements",
        "minecraft:zombie.spawn_reinforcements",
    ),
    (
        "Spawn Reinforcements Chance",
        "minecraft:zombie.spawn_reinforcements",
    ),
    ("horse.jumpStrength", "minecraft:horse.jump_strength"),
    ("Jump Strength", "minecraft:horse.jump_strength"),
    ("generic.followRange", "minecraft:generic.follow_range"),
    ("Follow Range", "minecraft:generic.follow_range"),
    (
        "generic.knockbackResistance",
        "minecraft:generic.knockback_resistance",
    ),
    (
        "Knockback Resistance",
        "minecraft:generic.knockback_resistance",
    ),
    ("generic.movementSpeed", "minecraft:generic.movement_speed"),
    ("Movement Speed", "minecraft:generic.movement_speed"),
    ("generic.flyingSpeed", "minecraft:generic.flying_speed"),
    ("Flying Speed", "minecraft:generic.flying_speed"),
    ("generic.attackDamage", "minecraft:generic.attack_damage"),
    (
        "generic.attackKnockback",
        "minecraft:generic.attack_knockback",
    ),
    ("generic.attackSpeed", "minecraft:generic.attack_speed"),
    (
        "generic.armorToughness",
        "minecraft:generic.armor_toughness",
    ),
];

/// The 2523 name of an attribute (`createRenamerNoNamespace`: exact names only).
pub(super) fn attribute_name(name: &str) -> Option<&'static str> {
    ATTRIBUTES
        .iter()
        .find(|(old, _)| *old == name)
        .map(|(_, new)| *new)
}

/// `AttributesRenameLegacy` (2523) of an item: the `AttributeName` of each modifier.
pub(super) fn attribute_names(c: &mut Compound) {
    let Some(tag) = compound_mut(c, "tag") else {
        return;
    };
    for modifier in list_mut(tag, "AttributeModifiers").into_iter().flatten() {
        if let Tag::Compound(modifier) = modifier
            && let Some(Tag::String(name)) = modifier.get_mut("AttributeName")
            && let Some(new) = attribute_name(name)
        {
            new.clone_into(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use hybrid_nbt::{Compound, List, Tag};

    use super::{enchantment_names, java_uuid, lore, map_id, uuids};

    #[test]
    fn uuid_strings() {
        let cases = [
            ("0-0-0-0-0", Some((0, 0))),
            ("+1-2-3-4-5", Some((4295098371, 1125899906842629))),
            ("ffffffffffffffff-1-1-1-1", None),
            ("1-2-3-4", None),
            ("1-2-3-4-5-6", None),
            ("1--3-4-5", None),
            (
                "12345678-1234-1234-1234-123456789abc",
                Some((1311768465173123636, 1311693407470000828)),
            ),
            ("FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF", Some((-1, -1))),
            ("-8000000000000000-1-1-1-1", None),
        ];
        for (input, expected) in cases {
            assert_eq!(java_uuid(input), expected, "{input}");
        }
    }

    #[test]
    fn stack_fixes() {
        let mut map = Compound::new()
            .with("id", "minecraft:filled_map")
            .with("Damage", 7i16);
        map_id(&mut map);
        assert_eq!(
            map.get("tag"),
            Some(&Tag::Compound(Compound::new().with("map", 7)))
        );

        let enchantment = |id: i16| Tag::Compound(Compound::new().with("id", id).with("lvl", 1i16));
        let mut book = Compound::new().with(
            "tag",
            Compound::new()
                .with("ench", List(vec![enchantment(16), enchantment(99)]))
                .with(
                    "display",
                    Compound::new().with("Lore", List(vec!["a".into()])),
                ),
        );
        enchantment_names(&mut book);
        lore(&mut book);
        let tag = book.get("tag").and_then(Tag::as_compound);
        let ids: Vec<_> = tag
            .and_then(|t| t.get("Enchantments"))
            .map(|l| match l {
                Tag::List(l) => {
                    l.0.iter()
                        .filter_map(|e| e.as_compound()?.get("id")?.as_str())
                        .collect()
                }
                _ => Vec::new(),
            })
            .unwrap_or_default();
        assert_eq!(ids, ["minecraft:sharpness", "null"]);
        let line = tag
            .and_then(|t| t.get("display")?.as_compound()?.get("Lore"))
            .cloned();
        assert_eq!(line, Some(Tag::List(List(vec![r#"{"text":"a"}"#.into()]))));

        let mut head = Compound::new().with("id", "minecraft:player_head").with(
            "tag",
            Compound::new()
                .with(
                    "SkullOwner",
                    Compound::new().with("Id", "12345678-1234-1234-1234-123456789abc"),
                )
                .with("AttributeModifiers", 1i8),
        );
        uuids(&mut head);
        let tag = head.get("tag").and_then(Tag::as_compound);
        assert_eq!(
            tag.and_then(|t| t.get("SkullOwner")?.as_compound()?.get("Id")),
            Some(&Tag::IntArray(vec![
                305419896, 305402420, 305402420, 1450744508
            ]))
        );
        assert_eq!(
            tag.and_then(|t| t.get("AttributeModifiers")),
            Some(&Tag::List(List::new()))
        );
    }
}
