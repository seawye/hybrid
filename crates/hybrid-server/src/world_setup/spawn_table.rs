//! The mob spawn settings of every biome and structure, read from the data packs.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates like Java's primitive conversions"
)]

use hybrid_data::names;
use hybrid_datapack::LoadedPacks;

/// A `SpawnerData` (`type`, `weight`, `count`) of biome or structure spawns.
fn spawn_entry(e: &serde_json::Value) -> Option<hybrid_game::mob::SpawnEntry> {
    let type_id = e
        .get("type")
        .and_then(serde_json::Value::as_str)
        .and_then(hybrid_data::entity::EntityTypeId::by_name)?;
    let int = |v: Option<&serde_json::Value>| {
        v.and_then(serde_json::Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
    };
    let weight = int(e.get("weight")).unwrap_or(1);
    // `IntProviders.CODEC`: a plain number or `constant` is a `ConstantInt`.
    let (min, max, constant) = match e.get("count") {
        Some(serde_json::Value::Object(o))
            if o.get("type").and_then(serde_json::Value::as_str)
                == Some(names::context_int_provider_type::CONSTANT) =>
        {
            let n = int(o.get("value")).unwrap_or(1);
            (n, n, true)
        }
        Some(serde_json::Value::Object(o)) => (
            int(o.get("min_inclusive")).unwrap_or(1),
            int(o.get("max_inclusive")).unwrap_or(1),
            false,
        ),
        other => {
            let n = int(other).unwrap_or(1);
            (n, n, true)
        }
    };
    Some(hybrid_game::mob::SpawnEntry {
        type_id,
        weight,
        min,
        max,
        constant,
    })
}

/// An attribute value, directly or as the `argument` of a modifier.
fn attribute<'a>(attrs: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    let v = attrs.get(key)?;
    Some(v.get("argument").unwrap_or(v))
}

