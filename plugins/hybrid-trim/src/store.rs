//! The world storage of trims as the plugin uses it ([`Store`]): the server's
//! `hybrid.trim` ([`Server`]), or a fake one in the tests. Only the server reads and
//! changes the world's records; the plugin never touches a region file.

use hybrid_plugin::Result;
use hybrid_plugin::abi::WorldHandle;
use hybrid_plugin::abi::trim::{TrimArea, TrimChunk, trim_folder};
use hybrid_plugin::raw::trim as raw;

use crate::plan::{Keep, Pos, region_of};

/// A stored chunk as a scan found it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Chunk {
    /// The chunk.
    pub(crate) pos: Pos,
    /// Why the server's rules keep it.
    pub(crate) keep: Option<Keep>,
    /// Bytes of its records.
    pub(crate) bytes: u64,
    /// The fingerprint of its records.
    pub(crate) stamp: u64,
}

/// Chunks that stay: the square of `radius` chunks around `center`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    /// The centre chunk.
    pub(crate) center: Pos,
    /// Chebyshev radius in chunks.
    pub(crate) radius: i32,
    /// Why they stay.
    pub(crate) keep: Keep,
}

/// A trim in a world's undo store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredRun {
    /// Its id.
    pub(crate) id: String,
    /// When it was made, in seconds since 1970.
    pub(crate) created: u64,
    /// Bytes of its undo store.
    pub(crate) bytes: u64,
}

/// What a removal did.
#[allow(clippy::struct_field_names, reason = "the counts of the ABI's record")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Removed {
    /// Chunks removed.
    pub(crate) removed: u64,
    /// Bytes freed.
    pub(crate) freed: u64,
    /// The world's owner is gone (the server stops): nothing was removed.
    pub(crate) gone: bool,
}

/// What putting back one undo file did.
#[allow(clippy::struct_field_names, reason = "the counts of the ABI's record")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Restored {
    /// Chunks put back.
    pub(crate) restored: u64,
    /// Chunks left as they are.
    pub(crate) present: u64,
    /// The undo file is damaged.
    pub(crate) damaged: bool,
    /// The world's owner is gone: nothing was put back.
    pub(crate) gone: bool,
}

/// Facts about a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    /// The world format (`hybrid.trim`'s `trim_format`).
    pub(crate) format: u32,
    /// Bytes free on the disk of the undo stores; `None` when unknown.
    pub(crate) free_bytes: Option<u64>,
    /// Backups are set up.
    pub(crate) backups: bool,
}

/// The record folders of a dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Folder {
    /// Chunks.
    Region,
    /// Points of interest.
    Poi,
}

/// The world storage of trims. Every function may block; jobs call them on their threads.
pub(crate) trait Store: Send + Sync {
    /// Facts about a world.
    fn facts(&self, world: WorldHandle) -> Result<Facts>;
    /// The plugin generator of a world; empty for the server's own.
    fn generator(&self, world: WorldHandle) -> Result<String>;
    /// The dimension key of a world.
    fn dimension(&self, world: WorldHandle) -> Result<String>;
    /// The regions with a file in `folder`, sorted.
    fn regions(&self, world: WorldHandle, folder: Folder) -> Result<Vec<Pos>>;
    /// The stored chunks of a region with what the server's rules say.
    fn scan_region(
        &self,
        world: WorldHandle,
        region: Pos,
        max_inhabited_ticks: i64,
    ) -> Result<Vec<Chunk>>;
    /// The areas around places of players, the spawn and the players in the world.
    fn places(
        &self,
        world: WorldHandle,
        protect_radius: i32,
        spawn_radius: i32,
    ) -> Result<Vec<Area>>;
    /// The areas around places of players in a POI region.
    fn poi_places(&self, world: WorldHandle, region: Pos, protect_radius: i32)
    -> Result<Vec<Area>>;
    /// Makes a trim in the undo store; its id.
    fn run_create(&self, world: WorldHandle) -> Result<String>;
    /// The trims in the undo store, oldest first.
    fn runs(&self, world: WorldHandle) -> Result<Vec<StoredRun>>;
    /// A trim's `run.json`.
    fn run_read(&self, world: WorldHandle, run: &str) -> Result<Vec<u8>>;
    /// Replaces a trim's `run.json`.
    fn run_write(&self, world: WorldHandle, run: &str, json: &[u8]) -> Result<()>;
    /// Deletes a trim's undo store.
    fn run_remove(&self, world: WorldHandle, run: &str) -> Result<()>;
    /// Removes the chunks (with their stamps) of `region` into trim `run`.
    fn remove(
        &self,
        world: WorldHandle,
        run: &str,
        region: Pos,
        chunks: &[(Pos, u64)],
        max_inhabited_ticks: i64,
    ) -> Result<Removed>;
    /// The number of undo files of a trim.
    fn undo_files(&self, world: WorldHandle, run: &str) -> Result<u32>;
    /// Puts back the chunks of undo file `index` of a trim.
    fn restore(&self, world: WorldHandle, run: &str, index: u32) -> Result<Restored>;
    /// Makes the named backup (or waits for the running one).
    fn backup(&self, label: &str) -> Result<()>;
    /// Whether the last ticks used most of their time.
    fn busy(&self) -> bool;
    /// Holds the empty server awake while a job runs (`performance.sleep`).
    fn keep_awake(&self, _awake: bool) {}
}

/// The server's `hybrid.trim`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Server;

impl Server {
    /// Warns when the server offers no storage (`/trim` then answers with the server's error).
    /// Only from `enable` on: during `load` the server is not connected yet and every
    /// `[global]` function answers `WRONG_PHASE`.
    pub(crate) fn check() {
        if let Err(e) = raw::busy() {
            hybrid_plugin::warn!(
                "This server offers no world storage for trims (hybrid.trim 1.0: {e}); /trim \
                 cannot change anything here"
            );
        }
    }
}

