//! Boats and rafts (`AbstractBoat`, `VehicleEntity`): placing them, their floating physics
//! while no player steers them, breaking them, and the rider positions. A player steers its
//! boat on its own client (`move_vehicle`, `paddle_boat`); the server only checks and applies
//! those moves (see [`crate::riding`]).

#![allow(
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::math::{ceil, floor};
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::property::DRAG;
use hybrid_data::entity::EntityTypeId;
use hybrid_data::names;
use hybrid_world::entity::{EntityFlags, EntityId, NetworkIds, NewEntity, Rotation};

use crate::item::ItemStack;
use crate::mob::{MobContext, is_water, physics};
use crate::output::Effect;
use crate::rules::Rule;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::damage::DamageSource;

mod item;
use crate::minecart::fire;
pub use item::{apply_stack_entity_data, use_boat_item};

pub use crate::state::vehicle::{BoatData, BoatKind, Status};

impl BoatKind {
    /// The boat kind of an entity type (`*_boat`, `*_chest_boat`, `*_raft`, `*_chest_raft`).
    pub fn of(kind: EntityTypeId) -> Option<BoatKind> {
        let name = kind.info().name;
        let raft = name.ends_with("_raft");
        if !raft && !name.ends_with("_boat") {
            return None;
        }
        Some(BoatKind {
            kind,
            raft,
            chest: name.ends_with("_chest_boat") || name.ends_with("_chest_raft"),
        })
    }

    /// The item it drops (`getDropItem`): the item of the same name.
    pub fn drop_item(self) -> Option<u16> {
        hybrid_data::registry::ITEM.id(self.kind.info().name)
    }

    /// `getMaxPassengers`.
    pub fn max_passengers(self) -> usize {
        if self.chest { 1 } else { 2 }
    }

    /// `rideHeight(dimensions)`.
    pub fn ride_height(self) -> f64 {
        let h = self.kind.info().height;
        f64::from(if self.raft { h * 0.888_888_9 } else { h / 3.0 })
    }

    /// `getSinglePassengerXOffset`: chest boats seat their rider forward.
    pub fn single_passenger_offset(self) -> f32 {
        if self.chest { 0.15 } else { 0.0 }
    }
}

impl BoatData {
    /// A new boat with its random seeded with `seed`.
    pub fn new(kind: BoatKind, seed: i64) -> BoatData {
        BoatData {
            kind,
            status: Status::Unset,
            old_status: Status::Unset,
            out_of_control_ticks: 0.0,
            delta_rotation: 0.0,
            water_level: 0.0,
            land_friction: 0.0,
            last_yd: 0.0,
            hurt_time: 0,
            hurt_dir: 1,
            damage: 0.0,
            paddles: (false, false),
            fall_distance: 0.0,
            custom_name: None,
            tick_count: 0,
            items: crate::state::cut::Tracked::new(if kind.chest {
                vec![ItemStack::EMPTY; 27]
            } else {
                Vec::new()
            }),
            loot_table: None.into(),
            paddle_positions: [0.0; 2],
            random: LegacyRandom::new(seed),
            bubble_time: 0,
            above_bubble_column: false,
            bubble_column_down: false,
            pending_leash: None,
            last_place: None,
            in_water: false,
            eye_in_water: false,
            fluid_tracked: false,
            in_lava: false,
            fire_ticks: 0,
            first_tick: true,
        }
    }
}

/// Adds a boat (`EntityType.create` + `setInitialPos`).
pub fn spawn_boat(
    ents: &mut Entities,
    network_ids: &NetworkIds,
    uuid: u128,
    pos: Vec3,
    y_rot: f32,
    data: BoatData,
) -> EntityId {
    let mut new = NewEntity::new(data.kind.kind, network_ids.next(), uuid, pos);
    new.rot = Rotation {
        y_rot,
        x_rot: 0.0,
        y_head_rot: y_rot,
    };
    let network_id = new.network_id.0;
    let id = ents.spawn_with(new, |kinds, id| kinds.boats.push(id, data));
    ents.by_network_id.insert(network_id, id);
    id
}

impl Entities {
    /// The boat data of an entity.
    #[inline]
    pub fn boat(&self, id: EntityId) -> Option<&BoatData> {
        let loc = self.store.loc(id)?;
        BoatKind::of(loc.kind)?;
        self.kinds.boats.get(loc.kind_row)
    }

    /// The boat data of an entity, mutably.
    #[inline]
    pub fn boat_mut(&mut self, id: EntityId) -> Option<&mut BoatData> {
        let loc = self.store.loc(id)?;
        BoatKind::of(loc.kind)?;
        let row = loc.kind_row;
        self.kinds.boats.get_mut(row)
    }
}

/// `FluidState.getHeight` of water at `pos`, `None` without water.
fn water_height(level: &Level, pos: BlockPos) -> Option<(f32, bool)> {
    let state = level.block(pos);
    if !is_water(state) {
        return None;
    }
    let above = level.block(BlockPos::new(pos.x, pos.y + 1, pos.z));
    let f = state.fluid_state();
    let h = if is_water(above) {
        1.0
    } else {
        f.info().own_height
    };
    Some((h, f.info().source))
}

/// `isUnderwater`.
fn underwater_status(level: &Level, aabb: &Aabb) -> Option<Status> {
    let max_y = aabb.max_y + 0.001;
    let (x0, x1) = (floor(aabb.min_x), ceil(aabb.max_x));
    let (y0, y1) = (floor(aabb.max_y), ceil(max_y));
    let (z0, z1) = (floor(aabb.min_z), ceil(aabb.max_z));
    let mut under = false;
    for x in x0..x1 {
        for y in y0..y1 {
            for z in z0..z1 {
                if let Some((h, source)) = water_height(level, BlockPos::new(x, y, z))
                    && max_y < f64::from(y) + f64::from(h)
                {
                    if !source {
                        return Some(Status::UnderFlowingWater);
                    }
                    under = true;
                }
            }
        }
    }
    under.then_some(Status::UnderWater)
}

