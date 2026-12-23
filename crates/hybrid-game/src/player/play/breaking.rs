//! Block breaking: dig progress, abort and destroying blocks.

use super::super::sink::PacketSink;
use super::{
    Digging, FAST_BREAK_GRACE_TICKS, LevelRandom, LevelReader, PlayContext,
    block_action_restricted, block_update, crack_state, destroy_progress, dig_events,
    drop_resources, events_ids, is_double_plant, is_game_master_block, item_use, wear,
};
use crate::block::place;
use crate::item;
use crate::level::update;
use crate::player::world::events;
use crate::stats::{Stat, StatType};
use dig_events::spawn_protection_message;
use hybrid_base::BlockPos;
use hybrid_base::jcast;
use hybrid_data::block::{BlockKind, BlockState, flags as block_flags};
use hybrid_protocol::packets::play::serverbound::{DigAction, Hand};
use wear::break_event_stack;
use wear::equipment_broken;
use wear::item_break_event;
use wear::item_damage_event;

impl Digging {
    /// `ackBlockChangesUpTo`.
    pub(super) fn ack(&mut self, sequence: i32) {
        self.ack_up_to = self.ack_up_to.max(sequence);
    }

    /// Whether [`Self::tick`] has more to do than [`Self::tick_counters`]: a dig or a delayed
    /// break runs, or a menu waits for its loot.
    pub fn is_digging(&self) -> bool {
        self.is_destroying || self.has_delayed_destroy || self.waiting_menu.is_some()
    }

    /// Whether [`Self::tick`] may break a block (a delayed destroy; a running dig only shows
    /// its progress).
    pub fn may_break(&self) -> bool {
        self.has_delayed_destroy
    }

    /// The counters of [`Self::tick`], all it does while [`Self::is_digging`] is false.
    pub fn tick_counters(&mut self) {
        self.game_ticks = self.game_ticks.wrapping_add(1);
        // `dropSpamThrottler.tick()`: one less per tick.
        self.drop_spam = self.drop_spam.saturating_sub(1).max(0);
        self.warnings.flush();
    }

    /// `ServerPlayerGameMode.tick`.
    pub fn tick(&mut self, ctx: &mut PlayContext<'_>, sink: &dyn PacketSink) {
        self.tick_counters();
        if let Some(waiting) = self.waiting_menu.take() {
            self.open_waiting(ctx, waiting, sink);
        }
        if self.has_delayed_destroy {
            let pos = self.delayed_destroy_pos;
            let state = ctx.level.block(pos);
            if state.is_air() {
                self.has_delayed_destroy = false;
                self.dig_gone(pos);
            } else {
                // The ticks since the dig started.
                let ticks = self.game_ticks.wrapping_sub(self.delayed_tick_start);
                let progress = self.increment_progress(ctx, state, pos, ticks);
                let refused = if progress >= 1.0 {
                    self.delayed_break_check
                        && (!ctx.actor.within_block_range(pos, 1.0)
                            || !ctx.level.within_border(pos)
                            || (ctx.spawn_protected)(pos))
                } else {
                    // Too fast: the client took the block as broken, it gets it back.
                    self.fast_break_check && self.game_ticks.wrapping_sub(self.delayed_deadline) > 0
                };
                if progress >= 1.0 && !refused {
                    self.has_delayed_destroy = false;
                    ctx.destroy_block(pos, Some(sink));
                    self.dig_gone(pos);
                } else if refused {
                    self.has_delayed_destroy = false;
                    ctx.level.destroy_progress(ctx.actor.network_id, pos, -1);
                    self.last_sent_state = -1;
                    block_update(sink, ctx.level, pos);
                }
            }
        } else if self.is_destroying
            && let Some(pos) = self.destroy_pos
        {
            let state = ctx.level.block(pos);
            if state.is_air() {
                ctx.level.destroy_progress(ctx.actor.network_id, pos, -1);
                self.last_sent_state = -1;
                self.is_destroying = false;
                self.dig_gone(pos);
            } else {
                let ticks = self.game_ticks.wrapping_sub(self.destroy_progress_start);
                let event = if ticks % 4 == 0 {
                    events::PARTICLES_AND_SOUND_BLOCK_DESTROY_PROGRESS
                } else {
                    events::PARTICLES_BLOCK_DESTROY_PROGRESS
                };
                let progress = self.increment_progress(ctx, state, pos, ticks);
                // Vanilla sends the dig particles and sound only up to the full progress: a
                // client that has not finished yet sees and hears nothing more.
                if (0.0..=1.0).contains(&progress) {
                    ctx.level
                        .level_event(None, event, pos, i32::from(self.destroy_direction));
                }
            }
        }
    }

