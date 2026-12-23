//! The data of synchronised registry entries in the step's older format: entries of data packs
//! and plugins and built-in entries a data pack overrides come with their data (the rest by
//! name), and a client fails the whole configuration on one field it cannot read (an
//! environment attribute it does not know, a list modifier, a renamed field).
//!
//! Each step rewrites what changed in it: environment attributes the older version lacks are
//! left out, values move to their older fields. Where the older format needs data the newer
//! one no longer has, the entry is [unreadable](to_old) and the caller sends it by name (the
//! older version's built-in data) or leaves it out (its ids fall back to a stand-in).

use hybrid_nbt::{Compound, List, Tag};

use crate::step::{V1_21_4, V1_21_5, V26_1};
use crate::table::Tables;

/// 1.21.11: environment attributes replace the biome effects and dimension type flags.
const V1_21_11: i32 = 774;
/// 26.3: mob spawns and creature probability become attributes, list modifiers, trim palettes,
/// bed rules that destroy the bed.
const V26_3: i32 = 777;

/// Registries whose entries changed in a way the older format cannot hold (fields it requires
/// that the newer one dropped), with the protocols of those changes.
const UNREADABLE: &[(&str, &[i32])] = &[
    // Trim materials lost their ingredient, patterns their template item.
    ("minecraft:trim_material", &[V1_21_5]),
    ("minecraft:trim_pattern", &[V1_21_5]),
];

/// Overworld defaults of the biome colours an older client requires (`fog_color`, `sky_color`,
/// `water_fog_color`, `water_color`).
const FOG: i32 = 0xC0_D8FF;
const SKY: i32 = 0x78_A7FF;
const WATER_FOG: i32 = 0x05_0533;
const WATER: i32 = 0x3F_76E4;

/// Rewrites the data of an entry of `registry` from the step's newer format to its older one;
/// `false` if the older version cannot read it in any form. Enchantments change in nearly every
/// version (effect and predicate types the older one lacks) and are never forwarded.
pub(crate) fn to_old(t: &Tables, registry: &str, data: &mut Tag) -> bool {
    let crosses = |v: i32| t.protocol < v && v <= t.next_protocol;
    if registry == "minecraft:enchantment"
        || UNREADABLE
            .iter()
            .any(|(r, vs)| *r == registry && vs.iter().copied().any(crosses))
    {
        return false;
    }
    let Tag::Compound(c) = data else {
        return true;
    };
    match registry {
        "minecraft:worldgen/biome" => {
            attributes(t, c, crosses(V26_3));
            if crosses(V1_21_11) {
                biome_effects(c);
            }
            if crosses(V1_21_4) {
                single_music(c);
            }
        }
        "minecraft:dimension_type" => {
            attributes(t, c, crosses(V26_3));
            if crosses(V1_21_11) {
                dimension_fields(c);
            }
        }
        "minecraft:timeline" => {
            if let Some(Tag::Compound(tracks)) = c.get_mut("tracks") {
                retain_known(t, tracks);
            }
        }
        "minecraft:trim_material" if crosses(V26_3) => {
            // `palette_id` `minecraft:trim/diamond` was `asset_name` `diamond`.
            let palette = c.remove("palette_id");
            let name = palette.as_ref().and_then(Tag::as_str).unwrap_or_default();
            let name = name.rsplit(':').next().unwrap_or(name);
            let name = name.strip_prefix("trim/").unwrap_or(name);
            c.insert("asset_name", name);
        }
        "minecraft:wolf_variant" if crosses(V1_21_5) => wolf_textures(c),
        "minecraft:wolf_sound_variant" if crosses(V26_1) => {
            // The adult sounds were the only ones; the step sound is new.
            if let Some(Tag::Compound(adult)) = c.remove("adult_sounds") {
                for (k, v) in adult.into_entries().filter(|(k, _)| k != "step_sound") {
                    c.insert(k, v);
                }
            }
            c.remove("baby_sounds");
        }
        _ => {}
    }
    true
}

/// The environment attributes of a biome or dimension type the older version knows; before
/// 26.3 (`modifiers`) without the list modifiers it lacks, and the bed rule with `explodes`.
fn attributes(t: &Tables, c: &mut Compound, modifiers: bool) {
    let Some(Tag::Compound(attrs)) = c.get_mut("attributes") else {
        return;
    };
    retain_known(t, attrs);
    if !modifiers {
        return;
    }
    for (name, value) in attrs.iter_mut() {
        if let Tag::Compound(v) = value
            && matches!(
                v.get("modifier").and_then(Tag::as_str),
                Some("append" | "overlay")
            )
            && let Some(argument) = v.remove("argument")
        {
            // Appended to or laid over the dimension's value: the biome's own is the closest.
            *value = argument;
        } else if name == "minecraft:gameplay/bed_rule"
            && let Tag::Compound(rule) = value
        {
            rule.remove("destroy_on_leave");
            if rule.remove("destroy_on_use").and_then(|t| t.as_bool()) == Some(true) {
                rule.insert("explodes", true);
            }
        }
    }
}