/// `checkInWater`: sets the water level.
fn check_in_water(level: &Level, aabb: &Aabb, b: &mut BoatData) -> bool {
    let (x0, x1) = (floor(aabb.min_x), ceil(aabb.max_x));
    let (y0, y1) = (floor(aabb.min_y), ceil(aabb.min_y + 0.001));
    let (z0, z1) = (floor(aabb.min_z), ceil(aabb.max_z));
    let mut in_water = false;
    b.water_level = -f64::MAX;
    for x in x0..x1 {
        for y in y0..y1 {
            for z in z0..z1 {
                if let Some((h, _)) = water_height(level, BlockPos::new(x, y, z)) {
                    let height = f64::from(y as f32 + h);
                    b.water_level = b.water_level.max(height);
                    in_water |= aabb.min_y < height;
                }
            }
        }
    }
    in_water
}

/// `getGroundFriction`: the mean friction of the blocks under the boat.
fn ground_friction(level: &Level, aabb: &Aabb) -> f32 {
    let bx = Aabb::new(
        aabb.min_x,
        aabb.min_y - 0.001,
        aabb.min_z,
        aabb.max_x,
        aabb.min_y,
        aabb.max_z,
    );
    let (x0, x1) = (floor(bx.min_x) - 1, ceil(bx.max_x) + 1);
    let (y0, y1) = (floor(bx.min_y) - 1, ceil(bx.max_y) + 1);
    let (z0, z1) = (floor(bx.min_z) - 1, ceil(bx.max_z) + 1);
    let lily = hybrid_data::block::ids::LILY_PAD;
    let mut friction = 0.0;
    let mut count = 0;
    let mut moved = Vec::new();
    for x in x0..x1 {
        for z in z0..z1 {
            let edges = i32::from(x == x0 || x == x1 - 1) + i32::from(z == z0 || z == z1 - 1);
            if edges == 2 {
                continue;
            }
            for y in y0..y1 {
                if edges > 0 && (y == y0 || y == y1 - 1) {
                    continue;
                }
                let pos = BlockPos::new(x, y, z);
                let state = level.block(pos);
                if state.block() == lily {
                    continue;
                }
                let (ox, oy, oz) = (f64::from(x), f64::from(y), f64::from(z));
                let offset = crate::mob::physics::collision_offset(state, x, z);
                let shape =
                    crate::mob::physics::moved_shape(state.collision_shape(), offset, &mut moved);
                let hit = shape.iter().any(|b| {
                    Aabb::new(
                        ox + b[0],
                        oy + b[1],
                        oz + b[2],
                        ox + b[3],
                        oy + b[4],
                        oz + b[5],
                    )
                    .intersects(&bx)
                });
                if hit {
                    friction += state.block().info().friction;
                    count += 1;
                }
            }
        }
    }

    friction / count as f32
}

/// `getWaterLevelAbove`.
fn water_level_above(level: &Level, aabb: &Aabb, last_yd: f64) -> f32 {
    let (x0, x1) = (floor(aabb.min_x), ceil(aabb.max_x));
    let (y0, y1) = (floor(aabb.max_y), ceil(aabb.max_y - last_yd));
    let (z0, z1) = (floor(aabb.min_z), ceil(aabb.max_z));
    'outer: for y in y0..y1 {
        let mut height = 0.0_f32;
        for x in x0..x1 {
            for z in z0..z1 {
                if let Some((h, _)) = water_height(level, BlockPos::new(x, y, z)) {
                    height = height.max(h);
                }
                if height >= 1.0 {
                    continue 'outer;
                }
            }
        }
        if height < 1.0 {
            return y as f32 + height;
        }
    }

    (y1 + 1) as f32
}

/// `getStatus`.
fn status(level: &Level, aabb: &Aabb, b: &mut BoatData) -> Status {
    if let Some(s) = underwater_status(level, aabb) {
        b.water_level = aabb.max_y;
        return s;
    }
    if check_in_water(level, aabb, b) {
        return Status::InWater;
    }
    let f = ground_friction(level, aabb);
    if f > 0.0 {
        b.land_friction = f;
        Status::OnLand
    } else {
        Status::InAir
    }
}

/// Whether a player controls the boat (`getControllingPassenger() instanceof Player`).
pub fn player_controlled(ents: &Entities, id: EntityId) -> bool {
    ents.passengers_of(id)
        .first()
        .is_some_and(|&p| ents.player(p).is_some())
}

/// `Entity.updateFluidInteraction` of a boat in `baseTick`: whether it touches water and has
/// its eyes in it, the splash of falling into water (`doWaterSplashEffect`: the speed of the
/// controlling passenger if there is one, draws from the boat's random) and the push of
/// flowing water and lava (`applyCurrentsTo`).
fn update_fluids(level: &Level, ents: &mut Entities, env: &mut Env<'_>, id: EntityId) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let (pos, velocity) = (e.pos(), e.velocity());
    let info = e.kind().info();
    let eye = pos + Vec3::new(0.0, f64::from(info.eye_height), 0.0);
    let (contact, currents) = crate::mob::living::fluid_currents(level, env.facts, e.aabb(), eye);
    // `AbstractBoat.getControllingPassenger`: the first passenger if it is living.
    let rider = ents
        .passengers_of(id)
        .first()
        .and_then(|&p| ents.store.get(p))
        .filter(|p| p.kind().is_living())
        .map(|p| p.velocity());
    let Some(b) = ents.boat_mut(id) else {
        return;
    };
    let splash = (contact.in_water() && !b.in_water && !b.first_tick).then(|| {
        let (v, modifier) = rider.map_or((velocity, 0.2), |v| (v, 0.9));
        crate::mob::living::water_splash_draws(&mut b.random, v, info.width, modifier)
    });
    let was_tracked = b.fluid_tracked;
    b.in_water = contact.in_water();
    b.eye_in_water = contact.eye_in_water;
    b.fluid_tracked = contact.tracked();
    b.in_lava = contact.in_lava();
    b.first_tick = false;
    if let Some((volume, pitch)) = splash {
        crate::output::play_sound(
            env.out,
            None,
            pos,
            names::sound_event::ENTITY_GENERIC_SPLASH,
            hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
            volume,
            pitch,
            crate::output::sound_seed(env.seeds),
        );
        crate::output::game_event(env.out, crate::game_events::events().splash, pos, Some(id));
    }
    let scale = crate::experience_orb::lava_current_scale(level);
    let pushed = currents.apply(
        velocity,
        (contact.in_water(), contact.in_lava()),
        was_tracked,
        scale,
    );
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_velocity(pushed);
    }
}

