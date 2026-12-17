//! The chunk holders of a world, with a per-thread cache of the section the last block was
//! read from: block reads (redstone, explosions, collisions, path finding) mostly hit the
//! section of the read before, and the cache saves the map lookup and the pointer chain to the
//! section.

use std::cell::Cell;
use std::ops::Deref;
use std::ptr;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::{BlockStateId, ChunkStatus, Section};

use super::{FULL_LEVEL, Holder};

/// Source of the table ids; 0 is never handed out, so the empty cache entry matches nothing.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The bits of a tracked cache entry's id that hold the table id; above them it holds
/// [`TRACKED`] and the purge it was filled in ([`Holders::tracked`]).
const ID_MASK: u64 = (1 << 32) - 1;
/// Marks the id of a tracked cache entry.
const TRACKED: u64 = 1 << 32;

/// The read stamp of a chunk read by a tracked read since the last purge and before it
/// ([`Holders::recent_read`]); new holders start two purges back, so they count as unread.
pub(super) struct ReadStamp(AtomicU32);

impl Default for ReadStamp {
    fn default() -> Self {
        Self(AtomicU32::new(0))
    }
}

impl std::fmt::Debug for ReadStamp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.load(Ordering::Relaxed).fmt(f)
    }
}

/// The section a thread read a block from last.
#[derive(Clone, Copy)]
struct LastSection {
    /// The table ([`Holders::id`], [`Holders::tracked`] in [`LAST_TRACKED`]) and its state
    /// ([`Holders::epoch`]) the entry was taken from.
    id: u64,
    epoch: u64,
    chunk: ChunkPos,
    /// Section y (block y >> 4).
    section_y: i32,
    /// The chunk's level is at most full (`load_now` needs no load).
    loaded_now: bool,
    section: *const Section,
}

const EMPTY: LastSection = LastSection {
    id: 0,
    epoch: 0,
    chunk: ChunkPos { x: 0, z: 0 },
    section_y: 0,
    loaded_now: false,
    section: ptr::null(),
};

thread_local! {
    /// The last section of untracked reads ([`Holders::full_block`] without `TRACK`).
    static LAST: Cell<LastSection> = const { Cell::new(EMPTY) };
    /// The last section of tracked reads: its entries count only in the purge they were filled
    /// in, so a hit needs no stamp (#432), and both kinds of reads keep exact id checks.
    static LAST_TRACKED: Cell<LastSection> = const { Cell::new(EMPTY) };
}

/// Entries of [`STAMPED`].
const STAMPED_LEN: usize = 16;

thread_local! {
    /// Chunks this thread stamped through [`Holders::stamp_chunk`], with the
    /// [`Holders::tracked`] key of their table and purge, by a hash of the position.
    static STAMPED: [Cell<(u64, ChunkPos)>; STAMPED_LEN] =
        const { [const { Cell::new((0, ChunkPos { x: 0, z: 0 })) }; STAMPED_LEN] };
}

/// The cache of `TRACK` reads.
#[allow(
    clippy::inline_always,
    reason = "part of the per-block read path; must fold into the const-generic caller"
)]
#[inline(always)]
fn cache<const TRACK: bool>() -> &'static std::thread::LocalKey<Cell<LastSection>> {
    if TRACK { &LAST_TRACKED } else { &LAST }
}

/// The holders by chunk position. Reads go through `Deref`; every mutable access goes through
/// [`Holders::map_mut`], which moves the table to a new epoch.
pub(super) struct Holders {
    map: FxHashMap<ChunkPos, Holder>,
    id: u64,
    /// The id of tracked cache entries ([`LAST_TRACKED`]) filled since the last purge: such an
    /// entry proves its chunk was stamped in this purge (or is above full level), so tracked
    /// reads that hit it need not stamp again. It changes with every purge.
    tracked: u64,
    /// How many `unknown` ticket purges ran ([`Holders::next_purge`]); starts at 2 so that
    /// new holders ([`ReadStamp`] 0) count as not read.
    purge: u32,
    epoch: u64,
    /// The epoch [`Holders::epoch`] reports while it stands still ([`Holders::freeze_epoch`]).
    frozen: Option<u64>,
}

