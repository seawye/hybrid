//! What a player's surroundings do to it: fluids, portals, honey, block effects, fire and lightning.

use crate::actions::{EffectActions, Game, MobActions, MobLiving, PlayerUse, PortalActions, Spawn};
use hybrid_data::names;

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::tags::block::FALL_DAMAGE_RESETTING;

/// `updateFluidInteraction`: the fluids around the player (the trackers start over, so the
/// water a move passed no longer counts), and entering water splashes. 26.4 no longer resets
/// the fall distance here: the next move scales it by the fluids' multiplier.
pub(super) fn update_fluids(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) {
    let e = entity.as_ref();
    let pos = e.pos();
    let eye = Vec3::new(pos.x, pos.y + player_eye(e.pose(), player), pos.z);
    let (aabb, row) = (
        e.aabb(),
        usize::try_from(e.kind_row()).unwrap_or(usize::MAX),
    );
    let contact = env
        .ahead
        .get(row)
        .and_then(|a| a.fluids(env.blocks, aabb, eye))
        .unwrap_or_else(|| blocks::fluid_contact(env.blocks, env.facts, aabb, eye));
    let was_in_water = player.survival.fluids.in_water();
    player.survival.fluids = contact;
    player.survival.water_touched_while_moving = false;
    if contact.in_water()
        && !was_in_water
        && !player.survival.first_tick
        && player.game_mode != GameMode::Spectator
    {
        water_splash(entity, player, env);
    }
    // `isPushedByFluid` (not flying): `applyCurrentsTo` sums the impulses of water (0.014) and
    // lava (three times as hard where lava is fast, the Nether).
    let pushed = !player.survival.flying && player.game_mode != GameMode::Spectator;
    if pushed && (contact.in_water() || contact.in_lava()) {
        let mut impulse = Vec3::ZERO;
        if contact.in_water() {
            impulse = impulse + fluid_impulse(entity, env, true, 0.014);
        }
        if contact.in_lava() {
            let scale = if env.dimension == names::dimension::THE_NETHER {
                0.007
            } else {
                0.002_333_333_333_333_333_5
            };
            impulse = impulse + fluid_impulse(entity, env, false, scale);
        }
        let old = entity.as_ref().velocity();
        entity.set_velocity(Game::apply_fluid_impulse(old, impulse));
    }
}

/// `EntityFluidInteraction.update` and `CurrentAccumulator.getImpulse(entity, scale)` for a
/// player: the flows of the water (or lava) the box touches (scaled by the height of that
/// fluid so far below 0.4), averaged (other entities take the direction instead).
fn fluid_impulse(entity: &EntityMut<'_>, env: &Env<'_>, water: bool, scale: f64) -> Vec3 {
    let e = entity.as_ref();
    let aabb = e.aabb();
    let b = aabb.inflate(-0.001, -0.001, -0.001);
    let ceil = hybrid_base::math::ceil;
    let floor = hybrid_base::math::floor;
    let flows = MoveBlocks(env.blocks, env.border);
    let (mut sum, mut count, mut height) = (Vec3::ZERO, 0_u32, 0.0_f64);
    for x in floor(b.min_x)..ceil(b.max_x) {
        for y in floor(b.min_y)..ceil(b.max_y) {
            for z in floor(b.min_z)..ceil(b.max_z) {
                let pos = BlockPos::new(x, y, z);
                let Some(state) = env.blocks.block_state(pos) else {
                    return Vec3::ZERO;
                };
                let fluid = state.fluid_state();
                let same = if water {
                    env.facts.is_water(fluid)
                } else {
                    env.facts.is_lava(fluid)
                };
                if !same {
                    continue;
                }
                let top = f64::from(y)
                    + f64::from(blocks::fluid_height(env.blocks, env.facts, pos, fluid));
                if top < b.min_y {
                    continue;
                }
                height = height.max(top - aabb.min_y);
                let mut flow = Game::fluid_flow(&flows, env.facts, pos, fluid, water);
                if height < 0.4 {
                    flow = flow * height;
                }
                sum = sum + flow;
                count += 1;
            }
        }
    }
    if count == 0 || sum.length_sqr() < f64::from(1.0e-5_f32) {
        return Vec3::ZERO;
    }
    sum * (1.0 / f64::from(count)) * scale
}