/// `AbstractBoat.tick` on the server.
pub fn tick_boat(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let aabb = e.aabb();
    let controlled = player_controlled(ents, id);
    let Some(b) = ents.boat_mut(id) else {
        return;
    };
    b.tick_count += 1;
    b.old_status = b.status;
    b.status = status(level, &aabb, b);
    if matches!(b.status, Status::UnderWater | Status::UnderFlowingWater) {
        b.out_of_control_ticks += 1.0;
    } else {
        b.out_of_control_ticks = 0.0;
    }
    let eject = b.out_of_control_ticks >= 60.0;
    let mut dirty = false;
    if b.hurt_time > 0 {
        b.hurt_time -= 1;
        dirty = true;
    }
    if b.damage > 0.0 {
        b.damage -= 1.0;
        dirty = true;
    }
    if eject {
        crate::riding::eject_passengers(ents, env, id);
    }
    // `super.tick()`: `Entity.baseTick` with `updateFluidInteraction`, then its end
    // (`Leashable.tickLeash`).
    update_fluids(level, ents, env, id);
    if !burn(ents, env, cx, id) {
        return;
    }
    crate::mob::tame::tick_boat_leash(level, ents, env, id);
    if controlled {
        // The rider's client moves the boat.
        if let Some(mut e) = ents.store.get_mut(id) {
            e.set_velocity(Vec3::ZERO);
        }
        if let Some(b) = ents.boat_mut(id) {
            b.delta_rotation = 0.0;
        }
    } else {
        if let Some(b) = ents.boat_mut(id)
            && b.paddles != (false, false)
        {
            b.paddles = (false, false);
            dirty = true;
        }
        float_boat(level, ents, cx, id);
        let v = ents.store.get(id).map_or(Vec3::ZERO, |e| e.velocity());
        move_boat(level, ents, env, cx, id, v);
    }
    if dirty && let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
    if crate::minecart::hooks::wants_tick(env) {
        tick_events(level, ents, env, id);
    }
    // `applyEffectsFromBlocks`, twice like Vanilla: `stepOn` of the block below on land (slime
    // slows the boat; sensors, shriekers and redstone ore react), then lily pads break, plates
    // and tripwire react, on the boat's way this tick.
    for call in 0..2 {
        let Some(e) = ents.store.get(id) else {
            break;
        };
        if e.flags().contains(EntityFlags::ON_GROUND) {
            let pos = e.pos();
            let on = BlockPos::new(
                floor(pos.x),
                floor(pos.y - f64::from(0.2_f32)),
                floor(pos.z),
            );
            let block = level.block(on).block();
            if block == hybrid_data::block::ids::SLIME_BLOCK {
                let v = e.velocity();
                if let Some(mut e) = ents.store.get_mut(id) {
                    e.set_velocity(crate::block::contact::slime_step_on(v));
                }
            } else if crate::block::contact::has_step_on(block) {
                cx.actions.push(crate::mob::WorldAction::StepOn(on, id));
            }
        }
        let Some(e) = ents.store.get(id) else {
            break;
        };
        let way = [crate::survival::inside::Movement::plain(
            e.old_pos(),
            e.pos(),
        )];
        let dims = e.dims();
        crate::block::plate::for_each_inside(level, dims, &way, |pos| {
            cx.actions
                .push(crate::mob::WorldAction::EntityInside(pos, id));
        });
        // `HoneyBlock.entityInside`: the slide down its side, then `maybeDoSlideEffects`.
        let mut honey = [None; 4];
        let mut water_visited = false;
        let mut hazards = Vec::new();
        let (lava, in_fire) = (env.types.lava, env.types.in_fire);
        let facts = crate::survival::blocks::fluid_facts();
        crate::survival::inside::Walker {
            blocks: &level.view(),
            facts: Some(facts),
            dims,
            fast_fall: false,
        }
        .walk(&way, |cell| {
            // `visitedFluidDuringMovement`.
            if cell.in_fluid && facts.is_water(cell.state.fluid_state()) {
                water_visited = true;
            }
            // `LiquidBlock.entityInside` of lava, `BaseFireBlock.entityInside`.
            if cell.in_fluid && facts.is_lava(cell.state.fluid_state()) {
                hazards.push((lava, 4.0));
            }
            if cell.in_block
                && let Some(damage) = facts.fire_damage(cell.state)
            {
                hazards.push((in_fire, damage));
            }
            if cell.in_block
                && cell.state.block() == hybrid_data::block::ids::HONEY_BLOCK
                && let Some(slot) = honey.iter_mut().find(|h| h.is_none())
            {
                *slot = Some(cell.pos);
            }
            true
        });
        for block in honey.into_iter().flatten() {
            if crate::block::contact::vehicle_honey_inside(ents, env, id, block)
                && let Some(b) = ents.boat_mut(id)
            {
                b.fall_distance = 0.0;
            }
        }
        // 26.4: only the first call adds the fall of the move (`updateFallDistanceAndCheck
        // FallDamage`), scaled by the fluids' multiplier; `AbstractBoat.checkFallDamage` keeps
        // the vertical motion and ends the fall on the ground.
        if call == 0 {
            fall(level, ents, id, water_visited);
        }
        if !inside_fire(level, ents, env, cx, id, (&hazards, water_visited)) {
            return;
        }
    }
    // `applyEffectsFromBlocks()` twice (the second time along the whole way of the tick
    // again): the bubble columns, then `tickBubbleColumn`.
    for _ in 0..2 {
        bubble_columns(level, ents, env, id);
    }
    tick_bubble_column(ents, env, id);
    paddle_sounds(level, ents, env, id);
    // Living entities pushed against a boat no player steers get in; the others are pushed.
    board_nearby(level, ents, env, id, !controlled);
}