    fn increment_progress(
        &mut self,
        ctx: &mut PlayContext<'_>,
        state: BlockState,
        pos: BlockPos,
        ticks: i32,
    ) -> f32 {
        #[allow(clippy::as_conversions, reason = "Java's primitive cast")]
        let factor = jcast::i2f(ticks.saturating_add(1));
        let progress = destroy_progress(ctx, state) * factor;
        let crack = crack_state(progress);
        if crack != self.last_sent_state {
            dig_events::progress(ctx, pos, progress);
            ctx.level.destroy_progress(ctx.actor.network_id, pos, crack);
            self.last_sent_state = crack;
        }
        progress
    }

    /// `handlePlayerAction` for the digging actions, then `ackBlockChangesUpTo`.
    pub fn handle_action(
        &mut self,
        ctx: &mut PlayContext<'_>,
        action: DigAction,
        pos: BlockPos,
        direction: u8,
        sequence: i32,
        sink: &dyn PacketSink,
    ) {
        self.handle_block_break_action(ctx, action, pos, direction, sink);
        self.ack(sequence.max(0));
    }

    fn handle_block_break_action(
        &mut self,
        ctx: &mut PlayContext<'_>,
        action: DigAction,
        pos: BlockPos,
        direction: u8,
        sink: &dyn PacketSink,
    ) {
        if !ctx.actor.within_block_range(pos, 1.0) {
            if self.is_destroying && action == DigAction::AbortDestroyBlock {
                self.abort(ctx, pos);
            }
            return;
        }
        if pos.y > ctx.level.max_y() {
            block_update(sink, ctx.level, pos);
            return;
        }
        match action {
            DigAction::StartDestroyBlock => {
                if (ctx.spawn_protected)(pos) {
                    spawn_protection_message(sink, pos);
                    return;
                }
                if !ctx.level.within_border(pos) {
                    block_update(sink, ctx.level, pos);
                    return;
                }
                if !ctx.level.is_loaded(pos) {
                    block_update(sink, ctx.level, pos);
                    return;
                }
                // Bukkit's `PlayerInteractEvent` `LEFT_CLICK_BLOCK`: a cancelled hit leaves
                // the block as it is and corrects the client.
                if ctx.hooks.wants(crate::hooks::EventKind::PlayerInteract)
                    && !ctx.interact_event(
                        crate::hooks::codes::interact::LEFT_CLICK_BLOCK,
                        Hand::MainHand,
                        Some((pos, u32::from(direction % 6), ctx.level.block(pos), None)),
                    )
                {
                    block_update(sink, ctx.level, pos);
                    return;
                }
                if ctx.actor.creative() {
                    Self::destroy_and_ack(ctx, pos, sink);
                    return;
                }
                if block_action_restricted(ctx, pos) {
                    block_update(sink, ctx.level, pos);
                    return;
                }
                self.destroy_progress_start = self.game_ticks;
                let state = ctx.level.block(pos);
                let mut progress = 1.0;
                if !state.is_air() {
                    self.hit_block = Some((pos, state));
                    if let Some(player) = ctx.actor.entity
                        && let Some(level) = ctx.level.level_mut()
                    {
                        level.attack_block(pos, player);
                    }
                    progress = destroy_progress(ctx, state);
                    let Some(p) = dig_events::damage(ctx, pos, direction, progress) else {
                        block_update(sink, ctx.level, pos);
                        return;
                    };
                    progress = p;
                }
                if !state.is_air() && progress >= 1.0 {
                    Self::destroy_and_ack(ctx, pos, sink);
                } else {
                    // Its loot drops when it breaks, which waits for no search.
                    if let Some(level) = ctx.level.level_mut() {
                        crate::block::chest_loot::ready(level, pos, None);
                    }
                    if self.is_destroying
                        && let Some(old) = self.destroy_pos
                    {
                        block_update(sink, ctx.level, old);
                    }
                    self.is_destroying = true;
                    self.destroy_pos = Some(pos);
                    self.destroy_direction = direction % 6;
                    let crack = crack_state(progress);
                    ctx.level.destroy_progress(ctx.actor.network_id, pos, crack);
                    self.last_sent_state = crack;
                }
            }
            DigAction::ChangeDestroyDirection => self.destroy_direction = direction % 6,
            DigAction::StopDestroyBlock => {
                // Fast-break check: only the dig of the last start can be finished. It need not
                // be running: after an abort the client goes on digging its last target without
                // a new start (`sameDestroyTarget` ignores the abort), so its time counts from
                // that start, like Vanilla's.
                if self.fast_break_check && Some(pos) != self.destroy_pos {
                    block_update(sink, ctx.level, pos);
                    return;
                }
                if Some(pos) == self.destroy_pos {
                    let ticks = self.game_ticks.wrapping_sub(self.destroy_progress_start);
                    let state = ctx.level.block(pos);
                    if !state.is_air() {
                        #[allow(clippy::as_conversions, reason = "Java's primitive cast")]
                        let factor = jcast::i2f(ticks.saturating_add(1));
                        let progress = destroy_progress(ctx, state) * factor;
                        // Vanilla accepts 70 % to allow for latency (fast-break check).
                        if progress >= 0.7 {
                            self.is_destroying = false;
                            ctx.level.destroy_progress(ctx.actor.network_id, pos, -1);
                            Self::destroy_and_ack(ctx, pos, sink);
                            self.dig_gone(pos);
                            return;
                        }
                        if !self.has_delayed_destroy {
                            self.is_destroying = false;
                            self.has_delayed_destroy = true;
                            self.delayed_destroy_pos = pos;
                            self.delayed_tick_start = self.destroy_progress_start;
                            // Latency allowance: as long again as the dig took, plus a second.
                            self.delayed_deadline = self
                                .game_ticks
                                .wrapping_add(ticks.max(0))
                                .wrapping_add(FAST_BREAK_GRACE_TICKS);
                        } else if self.fast_break_check {
                            self.is_destroying = false;
                            ctx.level.destroy_progress(ctx.actor.network_id, pos, -1);
                            block_update(sink, ctx.level, pos);
                        }
                    }
                }
            }
            DigAction::AbortDestroyBlock => self.abort(ctx, pos),
            _ => {}
        }
    }

