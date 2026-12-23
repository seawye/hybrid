//! What a plugin generator's populate step adds besides blocks: the entities and block
//! entities it returns, checked against the areas of its call, and the block entities its areas
//! already hold.

use hybrid_abi as abi;
use hybrid_abi::slots::{GenBlockEntity, GenChunk};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::chunk::Chunk;
use hybrid_chunk::slots::{Neighbours, ProtoChunk};
use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, List, Tag};

use super::{Area, valid_state};

/// The server's form of a position the host checked.
pub(super) fn block_pos(pos: abi::BlockPos) -> BlockPos {
    BlockPos::new(pos.x, pos.y, pos.z)
}

/// Only positions in the batch's writable area can receive generation entities.
pub(super) fn population_entity(
    entity: Compound,
    records: &[GenChunk],
) -> Option<(ChunkPos, Compound)> {
    entity.get("id")?.as_str()?;
    let at = hybrid_game::mob::nbt_vec3(entity.get("Pos"))?;
    if !at.x.is_finite() || !at.y.is_finite() || !at.z.is_finite() {
        return None;
    }
    let pos = hybrid_base::BlockPos::containing(at.x, at.y, at.z).chunk();
    records
        .iter()
        .any(|r| {
            pos.x.abs_diff(r.x) <= r.radius
                && pos.z.abs_diff(r.z) <= r.radius
                && (f64::from(r.min_y)..f64::from(r.min_y) + f64::from(r.height)).contains(&at.y)
        })
        .then_some((pos, entity))
}

pub(super) fn population_block(
    record: &mut Compound,
    records: &[GenChunk],
) -> Option<(BlockPos, u16, Compound)> {
    let int = |c: &Compound, k: &str| match c.get(k) {
        Some(Tag::Int(n)) => Some(*n),
        _ => None,
    };
    let (cx, cz) = (int(record, "cx")?, int(record, "cz")?);
    let r = records.iter().find(|r| r.x == cx && r.z == cz)?;
    let Tag::Compound(data) = record.remove("block_entity")? else {
        return None;
    };
    let pos = BlockPos::new(int(&data, "x")?, int(&data, "y")?, int(&data, "z")?);
    let chunk = pos.chunk();
    if chunk.x.abs_diff(cx) > r.radius
        || chunk.z.abs_diff(cz) > r.radius
        || pos.y < r.min_y
        || pos.y.abs_diff(r.min_y) >= r.height
    {
        return None;
    }
    let kind = hybrid_data::registry::BLOCK_ENTITY_TYPE.id(data.get("id")?.as_str()?)?;
    Some((pos, kind, data))
}

pub(super) fn block_kind(chunk: &Chunk, at: BlockPos) -> Option<u16> {
    chunk
        .block(
            (at.x & 15).cast_unsigned(),
            at.y,
            (at.z & 15).cast_unsigned(),
        )
        .map(|state| BlockState(state).block().info().block_entity)
        .filter(|&kind| kind != u16::MAX)
}

/// Borrow only from the same proto chunks that supplied the block array. No chunk
/// is mutated or cloned until the synchronous callback has consumed the records.
pub(super) fn existing_tiles(chunk: &ProtoChunk, area: u32, out: &mut Vec<GenBlockEntity>) {
    for tile in &chunk.block_entities {
        let pos = tile.pos;
        if pos.chunk() != chunk.pos || block_kind(&chunk.chunk, pos) != tile.kind {
            continue;
        }
        let Some(kind) = tile
            .kind
            .and_then(|k| hybrid_data::registry::BLOCK_ENTITY_TYPE.name(k))
        else {
            continue;
        };
        out.push(GenBlockEntity {
            size: abi::size_of::<GenBlockEntity>(),
            area,
            pos: abi::BlockPos {
                x: pos.x,
                y: pos.y,
                z: pos.z,
            },
            kind: abi::Str::new(kind),
            nbt: abi::Bytes::new(&tile.nbt),
        });
    }
}

pub(super) fn prune_tiles(chunk: &mut ProtoChunk) {
    chunk
        .block_entities
        .retain(|tile| tile.kind.is_none() || block_kind(&chunk.chunk, tile.pos) == tile.kind);
}

