//! The terrain of one block-detail section (64×64 columns, 4×4 chunks) as the Distant
//! Horizons client stores it: per column the runs of equal blocks from the top down, each with
//! the light above it, encoded and compressed as the client's data source record.

use std::collections::HashMap;

use crate::chunk::{Block, Chunk, Names};
use crate::wire::{Section, WIDTH, Writer};

/// Chunks per section side.
const CHUNKS: usize = WIDTH / 16;
/// Columns of a section.
const COLUMNS: usize = WIDTH * WIDTH;
/// The data format version the client takes as complete.
const DATA_FORMAT: u8 = 3;
/// Compression of every blob: one zstd frame with its content size.
const COMPRESSION_ZSTD: u8 = 4;
/// The zstd level (the client's own default).
const ZSTD_LEVEL: i32 = 3;
/// The generation step of a column built from a fully generated chunk (light done).
const STEP_LIGHT: u8 = 9;
/// Joins a biome and a block state in an id mapping entry.
const SEPARATOR: &str = "_DH-BSW_";

/// One run of equal blocks in a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Point {
    /// Index into the id mapping.
    id: u32,
    /// Blocks in the run (at least 1).
    height: u32,
    /// The lowest block of the run, counted from the world's lowest block.
    bottom: u32,
    /// `block_light << 4 | sky_light` of the block above the run.
    light: u8,
}

/// An open run of equal blocks in a column.
#[derive(Clone, Copy, Debug)]
struct Run {
    state: u32,
    biome: u32,
    /// The light of the block above it.
    light: u8,
    /// One past its highest block Y.
    top: i32,
}

/// The open runs of a chunk's 256 columns (`x * 16 + z`) while its layers are scanned, and
/// the finished ones with their bottom Y.
struct Runs {
    open: [Option<Run>; 256],
    /// The light of the block above, per column: open sky above the world.
    above: [u8; 256],
    done: Vec<(u16, Run, i32)>,
}

impl Runs {
    fn new() -> Runs {
        Runs {
            open: [None; 256],
            above: [15; 256],
            done: Vec::with_capacity(256 * 8),
        }
    }

    /// The block at `y` of a column.
    fn step(&mut self, names: &Names, column: usize, block: Block, y: i32) {
        let (Some(open), Some(above)) = (self.open.get_mut(column), self.above.get_mut(column))
        else {
            return;
        };
        let same = open.is_some_and(|r| {
            r.state == block.state && (r.biome == block.biome || names.is_air(r.state))
        });
        if !same {
            let top = y.saturating_add(1);
            if let Some(run) = open.take() {
                self.done.push((column16(column), run, top));
            }
            *open = Some(Run {
                state: block.state,
                biome: block.biome,
                light: *above,
                top,
            });
        }
        *above = (block.light << 4) | block.sky;
    }

    /// Ends every open run at `bottom`.
    fn close(&mut self, bottom: i32) {
        for (column, open) in self.open.iter_mut().enumerate() {
            if let Some(run) = open.take() {
                self.done.push((column16(column), run, bottom));
            }
        }
    }
}

fn column16(column: usize) -> u16 {
    u16::try_from(column).unwrap_or(u16::MAX)
}

/// The vertical extent of a world.
#[derive(Clone, Copy, Debug)]
pub struct Height {
    /// The lowest block Y.
    pub min_y: i32,
    /// One past the highest block Y.
    pub max_y: i32,
}

/// A section being built from its chunks.
#[derive(Debug)]
pub struct Lod {
    section: Section,
    height: Height,
    names: Names,
    /// (biome, block state) to mapping index.
    ids: HashMap<(u32, u32), u32>,
    mapping: Vec<String>,
    /// Per chunk of the section (`x * 4 + z`): its 256 columns as `(start, end)` into `points`,
    /// `x * 16 + z`; `None` while the chunk is missing.
    chunks: [Option<Vec<(u32, u32)>>; CHUNKS * CHUNKS],
    points: Vec<Point>,
}

impl Lod {
    /// An empty block-detail section.
    pub fn new(section: Section, height: Height) -> Lod {
        Lod {
            section,
            height,
            names: Names::default(),
            ids: HashMap::new(),
            mapping: Vec::new(),
            chunks: Default::default(),
            points: Vec::new(),
        }
    }

