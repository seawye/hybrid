//! Vanilla's chunk NBT (as a region file holds it), decoded only as far as distant terrain
//! needs it: the block state and biome of each block by name, and its sky and block light.
//!
//! Names are interned per build ([`Names`]) in the form the Distant Horizons client reads
//! them, so building columns compares numbers.

use std::collections::HashMap;

use hybrid_nbt::{Budget, Compound, Tag};

/// The name of every air block (`air`, `cave_air`, `void_air`).
pub const AIR: &str = "AIR";
/// The biome of sections without biomes.
const DEFAULT_BIOME: &str = "minecraft:plains";
/// Blocks per section side.
const SIDE: usize = 16;
/// Blocks per section.
const VOLUME: usize = SIDE * SIDE * SIDE;
/// Bytes of a section's light layer (a nibble per block).
const LIGHT_BYTES: usize = VOLUME / 2;
/// The biome cells of a section before 26.4 (4×4×4); since then a biome per block.
const BIOME_CELLS: usize = 64;

/// Interned block state and biome names of one build; index = id.
#[derive(Debug, Default)]
pub struct Names {
    ids: HashMap<String, u32>,
    list: Vec<String>,
    /// Per id: whether it is an air block.
    air: Vec<bool>,
}

impl Names {
    /// The id of a name, added when new.
    pub fn intern(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = u32::try_from(self.list.len()).unwrap_or(u32::MAX);
        self.ids.insert(name.to_owned(), id);
        self.list.push(name.to_owned());
        self.air.push(name == AIR);
        id
    }

    /// The name of an id.
    pub fn name(&self, id: u32) -> &str {
        self.list
            .get(usize::try_from(id).unwrap_or(usize::MAX))
            .map_or(AIR, String::as_str)
    }

    /// Whether an id is an air block.
    pub fn is_air(&self, id: u32) -> bool {
        self.air
            .get(usize::try_from(id).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(true)
    }
}

/// Why a chunk gives no terrain.
#[derive(Debug, PartialEq, Eq)]
pub enum Skip {
    /// The record does not decode.
    Broken,
    /// The chunk is not fully generated yet (a border chunk of the generated area).
    NotFull,
}

/// One decoded chunk: its sections from the bottom up, without gaps.
#[derive(Debug)]
pub struct Chunk {
    /// Chunk X.
    pub x: i32,
    /// Chunk Z.
    pub z: i32,
    /// The lowest block Y of the lowest section.
    pub min_y: i32,
    sections: Vec<Section>,
}

#[derive(Debug)]
struct Section {
    blocks: Packed,
    biomes: Packed,
    sky: Light,
    block: Light,
}

/// The interned ids of a section's cells: one for all, or one per cell (unpacked from the
/// palette and packed indices Vanilla stores, once per section).
#[derive(Debug)]
struct Packed(Vec<u32>);

impl Packed {
    fn single(id: u32) -> Packed {
        Packed(vec![id])
    }

    /// The id at a cell index.
    fn get(&self, i: usize) -> u32 {
        self.0.get(i).or(self.0.first()).copied().unwrap_or(0)
    }

    /// Reads `{palette, data}` of the first of `sizes` (cells) the data holds; `min_bits` is 4
    /// for blocks, 1 for biomes.
    fn read(
        tag: Option<&Tag>,
        sizes: &[usize],
        min_bits: u32,
        names: &mut Names,
        entry: impl Fn(&Tag) -> Option<String>,
    ) -> Option<Packed> {
        let compound = tag?.as_compound()?;
        let Some(Tag::List(list)) = compound.get("palette") else {
            return None;
        };
        let palette: Vec<u32> = list
            .0
            .iter()
            .map(|t| entry(t).map(|n| names.intern(&n)))
            .collect::<Option<_>>()?;
        if palette.len() <= 1 {
            return Some(Packed::single(palette.first().copied().unwrap_or(0)));
        }
        let Some(Tag::LongArray(data)) = compound.get("data") else {
            return None;
        };
        let bits = (palette.len() - 1).bit_width().max(min_bits);
        let per_long = 64 / usize::try_from(bits).ok()?;
        let cells = sizes
            .iter()
            .copied()
            .find(|&cells| data.len() >= cells.div_ceil(per_long))?;
        let mask = (1u64 << bits) - 1;
        let fallback = palette.first().copied().unwrap_or(0);
        let mut out = Vec::with_capacity(cells);
        for &long in data {
            let mut long = long.cast_unsigned();
            for _ in 0..per_long {
                if out.len() == cells {
                    break;
                }
                let entry = usize::try_from(long & mask).unwrap_or(usize::MAX);
                out.push(palette.get(entry).copied().unwrap_or(fallback));
                long >>= bits;
            }
        }
        Some(Packed(out))
    }
}

/// A section's light layer.
#[derive(Debug)]
enum Light {
    /// No data stored: every block has this level.
    Uniform(u8),
    Data(Vec<u8>),
}

impl Light {
    fn read(tag: Option<&Tag>, missing: u8) -> Light {
        match tag {
            Some(Tag::ByteArray(bytes)) if bytes.len() == LIGHT_BYTES => {
                Light::Data(bytes.iter().map(|b| b.cast_unsigned()).collect())
            }
            _ => Light::Uniform(missing),
        }
    }

