//! Using items on blocks: block interactions, decorations, opened menus and flint and steel.

use super::super::sink::PacketSink;
use super::{
    Digging, LevelReader, PlayContext, Swing, after_item_use, any_block_use, block_effects,
    block_update, build_limit_message, can_light, dig_events, direction_wrapped, events_ids,
    hand_index, has_use_action, is_game_master_block, item_use, menu_loot_ready, open_menu,
    relative, use_ender_eye, was_block_placement_attempt, wear,
};
use crate::advancements::trigger::{Event, TriggerKind};
use crate::block::bed::PlayerBlockUse;
use crate::block::place::{self, PlaceContext};
use crate::inventory::Drop;
use crate::item::{self, ItemStack};
use crate::level::update;
use crate::player::world::SoundSource;
use crate::state::menu::container::{MenuRequest, WaitingMenu};
use crate::stats::{Stat, StatType};
use block_effects::apply_player_effects;
use dig_events::spawn_protection_message;
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_config::GameMode;
use hybrid_data::block::BlockState;
use hybrid_data::block::property::LIT;
use hybrid_data::names;
use hybrid_protocol::packets::play::serverbound::Hand;
use std::ops::ControlFlow;
use wear::hurt_and_break;

impl Digging {
    /// `handleUseItemOn`.
    pub fn use_item_on(
        &mut self,
        ctx: &mut PlayContext<'_>,
        p: &hybrid_protocol::packets::play::serverbound::UseItemOn,
        sink: &dyn PacketSink,
    ) {
        self.handle_use_item_on(ctx, p, sink, false, None);
    }