    /// The chunks of the section (all 16, whether they exist or not).
    pub fn chunk_positions(section: Section) -> Vec<(i32, i32)> {
        let (x0, z0) = (section.x.saturating_mul(4), section.z.saturating_mul(4));
        let mut out = Vec::with_capacity(CHUNKS * CHUNKS);
        for dx in 0..4 {
            for dz in 0..4 {
                out.push((x0.saturating_add(dx), z0.saturating_add(dz)));
            }
        }
        out
    }

    /// The interned names, for decoding chunks into this section.
    pub fn names(&mut self) -> &mut Names {
        &mut self.names
    }

    /// Whether no chunk was added.
    pub fn is_empty(&self) -> bool {
        self.chunks.iter().all(Option::is_none)
    }

    /// Adds a decoded chunk of the section: the runs of each column from the top down. A new
    /// run starts where the block state changes, or the biome under a non-air block; each run
    /// is lit by the block above it. Layer by layer over all 256 columns, a section of one
    /// block (air above the ground, mostly) at once.
    pub fn add(&mut self, chunk: &Chunk) {
        let slot = usize::try_from(chunk.x.wrapping_sub(self.section.x.wrapping_mul(4)))
            .ok()
            .zip(usize::try_from(chunk.z.wrapping_sub(self.section.z.wrapping_mul(4))).ok())
            .filter(|&(x, z)| x < CHUNKS && z < CHUNKS)
            .map(|(x, z)| x * CHUNKS + z);
        let Some(slot) = slot else {
            return;
        };
        let top = self.height.max_y.min(chunk.max_y());
        let bottom = self.height.min_y.max(chunk.min_y);
        let mut runs = Runs::new();
        let mut y = top;
        while y > bottom {
            y -= 1;
            let Some(layer) = chunk.layer(y) else {
                continue;
            };
            if let Some(block) = layer.uniform() {
                for column in 0..256 {
                    runs.step(&self.names, column, block, y);
                }
                // The layers below in the section continue the same runs.
                let below = i32::try_from(layer.local_y()).unwrap_or(0);
                y = y.saturating_sub(below).max(bottom);
                continue;
            }
            for x in 0..16 {
                for z in 0..16 {
                    runs.step(&self.names, x * 16 + z, layer.block(x, z), y);
                }
            }
        }
        runs.close(bottom);
        let start = self.points.len();
        let columns = self.sort(runs.done, start);
        if let Some(entry) = self.chunks.get_mut(slot) {
            *entry = Some(columns);
        }
    }

    /// Turns finished runs into points, column by column (a counting sort keeps each column's
    /// top-down order); the columns' ranges in `points`.
    fn sort(&mut self, done: Vec<(u16, Run, i32)>, start: usize) -> Vec<(u32, u32)> {
        let mut counts = [0usize; 256];
        for &(column, _, _) in &done {
            if let Some(c) = counts.get_mut(usize::from(column)) {
                *c += 1;
            }
        }
        let mut columns = Vec::with_capacity(256);
        let mut offsets = [0usize; 256];
        let mut at = 0;
        for (column, &count) in counts.iter().enumerate() {
            if let Some(o) = offsets.get_mut(column) {
                *o = at;
            }
            columns.push((index(start + at), index(start + at + count)));
            at += count;
        }
        let mut slots: Vec<Option<(Run, i32)>> = vec![None; done.len()];
        for (column, run, bottom) in done {
            if let Some(o) = offsets.get_mut(usize::from(column)) {
                if let Some(slot) = slots.get_mut(*o) {
                    *slot = Some((run, bottom));
                }
                *o += 1;
            }
        }
        for (run, bottom) in slots.into_iter().flatten() {
            self.push(run, bottom);
        }
        columns
    }

    fn push(&mut self, run: Run, bottom: i32) {
        let Run {
            state,
            biome,
            light,
            top,
        } = run;
        let id = if let Some(&id) = self.ids.get(&(biome, state)) {
            id
        } else {
            let id = index(self.mapping.len());
            self.mapping.push(format!(
                "{}{SEPARATOR}{}",
                self.names.name(biome),
                self.names.name(state)
            ));
            self.ids.insert((biome, state), id);
            id
        };
        let relative = |y: i32| u32::try_from(y.saturating_sub(self.height.min_y)).unwrap_or(0);
        self.points.push(Point {
            id,
            height: relative(top).saturating_sub(relative(bottom)).max(1),
            bottom: relative(bottom),
            light,
        });
    }