    /// Fast-break check: the block of the last start is gone, so its dig time counts from now.
    /// A block that appears there later needs its whole dig time again, also when the client
    /// goes on digging it without a new start.
    fn dig_gone(&mut self, pos: BlockPos) {
        if self.fast_break_check && !self.is_destroying && self.destroy_pos == Some(pos) {
            self.destroy_progress_start = self.game_ticks;
        }
    }

    fn abort(&mut self, ctx: &mut PlayContext<'_>, pos: BlockPos) {
        if self.is_destroying {
            dig_events::abort(ctx, self.destroy_pos.unwrap_or(pos));
        }
        self.is_destroying = false;
        if let Some(old) = self.destroy_pos
            && old != pos
        {
            ctx.level.destroy_progress(ctx.actor.network_id, old, -1);
        }
        ctx.level.destroy_progress(ctx.actor.network_id, pos, -1);
    }

    fn destroy_and_ack(ctx: &mut PlayContext<'_>, pos: BlockPos, sink: &dyn PacketSink) {
        if !ctx.destroy_block(pos, Some(sink)) {
            block_update(sink, ctx.level, pos);
        }
    }

    /// `ItemStack.mineBlock`: tools count as used and lose durability.
    fn mine_block(ctx: &mut PlayContext<'_>, state: BlockState) {
        let tool = ctx.inventory.selected_item();
        if !ctx.data.tools.is_tool(tool) {
            return;
        }
        let used = tool.item;
        // `ItemStack.mineBlock`: the tool's durability first, then the statistic.
        Self::hurt_tool(ctx, state);
        ctx.award_stat(Stat::of(StatType::Used, used), 1);
    }

    /// `Item.mineBlock`: a tool loses `damage_per_block` durability (not on instant blocks).
    fn hurt_tool(ctx: &mut PlayContext<'_>, state: BlockState) {
        let damage = {
            let tool = ctx.inventory.selected_item();
            // `ShearsItem.mineBlock` skips only `#fire`, `Item.mineBlock` instant blocks.
            let shears = item::item_id(tool) == hybrid_data::item::ids::SHEARS;
            if (shears && crate::block::is_fire(Some(ctx.data), state))
                || (!shears && state.misc().destroy_speed == 0.0)
            {
                return;
            }
            ctx.data.tools.damage_per_block(tool)
        };
        let infinite = ctx.actor.creative();
        let amount = crate::durability::change(
            Some(ctx.data),
            ctx.inventory.selected_item(),
            i32::try_from(damage).unwrap_or(i32::MAX),
            infinite,
            &mut LevelRandom(&mut *ctx.level),
        );
        let tool = ctx.inventory.selected_item().clone();
        let amount = item_damage_event(
            ctx,
            &tool,
            amount,
            i32::try_from(damage).unwrap_or(i32::MAX),
            infinite,
        );
        let Some(tool) = ctx.inventory.selected_item_mut() else {
            return;
        };
        if amount == 0 {
            return;
        }
        let new_damage = item::damage(tool).saturating_add(amount);
        let before = break_event_stack(ctx.hooks, tool);
        let broke = crate::advancements::view::apply_damage(
            ctx.advancements.as_deref_mut(),
            ctx.stats.as_mut().map(|s| &mut **s.get_mut()),
            tool,
            new_damage,
        );
        if broke {
            item_break_event(ctx, before);
            equipment_broken(ctx, Hand::MainHand);
        }
    }
}

