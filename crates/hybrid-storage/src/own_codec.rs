//! The chunk codec of the own world format (#25): a chunk record is one zstd frame (level 3 by
//! default, no dictionary) of the chunk in the server's own layout.
//!
//! Fields, in this order, so readers that need only the front can stop early (§4.1 of the
//! storage design):
//! 1. header: record version, status, flags, data version, position, section range,
//!    inhabited time, last update (since record version 2);
//! 2. heightmaps in their packed form (taken over on load instead of primed);
//! 3. `extra`: every chunk tag the server does not decode (structure starts and references,
//!    plugin data, …) as network NBT, written back unchanged;
//! 4. biome names of the ids used in the record, then the sections exactly as on the wire
//!    (block states, biomes per block; record version 3, before it 4³ noise biomes), the noise
//!    biomes of a chunk being generated (since record version 3), light per layer, block
//!    entities, typed scheduled ticks and post-processing marks.
//!
//! Block state, block, fluid and block entity type ids are those of the record's data version;
//! records of older versions are mapped on load ([`crate::upgrade`]). Biomes are kept by name,
//! so data packs that change the biome registry do not shift them.
#![allow(
    clippy::cast_possible_truncation,
    reason = "fixed-width fields of a file format: each length, index or hash is bounded to its field (or cut to it on purpose)"
)]

use hybrid_data::names;
use std::io;
use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::bits::{self, Word};
use hybrid_chunk::light::{ChunkLight, LightNibbles, NIBBLE_BYTES};
use hybrid_chunk::slots::{BlockEntityData, ChunkStatus, SavedTick, WorldInfo};
use hybrid_chunk::store::{ChunkCodec, Decoded, RecordMeta};
use hybrid_chunk::{
    Biomes, BlockBiomes, BlockStates, Chunk, ContainerData, Heightmap, HeightmapKind,
    PalettedContainer, ProtoChunk, Section, Strategy,
};
use hybrid_data::version::DATA_VERSION;

use crate::compression::{zstd_compress, zstd_decompress};
use crate::upgrade::{IdRemap, Upgrades};

/// Version of the record layout.
const RECORD_VERSION: u8 = 3;
/// Default zstd level (`storage.own-format.compression-level`).
pub const DEFAULT_LEVEL: i32 = 3;

/// Record flags, also kept in the index entry.
pub const FLAG_LIGHT_ON: u8 = 1;
/// The chunk has block entities.
pub const FLAG_BLOCK_ENTITIES: u8 = 2;
/// The chunk has scheduled ticks.
pub const FLAG_TICKS: u8 = 4;
/// `extra` is present.
const FLAG_EXTRA: u8 = 8;
/// The biomes per block still have to be zoomed ([`ProtoChunk::biome_retrogen`]).
const FLAG_BIOME_RETROGEN: u8 = 16;

const LIGHT_ABSENT: u8 = 0;
const LIGHT_UNIFORM: u8 = 1;
const LIGHT_DATA: u8 = 2;
const NO_KIND: u16 = u16::MAX;

fn invalid(pos: ChunkPos, message: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("chunk {}, {}: {message}", pos.x, pos.z),
    )
}

/// The own-format chunk codec of one world.
#[derive(Debug)]
pub struct OwnCodec {
    pub(crate) content: Arc<crate::content::WorldContent>,
    info: WorldInfo,
    biome_ids: FxHashMap<String, u16>,
    level: i32,
    upgrades: Arc<Upgrades>,
}

impl OwnCodec {
    /// The codec of a world; records are compressed with zstd `level` (1–19).
    pub fn new(info: &WorldInfo, level: i32) -> Self {
        OwnCodec {
            info: info.clone(),
            content: Arc::default(),
            biome_ids: info
                .biomes
                .iter()
                .zip(0u16..)
                .map(|(name, id)| (name.clone(), id))
                .collect(),
            level,
            upgrades: Upgrades::none(),
        }
    }

    /// The codec that also reads records of the older data versions of `upgrades`.
    #[must_use]
    pub fn with_upgrades(mut self, upgrades: Arc<Upgrades>) -> Self {
        self.upgrades = upgrades;
        self
    }

    /// The uncompressed record of a chunk and its metadata.
    pub fn encode_raw(&self, chunk: &ProtoChunk) -> (RecordMeta, Vec<u8>) {
        let capacity = if chunk.status < ChunkStatus::Terrain {
            1024
        } else {
            48 * 1024
        };
        self.encode_into(chunk, Vec::with_capacity(capacity))
    }

