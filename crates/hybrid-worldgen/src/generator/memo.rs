//! What a generator searched for on first use (spawn origin, stronghold rings), kept across
//! rebuilds of the generator and, encoded, across server starts.

use hybrid_base::ChunkPos;
use hybrid_data::names;
use hybrid_datapack::LoadedPacks;

use super::TerrainGenerator;
use crate::structure::StructurePlacement;

/// Start of an encoded memo; the last byte is the format version.
const MAGIC: &[u8; 8] = b"SSMEMO\0\x01";

/// What a generator searched for on first use. A generator built again for the same world
/// takes it over ([`TerrainGenerator::restore`]) instead of searching again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerrainMemo {
    origin: Option<ChunkPos>,
    /// The ring positions of concentric rings placements, by structure set.
    rings: Vec<(usize, Vec<ChunkPos>)>,
}

impl TerrainMemo {
    /// Whether it holds ring positions.
    pub fn has_rings(&self) -> bool {
        !self.rings.is_empty()
    }

    /// The memo as bytes, tagged with `key` (what identifies the generator: seed, packs,
    /// dimension); [`Self::decode`] gives it back only for the same key.
    pub fn encode(&self, key: u64) -> Vec<u8> {
        let positions: usize = self.rings.iter().map(|(_, p)| p.len()).sum();
        let mut out = Vec::with_capacity(32 + 8 * self.rings.len() + 8 * positions);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&key.to_le_bytes());
        let origin = self.origin.map_or([0; 9], |o| {
            let mut b = [1; 9];
            b[1..5].copy_from_slice(&o.x.to_le_bytes());
            b[5..].copy_from_slice(&o.z.to_le_bytes());
            b
        });
        out.extend_from_slice(&origin);
        push_len(&mut out, self.rings.len());
        for (index, positions) in &self.rings {
            push_len(&mut out, *index);
            push_len(&mut out, positions.len());
            for pos in positions {
                out.extend_from_slice(&pos.x.to_le_bytes());
                out.extend_from_slice(&pos.z.to_le_bytes());
            }
        }
        out
    }

    /// The memo [`Self::encode`] made with the same `key`; `None` for anything else.
    pub fn decode(bytes: &[u8], key: u64) -> Option<Self> {
        let mut r = Reader(bytes);
        if r.take(8)? != MAGIC || r.u64()? != key {
            return None;
        }
        let origin = match r.take(1)? {
            [0] => {
                r.take(8)?;
                None
            }
            [1] => Some(ChunkPos::new(r.i32()?, r.i32()?)),
            _ => return None,
        };
        let sets = r.len()?;
        let mut rings = Vec::new();
        for _ in 0..sets {
            let index = r.len()?;
            let count = r.len()?;
            if r.0.len() < count.checked_mul(8)? {
                return None;
            }
            let mut positions = Vec::with_capacity(count);
            for _ in 0..count {
                positions.push(ChunkPos::new(r.i32()?, r.i32()?));
            }
            rings.push((index, positions));
        }
        r.0.is_empty().then_some(Self { origin, rings })
    }
}

/// The registries whose contents the searches depend on: the climate (noise router, noises,
/// biome parameter lists) and the structure sets and structures (placements, preferred and
/// allowed biomes).
const MEMO_REGISTRIES: [&str; 6] = [
    names::registry::WORLDGEN_NOISE_SETTINGS,
    names::registry::WORLDGEN_DENSITY_FUNCTION,
    names::registry::WORLDGEN_NOISE,
    names::registry::WORLDGEN_MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST,
    names::registry::WORLDGEN_STRUCTURE_SET,
    names::registry::WORLDGEN_STRUCTURE,
];

/// The key of a generator's memo ([`TerrainMemo::encode`]): `generator` is the dimension's
/// generator JSON (type, settings, biome source), hashed with the seed, the height, this
/// code's version, the biome ids and tags in registry order and every registry the searches
/// read.
pub fn memo_key(
    packs: &LoadedPacks,
    generator: &serde_json::Value,
    seed: i64,
    min_y: i32,
    height: i32,
) -> u64 {
    let mut data = Vec::new();
    let mut put = |bytes: &[u8]| {
        data.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        data.extend_from_slice(bytes);
    };
    put(MAGIC);
    put(env!("CARGO_PKG_VERSION").as_bytes());
    put(&seed.to_le_bytes());
    put(&min_y.to_le_bytes());
    put(&height.to_le_bytes());
    put(generator.to_string().as_bytes());
    if let Some(biomes) = packs.registry(names::registry::WORLDGEN_BIOME) {
        for entry in biomes.entries() {
            put(entry.id.as_bytes());
        }
    }
    for (tag, ids) in packs
        .tags(names::registry::WORLDGEN_BIOME)
        .into_iter()
        .flatten()
    {
        put(tag.as_bytes());
        for id in ids {
            put(id.as_bytes());
        }
    }
    for name in MEMO_REGISTRIES {
        for entry in packs.registry(name).map_or(&[][..], |r| r.entries()) {
            put(entry.id.as_bytes());
            put(entry.json.get().as_bytes());
        }
    }
    twox_hash::XxHash3_64::oneshot(&data)
}

fn push_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_le_bytes());
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }

    fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    fn len(&mut self) -> Option<usize> {
        self.array()
            .map(u32::from_le_bytes)
            .and_then(|n| usize::try_from(n).ok())
    }
}

impl TerrainGenerator {
    /// What this generator has searched for so far.
    pub fn memo(&self) -> TerrainMemo {
        let rings = self.structures.sets().iter().enumerate();
        TerrainMemo {
            origin: self.origin.get().copied(),
            rings: rings
                .filter_map(|(index, set)| match &set.placement {
                    StructurePlacement::ConcentricRings { rings, .. } => {
                        Some((index, rings.positions.get()?.clone()))
                    }
                    _ => None,
                })
                .collect(),
        }
    }

    /// Takes over what a generator of the same packs, dimension and seed has searched for.
    pub fn restore(&self, memo: &TerrainMemo) {
        if let Some(origin) = memo.origin {
            let _ = self.origin.set(origin);
        }
        for (index, positions) in &memo.rings {
            if let Some(StructurePlacement::ConcentricRings { rings, .. }) =
                self.structures.sets().get(*index).map(|set| &set.placement)
            {
                let _ = rings.positions.set(positions.clone());
            }
        }
    }
}