impl PlayContext<'_> {
    /// `ServerPlayerGameMode.destroyBlock`. Packet digs also supply the sink for debug sticks.
    pub fn destroy_block(&mut self, pos: BlockPos, sink: Option<&dyn PacketSink>) -> bool {
        PlayLoan {
            ctx: self,
            active: Vec::new(),
            motion: None,
        }
        .destroy_block(pos, sink)
    }
}

pub(super) struct PlayLoan<'a, 'b> {
    pub(super) ctx: &'a mut PlayContext<'b>,
    pub(super) active: Vec<BlockPos>,
    pub(super) motion: Option<super::PacketMotion<'a>>,
}

impl crate::hooks::LentPlay for PlayLoan<'_, '_> {
    fn world(&self) -> crate::hooks::HookWorld<'_> {
        self.ctx.hook_world()
    }

    fn level_mut(&mut self) -> Option<&mut crate::level::Level> {
        self.ctx.level.level_mut()
    }

    fn inventory_mut(&mut self) -> &mut crate::inventory::PlayerInventory {
        self.ctx.inventory
    }

    fn level_and_inventory(
        &mut self,
    ) -> Option<(
        &mut crate::level::Level,
        &mut crate::inventory::PlayerInventory,
    )> {
        Some((self.ctx.level.level_mut()?, self.ctx.inventory))
    }

    fn survival_mut(&mut self) -> Option<&mut crate::survival::Survival> {
        self.ctx.survival.as_deref_mut()
    }

    fn add_effect(&mut self, new: crate::effect::EffectInstance) -> Option<bool> {
        let ctx = &mut *self.ctx;
        let (hooks, id) = (ctx.hooks, ctx.actor.entity?);
        let level = ctx.level.level_mut()?;
        if crate::player::acting::wanted(level, hooks)
            && ctx.survival.is_some()
            && ctx.connection.is_some()
        {
            return ctx.lend_level(|level| {
                let level = level.level_mut()?;
                Some(crate::player::acting::add_effect(level, id, new))
            });
        }
        let survival = ctx.survival.as_deref_mut()?;
        Some(crate::effect::add_lent(&level.entities, id, survival, new))
    }

    fn with_survival(
        &mut self,
        f: &mut dyn FnMut(&crate::state::Entities, &mut crate::survival::Survival),
    ) -> bool {
        let (Some(level), Some(survival)) =
            (self.ctx.level.level(), self.ctx.survival.as_deref_mut())
        else {
            return false;
        };
        f(&level.entities, survival);
        true
    }

    fn teleport(&mut self, to: crate::hooks::Place) -> bool {
        let ctx = &mut *self.ctx;
        let (Some(motion), Some(id)) = (&mut self.motion, ctx.actor.entity) else {
            return false;
        };
        let Some(place) = crate::player::teleport_event(
            Some(ctx.hooks),
            ctx.hook_world(),
            id,
            crate::hooks::codes::teleport_cause::PLUGIN,
            to,
        ) else {
            return false;
        };
        let Some((pos, yaw, pitch)) = crate::player::movement::checked_place(&place) else {
            return false;
        };
        if place.world.is_some()
            || !ctx
                .level
                .is_loaded(BlockPos::containing(pos.x, pos.y, pos.z))
        {
            return false;
        }
        let Some(mut entity) = ctx
            .level
            .level_mut()
            .and_then(|l| l.entities.store.get_mut(id))
        else {
            return false;
        };
        let body = &mut *motion.body;
        motion.movement.teleport(body, pos, yaw, pitch, motion.sink);
        motion.movement.reset_position(body.pos);
        motion.movement.floating.reset_ticks();
        if let Some(connection) = &mut ctx.connection {
            connection.teleport = motion.movement.pending_teleport().map(|(id, _)| id);
        }
        if let Some(survival) = &mut ctx.survival {
            survival.teleported();
        }
        ctx.actor.pos = body.pos;
        ctx.actor.y_rot = body.y_rot;
        ctx.actor.x_rot = body.x_rot;
        body.on_ground = !body.fall_flying;
        ctx.actor.on_ground = body.on_ground;
        entity.set_pos(body.pos);
        entity.set_rot(hybrid_world::entity::Rotation {
            y_rot: body.y_rot,
            x_rot: body.x_rot,
            y_head_rot: body.y_rot,
        });
        entity.set_old_pos();
        entity.set_velocity(body.velocity);
        entity.set_flags(hybrid_world::entity::EntityFlags::ON_GROUND, body.on_ground);
        true
    }

    fn set_flight(&mut self, mayfly: bool, flying: bool) -> bool {
        let ctx = &mut *self.ctx;
        let (Some(survival), Some(connection)) =
            (ctx.survival.as_deref_mut(), ctx.connection.as_mut())
        else {
            return false;
        };
        survival.abilities.mayfly = mayfly;
        survival.flying = flying;
        connection.flying = flying;
        ctx.actor.abilities = survival.abilities;
        true
    }

    /// Only for the events of a packet's own handler, which hands the mode on to the player.
    fn sets_game_mode(&self) -> bool {
        let ctx = &*self.ctx;
        self.motion.is_some()
            && ctx.entity_in_level().is_some()
            && ctx.survival.is_some()
            && ctx.connection.is_some()
    }

    fn set_game_mode(
        &mut self,
        mode: hybrid_config::GameMode,
        sink: &dyn PacketSink,
        broadcast: &mut dyn FnMut(),
    ) -> bool {
        if !self.sets_game_mode() {
            return false;
        }
        let ctx = &mut *self.ctx;
        let near_ground = mode != hybrid_config::GameMode::Spectator
            && ctx
                .entity_in_level()
                .is_some_and(|(level, id)| crate::player::in_range_of_ground(level, id));
        let (Some(survival), Some(connection)) =
            (ctx.survival.as_deref_mut(), ctx.connection.as_mut())
        else {
            return false;
        };
        survival.flying = connection.flying;
        crate::player::change_game_mode(survival, sink, mode, near_ground, broadcast);
        connection.flying = survival.flying;
        ctx.actor.game_mode = mode;
        ctx.actor.abilities = survival.abilities;
        true
    }

    fn known_recipes(&self, out: &mut dyn FnMut(&str)) {
        if let Some(book) = &self.ctx.recipe_book {
            book.known().for_each(out);
        }
    }

    fn discover(&mut self, key: &str, unlock: bool) -> Option<bool> {
        let sink = self.motion.as_ref()?.sink;
        let ctx = &mut *self.ctx;
        let found = if unlock && ctx.hooks.wants(crate::hooks::EventKind::RecipeDiscover) {
            let known = ctx.recipe_book.as_deref()?;
            let (hooks, uuid) = (ctx.hooks, ctx.actor.uuid);
            Some(crate::player::recipe_discoveries(
                hooks,
                ctx.hook_world(),
                uuid,
                known,
                ctx.data,
                &[key],
            ))
        } else {
            None
        };
        let book = ctx.recipe_book.as_deref_mut()?;
        let advancements = ctx.advancements.as_deref_mut()?;
        let changed = if unlock {
            crate::player::unlock_recipes(
                book,
                advancements,
                sink,
                ctx.data,
                found.as_ref(),
                &[key],
            )
        } else {
            crate::player::lock_recipes(book, sink, ctx.data, &[key])
        };
        Some(changed > 0)
    }

    fn break_block(&mut self, player: u128, pos: BlockPos) -> Option<bool> {
        if player == self.ctx.actor.uuid {
            return Some(self.destroy_block(pos, None));
        }
        self.destroy_as(player, pos)
    }
}

