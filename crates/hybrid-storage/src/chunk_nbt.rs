//! Chunk NBT (Vanilla's `SerializableChunkData`) to and from [`ProtoChunk`].
//!
//! Reading is "Fast Anvil": one streaming pass over the NBT ([`Cursor`]) that builds no tree.
//! Block and biome palettes are mapped to ids once per distinct entry and the packed data goes
//! straight into the in-memory containers; the stored heightmaps are taken over (primed from
//! the blocks only when missing or invalid). Blocks, biomes, light, the status, block entities,
//! scheduled ticks, post-processing marks and the inhabited time are decoded; the bytes of
//! every other tag of the chunk (structures, …) are kept as [`ProtoChunk::extra`] and written
//! back unchanged, the other tags of a section under `hybrid:section_tags` in it.
//!
//! Block states in palettes are written like 26.x does: the default state of a block as its
//! name, other states as `{id, properties}` (older `{Name, Properties}` entries are read too).
#![allow(
    clippy::cast_possible_truncation,
    reason = "fixed-width fields of a file format: each length, index or hash is bounded to its field (or cut to it on purpose)"
)]

use hybrid_base::jcast;
use hybrid_data::names;
use std::borrow::Cow;
use std::io;
use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::bits::{self, Word};
use hybrid_chunk::container::{ContainerData, Strategy};
use hybrid_chunk::light::{ChunkLight, LightNibbles, NIBBLE_BYTES};
use hybrid_chunk::slots::{
    BlockEntityData, ChunkStatus, Decoded, OldGeneration, SavedTick, WorldInfo,
};
use hybrid_chunk::{
    Biomes, BlockBiomes, BlockStates, Chunk, Heightmap, HeightmapKind, PalettedContainer,
    ProtoChunk, Section, facts,
};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::registry::{BLOCK, BLOCK_ENTITY_TYPE, FLUID, Registry};
use hybrid_data::version::DATA_VERSION;
use hybrid_nbt::read::Cursor;
use hybrid_nbt::{Budget, Compound, List, Tag, TagType};

mod read_parts;
use read_parts::{SectionTags, extra_bytes, read_heightmaps, unpack_post_processing};

/// Oldest data version read: 1.20. Chunks of older versions than this server's are upgraded by
/// [`crate::datafix`] when they load; older worlds are opened once in current Vanilla first.
pub const OLDEST_DATA_VERSION: i32 = crate::datafix::OLDEST_DATA_VERSION;

/// Tags this module decodes; everything else goes to `extra`.
pub(crate) const DECODED: [&str; 16] = [
    "DataVersion",
    "LastUpdate",
    "xPos",
    "yPos",
    "zPos",
    "status",
    "Status",
    "retrogen",
    "InhabitedTime",
    "sections",
    "isLightOn",
    "block_entities",
    "Heightmaps",
    "block_ticks",
    "fluid_ticks",
    "PostProcessing",
];

/// Tags of a section this module decodes; the others are kept in [`SECTION_TAGS`].
const SECTION_DECODED: [&str; 6] = [
    "Y",
    "block_states",
    "biomes",
    "noise_biomes",
    "BlockLight",
    "SkyLight",
];

/// Key in `extra` of the section tags that are not decoded: a list of compounds, each with the
/// section's `Y` and its other tags, merged back into the sections on write.
pub(crate) const SECTION_TAGS: &str = "hybrid:section_tags";
/// [`SECTION_TAGS`] in chunks saved before the project was renamed (#480).
const LEGACY_SECTION_TAGS: &str = "vanillite:section_tags";

const BLOCK_PALETTE: u8 = 0;
const BIOME_PALETTE: u8 = 1;

/// Decoded palette entries of one chunk by kind and payload bytes.
/// Palette entries already decoded in this chunk, and the unknown block names met (logged once
/// the chunk is known to be read in its stored version, not before an upgrade).
#[derive(Default)]
struct PaletteCache<'b> {
    ids: FxHashMap<(u8, &'b [u8]), u16>,
    unknown_blocks: Vec<String>,
}

/// Where [`Codec::read_sections`] puts what it decodes besides light and unknown tags.
struct SectionsOut<'a> {
    sections: &'a mut [Arc<Section>],
    /// The noise biomes of a chunk being generated (`noise_biomes`).
    noise_biomes: &'a mut [Option<PalettedContainer<Biomes>>],
    /// Set while the data version is not known yet: the error of the first section that does
    /// not decode as the current format, which may be of an older version.
    deferred_error: Option<&'a mut Option<io::Error>>,
}

/// The parts of one stored section.
#[derive(Default)]
struct SectionParts<'b> {
    y: Option<i64>,
    /// The section, if blocks or biomes are stored.
    section: Option<Section>,
    /// The noise biomes of a chunk being generated (`noise_biomes`).
    noise_biomes: Option<PalettedContainer<Biomes>>,
    block_light: Option<&'b [u8]>,
    sky_light: Option<&'b [u8]>,
    /// The entries that are not decoded, as compound entry bytes.
    unknown: Vec<u8>,
}

enum ReadError {
    Nbt(hybrid_nbt::Error),
    Io(io::Error),
    /// The chunk is of an older data version: it needs the data fixers.
    Old,
}

impl From<hybrid_nbt::Error> for ReadError {
    fn from(e: hybrid_nbt::Error) -> Self {
        ReadError::Nbt(e)
    }
}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        ReadError::Io(e)
    }
}

/// Paper's light engine (Starlight) marks the light it wrote: `starlight.light_version` in the
/// chunk, `starlight.blocklight_state` and `starlight.skylight_state` in each section. They are
/// dropped on read: the light this server writes is Vanilla's, and stale marks next to it make
/// Paper reject the chunk's light ("Failed to parse light data"); without them Paper relights.
fn is_starlight(name: &[u8]) -> bool {
    name.starts_with(b"starlight.")
}

/// Appends an entry name (ASCII, so modified UTF-8 is the same).
fn push_name(out: &mut Vec<u8>, name: &str) {
    out.extend_from_slice(&(name.len() as u16).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
}

fn mutf8_name(bytes: &[u8]) -> hybrid_nbt::Result<Cow<'_, str>> {
    match std::str::from_utf8(bytes) {
        Ok(s) => Ok(Cow::Borrowed(s)),
        Err(_) => hybrid_nbt::mutf8::decode(bytes).map(Cow::Owned),
    }
}