    fn encode_into(&self, chunk: &ProtoChunk, mut out: Vec<u8>) -> (RecordMeta, Vec<u8>) {
        out.clear();
        let c = &chunk.chunk;
        let mut flags = 0;
        if chunk.light_on {
            flags |= FLAG_LIGHT_ON;
        }
        if !chunk.block_entities.is_empty() {
            flags |= FLAG_BLOCK_ENTITIES;
        }
        if !chunk.block_ticks.is_empty() || !chunk.fluid_ticks.is_empty() {
            flags |= FLAG_TICKS;
        }
        if chunk.extra.is_some() {
            flags |= FLAG_EXTRA;
        }
        if chunk.biome_retrogen {
            flags |= FLAG_BIOME_RETROGEN;
        }
        // 1. Header.
        out.push(RECORD_VERSION);
        out.push(chunk.status as u8);
        out.push(flags);
        out.extend_from_slice(&(DATA_VERSION as u32).to_le_bytes());
        out.extend_from_slice(&chunk.pos.x.to_le_bytes());
        out.extend_from_slice(&chunk.pos.z.to_le_bytes());
        out.extend_from_slice(&c.min_section().to_le_bytes());
        out.extend_from_slice(&(c.sections().len() as u16).to_le_bytes());
        out.extend_from_slice(&chunk.inhabited_time.to_le_bytes());
        out.extend_from_slice(&chunk.last_update.to_le_bytes());
        // 2. Heightmaps.
        let mask = c
            .heightmaps()
            .iter()
            .fold(0u8, |mask, (kind, _)| mask | 1 << kind.id());
        out.push(mask);
        for (_, map) in c.heightmaps().iter() {
            out.extend_from_slice(map.raw().as_flattened());
        }
        // 3. Extra.
        if let Some(extra) = &chunk.extra {
            out.extend_from_slice(&(extra.len() as u32).to_le_bytes());
            out.extend_from_slice(extra);
        }
        // 4. Biome names, sections, light, block entities, ticks, post-processing. The
        // containers are written as Vanilla loads them after a save (`repacked`); every id
        // they hold gets a name, also palette entries no biome uses any more (#142: they
        // were left out, so such records could not be read back).
        let biome_sections: Vec<_> = c.sections().iter().map(|s| s.biomes().repacked()).collect();
        let noise: Option<Vec<_>> = chunk
            .noise_biomes
            .as_deref()
            .filter(|noise| noise.len() == c.sections().len())
            .map(|noise| noise.iter().map(PalettedContainer::repacked).collect());
        let mut biomes: Vec<u16> = Vec::new();
        let mut add = |id: u16| {
            if !biomes.contains(&id) {
                biomes.push(id);
            }
        };
        for (section, repacked) in c.sections().iter().zip(&biome_sections) {
            match repacked.as_ref().unwrap_or(section.biomes()).data() {
                ContainerData::Single(id) => add(*id),
                ContainerData::Indirect { palette, .. } => palette.iter().for_each(|&id| add(id)),
                ContainerData::Direct { bits, data } => {
                    bits::for_each(data, *bits, BlockBiomes::ENTRIES, |_, id| add(id as u16));
                }
            }
        }
        if let (Some(stored), Some(repacked)) = (chunk.noise_biomes.as_deref(), &noise) {
            for (container, repacked) in stored.iter().zip(repacked) {
                repacked
                    .as_ref()
                    .unwrap_or(container)
                    .for_each_in_palette(&mut add);
            }
        }
        out.extend_from_slice(&(biomes.len() as u16).to_le_bytes());
        for id in biomes {
            let name = self
                .info
                .biomes
                .get(usize::from(id))
                .map_or(names::worldgen::biome::PLAINS, String::as_str);
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
        }
        for (section, repacked) in c.sections().iter().zip(&biome_sections) {
            match section.blocks().repacked() {
                Some(blocks) => blocks.write(&mut out),
                None => section.blocks().write(&mut out),
            }
            repacked
                .as_ref()
                .unwrap_or(section.biomes())
                .write(&mut out);
        }
        match (chunk.noise_biomes.as_deref(), &noise) {
            (Some(stored), Some(repacked)) => {
                out.push(1);
                for (container, repacked) in stored.iter().zip(repacked) {
                    repacked.as_ref().unwrap_or(container).write(&mut out);
                }
            }
            _ => out.push(0),
        }
        let light = c.light();
        for layer in light.sky().iter().chain(light.block()) {
            match layer {
                LightNibbles::Absent => out.push(LIGHT_ABSENT),
                LightNibbles::Uniform(level) => {
                    out.push(LIGHT_UNIFORM);
                    out.push(*level);
                }
                LightNibbles::Data(data) => {
                    out.push(LIGHT_DATA);
                    out.extend_from_slice(&data[..]);
                }
            }
        }
        out.extend_from_slice(&(chunk.block_entities.len() as u32).to_le_bytes());
        for entity in &chunk.block_entities {
            put_pos(&mut out, entity.pos);
            out.extend_from_slice(&entity.kind.unwrap_or(NO_KIND).to_le_bytes());
            out.extend_from_slice(&(entity.nbt.len() as u32).to_le_bytes());
            out.extend_from_slice(&entity.nbt);
        }
        for ticks in [&chunk.block_ticks, &chunk.fluid_ticks] {
            out.extend_from_slice(&(ticks.len() as u32).to_le_bytes());
            for tick in ticks {
                out.extend_from_slice(&tick.kind.to_le_bytes());
                put_pos(&mut out, tick.pos);
                out.extend_from_slice(&tick.delay.to_le_bytes());
                out.push(tick.priority.cast_unsigned());
            }
        }
        out.extend_from_slice(&(chunk.post_processing.len() as u32).to_le_bytes());
        for &pos in &chunk.post_processing {
            put_pos(&mut out, pos);
        }
        let meta = RecordMeta {
            data_version: DATA_VERSION as u32,
            raw_len: u32::try_from(out.len()).unwrap_or(u32::MAX),
            checksum: 0,
            status: chunk.status as u8,
            flags: flags & !(FLAG_EXTRA | FLAG_BIOME_RETROGEN),
        };
        (meta, out)
    }

    /// Decodes an uncompressed record.
    pub fn decode_raw(&self, pos: ChunkPos, raw: &[u8]) -> io::Result<ProtoChunk> {
        self.decode_record(pos, raw).map(|decoded| decoded.value)
    }

