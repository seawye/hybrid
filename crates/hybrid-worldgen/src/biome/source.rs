//! `BiomeSource` (`MultiNoiseBiomeSource`, `FixedBiomeSource`, `TheEndBiomeSource`), its
//! resolvers (`BiomeResolver`, `createResolver`, `createUncachedResolver`,
//! `createResolverForChunk`) and the biome step of chunk generation
//! (`ChunkGenerator.doCreateBiomes`, `ChunkAccess`/`LevelChunkSection.fillBiomesFromNoise`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_chunk::{BiomeId, Biomes, PalettedContainer, Strategy};
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, qualify};
use hybrid_datapack::LoadedPacks;
use serde_json::Value;

use super::BiomeRegistry;
use super::climate::{
    ClimateCache, ClimateSampler, ColumnSearch, ParameterList, ParameterPoint, SearchCache,
    quantize_coord, target,
};
use super::preset::Preset;
use crate::Error;
use crate::density::{Program, SamplerContext};
use crate::proto::ProtoChunk;
use crate::volume::DensityVolume;

/// The parameter list registry (`worldgen/multi_noise_biome_source_parameter_list`).
const PARAMETER_LIST_REGISTRY: &str =
    names::registry::WORLDGEN_MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST;

/// `BiomeResolver`: the noise biome at quart coordinates.
///
/// Implemented by the resolvers of [`BiomeSource`] and by every
/// `FnMut(quart_x, quart_y, quart_z) -> BiomeId` closure (e.g. a lookup in generated chunks).
pub trait BiomeResolver {
    /// `getNoiseBiome(quartX, quartY, quartZ)`.
    fn noise_biome(&mut self, quart_x: i32, quart_y: i32, quart_z: i32) -> BiomeId;
}

impl<F: FnMut(i32, i32, i32) -> BiomeId> BiomeResolver for F {
    #[inline]
    fn noise_biome(&mut self, quart_x: i32, quart_y: i32, quart_z: i32) -> BiomeId {
        self(quart_x, quart_y, quart_z)
    }
}

/// `CheckerboardColumnBiomeSource.getNoiseBiome`'s index:
/// `floorMod((quartX >> bitShift) + (quartZ >> bitShift), size)` (`len` > 0).
fn checkerboard_index(quart_x: i32, quart_z: i32, shift: u32, len: usize) -> usize {
    // Java `int >> shift` masks the shift to 5 bits.
    let column = (quart_x >> (shift & 31)).wrapping_add(quart_z >> (shift & 31));
    let len = i32::try_from(len).unwrap_or(i32::MAX);
    usize::try_from(column.rem_euclid(len)).unwrap_or(0)
}

/// The five biomes of `TheEndBiomeSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndBiomes {
    pub end: BiomeId,
    pub highlands: BiomeId,
    pub midlands: BiomeId,
    pub islands: BiomeId,
    pub barrens: BiomeId,
}

/// A dimension's biome source (`BiomeSource`).
#[derive(Debug)]
pub enum BiomeSource {
    /// `minecraft:fixed`: one biome everywhere.
    Fixed(BiomeId),
    /// `minecraft:multi_noise`: the closest climate region (a preset or a direct list).
    MultiNoise(ParameterList<BiomeId>),
    /// `minecraft:the_end`: the central island and the erosion-based outer islands.
    TheEnd(EndBiomes),
    /// `minecraft:checkerboard` (`CheckerboardColumnBiomeSource`): columns of `1 << shift`
    /// quarts cycling through the biomes.
    Checkerboard { biomes: Vec<BiomeId>, shift: u32 },
}

