//! `hybrid.blocks` 1.10 for plugins: a chunk's heightmaps in one call, persistent data of
//! block entities and their data as binary NBT.

use hybrid_abi::blocks::heightmap;
use hybrid_abi::{BlockPos, DataValue, Str, data_limits, status};
use hybrid_chunk::HeightmapKind;
use hybrid_game::level::Level;
use hybrid_nbt::{Compound, Tag};
use hybrid_plugin_host::api::{Error, Result, persistent};

use super::{LevelWrite, ReadWorld, block_spawn};

/// Where Bukkit servers keep the persistent data of a block entity.
const BUKKIT_VALUES: &str = "PublicBukkitValues";

fn at(pos: BlockPos) -> hybrid_base::BlockPos {
    hybrid_base::BlockPos::new(pos.x, pos.y, pos.z)
}

/// The heightmap `kind` ([`heightmap`]) of the loaded chunk `chunk_x`, `chunk_z`: the first Y
/// above the highest matching block per column, index `x + z * 16`.
pub(super) fn heights(
    w: &impl ReadWorld,
    [chunk_x, chunk_z]: [i32; 2],
    kind: u32,
    out: &mut [i32],
) -> Result<()> {
    let kind = match kind {
        heightmap::WORLD_SURFACE => HeightmapKind::WorldSurface,
        heightmap::OCEAN_FLOOR => HeightmapKind::OceanFloor,
        heightmap::MOTION_BLOCKING => HeightmapKind::MotionBlocking,
        heightmap::MOTION_BLOCKING_NO_LEAVES => HeightmapKind::MotionBlockingNoLeaves,
        _ => return Err(Error::invalid("unknown heightmap")),
    };
    if out.len() != 256 {
        return Err(Error::invalid("out must hold 256 heights"));
    }
    let level = w.level()?;
    let chunk = level
        .chunks
        .chunk(hybrid_base::ChunkPos::new(chunk_x, chunk_z))
        .ok_or_else(|| Error::new(status::NOT_LOADED, "the chunk is not loaded"))?;
    let min_y = chunk.chunk.min_y();
    let Some(map) = chunk.chunk.heightmaps().get(kind) else {
        out.fill(min_y);
        return Ok(());
    };
    for (i, slot) in out.iter_mut().enumerate() {
        let (x, z) = ((i & 15) as u32, (i >> 4) as u32);
        *slot = i32::try_from(map.get(x, z)).unwrap_or(0) + min_y;
    }
    Ok(())
}

/// The persistent data of the block entity at `pos`; `None` when it has none.
fn values(level: &Level, pos: BlockPos) -> Result<Option<&Compound>> {
    let pos = at(pos);
    if level.block_entity(pos).is_none() {
        return Err(Error::not_found("no block entity there"));
    }
    Ok(level
        .block_entities
        .kept_foreign(pos)
        .and_then(|f| match f.get(BUKKIT_VALUES) {
            Some(Tag::Compound(c)) => Some(c),
            _ => None,
        }))
}

pub(super) fn data(
    w: &impl ReadWorld,
    pos: BlockPos,
    key: &str,
    out: &mut dyn FnMut(&DataValue),
) -> Result<()> {
    let key = persistent::key(key)?;
    let tag = values(w.level()?, pos)?
        .and_then(|d| d.get(&key))
        .ok_or_else(|| Error::not_found("no value under the key"))?;
    persistent::deliver(tag, out);
    Ok(())
}

pub(super) fn data_keys(
    w: &impl ReadWorld,
    pos: BlockPos,
    out: &mut dyn FnMut(&Str),
) -> Result<()> {
    if let Some(d) = values(w.level()?, pos)? {
        for (k, _) in d.iter() {
            out(&Str::new(k));
        }
    }
    Ok(())
}

