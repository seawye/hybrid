//! Structures of chunks: the fixes of the structure starts (`STRUCTURE_FEATURE`, from 1466 in
//! `Level.Structures.Starts`) and of the chunk's structure lists (1920, 2970).

use hybrid_nbt::{Compound, Tag};

use super::{ensure_namespaced, refuse};
use crate::pre120::Fix;
use crate::{compound_mut, get_str, int_or, list, list_mut, number};

/// The `STRUCTURE_FEATURE` fixes of the step `key` on every structure start of the chunk.
pub(super) fn starts(level: &mut Compound, key: i32) -> Fix {
    let Some(structures) = compound_mut(level, "Structures") else {
        return Ok(());
    };
    let Some(starts) = compound_mut(structures, "Starts") else {
        return Ok(());
    };
    for (_, start) in starts.iter_mut() {
        let Tag::Compound(start) = start else {
            continue;
        };
        match key {
            1488_0 => igloo_metadata_removal(start),
            1492_0 => template_renames(start)?,
            // `NewVillageFix`, its structure part.
            1920_0 => {
                if let Some(Tag::String(id)) = start.get_mut("id")
                    && ensure_namespaced(id) == "minecraft:new_village"
                {
                    "minecraft:village".clone_into(id);
                }
            }
            // `StructureReferenceCountFix`.
            2211_0 => {
                if let Some(references) = start.get_mut("references") {
                    let count = if number(references).is_some() {
                        int_or(Some(references), 1)
                    } else {
                        1
                    };
                    *references = Tag::Int(if count > 0 { count } else { 1 });
                }
            }
            2701_0 => feature_pool_elements(start),
            _ => {}
        }
    }
    Ok(())
}

/// `NewVillageFix` (1920), its chunk part: the old villages go, the new ones take their name;
/// both are dropped from the references.
pub(super) fn new_village(level: &mut Compound) {
    let Some(structures) = compound_mut(level, "Structures") else {
        return;
    };
    if let Some(Tag::Compound(starts)) = structures.get("Starts") {
        let starts = starts
            .clone()
            .into_entries()
            .filter(|(name, _)| name != "Village")
            .map(|(name, start)| {
                let name = if name == "New_Village" {
                    "Village".to_owned()
                } else {
                    name
                };
                (name, start)
            });
        let mut new = Compound::new();
        for (name, start) in starts {
            new.insert(name, start);
        }
        structures.insert("Starts", new);
    }
    if let Some(references) = compound_mut(structures, "References") {
        references.remove("New_Village");
        references.remove("Village");
    }
}

/// `IglooMetadataRemovalFix` (1488): a start of igloo pieces only is an igloo without pieces;
/// other starts lose their igloo pieces.
fn igloo_metadata_removal(start: &mut Compound) {
    let is_igloo = |piece: &Tag| {
        piece
            .as_compound()
            .and_then(|p| get_str(p, "id"))
            .is_some_and(|id| id == "Iglu")
    };
    let Some(Tag::List(children)) = start.get_mut("Children") else {
        return;
    };
    if children.0.iter().all(is_igloo) {
        start.insert("id", "Igloo");
        start.remove("Children");
    } else {
        children.0.retain(|piece| !is_igloo(piece));
    }
}

/// `ChunkStructuresTemplateRenameFix` (1492): template names of end city, mansion, igloo and
/// ocean ruin pieces.
fn template_renames(start: &mut Compound) -> Fix {
    let structure = get_str(start, "id").unwrap_or("").to_owned();
    let Some(children) = start.get_mut("Children") else {
        return Ok(());
    };
    let Tag::List(children) = children else {
        return Err(refuse("the Children of a structure start are not a list"));
    };
    let Some((piece, renames)) = template_renames_of(&structure) else {
        return Ok(());
    };
    for child in &mut children.0 {
        let Tag::Compound(child) = child else {
            continue;
        };
        if get_str(child, "id").unwrap_or("") == piece {
            let template = get_str(child, "Template").unwrap_or("");
            let renamed = renames
                .iter()
                .find(|(from, _)| *from == template)
                .map_or(template, |(_, to)| to)
                .to_owned();
            child.insert("Template", renamed);
        }
    }
    Ok(())
}