/// A block entity from its compound payload; `None` without a position.
fn block_entity(raw: &[u8]) -> hybrid_nbt::Result<Option<BlockEntityData>> {
    let mut budget = Budget::record(raw.len());
    let mut c = Cursor::new(raw, &mut budget);
    let (mut x, mut y, mut z, mut kind) = (None, None, None, None);
    c.enter_compound()?;
    while let Some((ty, name)) = c.entry()? {
        let coord = |v: Option<i64>| v.and_then(|v| i32::try_from(v).ok());
        match name {
            b"x" => x = coord(c.int(ty)?),
            b"y" => y = coord(c.int(ty)?),
            b"z" => z = coord(c.int(ty)?),
            b"id" => kind = c.str(ty)?.and_then(|id| BLOCK_ENTITY_TYPE.id(&id)),
            _ => {
                c.skip(ty)?;
            }
        }
    }
    let (Some(x), Some(y), Some(z)) = (x, y, z) else {
        return Ok(None);
    };
    let mut nbt = Vec::with_capacity(raw.len() + 1);
    nbt.push(TagType::Compound.id());
    nbt.extend_from_slice(raw);
    Ok(Some(BlockEntityData {
        pos: BlockPos::new(x, y, z),
        kind,
        nbt: nbt.into(),
    }))
}

/// `BlockEntity.getPosFromTag`: a stored block entity outside its chunk is moved into it (same
/// position within its chunk), so a chunk never places one in a neighbour.
pub(crate) fn in_chunk(chunk: ChunkPos, pos: BlockPos) -> BlockPos {
    if pos.x >> 4 == chunk.x && pos.z >> 4 == chunk.z {
        return pos;
    }
    log::warn!("Block entity at {pos:?} found in the wrong chunk {chunk:?}, moved into it");
    BlockPos::new(
        chunk.x * 16 + (pos.x & 15),
        pos.y,
        chunk.z * 16 + (pos.z & 15),
    )
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "a `map_err` callback takes the error by value"
)]
fn nbt_err(e: hybrid_nbt::Error) -> io::Error {
    invalid(format!("NBT: {e:?}"))
}

/// Name ↔ id lookups of one world, built once.
#[derive(Debug)]
pub struct Codec {
    info: WorldInfo,
    biome_ids: FxHashMap<String, u16>,
}

impl Codec {
    /// The codec of a world.
    pub fn new(info: &WorldInfo) -> Self {
        let biome_ids = info
            .biomes
            .iter()
            .zip(0u16..)
            .map(|(name, id)| (name.clone(), id))
            .collect();
        Codec {
            info: info.clone(),
            biome_ids,
        }
    }

    /// The world the codec belongs to.
    pub fn info(&self) -> &WorldInfo {
        &self.info
    }

    /// Decodes a chunk compound read for `pos`.
    pub fn read(&self, pos: ChunkPos, root: &Compound) -> io::Result<ProtoChunk> {
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_named("", root, &mut bytes).map_err(nbt_err)?;
        self.read_bytes(pos, &bytes).map(|decoded| decoded.value)
    }

    /// Decodes a chunk from its uncompressed file NBT ("Fast Anvil"): one streaming pass that
    /// builds no NBT tree. Palettes and packed data go straight into the in-memory containers,
    /// stored heightmaps are taken over, and the bytes of tags that are not decoded are copied
    /// into `extra` as they are.
    ///
    /// A chunk of an older data version is read as a tree once, upgraded by the data fixers
    /// and decoded again; it is marked [`Decoded::upgraded`], so it is saved in the current
    /// version.
    pub fn read_bytes(&self, pos: ChunkPos, nbt: &[u8]) -> io::Result<Decoded<ProtoChunk>> {
        let mut budget = crate::compression::record_budget(nbt)?;
        let mut cursor = Cursor::new(nbt, &mut budget);
        let error = match self.stream(pos, &mut cursor, true) {
            Ok(chunk) => return Ok(Decoded::current(chunk)),
            Err(ReadError::Old) => {
                let mut root =
                    hybrid_nbt::read::read_named(&mut &nbt[..], &mut Budget::record(nbt.len()))
                        .map_err(|e| invalid(format!("chunk {pos:?}: NBT: {e:?}")))?;
                crate::datafix::upgrade_chunk(&mut root, &self.info.dimension);
                let mut upgraded = Vec::with_capacity(nbt.len());
                hybrid_nbt::write::write_named("", &root, &mut upgraded).map_err(nbt_err)?;
                let mut budget = Budget::record(upgraded.len());
                let mut cursor = Cursor::new(&upgraded, &mut budget);
                match self.stream(pos, &mut cursor, false) {
                    Ok(chunk) => {
                        return Ok(Decoded {
                            value: chunk,
                            upgraded: true,
                        });
                    }
                    Err(e) => e,
                }
            }
            Err(e) => e,
        };
        Err(match error {
            ReadError::Nbt(e) => invalid(format!("chunk {pos:?}: NBT: {e:?}")),
            ReadError::Io(e) => e,
            ReadError::Old => invalid(format!("chunk {pos:?}: upgrade failed")),
        })
    }