/// `Entity.doWaterSplashEffect` of a player: the splash sound and the `splash` game event. The
/// bubble and splash particles are the clients', but the server still draws the pitch and
/// their positions from the player's random (`1 + width * 20` of each).
fn water_splash(entity: &EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let e = entity.as_ref();
    let v = e.velocity();
    let point_two = f64::from(0.2f32);
    let speed =
        ((v.x * v.x * point_two + v.y * v.y + v.z * v.z * point_two).sqrt() as f32 * 0.2).min(1.0);
    let sound = if speed < 0.25 {
        names::sound_event::ENTITY_PLAYER_SPLASH
    } else {
        names::sound_event::ENTITY_PLAYER_SPLASH_HIGH_SPEED
    };
    let r = &mut player.survival.random;
    let pitch = 1.0 + (r.next_float() - r.next_float()) * 0.4;
    let count = 1.0 + e.dims().width * 20.0;
    let mut i = 0_u16;
    while f32::from(i) < count {
        let _ = (r.next_double(), r.next_double(), r.next_double());
        i += 1;
    }
    let mut i = 0_u16;
    while f32::from(i) < count {
        let _ = (r.next_double(), r.next_double());
        i += 1;
    }
    let seed = crate::output::sound_seed(env.seeds);
    let id = e.id();
    crate::output::play_sound(
        env.out,
        Some(id),
        e.pos(),
        sound,
        SoundSource::Players,
        speed,
        pitch,
        seed,
    );
    crate::output::game_event(
        env.out,
        crate::game_events::events().splash,
        e.pos(),
        Some(id),
    );
}

/// The portal blocks the player touched on its way this tick (`entityInside` of nether and
/// End portals and gateways). Returns whether the end credits start.
pub(super) fn enter_portals(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) -> bool {
    use crate::state::portal::PortalKind;
    let now = entity.as_ref().aabb();
    // The way of the server's own step counts too, like in [`apply_block_effects`]: a player
    // that steps into a portal enters it in this tick.
    let step = player.survival.server_step;
    let swept = blocks::swept_box(
        now.offset(step.x, step.y, step.z),
        Some(blocks::swept_box(now, player.survival.last_box)),
    );
    // `canUsePortal(false)` of the portal blocks' `entityInside`: riders stay out.
    if entity.as_ref().flags().contains(EntityFlags::PASSENGER) {
        return false;
    }
    let mut portals = blocks::inside_portals(env.blocks, swept);
    let (uuid, at) = (entity.as_ref().uuid(), entity.as_ref().pos());
    // The world lent with the events ([`event_world`]).
    let inside = crate::gameplay_actions::kind_of(crate::gameplay_actions::action::INSIDE_BLOCK);
    let enter = crate::hooks::EventKind::EntityPortalEnter;
    if env.hooks.wants(inside) || env.hooks.wants(enter) {
        // Every portal block of a kind gets its `EntityPortalEnterEvent`.
        let each = |first: Option<BlockPos>, kind| {
            if first.is_some() && env.hooks.wants(enter) {
                blocks::portal_blocks(env.blocks, swept, kind)
            } else {
                Vec::new()
            }
        };
        let each = [
            each(portals.nether, PortalKind::Nether),
            each(portals.end, PortalKind::End),
            each(portals.gateway, PortalKind::Gateway),
        ];
        event_world(env, entity, player, |hooks, world| {
            Game::entered(hooks, world, uuid, at, &mut portals, &each);
        });
    }
    let portal = &mut player.survival.portal;
    if let Some(pos) = portals.nether {
        portal.set_inside(PortalKind::Nether, pos);
    }
    if let Some(pos) = portals.end {
        if env.dimension == names::dimension::THE_END && !portal.seen_credits {
            // `showEndCredits`.
            portal.seen_credits = true;
            if !portal.won_game {
                portal.won_game = true;
                player.connection.sink.send(
                    &hybrid_protocol::packets::play::clientbound::GameEvent {
                        event: hybrid_protocol::packets::play::clientbound::GameEvent::WIN_GAME,
                        param: 0.0,
                    },
                );
                return true;
            }
        } else {
            portal.set_inside(PortalKind::End, pos);
        }
    }
    if let Some(pos) = portals.gateway
        && (env.enter_gateway)(pos)
    {
        portal.set_inside(PortalKind::Gateway, pos);
    }
    false
}

