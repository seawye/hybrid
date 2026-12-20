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

/// A section a thread read a block from.
#[derive(Clone, Copy)]
struct Slot {
    chunk: ChunkPos,
    /// Section y (block y >> 4).
    section_y: i32,
    /// The chunk's level is at most full (`load_now` needs no load).
    loaded_now: bool,
    /// Null in an empty slot.
    section: *const Section,
}

const NO_SLOT: Slot = Slot {
    chunk: ChunkPos { x: 0, z: 0 },
    section_y: 0,
    loaded_now: false,
    section: ptr::null(),
};

/// Slots of [`SectionCache::recent`].
const RECENT_LEN: usize = 8;

/// One thread's cache of one kind of reads.
struct SectionCache {
    /// The table ([`Holders::id`], [`Holders::tracked`] in [`LAST_TRACKED`]) and its state
    /// ([`Holders::epoch`]) all entries were taken from.
    key: Cell<(u64, u64)>,
    /// The section the last block was read from (also in `recent`); filled whenever `key`
    /// matches a table.
    last: Cell<Slot>,
    /// The sections looked up last, by [`slot`], for reads that go back and forth between a
    /// few sections when `last` misses (block updates at a chunk's edge or corner read the
    /// chunks beside it in turn).
    recent: [Cell<Slot>; RECENT_LEN],
}

thread_local! {
    /// The cache of untracked reads ([`Holders::full_block`] without `TRACK`).
    static LAST: SectionCache = const { SectionCache::EMPTY };
    /// The cache of tracked reads: its entries count only in the purge they were filled in, so
    /// a hit needs no stamp (#432), and both kinds of reads keep exact id checks.
    static LAST_TRACKED: SectionCache = const { SectionCache::EMPTY };
}

impl SectionCache {
    #[allow(
        clippy::declare_interior_mutable_const,
        reason = "only the initial value of the thread locals"
    )]
    const EMPTY: SectionCache = SectionCache {
        key: Cell::new((0, 0)),
        last: Cell::new(NO_SLOT),
        recent: [const { Cell::new(NO_SLOT) }; RECENT_LEN],
    };
}