impl Holders {
    pub(super) fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        debug_assert!(id <= ID_MASK);
        Self {
            map: FxHashMap::default(),
            id,
            tracked: id | TRACKED | (2 << 33),
            purge: 2,
            epoch: 0,
            frozen: None,
        }
    }

    /// The epoch: it moves on with every mutable access ([`Holders::map_mut`]), so equal
    /// epochs see equal chunks.
    #[inline]
    pub(super) fn epoch(&self) -> u64 {
        self.frozen.unwrap_or(self.epoch)
    }

    /// Lets [`Holders::epoch`] stand still at its value now (`true`) or move again.
    pub(super) fn freeze_epoch(&mut self, frozen: bool) {
        self.frozen = frozen.then_some(self.epoch);
    }

    /// The map for changes. Every section pointer a thread cached before is stale from now on.
    #[inline]
    pub(super) fn map_mut(&mut self) -> &mut FxHashMap<ChunkPos, Holder> {
        self.epoch += 1;
        &mut self.map
    }

    /// Adds the holder of `pos` (a new epoch) and keeps the neighbour counts
    /// ([`Holder::neighbours`]) of it and of the chunks around it.
    pub(super) fn insert(&mut self, pos: ChunkPos, mut holder: Holder) -> Option<Holder> {
        let map = self.map_mut();
        let old = map.remove(&pos);
        holder.neighbours = 0;
        for next in neighbours(pos) {
            if let Some(other) = map.get_mut(&next) {
                holder.neighbours += 1;
                if old.is_none() {
                    other.neighbours += 1;
                }
            }
        }
        map.insert(pos, holder);
        old
    }

    /// Removes the holder of `pos` (a new epoch), like [`Holders::insert`].
    pub(super) fn remove(&mut self, pos: ChunkPos) -> Option<Holder> {
        let map = self.map_mut();
        let old = map.remove(&pos)?;
        for next in neighbours(pos) {
            if let Some(other) = map.get_mut(&next) {
                other.neighbours -= 1;
            }
        }
        Some(old)
    }

    /// Marks the chunk unsaved ([`Holder::touch`]) without moving the epoch: the mark changes
    /// no block, no chunk and not the set of full chunks, so read keys and the section pointers
    /// threads cached stay valid (the sections live in the chunk, not in the holder).
    pub(super) fn touch(&mut self, chunk: ChunkPos, changed: &mut Vec<ChunkPos>) {
        if let Some(holder) = self.map.get_mut(&chunk) {
            holder.touch(chunk, changed);
        }
    }

    /// Marks the chunk sent to a player ([`Holder::sent`]) without moving the epoch, like
    /// [`Holders::touch`]: the mark is no block data.
    pub(super) fn mark_sent(&mut self, chunk: ChunkPos) {
        if let Some(holder) = self.map.get_mut(&chunk) {
            holder.sent = true;
        }
    }

    /// `incrementInhabitedTime` of a full chunk without moving the epoch, like
    /// [`Holders::touch`]: the time is no block data.
    pub(super) fn add_inhabited(&mut self, chunk: ChunkPos) {
        if let Some(holder) = self.map.get_mut(&chunk) {
            holder.inhabited = holder.inhabited.saturating_add(1);
        }
    }

    /// `TicketStorage.purgeStaleTickets` ran: reads from now on stamp their chunks again.
    pub(super) fn next_purge(&mut self) {
        self.purge = self.purge.wrapping_add(1);
        self.tracked = self.id | TRACKED | (u64::from(self.purge) << 33);
    }

    /// Stamps a holder read by a tracked read (`ServerChunkCache.getChunk(x, z, FULL, true)`
    /// of an accessible chunk, #432): Vanilla resets the chunk's `unknown` ticket then, which
    /// only matters once the chunk's other tickets go ([`Holders::recent_read`]).
    #[inline]
    pub(super) fn stamp(&self, holder: &Holder) {
        if holder.read.0.load(Ordering::Relaxed) != self.purge {
            holder.read.0.store(self.purge, Ordering::Relaxed);
        }
    }

    /// The `unknown` ticket Vanilla's reads keep on a chunk: `Some(true)` if it was read since
    /// the last purge (ticks left 1), `Some(false)` if only before it (ticks left 0), `None`
    /// if not since the purge before (no ticket).
    pub(super) fn recent_read(&self, holder: &Holder) -> Option<bool> {
        match self
            .purge
            .wrapping_sub(holder.read.0.load(Ordering::Relaxed))
        {
            0 => Some(true),
            1 => Some(false),
            _ => None,
        }
    }

    /// The table's id and its epoch as it is (never frozen): two reads under the same pair
    /// see the same chunks and blocks.
    #[inline]
    pub(super) fn read_key(&self) -> (u64, u64) {
        (self.id, self.epoch)
    }

    /// The block state at `pos` in a full chunk and whether the chunk's level is at most full;
    /// `None` outside full chunks and the build height. A `TRACK` read (the world thread's
    /// `getBlockState`) stamps the chunk if its level is at most full ([`Holders::stamp`]); no
    /// other side effects.
    #[allow(
        clippy::inline_always,
        reason = "the hottest block read (collisions, redstone, path finding): the cache hit must \
                  inline into every caller"
    )]
    #[inline(always)]
    pub(super) fn full_block<const TRACK: bool>(
        &self,
        pos: BlockPos,
    ) -> Option<(BlockStateId, bool)> {
        let chunk = pos.chunk();
        let section_y = pos.y >> 4;
        let last = cache::<TRACK>().get();
        let (section, loaded_now) = if last.id == self.key::<TRACK>()
            && last.epoch == self.epoch
            && last.chunk == chunk
            && last.section_y == section_y
        {
            // SAFETY: the pointer was taken from a section of a chunk in this table (same id)
            // in the same epoch. Every mutable access to the table, and so to its chunks and
            // sections, starts a new epoch ([`Holders::map_mut`]), and the table owns the
            // chunk (`Arc`) the section is in for as long as the epoch lasts. `&self` keeps
            // the table from changing while the reference lives.
            (unsafe { &*last.section }, last.loaded_now)
        } else {
            self.lookup::<TRACK>(chunk, section_y)?
        };
        Some((
            section.block(
                (pos.x & 15).cast_unsigned(),
                (pos.y & 15).cast_unsigned(),
                (pos.z & 15).cast_unsigned(),
            ),
            loaded_now,
        ))
    }

    /// The section at `section_y` of a full chunk; `None` outside full chunks and the build
    /// height. Shares the per-thread cache of untracked [`Holders::full_block`] reads.
    #[inline]
    pub(super) fn full_section(&self, chunk: ChunkPos, section_y: i32) -> Option<&Section> {
        let last = LAST.get();
        if last.id == self.id
            && last.epoch == self.epoch
            && last.chunk == chunk
            && last.section_y == section_y
        {
            // SAFETY: as in [`Holders::full_block`].
            return Some(unsafe { &*last.section });
        }
        self.lookup::<false>(chunk, section_y)
            .map(|(section, _)| section)
    }

    /// The id of this table's entries in the cache of `TRACK` reads.
    #[allow(
        clippy::inline_always,
        reason = "part of the per-block read path; must fold into the const-generic caller"
    )]
    #[inline(always)]
    fn key<const TRACK: bool>(&self) -> u64 {
        if TRACK { self.tracked } else { self.id }
    }

    /// Stamps `chunk` like a tracked read if it is full at a level up to full (and accessible
    /// with `accessible_only`): reads that are skipped (palette shortcuts) keep their effect.
    /// A per-thread memo of the chunks stamped in this purge saves the map lookup; a chunk
    /// unloaded and loaded again within the purge may then miss its stamp.
    #[inline]
    pub(super) fn stamp_chunk(&self, chunk: ChunkPos, accessible_only: bool) {
        let slot = (chunk.x.cast_unsigned() ^ chunk.z.cast_unsigned().wrapping_mul(5)) as usize
            % STAMPED_LEN;
        if STAMPED.with(|s| s[slot].get()) != (self.tracked, chunk) {
            self.stamp_chunk_slow(chunk, slot, accessible_only);
        }
    }

    #[inline(never)]
    fn stamp_chunk_slow(&self, chunk: ChunkPos, slot: usize, accessible_only: bool) {
        if let Some(holder) = self.map.get(&chunk)
            && (holder.accessible || !accessible_only)
            && holder.level <= FULL_LEVEL
        {
            self.stamp(holder);
            STAMPED.with(|s| s[slot].set((self.tracked, chunk)));
        }
    }

    /// [`Holders::full_block`] through the map; caches the section for the next read.
    #[inline(never)]
    fn lookup<const TRACK: bool>(
        &self,
        chunk: ChunkPos,
        section_y: i32,
    ) -> Option<(&Section, bool)> {
        let holder = self.map.get(&chunk)?;
        let proto = holder.chunk.as_ref()?;
        let index = usize::try_from(section_y - proto.chunk.min_section()).ok()?;
        let section: &Section = proto.chunk.sections().get(index)?;
        let loaded_now = holder.level <= FULL_LEVEL;
        if TRACK && loaded_now {
            self.stamp(holder);
        }
        cache::<TRACK>().set(LastSection {
            id: self.key::<TRACK>(),
            epoch: self.epoch,
            chunk,
            section_y,
            loaded_now,
            section,
        });
        Some((section, loaded_now))
    }
}