    /// The points of a column (section coordinates); `None` for a missing chunk.
    fn points_at(&self, x: usize, z: usize) -> Option<&[Point]> {
        let columns = self.chunks.get((x / 16) * CHUNKS + z / 16)?.as_ref()?;
        let &(start, end) = columns.get((x % 16) * 16 + z % 16)?;
        self.points
            .get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
    }

    /// The section as the client's data source record, every blob compressed.
    pub fn encode(&self, now_millis: i64) -> std::io::Result<Vec<u8>> {
        let mut w = Writer(Vec::with_capacity(16 * 1024));
        w.i64(self.section.pack());
        // The checksum: the client does not read it.
        w.i32(0);
        let edge = WIDTH - 1;
        for (xs, zs) in [
            // Inner columns, then the north, south, east and west edges.
            ((1, edge), (1, edge)),
            ((0, WIDTH), (0, 1)),
            ((0, WIDTH), (edge, WIDTH)),
            ((edge, WIDTH), (0, WIDTH)),
            ((0, 1), (0, WIDTH)),
        ] {
            blob(&mut w, &self.columns_blob(xs, zs))?;
        }
        let mut steps = vec![0u8; COLUMNS];
        for (i, step) in steps.iter_mut().enumerate() {
            if self.points_at(i / WIDTH, i % WIDTH).is_some() {
                *step = STEP_LIGHT;
            }
        }
        blob(&mut w, &steps)?;
        // World compression per column: all "merge same blocks".
        blob(&mut w, &[0u8; COLUMNS])?;
        blob(&mut w, &self.mapping_blob())?;
        w.u8(DATA_FORMAT);
        w.u8(COMPRESSION_ZSTD);
        // Apply to parents (the client builds the coarser levels), not to children, no regenerate.
        w.bool(true);
        w.bool(false);
        w.bool(false);
        w.i64(now_millis);
        w.i64(now_millis);
        Ok(w.0)
    }

    /// The columns of a rectangle (x outer, z inner) in five passes: point counts, ids with
    /// flags, heights, bottom corrections and light. The predicted bottom carries over from
    /// one column to the next.
    fn columns_blob(&self, (x0, x1): (usize, usize), (z0, z1): (usize, usize)) -> Vec<u8> {
        let columns: Vec<&[Point]> = (x0..x1)
            .flat_map(|x| (z0..z1).map(move |z| (x, z)))
            .map(|(x, z)| self.points_at(x, z).unwrap_or(&[]))
            .collect();
        let points = || columns.iter().flat_map(|c| c.iter());
        let mut w = Writer(Vec::with_capacity(columns.len() * 16));
        for column in &columns {
            w.varint(index(column.len()));
        }
        let mut corrections = Vec::new();
        let mut previous = 0i64;
        for p in points() {
            let predicted = previous - i64::from(p.height);
            let correction = i64::from(p.bottom) - predicted;
            let flags = u32::from(p.light != 0) << 1 | u32::from(correction != 0);
            w.varint(p.id << 2 | flags);
            if correction != 0 {
                corrections.push(i32::try_from(correction).unwrap_or(0));
            }
            previous = i64::from(p.bottom);
        }
        for p in points() {
            w.varint(p.height);
        }
        for c in corrections {
            w.varint(((c << 1) ^ (c >> 31)).cast_unsigned());
        }
        for p in points() {
            if p.light != 0 {
                w.u8(p.light);
            }
        }
        w.0
    }

    /// The id mapping: a count, then each `<biome>_DH-BSW_<block state>` as a `u16` length
    /// and its (ASCII) bytes.
    fn mapping_blob(&self) -> Vec<u8> {
        let mut w = Writer(Vec::with_capacity(self.mapping.len() * 48));
        w.i32(i32::try_from(self.mapping.len()).unwrap_or(i32::MAX));
        for entry in &self.mapping {
            w.string(entry);
        }
        w.0
    }
}

