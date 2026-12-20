//! The structures at a position for natural spawning (`StructureManager.getAllStructuresAt`,
//! `structureHasPieceAt`, `getStructureAt`), read from the `structures` tag the world keeps
//! with every chunk (starts and references) and cached per chunk.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::ProtoChunk;
use hybrid_nbt::{Compound, Tag};

use crate::state::Level;

/// A box of block positions (`BoundingBox`, inclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBox {
    pub min: BlockPos,
    pub max: BlockPos,
}

impl BlockBox {
    /// `isInside(pos)`.
    pub fn contains(&self, p: BlockPos) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    fn of(v: &[i32]) -> Option<BlockBox> {
        (v.len() == 6).then(|| BlockBox {
            min: BlockPos::new(v[0], v[1], v[2]),
            max: BlockPos::new(v[3], v[4], v[5]),
        })
    }

    fn encapsulate(&mut self, o: &BlockBox) {
        self.min = BlockPos::new(
            self.min.x.min(o.min.x),
            self.min.y.min(o.min.y),
            self.min.z.min(o.min.z),
        );
        self.max = BlockPos::new(
            self.max.x.max(o.max.x),
            self.max.y.max(o.max.y),
            self.max.z.max(o.max.z),
        );
    }
}

/// A structure start of a chunk.
#[derive(Clone, Debug)]
pub struct Start {
    pub structure: Box<str>,
    /// The box around all pieces.
    pub bounds: BlockBox,
    pub pieces: Vec<BlockBox>,
}

/// The structure data of one chunk.
#[derive(Clone, Debug, Default)]
pub struct ChunkStructures {
    pub starts: Vec<Start>,
    /// Structure → chunks with its starts that reach into this chunk.
    pub references: Vec<(Box<str>, Vec<ChunkPos>)>,
}

impl ChunkStructures {
    /// Parses the `structures` tag of a chunk's stored data.
    pub fn parse(tag: &Compound) -> ChunkStructures {
        let mut out = ChunkStructures::default();
        if let Some(Tag::Compound(starts)) = tag.get("starts") {
            for (name, t) in starts.iter() {
                let Tag::Compound(c) = t else {
                    continue;
                };
                if c.get("id").and_then(Tag::as_str) == Some("INVALID") {
                    continue;
                }
                let mut pieces = Vec::new();
                if let Some(Tag::List(children)) = c.get("Children") {
                    for child in &children.0 {
                        if let Tag::Compound(p) = child
                            && let Some(Tag::IntArray(bb)) = p.get("BB")
                            && let Some(b) = BlockBox::of(bb)
                        {
                            pieces.push(b);
                        }
                    }
                }
                let Some(first) = pieces.first().copied() else {
                    continue;
                };
                let mut bounds = first;
                for p in &pieces[1..] {
                    bounds.encapsulate(p);
                }
                out.starts.push(Start {
                    structure: Box::from(name),
                    bounds,
                    pieces,
                });
            }
        }
        if let Some(Tag::Compound(refs)) = tag.get("References") {
            for (name, t) in refs.iter() {
                let Tag::LongArray(v) = t else {
                    continue;
                };
                let chunks = v.iter().map(|&l| ChunkPos::from_long(l)).collect();
                out.references.push((Box::from(name), chunks));
            }
        }
        out
    }

    fn start(&self, structure: &str) -> Option<&Start> {
        self.starts.iter().find(|s| &*s.structure == structure)
    }
}

/// A cache of parsed chunk structure data (per world, or per tile with parallel chunk ticks).
///
/// Entries are keyed by the chunk's stored data, so a reloaded chunk is parsed again. When the
/// cache reaches its sweep size, entries of chunks that are no longer loaded (or were reloaded)
/// are dropped and the next sweep waits until it has doubled again: it stays bounded by twice
/// the loaded chunks it was asked about, at amortised constant cost, and never drops the
/// chunks still in use.
#[derive(Debug, Default)]
pub struct StructureIndex {
    chunks: FxHashMap<ChunkPos, (usize, Arc<ChunkStructures>)>,
    /// The entry of the last chunk asked about (positions near each other ask for the same
    /// chunk in a row), checked by its key like the others.
    last: Option<(ChunkPos, usize, Arc<ChunkStructures>)>,
    /// Size at which the next sweep runs (at least [`MIN_SWEEP`]).
    sweep_at: usize,
}

/// The cache is not swept below this many chunks.
const MIN_SWEEP: usize = 4_096;

/// The cache key of a chunk's stored data.
fn key_of(chunk: &ProtoChunk) -> usize {
    chunk.extra.as_ref().map_or(0, |a| a.as_ptr() as usize)
}

/// The structure data of a chunk's stored data (empty without any).
fn parse_chunk(chunk: &ProtoChunk) -> ChunkStructures {
    chunk
        .extra
        .as_ref()
        .and_then(|bytes| {
            hybrid_nbt::read::read_network(
                &mut &bytes[..],
                &mut hybrid_nbt::read::Budget::file(),
            )
            .ok()
        })
        .and_then(|t| match t {
            Some(Tag::Compound(c)) => Some(c),
            _ => None,
        })
        .and_then(|c| match c.get("structures") {
            Some(Tag::Compound(s)) => Some(ChunkStructures::parse(s)),
            _ => None,
        })
        .unwrap_or_default()
}

