//! Light after block changes: only the cells a change can reach are recomputed.
//!
//! Light is the largest fixed point of "source level, or the best neighbour minus the cost of
//! the step". Normally the changes run through Vanilla's queue (`LightEngine.runLightUpdates`):
//! from every changed cell, the decrease clears the neighbours darker than the cell (light
//! that may have come through it), the brighter neighbours light the cleared cells again, and
//! the increase spreads the new light. It only visits the cells whose light can change.
//!
//! In two rare cases (see `Update::incremental`) a change instead resets the box it can reach:
//! with `L` the highest level stored at the block and its six neighbours (or the level the new
//! block emits), the cells within `L - 1` steps. Such a box is propagated again from the
//! sources inside it and from the stored levels of the cells around it. Both equal a
//! recomputation of the whole area ([`crate::BfsLightEngine::relight_area`]).
//!
//! Sky light sources are the cells at and above a column's lowest source
//! (`ChunkSkyLightSources`). Only sources hold level 15, so the lowest source before the change
//! is read from the stored light, the one after it from the blocks; the cells between them
//! switch (sources removed are decreased, sources added increased, or both get a box). Columns
//! of chunks without a change keep their sources.
#![allow(
    clippy::cast_possible_truncation,
    reason = "cell and section indices of a light region fit their packed u32 form"
)]

use hybrid_base::jcast;
use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos, Direction};
use hybrid_chunk::SectionBlocks;
use hybrid_chunk::facts::AIR;
use hybrid_chunk::light::{ChunkLight, LightNibbles, NIBBLE_BYTES};
use hybrid_chunk::packet::SectionMask;
use hybrid_chunk::slots::{ChunkStatus, Neighbours, ProtoChunk};

use crate::facts::LightFacts;
use crate::lowest_source;

/// Marks a level that is not recomputed: the cells around the box and cells without a chunk.
const FIXED: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Sky,
    Block,
}

/// A box of cells, inclusive: x and z in blocks, y in cells above the bottom of the world (the
/// layers below and above the world are -16..0 and `height..height + 16`).
#[derive(Clone, Copy, Debug)]
struct Region {
    min: [i32; 3],
    max: [i32; 3],
}

impl Region {
    fn volume(&self) -> i64 {
        (0..3)
            .map(|axis| i64::from(self.max[axis] - self.min[axis] + 1))
            .product()
    }

    fn union(&self, other: &Region) -> Region {
        Region {
            min: [0, 1, 2].map(|axis| self.min[axis].min(other.min[axis])),
            max: [0, 1, 2].map(|axis| self.max[axis].max(other.max[axis])),
        }
    }
}

/// Adds a box, joined with the boxes it shares enough cells with that one box is less work than
/// two. A joined box must stay within the chunks of the update with the cells around it: those
/// cells hold the light from outside the box. Chunks of the update whose light is not
/// initialised yet hold no light and take none in any box (their cells stay dark and fixed), so
/// a joined box may cover them: a features step writes next to such a chunk.
fn add_region(area: &Neighbours<'_>, regions: &mut Vec<Region>, mut region: Region) {
    let covered = |region: &Region| {
        (((region.min[2] - 1) >> 4)..=((region.max[2] + 1) >> 4)).all(|cz| {
            (((region.min[0] - 1) >> 4)..=((region.max[0] + 1) >> 4))
                .all(|cx| area.get(ChunkPos::new(cx, cz)).is_some())
        })
    };
    while let Some(index) = regions.iter().position(|other| {
        let union = other.union(&region);
        union.volume() <= other.volume() + region.volume() && covered(&union)
    }) {
        region = regions.swap_remove(index).union(&region);
    }
    regions.push(region);
}

/// A light layer for reading.
enum View<'a> {
    Uniform(u8),
    Data(&'a [u8; NIBBLE_BYTES]),
    /// An absent sky layer below a data layer repeats that layer's bottom row.
    Row(&'a [u8; NIBBLE_BYTES]),
}

impl View<'_> {
    #[inline]
    fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        let nibble = |data: &[u8; NIBBLE_BYTES], y: usize| {
            let index = (y << 8) | (z << 4) | x;
            (data[index >> 1] >> ((index & 1) * 4)) & 15
        };
        match self {
            View::Uniform(level) => *level,
            View::Data(data) => nibble(data, y),
            View::Row(data) => nibble(data, 0),
        }
    }

    fn to_bytes(&self) -> [u8; NIBBLE_BYTES] {
        match self {
            View::Uniform(level) => [level * 0x11; NIBBLE_BYTES],
            View::Data(data) => **data,
            View::Row(data) => {
                let mut bytes = [0; NIBBLE_BYTES];
                for row in bytes.as_chunks_mut::<128>().0 {
                    row.copy_from_slice(&data[..128]);
                }
                bytes
            }
        }
    }
}

/// Layer `layer` of a chunk's light. An absent block light layer is dark; an absent sky light
/// layer continues the data above it and is full sky light above all data, as on the client.
fn view(light: &ChunkLight, kind: Kind, layer: usize) -> View<'_> {
    let layers = match kind {
        Kind::Sky => light.sky(),
        Kind::Block => light.block(),
    };
    match (&layers[layer], kind) {
        (LightNibbles::Uniform(level), _) => View::Uniform(*level),
        (LightNibbles::Data(data), _) => View::Data(data),
        (LightNibbles::Absent, Kind::Block) => View::Uniform(0),
        (LightNibbles::Absent, Kind::Sky) => {
            for above in &layers[layer + 1..] {
                match above {
                    LightNibbles::Absent => {}
                    LightNibbles::Uniform(level) => return View::Uniform(*level),
                    LightNibbles::Data(data) => return View::Row(data),
                }
            }
            View::Uniform(15)
        }
    }
}