    fn stream<'b>(
        &self,
        pos: ChunkPos,
        c: &mut Cursor<'_, 'b>,
        upgrade: bool,
    ) -> Result<ProtoChunk, ReadError> {
        let info = &self.info;
        let min_section = info.min_y >> 4;
        let count = (info.height / 16) as usize;
        let empty = Arc::new(Section::new(info.air, info.default_biome));
        let mut sections = vec![Arc::clone(&empty); count];
        // Stored light is kept also without `isLightOn`, like Vanilla queues it; the world
        // computes untrusted light again.
        let mut light = ChunkLight::new(count);
        let (mut version, mut x, mut z, mut status) = (None, None, None, None);
        let (mut light_on, mut inhabited_time, mut last_update) = (false, 0, 0);
        let mut heightmaps: [Option<&'b [u8]>; 6] = [None; 6];
        let mut block_entities = Vec::new();
        let (mut block_ticks, mut fluid_ticks) = (Vec::new(), Vec::new());
        let mut post_processing_tag = None;
        let mut retrogen = None;
        let mut blending = None;
        let mut noise_biomes: Vec<Option<PalettedContainer<Biomes>>> = vec![None; count];
        // A section that does not decode as the current format may be of an older version,
        // which is only known once `DataVersion` is read.
        let mut section_error = None;
        // Entries of the extra compound, and of its section list (unknown section tags).
        let mut extra: Vec<u8> = Vec::new();
        let mut section_tags = SectionTags {
            bytes: Vec::new(),
            count: 0,
        };
        let mut cache = PaletteCache::default();

        c.named_root()?;
        loop {
            let at = c.rest();
            let Some((ty, name)) = c.entry()? else {
                break;
            };
            match (name, ty) {
                (b"DataVersion", _) => version = c.int(ty)?,
                (b"xPos", _) => x = c.int(ty)?,
                (b"zPos", _) => z = c.int(ty)?,
                (b"status" | b"Status", _) => status = c.str(ty)?,
                (b"retrogen", TagType::Compound) => retrogen = Some(c.read(ty)?),
                (b"blending_data", TagType::Compound) => {
                    blending = old_generation(&c.read(ty)?).map(Arc::new);
                    // Written back as stored.
                    extra.extend_from_slice(&at[..at.len() - c.rest().len()]);
                }
                (b"isLightOn", _) => light_on = c.int(ty)? == Some(1),
                (b"InhabitedTime", _) => inhabited_time = c.int(ty)?.unwrap_or(0),
                (b"LastUpdate", _) => last_update = c.int(ty)?.unwrap_or(0),
                (b"sections", TagType::List) => self.read_sections(
                    c,
                    &mut cache,
                    pos,
                    &mut SectionsOut {
                        sections: &mut sections,
                        noise_biomes: &mut noise_biomes,
                        deferred_error: upgrade.then_some(&mut section_error),
                    },
                    &mut light,
                    &mut section_tags,
                )?,
                (b"Heightmaps", TagType::Compound) => read_heightmaps(c, &mut heightmaps)?,
                (b"block_entities", TagType::List) => {
                    let (element, n) = c.enter_list()?;
                    for _ in 0..n {
                        let raw = c.skip(element)?;
                        if element == TagType::Compound
                            && let Some(mut entity) = block_entity(raw)?
                        {
                            entity.pos = in_chunk(pos, entity.pos);
                            block_entities.push(entity);
                        }
                    }
                    c.leave_list();
                }
                (b"block_ticks", TagType::List) => block_ticks = read_ticks(c, &BLOCK, pos)?,
                (b"fluid_ticks", TagType::List) => fluid_ticks = read_ticks(c, &FLUID, pos)?,
                (b"PostProcessing", TagType::List) => post_processing_tag = Some(c.read(ty)?),
                (name, _) => {
                    c.skip(ty)?;
                    // Decoded tags of an unexpected type are dropped, like Vanilla ignores them.
                    if !DECODED.iter().any(|d| d.as_bytes() == name) && !is_starlight(name) {
                        extra.extend_from_slice(&at[..at.len() - c.rest().len()]);
                    }
                }
            }
        }

        let version = version.unwrap_or(0);
        if version > i64::from(DATA_VERSION) {
            return Err(invalid(format!(
                "chunk {pos:?} has data version {version}, newer than this server ({DATA_VERSION})"
            ))
            .into());
        }
        if version < i64::from(OLDEST_DATA_VERSION) {
            return Err(hybrid_chunk::store::TooOldRecord {
                pos,
                data_version: version,
                oldest: OLDEST_DATA_VERSION,
            }
            .into_error()
            .into());
        }
        if upgrade && crate::datafix::is_old(version) {
            return Err(ReadError::Old);
        }
        for name in &cache.unknown_blocks {
            log::warn!("Unknown block {name:?} replaced by air");
        }
        if let Some(e) = section_error {
            return Err(e.into());
        }
        let stored = (x, z);
        if stored != (Some(i64::from(pos.x)), Some(i64::from(pos.z))) {
            return Err(invalid(format!("chunk {pos:?} is stored at {stored:?}")).into());
        }
        let status = match status.as_deref() {
            // Before 26.1, terrain was three statuses; their result is regenerated.
            Some(
                names::worldgen::chunk_generator::NOISE
                | names::worldgen::noise::SURFACE
                | "minecraft:carvers",
            ) => ChunkStatus::Biomes,
            Some(name) => ChunkStatus::by_name(name)
                .ok_or_else(|| invalid(format!("chunk {pos:?}: unknown status {name}")))?,
            None => ChunkStatus::Empty,
        };
        // `ChunkType.PROTOCHUNK`: its block entities are loaded pending.
        let block_entities_pending = status < ChunkStatus::Full;
        let (status, biome_retrogen) = retrogen_status(status, retrogen, pos, &mut extra)?;
        let noise_biomes = stored_noise_biomes(noise_biomes, info);
        let stored = heightmaps.map(|raw| {
            raw.and_then(|raw| Heightmap::from_raw(info.height, raw.as_chunks::<8>().0))
        });
        let chunk = Chunk::from_stored(min_section, sections, light, stored);

        let post_processing =
            unpack_post_processing(post_processing_tag.as_ref(), pos, min_section);

        let mut chunk = ProtoChunk {
            pos,
            status,
            chunk,
            block_entities,
            inhabited_time,
            last_update,
            light_on,
            block_ticks,
            fluid_ticks,
            post_processing,
            entities: Vec::new(),
            poi: None,
            extra: extra_bytes(extra, &section_tags),
            generation: None,
            noise_biomes,
            retrogen_noise_biomes: None,
            plugin_writes: hybrid_chunk::slots::PluginWrites::default(),
            biome_retrogen,
            block_entities_pending,
            blending,
        };
        provisional_biomes(&mut chunk, info);
        Ok(chunk)
    }

    /// The `sections` list of a chunk: its sections, their light and their other tags.
    #[inline]
    fn read_sections<'b>(
        &self,
        c: &mut Cursor<'_, 'b>,
        cache: &mut PaletteCache<'b>,
        pos: ChunkPos,
        out: &mut SectionsOut<'_>,
        light: &mut ChunkLight,
        section_tags: &mut SectionTags,
    ) -> Result<(), ReadError> {
        let info = &self.info;
        let min_section = info.min_y >> 4;
        let count = (info.height / 16) as usize;
        let (element, n) = c.enter_list()?;
        for _ in 0..n {
            if element != TagType::Compound {
                c.skip(element)?;
                continue;
            }
            let section = match self.section(c, cache, pos) {
                Err(ReadError::Io(e)) => match out.deferred_error.as_deref_mut() {
                    Some(first) => {
                        first.get_or_insert(e);
                        continue;
                    }
                    None => return Err(ReadError::Io(e)),
                },
                section => section?,
            };
            let Some(y) = section.y else { continue };
            let Some(light_index) = usize::try_from(y - i64::from(min_section) + 1)
                .ok()
                .filter(|&i| i <= count + 1)
            else {
                continue;
            };
            if let Some(layer) = section.block_light.and_then(|b| light_layer(b, false)) {
                light.block_mut()[light_index] = layer;
            }
            if info.has_sky_light
                && let Some(layer) = section.sky_light.and_then(|b| light_layer(b, true))
            {
                light.sky_mut()[light_index] = layer;
            }
            if !section.unknown.is_empty() {
                section_tags.bytes.push(TagType::Byte.id());
                push_name(&mut section_tags.bytes, "Y");
                section_tags.bytes.push(y.to_le_bytes()[0]);
                section_tags.bytes.extend_from_slice(&section.unknown);
                section_tags.bytes.push(0);
                section_tags.count += 1;
            }
            let Some(index) = light_index.checked_sub(1).filter(|&i| i < count) else {
                continue;
            };
            if let Some(section) = section.section {
                out.sections[index] = Arc::new(section);
            }
            out.noise_biomes[index] = section.noise_biomes;
        }
        c.leave_list();
        Ok(())
    }

    /// One compound of the `sections` list.
    fn section<'b>(
        &self,
        c: &mut Cursor<'_, 'b>,
        cache: &mut PaletteCache<'b>,
        pos: ChunkPos,
    ) -> Result<SectionParts<'b>, ReadError> {
        let mut parts = SectionParts::default();
        let mut failed = None;
        let (mut blocks, mut biomes) = (None, None);
        c.enter_compound()?;
        loop {
            let at = c.rest();
            let Some((ty, name)) = c.entry()? else {
                break;
            };
            match (name, ty) {
                (b"Y", _) => parts.y = c.int(ty)?,
                (b"block_states", TagType::Compound) => {
                    match self.palette(c, cache, BLOCK_PALETTE)? {
                        Ok(parts) => blocks = Some(parts),
                        Err(e) => failed = Some(e),
                    }
                }
                (b"biomes", TagType::Compound) => match self.palette(c, cache, BIOME_PALETTE)? {
                    Ok((palette, data)) => match from_anvil::<BlockBiomes>(&palette, data, 0) {
                        Ok(container) => biomes = Some(container),
                        Err(e) => failed = Some(e),
                    },
                    Err(e) => failed = Some(e),
                },
                (b"noise_biomes", TagType::Compound) => {
                    match self.palette(c, cache, BIOME_PALETTE)? {
                        Ok((palette, data)) => match from_anvil::<Biomes>(&palette, data, 0) {
                            Ok(container) => parts.noise_biomes = Some(container),
                            Err(e) => failed = Some(e),
                        },
                        Err(e) => failed = Some(e),
                    }
                }
                (b"BlockLight", TagType::ByteArray) => parts.block_light = c.array(ty)?,
                (b"SkyLight", TagType::ByteArray) => parts.sky_light = c.array(ty)?,
                (name, _) => {
                    c.skip(ty)?;
                    if !SECTION_DECODED.iter().any(|d| d.as_bytes() == name) && !is_starlight(name)
                    {
                        parts
                            .unknown
                            .extend_from_slice(&at[..at.len() - c.rest().len()]);
                    }
                }
            }
        }
        if failed.is_none() && (blocks.is_some() || biomes.is_some()) {
            let biomes = biomes.unwrap_or_else(|| PalettedContainer::new(self.info.default_biome));
            if let Some((palette, data)) = blocks {
                match blocks_section(&palette, data, biomes) {
                    Ok(section) => parts.section = Some(section),
                    Err(e) => failed = Some(e),
                }
            } else {
                let blocks = PalettedContainer::new(self.info.air);
                parts.section = Some(Section::from_containers(blocks, biomes));
            }
        }
        if let Some(e) = failed {
            return Err(invalid(format!("chunk {pos:?} section {:?}: {e}", parts.y)).into());
        }
        Ok(parts)
    }

    /// A `block_states` or `biomes` compound: its palette as ids and its packed data.
    #[allow(
        clippy::type_complexity,
        reason = "a palette and its packed data, used right away by the caller"
    )]
    fn palette<'b>(
        &self,
        c: &mut Cursor<'_, 'b>,
        cache: &mut PaletteCache<'b>,
        kind: u8,
    ) -> Result<io::Result<(Vec<u16>, Option<&'b [u8]>)>, ReadError> {
        let mut palette = None;
        let mut data = None;
        c.enter_compound()?;
        while let Some((ty, name)) = c.entry()? {
            match (name, ty) {
                (b"palette", TagType::List) => {
                    let (element, n) = c.enter_list()?;
                    let mut ids = Vec::with_capacity(n.min(4096));
                    for _ in 0..n {
                        let raw = c.skip(element)?;
                        let id = if let Some(&id) = cache.ids.get(&(kind, raw)) {
                            id
                        } else {
                            let id = if kind == BLOCK_PALETTE {
                                Self::block_state(element, raw)?.unwrap_or_else(|name| {
                                    cache.unknown_blocks.push(name);
                                    self.info.air
                                })
                            } else {
                                self.biome(element, raw)?
                            };
                            cache.ids.insert((kind, raw), id);
                            id
                        };
                        ids.push(id);
                    }
                    c.leave_list();
                    palette = Some(ids);
                }
                (b"data", TagType::LongArray) => data = c.array(ty)?,
                _ => {
                    c.skip(ty)?;
                }
            }
        }
        Ok(match palette {
            Some(palette) => Ok((palette, data)),
            None if kind == BLOCK_PALETTE => Err(invalid("block_states without palette")),
            None => Err(invalid("biomes without palette")),
        })
    }

    /// A block palette entry from its payload: a block name (its default state, also wrapped
    /// as `{"": name}`) or `{id|Name, properties|Properties}`; `Err` with the name of an
    /// unknown block.
    fn block_state(element: TagType, raw: &[u8]) -> hybrid_nbt::Result<Result<u16, String>> {
        let mut budget = Budget::file();
        let mut c = Cursor::new(raw, &mut budget);
        let mut name = None;
        let mut old_name = None;
        let mut properties: Vec<(Cow<'_, str>, Cow<'_, str>)> = Vec::new();
        let mut old_properties: Vec<(Cow<'_, str>, Cow<'_, str>)> = Vec::new();
        match element {
            TagType::String => name = c.str(element)?,
            TagType::Compound => {
                c.enter_compound()?;
                while let Some((ty, key)) = c.entry()? {
                    match (key, ty) {
                        // `{"": name}` wraps a plain name in a mixed list (26.x writes palettes
                        // with default and other states that way).
                        (b"" | b"id", _) => name = c.str(ty)?,
                        (b"Name", _) => old_name = c.str(ty)?,
                        (b"properties" | b"Properties", TagType::Compound) => {
                            let into = if key == b"properties" {
                                &mut properties
                            } else {
                                &mut old_properties
                            };
                            c.enter_compound()?;
                            while let Some((ty, property)) = c.entry()? {
                                if let Some(value) = c.str(ty)? {
                                    into.push((mutf8_name(property)?, value));
                                }
                            }
                        }
                        _ => {
                            c.skip(ty)?;
                        }
                    }
                }
                if properties.is_empty() {
                    properties = old_properties;
                }
            }
            _ => {}
        }
        let name = name.or(old_name).unwrap_or_default();
        let Some(block) = BlockId::by_name(&name) else {
            return Ok(Err(name.into_owned()));
        };
        let mut state = block.default_state();
        for (key, value) in &properties {
            if let Some(with) = state.with_by_name(key, value) {
                state = with;
            }
        }
        Ok(Ok(state.0))
    }

    /// A biome palette entry from its payload; unknown biomes become the default biome.
    fn biome(&self, element: TagType, raw: &[u8]) -> hybrid_nbt::Result<u16> {
        let mut budget = Budget::file();
        let mut c = Cursor::new(raw, &mut budget);
        let mut name = None;
        if element == TagType::Compound {
            // `{"": name}` in a mixed list.
            c.enter_compound()?;
            while let Some((ty, key)) = c.entry()? {
                match key {
                    b"" => name = c.str(ty)?,
                    _ => {
                        c.skip(ty)?;
                    }
                }
            }
        } else {
            name = c.str(element)?;
        }
        Ok(name
            .and_then(|name| self.biome_ids.get(name.as_ref()).copied())
            .unwrap_or(self.info.default_biome))
    }

    /// Biome ids as the names of a stored palette.
    fn biome_names(&self, palette: Vec<u16>) -> Vec<Tag> {
        palette
            .into_iter()
            .map(|id| {
                Tag::from(
                    self.info
                        .biomes
                        .get(usize::from(id))
                        .map_or(names::worldgen::biome::PLAINS, String::as_str),
                )
            })
            .collect()
    }

    /// Encodes a chunk as its compound.
    pub fn write(&self, chunk: &ProtoChunk) -> io::Result<Compound> {
        let mut root = match &chunk.extra {
            Some(bytes) => {
                match hybrid_nbt::read::read_network(
                    &mut &bytes[..],
                    &mut Budget::record(bytes.len()),
                )
                .map_err(nbt_err)?
                {
                    Some(Tag::Compound(c)) => c,
                    _ => Compound::new(),
                }
            }
            None => Compound::new(),
        };
        let info = &self.info;
        let min_section = info.min_y >> 4;
        root.insert("DataVersion", DATA_VERSION);
        root.insert("xPos", chunk.pos.x);
        root.insert("yPos", min_section);
        root.insert("zPos", chunk.pos.z);
        write_status(&mut root, chunk);
        root.insert("InhabitedTime", chunk.inhabited_time);
        root.insert("LastUpdate", chunk.last_update);
        // Vanilla writes the flag only when set.
        if chunk.light_on {
            root.insert("isLightOn", true);
        }
        let mut section_tags: Vec<Compound> = match root
            .remove(SECTION_TAGS)
            .or_else(|| root.remove(LEGACY_SECTION_TAGS))
        {
            Some(Tag::List(list)) => list
                .0
                .into_iter()
                .filter_map(|tag| match tag {
                    Tag::Compound(c) => Some(c),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };

        let light = chunk.chunk.light();
        let mut sections = Vec::with_capacity(light.len());
        for light_index in 0..light.len() {
            let mut section = Compound::new();
            let y = min_section + jcast::len(light_index) - 1;
            section.insert("Y", jcast::i2b(y));
            if let Some(blocks) = light_index
                .checked_sub(1)
                .and_then(|i| chunk.chunk.sections().get(i))
            {
                let (palette, data) = to_anvil(blocks.blocks(), 4);
                let palette: Vec<Tag> = palette.into_iter().map(block_state_tag).collect();
                section.insert("block_states", palette_compound(palette, data));
                let (palette, data) = to_anvil(blocks.biomes(), 0);
                section.insert("biomes", palette_compound(self.biome_names(palette), data));
            }
            if let Some(noise) = light_index
                .checked_sub(1)
                .and_then(|i| chunk.noise_biomes.as_deref()?.get(i))
            {
                let (palette, data) = to_anvil(noise, 0);
                section.insert(
                    "noise_biomes",
                    palette_compound(self.biome_names(palette), data),
                );
            }
            // Like Vanilla, the layers are written also while the light is not trusted yet.
            if let Some(bytes) = layer_bytes(&light.block()[light_index], false) {
                section.insert("BlockLight", bytes);
            }
            if let Some(bytes) = layer_bytes(&light.sky()[light_index], true) {
                section.insert("SkyLight", bytes);
            }
            for tags in &mut section_tags {
                if tags.get("Y").and_then(Tag::as_i64) == Some(i64::from(y)) {
                    for (key, tag) in std::mem::take(tags).iter() {
                        if key != "Y" {
                            section.insert(key, tag.clone());
                        }
                    }
                }
            }
            if section.len() > 1 {
                sections.push(Tag::Compound(section));
            }
        }
        root.insert("sections", List(sections));

        let mut heightmaps = Compound::new();
        for (kind, map) in chunk.chunk.heightmaps().iter() {
            let name = match kind {
                HeightmapKind::WorldSurfaceWg => "WORLD_SURFACE_WG",
                HeightmapKind::WorldSurface => "WORLD_SURFACE",
                HeightmapKind::OceanFloorWg => "OCEAN_FLOOR_WG",
                HeightmapKind::OceanFloor => "OCEAN_FLOOR",
                HeightmapKind::MotionBlocking => "MOTION_BLOCKING",
                HeightmapKind::MotionBlockingNoLeaves => "MOTION_BLOCKING_NO_LEAVES",
            };
            heightmaps.insert(name, words_to_longs(map.raw()));
        }
        root.insert("Heightmaps", heightmaps);

        let mut entities = Vec::with_capacity(chunk.block_entities.len());
        let full = chunk.status == ChunkStatus::Full;
        for entity in &chunk.block_entities {
            if let Some(mut tag) = hybrid_nbt::read::read_network(
                &mut &entity.nbt[..],
                &mut Budget::record(entity.nbt.len()),
            )
            .map_err(nbt_err)?
            {
                if full {
                    mark_for_saving(&mut tag);
                }
                entities.push(tag);
            }
        }
        root.insert("block_entities", List(entities));
        root.insert("block_ticks", write_ticks(&chunk.block_ticks, &BLOCK));
        root.insert("fluid_ticks", write_ticks(&chunk.fluid_ticks, &FLUID));
        // Vanilla writes the list of every section, also when all are empty.
        {
            let mut lists = vec![Vec::new(); (info.height / 16) as usize];
            for pos in &chunk.post_processing {
                if let Some(list) = usize::try_from((pos.y >> 4) - min_section)
                    .ok()
                    .and_then(|index| lists.get_mut(index))
                {
                    // `ProtoChunk.packOffsetCoordinates`.
                    let packed = (pos.x & 15) | (pos.y & 15) << 4 | (pos.z & 15) << 8;
                    list.push(Tag::Short(jcast::i2s(packed)));
                }
            }
            root.insert(
                "PostProcessing",
                List(lists.into_iter().map(|l| Tag::List(List(l))).collect()),
            );
        }
        Ok(root)
    }
}

/// Reads a `block_ticks` or `fluid_ticks` list (`SavedTick` codec: `i`, `x`, `y`, `z`, `t`,
/// `p`); ticks of unknown types or outside the chunk are dropped like Vanilla does.
fn read_ticks(
    c: &mut Cursor<'_, '_>,
    registry: &Registry,
    chunk: ChunkPos,
) -> hybrid_nbt::Result<Vec<SavedTick>> {
    let (element, n) = c.enter_list()?;
    let mut ticks = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        if element != TagType::Compound {
            c.skip(element)?;
            continue;
        }
        let (mut kind, mut x, mut y, mut z, mut delay, mut priority) =
            (None, None, None, None, None, None);
        c.enter_compound()?;
        while let Some((ty, name)) = c.entry()? {
            let slot = match name {
                b"i" => {
                    kind = c.str(ty)?.and_then(|name| registry.id(&name));
                    continue;
                }
                b"x" => &mut x,
                b"y" => &mut y,
                b"z" => &mut z,
                b"t" => &mut delay,
                b"p" => &mut priority,
                _ => {
                    c.skip(ty)?;
                    continue;
                }
            };
            *slot = c.int(ty)?.and_then(|v| i32::try_from(v).ok());
        }
        let (Some(kind), Some(x), Some(y), Some(z), Some(delay)) = (kind, x, y, z, delay) else {
            continue;
        };
        let pos = BlockPos::new(x, y, z);
        if pos.chunk() == chunk {
            ticks.push(SavedTick {
                kind,
                pos,
                delay,
                // `TickPriority.byValue` clamps unknown values.
                priority: jcast::i2b(priority.unwrap_or(0).clamp(-3, 3)),
            });
        }
    }
    c.leave_list();
    Ok(ticks)
}

