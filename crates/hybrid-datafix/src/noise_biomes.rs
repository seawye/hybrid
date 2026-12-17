//! `MoveNoiseBiomesFix` (26.4, data version 5116): biomes are kept per block since 26.4. The 4³
//! biomes of older chunks become their noise biomes (`noise_biomes`), `Status` becomes
//! `status` and `below_zero_retrogen` becomes `retrogen`; a chunk that had biomes is set back
//! to `noise_biomes` with the `biomes` step to run again (`retrogen.statuses_to_rerun`), which
//! zooms its noise biomes to blocks.

use hybrid_nbt::{Compound, List, Tag};

use super::{get_str, list_mut, ns};

/// Statuses whose chunks have no biomes yet.
const WITHOUT_BIOMES: [&str; 4] = [
    "minecraft:empty",
    "minecraft:structure_starts",
    "minecraft:structure_references",
    "minecraft:noise_biomes",
];

/// Every status of 26.4, in order.
const ALL: [&str; 11] = [
    "minecraft:empty",
    "minecraft:structure_starts",
    "minecraft:structure_references",
    "minecraft:noise_biomes",
    "minecraft:biomes",
    "minecraft:terrain",
    "minecraft:features",
    "minecraft:initialize_light",
    "minecraft:light",
    "minecraft:spawn",
    "minecraft:full",
];

/// The fix on a chunk compound.
pub(super) fn chunk(root: &mut Compound) {
    for section in list_mut(root, "sections").into_iter().flatten() {
        if let Tag::Compound(section) = section {
            section.remove("noise_biomes");
            if let Some(biomes) = section.remove("biomes") {
                section.insert("noise_biomes", biomes);
            }
        }
    }
    if let Some(status) = root.remove("Status") {
        let renamed = match status.as_str().map(ns).as_deref() {
            Some("minecraft:biomes") => Tag::from("minecraft:noise_biomes"),
            _ => status,
        };
        root.insert("status", renamed);
    }
    if let Some(retrogen) = root.remove("below_zero_retrogen") {
        root.insert("retrogen", retrogen);
    }
    let status = ns(get_str(root, "status").unwrap_or("minecraft:empty")).into_owned();
    let needs_biomes = !WITHOUT_BIOMES.contains(&status.as_str());
    match root.get_mut("retrogen") {
        Some(Tag::Compound(retrogen)) => {
            let target =
                ns(get_str(retrogen, "target_status").unwrap_or("minecraft:empty")).into_owned();
            let rerun = to_rerun(&status, &target, needs_biomes);
            retrogen.insert("statuses_to_rerun", List(rerun));
            retrogen.insert("has_below_zero_retrogen", true);
            if needs_biomes {
                root.insert("status", "minecraft:noise_biomes");
            }
        }
        _ if needs_biomes => {
            root.insert("status", "minecraft:noise_biomes");
            root.insert(
                "retrogen",
                Compound::new()
                    .with(
                        "statuses_to_rerun",
                        List(vec![Tag::from("minecraft:biomes")]),
                    )
                    .with("target_status", status.as_str()),
            );
        }
        _ => {}
    }
}

/// `collectStatusesToRerun`: the statuses after `status` up to `target`, and `biomes` when the
/// chunk had biomes.
fn to_rerun(status: &str, target: &str, include_biomes: bool) -> Vec<Tag> {
    let mut out = Vec::new();
    let mut collect = false;
    for rerun in ALL {
        if collect || (include_biomes && rerun == "minecraft:biomes") {
            out.push(Tag::from(rerun));
        }
        if rerun == target {
            break;
        }
        if rerun == status {
            collect = true;
        }
    }
    out
}