/// The piece id and template renames of a structure id of 1.13.
#[allow(clippy::type_complexity, reason = "a table")]
fn template_renames_of(
    structure: &str,
) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
    Some(match structure {
        "EndCity" => (
            "ECP",
            &[
                ("second_floor", "second_floor_1"),
                ("third_floor", "third_floor_1"),
                ("third_floor_c", "third_floor_2"),
            ][..],
        ),
        "Mansion" => (
            "WMP",
            &[
                ("carpet_south", "carpet_south_1"),
                ("carpet_west", "carpet_west_1"),
                ("indoors_door", "indoors_door_1"),
                ("indoors_wall", "indoors_wall_1"),
            ][..],
        ),
        "Igloo" => (
            "Iglu",
            &[
                ("minecraft:igloo/igloo_bottom", "minecraft:igloo/bottom"),
                ("minecraft:igloo/igloo_middle", "minecraft:igloo/middle"),
                ("minecraft:igloo/igloo_top", "minecraft:igloo/top"),
            ][..],
        ),
        "Ocean_Ruin" => ("ORP", OCEAN_RUINS),
        _ => return None,
    })
}

/// The ocean ruin templates of 1.13 snapshots.
const OCEAN_RUINS: &[(&str, &str)] = &[
    (
        "minecraft:ruin/big_ruin1_brick",
        "minecraft:underwater_ruin/big_brick_1",
    ),
    (
        "minecraft:ruin/big_ruin2_brick",
        "minecraft:underwater_ruin/big_brick_2",
    ),
    (
        "minecraft:ruin/big_ruin3_brick",
        "minecraft:underwater_ruin/big_brick_3",
    ),
    (
        "minecraft:ruin/big_ruin8_brick",
        "minecraft:underwater_ruin/big_brick_8",
    ),
    (
        "minecraft:ruin/big_ruin1_cracked",
        "minecraft:underwater_ruin/big_cracked_1",
    ),
    (
        "minecraft:ruin/big_ruin2_cracked",
        "minecraft:underwater_ruin/big_cracked_2",
    ),
    (
        "minecraft:ruin/big_ruin3_cracked",
        "minecraft:underwater_ruin/big_cracked_3",
    ),
    (
        "minecraft:ruin/big_ruin8_cracked",
        "minecraft:underwater_ruin/big_cracked_8",
    ),
    (
        "minecraft:ruin/big_ruin1_mossy",
        "minecraft:underwater_ruin/big_mossy_1",
    ),
    (
        "minecraft:ruin/big_ruin2_mossy",
        "minecraft:underwater_ruin/big_mossy_2",
    ),
    (
        "minecraft:ruin/big_ruin3_mossy",
        "minecraft:underwater_ruin/big_mossy_3",
    ),
    (
        "minecraft:ruin/big_ruin8_mossy",
        "minecraft:underwater_ruin/big_mossy_8",
    ),
    (
        "minecraft:ruin/big_ruin_warm4",
        "minecraft:underwater_ruin/big_warm_4",
    ),
    (
        "minecraft:ruin/big_ruin_warm5",
        "minecraft:underwater_ruin/big_warm_5",
    ),
    (
        "minecraft:ruin/big_ruin_warm6",
        "minecraft:underwater_ruin/big_warm_6",
    ),
    (
        "minecraft:ruin/big_ruin_warm7",
        "minecraft:underwater_ruin/big_warm_7",
    ),
    (
        "minecraft:ruin/ruin1_brick",
        "minecraft:underwater_ruin/brick_1",
    ),
    (
        "minecraft:ruin/ruin2_brick",
        "minecraft:underwater_ruin/brick_2",
    ),
    (
        "minecraft:ruin/ruin3_brick",
        "minecraft:underwater_ruin/brick_3",
    ),
    (
        "minecraft:ruin/ruin4_brick",
        "minecraft:underwater_ruin/brick_4",
    ),
    (
        "minecraft:ruin/ruin5_brick",
        "minecraft:underwater_ruin/brick_5",
    ),
    (
        "minecraft:ruin/ruin6_brick",
        "minecraft:underwater_ruin/brick_6",
    ),
    (
        "minecraft:ruin/ruin7_brick",
        "minecraft:underwater_ruin/brick_7",
    ),
    (
        "minecraft:ruin/ruin8_brick",
        "minecraft:underwater_ruin/brick_8",
    ),
    (
        "minecraft:ruin/ruin1_cracked",
        "minecraft:underwater_ruin/cracked_1",
    ),
    (
        "minecraft:ruin/ruin2_cracked",
        "minecraft:underwater_ruin/cracked_2",
    ),
    (
        "minecraft:ruin/ruin3_cracked",
        "minecraft:underwater_ruin/cracked_3",
    ),
    (
        "minecraft:ruin/ruin4_cracked",
        "minecraft:underwater_ruin/cracked_4",
    ),
    (
        "minecraft:ruin/ruin5_cracked",
        "minecraft:underwater_ruin/cracked_5",
    ),
    (
        "minecraft:ruin/ruin6_cracked",
        "minecraft:underwater_ruin/cracked_6",
    ),
    (
        "minecraft:ruin/ruin7_cracked",
        "minecraft:underwater_ruin/cracked_7",
    ),
    (
        "minecraft:ruin/ruin8_cracked",
        "minecraft:underwater_ruin/cracked_8",
    ),
    (
        "minecraft:ruin/ruin1_mossy",
        "minecraft:underwater_ruin/mossy_1",
    ),
    (
        "minecraft:ruin/ruin2_mossy",
        "minecraft:underwater_ruin/mossy_2",
    ),
    (
        "minecraft:ruin/ruin3_mossy",
        "minecraft:underwater_ruin/mossy_3",
    ),
    (
        "minecraft:ruin/ruin4_mossy",
        "minecraft:underwater_ruin/mossy_4",
    ),
    (
        "minecraft:ruin/ruin5_mossy",
        "minecraft:underwater_ruin/mossy_5",
    ),
    (
        "minecraft:ruin/ruin6_mossy",
        "minecraft:underwater_ruin/mossy_6",
    ),
    (
        "minecraft:ruin/ruin7_mossy",
        "minecraft:underwater_ruin/mossy_7",
    ),
    (
        "minecraft:ruin/ruin8_mossy",
        "minecraft:underwater_ruin/mossy_8",
    ),
    (
        "minecraft:ruin/ruin_warm1",
        "minecraft:underwater_ruin/warm_1",
    ),
    (
        "minecraft:ruin/ruin_warm2",
        "minecraft:underwater_ruin/warm_2",
    ),
    (
        "minecraft:ruin/ruin_warm3",
        "minecraft:underwater_ruin/warm_3",
    ),
    (
        "minecraft:ruin/ruin_warm4",
        "minecraft:underwater_ruin/warm_4",
    ),
    (
        "minecraft:ruin/ruin_warm5",
        "minecraft:underwater_ruin/warm_5",
    ),
    (
        "minecraft:ruin/ruin_warm6",
        "minecraft:underwater_ruin/warm_6",
    ),
    (
        "minecraft:ruin/ruin_warm7",
        "minecraft:underwater_ruin/warm_7",
    ),
    (
        "minecraft:ruin/ruin_warm8",
        "minecraft:underwater_ruin/warm_8",
    ),
    (
        "minecraft:ruin/big_brick_1",
        "minecraft:underwater_ruin/big_brick_1",
    ),
    (
        "minecraft:ruin/big_brick_2",
        "minecraft:underwater_ruin/big_brick_2",
    ),
    (
        "minecraft:ruin/big_brick_3",
        "minecraft:underwater_ruin/big_brick_3",
    ),
    (
        "minecraft:ruin/big_brick_8",
        "minecraft:underwater_ruin/big_brick_8",
    ),
    (
        "minecraft:ruin/big_mossy_1",
        "minecraft:underwater_ruin/big_mossy_1",
    ),
    (
        "minecraft:ruin/big_mossy_2",
        "minecraft:underwater_ruin/big_mossy_2",
    ),
    (
        "minecraft:ruin/big_mossy_3",
        "minecraft:underwater_ruin/big_mossy_3",
    ),
    (
        "minecraft:ruin/big_mossy_8",
        "minecraft:underwater_ruin/big_mossy_8",
    ),
    (
        "minecraft:ruin/big_cracked_1",
        "minecraft:underwater_ruin/big_cracked_1",
    ),
    (
        "minecraft:ruin/big_cracked_2",
        "minecraft:underwater_ruin/big_cracked_2",
    ),
    (
        "minecraft:ruin/big_cracked_3",
        "minecraft:underwater_ruin/big_cracked_3",
    ),
    (
        "minecraft:ruin/big_cracked_8",
        "minecraft:underwater_ruin/big_cracked_8",
    ),
    (
        "minecraft:ruin/big_warm_4",
        "minecraft:underwater_ruin/big_warm_4",
    ),
    (
        "minecraft:ruin/big_warm_5",
        "minecraft:underwater_ruin/big_warm_5",
    ),
    (
        "minecraft:ruin/big_warm_6",
        "minecraft:underwater_ruin/big_warm_6",
    ),
    (
        "minecraft:ruin/big_warm_7",
        "minecraft:underwater_ruin/big_warm_7",
    ),
];