fn write_ticks(ticks: &[SavedTick], registry: &Registry) -> List {
    List(
        ticks
            .iter()
            .filter_map(|tick| {
                Some(Tag::Compound(
                    Compound::new()
                        .with("i", registry.name(tick.kind)?)
                        .with("x", tick.pos.x)
                        .with("y", tick.pos.y)
                        .with("z", tick.pos.z)
                        .with("t", tick.delay)
                        .with("p", i32::from(tick.priority)),
                ))
            })
            .collect(),
    )
}

fn block_state_tag(id: u16) -> Tag {
    let state = BlockState(id);
    let block = state.block();
    if block.default_state() == state {
        return Tag::from(block.name());
    }
    let mut properties = Compound::new();
    for (name, value) in state.properties() {
        properties.insert(name, value);
    }
    Tag::Compound(
        Compound::new()
            .with("id", block.name())
            .with("properties", properties),
    )
}

/// `BlendingData.Packed.CODEC`: `None` if the tag does not decode (Vanilla then loads the
/// chunk without blending data).
pub(crate) fn old_generation(tag: &Tag) -> Option<OldGeneration> {
    let tag = tag.as_compound()?;
    let int = |name: &str| tag.get(name).and_then(Tag::as_i64).map(|v| v as i32);
    let (min_section, max_section) = (int("min_section")?, int("max_section")?);
    // `lenientOptionalFieldOf`: heights that do not decode are left out.
    let heights = match tag.get("heights") {
        Some(Tag::List(List(list))) => list.iter().map(number_f32).collect::<Option<Vec<_>>>(),
        _ => None,
    };
    let heights = match heights {
        // `validateArraySize`.
        Some(h) => Some(<[f32; 16]>::try_from(h).ok()?),
        None => None,
    };
    Some(OldGeneration {
        min_section,
        max_section,
        heights,
    })
}

