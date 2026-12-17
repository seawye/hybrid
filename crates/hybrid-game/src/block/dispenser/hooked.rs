//! The plugin events of dispensers (`BLOCK_FAILED_DISPENSE`, `BLOCK_PRE_DISPENSE`,
//! `BLOCK_SHEAR_ENTITY`, `TNT_PRIME` by a dispenser), fired only when a plugin listens.

use crate::actions::{Game, MobShear};

use crate::hooks::EventKind;
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityId;

use crate::block::hook_events;
use crate::item::ItemStack;
use crate::state::Level;

/// `BLOCK_FAILED_DISPENSE` (Paper's `BlockFailedDispenseEvent`): the dispenser is empty.
pub(super) fn failed(level: &Level, pos: BlockPos, state: BlockState) {
    hook_events::fire(level, EventKind::BlockFailedDispense, |base| {
        crate::hooks::Event {
            pos,
            state: Some(state),
            ..base
        }
    });
}

/// `BLOCK_PRE_DISPENSE` (Paper's `BlockPreDispenseEvent`): whether the dispense goes on.
pub(super) fn pre(
    level: &Level,
    pos: BlockPos,
    state: BlockState,
    stack: &ItemStack,
    slot: usize,
) -> bool {
    hook_events::passes(level, EventKind::BlockPreDispense, |base| {
        crate::hooks::Event {
            pos,
            state: Some(state),
            item: crate::hooks::item_snbt(stack),
            value: i64::try_from(slot).unwrap_or(0),
            ..base
        }
    })
}

/// `TNT_PRIME` of TNT at `target` lit by the dispenser at `dispenser`: whether it primes.
pub(super) fn may_prime(level: &Level, target: BlockPos, dispenser: BlockPos) -> bool {
    let cause = crate::hooks::codes::tnt_cause::DISPENSER;
    crate::block::tnt::may_prime(level, target, cause, None, Some(dispenser))
}

/// `BLOCK_SHEAR_ENTITY` (Bukkit's `BlockShearEntityEvent`) for the first of `candidates` that is
/// ready to be sheared: whether it goes on. The drops are not known before: the list is empty.
pub(super) fn may_shear(
    level: &Level,
    dispenser: BlockPos,
    candidates: &[EntityId],
    tool: &ItemStack,
) -> bool {
    if level.hooks_for(EventKind::BlockShearEntity).is_none() {
        return true;
    }
    let Some(&id) = candidates.iter().find(|&&id| {
        level
            .entities
            .mob(id)
            .is_some_and(|m| Game::shear_ready(level.game_data(), m))
    }) else {
        return true;
    };
    hook_events::passes(level, EventKind::BlockShearEntity, |base| {
        crate::hooks::Event {
            pos: dispenser,
            state: Some(level.block(dispenser)),
            other_item: crate::hooks::item_snbt(tool),
            entity: hook_events::uuid(level, Some(id)),
            ..base
        }
    })
}