/// Keeps the entries named by an environment attribute of the older version (all of them in
/// the steps before 1.21.11, which have none: their data is rewritten as a whole).
fn retain_known(t: &Tables, map: &mut Compound) {
    if t.old_environment_attributes.is_empty() {
        return;
    }
    let kept = std::mem::take(map)
        .into_entries()
        .filter(|(k, _)| t.old_environment_attributes.contains(&k.as_str()))
        .collect();
    *map = Compound::from_unique(kept);
}

/// The value of an environment attribute: the plain value or the argument of an override.
fn attribute<'a>(attrs: &'a Compound, name: &str) -> Option<&'a Tag> {
    let value = attrs.get(name)?;
    match value {
        Tag::Compound(c) if c.get("modifier").is_some() => {
            (c.get("modifier").and_then(Tag::as_str) == Some("override"))
                .then(|| c.get("argument"))
                .flatten()
        }
        _ => Some(value),
    }
}

/// An RGB colour as an int: an int, or a string `#RRGGBB` / `#AARRGGBB`.
fn color(tag: &Tag) -> Option<i32> {
    let rgb = match tag {
        Tag::String(s) => {
            let hex = s.strip_prefix('#')?;
            u32::from_str_radix(hex, 16).ok()?
        }
        _ => u32::from_ne_bytes(i32::try_from(tag.as_i64()?).ok()?.to_ne_bytes()),
    };
    i32::try_from(rgb & 0xFF_FFFF).ok()
}

/// 1.21.10 ← 1.21.11: the biome's attributes and effects as the effects of before.
fn biome_effects(c: &mut Compound) {
    let attrs = match c.remove("attributes") {
        Some(Tag::Compound(a)) => a,
        _ => Compound::new(),
    };
    let effects = match c.remove("effects") {
        Some(Tag::Compound(e)) => e,
        _ => Compound::new(),
    };
    let mut out = Compound::new();
    let colors = [
        ("fog_color", "minecraft:visual/fog_color", FOG),
        ("sky_color", "minecraft:visual/sky_color", SKY),
        (
            "water_fog_color",
            "minecraft:visual/water_fog_color",
            WATER_FOG,
        ),
    ];
    for (key, name, default) in colors {
        let v = attribute(&attrs, name).and_then(color).unwrap_or(default);
        out.insert(key, v);
    }
    let water = effects.get("water_color").and_then(color).unwrap_or(WATER);
    out.insert("water_color", water);
    for key in ["foliage_color", "dry_foliage_color", "grass_color"] {
        if let Some(v) = effects.get(key).and_then(color) {
            out.insert(key, v);
        }
    }
    if let Some(m) = effects.get("grass_color_modifier") {
        out.insert("grass_color_modifier", m.clone());
    }
    if let Some(Tag::List(particles)) = attribute(&attrs, "minecraft:visual/ambient_particles")
        && let Some(Tag::Compound(p)) = particles.0.first()
        && let (Some(options), Some(probability)) = (p.get("particle"), p.get("probability"))
    {
        let particle = Compound::new()
            .with("options", options.clone())
            .with("probability", probability.clone());
        out.insert("particle", particle);
    }
    if let Some(Tag::Compound(sounds)) = attribute(&attrs, "minecraft:audio/ambient_sounds") {
        ambient_sounds(sounds, &mut out);
    }
    if let Some(Tag::Compound(music)) = attribute(&attrs, "minecraft:audio/background_music")
        && let Some(Tag::Compound(default)) = music.get("default")
    {
        let mut data = default.clone();
        if data.get("replace_current_music").is_none() {
            data.insert("replace_current_music", false);
        }
        let entry = Compound::new().with("data", data).with("weight", 1);
        out.insert("music", Tag::List(List(vec![Tag::Compound(entry)])));
    }
    if let Some(v) = attribute(&attrs, "minecraft:audio/music_volume") {
        out.insert("music_volume", v.clone());
    }
    c.insert("effects", out);
}