/// A numeric tag as a `float` (`NumericTag.floatValue()`).
fn number_f32(tag: &Tag) -> Option<f32> {
    Some(match *tag {
        Tag::Float(v) => v,
        Tag::Double(v) => hybrid_base::jcast::d2f(v),
        Tag::Byte(v) => f32::from(v),
        Tag::Short(v) => f32::from(v),
        Tag::Int(v) => hybrid_base::jcast::i2f(v),
        Tag::Long(v) => hybrid_base::jcast::l2f(v),
        _ => return None,
    })
}

/// The stored `blending_data` in the stored tags `extra` of a chunk ([`old_generation`]).
pub(crate) fn old_generation_in_extra(extra: &[u8]) -> Option<OldGeneration> {
    // A root entry: compound type, name length 13, name.
    const ENTRY: &[u8] = b"\x0a\x00\x0dblending_data";
    if !extra.windows(ENTRY.len()).any(|w| w == ENTRY) {
        return None;
    }
    let tag = hybrid_nbt::read::read_network(&mut &extra[..], &mut Budget::record(extra.len()))
        .ok()??;
    old_generation(tag.as_compound()?.get("blending_data")?)
}

/// Appends a compound as an entry of the `extra` compound's entry bytes.
fn push_entry(extra: &mut Vec<u8>, name: &str, tag: &Tag) -> Result<(), ReadError> {
    if let Tag::Compound(compound) = tag {
        hybrid_nbt::write::write_named(name, compound, extra).map_err(nbt_err)?;
    }
    Ok(())
}