impl BiomeSource {
    /// Parses a `biome_source` object of a chunk generator (`BiomeSource.CODEC`).
    pub fn from_json(
        json: &Value,
        packs: &LoadedPacks,
        biomes: &BiomeRegistry,
    ) -> Result<Self, Error> {
        let kind = json
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::new("biome source: type missing"))?;
        match kind.strip_prefix("minecraft:").unwrap_or(kind) {
            "fixed" => {
                let biome = json
                    .get("biome")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::new("fixed biome source: biome missing"))?;
                Ok(Self::Fixed(biomes.require(biome)?))
            }
            "the_end" => Ok(Self::TheEnd(EndBiomes {
                end: biomes.require(names::worldgen::biome::THE_END)?,
                highlands: biomes.require(names::worldgen::biome::END_HIGHLANDS)?,
                midlands: biomes.require(names::worldgen::biome::END_MIDLANDS)?,
                islands: biomes.require(names::worldgen::biome::SMALL_END_ISLANDS)?,
                barrens: biomes.require(names::worldgen::biome::END_BARRENS)?,
            })),
            "multi_noise" => {
                if let Some(preset) = json.get("preset") {
                    Self::from_preset(preset_of(preset, packs)?, biomes)
                } else {
                    let list = json
                        .get("biomes")
                        .and_then(Value::as_array)
                        .filter(|l| !l.is_empty())
                        .ok_or_else(|| Error::new("multi noise biome source: no biomes"))?;
                    let values =
                        list.iter()
                            .map(|entry| {
                                let biome = entry.get("biome").and_then(Value::as_str).ok_or_else(
                                    || Error::new("multi noise entry: biome missing"),
                                )?;
                                let point = ParameterPoint::from_json(
                                    entry.get("parameters").unwrap_or(&Value::Null),
                                )?;
                                Ok((point, biomes.require(biome)?))
                            })
                            .collect::<Result<Vec<_>, Error>>()?;
                    Ok(Self::MultiNoise(ParameterList::new(values)?))
                }
            }
            "checkerboard" => {
                let names = match json.get("biomes") {
                    Some(Value::String(s)) => match HolderSetRef::parse(s) {
                        HolderSetRef::Tag(tag) => packs
                            .tags(names::registry::WORLDGEN_BIOME)
                            .and_then(|t| t.get(&*tag))
                            .cloned()
                            .ok_or_else(|| Error::new(format!("unknown biome tag #{tag}")))?,
                        HolderSetRef::Id(id) => vec![id.into_owned()],
                    },
                    Some(Value::Array(a)) => a
                        .iter()
                        .map(|v| {
                            v.as_str()
                                .map(|s| qualify(s).into_owned())
                                .ok_or_else(|| Error::new("checkerboard: invalid biome"))
                        })
                        .collect::<Result<_, _>>()?,
                    _ => return Err(Error::new("checkerboard biome source: biomes missing")),
                };
                let biomes = names
                    .iter()
                    .map(|n| biomes.require(n))
                    .collect::<Result<Vec<_>, _>>()?;
                if biomes.is_empty() {
                    return Err(Error::new("checkerboard biome source: no biomes"));
                }
                let scale = json.get("scale").map_or(Some(2), Value::as_u64);
                let scale = scale
                    .filter(|s| *s <= 62)
                    .ok_or_else(|| Error::new("checkerboard biome source: scale not in 0..=62"))?;
                Ok(Self::Checkerboard {
                    biomes,
                    shift: scale as u32 + 2,
                })
            }
            other => Err(Error::new(format!("unsupported biome source {other}"))),
        }
    }

    /// `MultiNoiseBiomeSource.createFromPreset(preset)` with the biomes of `biomes`.
    pub fn from_preset(preset: Preset, biomes: &BiomeRegistry) -> Result<Self, Error> {
        let values = preset
            .entries()
            .into_iter()
            .map(|(point, name)| Ok((point, biomes.require(&name)?)))
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Self::MultiNoise(ParameterList::new(values)?))
    }

    /// `possibleBiomes()`: every biome the source can return, distinct, in first-seen order.
    pub fn possible_biomes(&self) -> Vec<BiomeId> {
        let all: Vec<BiomeId> = match self {
            Self::Fixed(b) => vec![*b],
            Self::MultiNoise(list) => list.values().iter().map(|v| v.1).collect(),
            Self::TheEnd(e) => vec![e.end, e.highlands, e.midlands, e.islands, e.barrens],
            Self::Checkerboard { biomes, .. } => biomes.clone(),
        };
        let mut out = Vec::new();
        for b in all {
            if !out.contains(&b) {
                out.push(b);
            }
        }
        out
    }

    /// `createResolver(sampler)` with a sampler context of the caller's choice.
    pub fn create_resolver<'a>(
        &'a self,
        program: &'a Program,
        sampler: &'a ClimateSampler,
        ctx: SamplerContext,
    ) -> Resolver<'a> {
        Resolver {
            source: self,
            program,
            sampler,
            ctx,
            cache: SearchCache::default(),
        }
    }

    /// `createUncachedResolver(randomState)`: a resolver with an uncaching context, as the
    /// carvers use it.
    pub fn create_uncached_resolver<'a>(
        &'a self,
        program: &'a Program,
        sampler: &'a ClimateSampler,
    ) -> Resolver<'a> {
        self.create_resolver(program, sampler, SamplerContext::new(false))
    }

    /// `createCachingResolver(randomState)`.
    pub fn create_caching_resolver<'a>(
        &'a self,
        program: &'a Program,
        sampler: &'a ClimateSampler,
    ) -> Resolver<'a> {
        self.create_resolver(program, sampler, SamplerContext::new(true))
    }

    /// The noise biomes of the `size` (x, z) quarts from `min_quart`, row by row (z outer, x
    /// inner), as one `createCachingResolver` answers them in that order (`findBiomeHorizontal`'s
    /// scan of a whole square; a scan in several calls passes the same `cache`). The multi-noise
    /// source samples the six climate functions over the rows at once (the values of
    /// `sampleValue` at each quart), then searches each quart's target in that order.
    pub fn noise_biomes_rows(
        &self,
        program: &Program,
        sampler: &ClimateSampler,
        min_quart: (i32, i32, i32),
        size: (i32, i32),
        cache: &mut SearchCache,
    ) -> Vec<BiomeId> {
        let (min_x, quart_y, min_z) = min_quart;
        let (columns, rows) = size;
        let mut out = Vec::with_capacity((columns.max(0) * rows.max(0)) as usize);
        let Self::MultiNoise(list) = self else {
            let mut resolver = self.create_caching_resolver(program, sampler);
            for quart_z in min_z..min_z + rows {
                for quart_x in min_x..min_x + columns {
                    out.push(resolver.noise_biome(quart_x, quart_y, quart_z));
                }
            }
            return out;
        };
        let volume = DensityVolume::with_step(
            columns,
            1,
            rows,
            min_x << 2,
            quart_y << 2,
            min_z << 2,
            4,
            4,
            4,
        );
        let mut ctx = SamplerContext::new(true);
        let buffers = sampler.functions().map(|f| {
            let mut buffer = vec![0.0f32; volume.len()];
            program.sample_volume(&mut ctx, f, &mut buffer, &volume);
            buffer
        });
        for row in 0..rows {
            for column in 0..columns {
                let index = volume.index(column, 0, row);
                let [temperature, humidity, continents, erosion, depth, ridges] =
                    buffers.each_ref().map(|buffer| buffer[index]);
                let point = target(temperature, humidity, continents, erosion, depth, ridges);
                out.push(*list.find_value(&point, cache));
            }
        }
        out
    }

    /// `createResolverForChunk(sampler, minQuart..., quartSize...)`: the multi-noise source
    /// samples the six climate functions over the whole quart grid first (`sampleVolume`, in
    /// `Climate.Sampler` order), then answers per quart from the buffers; the other sources
    /// resolve per quart.
    pub fn create_resolver_for_chunk<'a>(
        &'a self,
        program: &'a Program,
        sampler: &'a ClimateSampler,
        mut ctx: SamplerContext,
        min_quart: (i32, i32, i32),
        quart_size: (i32, i32, i32),
    ) -> ChunkResolver<'a> {
        let Self::MultiNoise(list) = self else {
            return ChunkResolver::PerQuart(self.create_resolver(program, sampler, ctx));
        };
        let volume = DensityVolume::with_step(
            quart_size.0,
            quart_size.1,
            quart_size.2,
            min_quart.0 << 2,
            min_quart.1 << 2,
            min_quart.2 << 2,
            4,
            4,
            4,
        );
        let buffers = sampler.functions().map(|f| {
            let mut buffer = vec![0.0f32; volume.len()];
            program.sample_volume(&mut ctx, f, &mut buffer, &volume);
            buffer
        });
        ChunkResolver::Sampled(SampledResolver {
            list,
            columns: vec![None; (volume.size_x * volume.size_z) as usize],
            volume,
            min_quart,
            buffers,
            cache: SearchCache::default(),
            last_column: 0,
        })
    }

    /// `ChunkGenerator.doCreateBiomes`: fills every noise biome of `chunk` from this source
    /// (with a caching sampler context), through `blender` if old chunks are around (the
    /// below-zero retrogen decoration is the identity for newly generated chunks).
    pub fn create_biomes(
        &self,
        chunk: &mut ProtoChunk,
        program: &Program,
        sampler: &ClimateSampler,
        blender: Option<&crate::blending::Blender>,
    ) {
        let pos = chunk.pos();
        let min_quart = (pos.x << 2, chunk.min_y() >> 2, pos.z << 2);
        let quart_size = (4, chunk.height() >> 2, 4);
        let mut resolver = self.create_resolver_for_chunk(
            program,
            sampler,
            SamplerContext::new(true),
            min_quart,
            quart_size,
        );
        match blender {
            // `blender.getBiomeResolver(resolver)`.
            Some(blender) => fill_biomes_from_noise(chunk, &mut |x, y, z| {
                blender
                    .blend_biome(x, y, z)
                    .unwrap_or_else(|| resolver.noise_biome(x, y, z))
            }),
            None => match &mut resolver {
                ChunkResolver::Sampled(sampled) => sampled.fill(chunk),
                ChunkResolver::PerQuart(resolver) => fill_biomes_from_noise(chunk, resolver),
            },
        }
    }

    /// `getNoiseBiome(quartX, quartY, quartZ)` through `sampler` with the caller's search cache.
    fn noise_biome(
        &self,
        program: &Program,
        sampler: &ClimateSampler,
        ctx: &mut SamplerContext,
        cache: &mut SearchCache,
        quart: (i32, i32, i32),
    ) -> BiomeId {
        let (quart_x, quart_y, quart_z) = quart;
        match self {
            Self::Fixed(biome) => *biome,
            Self::Checkerboard { biomes, shift } => {
                biomes[checkerboard_index(quart_x, quart_z, *shift, biomes.len())]
            }
            Self::MultiNoise(list) => {
                let target = sampler.sample(program, ctx, quart_x, quart_y, quart_z);
                *list.find_value(&target, cache)
            }
            Self::TheEnd(biomes) => {
                let (block_x, block_y, block_z) = (quart_x << 2, quart_y << 2, quart_z << 2);
                let (chunk_x, chunk_z) = (block_x >> 4, block_z >> 4);
                let (cx, cz) = (i64::from(chunk_x), i64::from(chunk_z));
                if cx * cx + cz * cz <= 4096 {
                    return biomes.end;
                }
                let weird_x = chunk_x.wrapping_mul(2).wrapping_add(1).wrapping_mul(8);
                let weird_z = chunk_z.wrapping_mul(2).wrapping_add(1).wrapping_mul(8);
                let height = f64::from(program.sample_value(
                    ctx,
                    sampler.erosion,
                    weird_x,
                    block_y,
                    weird_z,
                ));
                if height > 0.25 {
                    biomes.highlands
                } else if height >= -0.0625 {
                    biomes.midlands
                } else if height < -0.21875 {
                    biomes.islands
                } else {
                    biomes.barrens
                }
            }
        }
    }
}