/// The slot of a section in [`SectionCache::recent`]: the four chunks around a chunk corner
/// and two sections above each other never share one.
#[inline]
fn slot(chunk: ChunkPos, section_y: i32) -> usize {
    ((chunk.x & 1) | ((chunk.z & 1) << 1) | ((section_y & 1) << 2)).cast_unsigned() as usize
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
fn cache<const TRACK: bool>() -> &'static std::thread::LocalKey<SectionCache> {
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

    /// [`Holders::map_mut`] for a block write into one chunk, with what keeps this thread's
    /// cache over it ([`CacheCarry::keep`]).
    #[inline]
    pub(super) fn map_mut_for_write(&mut self) -> (&mut FxHashMap<ChunkPos, Holder>, CacheCarry) {
        let carry = CacheCarry {
            id: self.id,
            tracked: self.tracked,
            from: self.epoch,
            to: self.epoch + 1,
        };
        (self.map_mut(), carry)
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
        let (key, last) = cache::<TRACK>().with(|c| (c.key.get(), c.last.get()));
        let (section, loaded_now) = if key == (self.key::<TRACK>(), self.epoch)
            && last.chunk == chunk
            && last.section_y == section_y
        {
            (last.section, last.loaded_now)
        } else {
            let found = self.lookup::<TRACK>(chunk, section_y)?;
            (found.section, found.loaded_now)
        };
        // SAFETY: the pointer was taken from a section of a chunk in this table (same id) in
        // the same epoch (the cache entry's or the lookup's). Every mutable access to the
        // table, and so to its chunks and sections, starts a new epoch ([`Holders::map_mut`]),
        // and the table owns the chunk (`Arc`) the section is in for as long as the epoch
        // lasts; an entry goes on into the next epoch only with a section the table holds
        // ([`CacheCarry::keep`]). `&self` keeps the table from changing while the reference
        // lives.
        let section = unsafe { &*section };
        Some((
            level_block(hybrid_chunk::SectionBlocks::Paletted(section), pos),
            loaded_now,
        ))
    }

    /// The section at `section_y` of a full chunk; `None` outside full chunks and the build
    /// height. Shares the per-thread cache of untracked [`Holders::full_block`] reads.
    #[inline]
    pub(super) fn full_section(&self, chunk: ChunkPos, section_y: i32) -> Option<&Section> {
        let (key, last) = LAST.with(|c| (c.key.get(), c.last.get()));
        let section =
            if key == (self.id, self.epoch) && last.chunk == chunk && last.section_y == section_y {
                last.section
            } else {
                self.lookup::<false>(chunk, section_y)?.section
            };
        // SAFETY: as in [`Holders::full_block`].
        Some(unsafe { &*section })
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

    /// [`Holders::full_block`] through the recent sections ([`SectionCache::recent`]), then
    /// the map; caches the section for the next read. The section is one of this table in
    /// this epoch.
    #[inline(never)]
    fn lookup<const TRACK: bool>(&self, chunk: ChunkPos, section_y: i32) -> Option<Slot> {
        let key = (self.key::<TRACK>(), self.epoch);
        let at = slot(chunk, section_y);
        let cache = cache::<TRACK>();
        let (cached, s) = cache.with(|c| (c.key.get(), c.recent[at].get()));
        let found = if cached == key
            && s.chunk == chunk
            && s.section_y == section_y
            && !s.section.is_null()
        {
            s
        } else {
            let found = self.lookup_map::<TRACK>(chunk, section_y)?;
            cache.with(|c| {
                if c.key.get() != key {
                    c.recent.iter().for_each(|s| s.set(NO_SLOT));
                    c.key.set(key);
                }
                c.recent[at].set(found);
            });
            found
        };
        cache.with(|c| c.last.set(found));
        Some(found)
    }

    /// [`Holders::lookup`] through the map.
    #[inline(never)]
    fn lookup_map<const TRACK: bool>(&self, chunk: ChunkPos, section_y: i32) -> Option<Slot> {
        let holder = self.map.get(&chunk)?;
        let proto = holder.chunk.as_ref()?;
        let index = usize::try_from(section_y - proto.chunk.min_section()).ok()?;
        let section: &Section = proto.chunk.sections().get(index)?;
        let loaded_now = holder.level <= FULL_LEVEL;
        if TRACK && loaded_now {
            self.stamp(holder);
        }
        Some(Slot {
            chunk,
            section_y,
            loaded_now,
            section,
        })
    }
}

/// The cache keys of a table around one [`Holders::map_mut_for_write`].
pub(super) struct CacheCarry {
    id: u64,
    tracked: u64,
    from: u64,
    to: u64,
}

impl CacheCarry {
    /// After a write that changed blocks of section `section_y` of `chunk` only (no other
    /// chunk or section, no holder added or removed): this thread's cache entries of the epoch
    /// before point to sections the table still holds, except the written one, which a
    /// snapshot may have made the chunk copy (`section` is the one there now). They go on in
    /// the new epoch with that section, so the reads after a block write need no lookups.
    #[inline]
    pub(super) fn keep(&self, chunk: ChunkPos, section_y: i32, section: &Section) {
        let section: *const Section = section;
        self.keep_in(&LAST, self.id, chunk, section_y, section);
        self.keep_in(&LAST_TRACKED, self.tracked, chunk, section_y, section);
    }

    /// [`CacheCarry::keep`] in one cache, with the table's key `key` there.
    #[inline]
    fn keep_in(
        &self,
        cache: &'static std::thread::LocalKey<SectionCache>,
        key: u64,
        chunk: ChunkPos,
        section_y: i32,
        section: *const Section,
    ) {
        if cache.with(|c| c.key.get()) != (key, self.from) {
            return;
        }
        let at = slot(chunk, section_y);
        cache.with(|c| {
            c.key.set((key, self.to));
            for entry in [&c.last, &c.recent[at]] {
                let mut slot = entry.get();
                if slot.chunk == chunk && slot.section_y == section_y && !slot.section.is_null() {
                    slot.section = section;
                    entry.set(slot);
                }
            }
        });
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

/// LevelChunk.getBlockState hides stored air variants until the section has a non-air block.
#[inline]
pub(super) fn level_block(
    section: hybrid_chunk::SectionBlocks<'_>,
    pos: BlockPos,
) -> BlockStateId {
    if section.is_empty() {
        return hybrid_data::block::BlockState::AIR.0;
    }
    section.block(
        (pos.x & 15).cast_unsigned(),
        (pos.y & 15).cast_unsigned(),
        (pos.z & 15).cast_unsigned(),
    )
}

#[inline]
pub(super) fn chunk_block(chunk: &hybrid_chunk::Chunk, pos: BlockPos) -> Option<BlockStateId> {
    let index = usize::try_from((pos.y >> 4) - chunk.min_section()).ok()?;
    (index < chunk.section_count()).then(|| level_block(chunk.section_blocks(index), pos))
}
