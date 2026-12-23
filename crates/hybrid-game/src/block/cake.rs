//! Cakes and candles (`CakeBlock`, `CandleCakeBlock`, `CandleBlock`, `AbstractCandleBlock`):
//! eating slices, putting a candle on a whole cake and putting candles out by hand. Lighting
//! is the flint and steel's ([`crate::player::play`]).

use hybrid_base::BlockPos;
use hybrid_data::block::property::{BITES, LIT};
use hybrid_data::block::{BlockId, BlockKind, BlockState, ids};
use hybrid_world::entity::EntityId;

use super::{BlockBehaviour, Interaction, ItemInteraction, PlayerEffect, UseContext, sound_id};
use crate::game_events::events;
use crate::item::{self, ItemStack};
use crate::output::GameEventContext;
use crate::output::SOUND_BLOCKS;
use crate::state::level::Level;
use crate::stats::{Stat, StatType};

/// Fills the cake and candle behaviours.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    let kind = block.info().kind;
    if block == ids::CAKE {
        b.use_item_on = Some(cake_use_item_on);
        b.use_without_item = Some(cake_use_without_item);
        b.analog_output = Some(|_, state, _, _| output_signal(state.get(BITES).unwrap_or(0)));
    } else if kind == BlockKind::CandleCakeBlock {
        b.use_item_on = Some(candle_cake_use_item_on);
        b.use_without_item = Some(candle_cake_use_without_item);
        b.analog_output = Some(|_, _, _, _| output_signal(0));
    } else if kind == BlockKind::CandleBlock {
        b.use_item_on = Some(candle_use_item_on);
    }
}

/// `CakeBlock.getOutputSignal(bites)`.
fn output_signal(bites: i32) -> i32 {
    (7 - bites) * 2
}

/// `CandleCakeBlock.byCandle`: `minecraft:red_candle` → `minecraft:red_candle_cake`.
fn candle_cake_of(candle: BlockId) -> Option<BlockId> {
    BlockId::by_name(&format!("{}_cake", candle.name()))
}

/// `CakeBlock.useItemOn`: a candle goes on a whole cake.
fn cake_use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    let id = item::item_id(stack);
    let is_candle = level
        .game_data()
        .is_some_and(|d| d.tags.item(stack.item, hybrid_data::tags::item::CANDLES));
    let cake = id
        .block()
        .filter(|b| b.info().kind == BlockKind::CandleBlock)
        .and_then(candle_cake_of);
    match cake {
        Some(cake) if is_candle && state.get(BITES) == Some(0) => {
            if !may_change(level, pos, cake.default_state(), ctx) {
                return ItemInteraction::TryWithEmptyHand;
            }
            stack.shrink(1);
            level.play_block_sound(
                None,
                pos,
                sound_id("block.cake.add_candle"),
                SOUND_BLOCKS,
                1.0,
                1.0,
            );
            level.set_block_and_update(pos, cake.default_state());
            level.game_event_at(Some(ctx.player), events().block_change, pos);
            level.award_stat(ctx.player, Stat::of(StatType::Used, id.0), 1);
            ItemInteraction::Done(Interaction::Success)
        }
        _ => ItemInteraction::TryWithEmptyHand,
    }
}

/// Bukkit's `EntityChangeBlockEvent` of the player: whether plugins let it turn the cake into
/// `state`.
fn may_change(level: &mut Level, pos: BlockPos, state: BlockState, ctx: &UseContext) -> bool {
    let allowed = crate::hook_events::change_block_in(level, ctx.player, pos, state);
    if !allowed {
        level.player_effect(ctx.player, PlayerEffect::Denied);
    }
    allowed
}

/// `CakeBlock.useWithoutItem`.
fn cake_use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
) -> Interaction {
    eat(level, pos, state, ctx)
}

/// `CakeBlock.eat`: a slice feeds the player; the last one removes the cake.
fn eat(level: &mut Level, pos: BlockPos, state: BlockState, ctx: &UseContext) -> Interaction {
    if !ctx.can_eat {
        return Interaction::Pass;
    }
    let bites = state.get(BITES).unwrap_or(0);
    let bitten = if bites < 6 {
        state.set(BITES, bites + 1)
    } else {
        level.block(pos).fluid_state().block_state()
    };
    if !may_change(level, pos, bitten, ctx) {
        return Interaction::Pass;
    }
    level.award_stat(ctx.player, crate::stats::custom::EAT_CAKE_SLICE, 1);
    // `FoodData.eat(2, 0.1F)`: saturation `nutrition * modifier * 2`.
    level.player_effect(ctx.player, PlayerEffect::Eat(2, 2.0 * 0.1 * 2.0));
    level.game_event_at(Some(ctx.player), events().eat, pos);
    if bites < 6 {
        level.set_block_and_update(pos, bitten);
    } else {
        level.remove_block(pos, false);
        level.game_event_at(Some(ctx.player), events().block_destroy, pos);
    }
    Interaction::Success
}

/// `CandleCakeBlock.useItemOn`: an empty hand on the candle puts it out.
fn candle_cake_use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    let id = item::item_id(stack);
    if id == hybrid_data::item::ids::FLINT_AND_STEEL || id == hybrid_data::item::ids::FIRE_CHARGE {
        return ItemInteraction::Pass;
    }
    // `candleHit`: above half the block.
    if ctx.hit.y - f64::from(pos.y) > 0.5 && stack.is_empty() && state.flag(LIT) {
        extinguish(level, Some(ctx.player), state, pos);
        return ItemInteraction::Done(Interaction::Success);
    }
    ItemInteraction::TryWithEmptyHand
}

/// `CandleCakeBlock.useWithoutItem`: eating a slice drops the candle.
fn candle_cake_use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
) -> Interaction {
    let result = eat(level, pos, ids::CAKE.default_state(), ctx);
    if result == Interaction::Success {
        super::drops::drop_resources(level, pos, state, None);
    }
    result
}

/// `CandleBlock.useItemOn`: an empty hand puts lit candles out.
fn candle_use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    if stack.is_empty() && ctx.may_build && state.flag(LIT) {
        extinguish(level, Some(ctx.player), state, pos);
        return ItemInteraction::Done(Interaction::Success);
    }
    ItemInteraction::TryWithEmptyHand
}

/// `AbstractCandleBlock.extinguish` (the smoke particles are client side).
pub fn extinguish(level: &mut Level, player: Option<EntityId>, state: BlockState, pos: BlockPos) {
    level.set_block(pos, state.set(LIT, false), crate::update::ALL_IMMEDIATE);
    level.play_block_sound(
        None,
        pos,
        sound_id("block.candle.extinguish"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    level.game_event_block(events().block_change, pos, GameEventContext::of(player));
}