/// The ambient sounds attribute as `ambient_sound`, `mood_sound` and `additions_sound` (the
/// first addition), with the fields the older codecs require.
fn ambient_sounds(sounds: &Compound, out: &mut Compound) {
    if let Some(l) = sounds.get("loop") {
        out.insert("ambient_sound", l.clone());
    }
    if let Some(Tag::Compound(mood)) = sounds.get("mood")
        && mood.get("sound").is_some()
    {
        let mut mood = mood.clone();
        for (key, default) in [
            ("tick_delay", Tag::Int(6000)),
            ("block_search_extent", Tag::Int(8)),
            ("offset", Tag::Double(2.0)),
        ] {
            if mood.get(key).is_none() {
                mood.insert(key, default);
            }
        }
        out.insert("mood_sound", mood);
    }
    let addition = match sounds.get("additions") {
        Some(Tag::List(l)) => l.0.first(),
        other => other,
    };
    if let Some(Tag::Compound(a)) = addition
        && a.get("sound").is_some()
        && a.get("tick_chance").is_some()
    {
        out.insert("additions_sound", a.clone());
    }
}

/// 1.21.3 ← 1.21.4: one music track instead of a weighted list.
fn single_music(c: &mut Compound) {
    let Some(Tag::Compound(effects)) = c.get_mut("effects") else {
        return;
    };
    effects.remove("music_volume");
    let first = match effects.remove("music") {
        Some(Tag::List(l)) => l.0.into_iter().next(),
        _ => None,
    };
    if let Some(Tag::Compound(mut entry)) = first
        && let Some(data) = entry.remove("data")
    {
        effects.insert("music", data);
    }
}

/// 1.21.10 ← 1.21.11: the dimension type's attributes and sky as the flags of before.
fn dimension_fields(c: &mut Compound) {
    let attrs = match c.remove("attributes") {
        Some(Tag::Compound(a)) => a,
        _ => Compound::new(),
    };
    let flag = |name: &str, default: bool| {
        attribute(&attrs, name)
            .and_then(Tag::as_bool)
            .unwrap_or(default)
    };
    c.insert(
        "ultrawarm",
        flag("minecraft:gameplay/water_evaporates", false),
    );
    c.insert(
        "natural",
        flag("minecraft:gameplay/nether_portal_spawns_piglin", false),
    );
    c.insert(
        "piglin_safe",
        !flag("minecraft:gameplay/piglins_zombify", true),
    );
    c.insert(
        "respawn_anchor_works",
        flag("minecraft:gameplay/respawn_anchor_works", false),
    );
    c.insert("has_raids", flag("minecraft:gameplay/can_start_raid", true));
    let bed_works = match attribute(&attrs, "minecraft:gameplay/bed_rule") {
        Some(Tag::Compound(rule)) => rule.get("can_sleep").and_then(Tag::as_str) != Some("never"),
        _ => true,
    };
    c.insert("bed_works", bed_works);
    if let Some(h) = attribute(&attrs, "minecraft:visual/cloud_height").and_then(Tag::as_f64) {
        #[allow(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "a block height; `as` saturates"
        )]
        c.insert("cloud_height", h.floor() as i32);
    }
    let skybox = c.remove("skybox");
    let cardinal = c.remove("cardinal_light");
    let effects = if skybox.as_ref().and_then(Tag::as_str) == Some("end") {
        "minecraft:the_end"
    } else if cardinal.as_ref().and_then(Tag::as_str) == Some("nether") {
        "minecraft:the_nether"
    } else {
        "minecraft:overworld"
    };
    c.insert("effects", effects);
    // The fixed time of the Nether and the End (their timelines hold no other).
    if c.remove("has_fixed_time").and_then(|t| t.as_bool()) == Some(true) {
        let time = if effects == "minecraft:the_end" {
            6000
        } else {
            18000
        };
        c.insert("fixed_time", Tag::Long(time));
    }
    for key in ["timelines", "default_clock", "has_ender_dragon_fight"] {
        c.remove(key);
    }
}

/// 1.21.4 ← 1.21.5: the wolf textures as fields; the spawn biomes (now conditions) empty.
fn wolf_textures(c: &mut Compound) {
    if let Some(Tag::Compound(assets)) = c.remove("assets") {
        for (key, old) in [
            ("wild", "wild_texture"),
            ("tame", "tame_texture"),
            ("angry", "angry_texture"),
        ] {
            if let Some(v) = assets.get(key) {
                c.insert(old, v.clone());
            }
        }
    }
    c.remove("baby_assets");
    c.remove("spawn_conditions");
    c.insert("biomes", Tag::List(List(Vec::new())));
}