    fn get(&self, i: usize) -> u8 {
        match self {
            Light::Uniform(level) => *level,
            Light::Data(bytes) => {
                let byte = bytes.get(i / 2).copied().unwrap_or(0);
                if i.is_multiple_of(2) {
                    byte & 15
                } else {
                    byte >> 4
                }
            }
        }
    }
}

/// One block of a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// Interned block state.
    pub state: u32,
    /// Interned biome.
    pub biome: u32,
    /// Sky light, 0 to 15.
    pub sky: u8,
    /// Block light, 0 to 15.
    pub light: u8,
}

impl Chunk {
    /// Decodes a chunk record (a named root, uncompressed).
    pub fn decode(nbt: &[u8], names: &mut Names) -> Result<Chunk, Skip> {
        let mut input = nbt;
        let root = hybrid_nbt::read::read_named(&mut input, &mut Budget::record(nbt.len()))
            .map_err(|_| Skip::Broken)?;
        // `status` since 26.1, `Status` before.
        let status = root
            .get("status")
            .or_else(|| root.get("Status"))
            .and_then(Tag::as_str)
            .unwrap_or("");
        if status.trim_start_matches("minecraft:") != "full" {
            return Err(Skip::NotFull);
        }
        let int = |key: &str| {
            root.get(key)
                .and_then(Tag::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .ok_or(Skip::Broken)
        };
        let (x, z) = (int("xPos")?, int("zPos")?);
        let Some(Tag::List(list)) = root.get("sections") else {
            return Err(Skip::Broken);
        };
        let mut found: Vec<(i32, &Compound)> = list
            .0
            .iter()
            .filter_map(|t| {
                let c = t.as_compound()?;
                let y = i32::try_from(c.get("Y")?.as_i64()?).ok()?;
                Some((y, c))
            })
            .collect();
        found.sort_by_key(|&(y, _)| y);
        let (Some(&(bottom, _)), Some(&(top, _))) = (found.first(), found.last()) else {
            return Err(Skip::Broken);
        };
        let air = names.intern(AIR);
        let plains = names.intern(DEFAULT_BIOME);
        let mut sections = Vec::with_capacity(found.len());
        // Above the highest stored light every block sees the sky.
        let mut sky_above = 15;
        for y in (bottom..=top).rev() {
            let section = match found.iter().find(|&&(sy, _)| sy == y) {
                Some(&(_, c)) => Section::read(c, names, air, plains, sky_above)?,
                None => Section::empty(air, plains, sky_above),
            };
            if let Light::Data(_) = section.sky {
                // Below a stored layer without one, no data means darkness was not stored.
                sky_above = 0;
            }
            sections.push(section);
        }
        sections.reverse();
        Ok(Chunk {
            x,
            z,
            min_y: bottom.saturating_mul(16),
            sections,
        })
    }

    /// One past the highest block Y.
    pub fn max_y(&self) -> i32 {
        let height = i32::try_from(self.sections.len() * SIDE).unwrap_or(0);
        self.min_y.saturating_add(height)
    }

    /// The horizontal layer of blocks at `y`; `None` outside the chunk.
    pub fn layer(&self, y: i32) -> Option<Layer<'_>> {
        let dy = usize::try_from(y.checked_sub(self.min_y)?).ok()?;
        Some(Layer {
            section: self.sections.get(dy / SIDE)?,
            ly: dy % SIDE,
        })
    }
}

/// One horizontal layer of a chunk.
#[derive(Clone, Copy, Debug)]
pub struct Layer<'a> {
    section: &'a Section,
    /// Y inside the section.
    ly: usize,
}

impl Layer<'_> {
    /// Y inside its section (0 to 15).
    pub fn local_y(&self) -> usize {
        self.ly
    }

    /// The block shared by the whole section, when every block of it is the same.
    pub fn uniform(&self) -> Option<Block> {
        let s = self.section;
        match (&s.blocks.0[..], &s.biomes.0[..], &s.sky, &s.block) {
            ([state], [biome], Light::Uniform(sky), Light::Uniform(light)) => Some(Block {
                state: *state,
                biome: *biome,
                sky: *sky,
                light: *light,
            }),
            _ => None,
        }
    }

    /// The block at section-local `x`, `z` (0 to 15).
    pub fn block(&self, x: usize, z: usize) -> Block {
        let i = (self.ly * SIDE + z) * SIDE + x;
        let biome = if self.section.biomes.0.len() == VOLUME {
            i
        } else {
            ((self.ly / 4) * 4 + z / 4) * 4 + x / 4
        };
        Block {
            state: self.section.blocks.get(i),
            biome: self.section.biomes.get(biome),
            sky: self.section.sky.get(i),
            light: self.section.block.get(i),
        }
    }
}

