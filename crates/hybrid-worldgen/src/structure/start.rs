//! `StructureStart`: the generated pieces of one structure in its start chunk, and how chunks
//! find the starts that reach them (`createReferences`, `StructureManager.startsForStructure`).

use hybrid_base::jcast;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::{StructureDecision, StructureHook, StructurePart};

use hybrid_nbt::{Compound, List, Tag};

use super::piece::{PieceContext, StructurePiece, create_bounding_box, data_2d};
use super::{StructureId, StructureRegistry};
use crate::proto::ProtoChunk;
use crate::template::BoundingBox;

/// `StructureStart`: a valid start (Vanilla's `INVALID_START` is never stored).
///
/// Starts are shared (`Arc`) between the start chunk, which stores them, and every chunk that
/// references them. Pieces may change while they are placed (`ScatteredFeaturePiece` settles
/// its height in the first chunk it is placed in, chests remember that they were placed), and
/// later chunks see those changes, as in Vanilla; the pieces are therefore behind a lock.
#[derive(Debug)]
pub struct StructureStart {
    structure: StructureId,
    chunk_pos: ChunkPos,
    references: AtomicI32,
    /// `getBoundingBox()`: computed once from the pieces as generated (Vanilla caches it on
    /// first use, which is the `structure_references` stage, before any piece is placed).
    bounding_box: BoundingBox,
    pieces: Mutex<Vec<Box<dyn StructurePiece>>>,
}

impl StructureStart {
    /// `new StructureStart(structure, chunkPos, references, pieces)`; `None` without pieces
    /// (an invalid start). `bounding_box` is the structure's `adjustBoundingBox` of the pieces'
    /// box.
    pub fn new(
        structure: StructureId,
        chunk_pos: ChunkPos,
        references: i32,
        pieces: Vec<Box<dyn StructurePiece>>,
        adjust: impl FnOnce(BoundingBox) -> BoundingBox,
    ) -> Option<Self> {
        let bounding_box = adjust(create_bounding_box(&pieces)?);
        Some(Self {
            structure,
            chunk_pos,
            references: AtomicI32::new(references),
            bounding_box,
            pieces: Mutex::new(pieces),
        })
    }

    /// `getStructure()`.
    pub fn structure(&self) -> StructureId {
        self.structure
    }

    /// `getChunkPos()`.
    pub fn chunk_pos(&self) -> ChunkPos {
        self.chunk_pos
    }

    /// `getBoundingBox()`.
    pub fn bounding_box(&self) -> BoundingBox {
        self.bounding_box
    }

    /// `getReferences()`.
    pub fn references(&self) -> i32 {
        self.references.load(Ordering::Relaxed)
    }

    /// `addReference()`.
    pub fn add_reference(&self) {
        self.references.fetch_add(1, Ordering::Relaxed);
    }

    /// `canBeReferenced()`.
    pub fn can_be_referenced(&self) -> bool {
        self.references() < 1
    }

    /// `createTag(context, chunkPos)` of a valid start: `ChunkX`, `ChunkZ`, `references` and the
    /// pieces (`Children`) with their `createTag` (`id`, `BB`, `O`, `GD` and the
    /// piece's own fields).
    pub fn create_tag(&self) -> Compound {
        let children: Vec<Tag> = self
            .pieces()
            .iter()
            .map(|piece| {
                let bb = piece.bounding_box();
                let mut tag = Compound::new()
                    .with("id", piece.base().kind)
                    .with(
                        "BB",
                        vec![
                            bb.min_x(),
                            bb.min_y(),
                            bb.min_z(),
                            bb.max_x(),
                            bb.max_y(),
                            bb.max_z(),
                        ],
                    )
                    .with(
                        "O",
                        piece.orientation().map_or(-1, |o| jcast::len(data_2d(o))),
                    )
                    .with("GD", piece.gen_depth());
                if let Some(data) = piece.additional_save_data() {
                    for (name, value) in data.iter() {
                        tag.insert(name, value.clone());
                    }
                }
                Tag::Compound(tag)
            })
            .collect();
        Compound::new()
            .with("ChunkX", self.chunk_pos.x)
            .with("ChunkZ", self.chunk_pos.z)
            .with("references", self.references())
            .with("Children", Tag::List(List(children)))
    }

