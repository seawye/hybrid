//! `level.dat` of 1.12 to 1.19: the `Data` compound (Vanilla's `LEVEL` type) and the world
//! generation settings in it (`WORLD_GEN_SETTINGS`).
//!
//! Vanilla fixes the two separately, both from the `DataVersion` of `level.dat`: `Data` as
//! `LEVEL` and, in the file fix of 26.1, its `WorldGenSettings` as `WORLD_GEN_SETTINGS`. The
//! settings created by `LevelLegacyWorldGenSettingsFix` (2538) therefore get every world
//! generation fix too, from `WorldGenSettingsFix` (2550) on.

mod generator;
mod world_gen;

use hybrid_nbt::{Compound, List, Tag};

use super::{Fix, steps};
use crate::{Ctx, compound_mut, fix_block_pos, number};

/// The `Data` compound of a `level.dat` (`LEVEL`), and its `WorldGenSettings`. The `Player`
/// inside is not part of the type (it is upgraded as player data).
pub(super) fn level(data: &mut Compound, cx: Ctx) -> Fix {
    for key in steps(cx) {
        match key {
            1451_5 => generator::flat_generator_info(data)?,
            1506_0 => generator::generator_options(data)?,
            2514_0 => uuids(data),
            2538_0 => legacy_world_gen_settings(data),
            3440_0 => crate::level::remove_feature_flag(data, "minecraft:update_1_20"),
            3459_0 => dragon_fight(data),
            _ => {}
        }
    }
    if let Some(settings) = compound_mut(data, "WorldGenSettings") {
        world_gen::world_gen_settings(settings, cx)?;
    }
    Ok(())
}

/// `LevelUUIDFix` (2514): the dragon of every dimension's dragon fight, the wandering trader
/// and the players of the custom boss events.
fn uuids(data: &mut Compound) {
    if let Some(Tag::Compound(dimensions)) = data.get_mut("DimensionData") {
        for (_, dimension) in dimensions.iter_mut() {
            if let Tag::Compound(dimension) = dimension
                && let Some(Tag::Compound(fight)) = dimension.get_mut("DragonFight")
                && let Some(uuid) = uuid_from_longs(fight, "DragonUUIDMost", "DragonUUIDLeast")
            {
                fight.remove("DragonUUIDMost");
                fight.remove("DragonUUIDLeast");
                fight.insert("Dragon", uuid);
            }
        }
    }
    if let Some(uuid) = data
        .get("WanderingTraderId")
        .and_then(Tag::as_str)
        .and_then(parse_uuid)
    {
        data.insert("WanderingTraderId", uuid);
    }
    if let Some(Tag::Compound(events)) = data.get_mut("CustomBossEvents") {
        for (_, event) in events.iter_mut() {
            if let Tag::Compound(event) = event
                && let Some(players) = event.get_mut("Players")
            {
                let fixed = as_stream(players)
                    .into_iter()
                    .map(|player| match &player {
                        Tag::Compound(c) => uuid_from_longs(c, "M", "L").unwrap_or(player),
                        _ => player,
                    })
                    .collect();
                *players = Tag::List(List(fixed));
            }
        }
    }
}

/// `LevelLegacyWorldGenSettingsFix` (2538): the generator fields move into `WorldGenSettings`.
fn legacy_world_gen_settings(data: &mut Compound) {
    let mut settings = match data.remove("WorldGenSettings") {
        Some(Tag::Compound(settings)) => settings,
        Some(other) => {
            // `Dynamic.set` on a value that is no map leaves it as it is.
            data.insert("WorldGenSettings", other);
            return;
        }
        None => Compound::new(),
    };
    for key in [
        "RandomSeed",
        "generatorName",
        "generatorOptions",
        "generatorVersion",
        "legacy_custom_options",
        "MapFeatures",
        "BonusChest",
    ] {
        if let Some(value) = data.remove(key) {
            settings.insert(key, value);
        }
    }
    data.insert("WorldGenSettings", settings);
}

/// `LegacyDragonFightFix` (3459): without a `DragonFight`, the one of the end's
/// `DimensionData` becomes it, its exit portal position an int array.
fn dragon_fight(data: &mut Compound) {
    if data.get("DragonFight").is_some() {
        return;
    }
    let legacy = match data.get("DimensionData") {
        Some(Tag::Compound(dimensions)) => match dimensions.get("1") {
            Some(Tag::Compound(end)) => end.get("DragonFight").cloned(),
            _ => None,
        },
        _ => None,
    };
    let mut fight = legacy.unwrap_or_else(|| Tag::Compound(Compound::new()));
    if let Tag::Compound(fight) = &mut fight
        && let Some(pos) = fight.remove("ExitPortalLocation")
    {
        fight.insert("ExitPortalLocation", fix_block_pos(pos));
    }
    data.insert("DragonFight", fight);
}