/// `HoneyBlock.entityInside` of a player sliding down the side of a honey block:
/// `HONEY_BLOCK_SLIDE` every 20 game ticks, the slide motion, the reset fall distance and the
/// slide sound and particles. `p` is where the player is for the block effects: where the
/// server's own step took it ([`apply_block_effects`]).
fn honey_slide(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    (block, state): (BlockPos, hybrid_data::block::BlockState),
    p: Vec3,
) {
    let old_dy = |dy: f64| dy / f64::from(0.98_f32) + 0.08;
    let new_dy = |dy: f64| (dy - 0.08) * f64::from(0.98_f32);
    let e = entity.as_ref();
    let (v, id) = (e.velocity(), e.id());
    // `isSlidingDown`.
    if e.flags().contains(EntityFlags::ON_GROUND)
        || p.y > f64::from(block.y) + 0.9375 - 1.0e-7
        || old_dy(v.y) >= -0.08
    {
        return;
    }
    let dx = (f64::from(block.x) + 0.5 - p.x).abs();
    let dz = (f64::from(block.z) + 0.5 - p.z).abs();
    let overlap = 0.4375 + f64::from(e.dims().width / 2.0);
    if !(dx + 1.0e-7 > overlap || dz + 1.0e-7 > overlap) {
        return;
    }
    // `maybeDoSlideAchievement`.
    if env.game_time % 20 == 0 {
        player
            .advancements
            .trigger(crate::state::advancements::trigger::Event::SlideDownBlock(
                state,
            ));
    }
    // `doSlideMovement`.
    let old = old_dy(v.y);
    let velocity = if old < -0.13 {
        let factor = -0.05 / old;
        Vec3::new(v.x * factor, new_dy(-0.05), v.z * factor)
    } else {
        Vec3::new(v.x, new_dy(-0.05), v.z)
    };
    entity.set_velocity(velocity);
    crate::advancements::tracking::reset_fall_distance(player);
    // `maybeDoSlideEffects` (the level random).
    if env.random.next_int_bounded(5) == 0 {
        player_sound(env, id, p, names::sound_event::BLOCK_HONEY_BLOCK_SLIDE);
    }
    if env.random.next_int_bounded(5) == 0 {
        env.out.push(Effect::Tracking {
            entity: id,
            with_self: true,
            packet: SharedPacket::of(&EntityEvent {
                entity_id: entity.as_ref().network_id().0,
                event: 53,
            }),
        });
    }
}

/// `stepOn` of the floor below a player on the ground: magma hurts, redstone ore, sculk
/// sensors and shriekers react.
#[inline]
fn step_on_floor(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    (pos, id, flags): (Vec3, EntityId, EntityFlags),
) {
    // `getOnPosLegacy()`.
    let on = super::travel::on_pos(env, player, pos, 0.2);
    let on_state = env.blocks.block_state(on);
    let careful = flags.contains(EntityFlags::CROUCHING);
    let on_block = on_state.map(hybrid_data::block::BlockState::block);
    if on_block == Some(hybrid_data::block::ids::SLIME_BLOCK) {
        // `SlimeBlock.stepOn`: the server-side motion (what the next server step and the
        // pushes start from) slows down unless the player steps carefully.
        let v = entity.as_ref().velocity();
        if v.y.abs() < 0.1 && !careful {
            let scale = 0.4 + v.y.abs() * 0.2;
            entity.set_velocity(Vec3::new(v.x * scale, v.y, v.z * scale));
        }
    } else if on_block == Some(hybrid_data::block::ids::TURTLE_EGG) {
        // `TurtleEggBlock.stepOn`: one step in 100 breaks an egg (spawn protection is not
        // checked, as in its `fallOn`).
        if !careful {
            player.survival.world_actions.push(
                crate::state::mob::world_action::WorldAction::TrampleTurtleEgg {
                    pos: on,
                    can_destroy: true,
                    randomness: 100,
                },
            );
        }
    // `MagmaBlock.stepOn`: careful (sneaking) players are safe.
    } else if on_state.is_some_and(|s| env.facts.is_hot_floor(s)) && !careful {
        let source = DamageSource::of(env.types.hot_floor);
        hurt(entity, player, env, source, 1.0);
    } else if on_state.is_some_and(|s| {
        crate::block::contact::steps_on(s.block(), flags.contains(EntityFlags::CROUCHING))
    }) {
        // `RedStoneOreBlock.stepOn`, sculk sensors and shriekers.
        player
            .survival
            .world_actions
            .push(crate::state::mob::world_action::WorldAction::StepOn(on, id));
    }
}