pub(super) type TileChanges = std::collections::BTreeMap<BlockPos, (u16, Compound)>;
pub(super) type StoredTiles =
    std::collections::BTreeMap<BlockPos, hybrid_chunk::slots::BlockEntityData>;

/// A populator sees the block array, not the contents of containers made by features.
/// Keep unmentioned fields on the current block entity. Loot and explicit items are exclusive.
pub(super) fn prepare_tiles(
    group: &[ProtoChunk],
    neighbours: &Neighbours<'_>,
    tiles: std::collections::BTreeMap<ChunkPos, TileChanges>,
    area: &Area,
    blocks: &[Vec<u32>],
) -> Option<Vec<(ChunkPos, StoredTiles)>> {
    let mut changes = Vec::new();
    for (pos, mut added) in tiles {
        let chunk = group
            .iter()
            .find(|c| c.pos == pos)
            .or_else(|| neighbours.get(pos))?;
        // Check the returned array before altering any chunk, including its stored entities.
        let (ox, oz, states) = group.iter().zip(blocks).find_map(|(center, states)| {
            area.chunks(center.pos)
                .find(|&(_, _, p)| p == pos)
                .map(|(x, z, _)| (x, z, states))
        })?;
        for (at, (kind, data)) in &added {
            let y = at.y.abs_diff(area.min_y) as usize;
            let index = area.block_index(
                ox,
                oz,
                y / 16,
                (at.x & 15).cast_unsigned() as usize,
                y % 16,
                (at.z & 15).cast_unsigned() as usize,
            );
            let block = BlockState(valid_state(*states.get(index)?)?).block();
            if block.info().block_entity != *kind
                || (data.get("Items").is_some()
                    && data.get("LootTable").and_then(Tag::as_str).is_some())
            {
                return None;
            }
        }
        for old in &chunk.block_entities {
            let Some((kind, patch)) = added.get_mut(&old.pos) else {
                continue;
            };
            if *kind != old.kind? || old.kind != block_kind(&chunk.chunk, old.pos) {
                continue;
            }
            let mut input = &*old.nbt;
            let mut budget = hybrid_nbt::Budget::record(old.nbt.len());
            let Tag::Compound(mut data) =
                hybrid_nbt::read::read_network(&mut input, &mut budget).ok()??
            else {
                return None;
            };
            if patch.get("Items").is_some() {
                data.remove("LootTable");
                data.remove("LootTableSeed");
            } else if patch.get("LootTable").and_then(Tag::as_str).is_some() {
                data.remove("Items");
            }
            data.merge(patch);
            *patch = data;
        }
        let mut stored = StoredTiles::new();
        for (at, (kind, data)) in added {
            let mut bytes = Vec::new();
            hybrid_nbt::write::write_network_compound(&data, &mut bytes).ok()?;
            stored.insert(
                at,
                hybrid_chunk::slots::BlockEntityData {
                    pos: at,
                    kind: Some(kind),
                    nbt: bytes.into(),
                },
            );
        }
        changes.push((pos, stored));
    }
    Some(changes)
}

/// Use the same stored list as terrain features. The world consumes it once on
/// promotion to a full chunk, including when a partial chunk was saved and reloaded.
pub(super) fn append_entities(chunk: &mut ProtoChunk, added: Vec<Tag>) -> Option<()> {
    let mut tags = match &chunk.extra {
        Some(bytes) => {
            let Tag::Compound(tags) = hybrid_nbt::read::read_network(
                &mut &bytes[..],
                &mut hybrid_nbt::read::Budget::record(bytes.len()),
            )
            .ok()??
            else {
                return None;
            };
            tags
        }
        None => Compound::new(),
    };
    match tags.get_mut("entities") {
        Some(Tag::List(list)) => list.0.extend(added),
        None => tags.insert("entities", List(added)),
        Some(_) => return None,
    }
    let mut bytes = Vec::new();
    hybrid_nbt::write::write_network_compound(&tags, &mut bytes).ok()?;
    chunk.extra = Some(bytes.into());
    chunk.plugin_writes.entities = true;
    Some(())
}
