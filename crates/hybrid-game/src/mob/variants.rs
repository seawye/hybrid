//! The mob variant registries ([`hybrid_gamedata::variants`]) and their spawn conditions at
//! a spawn.

pub use hybrid_gamedata::variants::*;

use hybrid_base::random::RandomSource;

use crate::mob::fam::SpawnContext;

/// Whether a condition holds at a spawn.
pub fn holds(c: &Condition, ctx: &SpawnContext<'_>) -> bool {
    match c {
        Condition::Biome { ids, tags } => ctx
            .biome
            .is_some_and(|b| ids.contains(&b.name) || tags.iter().any(|t| b.is_named(t))),
        Condition::Structure(ids) => {
            if let Some(site) = ctx.site {
                return site.in_structure(|name| ids.iter().any(|i| **i == *name));
            }
            let Some(level) = ctx.level else {
                return false;
            };
            let mut index = crate::mob::structures::StructureIndex::default();
            let mut found = false;
            index.structures_at_of(
                level,
                ctx.pos,
                None,
                |name| ids.iter().any(|i| **i == *name),
                |_, in_piece, _| found |= in_piece,
            );
            found
        }
        Condition::MoonBrightness { min, max } => {
            // A region's `environmentAttributes()` have no timelines: always a full moon.
            let brightness = match (ctx.site, ctx.level) {
                (Some(_), _) => 1.0,
                (None, Some(level)) => f64::from(level.settings.moon_brightness),
                (None, None) => return false,
            };
            *min <= brightness && brightness <= *max
        }
    }
}