/// `PowderSnowBlock.entityInside` of each powder snow block touched, at the heights `snow_ys`:
/// the snowflakes of a player whose client reports a horizontal movement (`getKnownMovement`),
/// with the level random.
#[inline]
fn snowflakes(player: &mut PlayerData, env: &mut Env<'_>, pos: Vec3, snow_ys: &[i32]) {
    let moved = known_movement(player);
    for &snow_y in snow_ys {
        snowflake(player, env, pos, moved, snow_y);
    }
}

/// The snowflake of one powder snow block at the height `snow_y` ([`snowflakes`]).
#[inline]
fn snowflake(player: &mut PlayerData, env: &mut Env<'_>, pos: Vec3, moved: Vec3, snow_y: i32) {
    if (moved.x != 0.0 || moved.z != 0.0) && env.random.next_boolean() {
        let r = &mut *env.random;
        let vx = (r.next_float() * 2.0 - 1.0) * 0.083_333_336;
        let vz = (r.next_float() * 2.0 - 1.0) * 0.083_333_336;
        let packet = crate::level::particles::snowflake(
            Vec3::new(pos.x, f64::from(snow_y + 1), pos.z),
            vx,
            vz,
        );
        player.survival.world_actions.push(
            crate::state::mob::world_action::WorldAction::Particles(Box::new(packet)),
        );
    }
}

/// `WitherRoseBlock.entityInside`: the wither effect.
#[inline]
fn wither_rose(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    // `WitherRoseBlock.entityInside`.
    let mut host = crate::state::context::PlayerHost {
        entity,
        player,
        env,
        players: &[],
        names: &[],
    };
    if crate::status::active::EffectHost::wants_effect_changes(&host) {
        crate::status::active::EffectHost::effects(&mut host)
            .set_cause(crate::event::codes::effect_cause::WITHER_ROSE);
    }
    crate::status::active::add(
        &mut host,
        hybrid_item::effect::EffectInstance::new(
            hybrid_item::effect::MobEffect::WITHER,
            40,
            0,
        ),
    );
    Game::sync_player(entity, player, env);
}

/// One step of the collected effects (`StepBasedCollector.applyAndClear`).
#[inline]
fn apply_step(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    step: &blocks::StepEffects,
    pos: Vec3,
) {
    if step.freeze {
        // `InsideBlockEffectType.FREEZE`.
        player.survival.in_powder_snow = true;
        if player_can_freeze(env.data, player) && !freeze::freeze_locked(entity) {
            let s = &mut player.survival;
            s.ticks_frozen = (s.ticks_frozen + 1).min(crate::contact_blocks::TICKS_TO_FREEZE);
        }
    }
    if step.clear_freeze && !freeze::freeze_locked(entity) {
        // `InsideBlockEffectType.CLEAR_FREEZE`.
        player.survival.ticks_frozen = 0;
    }
    if let Some(damage) = step.fire {
        // `BaseFireBlock.fireIgnite`, then the fire damage.
        let s = &mut player.survival;
        if s.fire_ticks < 0 {
            s.set_fire_ticks(s.fire_ticks + 1);
        } else {
            s.set_fire_ticks(s.fire_ticks + env.random.next_int_between(1, 3));
        }
        if s.fire_ticks >= 0 {
            let by = step.fire_pos.map_or(Combuster::Other, Combuster::Block);
            combust(entity, player, env, 160, by);
        }
        let source = DamageSource::of(env.types.in_fire);
        hurt(entity, player, env, source, damage);
    }
    if step.lava_blocks > 0 && !player.survival.is_dead_or_dying() {
        // `lavaIgnite`, then `lavaHurt`.
        let by = step.lava_pos.map_or(Combuster::Other, Combuster::Block);
        combust(entity, player, env, 300, by);
        let source = DamageSource::of(env.types.lava);
        if hurt(entity, player, env, source, 4.0) {
            // `lavaHurt`: the player's own random.
            let pitch = 2.0 + player.survival.random.next_float() * 0.4;
            let seed = crate::output::sound_seed(env.seeds);
            play_sound(
                env.out,
                None,
                pos,
                names::sound_event::ENTITY_GENERIC_BURN,
                SoundSource::Players,
                0.4,
                pitch,
                seed,
            );
        }
    }
    if let Some(snow) = step.melt_snow
        && player.survival.fire_ticks > 0
        && melt_snow_allowed(entity, player, env, snow)
    {
        // A burning player melts the powder snow (`runBefore(EXTINGUISH)`).
        player.survival.world_actions.push(
            crate::state::mob::world_action::WorldAction::DestroyBlock(snow, false),
        );
    }
    if step.extinguish {
        let s = &mut player.survival;
        s.fire_ticks = s.fire_ticks.min(0);
    }
}