/// How often breaks of one block nest in each other's events: a listener that breaks its own
/// block again without a guard ends here (on Paper with a stack overflow).
const NESTED_BREAKS: usize = 8;

impl PlayLoan<'_, '_> {
    /// Breaks the block as another player, whose data leaves the level for it as the acting
    /// player's does for its packets.
    fn destroy_as(&mut self, player: u128, pos: BlockPos) -> Option<bool> {
        let ctx = &mut *self.ctx;
        let me = ctx.actor.entity?;
        let entities = &mut ctx.level.level_mut()?.entities;
        let id = entities.player_by_uuid(player)?;
        let mut taken = entities.take_player(id)?;
        let data = &mut taken.data;
        let actor = entities.store.get(id).map(|entity| {
            crate::player::player_actor(
                Some(ctx.data),
                &entity,
                data.game_mode,
                &data.survival,
                &data.inventory,
                0,
            )
        });
        let broken = actor.map(|actor| {
            ctx.level.act_as(id);
            let connection =
                crate::hooks::LentConnection::new(&data.connection, data.survival.flying);
            let mut other = PlayContext {
                level: &mut *ctx.level,
                inventory: &mut data.inventory,
                survival: Some(&mut data.survival),
                recipe_book: Some(&mut data.recipe_book),
                actor,
                data: ctx.data,
                spawn_protected: ctx.spawn_protected,
                drops: &mut Vec::new(),
                swings: &mut Vec::new(),
                hooks: ctx.hooks,
                stats: Some(std::cell::RefCell::new(&mut data.stats)),
                advancements: Some(&mut data.advancements),
                connection: Some(connection),
                moved: Vec::new(),
            };
            let mut loan = PlayLoan {
                ctx: &mut other,
                active: std::mem::take(&mut self.active),
                motion: None,
            };
            let broken = loan.destroy_block(pos, None);
            self.active = loan.active;
            ctx.level.act_as(me);
            ctx.level.actor_moved(ctx.actor.pos);
            broken
        });
        if let Some(level) = ctx.level.level_mut() {
            level.entities.return_player(taken);
        }
        broken
    }