/// [`Variants::pick`] of the installed game data (`None` without data packs).
pub fn pick(
    data: Option<&hybrid_gamedata::GameData>,
    v: Variant,
    ctx: &SpawnContext<'_>,
    random: &mut impl RandomSource,
) -> Option<i32> {
    data?.variants.pick(v, |c| holds(c, ctx), random)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::mob::fam::SpawnReason;
    use crate::mob::spawn::BiomeSpawns;
    use crate::rules::Difficulty;
    use hybrid_base::random::LegacyRandom;
    use serde_json::Value;

    fn vanilla_pack() -> PathBuf {
        let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
            PathBuf::from,
        );
        let jar = std::env::var_os("HYBRID_SERVER_JAR").map(PathBuf::from);
        hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
            .expect("Vanilla data pack (set HYBRID_SERVER_JAR for an offline copy)")
    }

    fn compile(packs: &[&std::path::Path]) -> (Variants, Vec<String>) {
        let packs = hybrid_datapack::load(packs).expect("load data packs");
        let entries = |registry: &str| -> Vec<(String, Value)> {
            packs
                .registry(registry)
                .map(|r| {
                    r.entries()
                        .iter()
                        .map(|e| (e.id.clone(), serde_json::from_str(e.json.get()).unwrap()))
                        .collect()
                })
                .unwrap_or_default()
        };
        let wolves = entries("minecraft:wolf_variant")
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let structure_tag = |tag: &str| {
            packs
                .tags("minecraft:worldgen/structure")
                .and_then(|t| t.get(tag))
                .cloned()
                .unwrap_or_default()
        };
        (Variants::load(&entries, &structure_tag), wolves)
    }

    fn biome(name: &str, tags: &[&str]) -> BiomeSpawns {
        BiomeSpawns {
            name: name.into(),
            tags: tags.iter().map(|t| (*t).into()).collect(),
            ..Default::default()
        }
    }

    fn pick_in(v: &Variants, kind: Variant, b: Option<&BiomeSpawns>) -> Option<i32> {
        let mut ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Natural);
        ctx.biome = b;
        v.pick(kind, |c| holds(c, &ctx), &mut LegacyRandom::new(7))
    }

    fn id(names: &[String], name: &str) -> Option<i32> {
        names
            .iter()
            .position(|n| n == name)
            .and_then(|i| i32::try_from(i).ok())
    }

    #[test]
    fn vanilla_spawn_conditions() {
        let pack = vanilla_pack();
        let (v, wolves) = compile(&[pack.as_path()]);
        let forest = biome("minecraft:forest", &[]);
        assert_eq!(
            pick_in(&v, Variant::Wolf, Some(&forest)),
            id(&wolves, "minecraft:woods")
        );
        let savanna = biome("minecraft:savanna", &["minecraft:is_savanna"]);
        assert_eq!(
            pick_in(&v, Variant::Wolf, Some(&savanna)),
            id(&wolves, "minecraft:spotted")
        );
        assert_eq!(
            pick_in(&v, Variant::Wolf, None),
            id(&wolves, "minecraft:pale")
        );
        // Frogs: cold, temperate, warm.
        let swamp = biome("minecraft:swamp", &["minecraft:spawns_warm_variant_frogs"]);
        assert_eq!(pick_in(&v, Variant::Frog, Some(&swamp)), Some(2));
        assert_eq!(pick_in(&v, Variant::Frog, None), Some(1));
        // Cats without a structure or a full moon: any but all_black.
        for seed in 0..50 {
            let ctx = SpawnContext::simple(Difficulty::Normal, SpawnReason::Natural);
            let c = v.pick(
                Variant::Cat,
                |c| holds(c, &ctx),
                &mut LegacyRandom::new(seed),
            );
            assert!(c.is_some_and(|c| (1..=10).contains(&c)), "{c:?}");
        }
        // Sound variants: big wolves step like classic ones.
        let big = 1;
        assert_eq!(
            v.sound(SoundVariant::Wolf, big, false, "step"),
            Some("minecraft:entity.wolf.step")
        );
        assert_eq!(
            v.sound(SoundVariant::Wolf, big, false, "growl"),
            Some("minecraft:entity.wolf_big.growl")
        );
        assert_eq!(v.sound_count(SoundVariant::Pig), Some(3));
    }

    #[test]
    fn data_pack_changes_take_effect() {
        let pack = vanilla_pack();
        let custom = std::env::temp_dir().join(format!("hybrid-variants-{}", std::process::id()));
        let dir = custom.join("data/minecraft/wolf_variant");
        hybrid_platform::fs::create_dir_all(&dir).unwrap();
        hybrid_platform::fs::write(
            dir.join("black.json"),
            r#"{"assets":{"angry":"a","tame":"t","wild":"w"},"baby_assets":{"angry":"a","tame":"t","wild":"w"},
               "spawn_conditions":[{"condition":{"type":"minecraft:biome","biomes":["minecraft:plains"]},"priority":5}]}"#,
        )
        .unwrap();
        let sounds = custom.join("data/minecraft/pig_sound_variant");
        hybrid_platform::fs::create_dir_all(&sounds).unwrap();
        hybrid_platform::fs::write(
            sounds.join("zz_custom.json"),
            r#"{"adult_sounds":{"ambient_sound":"minecraft:entity.cat.ambient","death_sound":"d","eat_sound":"e","hurt_sound":"h","step_sound":{"sound_id":"minecraft:block.stone.step"}},
               "baby_sounds":{"ambient_sound":"a","death_sound":"d","eat_sound":"e","hurt_sound":"h","step_sound":"s"}}"#,
        )
        .unwrap();
        let (v, wolves) = compile(&[pack.as_path(), custom.as_path()]);
        hybrid_platform::fs::remove_dir_all(&custom).ok();
        let plains = biome("minecraft:plains", &[]);
        assert_eq!(
            pick_in(&v, Variant::Wolf, Some(&plains)),
            id(&wolves, "minecraft:black")
        );
        let forest = biome("minecraft:forest", &[]);
        assert_eq!(
            pick_in(&v, Variant::Wolf, Some(&forest)),
            id(&wolves, "minecraft:woods")
        );
        // The new pig sound variant is drawn and plays its own events.
        assert_eq!(v.sound_count(SoundVariant::Pig), Some(4));
        assert_eq!(
            v.sound(SoundVariant::Pig, 3, false, "ambient"),
            Some("minecraft:entity.cat.ambient")
        );
        assert_eq!(
            v.sound(SoundVariant::Pig, 3, false, "step"),
            Some("minecraft:block.stone.step")
        );
    }
}