/// `Entity.baseTick`'s fire on a boat: the fire damage every second, a tick less, then the
/// shared flag. Whether the boat is still there.
fn burn(ents: &mut Entities, env: &mut Env<'_>, cx: &mut MobContext, id: EntityId) -> bool {
    let hurt = ents.boat_mut(id).is_some_and(|b| {
        let in_lava = b.in_lava;
        fire::burn(&mut b.fire_ticks, in_lava)
    });
    if hurt {
        hurt_boat(ents, env, cx, id, DamageSource::of(env.types.on_fire), 1.0);
        if cx.discarded.contains(&id) {
            return false;
        }
    }
    let burning = ents.boat(id).is_some_and(|b| b.fire_ticks > 0);
    if let Some(mut e) = ents.store.get_mut(id)
        && e.as_ref().flags().contains(EntityFlags::ON_FIRE) != burning
    {
        e.set_flags(EntityFlags::ON_FIRE, burning);
        e.mark_data_dirty();
    }
    true
}

/// The fire of `applyEffectsFromBlocks` on a boat: lava and fire on the way ignite it, water
/// and rain put it out, then lava and fire hurt it once per block. Whether it is still there.
fn inside_fire(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    (hazards, water): (&[(hybrid_item::damage::DamageKind, f32)], bool),
) -> bool {
    let previous = ents.boat(id).map_or(0, |b| b.fire_ticks);
    if previous == 0 && hazards.is_empty() {
        return true;
    }
    let (pos, top) = ents
        .store
        .get(id)
        .map_or((Vec3::ZERO, 0.0), |e| (e.pos(), e.aabb().max_y));
    if let Some(b) = ents.boat_mut(id) {
        for &(kind, _) in hazards {
            let by = if kind == env.types.lava {
                fire::Ignite::Lava
            } else {
                fire::Ignite::Fire
            };
            fire::ignite(&mut b.fire_ticks, by);
        }
        let rain = b.fire_ticks > 0 && fire::in_rain(level, pos, top);
        if fire::settle(&mut b.fire_ticks, previous, water, rain) {
            fire::extinguished_sound(env, &mut b.random, pos);
        }
    }
    for &(kind, amount) in hazards {
        hurt_boat(ents, env, cx, id, DamageSource::of(kind), amount);
        if cx.discarded.contains(&id) {
            return false;
        }
    }
    true
}

/// Bukkit's `VehicleUpdateEvent`, then `VehicleMoveEvent` from where the boat was at the end
/// of its last tick (its rider's client moves it in between).
fn tick_events(level: &Level, ents: &mut Entities, env: &Env<'_>, id: EntityId) {
    let Some(b) = ents.boat(id) else {
        return;
    };
    let tick = b.tick_count;
    let from = b
        .last_place
        .filter(|&(t, _)| t == tick - 1)
        .map(|(_, place)| place);
    let now = crate::minecart::hooks::update_and_move(level, ents, env, id, from);
    if let Some(b) = ents.boat_mut(id) {
        b.last_place = now.map(|place| (tick, place));
    }
}

/// `AbstractBoat.tick`'s paddle sounds: each paddle in use plays `getPaddleSound` (water or
/// land) once per stroke beside the boat, then moves on by π/8.
fn paddle_sounds(level: &Level, ents: &mut Entities, env: &mut Env<'_>, id: EntityId) {
    use std::f32::consts::PI;
    let Some(e) = ents.store.get(id) else {
        return;
    };
    // Boats keep no `Silent` flag.
    let (pos, rot, aabb) = (e.pos(), e.rot(), e.aabb());
    let Some(b) = ents.boat_mut(id) else {
        return;
    };
    let paddles = [b.paddles.0, b.paddles.1];
    for (i, &on) in paddles.iter().enumerate() {
        if !on {
            b.paddle_positions[i] = 0.0;
            continue;
        }
        let p = b.paddle_positions[i];
        if p % (PI * 2.0) <= PI / 4.0 && (p + PI / 8.0) % (PI * 2.0) >= PI / 4.0 {
            // `getPaddleSound` asks `getStatus()` where the boat is now.
            let sound = match status(level, &aabb, b) {
                Status::InWater | Status::UnderWater | Status::UnderFlowingWater => {
                    Some(names::sound_event::ENTITY_BOAT_PADDLE_WATER)
                }
                Status::OnLand => Some(names::sound_event::ENTITY_BOAT_PADDLE_LAND),
                Status::InAir | Status::Unset => None,
            };
            if let Some(sound) = sound {
                let view = crate::effect::living::view_vector(rot.x_rot, rot.y_rot);
                let (dx, dz) = if i == 1 {
                    (-view.z, view.x)
                } else {
                    (view.z, -view.x)
                };
                let pitch = 0.8 + 0.4 * b.random.next_float();
                crate::output::play_sound(
                    env.out,
                    None,
                    Vec3::new(pos.x + dx, pos.y, pos.z + dz),
                    sound,
                    hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
                    1.0,
                    pitch,
                    crate::output::sound_seed(env.seeds),
                );
            }
        }
        b.paddle_positions[i] = p + PI / 8.0;
    }
}

/// `BubbleColumnBlock.entityInside` (precise only) of the columns on the boat's way this tick:
/// `AbstractBoat.onAboveBubbleColumn` at the top of a column, `onInsideBubbleColumn` below.
fn bubble_columns(level: &Level, ents: &mut Entities, env: &mut Env<'_>, id: EntityId) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let way = [crate::survival::inside::Movement::plain(
        e.old_pos(),
        e.pos(),
    )];
    let view = level.view();
    let walker = crate::survival::inside::Walker {
        blocks: &view,
        facts: None,
        dims: e.dims(),
        fast_fall: false,
    };
    let mut columns: Vec<(BlockPos, bool)> = Vec::new();
    walker.walk(&way, |cell| {
        if cell.in_block
            && cell.precise
            && cell.state.block() == hybrid_data::block::ids::BUBBLE_COLUMN
        {
            columns.push((cell.pos, cell.state.get(DRAG) == Some(true)));
        }
        true
    });
    for (pos, down) in columns {
        let above = level.block(BlockPos::new(pos.x, pos.y + 1, pos.z));
        let nothing_above = above.collision_shape().is_empty() && above.fluid_state().is_empty();
        let controlled = player_controlled(ents, id);
        let Some(b) = ents.boat_mut(id) else {
            return;
        };
        if nothing_above {
            b.above_bubble_column = true;
            b.bubble_column_down = down;
            let started = b.bubble_time == 0;
            if started {
                b.bubble_time = 60;
            }
            // `onAboveBubbleColumn`: the splash sound and particle are the client's, but their
            // pitch and offsets come from the boat's own random.
            let under = matches!(b.status, Status::UnderWater | Status::UnderFlowingWater);
            let splash = !under && b.random.next_int_bounded(100) == 0;
            if splash {
                for _ in 0..3 {
                    b.random.next_float();
                }
            }
            if started && let Some(mut e) = ents.store.get_mut(id) {
                e.mark_data_dirty();
            }
            if splash {
                let rider = ents.passengers_of(id).first().copied();
                if let Some(p) = ents.store.get(id).map(|e| e.pos()) {
                    crate::output::game_event(
                        env.out,
                        crate::game_events::events().splash,
                        p,
                        rider.filter(|_| controlled),
                    );
                }
            }
        } else {
            b.fall_distance = 0.0;
            if !controlled && let Some(mut e) = ents.store.get_mut(id) {
                let v = e.as_ref().velocity();
                let yd = if down {
                    (v.y - 0.03).max(-0.3)
                } else {
                    (v.y + 0.06).min(0.7)
                };
                e.set_velocity(Vec3::new(v.x, yd, v.z));
            }
        }
    }
}