/// The preset of a `preset` field: a parameter list registry id or an inline
/// `{"preset": ...}` (`MultiNoiseBiomeSourceParameterList.CODEC`).
fn preset_of(json: &Value, packs: &LoadedPacks) -> Result<Preset, Error> {
    let inline;
    let entry = match json {
        Value::String(id) => {
            let entry = packs
                .registry(PARAMETER_LIST_REGISTRY)
                .and_then(|r| r.get(id))
                .ok_or_else(|| Error::new(format!("unknown parameter list {id}")))?;
            inline = serde_json::from_str::<Value>(entry.json.get())
                .map_err(|e| Error::new(format!("parameter list {id}: {e}")))?;
            &inline
        }
        other => other,
    };
    let name = entry
        .get("preset")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::new("parameter list: preset missing"))?;
    Preset::by_id(name).ok_or_else(|| Error::new(format!("Unknown preset: {name}")))
}

/// A resolver of a [`BiomeSource`] that samples the climate per quart (`createResolver`).
///
/// It owns its sampler context and its R-tree [`SearchCache`].
#[derive(Debug)]
pub struct Resolver<'a> {
    source: &'a BiomeSource,
    program: &'a Program,
    sampler: &'a ClimateSampler,
    ctx: SamplerContext,
    cache: SearchCache,
}

