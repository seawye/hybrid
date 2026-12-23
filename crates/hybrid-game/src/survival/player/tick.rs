//! The survival tick of a player: swinging, the base tick, the AI step and the end of the tick.

use crate::actions::{
    EffectActions, ElytraActions, Game, LocationEffects, MobLiving, PortalActions, TridentActions,
};

use super::client_travel::client_motion;
#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// What the world must do with a player after its tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickResult {
    /// Nothing.
    Alive,
    /// The death animation is over: remove the entity (`remove(KILLED)`); the player waits
    /// for its respawn.
    Remove,
    /// The player goes through a portal now (`handlePortal`): the portal and the block it
    /// entered.
    Portal(crate::state::portal::PortalKind, BlockPos),
    /// The player entered the End's exit portal for the first time: the credits roll
    /// (`showEndCredits`), the entity leaves the world and the player respawns when they end.
    Credits,
}

/// `LivingEntity.swing`'s `swingState.startIfAble` with `getModifiedSwingDuration`: refused
/// while a swing is in its first half; returns whether the swing starts (and is sent).
pub fn start_swing(s: &mut Survival, duration: i32) -> bool {
    if let Some((ticks, current)) = s.swing
        && ticks > 0
        && ticks <= current / 2
    {
        return false;
    }
    let duration = if s.effects.has_dig_speed() {
        duration - (1 + s.effects.dig_speed_amplification())
    } else if let Some(fatigue) = s
        .effects
        .amplifier(hybrid_item::effect::MobEffect::MINING_FATIGUE)
    {
        duration + (1 + fatigue) * 2
    } else {
        duration
    };
    s.swing = Some((0, duration));
    true
}

/// `ServerPlayer.tick`'s survival part (once per world tick, with the entities).
pub fn tick_entity(player: &mut PlayerData) {
    let s = &mut player.survival;
    if s.damage_cooldown > 0 {
        s.damage_cooldown -= 1;
    }
    // `SwingState.tick`.
    if let Some((ticks, duration)) = s.swing {
        s.swing = (ticks <= duration).then_some((ticks.saturating_add(1), duration));
    }
    if s.take_xp_delay > 0 {
        s.take_xp_delay -= 1;
    }
}

/// `ServerPlayer.doTick`: `Player.tick` (base tick: fluids, fire, void, suffocation, air,
/// death, effects; `aiStep`: regeneration and block effects), the food tick and the health
/// and experience packets. Without `updatingUsingItem`, which needs the other entities: the
/// worlds run [`do_tick_base`], [`crate::player::using::tick`], [`do_tick_ai`] and
/// [`do_tick_end`] themselves.
#[allow(
    dead_code,
    reason = "the whole tick in one place, as the parts describe it; the worlds run the parts"
)]
pub fn do_tick(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) -> TickResult {
    match do_tick_base(entity, player, env) {
        std::ops::ControlFlow::Break(result) => result,
        std::ops::ControlFlow::Continue(result) => {
            let result = do_tick_ai(entity, player, env, result, &[]);
            do_tick_end(entity, player, env, result, false)
        }
    }
}