/// The layer for `bytes`: without an array when every level is the same.
fn layer_of(bytes: &[u8; NIBBLE_BYTES]) -> LightNibbles {
    let first = bytes[0];
    if first & 15 == first >> 4 && bytes.iter().all(|&byte| byte == first) {
        LightNibbles::Uniform(first & 15)
    } else {
        LightNibbles::Data(Arc::new(*bytes))
    }
}

/// Chunks whose light layers exist: light is read from and written into them.
fn usable(chunk: &ProtoChunk) -> bool {
    chunk.status >= ChunkStatus::InitializeLight
}

/// The light of the chunks whose light changes by the block changes at `changes`.
/// `below_world_data`: the world holds light data below the world somewhere (Vanilla's
/// `currentLowestY` is below the world), so sky light fills it from empty sections.
pub(crate) fn update(
    has_sky: bool,
    below_world_data: bool,
    changes: &[BlockPos],
    area: &Neighbours<'_>,
) -> Vec<(ChunkPos, ChunkLight)> {
    let Some(any) = area.iter().next() else {
        return Vec::new();
    };
    let mut update = Update {
        area,
        facts: LightFacts::get(),
        min_y: any.chunk.min_y(),
        height: jcast::len(any.chunk.section_count()) * 16,
        fill_below: has_sky && below_world_data,
        store: FxHashMap::default(),
        light: FxHashMap::default(),
        lowest: FxHashMap::default(),
        scratch: Scratch::default(),
    };
    let mut changes: Vec<BlockPos> = changes
        .iter()
        .copied()
        .filter(|pos| {
            (0..update.height).contains(&(pos.y - update.min_y))
                && area.get(pos.chunk()).is_some_and(usable)
        })
        .collect();
    changes.sort_unstable_by_key(|pos| (pos.x, pos.z, pos.y));
    changes.dedup();
    let mut chunks: Vec<ChunkPos> = changes.iter().map(|pos| pos.chunk()).collect();
    chunks.sort_unstable();
    chunks.dedup();

    // The layers kept around the changed chunks, from their blocks after the changes. Vanilla
    // creates the layers that become kept when a section stops being empty
    // (`updateSectionStatus`), before the light propagates: from the light above as it was. A
    // layer the propagation does not reach keeps that copy, it does not follow the data above.
    let mut around: Vec<ChunkPos> = chunks
        .iter()
        .flat_map(|pos| {
            (-1..=1)
                .flat_map(move |dz| (-1..=1).map(move |dx| ChunkPos::new(pos.x + dx, pos.z + dz)))
        })
        .collect();
    around.sort_unstable();
    around.dedup();
    let kept: Vec<(ChunkPos, SectionMask, bool)> = around
        .into_iter()
        .filter_map(|pos| update.kept(pos))
        .collect();
    for (pos, kept, _) in &kept {
        update.fit_kept(*pos, kept, has_sky, false);
    }

    let mut switches = Vec::new();
    if has_sky {
        for &pos in &chunks {
            update.sky_columns(pos, &changes, &mut switches);
        }
    }
    if update.incremental(has_sky, &changes) {
        let mut block = Queue::new(Kind::Block);
        update.seed_block(&mut block, &changes);
        update.run(&mut block);
        update.write_back(block);
        if has_sky {
            let mut sky = Queue::new(Kind::Sky);
            update.seed_sky(&mut sky, &changes, &switches);
            update.run(&mut sky);
            update.write_back(sky);
        }
    } else {
        update.recompute_boxes(has_sky, &changes, &switches);
    }
    // The layers each chunk keeps follow the sections with blocks around it.
    for (pos, kept, complete) in kept {
        update.fit_kept(pos, &kept, has_sky, complete);
    }
    // The changed columns' sky light sources follow their blocks again.
    if has_sky {
        for &pos in &changes {
            update.end_sources_reset(pos);
        }
    }
    update.light.into_iter().collect()
}

/// The part of a recompute buffer in one section of one chunk: (chunk, section, lowest cell of
/// the section, cell ranges).
type Part<'a> = (&'a ProtoChunk, i32, [i32; 3], [i32; 3], [i32; 3]);

/// The buffer of a recomputed box: its lowest cell and its size in cells.
#[derive(Clone, Copy)]
struct Frame {
    origin: [i32; 3],
    size: [usize; 3],
}

#[derive(Default)]
struct Scratch {
    state: Vec<u16>,
    old: Vec<u8>,
    new: Vec<u8>,
    queue: [Vec<u32>; 16],
}

/// Directions as a mask of `1 << Direction as u8`.
const ALL_DIRECTIONS: u8 = 0x3F;
/// No light layer for the cells of a section key.
const NOT_STORED: u32 = u32::MAX;

#[inline]
fn step(cell: [i32; 3], dir: Direction) -> [i32; 3] {
    let [dx, dy, dz] = dir.normal();
    [cell[0] + dx, cell[1] + dy, cell[2] + dz]
}

/// A light layer the queue reads and writes, copied on first use.
struct Slot<'a> {
    chunk: &'a ProtoChunk,
    layer: usize,
    /// `None`: a layer below or above the world, all air.
    blocks: Option<SectionBlocks<'a>>,
    levels: Box<[u8; NIBBLE_BYTES]>,
    dirty: bool,
}

/// The cells whose light the queue still has to lower or raise, and the layers it works on.
struct Queue<'a> {
    kind: Kind,
    /// Section key (x, layer below the world -1, z; in sections) to slot.
    index: FxHashMap<[i32; 3], u32>,
    last: ([i32; 3], u32),
    slots: Vec<Slot<'a>>,
    /// (cell, level it had, directions to look at).
    decrease: Vec<([i32; 3], u8, u8)>,
    /// Per level: (cell, directions to light, the level comes from the cell's emission).
    increase: [Vec<([i32; 3], u8, bool)>; 16],
}