impl Resolver<'_> {
    /// `getNoiseBiome(quartX, 0, quartZ)` with the climate of the column taken from `climates`
    /// (sampled and stored there on a miss). The climate is a pure function of the position,
    /// so the result, and the search cache state it leaves, equal [`BiomeResolver::noise_biome`].
    pub fn noise_biome_at_zero(
        &mut self,
        quart_x: i32,
        quart_z: i32,
        climates: &ClimateCache,
    ) -> BiomeId {
        let BiomeSource::MultiNoise(list) = self.source else {
            return self.noise_biome(quart_x, 0, quart_z);
        };
        let (sampler, program, ctx) = (self.sampler, self.program, &mut self.ctx);
        let index = climates.search_at(
            quart_x,
            quart_z,
            self.cache.0,
            || sampler.sample(program, ctx, quart_x, 0, quart_z),
            |target, hint| list.search_index(target, hint),
        );
        self.cache.0 = Some(index);
        *list.value_at(index)
    }
}

impl BiomeResolver for Resolver<'_> {
    #[inline]
    fn noise_biome(&mut self, quart_x: i32, quart_y: i32, quart_z: i32) -> BiomeId {
        self.source.noise_biome(
            self.program,
            self.sampler,
            &mut self.ctx,
            &mut self.cache,
            (quart_x, quart_y, quart_z),
        )
    }
}