/// [`do_tick`] up to the end of the base tick (`LivingEntity.baseTick` with `tickEffects`):
/// `Break` when the tick ends early. `updatingUsingItem` follows
/// ([`crate::player::using::tick`]), then [`do_tick_ai`].
pub fn do_tick_base(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) -> std::ops::ControlFlow<TickResult, TickResult> {
    use std::ops::ControlFlow::{Break, Continue};
    let abilities = player.survival.abilities;
    if player.survival.portal.won_game {
        // Removed from the world while the credits roll.
        return Break(TickResult::Alive);
    }
    player.survival.tick_count = player.survival.tick_count.wrapping_add(1);
    // `Entity.baseTick`: `computeSpeed`.
    {
        let pos = entity.as_ref().pos();
        let s = &mut player.survival;
        s.known_speed = pos - s.last_known_pos.unwrap_or(pos);
        s.last_known_pos = Some(pos);
    }
    // Then `handlePortal` (`canUsePortal(false)`: alive and riding
    // nothing; a vehicle takes its riders along).
    let can_use_portal = !player.survival.is_dead_or_dying()
        && !entity.as_ref().flags().contains(EntityFlags::PASSENGER);
    let portal_delay = |kind| match kind {
        crate::state::portal::PortalKind::Nether => env
            .rules
            .get(if abilities.invulnerable {
                Rule::PLAYERS_NETHER_PORTAL_CREATIVE_DELAY
            } else {
                Rule::PLAYERS_NETHER_PORTAL_DEFAULT_DELAY
            })
            .max(0),
        _ => 0,
    };
    if let Some((kind, entry)) = player.survival.portal.handle(
        can_use_portal,
        portal_delay,
        player.connection.movement.is_changing_dimension(),
    ) {
        let (uuid, at) = (entity.as_ref().uuid(), entity.as_ref().pos());
        // The world lent with the event ([`event_world`]).
        let slot = crate::hooks::EventKind::EntityPortalReady;
        if event_world_if(env, entity, player, slot, true, |hooks, world| {
            Game::portal_ready(hooks, world, uuid, kind, entry, at)
        }) {
            return Break(TickResult::Portal(kind, entry));
        }
    }
    Continue(base_tick_after_portal(entity, player, env))
}

/// The stuck arrows and stingers of `LivingEntity.tick`: a falling arrow goes through
/// `setArrowCount` and its event (the world lent to it, [`event_world`]).
fn tick_arrows(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let mut changed = false;
    if let Some(new) = player.survival.arrows.tick_arrows() {
        let old = player.survival.arrows.count;
        let kind =
            crate::gameplay_actions::kind_of(crate::gameplay_actions::action::ARROW_BODY_COUNT);
        let uuid = entity.as_ref().uuid();
        let new = event_world_if(env, entity, player, kind, Some(new), |hooks, world| {
            let who = (uuid, names::entity_type::PLAYER);
            crate::gameplay_actions::arrow_body_count(hooks, world, who, old, new)
        });
        changed |= player.survival.arrows.set_arrows(new);
    }
    changed |= player.survival.arrows.tick_stingers();
    if changed {
        entity.mark_data_dirty();
    }
}

