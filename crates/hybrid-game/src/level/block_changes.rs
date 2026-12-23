//! Block changes of a level: setting, removing and destroying blocks and the neighbour updates they cause.

use crate::actions::{Game, MobActions};

use super::{BlockEntity, Level, UPDATE_LIMIT, game_event, neighbors, update};
use crate::block;
use hybrid_base::{BlockPos, ChunkPos, Direction, SectionPos};
use hybrid_block::{self as shared, StateExt};
use hybrid_data::block::property::POTENT_SULFUR_STATE;
use hybrid_data::block::values::PotentSulfurState;
use hybrid_data::block::{BlockId, BlockState};
use hybrid_world::entity::EntityId;

impl Level {
    /// `setBlock(pos, state, flags)` with Vanilla's update depth.
    pub fn set_block(&mut self, pos: BlockPos, state: BlockState, flags: u32) -> bool {
        self.set_block_depth(pos, state, flags, UPDATE_LIMIT)
    }

    /// `setBlockAndUpdate(pos, state)`: [`update::ALL`].
    pub fn set_block_and_update(&mut self, pos: BlockPos, state: BlockState) -> bool {
        self.set_block(pos, state, update::ALL)
    }

    /// `setBlock(pos, state, flags, updateLimit)` (`Level.setBlock` with
    /// `LevelChunk.setBlockState`). Returns whether the block was set.
    #[inline]
    pub fn set_block_depth(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        flags: u32,
        limit: i32,
    ) -> bool {
        self.change_block(pos, state, flags, limit, |level, old| {
            level.block_entity_removed(old, state, pos, flags, None);
            false
        })
    }

    pub(crate) fn remove_for_player(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        drops: &mut block::drops::BreakDrops,
    ) -> bool {
        self.change_block(pos, state, update::ALL, UPDATE_LIMIT, |level, old| {
            level.block_entity_removed(old, state, pos, update::ALL, Some(drops));
            true
        })
    }

    /// The callback installs the block entity before any neighbour sees the new state.
    /// A committed snapshot remains successful if subsequent physics replaces it.
    #[inline]
    pub(super) fn change_block(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        flags: u32,
        limit: i32,
        install: impl FnOnce(&mut Self, BlockState) -> bool,
    ) -> bool {
        if !self.in_height(pos.y) {
            return false;
        }
        // `getChunkAt(pos)` loads the chunk.
        self.load_chunk(pos.chunk());
        // `LevelChunk.setBlockState`.
        let before = self.chunks.view().read_key();
        let Some(old) = self.chunks.set_block(pos, state.0).map(BlockState) else {
            return false;
        };
        let after = self.chunks.view().read_key();
        let wire = hybrid_data::block::ids::REDSTONE_WIRE;
        if old.is(wire) && state.is(wire) {
            self.redstone_memo.wire_changed(before, after, pos, state.0);
        } else {
            self.redstone_memo.block_changed(before, after, pos);
        }
        self.explosion_scratch
            .exposures
            .block_changed(before, after, (pos.x, pos.y, pos.z));
        let new_block = state.block();
        let block_changed = old.block() != new_block;
        let moved = flags & update::MOVE_BY_PISTON != 0;
        let committed = install(self, old);
        if (block_changed || block::is_rail(new_block)) && (flags & update::NEIGHBORS != 0 || moved)
        {
            self.affect_neighbors_after_removal(old, pos, moved);
        }
        if self.block_since(pos, after, state).block() != new_block {
            return committed;
        }
        if flags & update::SKIP_ON_PLACE == 0 {
            self.on_place(state, pos, old, moved);
        }
        if self.block_since(pos, after, state).block() == new_block {
            self.block_entity_placed(state, pos);
        }
        // `Level.setBlock`.
        if self.block_since(pos, after, state) == state {
            if flags & update::CLIENTS != 0 {
                self.send_block_updated(pos);
                if old.collision_shape() != state.collision_shape() {
                    Game::block_shape_changed(self, pos);
                }
            }
            if flags & update::NEIGHBORS != 0 {
                self.update_neighbors_at(pos, old.block());
                if Self::has_analog_output(state) {
                    self.update_neighbour_for_output_signal(pos, new_block);
                }
            }
            if flags & update::KNOWN_SHAPE == 0 && limit > 0 {
                let neighbour_flags = flags & !(update::NEIGHBORS | update::SUPPRESS_DROPS);
                self.update_indirect_neighbour_shapes(old, pos, neighbour_flags, limit - 1);
                self.update_neighbour_shapes(state, pos, neighbour_flags, limit - 1);
                self.update_indirect_neighbour_shapes(state, pos, neighbour_flags, limit - 1);
            }
            // `updatePOIOnBlockStateChange`.
            let (old_poi, new_poi) = (
                crate::poi::PoiType::of_state(old),
                crate::poi::PoiType::of_state(state),
            );
            if old_poi != new_poi {
                self.poi_changes.push((pos, old_poi, new_poi));
                self.flush_poi_changes();
            }
        }
        true
    }