/// `AbstractBoat.tickBubbleColumn` on the server: 60 ticks above a column, then a downward
/// one throws the passengers off and sinks it (event 71), an upward one tosses it (72).
fn tick_bubble_column(ents: &mut Entities, env: &mut Env<'_>, id: EntityId) {
    let Some(b) = ents.boat_mut(id) else {
        return;
    };
    let before = b.bubble_time;
    if !b.above_bubble_column {
        b.bubble_time = 0;
    }
    let mut fire = None;
    if b.bubble_time > 0 {
        b.bubble_time -= 1;
        let diff = 60 - b.bubble_time - 1;
        if diff > 0 && b.bubble_time == 0 {
            fire = Some(b.bubble_column_down);
        }
        b.above_bubble_column = false;
    }
    let changed = b.bubble_time != before;
    if let Some(down) = fire {
        if down {
            crate::riding::eject_passengers(ents, env, id);
        }
        if let Some(e) = ents.store.get(id) {
            let network_id = e.network_id().0;
            env.out.push(Effect::Tracking {
                entity: id,
                with_self: false,
                packet: hybrid_protocol::SharedPacket::of(
                    &hybrid_protocol::packets::play::clientbound::EntityEvent {
                        entity_id: network_id,
                        event: if down { 71 } else { 72 },
                    },
                ),
            });
        }
        // `handleBubbleColumnEffect` (`canSimulateMovement`: no player steers it).
        if !player_controlled(ents, id)
            && let Some(mut e) = ents.store.get_mut(id)
        {
            let v = e.as_ref().velocity();
            e.set_velocity(if down {
                Vec3::new(v.x, v.y - 0.7, v.z)
            } else {
                Vec3::new(v.x, 0.6, v.z)
            });
        }
    }
    if changed && let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
}

/// The pushable entities next to the boat: mobs board it when there is room (and
/// `add_passengers`), else the boat and the mob push each other (`Entity.push(entity)`).
fn board_nearby(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    id: EntityId,
    add_passengers: bool,
) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let area = e.aabb().inflate(0.2, -0.01, 0.2);
    let bottom = e.aabb().min_y;
    let width = e.dims().width;
    let Some(max) = ents.boat(id).map(|b| b.kind.max_passengers()) else {
        return;
    };
    let mut near = Vec::new();
    ents.store.for_each_in(&area, false, |o| {
        if o != id {
            near.push(o);
        }
    });
    let top = e.aabb().max_y;
    for o in near {
        let Some(m) = ents.mob(o) else {
            push_vehicle(ents, id, o, bottom, top);
            continue;
        };
        // `EntitySelector.pushableBy`: pushable mobs.
        if !crate::mob::living::mob_pushable(&level.chunks, ents, o, m)
            || ents.vehicle_of(o) == Some(id)
        {
            continue;
        }
        let fits = ents.store.get(o).is_some_and(|e| e.dims().width < width);
        let boards = add_passengers
            && ents.passengers_of(id).len() < max
            && ents.vehicle_of(o).is_none()
            && fits
            && !crate::status::entity_in_tag(
                env.data,
                m.kind.type_id(),
                hybrid_data::tags::entity_type::CANNOT_BE_PUSHED_ONTO_BOATS,
            );
        if boards {
            // Bukkit's `VehicleEntityCollisionEvent` before it.
            if crate::minecart::hooks::may_pick_up(Some(level), ents, id, o) {
                crate::riding::start_riding(ents, env, o, id, false);
            }
        } else if ents.store.get(o).is_some_and(|e| e.aabb().min_y <= bottom)
            && crate::mob::root_vehicle(ents, o) != crate::mob::root_vehicle(ents, id)
        {
            // `AbstractBoat.push(entity)`: only what is not above the boat's bottom, nothing
            // of the same vehicle (`Entity.push`).
            push_apart(ents, id, o);
        }
    }
}

/// `Entity.getFluidInteractionBox` of `id` with bounding box `aabb`: shrunk by 0.001, and
/// a boat that is not under water keeps fluids off its passengers below its top
/// (`AbstractBoat.modifyPassengerFluidInteractionBox`); `None` when the boat covers it all.
pub fn fluid_interaction_box(ents: &Entities, id: EntityId, aabb: Aabb) -> Option<Aabb> {
    let b = crate::survival::blocks::interaction_box(aabb);
    let Some((boat, data)) = ents
        .vehicle_of(id)
        .and_then(|v| Some((ents.store.get(v)?, ents.boat(v)?)))
    else {
        return Some(b);
    };
    if data.eye_in_water {
        return Some(b);
    }
    let top = boat.aabb().max_y;
    if top >= b.max_y {
        return None;
    }
    Some(Aabb {
        min_y: b.min_y.max(top),
        ..b
    })
}