impl Section {
    fn empty(air: u32, plains: u32, sky: u8) -> Section {
        Section {
            blocks: Packed::single(air),
            biomes: Packed::single(plains),
            sky: Light::Uniform(sky),
            block: Light::Uniform(0),
        }
    }

    fn read(
        c: &Compound,
        names: &mut Names,
        air: u32,
        plains: u32,
        sky_above: u8,
    ) -> Result<Section, Skip> {
        let blocks = match c.get("block_states") {
            None => Packed::single(air),
            tag => Packed::read(tag, &[VOLUME], 4, names, palette_block).ok_or(Skip::Broken)?,
        };
        let biomes = match c.get("biomes") {
            None => Packed::single(plains),
            tag => Packed::read(tag, &[VOLUME, BIOME_CELLS], 1, names, |t| {
                t.as_str().map(str::to_owned)
            })
            .ok_or(Skip::Broken)?,
        };
        Ok(Section {
            blocks,
            biomes,
            sky: Light::read(c.get("SkyLight"), sky_above),
            block: Light::read(c.get("BlockLight"), 0),
        })
    }
}

/// A block palette entry (the name, `{id, properties}` or before 26.1 `{Name, Properties}`) as
/// the client names block states: `minecraft:oak_stairs_STATE_{facing:north}{half:bottom}...`
/// with every property sorted by name, `minecraft:stone_STATE_` without properties, [`AIR`]
/// for air.
fn palette_block(tag: &Tag) -> Option<String> {
    // A default state is its name alone (since 26.1); in a list of mixed entries that name is
    // wrapped in a compound with one empty key.
    let (name, properties) = match tag {
        Tag::String(name) => (name.as_str(), None),
        Tag::Compound(c) => {
            let name = ["id", "Name", ""].iter().find_map(|key| c.get(key))?;
            let properties = c.get("properties").or_else(|| c.get("Properties"));
            (name.as_str()?, properties.and_then(Tag::as_compound))
        }
        _ => return None,
    };
    if matches!(
        name,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    ) {
        return Some(AIR.to_owned());
    }
    let mut props: Vec<(&str, &str)> = match properties {
        Some(p) => p
            .iter()
            .filter_map(|(k, v)| Some((k, v.as_str()?)))
            .collect(),
        None => Vec::new(),
    };
    props.sort_unstable();
    let mut out = String::with_capacity(name.len() + 7 + props.len() * 16);
    out.push_str(name);
    out.push_str("_STATE_");
    for (k, v) in props {
        out.push('{');
        out.push_str(k);
        out.push(':');
        out.push_str(v);
        out.push('}');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_nbt::List;

    /// The 26.4 record: default states by name, others as `{id, properties}`, a biome per block.
    #[test]
    fn decodes_the_current_chunk_format() {
        let palette = List(vec![
            Tag::String("minecraft:stone".into()),
            Tag::Compound(
                Compound::new()
                    .with("id", "minecraft:grass_block")
                    .with("properties", Compound::new().with("snowy", "true")),
            ),
        ]);
        // 4 bits per block, 1 bit per biome: only the block at x 1 of the bottom row differs.
        let mut blocks = vec![0i64; 256];
        blocks[0] = 1 << 4;
        let mut biomes = vec![0i64; 64];
        biomes[0] = 1 << 1;
        let biome_palette = List(vec![
            Tag::String("minecraft:plains".into()),
            Tag::String("minecraft:desert".into()),
        ]);
        let section = Compound::new()
            .with("Y", 0i8)
            .with(
                "block_states",
                Compound::new()
                    .with("palette", palette)
                    .with("data", blocks),
            )
            .with(
                "biomes",
                Compound::new()
                    .with("palette", biome_palette)
                    .with("data", biomes),
            );
        let root = Compound::new()
            .with("xPos", 0)
            .with("zPos", 0)
            .with("status", "minecraft:full")
            .with("sections", List(vec![Tag::Compound(section)]));
        let mut nbt = Vec::new();
        hybrid_nbt::write::write_named("", &root, &mut nbt).unwrap_or_default();
        let mut names = Names::default();
        let chunk = Chunk::decode(&nbt, &mut names).unwrap_or_else(|e| panic!("{e:?}"));
        let layer = chunk.layer(0).unwrap_or_else(|| panic!("no bottom layer"));
        let (grass, stone) = (layer.block(1, 0), layer.block(0, 0));
        assert_eq!(
            names.name(grass.state),
            "minecraft:grass_block_STATE_{snowy:true}"
        );
        assert_eq!(names.name(grass.biome), "minecraft:desert");
        assert_eq!(names.name(stone.state), "minecraft:stone_STATE_");
        assert_eq!(names.name(stone.biome), "minecraft:plains");
    }
}
