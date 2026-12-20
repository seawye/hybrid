//! The chunk system of one world (#1074 B1): every chunk that is not full yet, from the load
//! request through the generation steps to its light, and the light updates of all chunks.
//!
//! It owns the chunks below [`ChunkStatus::Full`] ([`ProtoHolder`]), the queue of chunks to
//! check, the parked waiters, the jobs in flight and the loads waiting for the store. The world
//! ([`super::Chunks`]) owns every full chunk and everything the game observes: tickets and
//! levels, visibility, ticking, block and light changes, saving. A chunk changes owner when it
//! becomes full ([`LivePort::adopt`]) and when it unloads.
//!
//! Everything the system needs from the world goes through [`LivePort`]: levels, snapshots of
//! full chunks, results for full chunks (light, blocks features wrote into them), and the
//! chunks that became full. The world calls the system at fixed points of its tick; the port
//! it passes is the world itself, so the order of every effect is the one of a single owner.
mod check;
mod completion;
mod group;
mod light;
mod order;
mod step;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::light::ChunkLight;
use hybrid_chunk::slots::{CompletionTarget, Token, WorldInfo};
use hybrid_chunk::{BlockStateId, ChunkStatus, ProtoChunk};

use super::levels::required_status;
use super::order::urgency;
use super::waste::{ChunkWaste, RecentUnloads};
use super::{
    ChunkSettings, ChunkSlots, Dead, DoneSender, LightChange, LoadedChunk, MAX_LEVEL, Relights,
    Snapshot, job_priority,
};

pub(super) use completion::{PendingLoad, SystemDone};
pub use group::GroupStats;

/// What the chunk system reads from and hands to the world that owns the full chunks.
///
/// Implemented by [`super::Chunks`]. A method never calls back into the system.
pub(super) trait LivePort {
    /// The active pregeneration area, absent during live play.
    fn pregen(&self) -> Option<&super::TicketLevels>;
    /// The world's tick.
    fn tick(&self) -> u64;
    /// The tick a chunk that leaves the loaded levels now unloads at.
    fn unload_at(&self) -> u64;
    /// The level of a chunk: the lower of its ticket and generation level.
    fn level(&self, pos: ChunkPos) -> u8;
    /// The chunks of the players' load tickets.
    fn player_centers(&self) -> &[ChunkPos];
    /// Gives a chunk with a ticket that is being generated its generation ticket.
    fn add_generation_ticket(&mut self, pos: ChunkPos);
    /// Places, moves or (`None`) removes the generation ticket of a chunk.
    fn set_generation_ticket(&mut self, pos: ChunkPos, level: Option<u8>);
    /// The level of a full chunk of the world and whether it waits to go live
    /// ([`super::Holder::unpromoted`]); `None` if the world has no full chunk there.
    fn full(&self, pos: ChunkPos) -> Option<(u8, bool)>;
    /// The full chunk at `pos` as it is now (shared).
    fn snapshot(&self, pos: ChunkPos) -> Option<Arc<ProtoChunk>>;
    /// A chunk became full: the world takes it over and makes it live if its level asks for a
    /// full chunk ([`super::Chunks::promote`]).
    fn adopt(&mut self, pos: ChunkPos, adopted: Adopted);
    /// Lets a full chunk that waited for its level go live.
    fn promote(&mut self, pos: ChunkPos);
    /// Light a neighbour's light step brought into a full chunk.
    fn merge_light(&mut self, from: &ProtoChunk);
    /// Blocks a neighbour's features wrote into a full chunk ([`super::finished`]); the blocks
    /// whose change can change light are queued for a light update.
    fn patch(&mut self, patch: super::finished::Patch);
    /// Sets the light of a full chunk. With `change` (the sections whose light levels changed,
    /// sent to the players) the chunk counts as changed only if the light did; without, it
    /// changes quietly (light that unloading a neighbour took away).
    fn set_light(&mut self, pos: ChunkPos, light: ChunkLight, change: Option<&LightChange>);
    /// Sections of a full chunk whose light changed because a neighbour's light did.
    fn note_light(&mut self, pos: ChunkPos, change: &LightChange);
    /// The chunk changed since it was last saved ([`super::Chunks::changed`]).
    fn note_changed(&mut self, pos: ChunkPos);
    /// A chunk passed the spawn step as a generated chunk.
    fn generated(&mut self, pos: ChunkPos);
    /// A chunk's generation finished now ([`super::Chunks::generated_now`]).
    fn generated_full(&mut self, pos: ChunkPos);
    /// The snapshot of the chunk being encoded for saving: a load takes this version.
    fn encoding(&self, pos: ChunkPos) -> Option<Arc<ProtoChunk>>;
    /// Changed blocks whose light is still to update, per chunk: the world records the blocks
    /// it changes, the system the blocks generation changed, and takes them for its light
    /// updates.
    fn relight_queue(&mut self) -> &mut FxHashMap<ChunkPos, Vec<BlockPos>>;
    /// Drops the noise biomes a full chunk kept for its neighbours' retrogen.
    fn drop_retrogen_noise(&mut self, pos: ChunkPos);
    /// Gives back the sky light sources a full chunk keeps for the light steps around it
    /// ([`hybrid_chunk::Chunk::sky_sources`]) if nothing else holds the chunk.
    fn forget_sky_sources(&mut self, pos: ChunkPos);
}