/// `AbstractBoat.push(entity)` of the boats and minecarts next to the boat (both always
/// `isPushable`): another boat when its bottom is below this one's top, a minecart when its
/// bottom is not above this one's; nothing that carries the boat (`hasPassenger(this)`).
fn push_vehicle(ents: &mut Entities, id: EntityId, other: EntityId, bottom: f64, top: f64) {
    let boat = ents.boat(other).is_some();
    if !boat && ents.minecart(other).is_none() || ents.vehicle_of(id) == Some(other) {
        return;
    }
    let Some(min_y) = ents.store.get(other).map(|e| e.aabb().min_y) else {
        return;
    };
    let pushes = if boat { min_y < top } else { min_y <= bottom };
    if pushes && crate::mob::root_vehicle(ents, other) != crate::mob::root_vehicle(ents, id) {
        push_apart(ents, id, other);
    }
}

/// `Entity.push(entity)` of a boat and a mob: both are pushed apart (5 % of the unit direction
/// along the larger axis), unless they carry passengers.
pub(crate) fn push_apart(ents: &mut Entities, boat: EntityId, other: EntityId) {
    // Bukkit's `VehicleEntityCollisionEvent` before it.
    if !crate::minecart::hooks::may_push(None, ents, boat, other) {
        return;
    }
    let (Some(a), Some(b)) = (ents.store.get(boat), ents.store.get(other)) else {
        return;
    };
    let (pa, pb) = (a.pos(), b.pos());
    let (mut xa, mut za) = (pb.x - pa.x, pb.z - pa.z);
    let mut dd = xa.abs().max(za.abs());
    if dd < f64::from(0.01_f32) {
        return;
    }
    dd = dd.sqrt();
    xa /= dd;
    za /= dd;
    let pow = (1.0 / dd).min(1.0);
    xa *= pow;
    za *= pow;
    xa *= f64::from(0.05_f32);
    za *= f64::from(0.05_f32);
    let push = |ents: &mut Entities, id: EntityId, x: f64, z: f64| {
        if ents.passengers_of(id).is_empty()
            && let Some(mut e) = ents.store.get_mut(id)
        {
            let v = e.as_ref().velocity();
            e.set_velocity(Vec3::new(v.x + x, v.y, v.z + z));
        }
    };
    push(ents, boat, -xa, -za);
    push(ents, other, xa, za);
}

/// `floatBoat`.
fn float_boat(level: &Level, ents: &mut Entities, cx: &mut MobContext, id: EntityId) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let pos = e.pos();
    let aabb = e.aabb();
    let height = f64::from(e.dims().height);
    let gravity = if e.flags().contains(EntityFlags::NO_GRAVITY) {
        0.0
    } else {
        0.04
    };
    let mut v = e.velocity();
    // Landing on water: the boat goes up to the surface if nothing is in the way there
    // (`noCollision`: blocks and the entities it collides with).
    let landing = ents.boat(id).and_then(|b| {
        let landed = b.old_status == Status::InAir
            && b.status != Status::InAir
            && b.status != Status::OnLand;
        landed.then(|| {
            let target_y = f64::from(water_level_above(level, &aabb, b.last_yd)) - height + 0.101;
            let moved = aabb.offset(0.0, target_y - pos.y, 0.0);
            let free = physics::no_collision(&level.view(), &moved, &mut cx.boxes)
                && crate::block::piston::entity_collisions(level, ents, id, moved, Vec3::ZERO)
                    .is_empty();
            (target_y, free)
        })
    });
    let Some(b) = ents.boat_mut(id) else {
        return;
    };
    let mut vspeed = -gravity;
    let mut buoyancy = 0.0;
    let inv_friction: f32;
    if let Some((target_y, free)) = landing {
        b.water_level = pos.y + height;
        b.status = Status::InWater;
        if free {
            b.last_yd = 0.0;
            if let Some(mut e) = ents.store.get_mut(id) {
                e.set_pos(Vec3::new(pos.x, target_y, pos.z));
                e.set_velocity(v.multiply(1.0, 0.0, 1.0));
            }
        }
        return;
    }
    match b.status {
        Status::InWater => {
            buoyancy = (b.water_level - pos.y) / height;
            inv_friction = 0.9;
        }
        Status::UnderFlowingWater => {
            vspeed = -7.0e-4;
            inv_friction = 0.9;
        }
        Status::UnderWater => {
            // `0.01F`.
            buoyancy = f64::from(0.01_f32);
            inv_friction = 0.45;
        }
        Status::InAir | Status::Unset => inv_friction = 0.9,
        Status::OnLand => inv_friction = b.land_friction,
    }
    let f = f64::from(inv_friction);
    v = Vec3::new(v.x * f, v.y + vspeed, v.z * f);
    b.delta_rotation *= inv_friction;
    if buoyancy > 0.0 {
        v = Vec3::new(v.x, (v.y + buoyancy * (0.04 / 0.65)) * 0.75, v.z);
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_velocity(v);
    }
}