/// The status of a chunk being written. A chunk still waiting for its biomes per block is
/// stored like Vanilla's `MoveNoiseBiomesFix` leaves it: at `noise_biomes`, with the `biomes`
/// step to run again.
fn write_status(root: &mut Compound, chunk: &ProtoChunk) {
    if chunk.biome_retrogen && chunk.status > ChunkStatus::Biomes {
        root.insert("status", ChunkStatus::Biomes.name());
        let mut retrogen = match root.remove("retrogen") {
            Some(Tag::Compound(retrogen)) => retrogen,
            _ => Compound::new().with("target_status", chunk.status.name()),
        };
        let mut rerun = match retrogen.remove("statuses_to_rerun") {
            Some(Tag::List(List(list))) => list,
            _ => Vec::new(),
        };
        rerun.insert(0, Tag::from(names::chunk_status::BIOMES));
        retrogen.insert("statuses_to_rerun", List(rerun));
        root.insert("retrogen", retrogen);
    } else {
        root.insert("status", chunk.status.name());
    }
}

/// The status of a chunk ([`hybrid_chunk::store::ChunkCodec::stored_status`]) from its NBT
/// where the status tag alone tells it, without decoding the chunk: in a chunk of the current
/// version (but not at `noise_biomes` with a `retrogen`, see [`biome_retrogen`]), and in a full
/// one of an older version without a retrogen, which stays full when it is upgraded. `None`: the
/// chunk must be decoded.
pub(crate) fn stored_status(nbt: &[u8]) -> Option<ChunkStatus> {
    let mut budget = Budget::record(nbt.len());
    let mut c = Cursor::new(nbt, &mut budget);
    let (mut version, mut status, mut retrogen) = (None, None, false);
    c.named_root().ok()?;
    while let Some((ty, name)) = c.entry().ok()? {
        match name {
            b"DataVersion" => version = c.int(ty).ok()?,
            b"status" | b"Status" => {
                status = c.str(ty).ok()?.and_then(|name| ChunkStatus::by_name(&name));
            }
            b"retrogen" | b"below_zero_retrogen" => {
                retrogen = true;
                c.skip(ty).ok()?;
            }
            _ => {
                c.skip(ty).ok()?;
            }
        }
        if version == Some(i64::from(DATA_VERSION))
            && status.is_some_and(|status| status != ChunkStatus::Biomes)
        {
            return status;
        }
    }
    let plain = match version? {
        v if v == i64::from(DATA_VERSION) => true,
        v if v < i64::from(DATA_VERSION) => {
            v >= i64::from(OLDEST_DATA_VERSION) && status == Some(ChunkStatus::Full)
        }
        _ => false,
    };
    status.filter(|_| plain && !retrogen)
}

/// [`biome_retrogen`], with the rest of `retrogen` kept in `extra`.
fn retrogen_status(
    status: ChunkStatus,
    retrogen: Option<Tag>,
    pos: ChunkPos,
    extra: &mut Vec<u8>,
) -> Result<(ChunkStatus, bool), ReadError> {
    let (status, biome_retrogen, retrogen) = biome_retrogen(status, retrogen, pos)?;
    if let Some(Tag::Compound(retrogen)) = retrogen {
        push_entry(extra, "retrogen", &Tag::Compound(retrogen))?;
    }
    Ok((status, biome_retrogen))
}