    /// [`Level::block`] at `pos`, where `state` was set under the read key `key`: that state
    /// without the read while nothing was written since and reads are pure. Air is read, as
    /// a section without other blocks hides its air variants.
    #[inline]
    fn block_since(&self, pos: BlockPos, key: (u64, u64), state: BlockState) -> BlockState {
        if !state.is_air() && self.chunks.view().read_key() == key && self.chunks.reads_are_pure() {
            debug_assert_eq!(self.block(pos), state, "{pos:?}");
            state
        } else {
            self.block(pos)
        }
    }

    /// Writes many blocks of one section as a world editor's fast mode does (the batch block
    /// writes of plugins, without updates): no neighbour or shape updates, no `onPlace`, no drops and no mob
    /// path updates. Block entities and points of interest follow the new blocks, light and
    /// heightmaps as for [`Self::set_block`], and clients get the changes with the tick's
    /// section updates. `new(index)` gives the state for section index `(y * 16 + z) * 16 + x`
    /// or `None` to keep the block. The number of blocks that changed; `None` if the chunk is
    /// not loaded full.
    pub fn set_section_blocks(
        &mut self,
        chunk: ChunkPos,
        section_y: i32,
        new: impl FnMut(usize) -> Option<u16>,
    ) -> Option<usize> {
        let mut changes = Vec::new();
        if !self
            .chunks
            .set_section_blocks(chunk, section_y, new, |pos, old, new| {
                changes.push((pos, BlockState(old), BlockState(new)));
            })
        {
            return None;
        }
        let skip = update::SKIP_BLOCK_ENTITY_SIDEEFFECTS;
        for &(pos, old, new) in &changes {
            if old.block().info().block_entity != u16::MAX {
                self.block_entity_removed(old, new, pos, skip, None);
            }
            self.block_entity_placed(new, pos);
            let (old_poi, new_poi) = (
                crate::poi::PoiType::of_state(old),
                crate::poi::PoiType::of_state(new),
            );
            if old_poi != new_poi {
                self.poi_changes.push((pos, old_poi, new_poi));
            }
        }
        if !changes.is_empty() {
            // `send_block_updated` for each.
            let section = SectionPos {
                x: chunk.x,
                y: section_y,
                z: chunk.z,
            };
            let sent = self.output.changed.entry(section).or_default();
            for &(pos, ..) in &changes {
                sent.insert(pos);
            }
        }
        self.flush_poi_changes();
        Some(changes.len())
    }

    /// Applies the POI changes of block changes to the POI manager (`remove`, then `add`, as
    /// the server tasks of `updatePOIOnBlockStateChange` run); kept while the entities are out
    /// of the level.
    pub fn flush_poi_changes(&mut self) {
        if self.poi_changes.is_empty() || !self.entities.poi.live {
            return;
        }
        for (pos, old, new) in std::mem::take(&mut self.poi_changes) {
            if old.is_some() {
                self.entities.poi.remove(pos);
            }
            if let Some(ty) = new {
                self.entities.poi.add(pos, ty);
            }
        }
    }

    /// `removeBlock(pos, movedByPiston)`: the block becomes the fluid it holds.
    pub fn remove_block(&mut self, pos: BlockPos, moved: bool) -> bool {
        let fluid = self.fluid(pos);
        let flags = update::ALL | if moved { update::MOVE_BY_PISTON } else { 0 };
        self.set_block(pos, fluid.block_state(), flags)
    }

    /// `destroyBlock(pos, drop, breaker)`.
    pub fn destroy_block(&mut self, pos: BlockPos, drop: bool, breaker: Option<EntityId>) -> bool {
        self.destroy_block_depth(pos, drop, breaker, UPDATE_LIMIT)
    }