/// The spawn settings of every biome from the data packs: `gameplay/natural_mob_spawns`,
/// `gameplay/creature_world_gen_spawn_probability` and the farm animal climate tags. `None`
/// without data packs.
pub fn spawn_table(packs: Option<&LoadedPacks>) -> Option<hybrid_game::mob::SpawnTable> {
    use hybrid_game::mob::{BiomeSpawns, Category, FarmClimate, SpawnTable};
    let packs = packs?;
    let registry = packs.registry(names::registry::WORLDGEN_BIOME)?;
    let tag = |name: &str| {
        packs
            .tag_ids(names::registry::WORLDGEN_BIOME, name)
            .unwrap_or_default()
    };
    // The tags of every biome, by protocol id.
    let mut biome_tags: Vec<Vec<Box<str>>> = vec![Vec::new(); registry.entries().len()];
    if let Some(all) = packs.tags(names::registry::WORLDGEN_BIOME) {
        for name in all.keys() {
            for id in tag(name) {
                if let Some(list) = usize::try_from(id).ok().and_then(|i| biome_tags.get_mut(i)) {
                    list.push(name.as_str().into());
                }
            }
        }
    }
    for list in &mut biome_tags {
        list.sort();
        list.dedup();
    }
    let warm = tag(hybrid_data::tags::biome::SPAWNS_WARM_VARIANT_FARM_ANIMALS.name());
    let cold = tag(hybrid_data::tags::biome::SPAWNS_COLD_VARIANT_FARM_ANIMALS.name());
    let mut biomes = Vec::with_capacity(registry.entries().len());
    for (index, entry) in registry.entries().iter().enumerate() {
        let id = u32::try_from(index).unwrap_or(u32::MAX);
        let json: serde_json::Value = serde_json::from_str(entry.json.get()).unwrap_or_default();
        let attrs = json.get("attributes").cloned().unwrap_or_default();
        let mut b = BiomeSpawns {
            name: entry.id.as_str().into(),
            tags: biome_tags.get(index).cloned().unwrap_or_default(),
            temperature: json
                .get("temperature")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.5) as f32,
            creature_probability: 0.1,
            patrol_spawn: attribute(
                &attrs,
                names::environment_attribute::GAMEPLAY_CAN_PILLAGER_PATROL_SPAWN,
            )
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true),
            snow_golem_melts: attribute(
                &attrs,
                names::environment_attribute::GAMEPLAY_SNOW_GOLEM_MELTS,
            )
            .and_then(serde_json::Value::as_bool),
            increased_fire_burnout: attribute(
                &attrs,
                names::environment_attribute::GAMEPLAY_INCREASED_FIRE_BURNOUT,
            )
            .and_then(serde_json::Value::as_bool),
            piglins_zombify: attribute(
                &attrs,
                names::environment_attribute::GAMEPLAY_PIGLINS_ZOMBIFY,
            )
            .and_then(serde_json::Value::as_bool),
            climate: if warm.contains(&id) {
                FarmClimate::Warm
            } else if cold.contains(&id) {
                FarmClimate::Cold
            } else {
                FarmClimate::Temperate
            },
            ..BiomeSpawns::default()
        };
        if let Some(p) = attribute(
            &attrs,
            names::environment_attribute::GAMEPLAY_CREATURE_WORLD_GEN_SPAWN_PROBABILITY,
        )
        .and_then(serde_json::Value::as_f64)
        {
            {
                b.creature_probability = p as f32;
            }
        }
        if let Some(costs) = attribute(
            &attrs,
            names::environment_attribute::GAMEPLAY_NATURAL_MOB_SPAWNS,
        )
        .and_then(|s| s.get("spawn_costs"))
        .and_then(serde_json::Value::as_object)
        {
            for (name, cost) in costs {
                let Some(type_id) = hybrid_data::entity::EntityTypeId::by_name(name) else {
                    continue;
                };
                let num = |k: &str| cost.get(k).and_then(serde_json::Value::as_f64);
                if let (Some(charge), Some(budget)) = (num("charge"), num("energy_budget")) {
                    b.spawn_costs.push((type_id, charge, budget));
                }
            }
        }
        if let Some(by) = attribute(
            &attrs,
            names::environment_attribute::GAMEPLAY_NATURAL_MOB_SPAWNS,
        )
        .and_then(|s| s.get("spawns_by_category"))
        .and_then(serde_json::Value::as_object)
        {
            for (category, list) in by {
                let Some(c) = Category::by_name(category) else {
                    continue;
                };
                let Some(list) = list.as_array() else {
                    continue;
                };
                let slot = &mut b.by_category[c as usize];
                slot.extend(list.iter().filter_map(spawn_entry));
            }
        }
        biomes.push(b);
    }
    let mut structures = hybrid_base::hash::FxHashMap::default();
    if let Some(registry) = packs.registry(names::registry::WORLDGEN_STRUCTURE) {
        for entry in registry.entries() {
            let json: serde_json::Value =
                serde_json::from_str(entry.json.get()).unwrap_or_default();
            let Some(overrides) = json
                .get("spawn_overrides")
                .and_then(serde_json::Value::as_object)
            else {
                continue;
            };
            let mut by_category: [Option<hybrid_game::mob::StructureOverride>; 7] =
                Default::default();
            for (category, o) in overrides {
                let Some(c) = Category::by_name(category) else {
                    continue;
                };
                let piece =
                    o.get("bounding_box").and_then(serde_json::Value::as_str) == Some("piece");
                let spawns = o
                    .get("spawns")
                    .and_then(serde_json::Value::as_array)
                    .map(|l| l.iter().filter_map(spawn_entry).collect())
                    .unwrap_or_default();
                by_category[c as usize] =
                    Some(hybrid_game::mob::StructureOverride { piece, spawns });
            }
            structures.insert(entry.id.as_str().into(), by_category);
        }
    }
    Some(SpawnTable::new(biomes, structures))
}