    /// `getPieces()`, locked: generation threads that place the same structure wait for it,
    /// so no plugin code may run while it is held ([`assert_no_pieces_held`]).
    pub fn pieces(&self) -> Pieces<'_> {
        let guard = self.pieces.lock().unwrap_or_else(PoisonError::into_inner);
        #[cfg(debug_assertions)]
        PIECES_HELD.set(PIECES_HELD.get() + 1);
        Pieces(guard)
    }

    /// [`Self::place_in_chunk`] behind the plugins' structure `hook` where one listens: left
    /// out, placed as always, or placed with the region's writes going through the plugins'
    /// transformers. Asking costs one check without a listener; the random state is the same
    /// either way.
    pub fn place_hooked(
        &self,
        registry: &StructureRegistry,
        hook: Option<&dyn StructureHook>,
        ctx: &mut PieceContext<'_, '_>,
        chunk_bb: &mut BoundingBox,
        chunk_pos: ChunkPos,
    ) {
        let decision = match hook {
            Some(hook) if hook.wants() => {
                assert_no_pieces_held("a structure hook");
                let bb = &self.bounding_box;
                hook.placing(&StructurePart {
                    structure: registry.structure(self.structure).name.as_str(),
                    chunk: chunk_pos,
                    bounds: (
                        BlockPos::new(bb.min_x(), bb.min_y(), bb.min_z()),
                        BlockPos::new(bb.max_x(), bb.max_y(), bb.max_z()),
                    ),
                })
            }
            _ => StructureDecision::Place,
        };
        match decision {
            StructureDecision::Place => self.place_in_chunk(registry, ctx, chunk_bb, chunk_pos),
            StructureDecision::Skip => {}
            StructureDecision::Transform(mut transform) => {
                // The pieces are locked while the part is placed; the transformers run after,
                // so no plugin code runs under that lock (another generation thread placing
                // the same structure waits for it).
                ctx.level.record_structure_writes();
                self.place_in_chunk(registry, ctx, chunk_bb, chunk_pos);
                ctx.level.apply_transform(&mut *transform);
            }
        }
    }

    /// `placeInChunk(level, structureManager, generator, random, chunkBB, chunkPos)`: post
    /// processes every piece that intersects `chunk_bb`, then the structure's `afterPlace`.
    pub fn place_in_chunk(
        &self,
        registry: &StructureRegistry,
        ctx: &mut PieceContext<'_, '_>,
        chunk_bb: &mut BoundingBox,
        chunk_pos: ChunkPos,
    ) {
        let mut pieces = self.pieces();
        let Some(first) = pieces.first() else {
            return;
        };
        let center_bb = *first.bounding_box();
        let center = center_bb.center();
        let reference = BlockPos::new(center.x, center_bb.min_y(), center.z);
        ctx.level.set_placing(Some(self.structure));
        for piece in pieces.iter_mut() {
            if piece.bounding_box().intersects(chunk_bb) {
                piece.post_process(ctx, chunk_bb, chunk_pos, reference);
            }
        }
        registry.structure(self.structure).kind.after_place(
            ctx,
            chunk_bb,
            chunk_pos,
            &mut pieces[..],
        );
        ctx.level.set_placing(None);
    }
}

#[cfg(debug_assertions)]
thread_local! {
    /// The pieces' locks ([`StructureStart::pieces`]) this thread holds.
    static PIECES_HELD: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// The locked pieces of a structure start ([`StructureStart::pieces`]).
#[derive(Debug)]
pub struct Pieces<'a>(MutexGuard<'a, Vec<Box<dyn StructurePiece>>>);

impl std::ops::Deref for Pieces<'_> {
    type Target = Vec<Box<dyn StructurePiece>>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Pieces<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for Pieces<'_> {
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        PIECES_HELD.set(PIECES_HELD.get().saturating_sub(1));
    }
}

/// Fails (debug builds) when this thread holds the pieces of a structure start while it is
/// about to run plugin code (`what`): another generation thread placing the same structure
/// would wait for the plugin, and a plugin that waits for that thread would never return.
#[inline]
pub fn assert_no_pieces_held(what: &str) {
    #[cfg(debug_assertions)]
    assert!(
        PIECES_HELD.get() == 0,
        "{what} runs while this thread holds the pieces of a structure start"
    );
    #[cfg(not(debug_assertions))]
    let _ = what;
}

/// The starts stored in one chunk (`ChunkAccess.structureStarts`), in insertion order.
pub type ChunkStarts = Vec<(StructureId, Arc<StructureStart>)>;

/// The structure starts of the 17×17 chunks around a chunk, as `createReferences` reads them
/// (`Stage::StructureReferences` needs radius 8 of `Stage::StructureStarts`).
#[derive(Clone, Debug)]
pub struct NeighbourStarts {
    center: ChunkPos,
    /// Per chunk, `dx` outer and `dz` inner over `-8..=8` (Vanilla's loop order).
    chunks: Vec<ChunkStarts>,
}