    /// Decodes an uncompressed record; one of an older record version or data version is
    /// marked [`Decoded::upgraded`].
    fn decode_record(&self, pos: ChunkPos, raw: &[u8]) -> io::Result<Decoded<ProtoChunk>> {
        let mut r = Reader { bytes: raw, pos };
        let info = &self.info;
        let version = r.u8()?;
        if !(1..=RECORD_VERSION).contains(&version) {
            return Err(invalid(pos, "unknown record version"));
        }
        let status = *ChunkStatus::ALL
            .get(usize::from(r.u8()?))
            .ok_or_else(|| invalid(pos, "unknown status"))?;
        let flags = r.u8()?;
        if flags & !31 != 0 {
            return Err(invalid(pos, "unsupported terrain flags"));
        }
        let data_version = r.u32()?;
        let ids = if data_version == DATA_VERSION as u32 {
            None
        } else {
            Some(self.upgrades.get(data_version).ok_or_else(|| {
                invalid(
                    pos,
                    format!(
                        "written by data version {data_version}, this server is {DATA_VERSION} \
                         and has no id table of it"
                    ),
                )
            })?)
        };
        let (x, z) = (r.i32()?, r.i32()?);
        if (x, z) != (pos.x, pos.z) {
            return Err(invalid(pos, format!("record of chunk {x}, {z}")));
        }
        let min_section = r.i32()?;
        let count = usize::from(r.u16()?);
        if min_section != info.min_y >> 4 || count as u32 != info.height / 16 {
            return Err(invalid(pos, "stored for another world height"));
        }
        let inhabited_time = r.i64()?;
        let last_update = if version >= 2 { r.i64()? } else { 0 };

        let mask = r.u8()?;
        if mask & !63 != 0 {
            return Err(invalid(pos, "unsupported heightmap mask"));
        }
        let words = Heightmap::new(info.height).raw().len();
        let mut stored: [Option<Heightmap>; 6] = Default::default();
        for kind in HeightmapKind::ALL {
            if mask & 1 << kind.id() != 0 {
                let raw = r.take(words * 8)?;
                stored[usize::from(kind.id())] =
                    Heightmap::from_raw(info.height, raw.as_chunks::<8>().0);
            }
        }

        let extra = if flags & FLAG_EXTRA != 0 {
            let len = r.u32()? as usize;
            Some(Arc::from(r.take(len)?))
        } else {
            None
        };

        let remap = self.read_biome_remap(&mut r, pos)?;
        let identity = remap.iter().all(|(old, new)| old == new);
        let biome_ids = BiomeIds {
            remap: &remap,
            identity,
            default_biome: info.default_biome,
        };
        let (sections, old_noise) = read_sections(
            &mut r,
            pos,
            count,
            version,
            &biome_ids,
            ids,
            self.content.state_count(),
        )?;
        let noise_biomes = read_noise_biomes(&mut r, count, version, old_noise, &biome_ids)?;
        let light = read_light(&mut r, pos, count)?;
        let chunk = Chunk::from_stored(min_section, sections, light, stored);

        let entities = r.u32()? as usize;
        let mut block_entities = Vec::with_capacity(entities.min(4096));
        for _ in 0..entities {
            let at = r.pos()?;
            if crate::chunk_nbt::in_chunk(pos, at) != at {
                return Err(invalid(pos, "block entity belongs to another chunk"));
            }
            let kind = r.u16()?;
            let len = r.u32()? as usize;
            let kind = (kind != NO_KIND).then_some(kind);
            block_entities.push(BlockEntityData {
                pos: at,
                kind: match ids {
                    None => kind,
                    Some(ids) => kind.and_then(|kind| ids.block_entity_type(kind)),
                },
                nbt: Arc::from(r.take(len)?),
            });
        }
        let ticks = read_saved_ticks(&mut r, ids)?;
        if (entities != 0) != (flags & FLAG_BLOCK_ENTITIES != 0)
            || (ids.is_none()
                && ticks.iter().any(|list| !list.is_empty()) != (flags & FLAG_TICKS != 0))
        {
            return Err(invalid(pos, "record flags disagree with content"));
        }
        let [block_ticks, fluid_ticks] = ticks;
        let n = r.u32()? as usize;
        let mut post_processing = Vec::with_capacity(n.min(65_536));
        for _ in 0..n {
            post_processing.push(r.pos()?);
        }
        if !r.bytes.is_empty() {
            return Err(invalid(pos, "trailing bytes"));
        }
        let biome_retrogen =
            status > ChunkStatus::Biomes && (version < 3 || flags & FLAG_BIOME_RETROGEN != 0);
        let blending = extra
            .as_deref()
            .and_then(crate::chunk_nbt::old_generation_in_extra)
            .map(Arc::new);
        let mut chunk = ProtoChunk {
            pos,
            status,
            chunk,
            block_entities,
            inhabited_time,
            last_update,
            light_on: flags & FLAG_LIGHT_ON != 0,
            block_ticks,
            fluid_ticks,
            post_processing,
            entities: Vec::new(),
            poi: None,
            extra,
            generation: None,
            noise_biomes: noise_biomes.map(Arc::from),
            retrogen_noise_biomes: None,
            biome_retrogen,
            block_entities_pending: status < ChunkStatus::Full || biome_retrogen,
            blending,
        };
        if version < 3 && status > ChunkStatus::Biomes {
            // Until the world zooms them with the noise biomes around, the chunk's own.
            let seed = hybrid_chunk::biome_zoom::obfuscate_seed(info.seed);
            hybrid_chunk::biome_zoom::provisional(&mut chunk, seed);
        }
        Ok(Decoded {
            value: chunk,
            upgraded: version < RECORD_VERSION || ids.is_some(),
        })
    }

    /// The biome names of a record: its ids and the current ids of their names.
    #[inline]
    fn read_biome_remap(&self, r: &mut Reader<'_>, pos: ChunkPos) -> io::Result<Vec<(u16, u16)>> {
        let info = &self.info;
        let mut remap: Vec<(u16, u16)> = Vec::new();
        for _ in 0..r.u16()? {
            let id = r.u16()?;
            let len = usize::from(r.u16()?);
            let name = std::str::from_utf8(r.take(len)?)
                .map_err(|_| invalid(pos, "biome name is not UTF-8"))?;
            let current = self.biome_ids.get(name).copied().unwrap_or_else(|| {
                log::warn!(
                    "Chunk {}, {}: unknown biome {name}, using the default biome",
                    pos.x,
                    pos.z
                );
                info.default_biome
            });
            remap.push((id, current));
        }
        remap.sort_unstable_by_key(|&(old, _)| old);
        if remap.windows(2).any(|ids| ids[0].0 == ids[1].0) {
            return Err(invalid(pos, "duplicate biome id"));
        }
        Ok(remap)
    }
}

/// The sections of a record and its noise biomes (records before version 3).
type RecordSections = (Vec<Arc<Section>>, Vec<PalettedContainer<Biomes>>);