/// A chunk that became full and goes to the world ([`LivePort::adopt`]).
#[derive(Debug)]
pub(super) struct Adopted {
    pub(super) chunk: Arc<ProtoChunk>,
    pub(super) level: u8,
    /// Set while no ticket needs it: it unloads from this tick on.
    pub(super) unload_at: Option<u64>,
    pub(super) saved: SaveState,
}

/// The save marks of a chunk that changes owner.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SaveState {
    pub(super) dirty: bool,
    pub(super) entities_dirty: bool,
    pub(super) entities_stored: bool,
    pub(super) poi_dirty: bool,
    /// The stored entities were upgraded when the chunk loaded ([`super::Holder`]'s
    /// `entities_upgraded`): written once the game writes the entities back.
    pub(super) entities_upgraded: bool,
}

/// One chunk of the system: loading or generating, below full.
#[derive(Debug, Default)]
pub(super) struct ProtoHolder {
    /// The chunk; `None` while it loads.
    pub(super) chunk: Option<Arc<ProtoChunk>>,
    pub(super) level: u8,
    /// A job writes this chunk (load, generation step).
    pub(super) busy: bool,
    /// What is not saved yet.
    pub(super) saved: SaveState,
    /// The load request while the chunk is read.
    pub(super) loading: Option<Token>,
    /// Tick from which an unneeded chunk may be unloaded.
    pub(super) unload_at: Option<u64>,
    /// Set while a queued generation step of this chunk is not needed any more (its level left
    /// [`MAX_LEVEL`]); the step is then skipped when it starts.
    pub(super) unneeded: Option<Arc<AtomicBool>>,
    /// The order within its level it was last queued with ([`ChunkSystem::set_focus`]).
    pub(super) rank: u8,
    /// Whether it was last queued within an urgent area ([`ChunkSystem::set_urgent`]).
    pub(super) urgent: bool,
    /// The step whose missing neighbours were last added as dependencies.
    pub(super) planned: Option<ChunkStatus>,
    /// Where the last check of the planned step stopped in its scan of the neighbours (index
    /// into the square around the chunk): the next check resumes there.
    pub(super) scan_from: u16,
    /// The stored status of a loaded chunk whose stored light was not trusted (`isLightOn`
    /// 0): it runs the light steps again, but keeps and saves its stored status like Vanilla,
    /// which only lights it again, and its spawn step does not spawn the original mobs again.
    pub(super) relit_from: Option<ChunkStatus>,
    /// The chunk was loaded with Vanilla's `retrogen` of its biomes per block (stored before
    /// 26.4, `MoveNoiseBiomesFix`): Vanilla loads it as a proto chunk, so the features of its
    /// neighbours write into it until it is full again, unlike a full chunk only lit again.
    pub(super) retrogen: bool,
    /// Light was computed from the chunk's blocks: a light step or a light update read them
    /// (also one still running), or the chunk was loaded lit. Until then, a change of its blocks
    /// needs no light update: light from a chunk's blocks reaches no further than the chunks next
    /// to it, and the light steps to come there read the blocks as they are then.
    pub(super) light_read: bool,
    /// The forming group that reserved this chunk (busy) as a member or as a chunk its
    /// features write ([`group`]).
    pub(super) group: Option<u32>,
    /// A stored stream could not be loaded: the holder keeps an empty
    /// placeholder that takes no step and is never saved, so the record stays as it is.
    pub(super) refused: bool,
}

impl ProtoHolder {
    #[inline]
    pub(super) fn status(&self) -> Option<ChunkStatus> {
        self.chunk.as_ref().map(|c| c.status)
    }

    /// Whether the next step runs inline on the world thread (spawn and full): it needs no
    /// job slot and frees the chunks waiting for this one.
    fn inline_next(&self) -> bool {
        matches!(self.status(), Some(ChunkStatus::Light | ChunkStatus::Spawn))
    }