/// The multi-noise resolver of `createResolverForChunk`: climate buffers over the chunk's quarts.
#[derive(Debug)]
pub struct SampledResolver<'a> {
    list: &'a ParameterList<BiomeId>,
    volume: DensityVolume,
    min_quart: (i32, i32, i32),
    /// Temperature, vegetation, continents, erosion, depth, ridges.
    buffers: [Vec<f32>; 6],
    cache: SearchCache,
    /// Per (x, z) column of the grid: its column search, made at its first quart, with the
    /// raw bits of that quart's climate values other than depth.
    columns: Vec<Option<([u32; 5], ColumnSearch)>>,
    /// The column whose search was made last, the start of the next one.
    last_column: usize,
}

impl BiomeResolver for SampledResolver<'_> {
    /// Only quarts inside the sampled grid are valid (Vanilla indexes its buffers unchecked).
    #[inline]
    fn noise_biome(&mut self, quart_x: i32, quart_y: i32, quart_z: i32) -> BiomeId {
        let index = self.volume.index(
            quart_x - self.min_quart.0,
            quart_y - self.min_quart.1,
            quart_z - self.min_quart.2,
        );
        let [t, h, c, e, d, w] = &self.buffers;
        // The quarts of a column usually differ only in depth: one search per column then
        // answers them all, with the results of the tree search per quart. Equal climate
        // values quantize equally: then only the depth is quantized.
        let raw = [t[index], h[index], c[index], e[index], w[index]].map(f32::to_bits);
        let column = ((quart_x - self.min_quart.0)
            + (quart_z - self.min_quart.2) * self.volume.size_x) as usize;
        if let Some((key, search)) = &mut self.columns[column]
            && *key == raw
            && let Some(found) =
                self.list
                    .search_in_column_at(search, quantize_coord(d[index]), &mut self.cache)
        {
            return *self.list.value_at(found);
        }
        let target = target(t[index], h[index], c[index], e[index], d[index], w[index]);
        if self.columns[column].is_none() {
            let near = self.columns[self.last_column]
                .as_ref()
                .map(|(_, near)| near);
            if let Some(search) = self.list.column_search(&target, near) {
                self.columns[column] = Some((raw, search));
                self.last_column = column;
            }
        }
        if let Some((_, search)) = &mut self.columns[column]
            && let Some(found) = self.list.search_in_column(search, &target, &mut self.cache)
        {
            return *self.list.value_at(found);
        }
        *self.list.find_value(&target, &mut self.cache)
    }
}