/// The sections of a record, mapped to the current ids.
#[inline]
fn read_sections(
    r: &mut Reader<'_>,
    pos: ChunkPos,
    count: usize,
    version: u8,
    biome_ids: &BiomeIds<'_>,
    ids: Option<&IdRemap>,
    state_count: u32,
) -> io::Result<RecordSections> {
    let mut sections = Vec::with_capacity(count);
    let mut palette = Vec::with_capacity(256);
    // Records before version 3 hold 4³ noise biomes per section.
    let mut old_noise = Vec::new();
    for _ in 0..count {
        // Block states in wire form; the summary is counted in the pass that validates them.
        let bits = r.u8()?;
        if bits > 16 {
            return Err(invalid(pos, "invalid block bits"));
        }
        palette.clear();
        let words = if bits == 0 {
            palette.push(r.varint_u16()?);
            0
        } else {
            if BlockStates::indirect_bits(bits) == Some(bits) {
                let len = r.varint()?;
                if len == 0 || len > 1 << bits {
                    return Err(invalid(pos, "invalid block palette"));
                }
                for _ in 0..len {
                    palette.push(r.varint_u16()?);
                }
            }
            bits::words_for(BlockStates::ENTRIES, bits)
        };
        let data = r.take(words * 8)?.as_chunks::<8>().0;
        let biomes = if version >= 3 {
            biome_ids.read::<BlockBiomes>(r)?
        } else {
            old_noise.push(biome_ids.read::<Biomes>(r)?);
            PalettedContainer::new(biome_ids.default_biome)
        };
        let section = match ids {
            None => Section::from_parts_with_count(bits, &palette, data, biomes, state_count),
            Some(ids) => remap_section(pos, ids, bits, &mut palette, data, biomes)?,
        }
        .map_err(|e| invalid(pos, e))?;
        sections.push(Arc::new(section));
    }
    Ok((sections, old_noise))
}

/// How the biome ids of a record map to the current ones.
struct BiomeIds<'a> {
    remap: &'a [(u16, u16)],
    identity: bool,
    default_biome: u16,
}

impl BiomeIds<'_> {
    #[inline]
    fn read<S: Strategy>(&self, r: &mut Reader<'_>) -> io::Result<PalettedContainer<S>> {
        read_biomes::<S>(r, self.remap, self.identity, self.default_biome)
    }
}

/// The noise biomes of a record: those of the sections in records before version 3, after the
/// sections in later ones while the chunk keeps them.
#[inline]
fn read_noise_biomes(
    r: &mut Reader<'_>,
    count: usize,
    version: u8,
    old_noise: Vec<PalettedContainer<Biomes>>,
    biome_ids: &BiomeIds<'_>,
) -> io::Result<Option<Vec<PalettedContainer<Biomes>>>> {
    if version < 3 {
        return Ok(Some(old_noise));
    }
    match r.u8()? {
        0 => return Ok(None),
        1 => {}
        _ => return Err(invalid(r.pos, "unknown noise biome flag")),
    }
    let mut noise = Vec::with_capacity(count);
    for _ in 0..count {
        noise.push(biome_ids.read::<Biomes>(r)?);
    }
    Ok(Some(noise))
}

/// The sky and block light layers of a record.
#[inline]
fn read_light(r: &mut Reader<'_>, pos: ChunkPos, count: usize) -> io::Result<ChunkLight> {
    let mut light = ChunkLight::new(count);
    for layer in 0..2 * (count + 2) {
        let value = match r.u8()? {
            LIGHT_ABSENT => LightNibbles::Absent,
            LIGHT_UNIFORM => match r.u8()? {
                level @ 0..=15 => LightNibbles::Uniform(level),
                _ => return Err(invalid(pos, "invalid light level")),
            },
            LIGHT_DATA => {
                let data: [u8; NIBBLE_BYTES] = r.array()?;
                LightNibbles::Data(Arc::new(data))
            }
            _ => return Err(invalid(pos, "unknown light layer")),
        };
        if layer < count + 2 {
            light.sky_mut()[layer] = value;
        } else {
            light.block_mut()[layer - count - 2] = value;
        }
    }
    Ok(light)
}

/// The block and fluid ticks of a record, mapped to the current ids.
#[inline]
fn read_saved_ticks(r: &mut Reader<'_>, ids: Option<&IdRemap>) -> io::Result<[Vec<SavedTick>; 2]> {
    let mut ticks = [Vec::new(), Vec::new()];
    for (fluids, list) in ticks.iter_mut().enumerate() {
        let n = r.u32()? as usize;
        list.reserve(n.min(65_536));
        for _ in 0..n {
            let tick = SavedTick {
                kind: r.u16()?,
                pos: r.pos()?,
                delay: r.i32()?,
                priority: (r.u8()?).cast_signed(),
            };
            // Ticks of blocks and fluids that are gone are dropped, as Vanilla does.
            let kind = match ids {
                None => Some(tick.kind),
                Some(ids) if fluids == 1 => ids.fluid(tick.kind),
                Some(ids) => ids.block(tick.kind),
            };
            if let Some(kind) = kind {
                list.push(SavedTick { kind, ..tick });
            }
        }
    }
    Ok(ticks)
}

/// A section whose block states in wire form (`bits`, `palette`, `data`) are ids of an older
/// data version: the palette is mapped; where that merges entries or the data is direct, the
/// states are packed again.
fn remap_section(
    pos: ChunkPos,
    remap: &IdRemap,
    bits: u8,
    palette: &mut [u16],
    data: &[Word],
    biomes: PalettedContainer<BlockBiomes>,
) -> io::Result<Result<Section, hybrid_chunk::DecodeError>> {
    let map = |old: u16| {
        remap.state(old).ok_or_else(|| {
            invalid(
                pos,
                format!(
                    "block state {old} is not in the id table of data version {}",
                    remap.data_version()
                ),
            )
        })
    };
    let indirect = bits == 0 || BlockStates::indirect_bits(bits) == Some(bits);
    if indirect {
        for entry in palette.iter_mut() {
            *entry = map(*entry)?;
        }
        let unique = palette
            .iter()
            .enumerate()
            .all(|(i, entry)| !palette[..i].contains(entry));
        if unique {
            return Ok(Section::from_parts(bits, palette, data, biomes));
        }
    } else if bits > 16 || data.len() != bits::words_for(BlockStates::ENTRIES, bits) {
        return Ok(Err(hybrid_chunk::DecodeError::InvalidBits(bits)));
    }
    let mut states = vec![0u16; BlockStates::ENTRIES];
    for (index, state) in states.iter_mut().enumerate() {
        let value = bits::get(data, bits, index);
        *state = if indirect {
            *palette
                .get(value as usize)
                .ok_or_else(|| invalid(pos, "invalid block palette index"))?
        } else {
            map(u16::try_from(value).map_err(|_| invalid(pos, "block state too large"))?)?
        };
    }
    // Packed again like the container would hold them.
    let mut packed: Vec<u16> = Vec::new();
    let mut index_of: FxHashMap<u16, u32> = FxHashMap::default();
    for &state in &states {
        index_of.entry(state).or_insert_with(|| {
            packed.push(state);
            packed.len() as u32 - 1
        });
    }
    if packed.len() == 1 {
        return Ok(Section::from_parts(0, &packed, &[], biomes));
    }
    let needed = (packed.len() as u32 - 1).bit_width() as u8;
    let (bits, packed) = match BlockStates::indirect_bits(needed) {
        Some(bits) => (bits, packed),
        None => (BlockStates::global_bits(), Vec::new()),
    };
    let mut data = vec![Word::default(); bits::words_for(BlockStates::ENTRIES, bits)];
    for (index, &state) in states.iter().enumerate() {
        let value = if packed.is_empty() {
            u32::from(state)
        } else {
            index_of[&state]
        };
        bits::set(&mut data, bits, index, value);
    }
    Ok(Section::from_parts(bits, &packed, &data, biomes))
}

