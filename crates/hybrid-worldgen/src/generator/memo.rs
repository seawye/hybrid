//! What a generator searched for on first use (spawn origin, stronghold rings), kept across
//! rebuilds of the generator and, encoded, across server starts.

use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::PluginDensity;
use hybrid_data::names;
use hybrid_datapack::LoadedPacks;

use super::TerrainGenerator;
use crate::structure::rings::{RingSearch, SearchControl};
use crate::structure::{StructurePlacement, StructureState};

/// Start of an encoded memo; the last byte is the format version.
const MAGIC: &[u8; 8] = b"SSMEMO\0\x02";

/// What a generator searched for on first use. A generator built again for the same world
/// takes it over ([`TerrainGenerator::restore`]) instead of searching again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerrainMemo {
    origin: Option<ChunkPos>,
    /// The ring positions of concentric rings placements found so far, by structure set.
    rings: Vec<(usize, Vec<Option<ChunkPos>>)>,
}

impl TerrainMemo {
    /// How many ring positions it holds.
    pub fn rings_found(&self) -> usize {
        self.rings.iter().flat_map(|(_, p)| p).flatten().count()
    }

    /// Adds what `other`, of the same generator, found.
    pub fn merge(&mut self, other: Self) {
        self.origin = self.origin.or(other.origin);
        for (index, positions) in other.rings {
            match self.rings.iter_mut().find(|(i, _)| *i == index) {
                Some((_, own)) if own.len() == positions.len() => {
                    for (own, other) in own.iter_mut().zip(positions) {
                        *own = own.or(other);
                    }
                }
                Some(_) => {}
                None => self.rings.push((index, positions)),
            }
        }
    }

    /// The memo as bytes, tagged with `key` (what identifies the generator: seed, packs,
    /// dimension); [`Self::decode`] gives it back only for the same key.
    pub fn encode(&self, key: u64) -> Vec<u8> {
        let positions: usize = self.rings.iter().map(|(_, p)| p.len()).sum();
        let mut out = Vec::with_capacity(32 + 8 * self.rings.len() + 9 * positions);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&key.to_le_bytes());
        push_position(&mut out, self.origin);
        push_len(&mut out, self.rings.len());
        for (index, positions) in &self.rings {
            push_len(&mut out, *index);
            push_len(&mut out, positions.len());
            for &position in positions {
                push_position(&mut out, position);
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
        let mut origin = None;
        r.position(&mut origin)?;
        let sets = r.len()?;
        let mut rings = Vec::new();
        for _ in 0..sets {
            let index = r.len()?;
            let count = r.len()?;
            if r.0.len() < count.checked_mul(9)? {
                return None;
            }
            let mut positions = vec![None; count];
            for position in &mut positions {
                r.position(position)?;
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
/// code's version, the biome ids and tags in registry order, every registry the searches
/// read and the plugin density functions `densities` in the place of some of them. `None` when
/// one of those has no key ([`PluginDensity::key`]): nothing tells whether it still computes
/// the same at the next start.
pub fn memo_key(
    packs: &LoadedPacks,
    generator: &serde_json::Value,
    seed: i64,
    min_y: i32,
    height: i32,
    densities: &[PluginDensity],
) -> Option<u64> {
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
    for density in densities {
        put(density.target.as_bytes());
        put(density.function.as_bytes());
        put(&density.key?.to_le_bytes());
        put(&density.min.to_le_bytes());
        put(&density.max.to_le_bytes());
        put(&[density.axes, u8::from(density.wraps)]);
    }
    Some(twox_hash::XxHash3_64::oneshot(&data))
}

fn push_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_le_bytes());
}

/// A position in 9 bytes: whether it is known, x and z.
fn push_position(out: &mut Vec<u8>, position: Option<ChunkPos>) {
    let ChunkPos { x, z } = position.unwrap_or(ChunkPos::new(0, 0));
    out.push(u8::from(position.is_some()));
    out.extend_from_slice(&x.to_le_bytes());
    out.extend_from_slice(&z.to_le_bytes());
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

    /// Reads what [`push_position`] wrote into `position`; `None` if it is nothing of that.
    fn position(&mut self, position: &mut Option<ChunkPos>) -> Option<()> {
        let known = self.take(1)?;
        let read = ChunkPos::new(self.i32()?, self.i32()?);
        *position = match known {
            [0] => None,
            [1] => Some(read),
            _ => return None,
        };
        Some(())
    }

    fn len(&mut self) -> Option<usize> {
        self.array()
            .map(u32::from_le_bytes)
            .and_then(|n| usize::try_from(n).ok())
    }
}

impl TerrainGenerator {
    /// Whether plugin density functions compute a part of it, so sampling its climate can take
    /// long.
    pub fn samples_plugins(&self) -> bool {
        !self.program.externals().is_empty()
    }

    /// What ends its ring searches.
    pub fn search_control(&self) -> &SearchControl {
        &self.search_control
    }

    /// Shares `control` with the generators built for the same world before.
    pub fn set_search_control(&mut self, control: Arc<SearchControl>) {
        self.search_control = control;
    }

    /// `ChunkGeneratorStructureState.ensureStructuresGenerated`: searches the ring positions of
    /// every concentric placement the generator can place (strongholds) at a low OS priority,
    /// until they are found or the world stops. Vanilla starts this when the level loads.
    pub fn prepare_structures(&self) {
        let state = StructureState::new(self);
        for &set in self.structures.possible_sets() {
            if let StructurePlacement::ConcentricRings { rings, .. } =
                &self.structures.set(set).placement
            {
                state.search_rings(rings, true);
            }
        }
    }

    /// What this generator has searched for so far.
    pub fn memo(&self) -> TerrainMemo {
        let state = StructureState::new(self);
        let sets = self.structures.sets().iter().enumerate();
        let rings = sets.filter_map(|(index, set)| match &set.placement {
            StructurePlacement::ConcentricRings { rings, .. } => {
                let searches = state.ring_searches(rings);
                let positions: Vec<_> = searches.iter().map(RingSearch::found).collect();
                positions
                    .iter()
                    .any(Option::is_some)
                    .then_some((index, positions))
            }
            _ => None,
        });
        TerrainMemo {
            origin: self.origin.get().copied(),
            rings: rings.collect(),
        }
    }

    /// Takes over what a generator of the same packs, dimension and seed has searched for.
    pub fn restore(&self, memo: &TerrainMemo) {
        if let Some(origin) = memo.origin {
            let _ = self.origin.set(origin);
        }
        let state = StructureState::new(self);
        for (index, positions) in &memo.rings {
            if let Some(StructurePlacement::ConcentricRings { rings, .. }) =
                self.structures.sets().get(*index).map(|set| &set.placement)
            {
                let searches = state.ring_searches(rings);
                if searches.len() == positions.len() {
                    for (search, position) in searches.iter().zip(positions) {
                        if let Some(position) = position {
                            search.restore(*position);
                        }
                    }
                }
            }
        }
    }

    /// Whether [`Self::prepare_structures`] has nothing left to search.
    pub fn structures_prepared(&self) -> bool {
        let state = StructureState::new(self);
        let mut sets = self.structures.possible_sets().iter();
        sets.all(|&set| match &self.structures.set(set).placement {
            StructurePlacement::ConcentricRings { rings, .. } => state
                .ring_searches(rings)
                .iter()
                .all(|search| search.found().is_some()),
            _ => true,
        })
    }
}
