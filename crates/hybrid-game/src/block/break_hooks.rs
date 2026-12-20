//! What blocks do when they break besides their loot: `spawnAfterBreak` (experience of ores,
//! spawners and the sculk family, silverfish from infested blocks), `IceBlock.playerDestroy`
//! (water stays) and the `playerWillDestroy` of unstable TNT and piston heads.

use crate::actions::{Game, Spawn};
use hybrid_data::names;

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_block::{PosExt, StateExt};
use hybrid_data::block::property::UNSTABLE;
use hybrid_data::block::{BlockState, ids};

use crate::item::ItemStack;
use crate::state::Level;

/// The experience a block drops when it breaks (`DropExperienceBlock.xpRange` and the like).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Experience {
    /// `UniformInt.of(min, max)`.
    Uniform(i32, i32),
    /// `ConstantInt.of(value)`.
    Constant(i32),
    /// `SpawnerBlock`: `15 + nextInt(15) + nextInt(15)`, not changed by enchantments.
    Spawner,
}

fn experience(state: BlockState) -> Option<Experience> {
    use Experience::{Constant, Spawner, Uniform};
    let b = state.block();
    Some(if b == ids::COAL_ORE || b == ids::DEEPSLATE_COAL_ORE {
        Uniform(0, 2)
    } else if b == ids::NETHER_GOLD_ORE {
        Uniform(0, 1)
    } else if b == ids::LAPIS_ORE || b == ids::DEEPSLATE_LAPIS_ORE || b == ids::NETHER_QUARTZ_ORE {
        Uniform(2, 5)
    } else if b == ids::DIAMOND_ORE
        || b == ids::DEEPSLATE_DIAMOND_ORE
        || b == ids::EMERALD_ORE
        || b == ids::DEEPSLATE_EMERALD_ORE
    {
        Uniform(3, 7)
    } else if b == ids::REDSTONE_ORE || b == ids::DEEPSLATE_REDSTONE_ORE {
        Uniform(1, 5)
    } else if b == ids::SCULK {
        Constant(1)
    } else if b == ids::SCULK_SENSOR
        || b == ids::CALIBRATED_SCULK_SENSOR
        || b == ids::SCULK_SHRIEKER
        || b == ids::SCULK_CATALYST
    {
        Constant(5)
    } else if b == ids::SPAWNER {
        Spawner
    } else {
        // Gold, iron and copper ores drop `ConstantInt.of(0)`: nothing.
        return None;
    })
}

/// `InfestedBlock`.
fn is_infested(state: BlockState) -> bool {
    state
        .block()
        .name()
        .trim_start_matches("minecraft:")
        .starts_with("infested_")
}

/// `BlockState.spawnAfterBreak(level, pos, tool, dropExperience)`.
pub fn spawn_after_break(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    tool: &ItemStack,
    drop_experience: bool,
) {
    if is_infested(state) {
        // `InfestedBlock.spawnAfterBreak`: experience does not matter.
        if level.settings.block_drops
            && !has_enchantment_tag(
                level.game_data(),
                tool,
                hybrid_data::tags::enchantment::PREVENTS_INFESTED_SPAWNS.name(),
            )
        {
            spawn_infestation(level, pos);
        }
        return;
    }
    if !drop_experience {
        return;
    }
    let amount = break_experience(level, state, tool);
    if amount > 0 {
        pop_experience(level, pos, amount);
    }
}

/// The experience `spawnAfterBreak` drops for `state` broken with `tool` (drawn from the
/// level random; 0 for blocks without experience and infested blocks).
pub(crate) fn break_experience(level: &mut Level, state: BlockState, tool: &ItemStack) -> i32 {
    if is_infested(state) {
        return 0;
    }
    let Some(xp) = experience(state) else {
        return 0;
    };
    match xp {
        Experience::Spawner => {
            let r = level.random();
            15 + r.next_int_bounded(15) + r.next_int_bounded(15)
        }
        Experience::Uniform(min, max) => {
            let sample = level.random().next_int_bounded(max - min + 1) + min;
            process_block_experience(level, tool, sample)
        }
        Experience::Constant(v) => process_block_experience(level, tool, v),
    }
}

/// [`spawn_after_break`] with the experience already drawn ([`break_experience`]): the
/// silverfish of infested blocks, else `experience` as orbs.
pub(crate) fn spawn_after_break_with(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    tool: &ItemStack,
    experience: i32,
) {
    if is_infested(state) {
        if level.settings.block_drops
            && !has_enchantment_tag(
                level.game_data(),
                tool,
                hybrid_data::tags::enchantment::PREVENTS_INFESTED_SPAWNS.name(),
            )
        {
            spawn_infestation(level, pos);
        }
        return;
    }
    if experience > 0 {
        pop_experience(level, pos, experience);
    }
}

