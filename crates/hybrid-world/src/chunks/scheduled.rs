//! The scheduled block and fluid ticks of the live chunks ([`LevelTicks`]): scheduling,
//! collecting and running them, copying and clearing areas, against the world's game time.

use hybrid_base::{BlockPos, ChunkPos};

use super::{Chunks, tick_check};
use crate::ticks::{LevelTicks, ScheduledTick, TickPriority};

impl Chunks {
    /// The game time ticks are scheduled and saved against.
    pub fn game_time(&self) -> i64 {
        self.game_time
    }

    /// Sets the game time (once per tick, by the world).
    pub fn set_game_time(&mut self, game_time: i64) {
        self.game_time = game_time;
    }

    fn new_tick(
        &mut self,
        pos: BlockPos,
        kind: u16,
        delay: i32,
        priority: TickPriority,
    ) -> ScheduledTick {
        let sub_tick = self.sub_tick;
        self.sub_tick += 1;
        ScheduledTick {
            kind,
            pos,
            trigger: self.game_time + i64::from(delay),
            priority,
            sub_tick,
        }
    }

    /// Marks a chunk unsaved because its ticks changed. Vanilla does not (`LevelChunkTicks`
    /// never calls `markUnsaved`): a chunk saved before a neighbour schedules ticks into it
    /// keeps them only in memory, and its next save is skipped unless a block changes. Here
    /// they are saved, so no scheduled tick is lost on unload.
    pub(super) fn mark_dirty(&mut self, chunk: ChunkPos) {
        self.holders.touch(chunk, &mut self.changed);
    }

    /// `getBlockTicks().copyAreaFrom(blockTicks, area, offset)` within this world: the block
    /// ticks scheduled in the box `min..=max` again at `pos + offset`, after all others.
    pub fn copy_block_ticks(&mut self, min: BlockPos, max: BlockPos, offset: BlockPos) {
        let inside = |p: BlockPos| {
            (min.x..=max.x).contains(&p.x)
                && (min.y..=max.y).contains(&p.y)
                && (min.z..=max.z).contains(&p.z)
        };
        let mut ticks: Vec<ScheduledTick> = Vec::new();
        for cz in (min.z >> 4)..=(max.z >> 4) {
            for cx in (min.x >> 4)..=(max.x >> 4) {
                ticks.extend(
                    self.block_ticks
                        .ticks_in(ChunkPos::new(cx, cz))
                        .filter(|t| inside(t.pos)),
                );
            }
        }
        let min_sub = ticks.iter().map(|t| t.sub_tick).min().unwrap_or(0);
        let max_sub = ticks.iter().map(|t| t.sub_tick).max().unwrap_or(0);
        for tick in ticks {
            let pos = BlockPos::new(
                tick.pos.x.saturating_add(offset.x),
                tick.pos.y.saturating_add(offset.y),
                tick.pos.z.saturating_add(offset.z),
            );
            let moved = ScheduledTick {
                pos,
                sub_tick: tick
                    .sub_tick
                    .saturating_sub(min_sub)
                    .saturating_add(max_sub)
                    .saturating_add(1),
                ..tick
            };
            if self.block_ticks.schedule(moved) {
                self.mark_dirty(pos.chunk());
            }
        }
    }

    /// `getBlockTicks().clearArea(area)`: drops the block ticks inside `min..=max`.
    pub fn clear_block_ticks(&mut self, min: BlockPos, max: BlockPos) {
        for chunk in self.block_ticks.clear_area(min, max) {
            self.mark_dirty(chunk);
        }
    }

    /// `scheduleTick(pos, block, delay, priority)`; `block` is a block id. Ignored outside live
    /// chunks or if the block already has a tick there. The sub-tick counter advances either
    /// way, as in Vanilla.
    pub fn schedule_block_tick(
        &mut self,
        pos: BlockPos,
        block: u16,
        delay: i32,
        priority: TickPriority,
    ) {
        let tick = self.new_tick(pos, block, delay, priority);
        if self.block_ticks.schedule(tick) {
            self.mark_dirty(pos.chunk());
        }
    }

    /// `scheduleTick(pos, fluid, delay, priority)`; `fluid` is a fluid id.
    pub fn schedule_fluid_tick(
        &mut self,
        pos: BlockPos,
        fluid: u16,
        delay: i32,
        priority: TickPriority,
    ) {
        let tick = self.new_tick(pos, fluid, delay, priority);
        if self.fluid_ticks.schedule(tick) {
            self.mark_dirty(pos.chunk());
        }
    }

    /// `getBlockTicks().hasScheduledTick(pos, block)`.
    pub fn has_block_tick(&self, pos: BlockPos, block: u16) -> bool {
        self.block_ticks.has_scheduled(pos, block)
    }

    /// `getFluidTicks().hasScheduledTick(pos, fluid)`.
    pub fn has_fluid_tick(&self, pos: BlockPos, fluid: u16) -> bool {
        self.fluid_ticks.has_scheduled(pos, fluid)
    }

    /// The scheduled block ticks (read only).
    pub fn block_ticks(&self) -> &LevelTicks {
        &self.block_ticks
    }

    /// The scheduled fluid ticks (read only).
    pub fn fluid_ticks(&self) -> &LevelTicks {
        &self.fluid_ticks
    }

    /// `getBlockTicks().willTickThisTick(pos, block)`.
    pub fn block_tick_runs_this_tick(&mut self, pos: BlockPos, block: u16) -> bool {
        self.block_ticks.will_tick_this_tick(pos, block)
    }

    /// Collects the block ticks due now (at most `max`) in Vanilla's order; run them with
    /// [`Self::next_block_tick`].
    pub fn collect_block_ticks(&mut self, max: usize) {
        let mut drained = Vec::new();
        let (holders, simulation) = (&self.holders, &self.simulation);
        let ticking = |pos: ChunkPos| tick_check(holders, simulation, pos);
        self.block_ticks
            .collect(self.game_time, max, ticking, |pos| drained.push(pos));
        for pos in drained {
            self.mark_dirty(pos);
        }
    }

    /// Collects the fluid ticks due now, like [`Self::collect_block_ticks`].
    pub fn collect_fluid_ticks(&mut self, max: usize) {
        let mut drained = Vec::new();
        let (holders, simulation) = (&self.holders, &self.simulation);
        let ticking = |pos: ChunkPos| tick_check(holders, simulation, pos);
        self.fluid_ticks
            .collect(self.game_time, max, ticking, |pos| drained.push(pos));
        for pos in drained {
            self.mark_dirty(pos);
        }
    }

    /// The next collected block tick: position and block id.
    pub fn next_block_tick(&mut self) -> Option<(BlockPos, u16)> {
        self.block_ticks.next_to_run()
    }

    /// The next collected fluid tick: position and fluid id.
    pub fn next_fluid_tick(&mut self) -> Option<(BlockPos, u16)> {
        self.fluid_ticks.next_to_run()
    }

    /// Scheduled block and fluid ticks of the live chunks.
    pub fn scheduled_ticks(&self) -> (usize, usize) {
        (self.block_ticks.count(), self.fluid_ticks.count())
    }
}