/// The eight chunks around `pos`.
fn neighbours(pos: ChunkPos) -> impl Iterator<Item = ChunkPos> {
    (-1..=1)
        .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
        .filter(|&d| d != (0, 0))
        .map(move |(dx, dz)| ChunkPos::new(pos.x.wrapping_add(dx), pos.z.wrapping_add(dz)))
}

impl Deref for Holders {
    type Target = FxHashMap<ChunkPos, Holder>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl super::Chunks {
    /// Sets the `InhabitedTime` of a full chunk (Bukkit's `Chunk.setInhabitedTime`) and marks
    /// it unsaved; false when the chunk is not full.
    pub fn set_inhabited_time(&mut self, pos: ChunkPos, ticks: i64) -> bool {
        let Some(holder) = self.holders.map.get_mut(&pos) else {
            return false;
        };
        let Some(saved) = holder
            .chunk
            .meta()
            .filter(|c| c.status == ChunkStatus::Full)
            .map(|c| c.inhabited_time)
        else {
            return false;
        };
        holder.inhabited = ticks.saturating_sub(saved);
        holder.touch(pos, &mut self.changed);
        true
    }

    /// Calls `f` with every full chunk's position (Bukkit's `World.getLoadedChunks`).
    pub fn for_each_full(&self, f: &mut dyn FnMut(ChunkPos)) {
        for &pos in self.holders.map.keys() {
            f(pos);
        }
    }
}