/// The base tick of a player whose portal took it to another world (`TickResult::Portal`),
/// run where it arrived: Vanilla teleports inside `handlePortal` and the tick goes on in the
/// new world ([`crate::player::using::tick`], [`do_tick_ai`] and [`do_tick_end`] follow).
pub fn base_tick_after_portal(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) -> TickResult {
    let spectator = player.game_mode == GameMode::Spectator;
    let abilities = player.survival.abilities;
    let mut result = TickResult::Alive;
    let id = entity.as_ref().id();
    sprint_particle(entity, player, env, spectator);
    player.survival.extinguish_sound_cooldown =
        player.survival.extinguish_sound_cooldown.saturating_sub(1);
    player.survival.in_powder_snow = false;
    update_fluids(entity, player, env);
    update_swimming(entity, player, env);
    {
        let s = &mut player.survival;
        if s.fire_ticks > 0 {
            let in_lava = !s.first_tick && s.fluids.in_lava();
            if s.fire_ticks % 20 == 0 && !in_lava {
                let source = DamageSource::of(env.types.on_fire);
                hurt(entity, player, env, source, 1.0);
            }
            let ticks = player.survival.fire_ticks - 1;
            player.survival.set_fire_ticks(ticks);
        }
    }
    {
        let s = &mut player.survival;
        if !s.first_tick && s.fluids.in_lava() {
            s.fall_distance *= 0.5;
        }
    }
    let y = entity.as_ref().pos().y;
    if let Some(amount) = env.void_damage.damage_at(y, env.min_y) {
        // `LivingEntity.onBelowWorld`.
        let source = DamageSource::of(env.types.out_of_world);
        hurt(entity, player, env, source, amount);
    }
    let on_fire = player.survival.fire_ticks > 0;
    entity.set_flags(EntityFlags::ON_FIRE, on_fire);
    player.survival.first_tick = false;
    // `LivingEntity.baseTick`.
    let alive = !player.survival.is_dead_or_dying();
    if alive {
        let pos = entity.as_ref().pos();
        let dims = entity.as_ref().dims();
        let eye = pos.y + player_eye(entity.as_ref().pose(), player);
        let eye = Vec3::new(pos.x, eye, pos.z);
        if !spectator && blocks::is_in_wall(env.blocks, env.facts, eye, dims.width) {
            let source = DamageSource::of(env.types.in_wall);
            hurt(entity, player, env, source, 1.0);
        } else if let Some(amount) = env
            .border
            .and_then(|b| b.damage(pos.x, pos.z, f64::from(dims.width) / 2.0))
        {
            let source = DamageSource::of(env.types.outside_border);
            hurt(entity, player, env, source, amount);
        }
        let eye_in_water = player.survival.fluids.eye_in_water
            && !env
                .blocks
                .block_state(block_pos(eye))
                .is_some_and(|s| env.facts.is_bubble_column(s));
        let max_air = player.survival.max_air.unwrap_or(MAX_AIR);
        if eye_in_water {
            if !abilities.invulnerable && !player.survival.effects.has_water_breathing() {
                let air = air::decrease(env.data, player, player.survival.air);
                set_air(entity, player, env, air);
                if player.survival.air <= -20 {
                    set_air(entity, player, env, 0);
                    env.out.push(Effect::Tracking {
                        entity: id,
                        with_self: true,
                        packet: SharedPacket::of(&EntityEvent {
                            entity_id: entity.as_ref().network_id().0,
                            event: entity_event::DROWN_PARTICLES,
                        }),
                    });
                    let source = DamageSource::of(env.types.drown);
                    hurt(entity, player, env, source, 2.0);
                }
            } else if player.survival.air < max_air && player.survival.effects.refills_air() {
                let air = (player.survival.air + 4).min(max_air);
                set_air(entity, player, env, air);
            }
        } else if player.survival.air < max_air {
            let air = (player.survival.air + 4).min(max_air);
            set_air(entity, player, env, air);
        }
        // `EnchantmentHelper.tickEffects` and `onChangedBlock` (Frost Walker, Soul Speed).
        if Game::base_tick(entity, player, env) {
            player.survival.equipment_dirty = true;
        }
    }
    {
        let s = &mut player.survival;
        if s.hurt_time > 0 {
            s.hurt_time -= 1;
        }
    }
    tick_arrows(entity, player, env);
    if player.survival.is_dead_or_dying() {
        // `tickDeath`.
        let s = &mut player.survival;
        s.death_time += 1;
        if s.death_time >= 20 && !s.removed {
            s.removed = true;
            // `remove(KILLED)` → `triggerOnDeathMobEffects`.
            if !s.effects.is_empty() {
                let cramming = env.rules.get(crate::rules::Rule::MAX_ENTITY_CRAMMING);
                s.world_actions.push(
                    crate::state::mob::world_action::WorldAction::PlayerDeathEffects(id, cramming),
                );
            }
            env.out.push(Effect::Tracking {
                entity: id,
                with_self: true,
                packet: SharedPacket::of(&EntityEvent {
                    entity_id: entity.as_ref().network_id().0,
                    event: entity_event::POOF,
                }),
            });
            result = TickResult::Remove;
        }
    }
    {
        // `baseTick`: `lastHurtByPlayer` is forgotten after 100 ticks (`lastHurtByMob` before
        // the tick, where its world is at hand: `forget_last_hurt_by_mob`).
        let s = &mut player.survival;
        s.last_hurt_by_player = match s.last_hurt_by_player {
            Some((by, time)) if time > 0 => Some((by, time - 1)),
            _ => None,
        };
        // `LivingEntity.tick`: every 20 ticks.
        if s.tick_count.wrapping_rem(20) == 0 {
            let alive = s.health > 0.0;
            let left = s.combat.recheck_status(s.tick_count, alive);
            combat_packets(
                env,
                id,
                combat::CombatChange {
                    left,
                    entered: false,
                },
            );
        }
    }
    // `tickEffects`, with the effect packets, flags and attributes.
    Game::tick_player(entity, player, env);
    result
}