/// `SavedDataFeaturePoolElementFix` (2701): the inline features of jigsaw pieces become
/// references to configured features.
fn feature_pool_elements(start: &mut Compound) {
    const PIECE_TYPES: [&str; 5] = [
        "minecraft:jigsaw",
        "minecraft:nvi",
        "minecraft:pcp",
        "minecraft:bastionremnant",
        "minecraft:runtime",
    ];
    for child in list_mut(start, "Children").into_iter().flatten() {
        let Tag::Compound(child) = child else {
            continue;
        };
        if !PIECE_TYPES.contains(&get_str(child, "id").unwrap_or("")) {
            continue;
        }
        let Some(pool) = compound_mut(child, "pool_element") else {
            continue;
        };
        if get_str(pool, "element_type") != Some("minecraft:feature_pool_element") {
            continue;
        }
        if let Some(feature) = pool.get_mut("feature")
            && let Some(replacement) = feature_replacement(feature)
        {
            *feature = Tag::String(replacement.to_owned());
        }
    }
}

/// `SavedDataFeaturePoolElementFix.get(...).asString("")`: the string at a path (`[0]` is the
/// first element of a list).
fn string_at<'a>(value: &'a Tag, path: &[&str]) -> &'a str {
    let mut at = value;
    for &step in path {
        let next = if step == "[0]" {
            match at {
                Tag::List(items) => items.0.first(),
                _ => None,
            }
        } else {
            at.as_compound().and_then(|c| c.get(step))
        };
        let Some(next) = next else {
            return "";
        };
        at = next;
    }
    at.as_str().unwrap_or("")
}