/// Changes the persistent data of the block entity at `pos`; an empty compound goes.
fn edit(
    w: &mut impl LevelWrite,
    pos: BlockPos,
    f: impl FnOnce(&mut Compound) -> Result<()>,
) -> Result<()> {
    let level = w.level_mut()?;
    let mut d = values(level, pos)?.cloned().unwrap_or_default();
    f(&mut d)?;
    let value = (!d.is_empty()).then_some(Tag::Compound(d));
    level
        .block_entities
        .set_foreign(at(pos), BUKKIT_VALUES, value);
    Ok(())
}

pub(super) fn set_data(
    w: &mut impl LevelWrite,
    pos: BlockPos,
    key: &str,
    value: &DataValue,
) -> Result<()> {
    let key = persistent::key(key)?;
    let tag = persistent::to_tag(value)?;
    edit(w, pos, |d| {
        if d.get(&key).is_none() && d.len() >= data_limits::MAX_KEYS as usize {
            return Err(Error::new(status::LIMIT, "too many persistent data keys"));
        }
        d.insert(key, tag);
        Ok(())
    })
}

pub(super) fn remove_data(w: &mut impl LevelWrite, pos: BlockPos, key: &str) -> Result<()> {
    let key = persistent::key(key)?;
    edit(w, pos, |d| {
        d.remove(&key);
        Ok(())
    })
}

pub(super) fn entity_nbt_bytes(w: &impl ReadWorld, pos: BlockPos) -> Result<Vec<u8>> {
    let nbt = block_spawn::block_entity_nbt(w, [pos.x, pos.y, pos.z])?;
    super::items::named_nbt(&nbt)
}

pub(super) fn merge_entity_nbt_bytes(
    w: &mut impl LevelWrite,
    pos: BlockPos,
    nbt: &[u8],
) -> Result<()> {
    let nbt = super::items::read_nbt(nbt)?;
    Ok(block_spawn::merge_block_entity_nbt(
        w,
        [pos.x, pos.y, pos.z],
        &nbt,
    )?)
}

pub(super) fn update_state(
    w: &mut impl LevelWrite,
    pos: BlockPos,
    spec: &hybrid_abi::blocks::BlockUpdate,
) -> Result<bool> {
    if spec.size < hybrid_abi::size_of::<hybrid_abi::blocks::BlockUpdate>()
        || spec.force > 1
        || spec.mode & hybrid_abi::blocks::set_mode::VANILLA_FLAGS != 0
    {
        return Err(Error::invalid("invalid block update"));
    }
    let state =
        super::blocks::plugin_state(spec.state).ok_or_else(|| Error::invalid("unknown state"))?;
    let flags = super::blocks::mode_flags(spec.mode)?;
    let pos = at(pos);
    let level = w.level_mut()?;
    let current = level
        .loaded_block(pos)
        .ok_or_else(|| Error::code(status::NOT_LOADED))?;
    if (spec.force == 0 && current.block() != state.block())
        || (spec.identity != 0 && level.block_entity_identity(pos) != Some(spec.identity))
    {
        return Ok(false);
    }
    let bytes = super::field_bytes(spec, spec.nbt);
    let fields = if bytes.is_empty() {
        Compound::new()
    } else {
        let mut input = bytes;
        let mut budget = hybrid_nbt::Budget::input(bytes.len());
        let fields = hybrid_nbt::read::read_named(&mut input, &mut budget)
            .map_err(|_| Error::invalid("invalid block entity NBT"))?;
        if !input.is_empty() {
            return Err(Error::invalid("trailing block entity data"));
        }
        fields
    };
    if let Some(value) = fields.get("components") {
        super::items::strict_patch(
            value
                .as_compound()
                .ok_or_else(|| Error::invalid("invalid components"))?,
        )?;
    }
    if fields
        .get(BUKKIT_VALUES)
        .is_some_and(|v| v.as_compound().is_none())
    {
        return Err(Error::invalid("invalid persistent data"));
    }
    let remove = super::field_items(spec, spec.remove)
        .iter()
        .map(|&name| super::field_str(spec, name))
        .collect::<Result<Vec<_>>>()?;
    Ok(level.update_block_state(pos, state, flags, &fields, &remove))
}