/// [`do_tick`] from `Player.aiStep` to its end (without its `pushEntities` and `touch`, which
/// need the other entities), after [`do_tick_base`] and the item in use.
pub fn do_tick_ai(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    mut result: TickResult,
    solid: &[hybrid_base::Aabb],
) -> TickResult {
    // `LivingEntity.tick`: `if (!isRemoved()) aiStep()`: a dead player `tickDeath` removed
    // neither moves, pushes nor touches anything while its connection still ticks it.
    if player.survival.removed {
        return result;
    }
    let spectator = player.game_mode == GameMode::Spectator;
    {
        // `Player.aiStep`: flying (not riding) resets the fall distance; Slow Falling and
        // Levitation do too (`LivingEntity.aiStep`).
        let s = &mut player.survival;
        let riding = entity.as_ref().flags().contains(EntityFlags::PASSENGER);
        if (s.flying && !riding && player.connection.paper.flying_spares_falls())
            || s.effects.has(hybrid_item::effect::MobEffect::SLOW_FALLING)
            || s.effects.has(hybrid_item::effect::MobEffect::LEVITATION)
        {
            reset_fall_distance(player);
        }
    }
    // `Player.aiStep`: peaceful regeneration (`ServerPlayer.tickRegeneration`).
    if env.difficulty == Difficulty::Peaceful && env.rules.bool(Rule::NATURAL_HEALTH_REGENERATION) {
        if player.survival.tick_count % 20 == 0 {
            if player.survival.is_hurt()
                && let Some(amount) = regain(
                    entity,
                    player,
                    env,
                    1.0,
                    (crate::hook_events::regain_reason::REGEN, false),
                )
            {
                heal(entity, player, amount);
            }
            let food = &mut player.survival.food;
            if food.saturation < 20.0 {
                food.saturation += 1.0;
            }
        }
        let s = &mut player.survival;
        if s.food.needs_food() && s.tick_count % 10 == 0 {
            s.food.food_level += 1;
        }
    }
    if entity.as_ref().flags().contains(EntityFlags::FALL_FLYING) {
        Game::update_fall_flying(entity, player, env);
    }
    let before_travel = entity.as_ref().aabb();
    player.survival.touch_height = entity.as_ref().dims().height;
    player.survival.server_step = Vec3::ZERO;
    // `Player.tick`: a passenger is never on the ground.
    if entity.as_ref().flags().contains(EntityFlags::PASSENGER) {
        entity.set_flags(EntityFlags::ON_GROUND, false);
        player.survival.supporting = crate::state::motion::SupportingBlock::default();
        reset_fall_distance(player);
    }
    if result == TickResult::Alive {
        if player.survival.simulate_movement {
            if entity.as_ref().flags().contains(EntityFlags::PASSENGER) {
                // `rideTick`: no motion of its own; the vehicle positions it
                // (`positionRider`) and `LivingEntity.rideTick` resets the fall distance.
                entity.set_velocity(Vec3::ZERO);
            } else {
                simulate_travel(entity, player, env);
            }
        } else {
            let climbing = handle_on_climbable(entity, player, env);
            // A cobweb slows the move (unless a move packet took the multiplier first) and
            // stops the motion: the travel after it starts from none.
            let stuck = player.connection.movement.take_stuck();
            let velocity = super::travel::travel_velocity(&entity.as_ref(), player, env.blocks);
            let motion = client_motion(&entity.as_ref(), player, climbing, stuck, velocity);
            let edge_fall = super::client_travel::edge_fall(entity.as_ref().flags(), player);
            let (step, vertical) = server_step(
                entity,
                env,
                solid,
                motion.delta,
                edge_fall,
                player.survival.fall_distance > 2.5,
            );
            if stuck.is_some()
                || motion.gliding
                || entity.as_ref().flags().contains(EntityFlags::SWIMMING)
            {
                entity.set_velocity(motion.velocity);
            }
            player.survival.server_step = step;
            player.survival.at_server_step = true;
            // `Entity.move` replaces the client's `horizontalCollision` (`noPhysics`: none).
            player.survival.horizontal_collision = (vertical.x || vertical.z) && !spectator;
            // Its way counts for the block effects of the tick like the moves of the packets
            // (a spectator's `noPhysics` move records none).
            if let Some(way) = vertical.way
                && !spectator
            {
                crate::survival::inside::record(&mut player.connection.movement.path, way);
            }
            // The friction of the travel comes from the supporting block before the move.
            let support_before = player.survival.supporting;
            // `Entity.move` → `setOnGroundWithMovement(verticalCollisionBelow)` when it moved
            // vertically: the server's own move lands the player, or lifts it off the ground,
            // until its client's next move says otherwise (a spectator has `noPhysics`).
            if vertical.moved && !spectator {
                let at = entity.as_ref().pos() + step;
                check_supporting(
                    entity,
                    player,
                    env,
                    vertical.below,
                    at,
                    Some(vertical.collided),
                );
            }
            travel_motion(entity, player, env, vertical, motion, support_before);
            if vertical.moved && !spectator {
                entity.set_flags(EntityFlags::ON_GROUND, vertical.below);
            }
            // `verticalCollisionBelow` of that move (`noPhysics` clears it): the movement
            // packets read it as "stands on something" (`forceSendPlayerSupportBlocks`,
            // `clientIsFloating`).
            if vertical.moved || spectator {
                player.connection.movement.floating.player_below = vertical.below && !spectator;
            }
        }
    }
    // `autoSpinAttackTicks` count down after the travel (the hits are the world's:
    // [`crate::trident::check_spin_attack`]).
    if let Some(spin) = player.survival.spin_attack.as_mut() {
        spin.ticks -= 1;
        spin.swept = Game::minmax(before_travel, entity.as_ref().aabb());
        spin.horizontal_collision = player.survival.horizontal_collision;
    }
    if result == TickResult::Alive && !player.survival.is_dead_or_dying() {
        if !spectator {
            apply_block_effects(entity, player, env);
        }
        tick_freezing(entity, player, env);
        if enter_portals(entity, player, env) {
            result = TickResult::Credits;
        }
    }
    // Player.aiStep turns the head after travel. Earlier attacks still see the previous facing.
    let mut rot = entity.as_ref().rot();
    if rot.y_head_rot.to_bits() != rot.y_rot.to_bits() {
        rot.y_head_rot = rot.y_rot;
        entity.set_rot(rot);
    }
    result
}

