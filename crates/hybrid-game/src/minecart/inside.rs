//! What the blocks a boat or minecart is inside do to it (`Entity.applyEffectsFromBlocks`):
//! the walk along its way with the shared contact rules ([`crate::contact_blocks`]), then
//! cactus, fire, lava, water, powder snow and filled cauldrons on the vehicle.

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::{BlockState, ids as block_ids};
use hybrid_data::names;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::EntityId;

use super::fire;
use crate::actions::{Game, VehicleActions};
use crate::contact_inside::Movement;
use crate::mob::{MobContext, WorldAction};
use crate::rules::Rule;
use crate::state::context::Env;
use crate::state::damage::DamageSource;
use crate::state::survival::blocks::Inside;
use crate::state::{Entities, Level};

/// The blocks a vehicle met on its way.
pub(crate) struct Touched {
    inside: Inside,
    cacti: u8,
    /// `makeStuckInBlock` of cobweb and powder snow (the last one on the way).
    pub stuck: Option<Vec3>,
    /// The honey blocks and (precise) bubble columns, in the order of the walk.
    pub movers: Vec<(BlockPos, BlockState)>,
}

impl Touched {
    /// `visitedFluidDuringMovement` of water.
    pub fn water_visited(&self) -> bool {
        self.inside.water_visited
    }
}

/// `checkInsideBlocks` of vehicle `id` along `movements`, behind Paper's
/// `EntityInsideBlockEvent`. Only the snowflakes of powder snow act at once.
pub(crate) fn walk(
    level: &Level,
    ents: &Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    movements: &[Movement],
    fast_fall: bool,
) -> Option<Touched> {
    let e = ents.store.get(id)?;
    let (dims, pos, velocity) = (e.dims(), e.pos(), e.velocity());
    let moving = velocity.x != 0.0 || velocity.z != 0.0;
    let (mut cacti, mut stuck, mut movers) = (0_u8, None, Vec::new());
    let inside = crate::contact_blocks::inside_walk(
        &level.view(),
        env.facts,
        (dims, fast_fall),
        movements,
        None,
        crate::gameplay_actions::inside_veto_of(level, ents, id),
        |cell| {
            let block = cell.state.block();
            if let Some(scale) = crate::block::falling::stuck_multiplier(block) {
                stuck = Some(scale);
                if block == block_ids::POWDER_SNOW && moving {
                    crate::block::contact::snowflakes(env.random, &mut cx.actions, pos, cell.pos.y);
                }
            } else if block == block_ids::CACTUS {
                cacti = cacti.saturating_add(1);
            } else if block == block_ids::HONEY_BLOCK
                || (cell.precise && block == block_ids::BUBBLE_COLUMN)
            {
                movers.push((cell.pos, cell.state));
            }
        },
    );
    Some(Touched {
        inside,
        cacti,
        stuck,
        movers,
    })
}

/// The effects of the walk on the vehicle: `CactusBlock.entityInside`, then step by step fire
/// (`fireIgnite` and its damage per block), lava and lava cauldrons (`lavaIgnite`,
/// [`lava_hurt`] per block) and what puts it out (`clearFire`; a burning vehicle melts the
/// powder snow and lowers the cauldron first), then rain. Whether the vehicle is still there.
pub(crate) fn apply(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    touched: &Touched,
) -> bool {
    // `checkInsideBlocks` of a removed entity visits nothing.
    if cx.discarded.contains(&id) {
        return false;
    }
    for _ in 0..touched.cacti {
        hurt(ents, env, cx, id, DamageSource::of(env.types.cactus), 1.0);
        if cx.discarded.contains(&id) {
            return false;
        }
    }
    let previous = state(ents, id).map_or(0, |(fire_ticks, _)| *fire_ticks);
    if previous == 0 && !touched.inside.burns() {
        return true;
    }
    for step in touched.inside.steps() {
        if let Some(damage) = step.fire {
            ignite(ents, id, fire::Ignite::Fire);
            for _ in 0..step.fire_blocks {
                hurt(
                    ents,
                    env,
                    cx,
                    id,
                    DamageSource::of(env.types.in_fire),
                    damage,
                );
                if cx.discarded.contains(&id) {
                    return false;
                }
            }
        }
        if step.lava_blocks > 0 {
            ignite(ents, id, fire::Ignite::Lava);
            for _ in 0..step.lava_blocks {
                lava_hurt(ents, env, cx, id);
                if cx.discarded.contains(&id) {
                    return false;
                }
            }
        }
        if step.extinguish && state(ents, id).is_some_and(|(fire_ticks, _)| *fire_ticks > 0) {
            // `runBefore(EXTINGUISH)` of powder snow and filled cauldrons.
            if let Some(snow) = step.melt_snow
                && env.rules.bool(Rule::MOB_GRIEFING)
                && crate::hook_events::change_block_of(level, ents, id, snow, BlockState::AIR)
            {
                cx.actions.push(WorldAction::DestroyBlock(snow, false));
            }
            if let Some(cauldron) = step.cauldron {
                cx.actions.push(WorldAction::BurningInCauldron(cauldron));
            }
            if let Some((fire_ticks, _)) = state(ents, id) {
                *fire_ticks = 0;
            }
        }
    }
    let Some((pos, top)) = ents.store.get(id).map(|e| (e.pos(), e.aabb().max_y)) else {
        return false;
    };
    if let Some((fire_ticks, random)) = state(ents, id) {
        let rain = *fire_ticks > 0 && fire::in_rain(level, pos, top);
        if fire::settle(fire_ticks, previous, rain) {
            fire::extinguished_sound(env, random, pos);
        }
    }
    true
}

/// `Entity.lavaHurt`: 4 damage; the burn sound if the hit counted, its pitch from the
/// vehicle's own random.
pub(crate) fn lava_hurt(ents: &mut Entities, env: &mut Env<'_>, cx: &mut MobContext, id: EntityId) {
    if !hurt(ents, env, cx, id, DamageSource::of(env.types.lava), 4.0) {
        return;
    }
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let Some((_, random)) = state(ents, id) else {
        return;
    };
    let pitch = 2.0 + random.next_float() * 0.4;
    crate::output::play_sound(
        env.out,
        None,
        pos,
        names::sound_event::ENTITY_GENERIC_BURN,
        SoundSource::Neutral,
        0.4,
        pitch,
        crate::output::sound_seed(env.seeds),
    );
}

fn ignite(ents: &mut Entities, id: EntityId, by: fire::Ignite) {
    if let Some((fire_ticks, _)) = state(ents, id) {
        fire::ignite(fire_ticks, by);
    }
}

/// `remainingFireTicks` and the own random of a minecart or boat.
fn state(ents: &mut Entities, id: EntityId) -> Option<(&mut i32, &mut LegacyRandom)> {
    if ents.minecart(id).is_some() {
        let m = ents.minecart_mut(id)?;
        return Some((&mut m.fire_ticks, &mut m.random));
    }
    let b = ents.boat_mut(id)?;
    Some((&mut b.fire_ticks, &mut b.random))
}

/// `VehicleEntity.hurtServer`.
fn hurt(
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    source: DamageSource,
    amount: f32,
) -> bool {
    if ents.minecart(id).is_some() {
        super::hurt(ents, env, cx, id, source, amount)
    } else {
        Game::hurt_boat(ents, env, cx, id, source, amount)
    }
}