/// `createReferences` range.
pub const REFERENCE_RANGE: i32 = 8;

impl NeighbourStarts {
    /// Collects the starts of the chunks within [`REFERENCE_RANGE`] of `center`; `chunk(dx, dz)`
    /// returns the chunk at that offset, which must have finished `Stage::StructureStarts`.
    pub fn collect<'a>(
        center: ChunkPos,
        mut chunk: impl FnMut(i32, i32) -> &'a ProtoChunk,
    ) -> Self {
        Self::from_starts(center, |dx, dz| chunk(dx, dz).structure_starts().clone())
    }

    /// Like [`Self::collect`], with `starts(dx, dz)` returning the starts of the chunk at that
    /// offset.
    pub fn from_starts(center: ChunkPos, mut starts: impl FnMut(i32, i32) -> ChunkStarts) -> Self {
        let mut chunks = Vec::with_capacity(((2 * REFERENCE_RANGE + 1) as usize).pow(2));
        for dx in -REFERENCE_RANGE..=REFERENCE_RANGE {
            for dz in -REFERENCE_RANGE..=REFERENCE_RANGE {
                chunks.push(starts(dx, dz));
            }
        }
        Self { center, chunks }
    }

    /// The centre chunk.
    pub fn center(&self) -> ChunkPos {
        self.center
    }

    /// The starts of each chunk in `createReferences` order: source x outer, z inner.
    pub fn iter(&self) -> impl Iterator<Item = (ChunkPos, &ChunkStarts)> {
        let side = 2 * REFERENCE_RANGE + 1;
        self.chunks.iter().enumerate().map(move |(i, starts)| {
            let i = jcast::len(i);
            let pos = ChunkPos::new(
                self.center.x + i / side - REFERENCE_RANGE,
                self.center.z + i % side - REFERENCE_RANGE,
            );
            (pos, starts)
        })
    }
}

/// The starts a chunk references (`StructureManager.startsForStructure` over the chunk's
/// references), as the terrain stage (`Beardifier`) and the features stage read them.
///
/// Entries are grouped per structure in the order the chunk's references were first added;
/// within a structure they follow the reference set's iteration order (fastutil
/// `LongOpenHashSet`, see [`super::long_set`]). Cloning is cheap.
#[derive(Clone, Debug, Default)]
pub struct ReferencedStarts {
    entries: Arc<[(StructureId, Arc<StructureStart>)]>,
}

impl ReferencedStarts {
    /// No starts (a world without structures, or a chunk no structure reaches).
    pub fn empty() -> Self {
        Self::default()
    }

    /// Resolves the references of `chunk` (past `Stage::StructureReferences`): `starts_at(pos)`
    /// returns the chunk at a referenced position (within 8 chunks, past
    /// `Stage::StructureStarts`); references to chunks without a start of the structure are
    /// skipped, as `fillStartsForStructure` does.
    pub fn collect<'a>(
        chunk: &ProtoChunk,
        mut starts_at: impl FnMut(ChunkPos) -> &'a ProtoChunk,
    ) -> Self {
        Self::collect_with(chunk, |pos, structure| {
            starts_at(pos).start_for_structure(structure).cloned()
        })
    }

    /// Like [`Self::collect`], with `start_of(pos, structure)` returning the start of the
    /// structure in the chunk at `pos`, if there is one.
    pub fn collect_with(
        chunk: &ProtoChunk,
        mut start_of: impl FnMut(ChunkPos, StructureId) -> Option<Arc<StructureStart>>,
    ) -> Self {
        let mut entries = Vec::new();
        for (structure, references) in chunk.structure_references() {
            for key in references.iter() {
                if let Some(start) = start_of(ChunkPos::from_long(key), *structure) {
                    entries.push((*structure, start));
                }
            }
        }
        Self {
            entries: entries.into(),
        }
    }

    /// Every referenced start.
    pub fn all(&self) -> &[(StructureId, Arc<StructureStart>)] {
        &self.entries
    }

    /// Whether no start is referenced.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `startsForStructure(sectionPos, structure)`.
    pub fn for_structure(
        &self,
        structure: StructureId,
    ) -> impl Iterator<Item = &Arc<StructureStart>> {
        self.entries
            .iter()
            .filter(move |(s, _)| *s == structure)
            .map(|(_, start)| start)
    }
}