/// The structures whose starts reach into a loaded chunk (`StructureManager.startsForStructure`
/// of all structures, Bukkit's `Chunk.getStructures`), each once with the box of its pieces.
/// Starts are read from their chunks at `StructureStarts` or later, full or not
/// ([`Chunks::structure_chunk`](hybrid_world::chunks::Chunks::structure_chunk)); starts in
/// chunks that are not loaded at all are left out. `None` when the chunk is not loaded.
pub fn chunk_structures(level: &Level, pos: ChunkPos) -> Option<Vec<(Box<str>, BlockBox)>> {
    level.chunks.chunk(pos)?;
    let own = parse_chunk(level.chunks.structure_chunk(pos)?);
    let mut out: Vec<(Box<str>, BlockBox)> = Vec::new();
    for (name, chunks) in &own.references {
        for &start_chunk in chunks {
            let Some(chunk) = level.chunks.structure_chunk(start_chunk) else {
                continue;
            };
            let starts = if start_chunk == pos {
                None
            } else {
                Some(parse_chunk(chunk))
            };
            let starts = starts.as_ref().unwrap_or(&own);
            if let Some(start) = starts.start(name)
                && !out.iter().any(|(n, b)| n == name && *b == start.bounds)
            {
                out.push((name.clone(), start.bounds));
            }
        }
    }
    Some(out)
}

impl StructureIndex {
    /// The structure data of a loaded chunk at `StructureStarts` or later, full or not (`None`
    /// otherwise): the starts of chunks around full ones that references point to.
    pub fn chunk(&mut self, level: &Level, pos: ChunkPos) -> Option<Arc<ChunkStructures>> {
        self.chunk_near(level, pos, None)
    }

    /// [`Self::chunk`] where `near` may be the chunk at `pos` already at hand (no lookup).
    fn chunk_near(
        &mut self,
        level: &Level,
        pos: ChunkPos,
        near: Option<&ProtoChunk>,
    ) -> Option<Arc<ChunkStructures>> {
        let chunk = match near {
            Some(c) if c.pos == pos => c,
            _ => level.chunks.structure_chunk(pos)?,
        };
        let key = key_of(chunk);
        if let Some((p, k, s)) = &self.last
            && *p == pos
            && *k == key
        {
            return Some(Arc::clone(s));
        }
        let found = self.lookup(level, pos, chunk, key);
        self.last = Some((pos, key, Arc::clone(&found)));
        Some(found)
    }

    /// The entry of `chunk` at `pos` from the cache, parsed when it is missing or stale.
    fn lookup(
        &mut self,
        level: &Level,
        pos: ChunkPos,
        chunk: &ProtoChunk,
        key: usize,
    ) -> Arc<ChunkStructures> {
        if let Some((k, s)) = self.chunks.get(&pos)
            && *k == key
        {
            return Arc::clone(s);
        }
        let parsed = parse_chunk(chunk);
        if self.chunks.len() >= self.sweep_at.max(MIN_SWEEP) {
            self.chunks.retain(|&p, (k, _)| {
                level
                    .chunks
                    .structure_chunk(p)
                    .is_some_and(|c| key_of(c) == *k)
            });
            self.sweep_at = self.chunks.len() * 2;
        }
        let parsed = Arc::new(parsed);
        self.chunks.insert(pos, (key, Arc::clone(&parsed)));
        parsed
    }

    /// The structures whose starts reach `pos`, with whether `pos` is in one of their pieces
    /// (`structureHasPieceAt`) and in their whole box (`getBoundingBox().isInside`).
    pub fn structures_at(&mut self, level: &Level, pos: BlockPos, f: impl FnMut(&str, bool, bool)) {
        self.structures_at_of(level, pos, None, |_| true, f);
    }

    /// [`Self::structures_at`] for the structures `wanted` accepts; the others are not looked
    /// up. `near` may be the chunk of `pos` already at hand.
    pub fn structures_at_of(
        &mut self,
        level: &Level,
        pos: BlockPos,
        near: Option<&ProtoChunk>,
        wanted: impl Fn(&str) -> bool,
        mut f: impl FnMut(&str, bool, bool),
    ) {
        let Some(here) = self.chunk_near(level, pos.chunk(), near) else {
            return;
        };
        for (name, refs) in &here.references {
            if !wanted(name) {
                continue;
            }
            let (mut in_piece, mut in_box) = (false, false);
            for &c in refs {
                let Some(other) = self.chunk(level, c) else {
                    continue;
                };
                if let Some(start) = other.start(name) {
                    in_box |= start.bounds.contains(pos);
                    in_piece |= start.pieces.iter().any(|p| p.contains(pos));
                }
            }
            if in_piece || in_box {
                f(name, in_piece, in_box);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_nbt::List;

    #[test]
    fn parses_starts_and_references() {
        let mut piece = Compound::new();
        piece.insert("BB", vec![0, 60, 0, 6, 66, 8]);
        let mut start = Compound::new();
        start.insert("id", "minecraft:swamp_hut");
        start.insert("Children", List(vec![Tag::Compound(piece)]));
        let mut starts = Compound::new();
        starts.insert("minecraft:swamp_hut", start);
        let mut refs = Compound::new();
        refs.insert("minecraft:swamp_hut", Tag::LongArray(vec![0]));
        let mut tag = Compound::new();
        tag.insert("starts", starts);
        tag.insert("References", refs);
        let s = ChunkStructures::parse(&tag);
        assert_eq!(s.starts.len(), 1);
        assert!(s.starts[0].bounds.contains(BlockPos::new(3, 62, 3)));
        assert_eq!(s.references[0].1, vec![ChunkPos::new(0, 0)]);
    }
}
