//! The block actions of blocks 1.7 (`Blocks::act`): what Paper's block states do with the
//! block in the world, through the game's own code (jukeboxes, decorated pots, sculk
//! catalysts and shriekers, creaking hearts).

use hybrid_abi::blocks::{BlockActionSpec, block_action};
use hybrid_abi::{BlockPos, Value, status};
use hybrid_game::level::BlockEntity;
use hybrid_plugin_host::api::{Error, Result};

use super::LevelWrite;
use super::entity_gaps::{block, flag, uuid, value};

fn at(pos: BlockPos) -> hybrid_base::BlockPos {
    hybrid_base::BlockPos::new(pos.x, pos.y, pos.z)
}

fn wrong_block() -> Error {
    Error::invalid("the block cannot do this action")
}

/// Runs an action of the block at `pos`; the value it wrote.
pub(super) fn act(w: &mut impl LevelWrite, pos: BlockPos, spec: &BlockActionSpec) -> Result<Value> {
    if (spec.size as usize) < std::mem::offset_of!(BlockActionSpec, data) {
        return Err(Error::invalid("the action spec is too small"));
    }
    let level = w.level_mut()?;
    let pos = at(pos);
    if level.loaded_block(pos).is_none() {
        return Err(Error::new(status::NOT_LOADED, "the chunk is not loaded"));
    }
    if spec.action == block_action::BREAK_AS_PLAYER {
        return Ok(flag(w.break_as_player(spec.target.to_u128(), pos)?));
    }
    match spec.action {
        block_action::JUKEBOX_START => hybrid_game::block::start_playing(level, pos)
            .map(flag)
            .ok_or_else(wrong_block),
        block_action::JUKEBOX_EJECT => hybrid_game::block::jukebox_eject(level, pos)
            .map(flag)
            .ok_or_else(wrong_block),
        block_action::POT_WOBBLE => {
            let negative = match spec.arg {
                0 => false,
                1 => true,
                _ => return Err(Error::invalid("unknown wobble style")),
            };
            hybrid_game::block::pot_wobble(level, pos, negative)
                .then(|| flag(true))
                .ok_or_else(wrong_block)
        }
        block_action::CATALYST_BLOOM => {
            let charge = i32::try_from(spec.arg)
                .ok()
                .filter(|c| *c >= 0)
                .ok_or_else(|| Error::invalid("the charge must be within 0 and i32::MAX"))?;
            hybrid_game::block::plugin_bloom(level, pos, at(spec.at), charge)
                .then(|| flag(true))
                .ok_or_else(wrong_block)
        }
        block_action::SHRIEKER_SHRIEK => {
            if !matches!(level.block_entity(pos), Some(BlockEntity::SculkShrieker(_))) {
                return Err(wrong_block());
            }
            let player = if spec.target.is_nil() {
                None
            } else {
                let id = level
                    .entities
                    .store
                    .by_uuid(spec.target.to_u128())
                    .filter(|&id| level.entities.player(id).is_some())
                    .ok_or_else(|| Error::invalid("the player is not in this world"))?;
                Some(id)
            };
            hybrid_game::block::try_shriek(level, pos, player);
            Ok(flag(true))
        }
        block_action::CREAKING_HEART_SPAWN => {
            let id = hybrid_game::block::spawn_creaking(level, pos).ok_or_else(wrong_block)?;
            Ok(match id.and_then(|id| level.entities.store.get(id)) {
                Some(e) => uuid(e.uuid()),
                None => value(hybrid_abi::value_tag::NONE),
            })
        }
        block_action::CREAKING_HEART_SPREAD => {
            let placed =
                hybrid_game::block::plugin_spread_resin(level, pos).ok_or_else(wrong_block)?;
            Ok(placed.map_or_else(|| value(hybrid_abi::value_tag::NONE), block))
        }
        _ => Err(Error::invalid("unknown block action")),
    }
}
