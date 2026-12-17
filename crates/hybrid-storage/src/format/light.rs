//! Light for stored chunks during a conversion from Anvil to the own format.
//!
//! Chunks whose stored light is not trusted (`isLightOn = 0`, as Paper writes every chunk) are
//! lit again when they are first loaded, and saved again. A conversion does it once, offline:
//! a full chunk whose eight neighbours are stored full chunks too gets the light of its 3 × 3
//! area's blocks ([`OfflineLight`], the light engine's relight of that chunk) and is stored as
//! lit. Every other chunk is converted as it is and lit at runtime as before. The region is
//! decoded in bands of tile rows (the rows a tile row needs and the ring around the region from
//! the neighbouring files), so a thread holds a few hundred chunks, not the whole region.

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::{Neighbours, WorldInfo};
use hybrid_chunk::{ChunkStatus, ProtoChunk};

use super::{Codecs, WorldFormat, decode_chunk, pos_of};
use crate::region::{RecordRead, RegionFile};
use crate::service::OpenFile;

/// Lights the chunk at the position from the blocks of its 3 × 3 area (the chunks around it
/// stay as they are).
pub type LightChunk = dyn Fn(ChunkPos, &mut Neighbours<'_>) + Send + Sync;

/// Makes the [`LightChunk`] of a dimension.
pub type MakeLight = dyn Fn(&WorldInfo) -> Box<LightChunk> + Send + Sync;

/// The light of a conversion to the own format.
#[derive(Clone)]
pub struct OfflineLight(pub Arc<MakeLight>);

impl fmt::Debug for OfflineLight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OfflineLight")
    }
}

/// Whether a stored chunk is lit again when it loads.
fn unlit(chunk: &ProtoChunk) -> bool {
    chunk.status == ChunkStatus::Full && !chunk.light_on && !chunk.biome_retrogen
}

/// The chunks of a region and the ring around it, decoded a band of rows at a time.
pub(super) struct Band<'a> {
    codecs: &'a Codecs,
    light: &'a LightChunk,
    source: &'a OpenFile,
    path: &'a Path,
    region: (i32, i32),
    /// The neighbouring region files, opened when first needed.
    others: HashMap<(i32, i32), Option<OpenFile>>,
    /// Decoded chunks; `None`: not stored (or not readable outside the region).
    chunks: HashMap<ChunkPos, Option<Arc<ProtoChunk>>>,
    /// Rows (chunk z) decoded so far, up to this one exclusive.
    loaded_to: i32,
    /// Chunks lit.
    pub(super) lit: u64,
}

impl<'a> Band<'a> {
    pub(super) fn new(
        codecs: &'a Codecs,
        light: &'a LightChunk,
        source: &'a OpenFile,
        path: &'a Path,
        region: (i32, i32),
    ) -> Self {
        Band {
            codecs,
            light,
            source,
            path,
            region,
            others: HashMap::new(),
            chunks: HashMap::new(),
            loaded_to: region.1 * 32 - 1,
            lit: 0,
        }
    }

    /// Decodes the rows up to `to` (chunk z, exclusive) and drops those before `from`. Records
    /// of the region that cannot be read or decoded fail; those of other regions count as not
    /// stored (their own file's conversion reports them).
    pub(super) fn load_rows(&mut self, from: i32, to: i32) -> io::Result<()> {
        self.chunks.retain(|pos, _| pos.z >= from);
        let x0 = self.region.0 * 32;
        let mut out = Vec::new();
        for z in self.loaded_to..to {
            // Columns by region file: x0 - 1 (west), the region's 32, x0 + 32 (east).
            for (rx, xs) in [
                (self.region.0 - 1, x0 - 1..x0),
                (self.region.0, x0..x0 + 32),
                (self.region.0 + 1, x0 + 32..x0 + 33),
            ] {
                let rz = z.div_euclid(32);
                let slots: Vec<usize> = xs
                    .map(|x| usize::try_from((x & 31) + (z & 31) * 32).unwrap_or(0))
                    .collect();
                let own = (rx, rz) == self.region;
                let file = if own {
                    Some(self.source)
                } else {
                    let path = self
                        .path
                        .with_file_name(format!("r.{rx}.{rz}.{}", WorldFormat::Anvil.extension()));
                    self.others
                        .entry((rx, rz))
                        .or_insert_with(|| {
                            // Only read: another thread converts that file.
                            RegionFile::open_read_only(&path)
                                .ok()
                                .flatten()
                                .map(|f| OpenFile::Anvil(Box::new(f)))
                        })
                        .as_ref()
                };
                let Some(file) = file else {
                    for slot in slots {
                        self.chunks.insert(pos_of((rx, rz), slot), None);
                    }
                    continue;
                };
                out.clear();
                file.read_many((rx, rz), &slots, &[], &mut out);
                for read in out.drain(..) {
                    let pos = pos_of((rx, rz), read.slot);
                    let chunk = self.decode(pos, read);
                    let chunk = if own { chunk? } else { chunk.ok().flatten() };
                    self.chunks.insert(pos, chunk.map(Arc::new));
                }
            }
        }
        self.loaded_to = self.loaded_to.max(to);
        Ok(())
    }

    fn decode(&self, pos: ChunkPos, read: RecordRead) -> io::Result<Option<ProtoChunk>> {
        let Some(record) = read.record? else {
            return Ok(None);
        };
        decode_chunk(self.codecs, WorldFormat::Anvil, pos, &read.meta, &record)
            .map(Some)
            .map_err(|e| io::Error::new(e.kind(), format!("chunk {}, {}: {e}", pos.x, pos.z)))
    }

    /// The chunk at `pos` (of the region, its rows loaded), lit if it is a full chunk whose
    /// light is not trusted and its eight neighbours are stored full chunks.
    pub(super) fn take(&mut self, pos: ChunkPos) -> Option<Arc<ProtoChunk>> {
        let chunk = self.chunks.get(&pos)?.clone()?;
        if !unlit(&chunk) {
            return Some(chunk);
        }
        let mut area = Vec::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let at = ChunkPos::new(pos.x + dx, pos.z + dz);
                if at == pos {
                    continue;
                }
                match self.chunks.get(&at) {
                    Some(Some(n)) if n.status == ChunkStatus::Full => area.push(Arc::clone(n)),
                    _ => return Some(chunk),
                }
            }
        }
        // The only reference to the center, so lighting it copies nothing.
        drop(chunk);
        let center = self.chunks.remove(&pos).flatten()?;
        area.push(center);
        (self.light)(pos, &mut Neighbours::new(&mut area));
        let index = area.iter().position(|c| c.pos == pos)?;
        let mut center = area.swap_remove(index);
        drop(area);
        Arc::make_mut(&mut center).light_on = true;
        self.lit += 1;
        self.chunks.insert(pos, Some(Arc::clone(&center)));
        Some(center)
    }
}