/// `SavedDataFeaturePoolElementFix.getReplacement`.
fn feature_replacement(value: &Tag) -> Option<&'static str> {
    let kind = string_at(value, &["type"]);
    let name = string_at(value, &["name"]);
    let provider = string_at(value, &["config", "state_provider", "type"]);
    let state = string_at(value, &["config", "state_provider", "state", "Name"]);
    let weighted = string_at(
        value,
        &["config", "state_provider", "entries", "[0]", "data", "Name"],
    );
    let foliage = string_at(value, &["config", "foliage_placer", "type"]);
    let leaves = string_at(value, &["config", "leaves_provider", "state", "Name"]);
    let feature = if !kind.is_empty() {
        kind
    } else if name.is_empty() {
        return None;
    } else if name == "minecraft:normal_tree" {
        "minecraft:tree"
    } else {
        name
    };
    match feature {
        "minecraft:random_patch" => match provider {
            "minecraft:simple_state_provider" => match state {
                "minecraft:sweet_berry_bush" => Some("minecraft:patch_berry_bush"),
                "minecraft:cactus" => Some("minecraft:patch_cactus"),
                _ => None,
            },
            "minecraft:weighted_state_provider"
                if weighted == "minecraft:grass" || weighted == "minecraft:fern" =>
            {
                Some("minecraft:patch_taiga_grass")
            }
            _ => None,
        },
        "minecraft:block_pile" => match provider {
            "minecraft:simple_state_provider" | "minecraft:rotated_block_provider" => match state {
                "minecraft:hay_block" => Some("minecraft:pile_hay"),
                "minecraft:melon" => Some("minecraft:pile_melon"),
                "minecraft:snow" => Some("minecraft:pile_snow"),
                _ => None,
            },
            "minecraft:weighted_state_provider" => match weighted {
                "minecraft:packed_ice" | "minecraft:blue_ice" => Some("minecraft:pile_ice"),
                "minecraft:jack_o_lantern" | "minecraft:pumpkin" => Some("minecraft:pile_pumpkin"),
                _ => None,
            },
            _ => None,
        },
        "minecraft:flower" => Some("minecraft:flower_plain"),
        "minecraft:tree" => match foliage {
            "minecraft:acacia_foliage_placer" => Some("minecraft:acacia"),
            "minecraft:blob_foliage_placer" if leaves == "minecraft:oak_leaves" => {
                Some("minecraft:oak")
            }
            "minecraft:pine_foliage_placer" => Some("minecraft:pine"),
            "minecraft:spruce_foliage_placer" => Some("minecraft:spruce"),
            _ => None,
        },
        _ => None,
    }
}