/// Bukkit's `EntityChangeBlockEvent` of a burning player melting the powder snow at `snow`
/// (the world lent with it, [`event_world`]): whether it melts.
fn melt_snow_allowed(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    snow: BlockPos,
) -> bool {
    if !crate::hook_events::wants_change_block(env.hooks) {
        return true;
    }
    let uuid = entity.as_ref().uuid();
    event_world(env, entity, player, |hooks, world| {
        let air = hybrid_data::block::BlockState::AIR;
        crate::hook_events::change_block(
            hooks,
            world,
            (uuid, names::entity_type::PLAYER),
            snow,
            air,
        )
    })
}

/// `ServerPlayer.getKnownMovement`: the client's last move, or the vehicle's movement of a
/// passenger that does not steer it.
fn known_movement(player: &PlayerData) -> Vec3 {
    let m = &player.connection.movement;
    m.vehicle_movement.unwrap_or(m.known_movement)
}

/// `Entity.applyEffectsFromBlocks` at the player's position: the floor it stands on (magma),
/// fire and lava inside its box, water and rain putting the fire out.
/// `makeStuckInBlock` of a player by the `entityInside` of cobwebs, sweet berry bushes and
/// powder snow its feet are in: the multiplier that slows its next move.
struct StuckIn {
    /// `WebBlock.entityInside`: Weaving halves the slowdown.
    web: Vec3,
    /// `PowderSnowBlock.entityInside`: only the powder snow the feet are in.
    feet_in_snow: bool,
}

impl StuckIn {
    fn new(player: &PlayerData, env: &Env<'_>, pos: Vec3) -> Self {
        let weaving = player
            .survival
            .effects
            .has(hybrid_item::effect::MobEffect::WEAVING);
        Self {
            web: if weaving {
                Vec3::new(0.5, 0.25, 0.5)
            } else {
                Vec3::new(0.25, f64::from(0.05_f32), 0.25)
            },
            feet_in_snow: env
                .blocks
                .block_state(BlockPos::containing(pos.x, pos.y, pos.z))
                .is_some_and(|s| s.block() == hybrid_data::block::ids::POWDER_SNOW),
        }
    }

    /// The multiplier of `block`, if it makes the player stuck.
    fn of(&self, block: hybrid_data::block::BlockId) -> Option<Vec3> {
        use hybrid_data::block::ids;
        if block == ids::COBWEB {
            Some(self.web)
        } else if block == ids::SWEET_BERRY_BUSH {
            Some(Vec3::new(f64::from(0.8_f32), 0.75, f64::from(0.8_f32)))
        } else if block == ids::POWDER_SNOW && self.feet_in_snow {
            Some(Vec3::new(f64::from(0.9_f32), 1.5, f64::from(0.9_f32)))
        } else {
            None
        }
    }
}

