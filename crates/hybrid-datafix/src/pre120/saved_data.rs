//! Saved data of 1.12 to 1.19 (`data/*.dat`, Vanilla's `SAVED_DATA_*` types): map indices
//! and maps, raids and the scoreboard. The other files of those versions (forced chunks,
//! command storage, the structure files that 26.1 deletes) have no fixes before 1.20.

mod scoreboard;

use hybrid_nbt::{Compound, Tag};

use super::level::{update_list, uuid_from_longs};
use crate::{Ctx, compound_mut, int_or};

/// A saved data file's root (`{data, DataVersion}`, `SAVED_DATA_*` by `id`).
pub(super) fn saved_data(id: &str, root: &mut Compound, cx: Ctx) {
    match id {
        "idcounts" => {
            if cx.runs(1925_0) {
                map_index(root);
            }
        }
        "scoreboard" => scoreboard::scoreboard(root, cx),
        _ if id.starts_with("raids") => {
            if cx.runs(2514_0) {
                raids(root);
            }
        }
        _ if is_map(id) => {
            if cx.runs(2537_0)
                && let Some(data) = compound_mut(root, "data")
            {
                map_dimension(data);
            }
        }
        _ => {}
    }
}

/// Whether `id` is a map (`map_<n>`).
fn is_map(id: &str) -> bool {
    id.strip_prefix("map_")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// `MapIdFix` (1925): the map index (`idcounts`, `{map}` before 1.14) moves into `data`, the
/// whole root with it (its `DataVersion` too, as Vanilla fixes the root as it was read).
fn map_index(root: &mut Compound) {
    let old = std::mem::take(root);
    root.insert("data", old);
}

/// `LegacyDimensionIdFix` (2537) of a map: the numeric dimension becomes a dimension key.
fn map_dimension(data: &mut Compound) {
    if let Some(dimension) = data.get_mut("dimension")
        && crate::number(dimension).is_some()
    {
        let key = match int_or(Some(dimension), 0) {
            -1 => "minecraft:the_nether",
            1 => "minecraft:the_end",
            _ => "minecraft:overworld",
        };
        *dimension = Tag::from(key);
    }
}

/// `SavedDataUUIDFix` (2514): the heroes of every raid get int array UUIDs.
fn raids(root: &mut Compound) {
    let Some(data) = compound_mut(root, "data") else {
        return;
    };
    update_list(data, "Raids", |mut raid| {
        if let Tag::Compound(raid) = &mut raid {
            update_list(raid, "HeroesOfTheVillage", |hero| match &hero {
                Tag::Compound(c) => uuid_from_longs(c, "UUIDMost", "UUIDLeast").unwrap_or(hero),
                _ => hero,
            });
        }
        raid
    });
}