impl<'a> Queue<'a> {
    fn new(kind: Kind) -> Self {
        Queue {
            kind,
            index: FxHashMap::default(),
            last: ([i32::MIN; 3], NOT_STORED),
            slots: Vec::new(),
            decrease: Vec::new(),
            increase: Default::default(),
        }
    }

    /// The slot and nibble of a cell, `None` where no light is stored
    /// (`storingLightForSection`).
    #[inline]
    fn at(&mut self, update: &mut Update<'a>, cell: [i32; 3]) -> Option<(u32, usize)> {
        let key = cell.map(|c| c >> 4);
        let slot = if key == self.last.0 {
            self.last.1
        } else {
            let slot = if let Some(&slot) = self.index.get(&key) {
                slot
            } else {
                let slot = match update.slot(self.kind, key) {
                    Some(slot) => {
                        self.slots.push(slot);
                        (self.slots.len() - 1) as u32
                    }
                    None => NOT_STORED,
                };
                self.index.insert(key, slot);
                slot
            };
            self.last = (key, slot);
            slot
        };
        (slot != NOT_STORED).then(|| {
            let index =
                jcast::index(((cell[1] & 15) << 8) | ((cell[2] & 15) << 4) | (cell[0] & 15));
            (slot, index)
        })
    }

    #[inline]
    fn level(&self, slot: u32, index: usize) -> u8 {
        (self.slots[slot as usize].levels[index >> 1] >> ((index & 1) * 4)) & 15
    }

    #[inline]
    fn set(&mut self, slot: u32, index: usize, level: u8) {
        let slot = &mut self.slots[slot as usize];
        let shift = (index & 1) * 4;
        let byte = &mut slot.levels[index >> 1];
        *byte = (*byte & !(15 << shift)) | (level << shift);
        slot.dirty = true;
    }

    #[inline]
    fn state(&self, slot: u32, index: usize) -> u16 {
        self.slots[slot as usize].blocks.map_or(0, |blocks| {
            blocks.block(
                (index & 15) as u32,
                (index >> 8) as u32,
                ((index >> 4) & 15) as u32,
            )
        })
    }
}

struct Update<'a> {
    area: &'a Neighbours<'a>,
    facts: &'static LightFacts,
    min_y: i32,
    /// Cells of the world in y.
    height: i32,
    /// Sky light that leaves the bottom row of the world into a chunk that keeps light below
    /// the world, from one that keeps none, fills the column below the world there
    /// (`SkyLightEngine.propagateFromEmptySections`).
    fill_below: bool,
    /// Per chunk: whether it keeps light below and above the world (from the blocks after the
    /// changes; see `crate::border_storage`).
    store: FxHashMap<ChunkPos, [bool; 2]>,
    /// The new light of the chunks written so far.
    light: FxHashMap<ChunkPos, ChunkLight>,
    /// The lowest sky source of every column of the chunks with changes, from their blocks: in
    /// cells above the bottom of the layer below the world (0: the column is open to the
    /// bottom, its sources go on below the world).
    lowest: FxHashMap<ChunkPos, Box<[u16; 256]>>,
    scratch: Scratch,
}