// Helpers with the semantics of DataFixerUpper's `Dynamic` on `NbtOps` and of Java, shared by
// the level, saved data and structure fixes.

/// `AbstractUUIDFix.createUUIDFromLongs`: the UUID of two long fields, unless one is 0.
pub(super) fn uuid_from_longs(c: &Compound, most: &str, least: &str) -> Option<Tag> {
    let most = long_or(c.get(most), 0);
    let least = long_or(c.get(least), 0);
    (most != 0 && least != 0).then(|| uuid_tag(most, least))
}

/// `AbstractUUIDFix.createUUIDTag`: four ints, most significant first.
pub(super) fn uuid_tag(most: i64, least: i64) -> Tag {
    Tag::uuid((u128::from(most.cast_unsigned()) << 64) | u128::from(least.cast_unsigned()))
}

/// `AbstractUUIDFix.createUUIDFromString`: Java's lenient `UUID.fromString` (five hexadecimal
/// groups of any length up to 36 characters in all).
fn parse_uuid(s: &str) -> Option<Tag> {
    if s.len() > 36 {
        return None;
    }
    let parts: Vec<&str> = s.split('-').collect();
    let [a, b, c, d, e] = parts.as_slice() else {
        return None;
    };
    let hex = |p: &str| i64::from_str_radix(p, 16).ok();
    let most = ((hex(a)? & 0xffff_ffff) << 32) | ((hex(b)? & 0xffff) << 16) | (hex(c)? & 0xffff);
    let least = ((hex(d)? & 0xffff) << 48) | (hex(e)? & 0xffff_ffff_ffff);
    Some(uuid_tag(most, least))
}

/// `Dynamic.asLong(default)`: Java's `Number.longValue` of any number.
pub(super) fn long_or(tag: Option<&Tag>, default: i64) -> i64 {
    match tag {
        Some(Tag::Long(v)) => *v,
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Java's `(long)` of a double: saturating"
        )]
        Some(tag) => number(tag).map_or(default, |v| v as i64),
        None => default,
    }
}

/// `Dynamic.asBoolean(default)`: any number is true unless it is zero.
pub(super) fn bool_or(tag: Option<&Tag>, default: bool) -> bool {
    match tag {
        Some(Tag::Byte(v)) => *v != 0,
        Some(Tag::Short(v)) => *v != 0,
        Some(Tag::Int(v)) => *v != 0,
        Some(Tag::Long(v)) => *v != 0,
        Some(Tag::Float(v)) => *v != 0.0,
        Some(Tag::Double(v)) => *v != 0.0,
        _ => default,
    }
}

/// `Dynamic.asStream()`: the elements of a list or numeric array (`NbtOps.getStream`), none
/// for other values.
pub(super) fn as_stream(tag: &Tag) -> Vec<Tag> {
    as_stream_opt(tag).unwrap_or_default()
}

/// `Dynamic.asStreamOpt()`: the elements of a list or numeric array, `None` for other values.
pub(super) fn as_stream_opt(tag: &Tag) -> Option<Vec<Tag>> {
    match tag {
        Tag::List(list) => Some(list.0.clone()),
        Tag::ByteArray(a) => Some(a.iter().map(|&v| Tag::Byte(v)).collect()),
        Tag::IntArray(a) => Some(a.iter().map(|&v| Tag::Int(v)).collect()),
        Tag::LongArray(a) => Some(a.iter().map(|&v| Tag::Long(v)).collect()),
        _ => None,
    }
}

/// [`ensure_namespaced`](crate::ensure_namespaced) in place.
pub(super) fn ensure_namespaced(id: &mut String) {
    if let std::borrow::Cow::Owned(namespaced) = crate::ensure_namespaced(id) {
        *id = namespaced;
    }
}

/// Java's `String.split` of a single-character separator: at most `limit` parts (0: any
/// number, trailing empty parts dropped); a string without the separator is its only part.
pub(super) fn java_split(s: &str, separator: char, limit: usize) -> Vec<&str> {
    if !s.contains(separator) {
        return vec![s];
    }
    if limit > 0 {
        return s.splitn(limit, separator).collect();
    }
    let mut parts: Vec<&str> = s.split(separator).collect();
    while parts.last() == Some(&"") {
        parts.pop();
    }
    parts
}

/// `NumberUtils.toInt(s, default)` (Java's `Integer.parseInt`, the default when it fails).
pub(super) fn to_int(s: &str, default: i32) -> i32 {
    s.parse().unwrap_or(default)
}

/// `Dynamic.update` with `Dynamic.createList` of the stream: a present value becomes the list
/// of its elements mapped by `f` (an empty list if it is no list).
pub(super) fn update_list(c: &mut Compound, key: &str, f: impl FnMut(Tag) -> Tag) {
    if let Some(value) = c.get_mut(key) {
        let mapped = as_stream(value).into_iter().map(f).collect();
        *value = Tag::List(List(mapped));
    }
}
