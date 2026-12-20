//! Vanilla's `CollectingNeighborUpdater`: neighbour and shape updates run breadth-first per
//! layer instead of recursing, and a chain stops after `max-chained-neighbor-updates`.
//!
//! An update that is triggered while updates run is collected for the current layer; after the
//! running update finished its current step, the collected ones go on top of the stack in the
//! order they were added. Multi-neighbour updates run one neighbour per step, in
//! `NeighborUpdater.UPDATE_ORDER` (west, east, down, up, north, south).

use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::{BlockId, BlockState, ids};

use super::Level;
use super::redstone_memo::Known;
use super::update;
use crate::hooks::PhysicsEntry;

/// `NeighborUpdater.UPDATE_ORDER`.
pub const UPDATE_ORDER: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
];

use crate::state::level::neighbors::FaceReads;
pub use crate::state::level::neighbors::NeighborUpdater;
pub(super) use crate::state::level::neighbors::Update;

impl Update {
    /// A multi-neighbour update starting at the first direction that is not skipped.
    pub(super) fn multi(source_pos: BlockPos, source: BlockId, skip: Option<Direction>) -> Update {
        let index = usize::from(Some(UPDATE_ORDER[0]) == skip);
        Update::Multi {
            source_pos,
            source,
            skip,
            index,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Update steps run on this thread, for measurements in tests.
    pub(crate) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What one step of an update does.
enum Step {
    Shape {
        direction: Direction,
        neighbour_state: BlockState,
        pos: BlockPos,
        neighbour_pos: BlockPos,
        flags: u32,
        limit: i32,
    },
    Neighbor {
        pos: BlockPos,
        source: BlockId,
        /// The neighbour mask of a wire's multi-neighbour update already said that the block
        /// at `pos` may have `neighborChanged`: the memo's inert check is skipped.
        live: bool,
    },
    Full {
        state: BlockState,
        pos: BlockPos,
        source: BlockId,
        moved: bool,
    },
}

impl NeighborUpdater {
    pub(super) fn new(max_chained: i32) -> NeighborUpdater {
        NeighborUpdater {
            max_chained,
            stack: Vec::new(),
            added_this_layer: Vec::new(),
            count: 0,
            faces: FaceReads::NONE,
        }
    }

    pub(super) fn set_max_chained(&mut self, max_chained: i32) {
        self.max_chained = max_chained;
    }
}

impl Level {
    /// `addAndRun(pos, update)`.
    pub(super) fn add_and_run(&mut self, mut new: Update) {
        if self.updater.count == 0 && self.updater.max_chained != 0 && self.run_idle_steps(&mut new)
        {
            return;
        }
        self.queue_and_run(new);
    }

    /// [`Level::add_and_run`] of `Update::Shape { direction, pos, neighbour_pos, .. }` without
    /// building the update when its idle step ([`Level::run_idle_steps`]) is all it does;
    /// whether it was (`false`: the caller adds the update with [`Level::queue_and_run`]).
    #[inline]
    pub(super) fn shape_idle(
        &mut self,
        direction: Direction,
        pos: BlockPos,
        neighbour_pos: BlockPos,
    ) -> bool {
        self.updater.count == 0
            && self.updater.max_chained != 0
            && self.idle_shape_step(direction, pos, neighbour_pos)
    }

    /// The rest of [`Level::add_and_run`] once no idle step ran `new` to its end.
    pub(super) fn queue_and_run(&mut self, new: Update) {
        let updater = &mut self.updater;
        let running = updater.count > 0;
        let too_many = updater.max_chained >= 0 && updater.count >= updater.max_chained;
        updater.count += 1;
        if !too_many {
            if running {
                updater.added_this_layer.push(new);
            } else {
                updater.stack.push(new);
            }
        } else if updater.count - 1 == updater.max_chained {
            log::error!(
                "Too many chained neighbor updates. Skipping the rest. First skipped position: {:?}",
                first_pos(&new)
            );
        }
        if !running {
            self.run_updates();
        }
    }

    /// The first steps of `update`, added while no update runs, that do nothing but their
    /// block read (a shape update of a block whose shape never changes, neighbour updates of
    /// blocks without `neighborChanged`): run here with that read, without the queue. Such a
    /// step triggers no other update, so what runs and in which order stays as the queue
    /// would run it. Whether nothing is left to run.
    fn run_idle_steps(&mut self, update: &mut Update) -> bool {
        match update {
            Update::Shape {
                direction,
                pos,
                neighbour_pos,
                ..
            } => self.idle_shape_step(*direction, *pos, *neighbour_pos),
            // Wire's own updates go through its neighbour mask (`next_live_step`); with a
            // physics listener the step fires the event.
            Update::Multi {
                source_pos,
                source,
                skip,
                index,
            } if *source != ids::REDSTONE_WIRE
                && !self
                    .hooks
                    .as_ref()
                    .is_some_and(|h| h.wants(crate::hooks::EventKind::BlockPhysics)) =>
            {
                while *index < UPDATE_ORDER.len() {
                    let direction = UPDATE_ORDER[*index];
                    let state = match self.read_face(*source_pos, direction) {
                        Some(state) => state,
                        None => self.block_loading(source_pos.relative(direction)),
                    };
                    if self
                        .behaviours
                        .get(state.block())
                        .neighbor_changed
                        .is_some()
                    {
                        return false;
                    }
                    #[cfg(test)]
                    count_steps(1);
                    *index += 1;
                    if *index < UPDATE_ORDER.len() && Some(UPDATE_ORDER[*index]) == *skip {
                        *index += 1;
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The idle step of a shape update of the block at `pos` (its neighbour at `neighbour_pos`
    /// towards `direction` changed): its block read; whether that was all of it.
    #[inline]
    fn idle_shape_step(
        &mut self,
        direction: Direction,
        pos: BlockPos,
        neighbour_pos: BlockPos,
    ) -> bool {
        let state = match self.known_face(neighbour_pos, direction.opposite(), pos) {
            Some(state) => state,
            None => self.block_loading(pos),
        };
        let done = is_plain(state);
        #[cfg(test)]
        count_steps(u64::from(done));
        done
    }

    /// The block beside `center` towards `direction` if a pure read gives it
    /// ([`Chunks::loaded_now_block`](hybrid_world::chunks::Chunks::loaded_now_block): its
    /// chunk needs no load, inside the build height), noted in [`FaceReads`]; `None` otherwise.
    #[inline]
    fn read_face(&mut self, center: BlockPos, direction: Direction) -> Option<BlockState> {
        let pos = center.relative(direction);
        if !self.in_height(pos.y) {
            return None;
        }
        let state = BlockState(self.chunks.loaded_now_block(pos)?);
        let key = self.chunks.view().read_key();
        let faces = &mut self.updater.faces;
        if faces.key != key || faces.center != center {
            *faces = FaceReads {
                key,
                center,
                ..FaceReads::NONE
            };
        }
        faces.known |= 1 << direction as u8;
        faces.states[direction as usize] = state;
        Some(state)
    }

    /// Notes the pure reads `read` (its states and `known`) of the blocks beside `center` in
    /// [`FaceReads`], made under the read key now.
    fn note_faces(&mut self, center: BlockPos, read: &FaceReads) {
        let key = self.chunks.view().read_key();
        let faces = &mut self.updater.faces;
        if faces.key != key || faces.center != center {
            *faces = FaceReads {
                key,
                center,
                ..*read
            };
            return;
        }
        for direction in UPDATE_ORDER {
            if read.known & (1 << direction as u8) != 0 {
                faces.states[direction as usize] = read.states[direction as usize];
            }
        }
        faces.known |= read.known;
    }

    /// The block at `pos`, beside `center` towards `direction`, from [`FaceReads`] if it was
    /// read there under the read key now and reads are still pure: what
    /// [`Level::block_loading`] would read, without its (then empty) side effects.
    #[inline]
    fn known_face(
        &self,
        center: BlockPos,
        direction: Direction,
        pos: BlockPos,
    ) -> Option<BlockState> {
        let faces = &self.updater.faces;
        (faces.known & (1 << direction as u8) != 0
            && faces.center == center
            && center.relative(direction) == pos
            && faces.key == self.chunks.view().read_key()
            && self.chunks.reads_are_pure())
        .then(|| {
            let state = faces.states[direction as usize];
            debug_assert_eq!(Some(state.0), self.chunks.loaded_now_block(pos), "{pos:?}");
            state
        })
    }

    /// `runUpdates()`.
    fn run_updates(&mut self) {
        while !self.updater.stack.is_empty() || !self.updater.added_this_layer.is_empty() {
            // The collected updates go on the stack so that the first added runs first.
            let updater = &mut self.updater;
            if !updater.added_this_layer.is_empty() {
                updater
                    .stack
                    .extend(updater.added_this_layer.drain(..).rev());
            }
            while self.updater.added_this_layer.is_empty() {
                let Some(&top) = self.updater.stack.last() else {
                    break;
                };
                // A wire's multi-neighbour update goes on at its next neighbour with
                // `neighborChanged` (the others do nothing, the reads skipped are pure); the
                // mask is read again at every step, so blocks changed by earlier steps count.
                let mask = match top {
                    Update::Multi {
                        source_pos, source, ..
                    } if source == ids::REDSTONE_WIRE => self.neighbour_mask(source_pos),
                    _ => None,
                };
                if mask.is_none()
                    && let Some(more) = self.physics_batch_step(top)
                {
                    if !more {
                        break;
                    }
                    continue;
                }
                let Some(top) = self.updater.stack.last_mut() else {
                    break;
                };
                let (step, more) = match mask {
                    Some(mask) => next_live_step(top, mask),
                    None => next_step(top),
                };
                if !more {
                    self.updater.stack.pop();
                }
                self.run_step(step);
                if !more {
                    break;
                }
            }
        }
        self.updater.stack.clear();
        self.updater.added_this_layer.clear();
        self.updater.count = 0;
    }

    /// The next steps of the multi-neighbour update `update` (on top of the stack) with one
    /// batch of `BLOCK_PHYSICS` events when a plugin listens and takes batches: from its next
    /// neighbour on, those without `neighborChanged` (whose steps do nothing but their event)
    /// and the first one with it, which ends the batch. Between those steps no update is added
    /// and handlers cannot write the world (they get it read-only), so each event sees the
    /// state its own step would read; the last neighbour's `neighborChanged` runs after the
    /// events, where its step runs it. `None` when nothing was batched (the step runs alone);
    /// else whether more steps of the update follow.
    fn physics_batch_step(&mut self, update: Update) -> Option<bool> {
        let Update::Multi {
            source_pos,
            source,
            skip,
            index,
        } = update
        else {
            return None;
        };
        if source == ids::REDSTONE_WIRE {
            return None;
        }
        if !self
            .hooks
            .as_ref()
            .is_some_and(|h| h.wants(crate::hooks::EventKind::BlockPhysics))
        {
            return None;
        }
        let mut entries = [PhysicsEntry {
            pos: source_pos,
            state: BlockState::AIR,
            cancelled: false,
        }; UPDATE_ORDER.len()];
        let (mut n, mut next, mut live) = (0, index, false);
        let mut read = FaceReads::NONE;
        while next < UPDATE_ORDER.len() {
            let direction = UPDATE_ORDER[next];
            let pos = source_pos.relative(direction);
            let state = if self.in_height(pos.y) {
                // A chunk that is not loaded now is loaded by the neighbour's own step.
                match self.chunks.loaded_now_block(pos) {
                    Some(state) => {
                        read.known |= 1 << direction as u8;
                        read.states[direction as usize] = BlockState(state);
                        BlockState(state)
                    }
                    None => break,
                }
            } else {
                self.block(pos)
            };
            entries[n] = PhysicsEntry {
                pos,
                state,
                cancelled: false,
            };
            n += 1;
            next += 1;
            if next < UPDATE_ORDER.len() && Some(UPDATE_ORDER[next]) == skip {
                next += 1;
            }
            if self
                .behaviours
                .get(state.block())
                .neighbor_changed
                .is_some()
            {
                live = true;
                break;
            }
        }
        self.note_faces(source_pos, &read);
        let batch = entries.get_mut(..n).filter(|b| b.len() >= 2)?;
        // Borrowed, not cloned like `hooks_for`: handlers get the level read-only.
        let hooks = self.hooks.as_ref()?;
        if !hooks.physics_batch(
            crate::hooks::HookWorld::of(self),
            source.default_state(),
            batch,
        ) {
            return None;
        }
        #[cfg(test)]
        STEPS.with(|s| s.set(s.get() + n as u64));
        let last = batch[n - 1];
        let more = next < UPDATE_ORDER.len();
        match self.updater.stack.last_mut() {
            Some(Update::Multi { index, .. }) if more => *index = next,
            _ => {
                self.updater.stack.pop();
            }
        }
        if live
            && !last.cancelled
            && let Some(f) = self.behaviours.get(last.state.block()).neighbor_changed
        {
            f(self, last.state, last.pos, source, false);
        }
        Some(more)
    }

    #[allow(
        clippy::needless_pass_by_value,
        reason = "the popped step is destructured in place; a borrow would copy every field out"
    )]
    fn run_step(&mut self, step: Option<Step>) {
        #[cfg(test)]
        STEPS.with(|s| s.set(s.get() + 1));
        match step {
            Some(Step::Shape {
                direction,
                neighbour_state,
                pos,
                neighbour_pos,
                flags,
                limit,
            }) => {
                // `NeighborUpdater.executeShapeUpdate`. In wire cascades (shape updates from
                // wire while reads are pure), plain blocks (whose shape never changes) and wire
                // states are taken from the memo.
                let pure =
                    neighbour_state.block() == ids::REDSTONE_WIRE && self.chunks.reads_are_pure();
                let key = self.chunks.view().read_key();
                let known = if pure {
                    self.redstone_memo.known(key, pos)
                } else {
                    Known::default()
                };
                if known.plain() {
                    debug_assert!(is_plain(self.block_loading(pos)), "{pos:?}");
                    return;
                }
                let current = match known.wire_state() {
                    Some(state) => {
                        debug_assert_eq!(BlockState(state), self.block_loading(pos), "{pos:?}");
                        BlockState(state)
                    }
                    None => self.block_loading(pos),
                };
                if flags & update::SKIP_SHAPE_UPDATE_ON_WIRE == 0
                    || !current.block().eq(&ids::REDSTONE_WIRE)
                {
                    if pure && is_plain(current) {
                        self.redstone_memo.put_plain(key, pos);
                        return;
                    }
                    if self.wire_shape_unchanged(current, pos, direction) {
                        debug_assert_eq!(
                            self.update_shape(
                                current,
                                pos,
                                direction,
                                neighbour_pos,
                                neighbour_state
                            ),
                            current,
                            "{pos:?}"
                        );
                        return;
                    }
                    let new =
                        self.update_shape(current, pos, direction, neighbour_pos, neighbour_state);
                    self.update_or_destroy(current, new, pos, flags, limit);
                }
            }
            Some(Step::Neighbor { pos, source, live }) => {
                // `NeighborUpdater.executeUpdate`. In wire cascades, blocks without
                // `neighborChanged` (air, most blocks around wire) are remembered while reads
                // are pure: the update does nothing, and the read it saves has no side effect.
                let pure = source == ids::REDSTONE_WIRE && self.chunks.reads_are_pure();
                let key = self.chunks.view().read_key();
                let known = if pure {
                    self.redstone_memo.known(key, pos)
                } else {
                    Known::default()
                };
                if !live && known.inert() {
                    return;
                }
                // A wire state the memo keeps is the one at `pos`, in a chunk loaded now: the
                // read it saves has no side effect. With Vanilla's wire, its neighbourhood is
                // known too.
                let state = match known.wire_state() {
                    Some(state) => {
                        debug_assert_eq!(BlockState(state), self.block_loading(pos), "{pos:?}");
                        if self.behaviours.vanilla_wire() {
                            crate::block::redstone::wire::neighbor_changed_known(
                                self,
                                BlockState(state),
                                pos,
                                known.wire(),
                            );
                            return;
                        }
                        BlockState(state)
                    }
                    None => self.block_loading(pos),
                };
                if !crate::block::hook_events::physics(self, pos, state, source) {
                    return;
                }
                match self.behaviours.get(state.block()).neighbor_changed {
                    Some(f) => f(self, state, pos, source, false),
                    None if pure => self.redstone_memo.put_inert(key, pos),
                    None => {}
                }
            }
            Some(Step::Full {
                state,
                pos,
                source,
                moved,
            }) if crate::block::hook_events::physics(self, pos, state, source) => {
                self.handle_neighbor_changed(state, pos, source, moved);
            }
            Some(Step::Full { .. }) | None => {}
        }
    }
}

/// `runNext`: the next step of `update` and whether more steps follow.
fn next_step(update: &mut Update) -> (Option<Step>, bool) {
    match *update {
        Update::Shape {
            direction,
            neighbour_state,
            pos,
            neighbour_pos,
            flags,
            limit,
        } => (
            Some(Step::Shape {
                direction,
                neighbour_state,
                pos,
                neighbour_pos,
                flags,
                limit,
            }),
            false,
        ),
        Update::Simple { pos, source } => (
            Some(Step::Neighbor {
                pos,
                source,
                live: false,
            }),
            false,
        ),
        Update::Full {
            state,
            pos,
            source,
            moved,
        } => (
            Some(Step::Full {
                state,
                pos,
                source,
                moved,
            }),
            false,
        ),
        Update::Multi {
            source_pos,
            source,
            skip,
            ref mut index,
        } => {
            let direction = UPDATE_ORDER[*index];
            *index += 1;
            if *index < UPDATE_ORDER.len() && Some(UPDATE_ORDER[*index]) == skip {
                *index += 1;
            }
            (
                Some(Step::Neighbor {
                    pos: source_pos.relative(direction),
                    source,
                    live: false,
                }),
                *index < UPDATE_ORDER.len(),
            )
        }
    }
}

/// [`next_step`] of a multi-neighbour update whose neighbours are known by `mask` (bit `i`:
/// the neighbour in `UPDATE_ORDER[i]` may have `neighborChanged`): the steps up to the next
/// such neighbour do nothing and are left out. Without one left, no step runs.
fn next_live_step(update: &mut Update, mask: u8) -> (Option<Step>, bool) {
    let Update::Multi {
        skip,
        ref mut index,
        ..
    } = *update
    else {
        return next_step(update);
    };
    let skip_index = skip.map_or(UPDATE_ORDER.len(), order_index);
    let left = u32::from(mask) & !(1 << skip_index) & (63 << *index);
    if left == 0 {
        // The step that runs (none) counts as one.
        #[cfg(test)]
        count_steps(skipped_steps(*index, UPDATE_ORDER.len(), skip_index).saturating_sub(1));
        *index = UPDATE_ORDER.len();
        return (None, false);
    }
    let next = left.trailing_zeros() as usize;
    #[cfg(test)]
    count_steps(skipped_steps(*index, next, skip_index));
    *index = next;
    next_step_live(update)
}

/// The index of `direction` in [`UPDATE_ORDER`].
#[inline]
fn order_index(direction: Direction) -> usize {
    match direction {
        Direction::West => 0,
        Direction::East => 1,
        Direction::Down => 2,
        Direction::Up => 3,
        Direction::North => 4,
        Direction::South => 5,
    }
}

/// The steps from `from` to `to` (exclusive) of a multi-neighbour update skipping
/// `skip_index`.
#[cfg(test)]
fn skipped_steps(from: usize, to: usize, skip_index: usize) -> u64 {
    (to - from - usize::from((from..to).contains(&skip_index))) as u64
}

/// Adds `steps` left out steps to [`STEPS`].
#[cfg(test)]
fn count_steps(steps: u64) {
    STEPS.with(|s| s.set(s.get() + steps));
}

/// [`next_step`] of a multi-neighbour update whose next neighbour may have `neighborChanged`.
fn next_step_live(update: &mut Update) -> (Option<Step>, bool) {
    let (step, more) = next_step(update);
    let step = match step {
        Some(Step::Neighbor { pos, source, .. }) => Some(Step::Neighbor {
            pos,
            source,
            live: true,
        }),
        step => step,
    };
    (step, more)
}

impl Level {
    /// The neighbour mask of `source` ([`RedstoneMemo::neighbours`](
    /// super::redstone_memo::RedstoneMemo::neighbours)) while reads are pure, read from the
    /// level the first time. A neighbour whose chunk would load counts as live.
    #[inline]
    fn neighbour_mask(&mut self, source: BlockPos) -> Option<u8> {
        if !self.chunks.reads_are_pure() {
            return None;
        }
        let key = self.chunks.view().read_key();
        if let Some(mask) = self.redstone_memo.neighbours(key, source) {
            debug_assert_eq!(mask, self.read_neighbour_mask(source), "{source:?}");
            return Some(mask);
        }
        let mask = self.read_neighbour_mask(source);
        self.redstone_memo.put_neighbours(key, source, mask);
        Some(mask)
    }

    /// [`Self::neighbour_mask`] from the level.
    #[cold]
    #[inline(never)]
    fn read_neighbour_mask(&self, source: BlockPos) -> u8 {
        let mut mask = 0;
        for (i, direction) in UPDATE_ORDER.into_iter().enumerate() {
            let pos = source.relative(direction);
            let inert = self.in_height(pos.y)
                && self.chunks.loaded_now_block(pos).is_some_and(|state| {
                    self.behaviours
                        .get(BlockState(state).block())
                        .neighbor_changed
                        .is_none()
                });
            if !inert {
                mask |= 1 << i;
            }
        }
        mask
    }

    /// Whether the shape update of the wire `state` at `pos` from its horizontal neighbour in
    /// `direction` keeps the state, known without the reads of `RedstoneWireBlock.updateShape`
    /// (only while reads are pure, so that leaving them out changes nothing): a wire towards
    /// another wire connects to its side (`getConnectingSide` is `SIDE`: wire is no support
    /// and no conductor), so a wire that is no cross and already has `side` there stays as it
    /// is.
    #[inline]
    fn wire_shape_unchanged(
        &mut self,
        state: BlockState,
        pos: BlockPos,
        direction: Direction,
    ) -> bool {
        if state.block() != ids::REDSTONE_WIRE
            || matches!(direction, Direction::Up | Direction::Down)
            || !self.chunks.reads_are_pure()
        {
            return false;
        }
        let wire = hybrid_block::wire_properties();
        let side = wire.side_of(direction).index(state);
        side == wire.side
            && !hybrid_block::HORIZONTAL
                .into_iter()
                .all(|d| wire.connected(state, d))
            && self.is_wire_at(pos.relative(direction))
    }

    /// Whether `pos` holds redstone wire: from the memo if it keeps the wire state there and
    /// reads are pure, else read.
    #[inline]
    pub(super) fn is_wire_at(&mut self, pos: BlockPos) -> bool {
        if self.chunks.reads_are_pure() {
            let key = self.chunks.view().read_key();
            if self.redstone_memo.wire_state(key, pos).is_some() {
                debug_assert!(self.block(pos).block() == ids::REDSTONE_WIRE, "{pos:?}");
                return true;
            }
        }
        self.block(pos).block() == ids::REDSTONE_WIRE
    }
}

/// Whether the shape of `state` never changes and its shape update does nothing else
/// (`BlockBehaviour.updateShape` without override; the level's extra work for beehives and
/// potent sulfur aside).
fn is_plain(state: BlockState) -> bool {
    use hybrid_block::{Class, class_of};
    class_of(state) == Class::Plain
        && state.block() != ids::POTENT_SULFUR
        && !crate::block::beehive::is_beehive(state.block())
}

fn first_pos(update: &Update) -> BlockPos {
    match *update {
        Update::Shape { pos, .. } | Update::Simple { pos, .. } | Update::Full { pos, .. } => pos,
        Update::Multi { source_pos, .. } => source_pos,
    }
}