/// A biome container in wire form whose ids are mapped through `remap` (old → current).
fn read_biomes<S: Strategy>(
    r: &mut Reader<'_>,
    remap: &[(u16, u16)],
    identity: bool,
    default_biome: u16,
) -> io::Result<PalettedContainer<S>> {
    let pos = r.pos;
    let map = |id: u16| {
        let entry = if remap.len() <= 16 {
            remap.iter().find(|(old, _)| *old == id)
        } else {
            remap
                .binary_search_by_key(&id, |&(old, _)| old)
                .ok()
                .map(|index| &remap[index])
        };
        entry
            .map(|(_, new)| *new)
            .ok_or_else(|| invalid(pos, format!("biome id {id} without a name")))
    };
    let bits = r.u8()?;
    if bits == 0 {
        let value = hybrid_chunk::wire::read_varint(&mut r.bytes).map_err(|e| invalid(pos, e))?;
        let value = u16::try_from(value).map_err(|_| invalid(pos, "biome id too large"))?;
        return Ok(PalettedContainer::new(map(value)?));
    }
    if let Some(config) = S::indirect_bits(bits)
        && config == bits
    {
        let len = r.varint()?;
        if len == 0 || len > 1 << bits {
            return Err(invalid(pos, "invalid biome palette"));
        }
        let mut palette = Vec::with_capacity(len as usize);
        // (palette index, stored id) of entries without a name.
        let mut unnamed: Vec<(u32, u16)> = Vec::new();
        for index in 0..len {
            let value =
                hybrid_chunk::wire::read_varint(&mut r.bytes).map_err(|e| invalid(pos, e))?;
            let id = u16::try_from(value).map_err(|_| invalid(pos, "biome id"))?;
            // Records written before #142 have no names for palette entries no biome uses;
            // those entries are never read, any biome keeps the record loadable.
            palette.push(map(id).unwrap_or_else(|_| {
                unnamed.push((index, id));
                default_biome
            }));
        }
        let data = r.take(bits::words_for(S::ENTRIES, bits) * 8)?;
        let data = data.as_chunks::<8>().0;
        if !unnamed.is_empty() {
            let mut used = vec![false; len as usize];
            bits::for_each(data, bits, S::ENTRIES, |_, index| {
                if let Some(used) = used.get_mut(index as usize) {
                    *used = true;
                }
            });
            if let Some((_, id)) = unnamed.iter().find(|(index, _)| used[*index as usize]) {
                return Err(invalid(pos, format!("biome id {id} without a name")));
            }
        }
        return PalettedContainer::from_parts(bits, &palette, data).map_err(|e| invalid(pos, e));
    }
    // Packed ids with the bit count of the registry the record was written with.
    if bits > 16 {
        return Err(invalid(pos, "invalid biome bits"));
    }
    let data: &[Word] = r
        .take(bits::words_for(S::ENTRIES, bits) * 8)?
        .as_chunks::<8>()
        .0;
    if identity && bits == S::global_bits() {
        let mut missing = None;
        bits::for_each(data, bits, S::ENTRIES, |_, id| {
            if missing.is_none()
                && remap
                    .binary_search_by_key(&(id as u16), |&(old, _)| old)
                    .is_err()
            {
                missing = Some(id);
            }
        });
        if let Some(id) = missing {
            return Err(invalid(pos, format!("biome id {id} without a name")));
        }
        return PalettedContainer::from_parts(bits, &[], data).map_err(|e| invalid(pos, e));
    }
    let mut container = PalettedContainer::new(map(bits::get(data, bits, 0) as u16)?);
    for index in 1..S::ENTRIES {
        container.set(index, map(bits::get(data, bits, index) as u16)?);
    }
    Ok(container)
}