/// A structure of 1.18.1 and the configured structure it became, by the biomes of the chunk
/// where it depends on them.
struct Conversion {
    biomes: &'static [(&'static [&'static str], &'static str)],
    fallback: &'static str,
}

/// `StructuresBecomeConfiguredFix.CONVERSION_MAP`.
fn conversion(key: &str) -> Option<Conversion> {
    let trivial = |fallback| Conversion {
        biomes: &[],
        fallback,
    };
    Some(match key {
        "mineshaft" => Conversion {
            biomes: &[(
                &[
                    "minecraft:badlands",
                    "minecraft:eroded_badlands",
                    "minecraft:wooded_badlands",
                ],
                "minecraft:mineshaft_mesa",
            )],
            fallback: "minecraft:mineshaft",
        },
        "shipwreck" => Conversion {
            biomes: &[(
                &["minecraft:beach", "minecraft:snowy_beach"],
                "minecraft:shipwreck_beached",
            )],
            fallback: "minecraft:shipwreck",
        },
        "ocean_ruin" => Conversion {
            biomes: &[(
                &[
                    "minecraft:warm_ocean",
                    "minecraft:lukewarm_ocean",
                    "minecraft:deep_lukewarm_ocean",
                ],
                "minecraft:ocean_ruin_warm",
            )],
            fallback: "minecraft:ocean_ruin_cold",
        },
        "village" => Conversion {
            biomes: &[
                (&["minecraft:desert"], "minecraft:village_desert"),
                (&["minecraft:savanna"], "minecraft:village_savanna"),
                (&["minecraft:snowy_plains"], "minecraft:village_snowy"),
                (&["minecraft:taiga"], "minecraft:village_taiga"),
            ],
            fallback: "minecraft:village_plains",
        },
        "ruined_portal" => Conversion {
            biomes: RUINED_PORTALS,
            fallback: "minecraft:ruined_portal",
        },
        "pillager_outpost" => trivial("minecraft:pillager_outpost"),
        "mansion" => trivial("minecraft:mansion"),
        "jungle_pyramid" => trivial("minecraft:jungle_pyramid"),
        "desert_pyramid" => trivial("minecraft:desert_pyramid"),
        "igloo" => trivial("minecraft:igloo"),
        "swamp_hut" => trivial("minecraft:swamp_hut"),
        "stronghold" => trivial("minecraft:stronghold"),
        "monument" => trivial("minecraft:monument"),
        "fortress" => trivial("minecraft:fortress"),
        "endcity" => trivial("minecraft:end_city"),
        "buried_treasure" => trivial("minecraft:buried_treasure"),
        "nether_fossil" => trivial("minecraft:nether_fossil"),
        "bastion_remnant" => trivial("minecraft:bastion_remnant"),
        _ => return None,
    })
}