/// The noise biomes of a chunk being generated, if any section stores them.
fn stored_noise_biomes(
    noise_biomes: Vec<Option<PalettedContainer<Biomes>>>,
    info: &WorldInfo,
) -> Option<Arc<[PalettedContainer<Biomes>]>> {
    noise_biomes.iter().any(Option::is_some).then(|| {
        noise_biomes
            .into_iter()
            .map(|n| n.unwrap_or_else(|| PalettedContainer::new(info.default_biome)))
            .collect()
    })
}

/// A chunk with biome retrogen keeps its own biomes until the world zooms them with the noise
/// biomes around.
fn provisional_biomes(chunk: &mut ProtoChunk, info: &WorldInfo) {
    if chunk.biome_retrogen {
        let seed = hybrid_chunk::biome_zoom::obfuscate_seed(info.seed);
        hybrid_chunk::biome_zoom::provisional(chunk, seed);
    }
}

/// The status of a chunk with Vanilla's `retrogen` (26.4's `MoveNoiseBiomesFix`): a chunk
/// stored at `noise_biomes` that runs the `biomes` step again is at its `target_status`, with
/// its biomes per block still to be zoomed (the `bool`, [`ProtoChunk::biome_retrogen`]). The
/// rest of `retrogen` (other statuses to run again, below-zero retrogen) is kept as it is.
fn biome_retrogen(
    status: ChunkStatus,
    retrogen: Option<Tag>,
    pos: ChunkPos,
) -> io::Result<(ChunkStatus, bool, Option<Tag>)> {
    let Some(Tag::Compound(mut tag)) = retrogen else {
        return Ok((status, false, retrogen));
    };
    let mut rerun = match tag.remove("statuses_to_rerun") {
        Some(Tag::List(List(list))) => list,
        _ => Vec::new(),
    };
    let before = rerun.len();
    rerun.retain(|t| t.as_str().and_then(ChunkStatus::by_name) != Some(ChunkStatus::Biomes));
    let target = tag.get("target_status").and_then(Tag::as_str);
    if status != ChunkStatus::Biomes || rerun.len() == before {
        tag.insert("statuses_to_rerun", List(rerun));
        return Ok((status, false, Some(Tag::Compound(tag))));
    }
    let target = target
        .and_then(ChunkStatus::by_name)
        .ok_or_else(|| invalid(format!("chunk {pos:?}: retrogen without a target status")))?;
    let below_zero =
        tag.get_bool_or("has_below_zero_retrogen", false) || tag.get("missing_bedrock").is_some();
    let kept = (!rerun.is_empty() || below_zero).then(|| {
        tag.insert("statuses_to_rerun", List(rerun));
        Tag::Compound(tag)
    });
    Ok((target, target > ChunkStatus::Biomes, kept))
}

fn palette_compound(palette: Vec<Tag>, data: Option<Vec<i64>>) -> Compound {
    let mut c = Compound::new().with("palette", List(palette));
    if let Some(data) = data {
        c.insert("data", data);
    }
    c
}

/// A stored light layer. Uniform arrays become uniform layers, except all-zero block light:
/// Vanilla keeps such a layer as data (sent with its array, saved again), unlike a missing one.
/// `LevelChunk.getBlockEntityNbtForSaving` marks every block entity of a full chunk.
fn mark_for_saving(tag: &mut Tag) {
    if let Tag::Compound(c) = tag
        && c.get("keepPacked").is_none()
    {
        c.insert("keepPacked", false);
    }
}

/// A full chunk's block entity (binary network NBT) as an Anvil record stores it; `None` if
/// it is stored unchanged.
pub(crate) fn marked_for_saving(nbt: &[u8]) -> Option<Vec<u8>> {
    let mut tag =
        hybrid_nbt::read::read_network(&mut &nbt[..], &mut Budget::record(nbt.len())).ok()??;
    if matches!(&tag, Tag::Compound(c) if c.get("keepPacked").is_some()) {
        return None;
    }
    mark_for_saving(&mut tag);
    let mut out = Vec::with_capacity(nbt.len() + 16);
    hybrid_nbt::write::write_stored_compound(tag.as_compound()?, &mut out).ok()?;
    Some(out)
}

pub(crate) fn light_layer(bytes: &[u8], sky: bool) -> Option<LightNibbles> {
    let array: &[u8; NIBBLE_BYTES] = bytes.try_into().ok()?;
    let first = array[0];
    if (sky || first != 0) && first >> 4 == first & 15 && array.iter().all(|&b| b == first) {
        return Some(LightNibbles::Uniform(first & 15));
    }
    Some(LightNibbles::Data(Arc::new(*array)))
}

/// The stored bytes of a layer; block light at level 0 and absent layers are not stored.
fn layer_bytes(layer: &LightNibbles, sky: bool) -> Option<Vec<i8>> {
    match layer {
        LightNibbles::Absent => None,
        LightNibbles::Uniform(0) if !sky => None,
        other => Some(other.to_bytes().iter().map(|&b| b.cast_signed()).collect()),
    }
}

fn words_to_longs(words: &[Word]) -> Vec<i64> {
    words.iter().map(|w| i64::from_be_bytes(*w)).collect()
}

/// A section from an Anvil block palette and its packed indices. Data stored with the bits
/// Vanilla also uses in memory (the common case) is validated and counted in one pass.
fn blocks_section(
    palette: &[u16],
    data: Option<&[u8]>,
    biomes: PalettedContainer<BlockBiomes>,
) -> io::Result<Section> {
    if let (Some(longs), [_, _, ..]) = (data, palette) {
        let len = u32::try_from(palette.len()).unwrap_or(u32::MAX);
        let bits = facts::ceil_log2(len).max(4);
        let words: &[Word] = longs.as_chunks::<8>().0;
        if BlockStates::indirect_bits(facts::ceil_log2(len).max(1)) == Some(bits)
            && words.len() == bits::words_for(BlockStates::ENTRIES, bits)
        {
            return Section::from_parts(bits, palette, words, biomes)
                .map_err(|e| invalid(format!("{e:?}")));
        }
    }
    let blocks = from_anvil::<BlockStates>(palette, data, 4)?;
    Ok(Section::from_containers(blocks, biomes))
}