    fn destroy_block(&mut self, pos: BlockPos, sink: Option<&dyn PacketSink>) -> bool {
        use crate::hooks::{Event, EventKind};
        let ctx = &mut *self.ctx;
        if self.active.iter().filter(|p| **p == pos).count() >= NESTED_BREAKS
            || !ctx.level.is_loaded(pos)
            || block_action_restricted(ctx, pos)
        {
            return false;
        }
        let state = ctx.level.block(pos);
        if state.is_air() {
            return false;
        }
        let tool = ctx.inventory.selected_item();
        let debug = item::item_id(tool) == hybrid_data::item::ids::DEBUG_STICK;
        let denied =
            debug || (ctx.actor.creative() && !ctx.data.tools.can_destroy_in_creative(tool));
        let hooks = ctx.hooks;
        let mut xp = None;
        let mut items = true;
        if hooks.wants(EventKind::BlockBreak) {
            let correct = !state.has(block_flags::REQUIRES_CORRECT_TOOL)
                || ctx.data.tools.is_correct_for_drops(tool, state);
            let default = if denied || ctx.actor.creative() || !correct {
                0
            } else {
                ctx.level.level_mut().map_or(0, |l| {
                    crate::block::break_hooks::break_experience(l, state, tool)
                })
            };
            let mut event = Event {
                player: ctx.actor.uuid,
                pos,
                state: Some(state),
                cancelled: denied,
                flags: 1,
                value: i64::from(default),
                ..Event::new(EventKind::BlockBreak)
            };
            self.active.push(pos);
            hooks.event_play(self, &mut event);
            self.active.pop();
            if event.cancelled {
                return false;
            }
            xp = Some(crate::hooks::experience_value(event.value));
            items = event.flags != 0;
        } else if denied {
            if debug && let Some(sink) = sink {
                item_use::debug_stick(ctx, pos, false, Hand::MainHand, sink);
            }
            return false;
        }
        let ctx = &mut *self.ctx;
        let state = ctx.level.block(pos);
        if state.is_air()
            || !ctx.level.is_loaded(pos)
            || block_action_restricted(ctx, pos)
            || (is_game_master_block(state)
                && !(ctx.actor.creative() && ctx.actor.permission_level >= 2))
        {
            return false;
        }
        remove_block(ctx, pos, state, items, xp)
    }
}