impl SampledResolver<'_> {
    /// [`fill_biomes_from_noise`] of the chunk whose quarts the resolver sampled, with the
    /// closest entries of each column worked out column by column first: the same searches
    /// with the same results and search cache states as quart by quart.
    fn fill(&mut self, chunk: &mut ProtoChunk) {
        const NONE: (i64, i64, u32) = (0, 0, u32::MAX);
        let pos = chunk.pos();
        let sections = chunk.biome_sections().len();
        let volume = self.volume;
        if self.min_quart != (pos.x << 2, chunk.min_y() >> 2, pos.z << 2)
            || (volume.size_x, volume.size_z) != (4, 4)
            || volume.size_y as usize != sections * 4
        {
            fill_biomes_from_noise(chunk, self);
            return;
        }
        let height = volume.size_y as usize;
        // Per column (x + 4 z) and quart height: the quantized depth and the column's closest
        // entry as `(depth, distance, entry)`, if the quart's climate is the column's apart
        // from depth (`u32::MAX`: not).
        let mut closest = Vec::with_capacity(16 * height);
        let [t, h, c, e, d, w] = &self.buffers;
        let raw = |i: usize| [t[i], h[i], c[i], e[i], w[i]].map(f32::to_bits);
        for column in 0..16 {
            let (x, z) = (column as i32 & 3, column as i32 >> 2);
            // The column's search is made at its first quart, the bottom one.
            let first = volume.index(x, 0, z);
            let key = raw(first);
            let target = target(t[first], h[first], c[first], e[first], d[first], w[first]);
            let near = self.columns[self.last_column]
                .as_ref()
                .map(|(_, near)| near);
            let Some(search) = self.list.column_search(&target, near) else {
                closest.resize(closest.len() + height, NONE);
                continue;
            };
            self.columns[column] = Some((key, search));
            self.last_column = column;
            closest.extend((0..volume.size_y).map(|y| {
                let i = volume.index(x, y, z);
                if raw(i) != key {
                    return NONE;
                }
                let depth = quantize_coord(d[i]);
                self.list
                    .column_closest(&search, depth)
                    .map_or(NONE, |(distance, entry)| (depth, distance, entry))
            }));
        }
        let (min_x, min_z) = (self.min_quart.0, self.min_quart.2);
        let min_y = self.min_quart.1;
        fill_noise_sections(chunk, |qx, qy, qz| {
            let column = ((qx - min_x) + (qz - min_z) * 4) as usize;
            let (depth, distance, entry) = closest[column * height + (qy - min_y) as usize];
            if entry != u32::MAX
                && let Some((_, search)) = &mut self.columns[column]
            {
                let index =
                    self.list
                        .settle_in_column(search, depth, (distance, entry), &mut self.cache);
                return *self.list.value_at(index);
            }
            self.noise_biome(qx, qy, qz)
        });
    }
}

/// The resolver `createResolverForChunk` returns.
#[derive(Debug)]
pub enum ChunkResolver<'a> {
    /// Multi-noise: pre-sampled climate buffers.
    Sampled(SampledResolver<'a>),
    /// Other sources: `createResolver(sampler)`.
    PerQuart(Resolver<'a>),
}

impl BiomeResolver for ChunkResolver<'_> {
    #[inline]
    fn noise_biome(&mut self, quart_x: i32, quart_y: i32, quart_z: i32) -> BiomeId {
        match self {
            Self::Sampled(r) => r.noise_biome(quart_x, quart_y, quart_z),
            Self::PerQuart(r) => r.noise_biome(quart_x, quart_y, quart_z),
        }
    }
}