    /// `destroyBlock(pos, drop, breaker, updateLimit)`: break particles and sound, drops, then
    /// the block becomes the fluid it holds.
    pub fn destroy_block_depth(
        &mut self,
        pos: BlockPos,
        drop: bool,
        breaker: Option<EntityId>,
        limit: i32,
    ) -> bool {
        let state = self.block(pos);
        if state.is_air() {
            return false;
        }
        let fluid = self.fluid(pos).block_state();
        if !block::hook_events::destroy(self, pos, state, fluid, drop, breaker) {
            return false;
        }
        let destroyed = self.set_block_depth(pos, fluid, update::ALL, limit);
        if destroyed {
            let context = game_event::GameEventContext::with_state(breaker, state);
            self.game_event_block(game_event::events().block_destroy, pos, context);
        }
        destroyed
    }

    /// `sendBlockUpdated`: the position goes to the clients that see its chunk.
    pub fn send_block_updated(&mut self, pos: BlockPos) {
        self.output
            .changed
            .entry(pos.section())
            .or_default()
            .insert(pos);
    }

    // --- Updates -------------------------------------------------------------------------

    /// `updateNeighborsAt(pos, block)`: neighbour updates of the six neighbours in
    /// `NeighborUpdater.UPDATE_ORDER`.
    pub fn update_neighbors_at(&mut self, pos: BlockPos, source: BlockId) {
        self.update_neighbors_at_except(pos, source, None);
    }

    /// `updateNeighborsAtExceptFromFacing(pos, block, skip)`.
    pub fn update_neighbors_at_except(
        &mut self,
        pos: BlockPos,
        source: BlockId,
        skip: Option<Direction>,
    ) {
        self.add_and_run(neighbors::Update::multi(pos, source, skip));
    }

    /// `neighborChanged(pos, block)`.
    pub fn neighbor_changed(&mut self, pos: BlockPos, source: BlockId) {
        self.add_and_run(neighbors::Update::Simple { pos, source });
    }

    /// `neighborShapeChanged(direction, pos, neighbourPos, neighbourState, flags, limit)`.
    pub fn neighbor_shape_changed(
        &mut self,
        direction: Direction,
        pos: BlockPos,
        neighbour_pos: BlockPos,
        neighbour_state: BlockState,
        flags: u32,
        limit: i32,
    ) {
        self.add_and_run(neighbors::Update::Shape {
            direction,
            neighbour_state,
            pos,
            neighbour_pos,
            flags,
            limit,
        });
    }

    /// `state.updateNeighbourShapes(level, pos, flags, limit)`: every neighbour in
    /// `UPDATE_SHAPE_ORDER` learns that `state` is now at `pos`.
    pub fn update_neighbour_shapes(
        &mut self,
        state: BlockState,
        pos: BlockPos,
        flags: u32,
        limit: i32,
    ) {
        for direction in shared::UPDATE_SHAPE_ORDER {
            let neighbour = pos.relative(direction);
            // `neighbor_shape_changed` without building the update for a neighbour whose
            // shape never changes.
            if !self.shape_idle(direction.opposite(), neighbour, pos) {
                self.queue_and_run(neighbors::Update::Shape {
                    direction: direction.opposite(),
                    neighbour_state: state,
                    pos: neighbour,
                    neighbour_pos: pos,
                    flags,
                    limit,
                });
            }
        }
    }

    /// `state.updateIndirectNeighbourShapes(level, pos, flags, limit)`: only redstone wire has
    /// them (`RedstoneWireBlock.updateIndirectNeighbourShapes`): wire diagonally above and below
    /// a connected side learns about the block next to it.
    pub fn update_indirect_neighbour_shapes(
        &mut self,
        state: BlockState,
        pos: BlockPos,
        flags: u32,
        limit: i32,
    ) {
        if !state.is(hybrid_data::block::ids::REDSTONE_WIRE) {
            return;
        }
        let wire = shared::wire_properties();
        for direction in shared::HORIZONTAL {
            if !wire.connected(state, direction) {
                continue;
            }
            let side = pos.relative(direction);
            if self.is_wire_at(side) {
                continue;
            }
            for wire in [side.offset(0, -1, 0), side.offset(0, 1, 0)] {
                if self.is_wire_at(wire) {
                    let neighbour = wire.relative(direction.opposite());
                    let neighbour_state = self.block(neighbour);
                    self.neighbor_shape_changed(
                        direction.opposite(),
                        wire,
                        neighbour,
                        neighbour_state,
                        flags,
                        limit,
                    );
                }
            }
        }
    }

    /// `Block.updateOrDestroy(old, new, level, pos, flags, limit)`.
    pub fn update_or_destroy(
        &mut self,
        old: BlockState,
        new: BlockState,
        pos: BlockPos,
        flags: u32,
        limit: i32,
    ) {
        if new == old {
            return;
        }
        if new.is_air() {
            self.destroy_block_depth(pos, flags & update::SUPPRESS_DROPS == 0, None, limit);
        } else {
            self.set_block_depth(pos, new, flags & !update::SUPPRESS_DROPS, limit);
        }
    }