fn remove_block(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    state: BlockState,
    items: bool,
    xp: Option<i32>,
) -> bool {
    use crate::hooks::EventKind;
    let tool = ctx.inventory.selected_item().clone();
    let notify = items && ctx.hooks.wants(EventKind::BlockDrop);
    let mut drops = crate::block::drops::BreakDrops::new(notify, !items);
    drops.snapshot = if notify {
        ctx.level
            .level()
            .and_then(|l| l.block_entity_nbt(pos))
            .map(|c| hybrid_nbt::snbt::to_string(&hybrid_nbt::Tag::Compound(c)))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let original = state;
    let state = player_will_destroy(ctx, pos, state, &tool);
    let double = is_double_plant(state);
    let creative = ctx.actor.creative();
    if double && !creative {
        drop_resources(ctx, state, pos, &tool, None, None, &mut drops);
    }
    will_destroy_effects(ctx, pos, state, &tool);
    let entity = ctx
        .level
        .level_mut()
        .and_then(|l| l.block_entity(pos).cloned());
    let kept = ctx
        .level
        .level_mut()
        .and_then(|l| l.block_entities.kept_components(pos).cloned());
    if creative
        && let Some(entity) = &entity
        && let Some(level) = ctx.level.level_mut()
    {
        crate::block::container::creative_shulker_drop(&mut drops, level, pos, state, entity);
        if crate::block::beehive::is_beehive(state.block()) {
            crate::block::beehive::creative_drop(&mut drops, level, pos, state);
        }
    }
    let player = ctx.actor.entity;
    let replacement = state.fluid_state().block_state();
    let changed = ctx.lend_level(|level| {
        level.game_event(events_ids().block_destroy, pos, player, Some(state));
        match level.level_mut() {
            Some(level) => level.remove_for_player(pos, replacement, &mut drops),
            None => level.set_block(pos, replacement, update::ALL),
        }
    });
    if !changed {
        if let Some(level) = ctx.level.level_mut() {
            drops.release(level);
        }
        return false;
    }
    if state.block() == hybrid_data::block::ids::MOVING_PISTON
        && let Some(level) = ctx.level.level_mut()
    {
        crate::block::piston::moving_destroyed(level, pos, state);
    }
    let correct = !state.has(block_flags::REQUIRES_CORRECT_TOOL)
        || ctx.data.tools.is_correct_for_drops(&tool, state);
    if !creative {
        Digging::mine_block(ctx, state);
    }
    let harvest = !creative && correct;
    if harvest {
        ctx.award_stat(Stat::of(StatType::Mined, state.block().0), 1);
        ctx.exhaust(
            crate::gameplay_events::exhaustion_reason::BLOCK_MINED,
            0.005,
        );
        if !double {
            drop_resources(
                ctx,
                state,
                pos,
                &tool,
                entity.as_ref(),
                kept.as_ref(),
                &mut drops,
            );
        }
    }
    finish_drops(ctx, pos, original, &tool, harvest, xp, drops);
    if harvest {
        player_destroy_blocks(ctx, pos, state, &tool, entity.as_ref());
    }
    true
}

fn finish_drops(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    state: BlockState,
    tool: &item::ItemStack,
    harvest: bool,
    xp: Option<i32>,
    mut drops: crate::block::drops::BreakDrops,
) {
    use crate::hooks::{Event, EventKind};
    let mut xp = xp.unwrap_or_else(|| {
        if harvest {
            ctx.level.level_mut().map_or(0, |l| {
                crate::block::break_hooks::break_experience(l, state, tool)
            })
        } else {
            0
        }
    });
    if drops.capturing() && !drops.suppressed {
        let mut event = match ctx.level.level() {
            Some(level) => drops.event(level, ctx.actor.uuid, pos, state, xp),
            None => Event {
                player: ctx.actor.uuid,
                pos,
                state: Some(state),
                item: crate::hooks::items_snbt(drops.stacks.iter()),
                value: i64::from(xp),
                ..Event::new(EventKind::BlockDrop)
            },
        };
        ctx.lend_event(&mut event);
        xp = if event.cancelled {
            0
        } else {
            crate::hooks::experience_value(event.value)
        };
        if let Some(level) = ctx.level.level_mut() {
            drops.finish(level, pos, &event);
        } else if !event.cancelled {
            for stack in crate::hooks::drops_out(&event).unwrap_or(drops.stacks) {
                super::drops::pop_resource(ctx.level, pos, stack);
            }
        }
    }
    if let Some(level) = ctx.level.level_mut() {
        let cause = crate::output::orb_cause(
            crate::hooks::codes::xp_orb_reason::BLOCK_BREAK,
            0,
            ctx.actor.uuid,
        );
        level.with_orb_cause(cause, |level| {
            if harvest {
                crate::block::break_hooks::spawn_after_break(level, state, pos, tool, false);
            }
            if xp > 0 {
                crate::block::break_hooks::pop_experience(level, pos, xp);
            }
        });
    }
}

/// The `playerWillDestroy` hooks of the blocks that act before the break: creaking hearts,
/// tripwires, TNT and piston heads, decorated pots (the state they leave) and piglin guarding.
fn player_will_destroy(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    state: BlockState,
    tool: &item::ItemStack,
) -> BlockState {
    // `CreakingHeartBlock.playerWillDestroy`: the creaking dies by the player's attack.
    if state.block() == hybrid_data::block::ids::CREAKING_HEART
        && let Some(player) = ctx.actor.entity
        && let Some(level) = ctx.level.level_mut()
    {
        let prevents = ctx.actor.creative();
        crate::block::creaking_heart::player_will_destroy(level, pos, state, player, prevents);
    }
    // `TripWireBlock.playerWillDestroy`: shears in the main hand disarm the string first.
    if state.block() == hybrid_data::block::ids::TRIPWIRE
        && let Some(level) = ctx.level.level_mut()
    {
        let shears = !tool.is_empty() && tool.item == hybrid_data::item::ids::SHEARS.0;
        crate::block::tripwire::wire_player_will_destroy(
            level,
            pos,
            state,
            shears,
            ctx.actor.entity,
        );
    }
    // `TntBlock` / `PistonHeadBlock.playerWillDestroy`: unstable TNT primes, a creative
    // player's piston head takes the base along.
    if let Some(level) = ctx.level.level_mut() {
        crate::block::break_hooks::player_will_destroy(level, state, pos, ctx.actor.creative());
    }
    // `DecoratedPotBlock.playerWillDestroy`: a tool that breaks pots cracks it (unless
    // enchanted against it); the cracked pot then breaks into its sherds.
    let state = if state.block() == hybrid_data::block::ids::DECORATED_POT
        && ctx
            .data
            .tags
            .item(tool.item, hybrid_data::tags::item::BREAKS_DECORATED_POTS)
        && !crate::block::break_hooks::has_enchantment_tag(
            Some(ctx.data),
            tool,
            hybrid_data::tags::enchantment::PREVENTS_DECORATED_POT_SHATTERING.name(),
        ) {
        let cracked = state.set(hybrid_data::block::property::CRACKED, true);
        ctx.level.set_block(
            pos,
            cracked,
            update::INVISIBLE | update::SKIP_BLOCK_ENTITY_SIDEEFFECTS,
        );
        cracked
    } else {
        state
    };
    // `Block.playerWillDestroy`: breaking a block guarded by piglins angers them.
    if crate::block::place::tags::GUARDED_BY_PIGLINS.has(Some(ctx.data), state)
        && let Some(player) = ctx.actor.entity
        && let Some(level) = ctx.level.level_mut()
    {
        level.output().piglin_anger.push((player, false));
    }
    state
}

/// `playerWillDestroy`: the break particles, the other half of double blocks and the shulker
/// box loot.
fn will_destroy_effects(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    state: BlockState,
    tool: &item::ItemStack,
) {
    // `playerWillDestroy`: break particles and sound for everyone else, and the other half
    // of double blocks.
    ctx.level.level_event(
        Some(ctx.actor.network_id),
        events::PARTICLES_DESTROY_BLOCK,
        pos,
        i32::from(state.0),
    );
    // `DoorBlock.playerWillDestroy`: also without the correct tool for drops the lower
    // half goes without dropping (`preventDropFromBottomPart`).
    let door = matches!(
        state.block().info().kind,
        BlockKind::DoorBlock | BlockKind::WeatheringCopperDoorBlock
    );
    let prevents = ctx.actor.creative()
        || door
            && state.has(block_flags::REQUIRES_CORRECT_TOOL)
            && !ctx.data.tools.is_correct_for_drops(tool, state);
    let mut extra = Vec::new();
    place::destroy_extra(state, pos, &LevelReader(&*ctx.level), prevents, &mut extra);
    for (p, s) in extra {
        let old = ctx.level.block(p);
        if ctx
            .level
            .set_block(p, s, update::ALL | update::SUPPRESS_DROPS)
        {
            ctx.level.level_event(
                Some(ctx.actor.network_id),
                events::PARTICLES_DESTROY_BLOCK,
                p,
                i32::from(old.0),
            );
        }
    }
    // `ShulkerBoxBlock.playerWillDestroy`: the loot table is rolled for the player (in
    // creative by `isEmpty`, without the player).
    if crate::block::container::kind_of(state.block())
        == Some(crate::block::container::Kind::ShulkerBox)
        && let Some(level) = ctx.level.level_mut()
    {
        let player = if ctx.actor.creative() {
            None
        } else {
            ctx.actor.entity
        };
        crate::block::chest_loot::unpack(level, pos, player);
    }
}

/// The block specific `playerDestroy` after the drops: turtle eggs, ice and beehives.
fn player_destroy_blocks(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    state: BlockState,
    tool: &item::ItemStack,
    entity: Option<&crate::level::BlockEntity>,
) {
    // `TurtleEggBlock.playerDestroy`: one egg less (`decreaseEggs`).
    if state.block() == hybrid_data::block::ids::TURTLE_EGG
        && let Some(level) = ctx.level.level_mut()
    {
        crate::block::eggs::decrease_eggs(level, pos, state);
    }
    if let Some(level) = ctx.level.level_mut() {
        crate::block::break_hooks::ice_player_destroy(level, state, pos, tool);
    }
    if crate::block::beehive::is_beehive(state.block())
        && let Some(player) = ctx.actor.entity
        && let Some(level) = ctx.level.level_mut()
    {
        crate::block::beehive::player_destroy(level, pos, state, entity, player, tool);
    }
}