    /// The [`ChunkStatus::reach`] of the next step (a load: the first one).
    fn next_reach(&self) -> u8 {
        self.status()
            .and_then(ChunkStatus::next)
            .unwrap_or(ChunkStatus::Empty)
            .reach()
    }

    /// Marks the chunk changed; the first change since the last save queues it for the next
    /// save round.
    pub(super) fn touch(&mut self, pos: ChunkPos, port: &mut impl LivePort) {
        let s = &mut self.saved;
        if !s.dirty {
            if !s.entities_dirty && !s.poi_dirty {
                port.note_changed(pos);
            }
            s.dirty = true;
        }
    }

    /// Marks the chunk's entities changed, like [`ProtoHolder::touch`].
    pub(super) fn touch_entities(&mut self, pos: ChunkPos, port: &mut impl LivePort) {
        let s = &mut self.saved;
        if !s.entities_dirty {
            if !s.dirty && !s.poi_dirty {
                port.note_changed(pos);
            }
            s.entities_dirty = true;
        }
    }

    /// Marks the chunk's POI changed, like [`ProtoHolder::touch`].
    pub(super) fn touch_poi(&mut self, pos: ChunkPos, port: &mut impl LivePort) {
        let s = &mut self.saved;
        if !s.poi_dirty {
            if !s.dirty && !s.entities_dirty {
                port.note_changed(pos);
            }
            s.poi_dirty = true;
        }
    }

    /// Whether anything is unsaved. A refused chunk never is: both save paths (rounds and
    /// unloads) ask this first, so nothing is ever written over its record.
    pub(super) fn unsaved(&self) -> bool {
        !self.refused && (self.saved.dirty || self.saved.entities_dirty || self.saved.poi_dirty)
    }

    /// Whether this unsaved chunk holds generation alone: it is stored below full and was not
    /// full before a relight. A full one (loaded, from a save being encoded, lit again) may
    /// hold what players left there.
    pub(super) fn unsaved_generation(&self) -> bool {
        self.unsaved()
            && self
                .chunk
                .as_ref()
                .is_some_and(|chunk| chunk.status < ChunkStatus::Full)
            && self
                .relit_from
                .is_none_or(|stored| stored < ChunkStatus::Full)
    }
}

/// The place of a queued chunk in [`ChunkSystem::check`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Queued {
    /// Its next step runs inline (spawn, full).
    inline: bool,
    /// The [`ChunkStatus::reach`] of the next step it was queued with ([`urgency`]).
    reach: u8,
    level: u8,
    /// The order within its level ([`ChunkSystem::set_focus`]).
    rank: u8,
    /// Queued within an urgent area ([`ChunkSystem::set_urgent`]).
    urgent: bool,
}

impl Queued {
    fn key(self, pos: ChunkPos) -> CheckKey {
        (
            !self.inline,
            urgency(self.level, self.reach, self.urgent),
            self.level,
            self.rank,
            pos,
        )
    }
}

/// An entry of [`ChunkSystem::check`]: those whose next step runs inline first (`false` sorts
/// first), then the most urgent (lowest [`urgency`] of the next step), then the lowest level,
/// then by rank (nearest to a focus).
type CheckKey = (bool, u8, u8, u8, ChunkPos);