/// A container from an Anvil palette and its packed indices (`bits = max(min_bits,
/// ceillog2(len))`), converted to the configuration Vanilla would use in memory.
fn from_anvil<S: Strategy>(
    palette: &[u16],
    data: Option<&[u8]>,
    min_bits: u8,
) -> io::Result<PalettedContainer<S>> {
    let decode = |e| invalid(format!("{e:?}"));
    match palette {
        [] => return Err(invalid("empty palette")),
        [single] => return Ok(PalettedContainer::new(*single)),
        _ => {}
    }
    let Some(longs) = data else {
        return Err(invalid("palette without data"));
    };
    let words: &[Word] = longs.as_chunks::<8>().0;
    let len = u32::try_from(palette.len()).unwrap_or(u32::MAX);
    let stored_bits = facts::ceil_log2(len).max(min_bits);
    if words.len() != bits::words_for(S::ENTRIES, stored_bits) {
        return Err(invalid(format!(
            "data length {} does not fit {} bits",
            words.len(),
            stored_bits
        )));
    }
    let wanted = S::indirect_bits(facts::ceil_log2(len).max(1));
    if wanted == Some(stored_bits) {
        return PalettedContainer::from_parts(stored_bits, palette, words).map_err(decode);
    }
    // Repack into the configuration of this palette size (indirect or global).
    let mut bad = false;
    let value = |index: usize| {
        let i = bits::get(words, stored_bits, index) as usize;
        palette.get(i).copied().unwrap_or_else(|| {
            bad = true;
            0
        })
    };
    let result = if let Some(target) = wanted {
        let mut value = value;
        let packed = bits::pack(S::ENTRIES, target, |i| {
            let v = value(i);
            palette.iter().position(|&p| p == v).unwrap_or(0) as u32
        });
        PalettedContainer::from_parts(target, palette, &packed)
    } else {
        let mut value = value;
        let packed = bits::pack(S::ENTRIES, S::global_bits(), |i| u32::from(value(i)));
        PalettedContainer::from_parts(S::global_bits(), &[], &packed)
    };
    if bad {
        return Err(invalid("palette index out of range"));
    }
    result.map_err(decode)
}

/// The Anvil palette and packed data of a container (`None` data for a single value), as
/// Vanilla's `pack` writes them: the palette in the order its values first occur, without
/// entries no value uses.
fn to_anvil<S: Strategy>(
    container: &PalettedContainer<S>,
    min_bits: u8,
) -> (Vec<u16>, Option<Vec<i64>>) {
    let repacked = container.repacked();
    let container = repacked.as_ref().unwrap_or(container);
    match container.data() {
        ContainerData::Single(value) => (vec![*value], None),
        ContainerData::Indirect {
            bits,
            palette,
            data,
        } if facts::ceil_log2(palette.len() as u32).max(min_bits) == *bits => {
            (palette.clone(), Some(words_to_longs(data)))
        }
        _ => {
            // The global form (more values than a local palette holds in memory).
            let mut values = vec![0u16; S::ENTRIES];
            container.copy_to(&mut values);
            let mut palette = Vec::new();
            let mut index: FxHashMap<u16, u32> = FxHashMap::default();
            let ids: Vec<u32> = values
                .iter()
                .map(|&value| {
                    *index.entry(value).or_insert_with(|| {
                        palette.push(value);
                        (palette.len() - 1) as u32
                    })
                })
                .collect();
            if palette.len() == 1 {
                return (palette, None);
            }
            let bits = facts::ceil_log2(palette.len() as u32).max(min_bits);
            let packed = bits::pack(S::ENTRIES, bits, |i| ids[i]);
            (palette, Some(words_to_longs(&packed)))
        }
    }
}

/// Decodes an entities record (`entities/`: `DataVersion`, `Position`, `Entities`) into one
/// binary network-NBT compound per entity, in stored order.
/// Records of older data versions are upgraded by the data fixers first and marked
/// [`Decoded::upgraded`].
pub fn read_entities(pos: ChunkPos, root: &Compound) -> io::Result<Decoded<Vec<Arc<[u8]>>>> {
    let version = root.get("DataVersion").and_then(Tag::as_i64).unwrap_or(0);
    if version > i64::from(DATA_VERSION) {
        return Err(invalid(format!(
            "entities of chunk {pos:?} have data version {version}, newer than this server \
             ({DATA_VERSION})"
        )));
    }
    let old = crate::datafix::is_old(version);
    let fixed;
    let root = if old {
        let mut copy = root.clone();
        crate::datafix::upgrade_entity_chunk(&mut copy);
        fixed = copy;
        &fixed
    } else {
        root
    };
    if let Some(Tag::IntArray(stored)) = root.get("Position")
        && stored[..] != [pos.x, pos.z]
    {
        return Err(invalid(format!(
            "entities of chunk {pos:?} are stored at {stored:?}"
        )));
    }
    let mut out = Vec::new();
    if let Some(Tag::List(list)) = root.get("Entities") {
        for entity in list.0.iter().filter_map(Tag::as_compound) {
            let mut nbt = Vec::new();
            hybrid_nbt::write::write_stored_compound(entity, &mut nbt).map_err(nbt_err)?;
            out.push(nbt.into());
        }
    }
    Ok(Decoded {
        value: out,
        upgraded: old,
    })
}

/// Encodes the entities of a chunk as an entities record (`EntityStorage.storeEntities`).
pub fn write_entities(pos: ChunkPos, entities: &[Arc<[u8]>]) -> io::Result<Compound> {
    let mut list = Vec::with_capacity(entities.len());
    for entity in entities {
        if let Some(tag) =
            hybrid_nbt::read::read_network(&mut &entity[..], &mut Budget::record(entity.len()))
                .map_err(nbt_err)?
        {
            list.push(tag);
        }
    }
    let mut root = Compound::new();
    root.insert("DataVersion", DATA_VERSION);
    root.insert("Position", Tag::IntArray(vec![pos.x, pos.z]));
    root.insert("Entities", List(list));
    Ok(root)
}

/// Decodes a POI record (`SectionStorage` data of `PoiManager`): the root without
/// `DataVersion` as binary network NBT, unknown tags kept. A record of an older data version
/// is marked [`Decoded::upgraded`] (Vanilla's `SectionStorage` marks it changed).
pub fn read_poi(pos: ChunkPos, mut root: Compound) -> io::Result<Decoded<Arc<[u8]>>> {
    let version = root.get("DataVersion").and_then(Tag::as_i64).unwrap_or(0);
    if version > i64::from(DATA_VERSION) {
        return Err(invalid(format!(
            "POI of chunk {pos:?} have data version {version}, newer than this server \
             ({DATA_VERSION})"
        )));
    }
    root.remove("DataVersion");
    let mut nbt = Vec::new();
    hybrid_nbt::write::write_stored_compound(&root, &mut nbt).map_err(nbt_err)?;
    Ok(Decoded {
        value: nbt.into(),
        upgraded: crate::datafix::is_old(version),
    })
}

/// Encodes the POI of a chunk (the root of [`read_poi`]) as a POI record with the current
/// `DataVersion`.
pub fn write_poi(pos: ChunkPos, poi: &[u8]) -> io::Result<Compound> {
    let mut root = if poi.is_empty() {
        Compound::new()
    } else {
        match hybrid_nbt::read::read_network(&mut &poi[..], &mut Budget::record(poi.len()))
            .map_err(nbt_err)?
        {
            Some(Tag::Compound(c)) => c,
            _ => return Err(invalid(format!("POI of chunk {pos:?} are no compound"))),
        }
    };
    root.insert("DataVersion", DATA_VERSION);
    Ok(root)
}

#[cfg(test)]
pub(crate) mod tests;