    pub(crate) fn handle_use_item_on(
        &mut self,
        ctx: &mut PlayContext<'_>,
        p: &hybrid_protocol::packets::play::serverbound::UseItemOn,
        sink: &dyn PacketSink,
        awaiting_teleport: bool,
        motion: Option<super::PacketMotion<'_>>,
    ) {
        #[cfg(feature = "test-support")]
        let awaiting_teleport = awaiting_teleport && !self.direct_block_use;
        self.ack(p.sequence.max(0));
        self.entity_item_use = false;
        self.bind_fence = None;
        self.start_using = None;
        self.plugin_denied = false;
        if let Some(level) = ctx.level.level_mut() {
            level.take_plugin_denied();
        }
        let pos = p.pos;
        let face = direction_wrapped(p.face);
        if !ctx.actor.within_block_range(pos, 1.0) {
            return;
        }
        let hit = Vec3::new(
            f64::from(pos.x) + f64::from(p.cursor_x),
            f64::from(pos.y) + f64::from(p.cursor_y),
            f64::from(pos.z) + f64::from(p.cursor_z),
        );
        let limit = 1.000_000_1;
        let center = Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        );
        if !((hit.x - center.x).abs() < limit
            && (hit.y - center.y).abs() < limit
            && (hit.z - center.z).abs() < limit)
        {
            let what = "Rejecting UseItemOnPacket: location too far away from hit block";
            self.warnings.warn(what, format_args!("{what} {pos:?}"));
            return;
        }
        let (min_y, max_y) = (ctx.level.min_y(), ctx.level.max_y());
        if pos.y > max_y {
            build_limit_message(sink, true, max_y);
        } else if pos.y < min_y {
            build_limit_message(sink, false, min_y);
        } else {
            let pending = ctx.level.level().map_or(0, |l| l.player_block_uses.len());
            if (ctx.spawn_protected)(pos) {
                spawn_protection_message(sink, pos);
            } else if !ctx.level.is_loaded(pos) {
                // Not loaded yet: nothing happens.
            } else if awaiting_teleport || !ctx.level.within_border(pos) {
                // `mayInteract` refuses: Vanilla answers with the build limit message.
                build_limit_message(sink, true, max_y);
            } else if !ctx.interact_in_packet(
                crate::hooks::codes::interact::USE_ON_BLOCK,
                p.hand,
                Some((
                    pos,
                    Direction::ALL
                        .iter()
                        .position(|&d| d == face)
                        .and_then(|i| u32::try_from(i).ok())
                        .unwrap_or(0),
                    ctx.level.block(pos),
                    Some(hybrid_base::Vec3::new(
                        f64::from(p.cursor_x),
                        f64::from(p.cursor_y),
                        f64::from(p.cursor_z),
                    )),
                )),
                motion,
            ) {
                // A plugin cancelled the use: the block updates below correct the client.
                self.plugin_denied = true;
            } else {
                let before = match p.hand {
                    Hand::MainHand => ctx.inventory.selected_item().clone(),
                    Hand::OffHand => ctx.inventory.offhand.clone(),
                };
                self.use_before = before.item;
                self.item_used = false;
                self.swing_server = false;
                let swings = self.use_item_on_block(ctx, p.hand, pos, face, hit, p.inside, sink);
                if self.item_used {
                    after_item_use(ctx, p.hand, &before, sink);
                }
                // `handleUseItemOn` after a use that did not consume the click: a block item or
                // filled bucket at the top (twice: both checks send it) or bottom of the world.
                let consumed = swings || self.item_used;
                if !consumed && was_block_placement_attempt(ctx, &before) {
                    if face == Direction::Up && pos.y >= max_y {
                        build_limit_message(sink, true, max_y);
                        build_limit_message(sink, true, max_y);
                    } else if face == Direction::Down && pos.y <= min_y {
                        build_limit_message(sink, false, min_y);
                    }
                }
                if swings {
                    // Vanilla 26.3 swings twice for a successful use (two branches of
                    // `handleUseItemOn` both call `swingAndResetAttackStrength`).
                    let swing = if self.swing_server {
                        Swing::UseServer
                    } else {
                        Swing::Use
                    };
                    ctx.swings.push((p.hand, swing));
                    ctx.swings.push((p.hand, swing));
                }
            }
            if let Some(level) = ctx.level.level_mut()
                && let Some(&(player, _, PlayerBlockUse::Bed)) =
                    level.player_block_uses.get(pending)
            {
                level.player_block_use(player, pos, PlayerBlockUse::BlockUpdates(face));
            } else {
                block_update(sink, ctx.level, pos);
                block_update(sink, ctx.level, relative(pos, face));
            }
            if std::mem::take(&mut self.plugin_denied)
                || ctx
                    .level
                    .level_mut()
                    .is_some_and(crate::level::Level::take_plugin_denied)
            {
                ctx.inventory.send_all(sink);
            }
        }
    }

    /// `ServerPlayerGameMode.useItemOn`; returns whether the hand swings for others.
    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    fn use_item_on_block(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        pos: BlockPos,
        face: Direction,
        hit: Vec3,
        inside: bool,
        sink: &dyn PacketSink,
    ) -> bool {
        let state = ctx.level.block(pos);
        if ctx.actor.game_mode == GameMode::Spectator {
            // Spectators open the menus of blocks that have one, nothing else.
            if let Some(level) = ctx.level.level_mut()
                && let Some(mut request) =
                    crate::block::container::spectator_menu_provider(level, state, pos)
            {
                request.player = ctx.actor.entity;
                open_menu(ctx, request, sink);
            }
            return false;
        }
        let has_items =
            !ctx.inventory.selected_item().is_empty() || !ctx.inventory.offhand.is_empty();
        let suppress_use = ctx.actor.sneaking && has_items;
        if !suppress_use
            && let Some(done) =
                self.use_block_first(ctx, item_use::Click { hand, pos, face }, hit, state, sink)
        {
            return done;
        }
        let stack = match hand {
            Hand::MainHand => ctx.inventory.selected_item().clone(),
            Hand::OffHand => ctx.inventory.offhand.clone(),
        };
        let stack = match self.use_vault(ctx, hand, pos, state, suppress_use, stack) {
            ControlFlow::Break(done) => return done,
            ControlFlow::Continue(stack) => stack,
        };
        if stack.is_empty() {
            return false;
        }
        // `useItemOn`: an item on cooldown is not used on the block.
        if ctx
            .survival
            .as_deref()
            .is_some_and(|s| s.cooldowns.is_on_cooldown(&stack))
        {
            return false;
        }
        let used = item::item_id(&stack);
        // `ItemStack.useOn`: adventure players use items only on blocks `can_place_on`
        // allows (map on a banner, compass on a lodestone, decorations).
        let may_build =
            ctx.actor.game_mode != GameMode::Adventure || item_use::can_place_on(ctx, &stack, pos);
        let click = item_use::Click { hand, pos, face };
        let stack = match self.use_map_or_compass(ctx, click, stack, used, may_build) {
            ControlFlow::Break(done) => return done,
            ControlFlow::Continue(stack) => stack,
        };
        let stack = match self.use_tool_item(ctx, click, stack, used) {
            ControlFlow::Break(done) => return done,
            ControlFlow::Continue(stack) => stack,
        };
        if let Some(result) = item_use::use_on(ctx, click, sink) {
            if matches!(
                result,
                item_use::Used::Success | item_use::Used::SuccessServer
            ) {
                self.swing_server = result == item_use::Used::SuccessServer;
                self.item_used = true;
                ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                    Event::ItemUsedOnBlock(pos, state, stack)
                });
                any_block_use(ctx, hand, pos, self.use_before);
                return true;
            }
            self.plugin_denied |= result == item_use::Used::Cancelled;
            return false;
        }
        if let Some(done) = self.spawn_egg_on_spawner(ctx, hand, pos, &stack, sink) {
            return done;
        }
        if let Some(placed) = self.place_decoration(ctx, hand, &stack, pos, face, hit) {
            return placed;
        }
        let used = item::item_id(&stack);
        let Some(_block) = used.block() else {
            // Spawn eggs, leads and minecarts act on entities: the world runs them next.
            self.entity_item_use = ctx.actor.game_mode != GameMode::Adventure
                || item_use::can_place_on(ctx, &stack, pos);
            return false;
        };
        // `PlaceOnWaterBlockItem.useOn` passes: lily pads and frogspawn go on water by `use`.
        if used == hybrid_data::item::ids::LILY_PAD || used == hybrid_data::item::ids::FROGSPAWN {
            return false;
        }
        if ctx.actor.game_mode == GameMode::Adventure && !item_use::can_place_on(ctx, &stack, pos) {
            return false;
        }
        let mut place_ctx = PlaceContext::new(
            pos,
            face,
            hit,
            inside,
            ctx.actor.y_rot,
            ctx.actor.x_rot,
            ctx.actor.sneaking,
            item::item_id(&stack),
            &LevelReader(&*ctx.level),
        );
        if let Some(id) = ctx.actor.entity
            && let Some(player) = ctx.level.level().and_then(|l| l.entities.store.get(id))
        {
            place_ctx.y_head_rot = player.rot().y_head_rot;
        }
        let (place_ctx, too_high) =
            place::update_placement_context_checked(&place_ctx, &LevelReader(&*ctx.level));
        let Some(place_ctx) = place_ctx else {
            if too_high {
                build_limit_message(sink, true, ctx.level.max_y());
            }
            self.consumable_fallback(ctx, hand, &stack, pos);
            return false;
        };
        let placed = self.place_block(ctx, hand, &stack, &place_ctx);
        self.open_requested(ctx, sink);
        if placed {
            // `ItemStack.useOn` of a successful item interaction.
            ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
            self.item_used = true;
            ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                Event::ItemUsedOnBlock(pos, state, stack)
            });
            any_block_use(ctx, hand, pos, self.use_before);
        } else {
            self.consumable_fallback(ctx, hand, &stack, pos);
        }
        placed
    }

    /// The block's own use of `useItemOn` (not when sneaking with items): `Some` when it
    /// decides the click.
    fn use_block_first(
        &mut self,
        ctx: &mut PlayContext<'_>,
        click: item_use::Click,
        hit: Vec3,
        state: BlockState,
        sink: &dyn PacketSink,
    ) -> Option<bool> {
        let item_use::Click { hand, pos, face: _ } = click;
        // The game master blocks: `useItemOn` tries with an empty hand, `useWithoutItem`
        // opens the edit screen for operators in creative and passes for everyone else.
        if is_game_master_block(state) {
            self.use_game_master_block(ctx, hand, pos, sink)
        } else if hand == Hand::MainHand && crate::block::shelf::is_shelf(state.block()) {
            self.use_shelf(ctx, click, hit, state)
        } else if hand == Hand::MainHand
            && ctx.actor.leads_mobs
            && crate::mob::tame::is_knot_block(Some(ctx.data), state)
            && let Some(player) = ctx.actor.entity
            && ctx
                .level
                .level_mut()
                .is_some_and(|l| crate::mob::tame::binds_player_mobs(&l.entities, player, pos))
        {
            // `FenceBlock.useWithoutItem` -> `LeadItem.bindPlayerMobs` (`SUCCESS_SERVER` when
            // a mob gets tied, else `PASS` and the item is used): the world ties the
            // player's leashed mobs to the fence next.
            self.bind_fence = Some(pos);
            ctx.trigger_at(TriggerKind::DEFAULT_BLOCK_USE, pos, |state| {
                Event::DefaultBlockUse(pos, state)
            });
            any_block_use(ctx, hand, pos, self.use_before);
            self.swing_server = true;
            Some(true)
        } else {
            // `state.useItemOn(stack, …)`, then `useWithoutItem` for the main hand when it
            // tries with an empty hand.
            self.use_block_behaviour(ctx, click, hit, state, sink)
        }
    }

    /// The game master blocks of `useItemOn`: `Some` when the edit screen opened.
    fn use_game_master_block(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        pos: BlockPos,
        sink: &dyn PacketSink,
    ) -> Option<bool> {
        let editor = crate::block::technical::Editor {
            player: ctx.actor.entity,
            uuid: ctx.actor.uuid,
            allowed: crate::block::technical::can_use_game_master_blocks(
                ctx.actor.creative(),
                ctx.actor.permission_level,
            ),
            permission_level: ctx.actor.permission_level,
            sink,
        };
        if hand == Hand::MainHand
            && let Some(level) = ctx.level.level_mut()
            && crate::block::technical::use_without_item(level, pos, &editor)
        {
            ctx.trigger_at(TriggerKind::DEFAULT_BLOCK_USE, pos, |state| {
                Event::DefaultBlockUse(pos, state)
            });
            any_block_use(ctx, hand, pos, self.use_before);
            return Some(true);
        }
        None
    }

    /// `ShelfBlock.useItemOn` of `useItemOn`: `Some` when the shelf took the click.
    fn use_shelf(
        &mut self,
        ctx: &mut PlayContext<'_>,
        click: item_use::Click,
        hit: Vec3,
        state: BlockState,
    ) -> Option<bool> {
        let item_use::Click { hand, pos, face } = click;
        // `ShelfBlock.useItemOn`: swaps with the hotbar, so it gets the inventory.
        let before = ctx.inventory.selected_item().clone();
        let selected = ctx.inventory.selected;
        let infinite = ctx.actor.creative();
        let result = match ctx.level.level_mut() {
            Some(level) => crate::block::shelf::use_item_on(
                level,
                state,
                pos,
                face,
                hit,
                infinite,
                &mut ctx.inventory.items[..9],
                selected,
            ),
            None => None,
        };
        if let Some(result) = result {
            ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                Event::ItemUsedOnBlock(pos, state, before)
            });
            any_block_use(ctx, hand, pos, self.use_before);
            self.swing_server = result == crate::block::Interaction::SuccessServer;
            return Some(self.swing_server || result == crate::block::Interaction::Success);
        }
        None
    }

    /// `state.useItemOn(stack, …)` and `useWithoutItem` of `useItemOn`: `Some` when the block
    /// decides the click.
    fn use_block_behaviour(
        &mut self,
        ctx: &mut PlayContext<'_>,
        click: item_use::Click,
        hit: Vec3,
        state: BlockState,
        sink: &dyn PacketSink,
    ) -> Option<bool> {
        let item_use::Click { hand, pos, face } = click;
        let (has_use, has_item_use) = ctx.level.level_mut().map_or((false, false), |l| {
            let b = l.behaviours().get(state.block());
            (b.use_without_item.is_some(), b.use_item_on.is_some())
        });
        if (has_use || has_item_use)
            && let Some(player) = ctx.actor.entity
        {
            let use_ctx = crate::block::UseContext {
                player,
                may_build: ctx.actor.game_mode != GameMode::Adventure,
                yaw: ctx.actor.y_rot,
                face,
                hit,
                infinite: ctx.actor.creative(),
                // `canEat(false)`: creative players are invulnerable.
                can_eat: ctx.actor.creative()
                    || ctx.survival.as_deref().is_some_and(|s| s.food.needs_food()),
                game_master: ctx.actor.creative() && ctx.actor.permission_level >= 2,
                main_hand: hand == Hand::MainHand,
                off_hand_item: ctx.inventory.offhand.item,
                respawn_here: ctx.actor.respawn_here,
            };
            let mut held = match hand {
                Hand::MainHand => ctx.inventory.selected_item().clone(),
                Hand::OffHand => ctx.inventory.offhand.clone(),
            };
            let before = held.clone();
            let item_use = if has_item_use {
                ctx.lend_level(|level| {
                    let level = level.level_mut()?;
                    Some(level.use_item_on(pos, &use_ctx, &mut held))
                })
            } else {
                None
            };
            let item_use = item_use.unwrap_or(crate::block::ItemInteraction::TryWithEmptyHand);
            let (result, item_used) = match item_use {
                crate::block::ItemInteraction::Done(result)
                | crate::block::ItemInteraction::DoneWithStack(result) => {
                    let with_stack =
                        matches!(item_use, crate::block::ItemInteraction::DoneWithStack(_));
                    if held != before && (with_stack || !ctx.actor.creative()) {
                        let slot = match hand {
                            Hand::MainHand => ctx.inventory.selected_item_mut(),
                            Hand::OffHand => Some(&mut ctx.inventory.offhand),
                        };
                        if let Some(slot) = slot {
                            *slot = held;
                        }
                    }
                    (Some(result), true)
                }
                crate::block::ItemInteraction::TryWithEmptyHand
                    if hand == Hand::MainHand && has_use =>
                {
                    let used = ctx.lend_level(|level| {
                        let level = level.level_mut()?;
                        Some(level.use_without_item(pos, &use_ctx))
                    });
                    (used, false)
                }
                _ => (None, false),
            };
            self.plugin_denied |= apply_player_effects(ctx, hand);
            self.open_requested(ctx, sink);
            if let Some(
                result @ (crate::block::Interaction::Success
                | crate::block::Interaction::SuccessServer
                | crate::block::Interaction::Consume),
            ) = result
            {
                if item_used {
                    ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                        Event::ItemUsedOnBlock(pos, state, before)
                    });
                } else {
                    ctx.trigger_at(TriggerKind::DEFAULT_BLOCK_USE, pos, |state| {
                        Event::DefaultBlockUse(pos, state)
                    });
                }
                any_block_use(ctx, hand, pos, self.use_before);
                self.swing_server = result == crate::block::Interaction::SuccessServer;
                return Some(self.swing_server || result == crate::block::Interaction::Success);
            }
        } else if has_use_action(state) {
            // Blocks whose use is not implemented yet consume the click.
            return Some(false);
        }
        None
    }

    /// `VaultBlock.useItemOn` of `useItemOn`: `Break` when the vault took the click, else the
    /// stack back.
    fn use_vault(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        pos: BlockPos,
        state: BlockState,
        suppress_use: bool,
        stack: ItemStack,
    ) -> ControlFlow<bool, ItemStack> {
        // `VaultBlock.useItemOn`: an active vault takes the key, the use is consumed.
        if !suppress_use
            && state.block() == hybrid_data::block::ids::VAULT
            && let Some(level) = ctx.level.level_mut()
            && let Some(taken) = crate::block::vault::use_item_on(
                level,
                pos,
                ctx.actor.uuid,
                ctx.actor.entity,
                ctx.actor.luck,
                &stack,
            )
        {
            if taken {
                // `VaultBlockEntity.tryInsertKey`: the key counts as used.
                ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
            }
            let Some(level) = ctx.level.level_mut() else {
                return ControlFlow::Break(true);
            };
            if taken && !ctx.actor.creative() {
                let count = crate::block::vault::key_count(level, pos);
                let slot = match hand {
                    Hand::MainHand => ctx.inventory.selected_item_mut(),
                    Hand::OffHand => Some(&mut ctx.inventory.offhand),
                };
                if let Some(slot) = slot {
                    slot.shrink(count);
                }
            }
            ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                Event::ItemUsedOnBlock(pos, state, stack)
            });
            any_block_use(ctx, hand, pos, self.use_before);
            // `VaultBlock.useItemOn`: `SUCCESS_SERVER`.
            self.swing_server = true;
            return ControlFlow::Break(true);
        }
        ControlFlow::Continue(stack)
    }

    /// `MapItem.useOn` on a banner and `CompassItem.useOn` on a lodestone: `Break` when the
    /// item took the click, else the stack back.
    fn use_map_or_compass(
        &mut self,
        ctx: &mut PlayContext<'_>,
        click: item_use::Click,
        stack: ItemStack,
        used: hybrid_data::item::ItemId,
        may_build: bool,
    ) -> ControlFlow<bool, ItemStack> {
        let item_use::Click { hand, pos, face: _ } = click;
        if crate::map::is_map_item(used.0)
            && may_build
            && let Some(level) = ctx.level.level_mut()
            && let Some(ok) = crate::map::use_on_banner(level, &stack, pos)
        {
            // `MapItem.useOn` on a banner.
            if ok {
                ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
                self.item_used = true;
                ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                    Event::ItemUsedOnBlock(pos, state, stack)
                });
                any_block_use(ctx, hand, pos, self.use_before);
            }
            return ControlFlow::Break(ok);
        }
        if used == hybrid_data::item::ids::COMPASS
            && may_build
            && ctx.level.block(pos).block() == hybrid_data::block::ids::LODESTONE
        {
            // `CompassItem.useOn`.
            ctx.level.play_sound(
                None,
                Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + 0.5,
                    f64::from(pos.z) + 0.5,
                ),
                u16::try_from(
                    crate::output::sound_event(names::sound_event::ITEM_LODESTONE_COMPASS_LOCK).0,
                )
                .unwrap_or(0),
                crate::player::world::SoundSource::Players,
                1.0,
                1.0,
            );
            let dimension = ctx.level.dimension().to_owned();
            let creative = ctx.actor.creative();
            let slot = match hand {
                Hand::MainHand => ctx.inventory.selected_item_mut(),
                Hand::OffHand => Some(&mut ctx.inventory.offhand),
            };
            let extra =
                slot.and_then(|s| crate::carried::bind_lodestone(s, &dimension, pos, creative));
            if let Some(mut compass) = extra
                && !ctx.inventory.add(None, &mut compass, creative)
            {
                ctx.drops.push(Drop {
                    stack: compass,
                    thrown: false,
                });
            }
            ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
            self.item_used = true;
            ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                Event::ItemUsedOnBlock(pos, state, stack)
            });
            any_block_use(ctx, hand, pos, self.use_before);
            return ControlFlow::Break(true);
        }
        ControlFlow::Continue(stack)
    }

    /// Flint and steel, ender eyes, end crystals and brushes on a block: `Break` when the item
    /// decides the click, else the stack back.
    fn use_tool_item(
        &mut self,
        ctx: &mut PlayContext<'_>,
        click: item_use::Click,
        stack: ItemStack,
        used: hybrid_data::item::ItemId,
    ) -> ControlFlow<bool, ItemStack> {
        let item_use::Click { hand, pos, face } = click;
        if used == hybrid_data::item::ids::FLINT_AND_STEEL
            || used == hybrid_data::item::ids::ENDER_EYE
        {
            // `ItemStack.useOn`: adventure players need `can_place_on`.
            if ctx.actor.game_mode == GameMode::Adventure
                && !item_use::can_place_on(ctx, &stack, pos)
            {
                return ControlFlow::Break(false);
            }
            let done = if used == hybrid_data::item::ids::FLINT_AND_STEEL {
                self.use_flint_and_steel(ctx, hand, pos, face)
            } else {
                use_ender_eye(ctx, hand, pos, &mut self.plugin_denied)
            };
            if done {
                // `ItemStack.useOn` of a successful item interaction, then
                // `ITEM_USED_ON_BLOCK` and `ANY_BLOCK_USE`.
                ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
                self.item_used = true;
                ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                    Event::ItemUsedOnBlock(pos, state, stack)
                });
                any_block_use(ctx, hand, pos, self.use_before);
            }
            return ControlFlow::Break(done);
        }
        if used == hybrid_data::item::ids::END_CRYSTAL {
            let placing = crate::gameplay_actions::Placing {
                player: ctx.actor.entity,
                against: pos,
                face,
                hand: hand_index(hand),
                item: &stack,
            };
            if !ctx.level.use_end_crystal(pos, &placing) {
                return ControlFlow::Break(false);
            }
            if !ctx.actor.creative() {
                let slot = match hand {
                    Hand::MainHand => ctx.inventory.selected_item_mut(),
                    Hand::OffHand => Some(&mut ctx.inventory.offhand),
                };
                if let Some(slot) = slot {
                    slot.shrink(1);
                }
            }
            ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
            self.item_used = true;
            ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                Event::ItemUsedOnBlock(pos, state, stack)
            });
            any_block_use(ctx, hand, pos, self.use_before);
            return ControlFlow::Break(true);
        }
        // `BrushItem.useOn`: the click's ray hit this block, brushing starts (`CONSUME`: no
        // swing, but the statistic and the triggers of a used item).
        if used == hybrid_data::item::ids::BRUSH {
            if ctx.actor.game_mode == GameMode::Adventure
                && !item_use::can_place_on(ctx, &stack, pos)
            {
                return ControlFlow::Break(false);
            }
            self.start_using = Some(hand);
            ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
            self.item_used = true;
            ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                Event::ItemUsedOnBlock(pos, state, stack)
            });
            any_block_use(ctx, hand, pos, self.use_before);
            return ControlFlow::Break(false);
        }
        ControlFlow::Continue(stack)
    }

    /// The end of `BlockItem.useOn`: a block item with `consumable` that was not placed is used
    /// like in the air (`Item.use` -> `Consumable.startConsuming`). It consumes the click
    /// without a swing when the player can eat it (`CONSUME`: the stat and the triggers of a
    /// successful item use), and fails otherwise.
    fn consumable_fallback(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        stack: &ItemStack,
        pos: BlockPos,
    ) {
        if !hybrid_item::consumable::is_consumable(stack) {
            return;
        }
        let can = hybrid_item::consumable::food(stack).is_none_or(|food| {
            food.can_always_eat
                || matches!(
                    ctx.actor.game_mode,
                    GameMode::Creative | GameMode::Spectator
                )
                || ctx.survival.as_deref().is_some_and(|s| s.food.needs_food())
        });
        if !can {
            return;
        }
        self.start_using = Some(hand);
        ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
        self.item_used = true;
        ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
            Event::ItemUsedOnBlock(pos, state, stack.clone())
        });
        any_block_use(ctx, hand, pos, self.use_before);
    }

    /// `useOn` of the items that place decorations: armor stands, item frames, paintings and
    /// cushions. `None` for other items; else whether the hand swings.
    fn place_decoration(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        stack: &ItemStack,
        pos: BlockPos,
        face: Direction,
        hit: Vec3,
    ) -> Option<bool> {
        use crate::decoration::hanging::Placed;
        let used = item::item_id(stack);
        let kind = if used == hybrid_data::item::ids::ARMOR_STAND {
            hybrid_data::entity::ids::ARMOR_STAND
        } else if used == hybrid_data::item::ids::ITEM_FRAME {
            hybrid_data::entity::ids::ITEM_FRAME
        } else if used == hybrid_data::item::ids::GLOW_ITEM_FRAME {
            hybrid_data::entity::ids::GLOW_ITEM_FRAME
        } else if used == hybrid_data::item::ids::PAINTING {
            hybrid_data::entity::ids::PAINTING
        } else if crate::decoration::cushion::color_of_item(stack).is_some() {
            hybrid_data::entity::ids::CUSHION
        } else {
            return None;
        };
        // `ItemStack.useOn`: adventure players only where `can_place_on` allows.
        if ctx.actor.game_mode == GameMode::Adventure && !item_use::can_place_on(ctx, stack, pos) {
            return Some(false);
        }
        let creative = ctx.actor.creative();
        let player = ctx.actor.entity;
        let y_rot = ctx.actor.y_rot;
        let spectators = ctx.level.spectators();
        let mut held = stack.clone();
        let result = ctx.lend_level(|level| {
            let level = level.level_mut()?;
            Some(if kind == hybrid_data::entity::ids::ARMOR_STAND {
                if crate::decoration::stand::use_on(
                    level,
                    pos,
                    face,
                    y_rot,
                    &mut held,
                    player,
                    creative,
                    &spectators,
                    hand_index(hand),
                ) {
                    Placed::Success
                } else {
                    Placed::Fail
                }
            } else if kind == hybrid_data::entity::ids::CUSHION {
                crate::decoration::cushion::use_on(
                    level, pos, face, hit.y, y_rot, &mut held, player, creative,
                )
            } else {
                crate::decoration::hanging::use_on(
                    level,
                    kind,
                    pos,
                    face,
                    &mut held,
                    player,
                    true,
                    creative,
                    hand_index(hand),
                )
            })
        })?;
        if result == Placed::Success {
            let slot = match hand {
                Hand::MainHand => ctx.inventory.selected_item_mut(),
                Hand::OffHand => Some(&mut ctx.inventory.offhand),
            };
            if let Some(slot) = slot {
                *slot = held;
            }
            ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
            self.item_used = true;
            ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
                Event::ItemUsedOnBlock(pos, state, stack.clone())
            });
        }
        Some(result == Placed::Success)
    }

    /// Opens the menu, or keeps it in [`Self::waiting_menu`] while a structure search its loot
    /// needs runs ([`crate::map::search`]).
    fn open_or_wait(
        &mut self,
        ctx: &mut PlayContext<'_>,
        request: MenuRequest,
        sink: &dyn PacketSink,
    ) {
        self.waiting_menu = None;
        // Spectators open no container with a loot table.
        let ready = ctx.actor.game_mode == GameMode::Spectator || menu_loot_ready(ctx, &request);
        if let Some(level) = ctx.level.level_mut()
            && !ready
        {
            self.waiting_menu = Some(Box::new(WaitingMenu {
                world: level.settings.uid,
                opened_on: crate::menu::container::identities(level, request.storage),
                request,
            }));
            return;
        }
        open_menu(ctx, request, sink);
    }

    /// Opens a menu that waited, if its loot is ready and the player could still use the
    /// container: it is the same one, within reach, and no other menu opened.
    pub(super) fn open_waiting(
        &mut self,
        ctx: &mut PlayContext<'_>,
        waiting: Box<WaitingMenu>,
        sink: &dyn PacketSink,
    ) {
        let request = &waiting.request;
        let there = ctx.level.level_mut().is_some_and(|level| {
            level.settings.uid == waiting.world
                && crate::menu::container::identities(level, request.storage) == waiting.opened_on
        });
        let gone = !there
            || ctx.inventory.container.is_some()
            || ctx.actor.game_mode == GameMode::Spectator
            || !ctx.actor.within_block_range(request.pos, 4.0)
            || ctx.actor.dead;
        if gone {
            return;
        }
        if menu_loot_ready(ctx, request) {
            open_menu(ctx, waiting.request, sink);
        } else {
            self.waiting_menu = Some(waiting);
        }
    }

    /// Opens the menus and sign editors blocks asked for during a use.
    fn open_requested(&mut self, ctx: &mut PlayContext<'_>, sink: &dyn PacketSink) {
        let Some(level) = ctx.level.level_mut() else {
            return;
        };
        let requests = level.take_menu_requests();
        let editors = level.take_sign_editors();
        let gives = level.take_player_gives();
        for request in requests {
            self.open_or_wait(ctx, request, sink);
        }
        for (player, mut stack) in gives {
            if Some(player) == ctx.actor.entity {
                let infinite = ctx.actor.creative();
                if !ctx.inventory.add(None, &mut stack, infinite) {
                    ctx.drops.push(Drop {
                        stack,
                        thrown: false,
                    });
                }
            }
        }
        for (player, pos, front) in editors {
            if Some(player) == ctx.actor.entity {
                sink.send(
                    &hybrid_protocol::packets::play::clientbound::OpenSignEditor { pos, front },
                );
            }
        }
    }

    /// `FlintAndSteelItem.useOn`: lights a campfire, candle or candle cake, or places fire
    /// against the clicked face (lighting a nether portal frame).
    fn use_flint_and_steel(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        pos: BlockPos,
        face: Direction,
    ) -> bool {
        let state = ctx.level.block(pos);
        let lightable = can_light(state);
        let target = if lightable { pos } else { relative(pos, face) };
        if !lightable {
            // `BaseFireBlock.canBePlacedAt`.
            let reader = LevelReader(&*ctx.level);
            let fire = place::fire_state(Some(ctx.data), &reader, target);
            let forward = place::horizontal_direction_of(ctx.actor.y_rot);
            let placeable = ctx.level.block(target).is_air()
                && (place::can_survive(Some(ctx.data), fire, target, &reader)
                    || ctx.level.lights_portal(target, forward));
            if !placeable {
                return false;
            }
        }
        // Bukkit's `BlockIgniteEvent` (`FLINT_AND_STEEL`): a cancelled use lights nothing but
        // still wears the flint and steel, as in Paper.
        if ctx.hooks.wants(crate::hooks::EventKind::BlockIgnite) {
            let mut ev = crate::hooks::Event {
                pos: target,
                cause: crate::hooks::codes::ignite_cause::FLINT_AND_STEEL,
                entity: ctx.actor.uuid,
                player: ctx.actor.uuid,
                state: Some(ctx.level.block(target)),
                ..crate::hooks::Event::new(crate::hooks::EventKind::BlockIgnite)
            };
            ctx.hooks.event(ctx.hook_world(), &mut ev);
            if ev.cancelled {
                self.plugin_denied = true;
                hurt_and_break(ctx, hand, 1);
                return false;
            }
        }
        // Bukkit's `BlockPlaceEvent` of the fire (Paper's placement capture of `useOn`):
        // cancelled, no fire (the target reverted over the handlers' writes); else what they
        // wrote at the target stays, as Paper fires it with the fire placed already.
        let mut written = false;
        if !lightable {
            let existing = ctx.level.block(target);
            let fire = place::fire_state(Some(ctx.data), &LevelReader(&*ctx.level), target);
            let item = match hand {
                Hand::MainHand => ctx.inventory.selected_item().clone(),
                Hand::OffHand => ctx.inventory.offhand.clone(),
            };
            let placed = crate::hooks::BlockPlaced {
                against: pos,
                hand: hand_index(hand),
                item: &item,
            };
            if !ctx.allow_place(target, fire, &placed) {
                if ctx.level.block(target) != existing {
                    ctx.level.set_block(target, existing, update::CLIENTS);
                }
                self.plugin_denied = true;
                return false;
            }
            written = ctx.level.block(target) != existing;
        }
        // `FlintAndSteelItem.playSound` (26.4): for everyone, in the player's sound source; a
        // lit block hears it before it lights, placed fire after it is set.
        let play_use_sound = |ctx: &mut PlayContext<'_>| {
            let pitch = ctx.level.random_float() * 0.4 + 0.8;
            let sound = hybrid_data::registry::SOUND_EVENT
                .id(names::sound_event::ITEM_FLINTANDSTEEL_USE)
                .unwrap_or(0);
            ctx.level.play_sound(
                None,
                Vec3::new(
                    f64::from(target.x) + 0.5,
                    f64::from(target.y) + 0.5,
                    f64::from(target.z) + 0.5,
                ),
                sound,
                SoundSource::Players,
                1.0,
                pitch,
            );
        };
        if lightable {
            play_use_sound(ctx);
        }
        let new_state = if lightable {
            state.with(LIT, true).unwrap_or(state)
        } else {
            place::fire_state(Some(ctx.data), &LevelReader(&*ctx.level), target)
        };
        if !written {
            ctx.lend_level(|level| level.set_block(target, new_state, update::ALL_IMMEDIATE));
        }
        // `BLOCK_PLACE` at the clicked block for fire, `BLOCK_CHANGE` for a lit block.
        let event = if lightable {
            events_ids().block_change
        } else {
            events_ids().block_place
        };
        let player = ctx.actor.entity;
        ctx.lend_level(|level| level.game_event(event, pos, player, None));
        if !lightable {
            play_use_sound(ctx);
            // `PLACED_BLOCK` of the placed fire, before the damage.
            let stack = match hand {
                Hand::MainHand => ctx.inventory.selected_item().clone(),
                Hand::OffHand => ctx.inventory.offhand.clone(),
            };
            ctx.trigger_at(TriggerKind::PLACED_BLOCK, target, |state| {
                Event::PlacedBlock(target, state, stack)
            });
        }
        hurt_and_break(ctx, hand, 1);
        true
    }
}