pub(super) fn apply_block_effects(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) {
    let e = entity.as_ref();
    // Where the server's own step took the player (`ServerPlayer.doTick` puts it back to its
    // client's position only after the tick).
    let step = player.survival.server_step;
    let pos = e.pos() + step;
    let id = e.id();
    let row = usize::try_from(e.kind_row()).unwrap_or(usize::MAX);
    let flags = e.flags();
    let aabb = e.aabb().offset(step.x, step.y, step.z);
    let dims = e.dims();
    if flags.contains(EntityFlags::ON_GROUND) {
        step_on_floor(entity, player, env, (pos, id, flags));
    }
    let was_on_fire = player.survival.fire_ticks > 0;
    let was_freezing = player.survival.ticks_frozen > 0;
    let previous = player.survival.fire_ticks;
    // The moves of the player's packets and of the server's own simulation, then the way to
    // where the player is now (`applyEffectsFromBlocks`).
    let mut path = std::mem::take(&mut player.connection.movement.path);
    crate::survival::inside::finish(&mut path, pos, pos);
    let mut honey = Vec::new();
    let mut bubbles = Vec::new();
    // `PowderSnowBlock.entityInside` runs once per powder snow block: their heights.
    let mut snow_ys = Vec::new();
    // The last block on the way that makes the player stuck slows its next move.
    let stuck_in = StuckIn::new(player, env, pos);
    let mut stuck = None;
    // `Player.onInsideBlock`: `enter_block` for every block the box is inside on its way.
    let enter_block = crate::state::advancements::trigger::TriggerKind::ENTER_BLOCK;
    let listens = player.advancements.listens(enter_block);
    let mut entered = Vec::new();
    let (access, facts, data) = (env.blocks, env.facts, env.data);
    let mut reset_fall = false;
    let each = |cell: &crate::survival::inside::Cell| {
        reset_fall |=
            cell.clips_block && Game::in_block_tag(data, cell.state, FALL_DAMAGE_RESETTING);
        if listens && cell.in_block {
            entered.push(cell.state);
        }
        stuck = stuck_in.of(cell.state.block()).or(stuck);
        if cell.state.block() == hybrid_data::block::ids::HONEY_BLOCK {
            honey.push((cell.pos, cell.state));
        } else if cell.state.block() == hybrid_data::block::ids::BUBBLE_COLUMN && cell.precise {
            bubbles.push(cell.pos);
        } else if cell.state.block() == hybrid_data::block::ids::POWDER_SNOW {
            snow_ys.push(cell.pos.y);
        }
    };
    let fast_fall = player.survival.fall_distance > 2.5;
    let ahead = env
        .ahead
        .get(row)
        .and_then(|a| a.inside.get(access, dims, fast_fall, &path));
    let way = (dims, fast_fall);
    let inside_block =
        crate::gameplay_actions::kind_of(crate::gameplay_actions::action::INSIDE_BLOCK);
    let inside = if env.hooks.wants(inside_block) {
        // Paper's `EntityInsideBlockEvent` per cell, the world lent once for the whole walk
        // ([`event_world`]).
        let uuid = entity.as_ref().uuid();
        event_world(env, entity, player, |hooks, world| {
            let player_type = names::entity_type::PLAYER;
            let veto = crate::gameplay_actions::inside_veto(hooks, world, uuid, player_type);
            blocks::inside_walk(access, facts, way, &path, ahead, veto, each)
        })
    } else {
        let veto: Option<fn(&crate::survival::inside::Cell) -> bool> = None;
        blocks::inside_walk(access, facts, way, &path, ahead, veto, each)
    };
    player.survival.water_touched_while_moving |= inside.water_visited;
    // `BubbleColumnBlock.entityInside` of a player that does not fly: the particles at the
    // top of the column (the drag is the client's), the fall distance reset inside it.
    if !player.survival.flying {
        for column in bubbles {
            let above = env
                .blocks
                .block_state(BlockPos::new(column.x, column.y + 1, column.z))
                .unwrap_or(hybrid_data::block::BlockState::AIR);
            if above.collision_shape().is_empty() && above.fluid_state().is_empty() {
                player.survival.world_actions.push(
                    crate::state::mob::world_action::WorldAction::BubbleColumnParticles(column),
                );
            } else {
                reset_fall = true;
            }
        }
    }
    if reset_fall {
        reset_fall_distance(player);
    }
    for state in entered {
        player
            .advancements
            .trigger(crate::state::advancements::trigger::Event::EnterBlock(
                state,
            ));
    }
    path.clear();
    player.connection.movement.path = path;
    for cell in honey {
        honey_slide(entity, player, env, cell, pos);
    }
    // `Player.makeStuckInBlock`: the fall so far does not count, unless flying.
    if let Some(stuck) = stuck
        && !player.survival.flying
    {
        if !reset_fall {
            reset_fall_distance(player);
        }
        player.connection.movement.stuck = stuck;
    }
    if inside.powder_snow.is_some() && stuck_in.feet_in_snow {
        snowflakes(player, env, pos, &snow_ys);
    }
    // The `entityInside` effects that act at once.
    if inside.cactus {
        let source = DamageSource::of(env.types.cactus);
        hurt(entity, player, env, source, 1.0);
    }
    if inside.berry_bush == Some(true) {
        // `SweetBerryBushBlock.entityInside`: the client reports the player's movement
        // (`getKnownMovement`), a passenger's vehicle its own.
        let moved = known_movement(player);
        if moved.x * moved.x + moved.z * moved.z > 0.0
            && (moved.x.abs() >= f64::from(0.003_f32) || moved.z.abs() >= f64::from(0.003_f32))
        {
            let source = DamageSource::of(env.types.sweet_berry_bush);
            hurt(entity, player, env, source, 1.0);
        }
    }
    if let Some(damage) = inside.campfire {
        let source = DamageSource::of(env.types.campfire);
        hurt(entity, player, env, source, damage);
    }
    if inside.wither_rose
        && env.difficulty != Difficulty::Peaceful
        && !player.survival.abilities.invulnerable
        && !is_invulnerable_to(player, env, env.types.wither)
    {
        wither_rose(entity, player, env);
    }
    // The collected effects, step by step (`StepBasedCollector.applyAndClear`).
    for step in inside.steps() {
        apply_step(entity, player, env, step, pos);
    }
    let raining = (env.raining_at)(block_pos(pos))
        || (env.raining_at)(BlockPos::new(
            hybrid_base::math::floor(pos.x),
            hybrid_base::math::floor(aabb.max_y),
            hybrid_base::math::floor(pos.z),
        ));
    if raining {
        let s = &mut player.survival;
        s.fire_ticks = s.fire_ticks.min(0);
    }
    if was_on_fire && player.survival.fire_ticks <= 0
        || was_freezing && player.survival.ticks_frozen <= 0
    {
        extinguish_sound(player, env, id, pos);
    }
    let ignited = player.survival.fire_ticks > previous;
    let s = &mut player.survival;
    if s.fire_ticks <= 0 && !ignited {
        s.fire_ticks = -FIRE_IMMUNE_TICKS;
    }
}