/// A blob: its compressed length and bytes.
fn blob(w: &mut Writer, data: &[u8]) -> std::io::Result<()> {
    let compressed = zstd::bulk::compress(data, ZSTD_LEVEL)?;
    w.i32(i32::try_from(compressed.len()).unwrap_or(i32::MAX));
    w.0.extend_from_slice(&compressed);
    Ok(())
}

fn index(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_nbt::{Compound, List, Tag};

    /// A chunk of one section: stone below Y 4, a grass block at 4, air above, full sky light.
    fn chunk_record() -> Vec<u8> {
        let block = |name: &str| Tag::Compound(Compound::new().with("Name", name));
        let palette = List(vec![
            block("minecraft:air"),
            block("minecraft:stone"),
            Tag::Compound(
                Compound::new()
                    .with("Name", "minecraft:grass_block")
                    .with("Properties", Compound::new().with("snowy", "false")),
            ),
        ]);
        // 4 bits per block, 16 per long: one long is one row of 16 blocks along X.
        let row = |v: i64| (0..16).fold(0i64, |acc, i| acc | v << (i * 4));
        let data: Vec<i64> = (0..256)
            .map(|i| {
                let y = i / 16;
                row(match y {
                    0..4 => 1,
                    4 => 2,
                    _ => 0,
                })
            })
            .collect();
        let section = Compound::new()
            .with("Y", 0i8)
            .with(
                "block_states",
                Compound::new().with("palette", palette).with("data", data),
            )
            .with(
                "biomes",
                Compound::new().with(
                    "palette",
                    List(vec![Tag::String("minecraft:plains".into())]),
                ),
            )
            .with("SkyLight", vec![-1i8; 2048]);
        let root = Compound::new()
            .with("xPos", 1)
            .with("zPos", 0)
            .with("Status", "minecraft:full")
            .with("sections", List(vec![Tag::Compound(section)]));
        let mut out = Vec::new();
        hybrid_nbt::write::write_named("", &root, &mut out).unwrap_or_default();
        out
    }

    #[test]
    fn columns_are_runs_from_the_top_down() {
        let mut lod = Lod::new(
            Section::of_chunk(0, 0),
            Height {
                min_y: 0,
                max_y: 16,
            },
        );
        let chunk = Chunk::decode(&chunk_record(), lod.names())
            .map_err(|_| ())
            .unwrap_or_else(|()| panic!("decodes"));
        lod.add(&chunk);
        assert!(lod.points_at(0, 0).is_none(), "chunk 0, 0 is missing");
        let column = lod.points_at(16 + 3, 7).unwrap_or_default();
        let ids: Vec<&str> = column
            .iter()
            .map(|p| lod.mapping[p.id as usize].as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "minecraft:plains_DH-BSW_AIR",
                "minecraft:plains_DH-BSW_minecraft:grass_block_STATE_{snowy:false}",
                "minecraft:plains_DH-BSW_minecraft:stone_STATE_",
            ]
        );
        let shape: Vec<(u32, u32, u8)> = column
            .iter()
            .map(|p| (p.height, p.bottom, p.light))
            .collect();
        assert_eq!(shape, [(11, 5, 15), (1, 4, 15), (4, 0, 15)]);
        assert!(lod.encode(0).is_ok());
    }

    #[test]
    fn runs_carry_the_light_above_and_predict_the_bottom() {
        let mut lod = Lod::new(
            Section::of_chunk(0, 0),
            Height {
                min_y: 0,
                max_y: 16,
            },
        );
        lod.points = vec![
            Point {
                id: 0,
                height: 10,
                bottom: 6,
                light: 15,
            },
            Point {
                id: 1,
                height: 6,
                bottom: 0,
                light: 0,
            },
            Point {
                id: 0,
                height: 4,
                bottom: 12,
                light: 15,
            },
        ];
        lod.chunks[0] = Some(
            (0..256)
                .map(|i| {
                    if i == 0 {
                        (0, 2)
                    } else if i == 1 {
                        (2, 3)
                    } else {
                        (3, 3)
                    }
                })
                .collect(),
        );
        let blob = lod.columns_blob((0, 1), (0, 2));
        // Counts, ids with flags, heights, the corrections (6 vs -10, 12 vs -4), light.
        assert_eq!(blob, [2, 1, 3, 1 << 2, 3, 10, 6, 4, 32, 32, 15, 15]);
    }
}