/// `ChunkAccess.fillBiomesFromNoise(resolver)`: every section bottom to top, each in
/// `LevelChunkSection.fillBiomesFromNoise` order (x, then y, then z innermost). The order is
/// part of the result, as it drives the R-tree search cache.
pub fn fill_biomes_from_noise(chunk: &mut ProtoChunk, resolver: &mut impl BiomeResolver) {
    fill_noise_sections(chunk, |qx, qy, qz| resolver.noise_biome(qx, qy, qz));
}

/// [`fill_biomes_from_noise`] with the noise biome of each quart from `biome(quart_x, quart_y,
/// quart_z)`, called in that order.
fn fill_noise_sections(chunk: &mut ProtoChunk, mut biome: impl FnMut(i32, i32, i32) -> BiomeId) {
    let pos = chunk.pos();
    let (quart_min_x, quart_min_z) = (pos.x << 2, pos.z << 2);
    let min_section = chunk.min_y() >> 4;
    let sections = chunk.biome_sections().len() as i32;
    let mut values = [0; Biomes::ENTRIES];
    for (index, section_y) in (min_section..min_section + sections).enumerate() {
        let quart_min_y = section_y << 2;
        for x in 0..4 {
            for y in 0..4 {
                for z in 0..4 {
                    let (qx, qy, qz) = (quart_min_x + x, quart_min_y + y, quart_min_z + z);
                    values[Biomes::index(x as u32, y as u32, z as u32)] = biome(qx, qy, qz);
                }
            }
        }
        // The section's container at once, as it is stored (`repacked`).
        chunk.set_noise_biome_section(index, PalettedContainer::from_values(&values));
    }
}

#[cfg(test)]
mod tests {
    use hybrid_base::ChunkPos;

    use super::*;

    #[test]
    fn fill_order_and_positions() {
        crate::test_support::packs();
        let mut chunk = ProtoChunk::new(ChunkPos { x: -3, z: 5 }, -64, 384, 0);
        let mut calls = Vec::new();
        let biome_of = |x: i32, y: i32, z: i32| ((x * 7 + y * 3 + z) & 31) as BiomeId;
        let mut resolver = |x: i32, y: i32, z: i32| {
            calls.push((x, y, z));
            biome_of(x, y, z)
        };
        fill_biomes_from_noise(&mut chunk, &mut resolver);
        assert_eq!(calls.len(), 4 * 96 * 4);
        assert_eq!(
            &calls[..3],
            &[(-12, -16, 20), (-12, -16, 21), (-12, -16, 22)]
        );
        assert_eq!(calls[4], (-12, -15, 20));
        assert_eq!(calls[16], (-11, -16, 20));
        assert_eq!(calls[64], (-12, -12, 20));
        for &(x, y, z) in &calls {
            assert_eq!(chunk.noise_biome(x, y, z), biome_of(x, y, z));
        }
    }
}

#[cfg(test)]
mod checkerboard_tests {
    use super::checkerboard_index;

    #[test]
    fn checkerboard_columns() {
        // scale 2: columns of 16 quarts (64 blocks).
        assert_eq!(checkerboard_index(0, 0, 4, 3), 0);
        assert_eq!(checkerboard_index(15, 15, 4, 3), 0);
        assert_eq!(checkerboard_index(16, 0, 4, 3), 1);
        assert_eq!(checkerboard_index(16, 16, 4, 3), 2);
        assert_eq!(checkerboard_index(32, 16, 4, 3), 0);
        // Negative columns wrap like `Math.floorMod`.
        assert_eq!(checkerboard_index(-1, 0, 4, 3), 2);
        // Scale 62: the shift is masked to 0 like Java's `>>`.
        assert_eq!(checkerboard_index(1, 1, 64, 5), 2);
    }
}