/// `move(MoverType.SELF, delta)` of a boat with `checkFallDamage`.
fn move_boat(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    delta: Vec3,
) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let aabb = e.aabb();
    let on_ground = e.flags().contains(EntityFlags::ON_GROUND);
    let pos = e.pos();
    // `Entity.collide`: the entities a boat collides with (`canVehicleCollide`: boats,
    // minecarts, shulkers, pushable mobs and players) are solid too.
    let solid = crate::block::piston::entity_collisions(level, ents, id, aabb, delta);
    let movement = if solid.is_empty() {
        physics::collide(
            &level.view(),
            aabb,
            delta,
            0.0,
            on_ground,
            &mut cx.colliders,
        )
    } else {
        let mut boxes = std::mem::take(&mut cx.colliders);
        let moved =
            crate::block::piston::collide_with_entities(level, aabb, delta, &solid, &mut boxes);
        cx.colliders = boxes;
        moved
    };
    let mut v = delta;
    // `Mth.equal`: a difference below 1e-5 is no collision.
    let eps = f64::from(1.0e-5_f32);
    // `restituteMovementAfterCollisions` without bounciness: `-v * 0.0` keeps the sign bit.
    if (movement.x - delta.x).abs() >= eps {
        v.x = -v.x * 0.0;
    }
    if (movement.z - delta.z).abs() >= eps {
        v.z = -v.z * 0.0;
    }
    let landed = delta.y != movement.y && delta.y < 0.0;
    // A tiny move that nothing clipped still happens.
    let length = movement.length_sqr();
    let new_pos = if length > 1.0e-7 || delta.length_sqr() - length < 1.0e-7 {
        pos + movement
    } else {
        pos
    };
    let mut bounced = None;
    if delta.y != movement.y {
        // The bounce of slime blocks, beds and shelf mushrooms below (`getBlockBounciness`
        // of a non-living entity) unless the fall is slower than the gravity of 0.04.
        let gravity = if e.flags().contains(EntityFlags::NO_GRAVITY) {
            0.0
        } else {
            0.04
        };
        let effect_state = level.block(BlockPos::new(
            hybrid_base::math::floor(new_pos.x),
            hybrid_base::math::floor(new_pos.y - f64::from(0.2_f32)),
            hybrid_base::math::floor(new_pos.z),
        ));
        let restitution = if landed
            && -delta.y > gravity
            && !crate::block::block_tags()
                .suppresses_bounce
                .contains(effect_state)
        {
            crate::block::tnt::block_bounciness(effect_state.block())
        } else {
            0.0
        };
        if restitution > 0.0 {
            // `AbstractBoat.getAirDrag` is 1: no drag on the bounce.
            let compensation = movement.y / delta.y * gravity;
            v.y = (compensation - delta.y) * restitution;
            bounced = Some(effect_state.block());
        } else {
            // `(0 - y) * 1.0 * 0.0`: a boat pressed up against something keeps `-0.0`.
            v.y = (0.0 - delta.y) * 0.0;
        }
    }
    if let Some(mut e) = ents.store.get_mut(id) {
        e.set_pos(new_pos);
        e.set_flags(EntityFlags::ON_GROUND, landed);
        e.set_velocity(v);
    }
    if (movement.x - delta.x).abs() >= eps || (movement.z - delta.z).abs() >= eps {
        crate::minecart::hooks::block_collision(
            env.hooks, level, ents, id, new_pos, delta, movement,
        );
    }
    if let Some(effect_block) = bounced {
        // `bounceOn`, then `gameEvent(BOUNCE)`.
        if effect_block == hybrid_data::block::ids::SHELF_MUSHROOM {
            crate::survival::player::shelf_mushroom_bounce(env.seeds, env.out, new_pos);
        }
        crate::output::game_event(
            env.out,
            crate::game_events::events().bounce,
            new_pos,
            Some(id),
        );
    }
}

/// The fall part of the boat's first `applyEffectsFromBlocks()`: the height moved this tick
/// times the fluids' fall distance multiplier (water touched or around the boat ends the fall,
/// lava halves it), then `AbstractBoat.checkFallDamage`.
fn fall(level: &Level, ents: &mut Entities, id: EntityId, water_visited: bool) {
    let Some(e) = ents.store.get(id) else {
        return;
    };
    let y = e.pos().y - e.old_pos().y;
    let (v, on_ground, aabb, pos) = (
        e.velocity(),
        e.flags().contains(EntityFlags::ON_GROUND),
        e.aabb(),
        e.pos(),
    );
    let riding = ents.vehicle_of(id).is_some();
    let contact = crate::survival::blocks::fluid_contact(
        &level.view(),
        crate::survival::blocks::fluid_facts(),
        aabb,
        pos,
    );
    let Some(b) = ents.boat_mut(id) else {
        return;
    };
    if y < 0.0 {
        b.fall_distance -= y;
    }
    if water_visited || contact.in_water() {
        b.fall_distance = 0.0;
    } else if contact.in_lava() {
        b.fall_distance *= 0.5;
    }
    b.last_yd = v.y;
    if !riding && on_ground {
        b.fall_distance = 0.0;
    }
}

/// `VehicleEntity.hurtServer`: hits shake the boat; enough damage, or any hit of a creative
/// player, breaks it. Returns whether the hit counted.
pub fn hurt_boat(
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    id: EntityId,
    source: DamageSource,
    amount: f32,
) -> bool {
    let creative = source
        .cause
        .and_then(|c| ents.player(c))
        .is_some_and(|p| p.game_mode == hybrid_config::GameMode::Creative);
    if cx.discarded.contains(&id) {
        return true;
    }
    if crate::mob::entity_nbt::invulnerable_to(ents, env.types, id, &source) {
        return false;
    }
    // Bukkit's `VehicleDamageEvent`: cancelled, the hit does not count.
    let Some(amount) = crate::minecart::hooks::damage(ents, env, id, &source, amount) else {
        return false;
    };
    let pos = ents.store.get(id).map(|e| e.pos());
    crate::minecart::damage_game_event(ents, cx, id, source.cause);
    let by_player = source.direct.filter(|&d| ents.player(d).is_some());
    let Some(b) = ents.boat_mut(id) else {
        return false;
    };
    b.hurt_dir = -b.hurt_dir;
    b.hurt_time = 10;
    b.damage += amount * 10.0;
    let destroy = !creative && b.damage > 40.0;
    // Bukkit's `VehicleDestroyEvent`: cancelled, it stays with the most damage that does not
    // break it at once.
    if (destroy || creative) && !crate::minecart::hooks::destroy(ents, env, id, &source) {
        if let Some(b) = ents.boat_mut(id) {
            b.damage = 40.0;
        }
        if let Some(mut e) = ents.store.get_mut(id) {
            e.mark_data_dirty();
            e.set_flags(EntityFlags::HURT_MARKED, true);
        }
        return true;
    }
    let Some(b) = ents.boat_mut(id) else {
        return false;
    };
    // `AbstractChestBoat.destroy` → `chestVehicleDestroyed`: a player breaking it angers
    // piglins.
    let anger =
        destroy && b.kind.chest && env.rules.bool(Rule::ENTITY_DROPS) && by_player.is_some();
    let drop = b.kind.drop_item();
    let name = b.custom_name.clone();
    // A creative player's hit discards it: `remove(DISCARDED)` drops the contents too.
    let items = if destroy || creative {
        std::mem::take(&mut *b.items)
    } else {
        Vec::new()
    };
    let loot = if destroy || creative {
        b.loot_table.take()
    } else {
        None
    };
    if let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
        e.set_flags(EntityFlags::HURT_MARKED, true);
    }
    if creative || destroy {
        // `AbstractBoat.remove(KILLED or DISCARDED)`: the lead drops as an item.
        if crate::mob::tame::leash_holder(ents, id).is_some() {
            crate::mob::tame::drop_leash(ents, env, id, true);
        }
        crate::riding::eject_passengers_of_removed(ents, env, id);
        if let Some(mut e) = ents.store.get_mut(id) {
            e.set_flags(EntityFlags::HURT_MARKED, false);
        }
        // `destroy` ends in `kill`: plugins see it die (also from a creative player's hit, as
        // Paper reports it).
        cx.discard_causes
            .insert(id, crate::gameplay_actions::remove_cause::DEATH);
        cx.discarded.push(id);
    }
    if let (Some((table, seed)), Some(pos)) = (loot.filter(|_| !items.is_empty()), pos) {
        // The loot is rolled first, which needs the world.
        let entity_drops = destroy && env.rules.bool(Rule::ENTITY_DROPS);
        let stack = drop.filter(|_| destroy).map(|item| {
            let mut stack = ItemStack::new(item, 1);
            if let Some(n) = name {
                stack.set_component(hybrid_protocol::components::ids::CUSTOM_NAME, n);
            }
            stack
        });
        cx.actions
            .push(crate::mob::WorldAction::DestroyLootVehicle(Box::new(
                crate::minecart::LootVehicleDrop {
                    pos,
                    table,
                    seed,
                    slots: items.len(),
                    drop: stack,
                    entity_drops,
                },
            )));
        if anger && let Some(p) = by_player {
            cx.actions.push(crate::mob::WorldAction::PiglinAnger(p));
        }
        return true;
    }
    // `kill` → `remove(KILLED)`: a chest boat drops its contents first.
    if let Some(pos) = pos
        && !items.is_empty()
    {
        crate::minecart::drop_contents(env, pos, &items);
    }
    if destroy
        && env.rules.bool(Rule::ENTITY_DROPS)
        && let (Some(item), Some(pos)) = (drop, pos)
    {
        let mut stack = ItemStack::new(item, 1);
        if let Some(n) = name {
            stack.set_component(hybrid_protocol::components::ids::CUSTOM_NAME, n);
        }
        let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(env.seeds);
        env.out.push(Effect::DropItem {
            dropper: ents.dropper(id),
            random: item_random,
            uuid,
            pos,
            velocity,
            y_rot,
            pickup_delay: 10,
            stack,
        });
    }
    if anger && let Some(p) = by_player {
        cx.actions.push(crate::mob::WorldAction::PiglinAnger(p));
    }
    true
}

