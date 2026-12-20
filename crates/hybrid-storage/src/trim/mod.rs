//! The world storage of trims: removing barely visited chunks to save disk space, with an
//! undo store. They are generated again, the same, when someone comes back. A plugin finds the
//! chunks and decides (`hybrid.trim`); only this module reads and changes the records.
//!
//! - [`rules`] judges a chunk by its records: time players spent near it (`InhabitedTime`),
//!   block entities and entities players made or used, unknown data.
//! - [`player_places`] and [`run::poi_places`] find the places of players (respawn points, last
//!   positions, death locations, lit portals, lodestones) a trim keeps chunks around.
//! - [`run::scan_region`] tells what the rules say about the stored chunks of a region, with a
//!   fingerprint of each ([`run::stamp`]), without changing anything; [`run::remove_region`]
//!   reads the chunks again, keeps those that changed since the scan or that the rules keep now,
//!   writes the others to the undo store ([`trash`]) durably, removes them where the world's
//!   owner says they are free and the world did not save them meanwhile ([`watch`]) and
//!   compacts the region files ([`ChunkStore::compact`]); [`run::restore_file`] puts them back
//!   where no chunk was generated since.
//!
//! [`ChunkStore::compact`]: hybrid_chunk::store::ChunkStore::compact

pub mod rules;
pub mod run;
pub mod trash;
pub mod watch;

use hybrid_data::names;
use std::path::Path;

use hybrid_nbt::Tag;

pub use rules::Rules;
pub use run::{Guard, Offline, Target};
pub use watch::{Watch, WatchedStore};

/// The folder of the undo stores, in the server folder.
pub const DIR: &str = "trim";

/// Why a chunk is kept (`hybrid.trim`'s `trim_keep`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Keep {
    /// Players spent more time near it than the limit.
    Inhabited,
    /// A block entity players made or used (signs, containers with items, ...).
    BlockEntity,
    /// An entity players made, named, tamed, leashed or left (items, frames, boats, ...).
    Entity,
    /// It holds data this server does not know (plugins, mods, a newer version).
    UnknownData,
    /// A record of it could not be read.
    Unreadable,
}

fn floor_block(v: f64) -> i32 {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "clamped to the world's coordinates first"
    )]
    let block = v.floor().clamp(-3.0e7, 3.0e7) as i32;
    block
}

/// A position compound or list of a player file: `{dimension, pos: [I; x, y, z]}`.
fn place(tag: Option<&Tag>) -> Option<(String, [i32; 3])> {
    let c = tag?.as_compound()?;
    let dimension = c.get("dimension").and_then(Tag::as_str)?.to_owned();
    match c.get("pos") {
        Some(Tag::IntArray(p)) if p.len() == 3 => Some((dimension, [p[0], p[1], p[2]])),
        _ => None,
    }
}

/// The places of every player file of the world in `level_dir` in `dimension`: the last
/// position, the respawn point (bed, anchor) and the last death location.
pub fn player_places(level_dir: &Path, dimension: &str) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    let dir = level_dir.join("players").join("data");
    let Ok(entries) = hybrid_platform::fs::read_dir(&dir) else {
        return out;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "dat") {
            continue;
        }
        let Ok(Some(root)) = crate::files::read_gzip_nbt_or_old(&path) else {
            log::warn!(
                "Trim: cannot read {}; its places are not known",
                path.display()
            );
            continue;
        };
        let player_dimension = root
            .get("Dimension")
            .and_then(Tag::as_str)
            .unwrap_or(names::dimension::OVERWORLD);
        if player_dimension == dimension
            && let Some(Tag::List(pos)) = root.get("Pos")
            && let [x, y, z] = &pos.0[..]
        {
            let block = |t: &Tag| match t {
                Tag::Double(v) => floor_block(*v),
                _ => 0,
            };
            out.push([block(x), block(y), block(z)]);
        }
        let mut places = vec![
            place(root.get("respawn")),
            place(root.get("LastDeathLocation")),
        ];
        // Before 1.21.5 the respawn point had tags of its own.
        if let (Some(x), Some(y), Some(z)) = (
            root.get("SpawnX").and_then(Tag::as_i64),
            root.get("SpawnY").and_then(Tag::as_i64),
            root.get("SpawnZ").and_then(Tag::as_i64),
        ) {
            let d = root
                .get("SpawnDimension")
                .and_then(Tag::as_str)
                .unwrap_or(names::dimension::OVERWORLD);
            let int = |v: i64| i32::try_from(v).unwrap_or(0);
            places.push(Some((d.to_owned(), [int(x), int(y), int(z)])));
        }
        for (d, pos) in places.into_iter().flatten() {
            if d == dimension {
                out.push(pos);
            }
        }
    }
    out
}