/// The ruined portal variants by biome.
const RUINED_PORTALS: &[(&[&str], &str)] = &[
    (&["minecraft:desert"], "minecraft:ruined_portal_desert"),
    (
        &[
            "minecraft:badlands",
            "minecraft:eroded_badlands",
            "minecraft:wooded_badlands",
            "minecraft:windswept_hills",
            "minecraft:windswept_forest",
            "minecraft:windswept_gravelly_hills",
            "minecraft:savanna_plateau",
            "minecraft:windswept_savanna",
            "minecraft:stony_shore",
            "minecraft:meadow",
            "minecraft:frozen_peaks",
            "minecraft:jagged_peaks",
            "minecraft:stony_peaks",
            "minecraft:snowy_slopes",
        ],
        "minecraft:ruined_portal_mountain",
    ),
    (
        &[
            "minecraft:bamboo_jungle",
            "minecraft:jungle",
            "minecraft:sparse_jungle",
        ],
        "minecraft:ruined_portal_jungle",
    ),
    (
        &[
            "minecraft:deep_frozen_ocean",
            "minecraft:deep_cold_ocean",
            "minecraft:deep_ocean",
            "minecraft:deep_lukewarm_ocean",
            "minecraft:frozen_ocean",
            "minecraft:ocean",
            "minecraft:cold_ocean",
            "minecraft:lukewarm_ocean",
            "minecraft:warm_ocean",
        ],
        "minecraft:ruined_portal_ocean",
    ),
];

/// `StructuresBecomeConfiguredFix.findUpdatedStructureType`: the configured structure of a
/// start or reference key, guessed from the biome palettes where it depends on biomes (the
/// variant with the most palette entries wins; on a tie the first one found). Vanilla drops
/// keys it does not know with a warning; they are not Vanilla data and refused.
fn configured_key(key: &str, biomes: &[&str]) -> Result<String, crate::pre120::Refusal> {
    let Some(conversion) = conversion(&key.to_lowercase()) else {
        return Err(refuse(format!(
            "the chunk has the structure {key:?}, which Vanilla does not know"
        )));
    };
    let mut matches: Vec<(&str, i32)> = Vec::new();
    for biome in biomes {
        let mapped = conversion
            .biomes
            .iter()
            .find(|(of, _)| of.contains(biome))
            .map(|(_, to)| *to);
        if let Some(mapped) = mapped {
            match matches.iter_mut().find(|(m, _)| *m == mapped) {
                Some((_, count)) => *count += 1,
                None => matches.push((mapped, 1)),
            }
        }
    }
    let mut best: Option<(&str, i32)> = None;
    for (mapped, count) in matches {
        if best.is_none_or(|(_, top)| count > top) {
            best = Some((mapped, count));
        }
    }
    Ok(best.map_or(conversion.fallback, |(m, _)| m).to_owned())
}

/// `StructuresBecomeConfiguredFix` (2970): starts and references keyed by configured
/// structures; invalid starts and empty references dropped.
pub(super) fn become_configured(root: &mut Compound) -> Fix {
    let biomes: Vec<String> = list(root, "sections")
        .iter()
        .filter_map(Tag::as_compound)
        .filter_map(|s| s.get("biomes").and_then(Tag::as_compound))
        .flat_map(|b| list(b, "palette"))
        .map(|biome| biome.as_str().unwrap_or("").to_owned())
        .collect();
    let biomes: Vec<&str> = biomes.iter().map(String::as_str).collect();
    let Some(structures) = compound_mut(root, "structures") else {
        return Ok(());
    };
    if let Some(starts) = structures.remove("starts") {
        let Tag::Compound(starts) = starts else {
            return Err(refuse("the chunk's structure starts are not a compound"));
        };
        let mut new = Compound::new();
        for (key, start) in starts.into_entries() {
            let Tag::Compound(mut start) = start else {
                continue;
            };
            if get_str(&start, "id").unwrap_or("INVALID") == "INVALID" {
                continue;
            }
            let key = configured_key(&key, &biomes)?;
            if new.get(&key).is_none() {
                start.insert("id", key.as_str());
                new.insert(key, start);
            }
        }
        structures.insert("starts", new);
    }
    if let Some(references) = structures.remove("References") {
        let Tag::Compound(references) = references else {
            return Err(refuse(
                "the chunk's structure references are not a compound",
            ));
        };
        let mut new = Compound::new();
        for (key, positions) in references.into_entries() {
            let Tag::LongArray(positions) = positions else {
                return Err(refuse(format!(
                    "the chunk's references of {key:?} are not a long array"
                )));
            };
            if positions.is_empty() {
                continue;
            }
            let key = configured_key(&key, &biomes)?;
            match new.get_mut(&key) {
                Some(Tag::LongArray(old)) => old.extend(positions),
                _ => new.insert(key, positions),
            }
        }
        structures.insert("References", new);
    }
    Ok(())
}