    /// `state.updateShape(...)` against this level.
    pub fn update_shape(
        &mut self,
        state: BlockState,
        pos: BlockPos,
        direction: Direction,
        neighbour_pos: BlockPos,
        neighbour_state: BlockState,
    ) -> BlockState {
        if block::beehive::is_beehive(state.block()) {
            block::beehive::neighbour_changed_shape(self, pos, state, neighbour_pos);
        }
        let new = shared::update_shape(self, state, pos, direction, neighbour_pos, neighbour_state);
        if new.block() == hybrid_data::block::ids::JUKEBOX {
            return block::jukebox::with_updated_playlist_mode(self, new, pos);
        }
        // `PotentSulfurBlock.validBlockState`: a block that becomes a periodic geyser starts a
        // new countdown.
        if state.block() == hybrid_data::block::ids::POTENT_SULFUR
            && !matches!(
                state.get(POTENT_SULFUR_STATE),
                Some(PotentSulfurState::Erupting | PotentSulfurState::Dormant)
            )
            && new.get(POTENT_SULFUR_STATE) == Some(PotentSulfurState::Dormant)
            && let Some(BlockEntity::PotentSulfur { countdown }) = self.block_entity_mut(pos)
        {
            *countdown = -1;
        }
        new
    }

    /// `state.canSurvive(level, pos)`.
    pub fn can_survive(&self, state: BlockState, pos: BlockPos) -> bool {
        shared::can_survive(self, state, pos)
    }

    // --- Behaviour dispatch --------------------------------------------------------------

    fn on_place(&mut self, state: BlockState, pos: BlockPos, old: BlockState, moved: bool) {
        if let Some(f) = self.behaviours.get(state.block()).on_place {
            f(self, state, pos, old, moved);
        }
    }

    /// `state.useWithoutItem(level, pos, player, hitResult)` of the block at `pos`.
    pub fn use_without_item(
        &mut self,
        pos: BlockPos,
        context: &block::UseContext,
    ) -> block::Interaction {
        let state = self.block(pos);
        match self.behaviours.get(state.block()).use_without_item {
            Some(f) => f(self, state, pos, context),
            None => block::Interaction::Pass,
        }
    }

    /// Whether the block of `state` reacts to entities inside it (`entityInside`).
    pub fn has_entity_inside(&self, state: BlockState) -> bool {
        self.behaviours.get(state.block()).entity_inside.is_some()
    }

    /// `state.entityInside(level, pos, entity, ...)` of the block at `pos`, behind Paper's
    /// `EntityInsideBlockEvent`.
    pub fn entity_inside(&mut self, pos: BlockPos, entity: EntityId) {
        let state = self.block(pos);
        if let Some(f) = self.behaviours.get(state.block()).entity_inside
            && crate::gameplay_actions::allowed_in(
                self,
                crate::gameplay_actions::action::INSIDE_BLOCK,
                entity,
                |a| a.pos(pos),
            )
        {
            f(self, state, pos, entity);
        }
    }

    /// `ServerLevel.updateNeighboursOnBlockSet(pos, oldState)`: the neighbour updates a command
    /// skipped while placing (`setblock`, `fill`, `clone`).
    pub fn update_neighbours_on_block_set(&mut self, pos: BlockPos, old: BlockState) {
        let state = self.block(pos);
        let block = state.block();
        if old.block() != block {
            self.affect_neighbors_after_removal(old, pos, false);
        }
        self.update_neighbors_at(pos, block);
        if Self::has_analog_output(state) {
            self.update_neighbour_for_output_signal(pos, block);
        }
    }

    /// `state.affectNeighborsAfterRemoval(level, pos, movedByPiston)`.
    pub(crate) fn affect_neighbors_after_removal(
        &mut self,
        state: BlockState,
        pos: BlockPos,
        moved: bool,
    ) {
        if let Some(f) = self
            .behaviours
            .get(state.block())
            .affect_neighbors_after_removal
        {
            f(self, state, pos, moved);
        }
    }

    /// `state.handleNeighborChanged(level, pos, block, orientation, movedByPiston)`.
    pub(super) fn handle_neighbor_changed(
        &mut self,
        state: BlockState,
        pos: BlockPos,
        source: BlockId,
        moved: bool,
    ) {
        if let Some(f) = self.behaviours.get(state.block()).neighbor_changed {
            f(self, state, pos, source, moved);
        }
    }
}