fn area(a: &TrimArea) -> Area {
    Area {
        center: (a.x, a.z),
        radius: a.radius,
        keep: Keep::of_code(a.keep).unwrap_or(Keep::Protected),
    }
}

/// `ChunkPos.toLong`: x in the low 32 bits, z in the high ones.
fn pack((x, z): Pos) -> i64 {
    (i64::from(z) << 32) | i64::from(x.cast_unsigned())
}

impl Store for Server {
    fn facts(&self, world: WorldHandle) -> Result<Facts> {
        let w = raw::world(world)?;
        Ok(Facts {
            format: w.format,
            free_bytes: (w.free_bytes != u64::MAX).then_some(w.free_bytes),
            backups: w.backups != 0,
        })
    }

    fn generator(&self, world: WorldHandle) -> Result<String> {
        raw::generator(world)
    }

    fn dimension(&self, world: WorldHandle) -> Result<String> {
        raw::dimension(world)
    }

    fn regions(&self, world: WorldHandle, folder: Folder) -> Result<Vec<Pos>> {
        let folder = match folder {
            Folder::Region => trim_folder::REGION,
            Folder::Poi => trim_folder::POI,
        };
        let mut out = Vec::new();
        raw::regions(world, folder, &mut |r| out.push((r.x, r.z)))?;
        Ok(out)
    }

    fn scan_region(
        &self,
        world: WorldHandle,
        region: Pos,
        max_inhabited_ticks: i64,
    ) -> Result<Vec<Chunk>> {
        let mut out = Vec::new();
        raw::scan_region(
            world,
            region.0,
            region.1,
            max_inhabited_ticks,
            &mut |c: &TrimChunk| {
                out.push(Chunk {
                    pos: (c.x, c.z),
                    keep: Keep::of_code(c.keep),
                    bytes: c.bytes,
                    stamp: c.stamp,
                });
            },
        )?;
        Ok(out)
    }

    fn places(
        &self,
        world: WorldHandle,
        protect_radius: i32,
        spawn_radius: i32,
    ) -> Result<Vec<Area>> {
        let mut out = Vec::new();
        raw::places(world, protect_radius, spawn_radius, &mut |a| {
            out.push(area(a));
        })?;
        Ok(out)
    }

    fn poi_places(
        &self,
        world: WorldHandle,
        region: Pos,
        protect_radius: i32,
    ) -> Result<Vec<Area>> {
        let mut out = Vec::new();
        raw::poi_places(world, region.0, region.1, protect_radius, &mut |a| {
            out.push(area(a));
        })?;
        Ok(out)
    }

    fn run_create(&self, world: WorldHandle) -> Result<String> {
        raw::run_create(world)
    }

    fn runs(&self, world: WorldHandle) -> Result<Vec<StoredRun>> {
        let ids = raw::runs(world)?;
        let mut out = Vec::new();
        for id in ids.lines().filter(|l| !l.is_empty()) {
            // A trim deleted meanwhile (expiry, purge) is left out.
            if let Ok(info) = raw::run_info(world, id) {
                out.push(StoredRun {
                    id: id.to_owned(),
                    created: info.created,
                    bytes: info.bytes,
                });
            }
        }
        Ok(out)
    }

    fn run_read(&self, world: WorldHandle, run: &str) -> Result<Vec<u8>> {
        raw::run_read(world, run)
    }

    fn run_write(&self, world: WorldHandle, run: &str, json: &[u8]) -> Result<()> {
        raw::run_write(world, run, json)
    }

    fn run_remove(&self, world: WorldHandle, run: &str) -> Result<()> {
        raw::run_remove(world, run)
    }

    fn remove(
        &self,
        world: WorldHandle,
        run: &str,
        region: Pos,
        chunks: &[(Pos, u64)],
        max_inhabited_ticks: i64,
    ) -> Result<Removed> {
        let packed: Vec<i64> = chunks.iter().map(|&(pos, _)| pack(pos)).collect();
        let stamps: Vec<u64> = chunks.iter().map(|&(_, stamp)| stamp).collect();
        debug_assert!(chunks.iter().all(|&(pos, _)| region_of(pos) == region));
        let r = raw::remove(world, run, &packed, &stamps, max_inhabited_ticks)?;
        Ok(Removed {
            removed: r.removed,
            freed: r.freed,
            gone: r.gone != 0,
        })
    }

    fn undo_files(&self, world: WorldHandle, run: &str) -> Result<u32> {
        raw::undo_files(world, run)
    }

    fn restore(&self, world: WorldHandle, run: &str, index: u32) -> Result<Restored> {
        let r = raw::restore(world, run, index)?;
        Ok(Restored {
            restored: r.restored,
            present: r.present,
            damaged: r.damaged != 0,
            gone: r.gone != 0,
        })
    }

    fn backup(&self, label: &str) -> Result<()> {
        raw::backup(label)
    }

    fn busy(&self) -> bool {
        raw::busy().unwrap_or(false)
    }

    fn keep_awake(&self, awake: bool) {
        // A server older than `lifecycle.keep_awake` may sleep during a trim: the trim goes
        // on from its `run.json` after the wake.
        let _ = hybrid_plugin::keep_awake(awake);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn chunk_positions_pack_like_vanilla() {
        assert_eq!(super::pack((1, 2)), (2 << 32) | 1);
        assert_eq!(super::pack((-1, 0)), 0xffff_ffff);
        assert_eq!(super::pack((0, -1)), -1 << 32);
    }
}