/// `getPassengerAttachmentPoint` of a boat for its passenger number `index`.
pub fn passenger_offset(
    b: &BoatData,
    y_rot: f32,
    count: usize,
    index: usize,
    animal: bool,
) -> Vec3 {
    let mut offset = b.kind.single_passenger_offset();
    if count > 1 {
        offset = if index == 0 { 0.2 } else { -0.6 };
        if animal {
            offset += 0.2;
        }
    }
    // `new Vec3(0, rideHeight, offset).yRot(-yRot * (float) (PI / 180))`.
    let a = f64::from(-y_rot * crate::mob::DEG_TO_RAD);
    let (sin, cos) = (
        f64::from(hybrid_base::math::sin(a)),
        f64::from(hybrid_base::math::cos(a)),
    );
    let z = f64::from(offset);
    Vec3::new(z * sin, b.kind.ride_height(), z * cos)
}

/// `CAN_BE_PICKED` of the entities that keep a boat from being placed: living entities that
/// are not spectators, boats, minecarts, end crystals and the decorations.
fn can_be_picked(ents: &Entities, id: EntityId) -> bool {
    if let Some(p) = ents.player(id) {
        return !p.unseen();
    }
    let Some(kind) = ents.store.get(id).map(|e| e.kind()) else {
        return false;
    };
    ents.mob(id).is_some()
        || BoatKind::of(kind).is_some()
        || crate::minecart::MinecartKind::of(kind).is_some()
        || kind == hybrid_data::entity::ids::END_CRYSTAL
        || crate::decoration::pickable(ents, id)
}

/// `AbstractBoat.canCollideWith(other)` of a new boat: what it collides with
/// (`canBeCollidedWith`: boats, minecarts, shulkers; or `isPushable`: players that are not
/// spectators, mobs as [`crate::mob::living::mob_pushable`] says).
pub(crate) fn blocks_boat(
    chunks: &hybrid_world::chunks::Chunks,
    ents: &Entities,
    id: EntityId,
) -> bool {
    if let Some(p) = ents.player(id) {
        return !p.unseen() && !p.survival.is_dead_or_dying();
    }
    let Some(kind) = ents.store.get(id).map(|e| e.kind()) else {
        return false;
    };
    if let Some(m) = ents.mob(id) {
        return (m.kind == crate::mob::Kind::Shulker && m.is_alive())
            || crate::mob::living::mob_pushable(chunks, ents, id, m);
    }
    BoatKind::of(kind).is_some() || crate::minecart::MinecartKind::of(kind).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_data::entity::ids;

    #[test]
    fn boat_kinds() {
        let oak = BoatKind::of(ids::OAK_BOAT).expect("boat");
        assert!(!oak.raft && !oak.chest);
        assert_eq!(oak.max_passengers(), 2);
        let raft = BoatKind::of(ids::BAMBOO_CHEST_RAFT).expect("raft");
        assert!(raft.raft && raft.chest);
        assert_eq!(raft.max_passengers(), 1);
        assert!(BoatKind::of(ids::PIG).is_none());
        assert_eq!(
            oak.drop_item(),
            hybrid_data::registry::ITEM.id("minecraft:oak_boat")
        );
    }

    #[test]
    fn two_passengers_sit_front_and_back() {
        let b = BoatData::new(BoatKind::of(ids::OAK_BOAT).expect("boat"), 0);
        let front = passenger_offset(&b, 0.0, 2, 0, false);
        let back = passenger_offset(&b, 0.0, 2, 1, false);
        assert!((front.z - 0.2).abs() < 1e-6 && (back.z + 0.6).abs() < 1e-6);
        assert!((front.y - 0.5625 / 3.0).abs() < 1e-6);
        // Facing east (yaw -90) the seats lie along +x.
        let east = passenger_offset(&b, -90.0, 2, 0, false);
        assert!((east.x - 0.2).abs() < 1e-6, "{east:?}");
    }
}