/// The chunk system of one world.
pub(super) struct ChunkSystem {
    info: WorldInfo,
    settings: ChunkSettings,
    slots: ChunkSlots,
    /// The chunks below full.
    pub(super) protos: FxHashMap<ChunkPos, ProtoHolder>,
    /// Chunks to check, ordered by [`CheckKey`]; full chunks of the world too (their
    /// generation ticket goes, and they go live once their level asks for it).
    check: BTreeSet<CheckKey>,
    /// The place of every chunk in `check`.
    queued: FxHashMap<ChunkPos, Queued>,
    /// Points the players' views move towards ([`ChunkSystem::set_focus`]).
    focus: Vec<ChunkPos>,
    /// Centres and reaches of the areas whose work goes first ([`ChunkSystem::set_urgent`]).
    urgent: Vec<(ChunkPos, u8)>,
    /// Chunks parked on a neighbour.
    waiters: FxHashMap<ChunkPos, Vec<ChunkPos>>,
    /// The job budget in use ([`ChunkSettings::max_jobs`]): one per job, a group of steps
    /// by the chunks it takes ([`group`]).
    pub(super) in_flight: usize,
    /// Generation and light step jobs queued or running.
    step_jobs: usize,
    /// The groups of generation steps being formed ([`group`]).
    pub(super) groups: group::Groups,
    done_tx: DoneSender,
    inbox_tx: CompletionTarget,
    tokens: Arc<AtomicU64>,
    /// Loads waiting for the store, by token.
    loads: FxHashMap<Token, PendingLoad>,
    /// Inside a run between ticks: nothing becomes full and no loaded full chunk goes live.
    between_ticks: bool,
    /// Loaded full chunks that arrived between ticks; they go live in the next tick.
    loaded_between_ticks: Vec<LoadedChunk>,
    /// Chunks whose next step (spawn, full) waits for the next tick.
    due_next_tick: FxHashSet<ChunkPos>,
    /// Chunks that started waiting for the next tick (`due_next_tick`, `loaded_between_ticks`)
    /// since the last [`ChunkSystem::take_due`].
    due_new: Vec<ChunkPos>,
    /// Inside [`ChunkSystem::promote_between_ticks`]: the chunks that may go live.
    promote_now: FxHashSet<ChunkPos>,
    /// Chunks whose level left [`MAX_LEVEL`].
    unload_candidates: FxHashSet<ChunkPos>,
    /// The chunks whose changes the light update in flight handles (none: no update in
    /// flight). The next one starts when it is applied, so every update reads the light the one
    /// before left. Light updates do not count against the job budget of loading and
    /// generation.
    pub(super) relighting: FxHashSet<ChunkPos>,
    /// The most chunks the next light update takes (at most `max_relights`): halved when most
    /// of an update was thrown away, doubled when none was ([`Self::apply_relit`]).
    relight_cap: usize,
    /// Blocks a features job wrote into finished chunks below full that another job held
    /// when it ended: they go in when that job is done ([`Self::patch_finished`]).
    deferred_patches: FxHashMap<ChunkPos, Vec<(BlockPos, BlockStateId, BlockStateId)>>,
    /// Light updates after block changes.
    pub(super) relights: Relights,
    /// Chunk work for nothing in the system ([`super::Chunks::waste`]).
    pub(super) waste: ChunkWaste,
    /// Chunks unloaded lately, to count those loaded again soon ([`ChunkWaste::reloaded`]).
    recent_unloads: RecentUnloads,
    /// The chunks refused on load that were reported (once each).
    refused: FxHashSet<ChunkPos>,
    /// Chunk versions the system let go, freed by a job ([`ChunkSystem::free_dead`]).
    dead: Dead,
}

impl ChunkSystem {
    pub(super) fn new(
        info: WorldInfo,
        settings: ChunkSettings,
        slots: ChunkSlots,
        done_tx: DoneSender,
        inbox_tx: CompletionTarget,
        tokens: Arc<AtomicU64>,
    ) -> Self {
        ChunkSystem {
            info,
            settings,
            slots,
            protos: FxHashMap::default(),
            check: BTreeSet::new(),
            queued: FxHashMap::default(),
            focus: Vec::new(),
            urgent: Vec::new(),
            waiters: FxHashMap::default(),
            in_flight: 0,
            step_jobs: 0,
            groups: group::Groups::default(),
            done_tx,
            inbox_tx,
            tokens,
            loads: FxHashMap::default(),
            between_ticks: false,
            loaded_between_ticks: Vec::new(),
            due_next_tick: FxHashSet::default(),
            due_new: Vec::new(),
            promote_now: FxHashSet::default(),
            unload_candidates: FxHashSet::default(),
            relighting: FxHashSet::default(),
            relight_cap: usize::MAX,
            deferred_patches: FxHashMap::default(),
            relights: Relights::default(),
            waste: ChunkWaste::default(),
            recent_unloads: RecentUnloads::default(),
            refused: FxHashSet::default(),
            dead: Dead::default(),
        }
    }

    /// The settings the world changed at runtime (max relights, feature order).
    pub(super) fn settings_mut(&mut self) -> &mut ChunkSettings {
        &mut self.settings
    }

    /// Whether nothing is queued, in flight or waiting to unload.
    pub(super) fn is_idle(&self) -> bool {
        self.in_flight == 0
            && self.check.is_empty()
            && self.unload_candidates.is_empty()
            && self.groups.is_empty()
    }

    /// Whether a check or job may still make progress ([`super::Chunks::run_blocking`]).
    pub(super) fn may_progress(&self) -> bool {
        self.in_flight > 0
            || !self.check.is_empty()
            || !self.relighting.is_empty()
            || !self.groups.is_empty()
    }

    /// Hands a chunk that became full to the world; `false` if there is none.
    fn hand_over(&mut self, pos: ChunkPos, port: &mut impl LivePort) -> bool {
        let Some(holder) = self.protos.remove(&pos) else {
            return false;
        };
        let Some(chunk) = holder.chunk else {
            return false;
        };
        debug_assert_eq!(chunk.status, ChunkStatus::Full);
        debug_assert!(!holder.busy, "a job works on chunk {pos:?} handed over");
        self.unload_candidates.remove(&pos);
        port.adopt(
            pos,
            Adopted {
                chunk,
                level: holder.level,
                unload_at: holder.unload_at,
                saved: holder.saved,
            },
        );
        true
    }