/// The reset of `attackStrengthTicker` in `Player.tick` when another item is in the main hand
/// than at the last tick. A world that picks up items after [`do_tick_end`] asks again after
/// them: Vanilla touches them in `aiStep`, before this.
pub fn main_hand_changed(player: &mut PlayerData) {
    let main_hand = player.inventory.selected_item().item;
    let s = &mut player.survival;
    if main_hand != s.last_main_hand_item {
        (s.attack_ticker, s.last_main_hand_item) = (0, main_hand);
    }
}

/// [`do_tick`] after `Player.aiStep`: the body turn, the food tick and the health packets.
/// `plugin_riptide`: a plugin set the riptide flag (`setRiptiding`), which the pose follows.
pub fn do_tick_end(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    result: TickResult,
    plugin_riptide: bool,
) -> TickResult {
    body::tick_head_turn(entity, &mut player.survival);
    Game::count_fall_fly_ticks(entity, player);
    if player.survival.impulse_grace > 0 {
        player.survival.impulse_grace -= 1;
    }
    // `Player.tick` after `aiStep` (the riptide hit): `attackStrengthTicker`, reset when
    // another item comes into the main hand.
    player.survival.attack_ticker = player.survival.attack_ticker.saturating_add(1);
    main_hand_changed(player);
    {
        let exempt = player.game_mode == GameMode::Spectator
            || entity.as_ref().flags().contains(EntityFlags::PASSENGER);
        let blocks = MoveBlocks(env.blocks, env.border);
        let scratch = &mut player.survival.pose_scratch;
        let row = usize::try_from(entity.as_ref().kind_row()).unwrap_or(usize::MAX);
        let ahead = env.ahead.get(row);
        // `Player.tick` fits the pose where the server's own step took the player;
        // `tickPlayer` puts it back to its client's position only afterwards.
        let step = player.survival.server_step;
        // `noCollision(player, box)` in the player's context: powder snow after a fall.
        let fast_fall = player.survival.fall_distance > 2.5;
        let snow = super::travel::snow_collision(player.survival.fall_distance);
        // `isAutoSpinAttack`: the living flag of a riptide spin or a plugin's `setRiptiding`.
        Game::update_player_pose(
            entity,
            player.survival.spin_attack.is_some() || plugin_riptide,
            player.survival.flying,
            exempt,
            crate::player_size::scale_of(&player.survival.effects.modifiers),
            &mut |pos, dims| {
                let pos = pos + step;
                let aabb = super::ahead::pose_box(pos, dims);
                ahead
                    .and_then(|a| a.fits(env.blocks, &aabb, fast_fall))
                    .unwrap_or_else(|| {
                        // Scaffolding at the feet lets it stand.
                        crate::physics::no_collision_in_context(
                            &blocks, &aabb, pos.y, snow, scratch,
                        )
                    })
            },
        );
    }
    player.survival.last_box = Some(entity.as_ref().aabb());
    // `FoodData.tick`, with Bukkit's `FoodLevelChangeEvent` for a point lost to exhaustion.
    exhaustion_events(entity, player, env);
    let s = &player.survival;
    // `FoodData.tick`'s fast regeneration (Paper's `isFastRegen`).
    let fast = s.food.saturation > 0.0 && s.food.food_level >= 20;
    let regen = env.rules.bool(Rule::NATURAL_HEALTH_REGENERATION);
    let (difficulty, is_hurt, health) = (env.difficulty, s.is_hurt(), s.health);
    // Vanilla's `FoodData.tick` adds the exhaustion directly; Paper's `causeFoodExhaustion`
    // skips invulnerable players (`hunger.invulnerable-heal-exhaustion`).
    let exhausts = env.invulnerable_heal_exhaustion || !s.abilities.invulnerable;
    let action = if crate::hook_events::wants_food(env.hooks) {
        // A copy ticks while the player's own data goes back for the event (its food as before).
        let mut food = player.survival.food.clone();
        let uuid = entity.as_ref().uuid();
        let action = food.tick_with(difficulty, regen, is_hurt, health, exhausts, &mut |level| {
            event_world(env, entity, player, |hooks, world| {
                crate::hook_events::food_level(hooks, world, uuid, level, None)
            })
        });
        player.survival.food = food;
        action
    } else {
        let food = &mut player.survival.food;
        food.tick_with(difficulty, regen, is_hurt, health, exhausts, &mut Some)
    };
    match action {
        FoodAction::None => {}
        FoodAction::Heal(amount) => {
            if let Some(amount) = regain(
                entity,
                player,
                env,
                amount,
                (crate::hook_events::regain_reason::SATIATED, fast),
            ) {
                heal(entity, player, amount);
            }
        }
        FoodAction::Starve => {
            let source = DamageSource::of(env.types.starve);
            hurt(entity, player, env, source, 1.0);
        }
    }
    // Bukkit's `PlayerLevelChangeEvent` in `doTick`.
    let s = &mut player.survival;
    if s.old_level == -1 {
        s.old_level = s.xp.level;
    }
    if s.old_level != s.xp.level {
        let (old, new) = (s.old_level, s.xp.level);
        s.old_level = new;
        let uuid = entity.as_ref().uuid();
        event_world(env, entity, player, |hooks, world| {
            crate::gameplay_events::level_change(hooks, world, uuid, old, new);
        });
    }
    // `ServerPlayer.doTick`'s time statistics.
    let stats = &mut player.stats;
    stats.award(custom::PLAY_TIME, 1);
    stats.award(custom::TOTAL_WORLD_TIME, 1);
    if player.survival.health > 0.0 {
        stats.award(custom::TIME_SINCE_DEATH, 1);
    }
    // `isDiscrete`: the sneak key is held.
    if entity.as_ref().flags().contains(EntityFlags::CROUCHING) {
        stats.award(custom::CROUCH_TIME, 1);
    }
    if player.survival.sleeping_pos.is_none() {
        stats.award(custom::TIME_SINCE_REST, 1);
    }
    let sink = std::sync::Arc::clone(&player.connection.sink);
    // `Player.tick`: the turtle helmet outside water, then the item cool-downs.
    if !player.survival.fluids.eye_in_water {
        let head = player.inventory.equipment(crate::item::EquipmentSlot::Head);
        if crate::item::item_id(head) == hybrid_data::item::ids::TURTLE_HELMET {
            let mut host = crate::state::context::PlayerHost {
                entity,
                player,
                env,
                players: &[],
                names: &[],
                attackers: None,
            };
            if crate::status::active::EffectHost::wants_effect_changes(&host) {
                crate::status::active::EffectHost::effects(&mut host)
                    .set_cause(crate::event::codes::effect_cause::TURTLE_HELMET);
            }
            crate::status::active::add(
                &mut host,
                hybrid_item::effect::EffectInstance::with_flags(
                    hybrid_item::effect::MobEffect::WATER_BREATHING,
                    200,
                    0,
                    false,
                    false,
                    true,
                ),
            );
            Game::sync_player(entity, player, env);
        }
    }
    player.survival.cooldowns.tick(sink.as_ref());
    player.survival.sync(sink.as_ref());
    // `DATA_TICKS_FROZEN`: the client's frost slowdown and overlay follow it.
    if player.survival.ticks_frozen != player.survival.synced_ticks_frozen {
        player.survival.synced_ticks_frozen = player.survival.ticks_frozen;
        entity.mark_data_dirty();
    }
    player.survival.at_server_step = false;
    result
}

/// `Entity.baseTick`: `canSpawnSprintParticle` → `spawnSprintParticle`. The particles are the
/// client's, but the server still draws their position from the player's random.
fn sprint_particle(
    entity: &EntityMut<'_>,
    player: &mut PlayerData,
    env: &Env<'_>,
    spectator: bool,
) {
    let flags = entity.as_ref().flags();
    let fluids = player.survival.fluids;
    // `isCrouching` is the pose: a sneak key pressed this tick changes it only at the end of
    // the tick (`updatePlayerPose`), after the particle.
    if !flags.contains(EntityFlags::SPRINTING)
        || entity.as_ref().pose() == Pose::Crouching
        || fluids.in_water()
        || fluids.in_lava()
        || spectator
        || player.survival.is_dead_or_dying()
    {
        return;
    }
    // `getOnPosLegacy()`: the supporting block's column 0.2 below the feet.
    let pos = entity.as_ref().pos();
    let at = super::travel::on_pos(env, player, pos, 0.2);
    let Some(state) = env.blocks.block_state(at) else {
        return;
    };
    if !Game::render_invisible(state) {
        let r = &mut player.survival.random;
        let _ = (r.next_double(), r.next_double());
    }
}