impl<'a> Update<'a> {
    fn chunk(&self, pos: ChunkPos) -> Option<&'a ProtoChunk> {
        self.area.get(pos).filter(|chunk| usable(chunk))
    }

    fn light_of(&self, chunk: &'a ProtoChunk) -> &ChunkLight {
        self.light
            .get(&chunk.pos)
            .unwrap_or_else(|| chunk.chunk.light())
    }

    /// Whether a chunk keeps light in its layer below (`[0]`) and above (`[1]`) the world: a
    /// bottom (top) section with blocks in its 3 × 3 chunk area. Where a chunk of that area is
    /// not in the update, a layer that holds light is kept.
    fn store(&mut self, pos: ChunkPos) -> [bool; 2] {
        if let Some(store) = self.store.get(&pos) {
            return *store;
        }
        let mut store = [false; 2];
        let mut complete = true;
        for dz in -1..=1 {
            for dx in -1..=1 {
                let Some(chunk) = self.chunk(ChunkPos::new(pos.x + dx, pos.z + dz)) else {
                    complete = false;
                    continue;
                };
                let count = chunk.chunk.section_count();
                store[0] |= count > 0 && !chunk.chunk.section_blocks(0).is_empty();
                store[1] |= count > 0 && !chunk.chunk.section_blocks(count - 1).is_empty();
            }
        }
        if !complete && let Some(chunk) = self.chunk(pos) {
            let light = self.light_of(chunk);
            let lit = |layer: &LightNibbles| {
                !matches!(layer, LightNibbles::Absent | LightNibbles::Uniform(0))
            };
            let top = light.block().len() - 1;
            store[0] |= lit(&light.block()[0]) || light.sky()[0] != LightNibbles::Absent;
            store[1] |= lit(&light.block()[top]);
        }
        self.store.insert(pos, store);
        store
    }

    /// Whether all chunks of the 3 × 3 area around a chunk are in the update.
    fn area_complete(&self, pos: ChunkPos) -> bool {
        (-1..=1).all(|dz| {
            (-1..=1).all(|dx| self.chunk(ChunkPos::new(pos.x + dx, pos.z + dz)).is_some())
        })
    }

    /// The block state of a cell; the layers below and above the world are air where the chunk
    /// keeps light in them, else `None` like cells without a chunk.
    fn state(&mut self, cell: [i32; 3]) -> Option<u16> {
        if !(-16..self.height + 16).contains(&cell[1]) {
            return None;
        }
        let pos = ChunkPos::new(cell[0] >> 4, cell[2] >> 4);
        let chunk = self.chunk(pos)?;
        if cell[1] < 0 {
            return self.store(pos)[0].then_some(0);
        }
        if cell[1] >= self.height {
            return self.store(pos)[1].then_some(0);
        }
        let section = chunk.chunk.section_blocks(jcast::index(cell[1] >> 4));
        Some(section.block(
            (cell[0] & 15).cast_unsigned(),
            (cell[1] & 15).cast_unsigned(),
            (cell[2] & 15).cast_unsigned(),
        ))
    }

    /// The stored level of a cell, 0 outside the chunks.
    fn stored(&self, kind: Kind, cell: [i32; 3]) -> u8 {
        if !(-16..self.height + 16).contains(&cell[1]) {
            return 0;
        }
        let Some(chunk) = self.chunk(ChunkPos::new(cell[0] >> 4, cell[2] >> 4)) else {
            return 0;
        };
        view(self.light_of(chunk), kind, jcast::index((cell[1] >> 4) + 1)).get(
            jcast::index(cell[0] & 15),
            jcast::index(cell[1] & 15),
            jcast::index(cell[2] & 15),
        )
    }

    /// A copy of the light layer of a section key for the queue, `None` where no light is
    /// stored: no usable chunk, outside the layers, or a layer below or above the world the
    /// chunk keeps no light in.
    fn slot(&mut self, kind: Kind, key: [i32; 3]) -> Option<Slot<'a>> {
        let sections = self.height >> 4;
        if !(-1..=sections).contains(&key[1]) {
            return None;
        }
        let chunk = self.chunk(ChunkPos::new(key[0], key[2]))?;
        let store = self.store(chunk.pos);
        if (key[1] < 0 && !store[0]) || (key[1] == sections && !store[1]) {
            return None;
        }
        let layer = jcast::index(key[1] + 1);
        Some(Slot {
            chunk,
            layer,
            blocks: (0..sections)
                .contains(&key[1])
                .then(|| chunk.chunk.section_blocks(jcast::index(key[1]))),
            levels: Box::new(view(self.light_of(chunk), kind, layer).to_bytes()),
            dirty: false,
        })
    }

    /// Compares the lowest sky source of every column of a chunk with changes before (from the
    /// stored light) and after (from the blocks), and notes the columns whose sources move
    /// (`[x, z, old, new]`: the cells from the lower to below the higher of both switch).
    /// All columns: a section that becomes or stops being empty moves sources of other columns.
    ///
    /// A column open down to its bottom block is open below the world as well
    /// (`ChunkSkyLightSources.findLowestSourceY`), except where `ChunkSkyLightSources.update`
    /// looked at it after a change: that also tests the edge between the bottom block and the
    /// air below the world, which a block with a full bottom face closes (a bottom slab, a snow
    /// layer). It does so when the column was not open before or a block at the bottom changed.
    /// A changed column of a chunk loaded with its light was open before if it was open down to
    /// its bottom block: loading takes the sources from the blocks (`ChunkSkyLightSources
    /// .fillFrom`, no edge test below the bottom block), whatever the stored light says.
    fn sky_columns(&mut self, pos: ChunkPos, changes: &[BlockPos], switches: &mut Vec<[i32; 4]>) {
        let Some(proto) = self.chunk(pos) else {
            return;
        };
        let chunk = &proto.chunk;
        let sections = chunk.section_count();
        let light = chunk.light();
        let views: Vec<View<'_>> = (0..sections)
            .map(|section| view(light, Kind::Sky, section + 1))
            .collect();
        let below = view(light, Kind::Sky, 0);
        let mut bottom_changed = [false; 256];
        let mut column_changed = [false; 256];
        for change in changes {
            if change.chunk() == pos {
                let column = jcast::index((change.z & 15) * 16 + (change.x & 15));
                column_changed[column] = true;
                bottom_changed[column] |= change.y == self.min_y;
            }
        }
        let mut lowest = Box::new([0u16; 256]);
        for z in 0..16usize {
            for x in 0..16usize {
                let mut new = jcast::len(lowest_source(self.facts, chunk, x as u32, z as u32));
                let mut old =
                    Self::old_source(&views, x, z, column_changed[z * 16 + x], self.height);
                // Open below the world: -16.
                if old == 0 && below.get(x, 15, z) == 15 {
                    old = -16;
                }
                if new == 0 {
                    let column = z * 16 + x;
                    // Sources taken from the blocks at load are open below the world while
                    // the column is open down to its bottom block.
                    let open = old == -16
                        || (old == 0 && column_changed[column] && light.sky_sources_reset(column));
                    let bottom = chunk.section_blocks(0).block(x as u32, 0, z as u32);
                    let closed =
                        self.facts.edge_occluded(bottom, 0) && (!open || bottom_changed[column]);
                    if !closed {
                        new = -16;
                    }
                }
                lowest[z * 16 + x] = jcast::i2c(new + 16);
                if old == new {
                    continue;
                }
                switches.push([
                    pos.x * 16 + jcast::len(x),
                    pos.z * 16 + jcast::len(z),
                    old,
                    new,
                ]);
            }
        }
        self.lowest.insert(pos, lowest);
    }

    /// The lowest sky source a column had before: the lowest cell its stored light gives 15
    /// (`height` if none). Consistent light is 15 only from the top down to the lowest source,
    /// so the scan stops at the first other level, except in a changed column: light merged
    /// from steps that read the chunk at different times can keep 15 below a block placed
    /// meanwhile (a leaf at 14 over air at 15), and all of it was a source.
    fn old_source(views: &[View<'_>], x: usize, z: usize, changed: bool, height: i32) -> i32 {
        let mut old = height;
        for (section, layer) in views.iter().enumerate().rev() {
            match layer {
                View::Uniform(15) => old = jcast::len(section) * 16,
                View::Uniform(_) if changed => {}
                View::Uniform(_) => break,
                layer => {
                    for y in (0..16).rev() {
                        if layer.get(x, y, z) == 15 {
                            old = jcast::len(section) * 16 + jcast::len(y);
                        } else if !changed {
                            return old;
                        }
                    }
                }
            }
        }
        old
    }

    /// Whether the light of the changes can be updated by the queue from the changed cells
    /// (`LightEngine.runLightUpdates`), which only visits the cells whose light changes. With a
    /// consistent light that is the same as recomputing the boxes the changes reach. The boxes
    /// remain for two rare cases: sky light filled below the world (it depends on chunks that
    /// keep light below the world next to ones that keep none), and a change in a bottom or top
    /// section that may make it empty or filled, which moves the layers that hold light.
    fn incremental(&mut self, has_sky: bool, changes: &[BlockPos]) -> bool {
        if has_sky && self.fill_below {
            let area = self.area;
            let (mut keeps, mut not) = (false, false);
            for chunk in area.iter().filter(|chunk| usable(chunk)) {
                if self.store(chunk.pos)[0] {
                    keeps = true;
                } else {
                    not = true;
                }
            }
            if keeps && not {
                return false;
            }
        }
        let air = |state| hybrid_chunk::facts::block_flags(state) & AIR != 0;
        let last = (self.height >> 4) - 1;
        let mut seen: Vec<(ChunkPos, i32)> = Vec::new();
        let mut states = [0u16; 4096];
        for change in changes {
            let section = (change.y - self.min_y) >> 4;
            if (section != 0 && section != last) || seen.contains(&(change.chunk(), section)) {
                continue;
            }
            seen.push((change.chunk(), section));
            let Some(chunk) = self.chunk(change.chunk()) else {
                continue;
            };
            let blocks = chunk.chunk.section_blocks(jcast::index(section));
            if blocks.is_empty() {
                return false;
            }
            // Filled before as well if a block that did not change is not air.
            blocks.copy_to(&mut states);
            let base = [
                change.chunk().x * 16,
                self.min_y + section * 16,
                change.chunk().z * 16,
            ];
            let kept = states.iter().enumerate().any(|(cell, &state)| {
                !air(state) && {
                    let pos = BlockPos::new(
                        base[0] + jcast::len(cell & 15),
                        base[1] + jcast::len(cell >> 8),
                        base[2] + jcast::len((cell >> 4) & 15),
                    );
                    changes
                        .binary_search_by_key(&(pos.x, pos.z, pos.y), |c| (c.x, c.z, c.y))
                        .is_err()
                }
            });
            if !kept {
                return false;
            }
        }
        true
    }

    /// `BlockLightEngine.checkNode` for every changed cell.
    fn seed_block(&mut self, queue: &mut Queue<'a>, changes: &[BlockPos]) {
        for pos in changes {
            let cell = [pos.x, pos.y - self.min_y, pos.z];
            let Some((slot, index)) = queue.at(self, cell) else {
                continue;
            };
            let emission = LightFacts::light(queue.state(slot, index)).0;
            let old = queue.level(slot, index);
            if emission < old {
                queue.set(slot, index, 0);
                queue.decrease.push((cell, old, ALL_DIRECTIONS));
            } else {
                // Pulls the light of the neighbours in.
                queue.decrease.push((cell, 1, ALL_DIRECTIONS));
            }
            if emission > 0 {
                queue.increase[usize::from(emission)].push((cell, ALL_DIRECTIONS, true));
            }
        }
    }

    /// `SkyLightEngine.checkNode` for every changed cell, after the sources of the columns
    /// whose lowest source moved switched (`updateSourcesInColumn`).
    fn seed_sky(&mut self, queue: &mut Queue<'a>, changes: &[BlockPos], switches: &[[i32; 4]]) {
        for &[x, z, old, new] in switches {
            for y in old.min(new)..old.max(new) {
                let cell = [x, y, z];
                let Some((slot, index)) = queue.at(self, cell) else {
                    continue;
                };
                if new > old {
                    queue.set(slot, index, 0);
                    queue.decrease.push((cell, 15, ALL_DIRECTIONS));
                } else {
                    queue.set(slot, index, 15);
                    queue.increase[15].push((cell, ALL_DIRECTIONS, false));
                }
            }
        }
        for pos in changes {
            let cell = [pos.x, pos.y - self.min_y, pos.z];
            let Some((slot, index)) = queue.at(self, cell) else {
                continue;
            };
            let column = jcast::index((pos.z & 15) * 16 + (pos.x & 15));
            let source = self
                .lowest
                .get(&pos.chunk())
                .is_some_and(|lowest| cell[1] + 16 >= i32::from(lowest[column]));
            if source {
                queue.decrease.push((cell, 15, ALL_DIRECTIONS));
                queue.increase[15].push((cell, ALL_DIRECTIONS, false));
            } else {
                let old = queue.level(slot, index);
                if old > 0 {
                    queue.set(slot, index, 0);
                    queue.decrease.push((cell, old, ALL_DIRECTIONS));
                } else {
                    queue.decrease.push((cell, 1, ALL_DIRECTIONS));
                }
            }
        }
    }

    /// `LightEngine.propagateDecrease` until no cell is left, then `propagateIncrease`, highest
    /// level first. The decrease clears every neighbour darker than the cell it comes from
    /// (light that may have come through it) and lets the brighter ones light the cleared cells
    /// again.
    fn run(&mut self, queue: &mut Queue<'a>) {
        let block = queue.kind == Kind::Block;
        while let Some((cell, from, directions)) = queue.decrease.pop() {
            for dir in Direction::ALL {
                if directions & (1 << dir as u8) == 0 {
                    continue;
                }
                let target = step(cell, dir);
                let Some((slot, index)) = queue.at(self, target) else {
                    continue;
                };
                let level = queue.level(slot, index);
                if level == 0 {
                    continue;
                }
                let back = 1 << dir.opposite() as u8;
                if level < from {
                    queue.set(slot, index, 0);
                    let emission = if block {
                        LightFacts::light(queue.state(slot, index)).0
                    } else {
                        0
                    };
                    if emission < level {
                        queue.decrease.push((target, level, ALL_DIRECTIONS & !back));
                    }
                    if emission > 0 {
                        queue.increase[usize::from(emission)].push((target, ALL_DIRECTIONS, true));
                    }
                } else {
                    queue.increase[usize::from(level)].push((target, back, false));
                }
            }
        }
        for level in (1..=15u8).rev() {
            while let Some((cell, directions, emission)) = queue.increase[usize::from(level)].pop()
            {
                let Some((slot, index)) = queue.at(self, cell) else {
                    continue;
                };
                let mut current = queue.level(slot, index);
                if emission && current < level {
                    queue.set(slot, index, level);
                    current = level;
                }
                if current != level || level < 2 {
                    continue;
                }
                let from = queue.state(slot, index);
                for dir in Direction::ALL {
                    if directions & (1 << dir as u8) == 0 {
                        continue;
                    }
                    let target = step(cell, dir);
                    let Some((slot, index)) = queue.at(self, target) else {
                        continue;
                    };
                    let current = queue.level(slot, index);
                    if level - 1 <= current {
                        continue;
                    }
                    let to = queue.state(slot, index);
                    let reached = level.saturating_sub(LightFacts::opacity(to));
                    if reached <= current || self.facts.occludes(from, to, dir) {
                        continue;
                    }
                    queue.set(slot, index, reached);
                    if reached > 1 {
                        let back = 1 << dir.opposite() as u8;
                        queue.increase[usize::from(reached)].push((
                            target,
                            ALL_DIRECTIONS & !back,
                            false,
                        ));
                    }
                }
            }
        }
    }

    /// Stores the layers whose levels the queue changed.
    fn write_back(&mut self, queue: Queue<'a>) {
        for slot in queue.slots {
            if !slot.dirty {
                continue;
            }
            let chunk = slot.chunk;
            if view(self.light_of(chunk), queue.kind, slot.layer).to_bytes() == *slot.levels {
                continue;
            }
            let light = self
                .light
                .entry(chunk.pos)
                .or_insert_with(|| chunk.chunk.light().clone());
            let layers = match queue.kind {
                Kind::Sky => light.sky_mut(),
                Kind::Block => light.block_mut(),
            };
            layers[slot.layer] = layer_of(&slot.levels);
        }
    }

    /// The light of the changes by recomputing the boxes they reach, one after another.
    fn recompute_boxes(&mut self, has_sky: bool, changes: &[BlockPos], switches: &[[i32; 4]]) {
        let area = self.area;
        let mut sky = Vec::new();
        let mut block = Vec::new();
        for &[wx, wz, old, new] in switches {
            add_region(
                area,
                &mut sky,
                Region {
                    min: [wx - 14, old.min(new) - 14, wz - 14],
                    max: [wx + 14, old.max(new) - 1 + 14, wz + 14],
                },
            );
        }
        for &pos in changes {
            let cell = [pos.x, pos.y - self.min_y, pos.z];
            let emission = self
                .state(cell)
                .map_or(0, |state| LightFacts::light(state).0);
            for (kind, regions, emitted) in [
                (Kind::Sky, &mut sky, 0),
                (Kind::Block, &mut block, emission),
            ] {
                if kind == Kind::Sky && !has_sky {
                    continue;
                }
                let mut level = emitted.max(self.stored(kind, cell));
                for dir in Direction::ALL {
                    let [dx, dy, dz] = dir.normal();
                    level =
                        level.max(self.stored(kind, [cell[0] + dx, cell[1] + dy, cell[2] + dz]));
                }
                if level > 0 {
                    let reach = i32::from(level) - 1;
                    add_region(
                        area,
                        regions,
                        Region {
                            min: cell.map(|c| c - reach),
                            max: cell.map(|c| c + reach),
                        },
                    );
                }
            }
        }
        for (kind, regions) in [(Kind::Sky, sky), (Kind::Block, block)] {
            for region in regions {
                self.recompute(kind, region);
            }
        }
    }

    /// Resets the cells of a box and propagates their light again from the sources inside it
    /// and the stored levels around it.
    fn recompute(&mut self, kind: Kind, mut region: Region) {
        // Light filled below the world goes with the bottom row it came from.
        if kind == Kind::Sky
            && self.fill_below
            && (-15..=0).contains(&region.min[1])
            && self.mixed_below(&region)
        {
            region.min[1] = -16;
        }
        region.min[1] = region.min[1].max(-16);
        region.max[1] = region.max[1].min(self.height + 15);
        if region.min[1] > region.max[1] {
            return;
        }
        // The buffer: the box and one cell around it.
        let origin = region.min.map(|c| c - 1);
        let size = [0, 1, 2].map(|axis| jcast::index(region.max[axis] - region.min[axis] + 3));
        let cells = size[0] * size[1] * size[2];
        let frame = Frame { origin, size };
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.state.clear();
        scratch.state.resize(cells, 0);
        scratch.old.clear();
        scratch.old.resize(cells, 0);
        scratch.new.clear();
        scratch.new.resize(cells, FIXED);

        // The part of the buffer in each section of each chunk: (chunk, section, cell ranges).
        let end = [0, 1, 2].map(|axis| origin[axis] + jcast::len(size[axis]) - 1);
        let parts = self.buffer_parts(origin, end);

        for part in &parts {
            self.seed(kind, frame, part, &mut scratch);
        }
        let Scratch {
            state,
            old,
            new,
            queue,
        } = &mut scratch;

        // Filling below the world: the buffer row of the bottom of the world and per chunk of
        // the buffer whether it keeps light below the world (`None`: no chunk).
        let plane = size[0] * size[2];
        let (cx0, cz0) = (origin[0] >> 4, origin[2] >> 4);
        let columns = jcast::index((end[0] >> 4) - cx0 + 1);
        let fill = if kind == Kind::Sky && self.fill_below && origin[1] < 0 && end[1] >= 0 {
            let mut keeps = Vec::new();
            for cz in cz0..=end[2] >> 4 {
                for cx in cx0..=end[0] >> 4 {
                    let pos = ChunkPos::new(cx, cz);
                    keeps.push(self.chunk(pos).is_some().then(|| self.store(pos)[0]));
                }
            }
            Some((jcast::index(-origin[1]), keeps))
        } else {
            None
        };
        let chunk_of = |cell: usize| {
            let (x, z) = (cell % size[0], (cell / size[0]) % size[2]);
            let (cx, cz) = (
                (origin[0] + jcast::len(x)) >> 4,
                (origin[2] + jcast::len(z)) >> 4,
            );
            (
                jcast::index(cz - cz0) * columns + jcast::index(cx - cx0),
                x,
                z,
            )
        };

        // `propagateIncrease`, highest level first. Fixed cells are never raised: their marked
        // level is above every level, and only cells of the box are not fixed.
        let offsets = Direction::ALL.map(|dir| {
            let [dx, dy, dz] = dir.normal();
            dx as isize
                + (dz as isize + dy as isize * size[2].cast_signed()) * size[0].cast_signed()
        });
        for level in (2..=15u8).rev() {
            while let Some(cell) = queue[usize::from(level)].pop() {
                let cell = cell as usize;
                let own = new[cell];
                if own & !FIXED != level {
                    continue;
                }
                let bottom_row = fill.as_ref().is_some_and(|(row, _)| cell / plane == *row);
                let from = state[cell];
                for (dir, offset) in Direction::ALL.into_iter().zip(offsets) {
                    // A cell around the box has neighbours outside the buffer.
                    let Some(target) = cell
                        .checked_add_signed(offset)
                        .filter(|&target| own & FIXED == 0 || target < cells)
                    else {
                        continue;
                    };
                    let current = new[target];
                    if level - 1 <= current {
                        continue;
                    }
                    let to = state[target];
                    let reached = level.saturating_sub(LightFacts::opacity(to));
                    if reached <= current || self.facts.occludes(from, to, dir) {
                        continue;
                    }
                    new[target] = reached;
                    if reached > 1 {
                        queue[usize::from(reached)].push(target as u32);
                    }
                    // `SkyLightEngine.propagateFromEmptySections`: from the bottom row of a
                    // chunk that keeps no light below the world into one that does, the column
                    // below the world takes the level as well (the client reads the missing
                    // layer as the row above it).
                    if let Some((row, keeps)) = fill.as_ref().filter(|_| bottom_row)
                        && dir.normal()[1] == 0
                    {
                        let (from_chunk, _, _) = chunk_of(cell);
                        let (to_chunk, tx, tz) = chunk_of(target);
                        if from_chunk != to_chunk
                            && keeps[from_chunk] == Some(false)
                            && keeps[to_chunk] == Some(true)
                        {
                            for by in row.saturating_sub(16)..*row {
                                let below = (by * size[2] + tz) * size[0] + tx;
                                if new[below] < reached {
                                    new[below] = reached;
                                    if reached > 1 {
                                        queue[usize::from(reached)].push(below as u32);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        for &part in &parts {
            self.store_part(kind, &region, frame, part, new, old);
        }
        self.scratch = scratch;
    }

    /// The part of the buffer (from `origin` to `end`) in each section of each chunk: (chunk,
    /// section, cell ranges).
    fn buffer_parts(&mut self, origin: [i32; 3], end: [i32; 3]) -> Vec<Part<'a>> {
        let y_range = origin[1].max(-16)..=end[1].min(self.height + 15);
        let sections = self.height >> 4;
        let mut parts = Vec::new();
        for cz in origin[2] >> 4..=end[2] >> 4 {
            for cx in origin[0] >> 4..=end[0] >> 4 {
                let Some(chunk) = self.chunk(ChunkPos::new(cx, cz)) else {
                    continue;
                };
                let store = self.store(chunk.pos);
                for section in *y_range.start() >> 4..=*y_range.end() >> 4 {
                    // Border layers the chunk keeps no light in stay as they are, like cells
                    // without a chunk.
                    if (section < 0 && !store[0]) || (section >= sections && !store[1]) {
                        continue;
                    }
                    let low = [cx * 16, section * 16, cz * 16];
                    let from = [0, 1, 2].map(|axis| low[axis].max(origin[axis]));
                    let to = [0, 1, 2].map(|axis| (low[axis] + 15).min(end[axis]));
                    parts.push((chunk, section, low, from, to));
                }
            }
        }
        parts
    }

    /// Fills the buffer cells of one part with their blocks, stored levels and the levels
    /// they start from, and queues the lit ones.
    #[inline]
    fn seed(&self, kind: Kind, frame: Frame, part: &Part<'a>, scratch: &mut Scratch) {
        let Frame { origin, size } = frame;
        let index = |x: usize, y: usize, z: usize| (y * size[2] + z) * size[0] + x;
        let inside = |x: usize, y: usize, z: usize| {
            x > 0 && x < size[0] - 1 && y > 0 && y < size[1] - 1 && z > 0 && z < size[2] - 1
        };
        let Scratch {
            state,
            old,
            new,
            queue,
        } = scratch;
        let &(chunk, section, low, from, to) = part;
        // Every kind of air is the same to light; the border layers are air.
        let blocks = usize::try_from(section)
            .ok()
            .filter(|&s| s < chunk.chunk.section_count())
            .map(|s| chunk.chunk.section_blocks(s));
        let empty = blocks.is_none_or(|b| b.is_empty());
        let layer = view(self.light_of(chunk), kind, jcast::index(section + 1));
        let lowest = self.lowest.get(&chunk.pos);
        for wy in from[1]..=to[1] {
            for wz in from[2]..=to[2] {
                for wx in from[0]..=to[0] {
                    let (lx, ly, lz) = (
                        jcast::index(wx - low[0]),
                        jcast::index(wy - low[1]),
                        jcast::index(wz - low[2]),
                    );
                    let (bx, by, bz) = (
                        jcast::index(wx - origin[0]),
                        jcast::index(wy - origin[1]),
                        jcast::index(wz - origin[2]),
                    );
                    let cell = index(bx, by, bz);
                    let block = match blocks {
                        Some(blocks) if !empty => blocks.block(lx as u32, ly as u32, lz as u32),
                        _ => 0,
                    };
                    let stored = layer.get(lx, ly, lz);
                    state[cell] = block;
                    old[cell] = stored;
                    let level = if inside(bx, by, bz) {
                        match kind {
                            Kind::Block => LightFacts::light(block).0,
                            Kind::Sky => {
                                let source = match lowest {
                                    Some(lowest) => wy + 16 >= i32::from(lowest[lz * 16 + lx]),
                                    None => stored == 15,
                                };
                                if source { 15 } else { 0 }
                            }
                        }
                    } else {
                        new[cell] = FIXED | stored;
                        if stored > 1 {
                            queue[usize::from(stored)].push(cell as u32);
                        }
                        continue;
                    };
                    new[cell] = level;
                    if level > 1 {
                        queue[usize::from(level)].push(cell as u32);
                    }
                }
            }
        }
    }

    /// Writes the new levels of the box cells of one part into the chunk's light layer, if
    /// any of them changed.
    #[inline]
    fn store_part(
        &mut self,
        kind: Kind,
        region: &Region,
        frame: Frame,
        part: Part<'a>,
        new: &[u8],
        old: &[u8],
    ) {
        let Frame { origin, size } = frame;
        let index = |x: usize, y: usize, z: usize| (y * size[2] + z) * size[0] + x;
        let (chunk, section, low, from, to) = part;
        let from = [0, 1, 2].map(|axis| from[axis].max(region.min[axis]));
        let to = [0, 1, 2].map(|axis| to[axis].min(region.max[axis]));
        if (0..3).any(|axis| from[axis] > to[axis]) {
            return;
        }
        let cell_of = |wx: i32, wy: i32, wz: i32| {
            index(
                jcast::index(wx - origin[0]),
                jcast::index(wy - origin[1]),
                jcast::index(wz - origin[2]),
            )
        };
        let changed = (from[1]..=to[1]).any(|wy| {
            (from[2]..=to[2]).any(|wz| {
                let row = cell_of(from[0], wy, wz);
                let len = jcast::index(to[0] - from[0] + 1);
                new[row..row + len] != old[row..row + len]
            })
        });
        if !changed {
            return;
        }
        let layer_index = jcast::index(section + 1);
        let mut bytes = view(self.light_of(chunk), kind, layer_index).to_bytes();
        for wy in from[1]..=to[1] {
            for wz in from[2]..=to[2] {
                for wx in from[0]..=to[0] {
                    let level = new[cell_of(wx, wy, wz)];
                    let nibble =
                        jcast::index(((wy - low[1]) << 8) | ((wz - low[2]) << 4) | (wx - low[0]));
                    let shift = (nibble & 1) * 4;
                    let byte = &mut bytes[nibble >> 1];
                    *byte = (*byte & !(15 << shift)) | (level << shift);
                }
            }
        }
        let light = self
            .light
            .entry(chunk.pos)
            .or_insert_with(|| chunk.chunk.light().clone());
        let layers = match kind {
            Kind::Sky => light.sky_mut(),
            Kind::Block => light.block_mut(),
        };
        layers[layer_index] = layer_of(&bytes);
    }

    /// Whether the chunks a box reads (with the cells around it) differ in keeping light below
    /// the world: only then can sky light be filled below the world.
    fn mixed_below(&mut self, region: &Region) -> bool {
        let (mut keeps, mut not) = (false, false);
        for cz in (region.min[2] - 1) >> 4..=(region.max[2] + 1) >> 4 {
            for cx in (region.min[0] - 1) >> 4..=(region.max[0] + 1) >> 4 {
                let pos = ChunkPos::new(cx, cz);
                if self.chunk(pos).is_some() {
                    if self.store(pos)[0] {
                        keeps = true;
                    } else {
                        not = true;
                    }
                }
            }
        }
        keeps && not
    }

    /// The sky light sources of the changed column of a chunk loaded with its light follow
    /// the blocks from now on (see `sky_columns`).
    fn end_sources_reset(&mut self, change: BlockPos) {
        let pos = change.chunk();
        let Some(chunk) = self.chunk(pos) else {
            return;
        };
        let column = jcast::index((change.z & 15) * 16 + (change.x & 15));
        if !self.light_of(chunk).sky_sources_reset(column) {
            return;
        }
        self.light
            .entry(pos)
            .or_insert_with(|| chunk.chunk.light().clone())
            .clear_sky_sources_reset(column);
    }

    /// The layers a chunk keeps (`crate::kept`) and whether the whole 3 × 3 area around it is
    /// in the update; `None` without a usable chunk.
    fn kept(&self, pos: ChunkPos) -> Option<(ChunkPos, SectionMask, bool)> {
        self.chunk(pos)?;
        let kept = crate::kept::kept_layers(
            (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| ChunkPos::new(pos.x + dx, pos.z + dz)))
                .filter_map(|p| self.chunk(p))
                .map(|c| &c.chunk),
        );
        Some((pos, kept, self.area_complete(pos)))
    }

    /// Fits a chunk's layers to the `kept` ones: only adds layers unless `remove` (the whole
    /// 3 × 3 area around it is in the update).
    fn fit_kept(&mut self, pos: ChunkPos, kept: &SectionMask, has_sky: bool, remove: bool) {
        let Some(chunk) = self.chunk(pos) else {
            return;
        };
        if !crate::kept::misfit(self.light_of(chunk), kept, has_sky, remove) {
            return;
        }
        let light = self
            .light
            .entry(pos)
            .or_insert_with(|| chunk.chunk.light().clone());
        crate::kept::fit(light, kept, has_sky, remove);
    }
}