    /// The level of a chunk below full.
    pub(super) fn level(&self, pos: ChunkPos) -> Option<u8> {
        self.protos.get(&pos).map(|h| h.level)
    }

    /// Whether a token is a load of the system.
    pub(super) fn owns(&self, token: Token) -> bool {
        self.loads.contains_key(&token)
    }

    /// The next store token (shared with the world's saves).
    fn next_token(&self) -> Token {
        Token(self.tokens.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Hands the chunk versions let go since the last call to a job that frees them.
    pub(super) fn free_dead(&mut self) {
        if self.dead.chunks.is_empty() && self.dead.other.is_empty() {
            return;
        }
        let dead = std::mem::take(&mut self.dead);
        self.slots
            .executor
            .spawn(job_priority(0, 0, 0), Box::new(move || drop(dead)));
    }

    // --- The fixed points of the world's tick ------------------------------------------

    /// The start of the chunk source tick: everything waiting for the next tick goes live now.
    pub(super) fn start_tick(&mut self, port: &mut impl LivePort) {
        self.due_new.clear();
        for (pos, chunk, entities) in std::mem::take(&mut self.loaded_between_ticks) {
            self.apply_loaded(pos, Ok(Some(chunk)), entities, port);
        }
        for pos in std::mem::take(&mut self.due_next_tick) {
            self.enqueue(pos, port);
        }
    }

    /// Starts runs between ticks ([`super::Chunks::pump`]): chunks make progress towards full
    /// only; steps to spawn and full and loaded full chunks wait for the next tick.
    pub(super) fn set_between_ticks(&mut self, between: bool) {
        self.between_ticks = between;
    }

    /// Moves the chunks that started waiting for the next tick to go live since the last call
    /// to `out`.
    pub(super) fn take_due(&mut self, out: &mut Vec<ChunkPos>) {
        out.append(&mut self.due_new);
    }

    /// Lets those of `chunks` that wait for the next tick go live now, between ticks
    /// ([`super::Chunks::promote_between_ticks`]).
    pub(super) fn promote_between_ticks(&mut self, chunks: &[ChunkPos], port: &mut impl LivePort) {
        self.between_ticks = true;
        self.promote_now.extend(chunks.iter().copied());
        for (pos, chunk, entities) in std::mem::take(&mut self.loaded_between_ticks) {
            if self.promote_now.contains(&pos) {
                self.apply_loaded(pos, Ok(Some(chunk)), entities, port);
            } else {
                self.loaded_between_ticks.push((pos, chunk, entities));
            }
        }
        for pos in chunks {
            if self.due_next_tick.remove(pos) {
                self.enqueue(*pos, port);
            }
        }
        for _ in 0..1024 {
            if !self.dispatch(port) {
                break;
            }
        }
        self.promote_now.clear();
        self.between_ticks = false;
    }

    /// What a synchronous load wants now: everything waiting for the next tick.
    pub(super) fn release_waiting(&mut self, port: &mut impl LivePort) {
        for (at, chunk, entities) in std::mem::take(&mut self.loaded_between_ticks) {
            self.apply_loaded(at, Ok(Some(chunk)), entities, port);
        }
        for at in std::mem::take(&mut self.due_next_tick) {
            self.enqueue(at, port);
        }
    }

    // --- Levels and the check queue ----------------------------------------------------

    /// Brings a chunk the world holds no full chunk of to its level `new` (ticket level
    /// `ticket`, level before `old`).
    pub(super) fn apply_level(
        &mut self,
        pos: ChunkPos,
        ticket: u8,
        old: u8,
        new: u8,
        port: &mut impl LivePort,
    ) {
        if new <= MAX_LEVEL {
            // Chunks only the generation pyramid reaches are added once a step needs them.
            if ticket > super::MAX_TICKET_LEVEL && !self.protos.contains_key(&pos) {
                return;
            }
            let holder = self.protos.entry(pos).or_default();
            // A step beyond what the chunk needs now is skipped if it did not start (#798).
            if let Some(unneeded) = &holder.unneeded {
                let beyond = holder.planned > required_status(new);
                unneeded.store(beyond, Ordering::Relaxed);
            }
            holder.level = new;
            holder.unload_at = None;
            self.unload_candidates.remove(&pos);
        } else if let Some(holder) = self.protos.get_mut(&pos) {
            // A generation step nobody needs any more is skipped if it did not start.
            if let Some(unneeded) = &holder.unneeded {
                unneeded.store(true, Ordering::Relaxed);
            }
            holder.level = new;
            // At least one tick later, like full chunks.
            holder.unload_at = Some(port.unload_at());
            self.unload_candidates.insert(pos);
            // A queued load nobody needs any more is dropped before IO and decoding.
            if holder.chunk.is_none()
                && let Some(token) = holder.loading
            {
                self.slots.store.cancel(token);
            }
        } else {
            return;
        }
        self.level_moved(pos, old, new, port);
    }

    /// The work a level change of any chunk gives (full chunks of the world included): only a
    /// new required status gives a chunk work; a full chunk moving closer to a player (level 25
    /// to 24) needs no check.
    pub(super) fn level_moved(
        &mut self,
        pos: ChunkPos,
        old: u8,
        new: u8,
        port: &mut impl LivePort,
    ) {
        if new > MAX_LEVEL {
            self.dequeue(pos);
            if self.settings.vanilla_feature_order {
                self.wake(pos, port);
            }
            return;
        }
        self.requeue(pos, new);
        if new < old && required_status(new) != required_status(old) {
            self.enqueue(pos, port);
        } else if new > old
            && required_status(new) != required_status(old)
            && self.settings.vanilla_feature_order
        {
            // Chunks waiting to decorate after it may not have to any more.
            self.wake(pos, port);
        }
    }

    /// Moves a queued chunk to its place for its new level.
    fn requeue(&mut self, pos: ChunkPos, level: u8) {
        if let Some(queued) = self.queued.get_mut(&pos) {
            self.check.remove(&queued.key(pos));
            queued.level = level;
            self.check.insert(queued.key(pos));
        }
    }

    /// Takes a chunk out of the queue.
    fn dequeue(&mut self, pos: ChunkPos) {
        if let Some(queued) = self.queued.remove(&pos) {
            self.check.remove(&queued.key(pos));
        }
    }

    /// Queues a chunk (of the system, or a full chunk of the world) for a check.
    pub(super) fn enqueue(&mut self, pos: ChunkPos, port: &impl LivePort) {
        if self.queued.contains_key(&pos) {
            return;
        }
        let (rank, urgent) = (self.rank(pos), self.is_urgent(pos));
        let (level, inline, reach) = if let Some(holder) = self.protos.get_mut(&pos) {
            if holder.level > MAX_LEVEL {
                return;
            }
            holder.rank = rank;
            holder.urgent = urgent;
            (holder.level, holder.inline_next(), holder.next_reach())
        } else if let Some((level, _)) = port.full(pos) {
            (level, false, ChunkStatus::Empty.reach())
        } else {
            return;
        };
        if level > MAX_LEVEL {
            return;
        }
        let queued = Queued {
            inline,
            reach,
            level,
            rank,
            urgent,
        };
        self.queued.insert(pos, queued);
        self.check.insert(queued.key(pos));
    }

    /// Re-checks the chunks parked on `pos`, and `pos`.
    pub(super) fn wake(&mut self, pos: ChunkPos, port: &impl LivePort) {
        if let Some(waiters) = self.waiters.remove(&pos) {
            for waiter in waiters {
                self.enqueue(waiter, port);
            }
        }
        self.enqueue(pos, port);
    }

    // --- Unloading and saving ------------------------------------------------------------

    /// Re-checks the chunks parked on `pos` (a full chunk the world unloads).
    pub(super) fn wake_waiters(&mut self, pos: ChunkPos, port: &impl LivePort) {
        if let Some(waiters) = self.waiters.remove(&pos) {
            for waiter in waiters {
                self.enqueue(waiter, port);
            }
        }
    }

    /// Unloads the unneeded chunks below full whose time came; their unsaved records go into
    /// `save`, the waiters parked on them check again. Returns how many unloaded.
    pub(super) fn unload(
        &mut self,
        save_allowed: bool,
        save: &mut Vec<Snapshot>,
        port: &mut impl LivePort,
    ) -> usize {
        let now = port.tick();
        let queue = port.relight_queue();
        let ready: Vec<ChunkPos> = self
            .unload_candidates
            .iter()
            .copied()
            .filter(|pos| {
                self.protos.get(pos).is_some_and(|holder| {
                    holder.level > MAX_LEVEL
                        && holder.unload_at.is_some_and(|at| at <= now)
                        && !holder.busy
                        && (save_allowed || !holder.unsaved())
                })
            })
            .filter(|&pos| !self.relight_reaches(pos, queue))
            .collect();
        let mut unloaded = 0;
        for pos in ready {
            self.unload_candidates.remove(&pos);
            let Some(mut holder) = self.protos.remove(&pos) else {
                continue;
            };
            unloaded += 1;
            self.recent_unloads.unloaded(now, pos);
            if let Some(chunk) = holder.chunk.as_ref() {
                self.waste.unloaded_unfinished += 1;
                self.forget_unkept_light(chunk, port);
            }
            self.wake_waiters(pos, port);
            if holder.unsaved()
                && let Some(mut chunk) = holder.chunk.take()
            {
                // Storage sees packed blocks only.
                if chunk.chunk.is_dense() {
                    Arc::make_mut(&mut chunk).chunk.pack_blocks();
                }
                super::save::keep_stored_status(&mut chunk, holder.relit_from);
                save.push(Snapshot {
                    entities: holder.saved.entities_dirty
                        && (holder.saved.entities_stored || !chunk.entities.is_empty()),
                    poi: holder.saved.poi_dirty,
                    blocks: holder.saved.dirty,
                    chunk,
                });
            }
            if let Some(chunk) = holder.chunk.take() {
                self.dead.chunk(chunk);
            }
        }
        self.recent_unloads.expire(now);
        unloaded
    }

    /// Whether a light update that is queued (`queue`) or running can write the light of the
    /// chunk at `pos`: it stays loaded until the update is applied, so the light it stores is
    /// the light of its blocks.
    pub(super) fn relight_reaches(
        &self,
        pos: ChunkPos,
        queue: &FxHashMap<ChunkPos, Vec<BlockPos>>,
    ) -> bool {
        if queue.is_empty() && self.relighting.is_empty() {
            return false;
        }
        (-1..=1).any(|dz| {
            (-1..=1).any(|dx| {
                let center = ChunkPos::new(pos.x + dx, pos.z + dz);
                queue.contains_key(&center) || self.relighting.contains(&center)
            })
        })
    }

    /// Unloads a chunk early on a plugin's request ([`super::Chunks::request_unload`]):
    /// `None` if the system has no such chunk.
    pub(super) fn request_unload(&mut self, pos: ChunkPos, save: bool, at: u64) -> Option<bool> {
        let holder = self.protos.get_mut(&pos)?;
        if holder.level <= MAX_LEVEL {
            return Some(false);
        }
        if !save {
            holder.saved.dirty = false;
        }
        holder.unload_at = Some(holder.unload_at.map_or(at, |due| due.min(at)));
        self.unload_candidates.insert(pos);
        Some(true)
    }

    /// Takes the snapshot of a changed chunk below full for saving: `None` if the system has
    /// no such chunk or it is unchanged, or a job works on it (then `requeue` is set: it is
    /// saved in the next round).
    pub(super) fn capture(&mut self, pos: ChunkPos, requeue: &mut bool) -> Option<Snapshot> {
        let holder = self.protos.get_mut(&pos)?;
        if !holder.unsaved() {
            return None;
        }
        if holder.busy {
            *requeue = true;
            return None;
        }
        let chunk = holder.chunk.as_mut()?;
        // A dense chunk is packed by its encode job ([`super::super::save_pipeline::packed`]),
        // not on the tick.
        let blocks = std::mem::take(&mut holder.saved.dirty);
        let entities = std::mem::take(&mut holder.saved.entities_dirty)
            && (holder.saved.entities_stored || !chunk.entities.is_empty());
        if entities {
            holder.saved.entities_stored = !chunk.entities.is_empty();
        }
        let poi = std::mem::take(&mut holder.saved.poi_dirty);
        let mut chunk = Arc::clone(chunk);
        super::save::keep_stored_status(&mut chunk, holder.relit_from);
        Some(Snapshot {
            chunk,
            blocks,
            entities,
            poi,
        })
    }

    /// Marks what an encode job could not write unsaved again: `false` if the system has no
    /// loaded chunk there.
    pub(super) fn keep_failed(&mut self, snapshot: &Snapshot, port: &mut impl LivePort) -> bool {
        let pos = snapshot.chunk.pos;
        let Some(holder) = self.protos.get_mut(&pos).filter(|h| h.chunk.is_some()) else {
            return false;
        };
        if snapshot.blocks {
            holder.touch(pos, port);
        }
        if snapshot.entities {
            holder.touch_entities(pos, port);
        }
        if snapshot.poi {
            holder.touch_poi(pos, port);
        }
        true
    }

    // --- Reads for the world -------------------------------------------------------------

    /// Whether the chunk below full at `pos` brings no more light into the full chunks next
    /// to it: its light step ran, or its level asks for no light step. A chunk the system does
    /// not hold brings none either.
    pub(super) fn light_settled(&self, pos: ChunkPos) -> bool {
        self.protos.get(&pos).is_none_or(|holder| {
            holder.status() >= Some(ChunkStatus::Light)
                || required_status(holder.level) < Some(ChunkStatus::Light)
        })
    }

    /// The status of a chunk below full.
    pub(super) fn status(&self, pos: ChunkPos) -> Option<ChunkStatus> {
        self.protos.get(&pos).and_then(ProtoHolder::status)
    }

    /// A chunk below full at `StructureStarts` or later ([`super::Chunks::structure_chunk`]).
    pub(super) fn structure_chunk(&self, pos: ChunkPos) -> Option<&ProtoChunk> {
        self.protos
            .get(&pos)
            .and_then(|h| h.chunk.as_deref())
            .filter(|c| c.status >= ChunkStatus::StructureStarts)
    }

    /// Full chunks still pending during level preparation.
    pub(super) fn pending_full(&self, level_changes_pending: bool) -> usize {
        // A refused chunk also blocks neighbours that need it for generation. Once all
        // runnable work has drained, neither can advance by running more preparation ticks.
        if !self.refused.is_empty()
            && !level_changes_pending
            && !self.may_progress()
            && self.due_next_tick.is_empty()
            && self.loaded_between_ticks.is_empty()
        {
            return 0;
        }
        self.protos
            .values()
            .filter(|h| h.level <= super::FULL_LEVEL)
            .count()
    }

    /// Heap bytes of the chunks below full.
    pub(super) fn memory_bytes(&self) -> usize {
        self.protos
            .values()
            .map(|h| {
                size_of::<ProtoHolder>()
                    + h.chunk
                        .as_ref()
                        .map_or(0, |c| size_of::<ProtoChunk>() + c.chunk.heap_bytes())
            })
            .sum()
    }

    /// What the chunks below full carry besides blocks, light and heightmaps.
    pub(super) fn carried_memory_bytes(&self) -> (usize, usize) {
        self.protos
            .values()
            .filter_map(|h| h.chunk.as_ref())
            .map(|c| (c.stored_heap_bytes(), c.generation_heap_bytes()))
            .fold((0, 0), |(s, g), (hs, hg)| (s + hs, g + hg))
    }

    /// Visits the chunks below full.
    pub(super) fn positions(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.protos.keys().copied()
    }

    // --- Idle work -----------------------------------------------------------------------

    /// The chunks below full with dense blocks ([`super::idle`]).
    pub(super) fn dense(&self, out: &mut Vec<ChunkPos>) {
        out.extend(
            self.protos
                .iter()
                .filter(|(_, h)| h.chunk.as_ref().is_some_and(|c| c.chunk.is_dense()))
                .map(|(pos, _)| *pos),
        );
    }

    /// Runs `f` on the chunk at `pos` below full if nothing else holds it.
    pub(super) fn with_unshared(&mut self, pos: ChunkPos, f: impl FnOnce(&mut ProtoChunk)) {
        if let Some(holder) = self.protos.get_mut(&pos)
            && !holder.busy
            && let Some(chunk) = holder.chunk.as_mut().and_then(Arc::get_mut)
        {
            f(chunk);
        }
    }

    /// Frees spare room of the system's tables.
    pub(super) fn shrink_to_fit(&mut self) {
        self.protos.shrink_to_fit();
        self.waiters.shrink_to_fit();
        self.loads.shrink_to_fit();
        self.queued.shrink_to_fit();
        self.unload_candidates.shrink_to_fit();
    }

    /// The light computations after block changes.
    pub(super) fn relights(&self) -> Relights {
        self.relights
    }

    /// The chunk work for nothing the system counted.
    pub(super) fn waste(&self) -> ChunkWaste {
        self.waste
    }

    /// A full chunk of the world unloaded at `tick`: a load of it soon counts as a reload.
    pub(super) fn note_unloaded(&mut self, tick: u64, pos: ChunkPos) {
        self.recent_unloads.unloaded(tick, pos);
    }

    /// A job of `pos` finished: counted as done for nothing when no ticket needs the chunk any
    /// more.
    fn count_unneeded(&mut self, pos: ChunkPos) {
        if self.protos.get(&pos).is_none_or(|h| h.level > MAX_LEVEL) {
            self.waste.done_unneeded += 1;
        }
    }

    /// Puts light computed for a chunk below full into it.
    fn put_light(&mut self, pos: ChunkPos, light: ChunkLight, port: &mut impl LivePort) {
        if let Some(holder) = self.protos.get_mut(&pos)
            && let Some(chunk) = holder.chunk.as_mut()
        {
            *Arc::make_mut(chunk).chunk.light_mut() = light;
            holder.touch(pos, port);
        }
    }
}
