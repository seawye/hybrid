//! POI chunk records of 1.14 to 1.19.

use hybrid_nbt::{Compound, Tag};

use super::chunk::ensure_namespaced;
use super::steps;
use crate::{Ctx, list_mut};

/// A POI chunk record (`POI_CHUNK`).
pub(super) fn poi(root: &mut Compound, cx: Ctx) {
    for key in steps(cx) {
        match key {
            1946_0 => reorganize(root),
            // `PoiTypeRenameFix`: bee_hive to beehive.
            2209_0 => records(root, |records| {
                for record in records {
                    if let Tag::Compound(record) = record
                        && let Some(Tag::String(kind)) = record.get_mut("type")
                        && ensure_namespaced(kind) == "minecraft:bee_hive"
                    {
                        "minecraft:beehive".clone_into(kind);
                    }
                }
            }),
            // `ForcePoiRebuild`.
            2218_0 => sections(root, |section| {
                section.remove("Valid");
            }),
            // `PoiTypeRemoveFix`: records without a type go too.
            3097_0 => records(root, |records| {
                records.retain(|record| {
                    record
                        .as_compound()
                        .and_then(|r| r.get("type"))
                        .and_then(Tag::as_str)
                        .is_some_and(|kind| {
                            kind != "minecraft:unemployed" && kind != "minecraft:nitwit"
                        })
                });
            }),
            _ => {}
        }
    }
}

/// `ReorganizePoi` (1946): the sections `"0"` to `"15"` (lists of records) move into
/// `Sections`, each as `{Records: …}`. `Sections` is always set.
fn reorganize(root: &mut Compound) {
    let mut sections = Compound::new();
    for i in 0..16 {
        let key = i.to_string();
        if let Some(records) = root.remove(&key) {
            let mut section = Compound::new();
            section.insert("Records", records);
            sections.insert(key, section);
        }
    }
    root.insert("Sections", sections);
}

/// Runs `fix` on every section compound of `Sections`.
fn sections(root: &mut Compound, mut fix: impl FnMut(&mut Compound)) {
    let Some(Tag::Compound(sections)) = root.get_mut("Sections") else {
        return;
    };
    for (_, section) in sections.iter_mut() {
        if let Tag::Compound(section) = section {
            fix(section);
        }
    }
}

/// `AbstractPoiSectionFix`: runs `fix` on the `Records` list of every section.
fn records(root: &mut Compound, mut fix: impl FnMut(&mut Vec<Tag>)) {
    sections(root, |section| {
        if let Some(records) = list_mut(section, "Records") {
            fix(records);
        }
    });
}