/// `EnchantmentHelper.processBlockExperience`: silk touch sets it to 0.
fn process_block_experience(level: &mut Level, tool: &ItemStack, amount: i32) -> i32 {
    let level_data = level.game_data_arc().cloned();
    let Some(data) = level_data.as_deref() else {
        return amount;
    };
    data.enchants
        .block_experience(level_data.as_deref(), tool, level.random(), amount)
}

/// `Block.popExperience`.
pub(crate) fn pop_experience(level: &mut Level, pos: BlockPos, amount: i32) {
    if level.settings.block_drops {
        let at = Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        );
        // A player's break names the player (set around it), others no one.
        let cause = level.entities.orb_cause.unwrap_or_else(|| {
            crate::output::orb_cause(crate::hooks::codes::xp_orb_reason::BLOCK_BREAK, 0, 0)
        });
        level.award_experience_by(at, amount, cause);
    }
}

/// `EnchantmentHelper.hasTag(stack, tag)`.
pub fn has_enchantment_tag(
    game_data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
    tag: &str,
) -> bool {
    let Some(data) = game_data else {
        return false;
    };
    let Some(members) = data
        .registry_tags
        .get(names::registry::ENCHANTMENT)
        .and_then(|t| t.get(tag))
    else {
        return false;
    };
    crate::item::enchantments(stack)
        .into_iter()
        .any(|(e, _)| members.contains(&e))
}

/// `InfestedBlock.spawnInfestation`: a silverfish at the bottom centre of the block, facing
/// south, without `finalizeSpawn`.
fn spawn_infestation(level: &mut Level, pos: BlockPos) {
    let kind = crate::mob_kind::Kind::Silverfish;
    let mob = crate::state::MobData::new(kind, crate::seeds::new_entity_seed(&level.seeds));
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    // `snapTo(x, y, z, 0, 0)` keeps the constructor's head yaw.
    let look = (mob.constructor_y_rot, 0.0);
    let id = Game::add_mob_looking(
        level,
        mob,
        at,
        (0.0, look),
        Vec::new(),
        crate::spawn_data::SpawnReason::Triggered,
    );
    // `silverfish.spawnAnim()`: entity event 20 (poof particles).
    level.spawn_anim(id);
}

/// `IceBlock.playerDestroy` after the drops: without a melting-preventing enchantment, the ice
/// leaves water above a block in `#ice_melts_when_destroyed_above` or a liquid (nothing where
/// water evaporates).
pub fn ice_player_destroy(level: &mut Level, state: BlockState, pos: BlockPos, tool: &ItemStack) {
    let brittle = state.is(ids::BRITTLE_ICE);
    if !(state.is(ids::ICE) || state.is(ids::FROSTED_ICE) || brittle)
        || has_enchantment_tag(
            level.game_data(),
            tool,
            hybrid_data::tags::enchantment::PREVENTS_ICE_MELTING.name(),
        )
    {
        return;
    }
    if level.settings.water_evaporates {
        level.remove_block(pos, false);
        return;
    }
    let below = level.block(pos.below());
    if super::place::tags::ICE_MELTS_WHEN_DESTROYED_ABOVE.contains(level.game_data(), below.block())
        || super::is_liquid(below)
        || below.is(ids::BUBBLE_COLUMN)
    {
        // `meltsInto`: air for brittle ice.
        let melted = if brittle {
            hybrid_data::block::BlockState::AIR
        } else {
            ids::WATER.default_state()
        };
        level.set_block_and_update(pos, melted);
    }
}

/// The `playerWillDestroy` of TNT and piston heads (`creative` is `instabuild` /
/// `preventsBlockDrops`).
pub fn player_will_destroy(level: &mut Level, state: BlockState, pos: BlockPos, creative: bool) {
    if state.is(ids::TNT) {
        // `TntBlock.playerWillDestroy`: unstable TNT primes without a source.
        if !creative
            && state.flag(UNSTABLE)
            && super::tnt::may_prime(
                level,
                pos,
                crate::hooks::codes::tnt_cause::BLOCK_BREAK,
                None,
                None,
            )
        {
            super::tnt::prime(level, pos, None);
        }
    } else if state.is(ids::PISTON_HEAD) {
        super::piston::head_player_will_destroy(level, pos, state, creative);
    }
}