fn extinguish_sound(player: &mut PlayerData, env: &mut Env<'_>, id: EntityId, pos: Vec3) {
    if player.survival.extinguish_sound_cooldown != 0 {
        return;
    }
    player.survival.extinguish_sound_cooldown = 20;
    // `playEntityOnFireExtinguishedSound`: the player's own random.
    let r = &mut player.survival.random;
    let pitch = 1.6 + (r.next_float() - r.next_float()) * 0.4;
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(
        env.out,
        Some(id),
        pos,
        names::sound_event::ENTITY_GENERIC_EXTINGUISH_FIRE,
        SoundSource::Players,
        0.7,
        pitch,
        seed,
    );
}

/// `igniteForTicks` behind Bukkit's `EntityCombustEvent` (`by`; the world lent with the
/// player, [`event_world`]).
fn combust(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    ticks: i32,
    by: Combuster,
) {
    let ticks = if crate::hook_events::wants_combust(env.hooks) {
        let me = (entity.as_ref().uuid(), names::entity_type::PLAYER);
        event_world(env, entity, player, |hooks, world| {
            crate::hook_events::combust_ticks(hooks, world, me, ticks, by)
        })
    } else {
        Some(ticks)
    };
    if let Some(ticks) = ticks {
        ignite_for_ticks(env.data, player, ticks);
    }
}

/// `igniteForTicks`.
fn ignite_for_ticks(
    data: Option<&hybrid_gamedata::GameData>,
    player: &mut PlayerData,
    ticks: i32,
) {
    let burning =
        Game::equipment_attribute(data, &player.inventory, names::attribute::BURNING_TIME, 1.0);
    let ticks = Game::burning_ticks(ticks, burning);
    let s = &mut player.survival;
    if s.fire_ticks < ticks {
        s.set_fire_ticks(ticks);
    }
    // `clearFreeze`.
    s.ticks_frozen = 0;
}

/// `Entity.thunderHit`: one more fire tick, eight seconds of fire when that reached zero, and
/// the lightning damage.
pub fn thunder_hit(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    bolt: u128,
) {
    let s = &mut player.survival;
    s.set_fire_ticks(s.fire_ticks.saturating_add(1));
    if s.fire_ticks == 0 {
        combust(entity, player, env, 160, Combuster::Entity(bolt));
    }
    let source = DamageSource::of(env.types.lightning_bolt);
    hurt(entity, player, env, source, 5.0);
}