fn put_pos(out: &mut Vec<u8>, pos: BlockPos) {
    out.extend_from_slice(&pos.x.to_le_bytes());
    out.extend_from_slice(&pos.y.to_le_bytes());
    out.extend_from_slice(&pos.z.to_le_bytes());
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: ChunkPos,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.bytes.len() < n {
            return Err(invalid(self.pos, "record ends early"));
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let Some((head, rest)) = self.bytes.split_first_chunk::<N>() else {
            return Err(invalid(self.pos, "record ends early"));
        };
        self.bytes = rest;
        Ok(*head)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    fn i64(&mut self) -> io::Result<i64> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    fn varint(&mut self) -> io::Result<u32> {
        hybrid_chunk::wire::read_varint(&mut self.bytes).map_err(|e| invalid(self.pos, e))
    }

    fn varint_u16(&mut self) -> io::Result<u16> {
        let value = self.varint()?;
        u16::try_from(value).map_err(|_| invalid(self.pos, format!("id {value} too large")))
    }

    fn pos(&mut self) -> io::Result<BlockPos> {
        Ok(BlockPos::new(self.i32()?, self.i32()?, self.i32()?))
    }
}

fn stream_root(
    pos: ChunkPos,
    meta: &RecordMeta,
    record: &[u8],
) -> io::Result<hybrid_nbt::Compound> {
    let nbt = zstd_decompress(record).map_err(|e| invalid(pos, e))?;
    let root = crate::read_root(pos, &nbt)?;
    // Converted NBT streams in V1 only carried the raw length.
    if nbt.len() != meta.raw_len as usize
        || meta.flags != 0
        || (meta.data_version == 0 && meta.status != 0)
        || (meta.data_version != 0
            && (meta.status != RecordMeta::STATUS_UNKNOWN
                || root.get("DataVersion").and_then(hybrid_nbt::Tag::as_i64)
                    != Some(i64::from(meta.data_version))))
    {
        return Err(invalid(pos, "NBT metadata differs from index"));
    }
    Ok(root)
}

impl ChunkCodec for OwnCodec {
    fn decode(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<ProtoChunk>> {
        let raw = zstd_decompress(record).map_err(|e| invalid(pos, e))?;
        if raw.len() != meta.raw_len as usize
            || raw.len() < 7
            || raw[1] != meta.status
            || raw[2] & 7 != meta.flags
            || raw[3..7] != meta.data_version.to_le_bytes()
        {
            return Err(invalid(pos, "terrain header differs from index"));
        }
        self.decode_record(pos, &raw)
    }

    fn encode(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let limit = self.content.state_count();
        for section in chunk.chunk.sections() {
            let mut bad = false;
            section
                .blocks()
                .for_each_in_palette(|id| bad |= u32::from(id) >= limit);
            if bad {
                return Err(invalid(chunk.pos, "unregistered block state"));
            }
        }
        thread_local! {
            static RAW: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        RAW.with_borrow_mut(|buffer| {
            let (meta, raw) = if chunk.status < ChunkStatus::Terrain || buffer.capacity() == 0 {
                self.encode_raw(chunk)
            } else {
                self.encode_into(chunk, std::mem::take(buffer))
            };
            let compressed = zstd_compress(&raw, self.level)?;
            if chunk.status >= ChunkStatus::Terrain && raw.capacity() <= 128 * 1024 {
                *buffer = raw;
            }
            Ok((meta, Arc::from(compressed)))
        })
    }

    /// An entities record is Vanilla's entities NBT (`DataVersion`, `Position`, `Entities`,
    /// entities in stored order) in one zstd frame, as the conversion writes it.
    fn decode_entities(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<Vec<Arc<[u8]>>>> {
        let root = stream_root(pos, meta, record)?;
        crate::chunk_nbt::read_entities(pos, &root)
    }

    fn encode_entities(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let root = crate::chunk_nbt::write_entities(chunk.pos, &chunk.entities)?;
        let mut nbt = Vec::with_capacity(1024);
        hybrid_nbt::write::write_named("", &root, &mut nbt)
            .map_err(|e| invalid(chunk.pos, format!("{e:?}")))?;
        let meta = RecordMeta {
            data_version: DATA_VERSION as u32,
            raw_len: u32::try_from(nbt.len()).unwrap_or(u32::MAX),
            checksum: 0,
            status: RecordMeta::STATUS_UNKNOWN,
            flags: 0,
        };
        Ok((meta, Arc::from(zstd_compress(&nbt, self.level)?)))
    }

    /// A POI record is Vanilla's POI NBT (`DataVersion`, `Sections`) in one zstd frame.
    fn decode_poi(
        &self,
        pos: ChunkPos,
        meta: &RecordMeta,
        record: &[u8],
    ) -> io::Result<Decoded<Option<Arc<[u8]>>>> {
        let root = stream_root(pos, meta, record)?;
        crate::chunk_nbt::read_poi(pos, root).map(|poi| poi.map(Some))
    }

    fn encode_poi(&self, chunk: &ProtoChunk) -> io::Result<(RecordMeta, Arc<[u8]>)> {
        let root =
            crate::chunk_nbt::write_poi(chunk.pos, chunk.poi.as_deref().unwrap_or_default())?;
        let mut nbt = Vec::with_capacity(1024);
        hybrid_nbt::write::write_named("", &root, &mut nbt)
            .map_err(|e| invalid(chunk.pos, format!("{e:?}")))?;
        let meta = RecordMeta {
            data_version: DATA_VERSION as u32,
            raw_len: u32::try_from(nbt.len()).unwrap_or(u32::MAX),
            checksum: 0,
            status: RecordMeta::STATUS_UNKNOWN,
            flags: 0,
        };
        Ok((meta, Arc::from(zstd_compress(&nbt, self.level)?)))
    }

    fn chunks_per_job(&self) -> usize {
        // ~80 µs per chunk with zstd 3 (#25 measurements): jobs of about 1 ms.
        12
    }
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "test data: small values built for the test"
)]
pub(crate) mod tests {
    use super::*;
    use crate::chunk_nbt::tests::{codec, diff, golden, without};
    use hybrid_base::jcast;
    use hybrid_nbt::Tag;

    /// Vanilla's chunks go Anvil → own format → Anvil and come back as the same NBT; the own
    /// record decodes to a chunk that encodes to the same record.
    #[test]
    fn anvil_round_trips_through_the_own_format() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        for (pos, bytes, root) in &chunks {
            let chunk = anvil.read_bytes(*pos, bytes).unwrap().value;
            let (meta, record) = own.encode(&chunk).unwrap();
            assert_eq!(meta.status, chunk.status as u8);
            let back = own.decode(*pos, &meta, &record).unwrap().value;
            assert_eq!(own.encode_raw(&back).1, own.encode_raw(&chunk).1, "{pos:?}");
            let ignored: &[&str] = if chunk.status == ChunkStatus::Full {
                &["DataVersion"]
            } else {
                &["DataVersion", "Heightmaps"]
            };
            let written = anvil.write(&back).unwrap();
            let mut diffs = Vec::new();
            diff(
                &Tag::Compound(without(&written, ignored)),
                &Tag::Compound(without(root, ignored)),
                "",
                &mut diffs,
            );
            assert!(diffs.is_empty(), "{pos:?}: {diffs:#?}");
        }
    }

    /// Biomes are kept by name: a record read with another biome registry maps them.
    #[test]
    fn biomes_follow_their_names() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        let (pos, bytes, _) = &chunks[0];
        let chunk = anvil.read_bytes(*pos, bytes).unwrap().value;
        let (meta, record) = own.encode(&chunk).unwrap();
        let mut info = anvil.info().clone();
        let mut biomes: Vec<String> = info.biomes.iter().cloned().collect();
        biomes.reverse();
        info.biomes = biomes.into();
        let shifted = OwnCodec::new(&info, DEFAULT_LEVEL);
        let back = shifted.decode(*pos, &meta, &record).unwrap().value;
        let name = |info: &WorldInfo, c: &ProtoChunk, y: i32| {
            info.biomes[usize::from(c.chunk.sections()[jcast::index(y)].biome(1, 2, 3))].clone()
        };
        for y in 0..jcast::len(chunk.chunk.sections().len()) {
            assert_eq!(name(anvil.info(), &chunk, y), name(&info, &back, y));
        }
    }

    /// Entities keep their stored order through an own-format entities record.
    #[test]
    fn entities_keep_their_order() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        let (pos, bytes, _) = &chunks[0];
        let mut chunk = anvil.read_bytes(*pos, bytes).unwrap().value;
        chunk.entities = (0..5)
            .map(|i| {
                let mut entity = hybrid_nbt::Compound::new();
                entity.insert("id", hybrid_data::names::entity_type::PIG);
                entity.insert("Age", i);
                let mut nbt = Vec::new();
                hybrid_nbt::write::write_network_compound(&entity, &mut nbt).unwrap();
                Arc::from(nbt)
            })
            .collect();
        let (meta, record) = own.encode_entities(&chunk).unwrap();
        assert_eq!(
            own.decode_entities(*pos, &meta, &record).unwrap().value,
            chunk.entities
        );
    }

    /// A record of an older data version (made-up id table: states, blocks and block entity
    /// types shifted, removed and with a lost property) loads with the current ids; a direct
    /// palette is packed again, ticks of removed blocks are dropped.
    #[test]
    fn older_records_are_remapped() {
        use crate::upgrade::tests::{older_table, upgraded_state};
        let removed = 10;
        let chunks = golden();
        let anvil = codec(&chunks);
        let (pos, bytes, _) = &chunks[0];
        let mut chunk = anvil.read_bytes(*pos, bytes).unwrap().value;
        let bottom = chunk.chunk.min_section() * 16;
        for i in 0..300u32 {
            let state = 1 + i as u16 * 7;
            chunk.chunk.set_block(
                i % 16,
                bottom + (i / 256).cast_signed(),
                (i / 16) % 16,
                state,
            );
        }
        let tick = |kind| SavedTick {
            kind,
            pos: BlockPos::new(pos.x * 16, bottom, pos.z * 16),
            delay: 3,
            priority: 0,
        };
        chunk.block_ticks = vec![tick(0), tick(5)];
        chunk.fluid_ticks = vec![tick(1)];
        for kind in [0, 3] {
            chunk.block_entities.push(BlockEntityData {
                pos: BlockPos::new(pos.x * 16, bottom + i32::from(kind), pos.z * 16),
                kind: Some(kind),
                nbt: Arc::from(&[10u8, 0][..]),
            });
        }
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        let (_, mut raw) = own.encode_raw(&chunk);
        let old = DATA_VERSION as u32 - 1;
        raw[3..7].copy_from_slice(&old.to_le_bytes());
        assert!(own.decode_raw(*pos, &raw).is_err());

        let remap = crate::upgrade::IdRemap::parse(old, &older_table(removed, true)).unwrap();
        let own = own.with_upgrades(Upgrades::new(vec![remap]));
        let back = own.decode_raw(*pos, &raw).unwrap();
        assert!(matches!(
            chunk.chunk.sections()[0].blocks().data(),
            hybrid_chunk::ContainerData::Direct { .. }
        ));
        for (before, after) in chunk.chunk.sections().iter().zip(back.chunk.sections()) {
            for index in 0..BlockStates::ENTRIES {
                assert_eq!(
                    after.blocks().get(index),
                    upgraded_state(removed, before.blocks().get(index))
                );
            }
            assert_eq!(before.biomes(), after.biomes());
        }
        assert_eq!(back.block_ticks, [tick(4)]);
        assert_eq!(back.fluid_ticks, chunk.fluid_ticks);
        let kinds =
            |c: &ProtoChunk| -> Vec<_> { c.block_entities.iter().map(|b| b.kind).collect() };
        let expected: Vec<_> = kinds(&chunk)
            .into_iter()
            .map(|kind| kind.and_then(|k| k.checked_sub(1)))
            .collect();
        assert_eq!(kinds(&back), expected);
        // Saved again, the chunk has the current data version.
        let (meta, raw) = own.encode_raw(&back);
        assert_eq!(meta.data_version, DATA_VERSION as u32);
        assert_eq!(own.encode_raw(&own.decode_raw(*pos, &raw).unwrap()).1, raw);
    }

    /// Scheduled ticks of flowing water and lava saved by 26.3 (fluid ids of their own) load as
    /// ticks of water and lava, like Vanilla's `FluidRenameFix`: fluids keep flowing after the
    /// upgrade to 26.4 and are saved with the current ids.
    #[test]
    fn flowing_fluid_ticks_survive_the_26_4_upgrade() {
        use crate::upgrade::tests::{DATA_VERSION_26_3, table_with_26_3_fluids};
        use hybrid_data::registry::FLUID;
        let chunks = golden();
        let anvil = codec(&chunks);
        let (pos, bytes, _) = &chunks[0];
        let mut chunk = anvil.read_bytes(*pos, bytes).unwrap().value;
        let tick = |kind, delay| SavedTick {
            kind,
            pos: BlockPos::new(pos.x * 16, 64, pos.z * 16 + i32::from(kind)),
            delay,
            priority: 0,
        };
        // 26.3 ids: 1 flowing_water, 2 water, 3 flowing_lava, 4 lava.
        chunk.fluid_ticks = (1..=4).map(|kind| tick(kind, i32::from(kind))).collect();
        chunk.block_ticks = vec![tick(7, 2)];
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        let (_, mut raw) = own.encode_raw(&chunk);
        raw[3..7].copy_from_slice(&DATA_VERSION_26_3.to_le_bytes());
        let remap =
            crate::upgrade::IdRemap::parse(DATA_VERSION_26_3, &table_with_26_3_fluids()).unwrap();
        let own = own.with_upgrades(Upgrades::new(vec![remap]));
        let back = own.decode_raw(*pos, &raw).unwrap();
        let [water, lava] = [
            hybrid_data::names::fluid::WATER,
            hybrid_data::names::fluid::LAVA,
        ]
        .map(|n| FLUID.id(n).unwrap());
        let upgraded: Vec<_> = [water, water, lava, lava]
            .into_iter()
            .zip(&chunk.fluid_ticks)
            .map(|(kind, old)| SavedTick { kind, ..*old })
            .collect();
        assert_eq!(back.fluid_ticks, upgraded);
        assert_eq!(back.block_ticks, chunk.block_ticks);
        let (meta, raw) = own.encode_raw(&back);
        assert_eq!(meta.data_version, DATA_VERSION as u32);
        assert_eq!(own.decode_raw(*pos, &raw).unwrap().fluid_ticks, upgraded);
    }

    /// Gives every section of `chunk` a biome container whose palette holds an entry no biome
    /// uses any more (what worldgen and biome changes leave behind), varied by `salt`.
    pub(crate) fn with_unused_biomes(chunk: &mut ProtoChunk, biomes: usize, salt: usize) {
        let biomes = biomes.max(2);
        for y in 0..chunk.chunk.sections().len() {
            let used = ((salt + y) % biomes) as u16;
            let unused = ((salt * 7 + y + 1) % biomes) as u16;
            let unused = if unused == used {
                (unused + 1) % biomes as u16
            } else {
                unused
            };
            let mut container = PalettedContainer::new(used);
            container.set(0, unused);
            container.set(0, used);
            *chunk.chunk.section_mut(y).biomes_mut() = container;
        }
    }

    /// Biome palette entries no biome uses get a name too, so the record reads back (#142).
    #[test]
    fn unused_biome_palette_entries_round_trip() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        let biomes = anvil.info().biomes.len();
        for (salt, (pos, bytes, _)) in chunks.iter().enumerate() {
            let mut chunk = anvil.read_bytes(*pos, bytes).unwrap().value;
            with_unused_biomes(&mut chunk, biomes, salt);
            let (meta, record) = own.encode(&chunk).unwrap();
            let back = own.decode(*pos, &meta, &record).unwrap().value;
            assert_eq!(own.encode_raw(&back).1, own.encode_raw(&chunk).1, "{pos:?}");
        }
    }

    /// Records written before #142 lack the names of unused biome palette entries: they load,
    /// with the biomes that are used unchanged; a used id without a name stays an error.
    #[test]
    fn records_without_unused_biome_names_load() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let info = anvil.info();
        let own = OwnCodec::new(info, DEFAULT_LEVEL);
        let (pos, bytes, _) = &chunks[0];
        let mut chunk = anvil.read_bytes(*pos, bytes).unwrap().value;
        // Every section uses biome 0 and, in its last entry, 1: the table holds 0 and 1. The
        // writer leaves out unused entries, so the old record clears that last entry by hand
        // (`unused`): its palette keeps 1 unused.
        for y in 0..chunk.chunk.sections().len() {
            let mut container = PalettedContainer::new(0);
            container.set(BlockBiomes::ENTRIES - 1, 1);
            *chunk.chunk.section_mut(y).biomes_mut() = container;
        }
        let unused = |raw: &[u8]| {
            let words = bits::words_for(BlockBiomes::ENTRIES, 1);
            let mut used = vec![1u8, 2, 0, 1];
            used.resize(used.len() + (words - 1) * 8, 0);
            used.extend_from_slice(&0x8000_0000_0000_0000_u64.to_be_bytes());
            let mut raw = raw.to_vec();
            let mut at = 0;
            while let Some(found) = raw[at..].windows(used.len()).position(|w| w == used) {
                at += found + used.len();
                raw[at - 8] = 0;
            }
            raw
        };
        let entry = |id: u16| {
            let name = info.biomes[usize::from(id)].as_bytes();
            let mut out = id.to_le_bytes().to_vec();
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(name);
            out
        };
        let old_table = |raw: &[u8]| {
            let full = [&2u16.to_le_bytes()[..], &entry(0), &entry(1)].concat();
            let at = raw
                .windows(full.len())
                .position(|w| w == full)
                .expect("the biome table");
            let old = [&1u16.to_le_bytes()[..], &entry(0)].concat();
            [&raw[..at], &old, &raw[at + full.len()..]].concat()
        };
        let raw = unused(&own.encode_raw(&chunk).1);
        let back = own.decode_raw(*pos, &old_table(&raw)).unwrap();
        for (a, b) in back.chunk.sections().iter().zip(chunk.chunk.sections()) {
            for index in 0..BlockBiomes::ENTRIES - 1 {
                assert_eq!(a.biomes().get(index), b.biomes().get(index));
            }
            assert_eq!(a.biomes().get(BlockBiomes::ENTRIES - 1), 0);
        }
        // Biome 1 in use: its name is needed.
        chunk.chunk.section_mut(0).biomes_mut().set(5, 1);
        let raw = unused(&own.encode_raw(&chunk).1);
        let error = own.decode_raw(*pos, &old_table(&raw)).unwrap_err();
        assert!(
            error.to_string().contains("biome id 1 without a name"),
            "{error}"
        );
    }

    /// A damaged or truncated record is an error, never a panic.
    #[test]
    fn damaged_records_are_errors() {
        let chunks = golden();
        let anvil = codec(&chunks);
        let own = OwnCodec::new(anvil.info(), DEFAULT_LEVEL);
        let (pos, bytes, _) = &chunks[0];
        let (_, raw) = own.encode_raw(&anvil.read_bytes(*pos, bytes).unwrap().value);
        for cut in (0..raw.len()).step_by(97) {
            assert!(own.decode_raw(*pos, &raw[..cut]).is_err());
        }
        assert!(
            own.decode_raw(ChunkPos::new(pos.x + 1, pos.z), &raw)
                .is_err()
        );
    }
}
