//! Item entities (`ItemEntity`): movement with block collisions, merging, despawning and
//! pickup.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::math::floor;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::{BlockState, flags as block_flags};
use hybrid_data::names;

use hybrid_world::entity::EntityId;

use crate::item::{self, ItemStack};
use crate::mob::supporting::on_pos;
use crate::state::damage::{DamageKind, DamageTypes};

/// `INFINITE_PICKUP_DELAY`.
pub const NEVER_PICK_UP: i16 = 32767;
/// `INFINITE_LIFETIME`.
pub const UNLIMITED_LIFETIME: i16 = -32768;

pub use crate::state::item_entity::ItemData;

/// One successful player pickup, including the stack for the thrower's advancement.
#[derive(Debug)]
pub struct Pickup {
    pub amount: i32,
    pub thrown: Option<(u128, ItemStack)>,
}

impl ItemData {
    /// A new item entity's data.
    /// `random` is the state of its own random ([`crate::seeds::new_item_entity`],
    /// [`loaded_random`]).
    pub fn new(
        stack: ItemStack,
        pickup_delay: i16,
        thrower: Option<u128>,
        random: i64,
    ) -> ItemData {
        ItemData {
            stack: crate::state::cut::Tracked::new(stack),
            age: 0,
            pickup_delay,
            thrower,
            target: None,
            tick_count: 0,
            health: 5,
            fire_ticks: 0,
            random,
            in_water: false,
            stuck: Vec3::ZERO,
            last_movement: None,
            fall_distance: 0.0,
            fluid_tracked: false,
            no_physics: false,
            supporting: None,
            ground_no_blocks: false,
            custom_name: None,
        }
    }

    /// Transfer an eligible stack after the pickup event. Vanilla only reports a pickup
    /// when `Inventory.add` consumed the stack, even if it filled some slots on the way.
    /// Without `slot_hooks` the caller checks the changed inventory itself (where plugins
    /// listen to its slot changes, after the pickup).
    pub fn pick_up(
        &mut self,
        player: &mut crate::state::PlayerData,
        report_partial: bool,
        slot_hooks: Option<crate::inventory_events::PlayerHooks<'_>>,
    ) -> Option<Pickup> {
        use crate::stats::{Stat, StatType};

        let infinite = player.game_mode == hybrid_config::GameMode::Creative;
        let count = self.stack.count;
        let kind = self.stack.item;
        let before = self.thrower.map(|t| (t, self.stack.clone()));
        let consumed = player.inventory.add(None, &mut self.stack, infinite);
        let amount = count - self.stack.count;
        if amount == 0 {
            return None;
        }
        if slot_hooks.is_some() {
            player
                .advancements
                .check_inventory(&player.inventory, slot_hooks);
        }
        if !consumed && !report_partial {
            return None;
        }
        player
            .stats
            .award(Stat::of(StatType::PickedUp, kind), amount);
        // `onItemPickup` sees the remainder, or the original stack after removal.
        let thrown = before.map(|(thrower, mut stack)| {
            if !self.stack.is_empty() {
                stack.count = self.stack.count;
            }
            (thrower, stack)
        });
        Some(Pickup { amount, thrown })
    }

    /// Draws from the item's own random.
    fn with_random<R>(&mut self, draw: impl FnOnce(&mut LegacyRandom) -> R) -> R {
        let mut random = LegacyRandom::from_state(self.random);
        let value = draw(&mut random);
        self.random = random.state();
        value
    }

    /// `random.nextFloat()` of the item's own random.
    pub fn next_float(&mut self) -> f32 {
        self.with_random(hybrid_base::RandomSource::next_float)
    }

    /// `isMergable`.
    pub fn is_mergable(&self, lifetime: i16) -> bool {
        !self.stack.is_empty()
            && self.pickup_delay != NEVER_PICK_UP
            && self.age != UNLIMITED_LIFETIME
            && self.age < lifetime
            && self.stack.count < item::max_stack_size(&self.stack)
    }
}

/// The random state of an item entity that `EntityType.create` makes (loading, `/summon`):
/// its random takes `seed`, then the constructor draws `bobOffs` and the yaw (which the saved
/// rotation replaces).
pub fn loaded_random(seed: i64) -> i64 {
    let mut random = LegacyRandom::new(seed);
    let _bob = random.next_float();
    let _y_rot = random.next_float();
    random.state()
}

/// What the fire handling of an item entity reads of the world.
#[derive(Clone, Copy)]
pub struct FireWorld<'a> {
    pub blocks: &'a dyn crate::state::survival::blocks::BlockAccess,
    pub facts: &'a crate::survival::blocks::BlockFacts,
    pub types: &'a DamageTypes,
    /// `Level.isRainingAt`.
    pub raining_at: &'a dyn Fn(BlockPos) -> bool,
    /// Whether a block has an `entityInside` behaviour of its own (pressure plates, tripwire,
    /// big dripleaves, ...): [`burn_effects`] runs it.
    pub reacts: &'a dyn Fn(BlockState) -> bool,
    /// Paper's `EntityInsideBlockEvent` of the item at its current place and motion, where a
    /// plugin listens ([`crate::gameplay_actions::item_inside_veto`]).
    pub veto: Option<&'a InsideVeto<'a>>,
}

/// Whether plugins let the item at `pos` moving by `motion` into `cell` ([`FireWorld::veto`]).
pub type InsideVeto<'a> = dyn Fn(Vec3, Vec3, &crate::survival::inside::Cell) -> bool + 'a;

impl std::fmt::Debug for FireWorld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FireWorld").finish_non_exhaustive()
    }
}

/// The sound of `Entity.doWaterSplashEffect`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    /// Where the item was.
    pub pos: Vec3,
    pub volume: f32,
    pub pitch: f32,
}

/// What fire, lava and water did to an item entity in one tick ([`burn_effects`] tells the
/// world).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Burn {
    /// The item has the `Invulnerable` tag (set before the tick): nothing here hurts it.
    pub invulnerable: bool,
    /// The item fell into water in `baseTick`, before it moved.
    pub splash_before: Option<Splash>,
    /// How often the item was hurt (`ItemEntity.hurtServer`: one `ENTITY_DAMAGE` each).
    pub hurts: u8,
    /// The pitches of the burn sounds of `lavaHurt`, one per lava block that hurt it.
    pub lava_sounds: Vec<f32>,
    /// The pitch of `playEntityOnFireExtinguishedSound`: water or rain put the item out.
    pub extinguished: Option<f32>,
    /// The item fell into water with its move.
    pub splash_after: Option<Splash>,
    /// Its health ran out: `Item.onDestroyed` and `discard`.
    pub destroyed: bool,
    /// The blocks with an `entityInside` of their own the item is in, in Vanilla's order.
    pub inside: [Option<BlockPos>; 4],
    /// `checkFallDamage`: the item landed after a fall of this distance, at this position on
    /// this block (`fallOn` and the `HIT_GROUND` game event).
    pub landed: Option<(Vec3, BlockPos, f64)>,
    /// `applyEffectsFromBlocks` on the ground: the block with a `stepOn` of its own below it.
    pub step_on: Option<BlockPos>,
    /// The tops of the bubble columns the item is above (`onAboveBubbleColumn`): their
    /// particles draw from the level random.
    pub bubble_tops: [Option<BlockPos>; 2],
    /// The item bounced on a block (`bounce` game event).
    pub bounced: bool,
    /// The heights of the powder snow blocks the moving item touched, in the order it met
    /// them: the snowflake of each draws the level random (`PowderSnowBlock.entityInside`).
    pub snowflakes: Vec<i32>,
    /// The burning item melts this powder snow (with `mob_griefing`) or lowers this cauldron.
    pub melt_snow: Option<BlockPos>,
    pub cauldron_fire: Option<BlockPos>,
}

impl Burn {
    /// Nothing happened (nearly every tick of nearly every item).
    pub fn is_none(&self) -> bool {
        self.hurts == 0
            && self.inside[0].is_none()
            && self.landed.is_none()
            && self.step_on.is_none()
            && self.bubble_tops[0].is_none()
            && !self.bounced
            && self.snowflakes.is_empty()
            && self.melt_snow.is_none()
            && self.cauldron_fire.is_none()
            && self.splash_before.is_none()
            && self.splash_after.is_none()
            && self.extinguished.is_none()
    }
}

/// What an item entity touches of water and lava (`EntityFluidInteraction.update`).
pub type Fluids = (
    crate::survival::blocks::FluidContact,
    crate::mob::living::Currents,
);

/// `Entity.updateFluidInteraction` of an item at `pos` moving with `velocity`: falling into
/// water splashes, flowing water and lava push it. Whether it touches a fluid.
fn update_fluid_interaction(
    data: &mut ItemData,
    (contact, currents): Fluids,
    first_tick: bool,
    fast_lava: bool,
    pos: Vec3,
    velocity: &mut Vec3,
) -> (bool, Option<Splash>) {
    // 26.4 no longer ends the fall here: the fluids' fall distance multiplier does.
    let in_water = contact.in_water();
    let splash =
        (in_water && !data.in_water && !first_tick).then(|| water_splash(data, pos, *velocity));
    data.in_water = in_water;
    let scale = if fast_lava {
        0.007
    } else {
        0.002_333_333_333_333_333_5
    };
    let fluids = (in_water, contact.in_lava());
    *velocity = currents.apply(*velocity, fluids, data.fluid_tracked, scale);
    data.fluid_tracked = contact.tracked();
    (in_water || contact.in_lava(), splash)
}

/// `Entity.doWaterSplashEffect` of an item: the splash sound, and the draws of the bubble
/// and splash particles (the server adds none).
fn water_splash(data: &mut ItemData, pos: Vec3, v: Vec3) -> Splash {
    let (volume, pitch) =
        data.with_random(|r| crate::mob::living::water_splash_draws(r, v, 0.25, 0.2));
    Splash { pos, volume, pitch }
}

/// `ItemEntity.hurtServer`: damage the stack does not resist (`canBeHurtBy`) wears the health
/// down.
fn hurt(data: &mut ItemData, types: &DamageTypes, kind: DamageKind, damage: f32, burn: &mut Burn) {
    if burn.invulnerable || burn.destroyed || !item::can_be_hurt_by(&data.stack, types, kind) {
        return;
    }
    let health = (f32::from(data.health) - damage) as i16;
    data.health = health;
    burn.hurts = burn.hurts.saturating_add(1);
    burn.destroyed = health <= 0;
}

/// `ItemEntity.fireImmune`: the stack resists fire.
fn fire_immune(data: &ItemData, types: &DamageTypes) -> bool {
    !item::can_be_hurt_by(&data.stack, types, types.in_fire)
}

/// The fire part of `Entity.baseTick` for an item, before it moves: a burning item takes one
/// fire damage every second outside lava (`isInLava`).
fn base_tick_fire(data: &mut ItemData, in_lava: bool, world: &FireWorld<'_>, burn: &mut Burn) {
    if data.fire_ticks <= 0 {
        return;
    }
    if fire_immune(data, world.types) {
        data.fire_ticks = 0;
        return;
    }
    if data.fire_ticks % 20 == 0 && !in_lava {
        hurt(data, world.types, world.types.on_fire, 1.0, burn);
    }
    data.fire_ticks -= 1;
}

/// `applyEffectsFromBlocks` of an item at `pos` on the way `movement`: cobwebs and powder
/// snow slow its next move (`makeStuckInBlock`), fire ignites and hurts it
/// (`BaseFireBlock.entityInside`), lava ignites and hurts it (`lavaIgnite`, `lavaHurt`), water
/// and rain put it out (`playEntityOnFireExtinguishedSound`). The pitches of the sounds come
/// from the item's own random.
fn inside_blocks_fire(
    data: &mut ItemData,
    movement: crate::survival::inside::Movement,
    (pos, on_ground): (Vec3, bool),
    world: &FireWorld<'_>,
    burn: &mut Burn,
    v: &mut Vec3,
) -> bool {
    let dims = hybrid_world::entity::Dimensions {
        width: 0.25,
        height: 0.25,
    };
    let mut cacti = 0_u8;
    let mut reacting = 0;
    let motion = *v;
    let veto = world
        .veto
        .map(|veto| move |cell: &crate::survival::inside::Cell| veto(pos, motion, cell));
    let inside = crate::survival::blocks::inside_walk(
        world.blocks,
        world.facts,
        (dims, data.fall_distance > 2.5),
        &[movement],
        None,
        veto.as_ref()
            .map(|v| v as &dyn Fn(&crate::survival::inside::Cell) -> bool),
        |cell| {
            if cell.state.block() == hybrid_data::block::ids::CACTUS {
                cacti = cacti.saturating_add(1);
            } else if cell.state.block() == hybrid_data::block::ids::BUBBLE_COLUMN {
                if cell.in_block && cell.precise {
                    bubble_column(data, cell, world, burn, v);
                }
            } else if cell.state.block() == hybrid_data::block::ids::POWDER_SNOW {
                // `PowderSnowBlock.entityInside`: the snowflake of an item moving now.
                if v.x != 0.0 || v.z != 0.0 {
                    burn.snowflakes.push(cell.pos.y);
                }
            } else if cell.state.block() == hybrid_data::block::ids::HONEY_BLOCK {
                // `HoneyBlock.entityInside`: the slide down its side (no slide effects).
                if cell.in_block
                    && crate::block::contact::honey_slide(cell.pos, pos, on_ground, 0.25, v)
                {
                    data.fall_distance = 0.0;
                }
            } else if (world.reacts)(cell.state)
                && let Some(slot) = burn.inside.get_mut(reacting)
            {
                *slot = Some(cell.pos);
                reacting += 1;
            }
        },
    );
    // `CactusBlock.entityInside`: one point of damage per cactus touched.
    for _ in 0..cacti {
        hurt(data, world.types, world.types.cactus, 1.0, burn);
    }
    if inside.cobweb {
        // `WebBlock.entityInside`.
        data.stuck = Vec3::new(0.25, f64::from(0.05_f32), 0.25);
        data.fall_distance = 0.0;
    }
    if inside.powder_snow.is_some() {
        // `PowderSnowBlock.entityInside` (the snowflakes are collected on the way).
        data.stuck = Vec3::new(f64::from(0.9_f32), 1.5, f64::from(0.9_f32));
        data.fall_distance = 0.0;
    }
    let water = inside.water_visited;
    if !inside.burns() && data.fire_ticks == 0 {
        return water;
    }
    let immune = fire_immune(data, world.types);
    let previous = data.fire_ticks;
    let was_on_fire = !immune && previous > 0;
    for step in inside.steps() {
        if let Some(damage) = step.fire {
            // `BaseFireBlock.fireIgnite`, then the fire damage of every fire block touched
            // (`runAfter` per block; items have no invulnerability time).
            if !immune {
                if data.fire_ticks < 0 {
                    data.fire_ticks += 1;
                }
                if data.fire_ticks >= 0 {
                    data.fire_ticks = data.fire_ticks.max(160);
                }
            }
            for _ in 0..step.fire_blocks.max(1) {
                hurt(data, world.types, world.types.in_fire, damage, burn);
            }
        }
        if step.lava_blocks > 0 && !immune {
            // `lavaIgnite` once per step, then `lavaHurt` for every lava block touched.
            data.fire_ticks = data.fire_ticks.max(300);
            for _ in 0..step.lava_blocks {
                let before = burn.hurts;
                hurt(data, world.types, world.types.lava, 4.0, burn);
                // `shouldPlayLavaHurtSound`: every tenth tick, and when the item is destroyed.
                if burn.hurts > before && (data.health <= 0 || data.tick_count.is_multiple_of(10)) {
                    burn.lava_sounds.push(2.0 + data.next_float() * 0.4);
                }
            }
        }
        if data.fire_ticks > 0 {
            // `runBefore(EXTINGUISH)` of powder snow and cauldrons: a burning item melts the
            // snow and lowers the cauldron.
            if let Some(snow) = step.melt_snow {
                burn.melt_snow.get_or_insert(snow);
            }
            if let Some(cauldron) = step.cauldron {
                burn.cauldron_fire.get_or_insert(cauldron);
            }
        }
        if step.extinguish && data.fire_ticks > 0 {
            // `EXTINGUISH`: `clearFire`.
            data.fire_ticks = 0;
        }
    }
    if data.fire_ticks > 0 {
        // `isInRain`: `clearFire`.
        let feet = BlockPos::new(floor(pos.x), floor(pos.y), floor(pos.z));
        let top = BlockPos::new(feet.x, floor(pos.y + 0.25), feet.z);
        if (world.raining_at)(feet) || (world.raining_at)(top) {
            data.fire_ticks = 0;
        }
    }
    if was_on_fire && data.fire_ticks <= 0 {
        let pitch = data.with_random(|r| 1.6 + (r.next_float() - r.next_float()) * 0.4);
        burn.extinguished = Some(pitch);
    }
    // Not burning and not ignited this tick: `-getFireImmuneTicks()`.
    if data.fire_ticks <= 0 && data.fire_ticks <= previous {
        data.fire_ticks = 0;
    }
    water
}

/// `BubbleColumnBlock.entityInside`: the column pulls the item down or pushes it up, harder at
/// its top (`onAboveBubbleColumn`, whose particles the caller sends) than inside
/// (`onInsideBubbleColumn`, which resets the fall distance).
fn bubble_column(
    data: &mut ItemData,
    cell: &crate::survival::inside::Cell,
    world: &FireWorld<'_>,
    burn: &mut Burn,
    v: &mut Vec3,
) {
    let above = BlockPos::new(cell.pos.x, cell.pos.y + 1, cell.pos.z);
    let above = world
        .blocks
        .block_state(above)
        .unwrap_or(hybrid_data::block::BlockState::AIR);
    let (top, y) = crate::block::bubble::drag(above, cell.state, v.y);
    v.y = y;
    if top {
        if let Some(slot) = burn.bubble_tops.iter_mut().find(|t| t.is_none()) {
            *slot = Some(cell.pos);
        }
    } else {
        data.fall_distance = 0.0;
    }
}

/// `Entity.doWaterSplashEffect`: the sound and the `SPLASH` game event.
fn splash_effects(level: &mut crate::state::Level, id: EntityId, splash: Splash) {
    let pos = splash.pos;
    level.play_sound(
        None,
        pos.x,
        pos.y,
        pos.z,
        crate::block::sound_id(names::sound_event::ENTITY_GENERIC_SPLASH),
        crate::output::SOUND_AMBIENT,
        splash.volume,
        splash.pitch,
    );
    level.game_event(
        crate::game_events::events().splash,
        pos,
        crate::level::game_event::GameEventContext::of(Some(id)),
    );
}

pub(crate) fn snow_particles(level: &mut crate::state::Level, pos: Vec3, snowflakes: &[i32]) {
    for &snow_y in snowflakes {
        use hybrid_base::random::RandomSource;
        let r = level.random();
        if r.next_boolean() {
            let vx = (r.next_float() * 2.0 - 1.0) * 0.083_333_336;
            let vz = (r.next_float() * 2.0 - 1.0) * 0.083_333_336;
            level.send_particles_packet(crate::level::particles::snowflake(
                Vec3::new(pos.x, f64::from(snow_y + 1), pos.z),
                vx,
                vz,
            ));
        }
    }
}

/// Tells the world what fire, lava and water did to the item entity `id` ([`Burn`]): the
/// splashes, the `ENTITY_DAMAGE` game events, the burn and extinguish sounds, and for a
/// destroyed item the contents it leaves (`Item.onDestroyed`) and its removal.
pub fn burn_effects(level: &mut crate::state::Level, id: EntityId, burn: &Burn) {
    let Some(e) = level.entities.store.get(id) else {
        return;
    };
    let pos = e.pos();
    snow_particles(level, pos, &burn.snowflakes);
    if let Some(snow) = burn.melt_snow
        && level.settings.mob_griefing
        && crate::hook_events::change_block_in(level, id, snow, BlockState::AIR)
    {
        level.destroy_block(snow, false, None);
    }
    if let Some(cauldron) = burn.cauldron_fire {
        crate::block::cauldron::burning_inside(level, cauldron);
    }
    // `entityInside` of pressure plates, tripwire and kin, in the order the item met them.
    for block in burn.inside.into_iter().flatten() {
        if !level.entities.store.contains(id) {
            return;
        }
        level.entity_inside(block, id);
    }
    for top in burn.bubble_tops.into_iter().flatten() {
        crate::block::bubble::send_particles(level, top);
    }
    if let Some(splash) = burn.splash_before {
        splash_effects(level, id, splash);
    }
    for _ in 0..burn.hurts {
        level.game_event(
            crate::game_events::events().entity_damage,
            pos,
            crate::level::game_event::GameEventContext::of(None),
        );
    }
    for &pitch in &burn.lava_sounds {
        level.play_sound(
            None,
            pos.x,
            pos.y,
            pos.z,
            crate::block::sound_id(names::sound_event::ENTITY_GENERIC_BURN),
            crate::output::SOUND_NEUTRAL,
            0.4,
            pitch,
        );
    }
    if let Some(pitch) = burn.extinguished {
        level.play_sound(
            None,
            pos.x,
            pos.y,
            pos.z,
            crate::block::sound_id(names::sound_event::ENTITY_GENERIC_EXTINGUISH_FIRE),
            crate::output::SOUND_NEUTRAL,
            0.7,
            pitch,
        );
    }
    if burn.bounced {
        level.game_event(
            crate::game_events::events().bounce,
            pos,
            crate::level::game_event::GameEventContext::of(Some(id)),
        );
    }
    if let Some(on) = burn.step_on
        && level.entities.store.contains(id)
        && crate::block::contact::has_step_on(level.block(on).block())
    {
        crate::block::contact::step_on(level, on, id);
    }
    // Paper's `EntityLandEvent`: cancelled, the landing does nothing.
    if let Some((at, on, distance)) = burn.landed
        && crate::gameplay_actions::entity_land(level, &level.entities, id, on, distance).is_some()
    {
        let on_state = level.block(on);
        // `Block.fallOn`: only farmland draws for an item (`nextFloat() < fallDistance - 0.5`
        // comes before its `LivingEntity` check).
        if on_state.block() == hybrid_data::block::ids::FARMLAND {
            let _ = hybrid_base::random::RandomSource::next_float(level.random());
        } else if on_state.block() == hybrid_data::block::ids::HONEY_BLOCK {
            crate::block::contact::honey_fall_on(level, id, crate::output::SOUND_AMBIENT);
        }
        level.game_event(
            crate::game_events::events().hit_ground,
            at,
            crate::level::game_event::GameEventContext::with_state(Some(id), on_state),
        );
    }
    if let Some(splash) = burn.splash_after {
        splash_effects(level, id, splash);
    }
    if burn.destroyed {
        let contents = level
            .entities
            .item_mut(id)
            .map(|d| take_destroyed_contents(&mut d.stack))
            .unwrap_or_default();
        for stack in contents {
            crate::block::drops::spawn_item_moving(level, pos, stack, None, 0, None);
        }
        level.despawn_for(id, crate::gameplay_actions::remove_cause::DEATH);
    }
}

/// `Item.onDestroyed` of a destroyed item entity's stack: a bundle (`BundleItem`) or a block
/// item with a `container` (`BlockItem`) is emptied; the stacks to drop.
pub fn take_destroyed_contents(stack: &mut ItemStack) -> Vec<ItemStack> {
    if let Some(items) = hybrid_item::bundle::items(stack) {
        hybrid_item::bundle::set_items(stack, &[]);
        return items;
    }
    if item::item_id(stack).block().is_none() {
        return Vec::new();
    }
    let Some(value) = stack
        .component(hybrid_protocol::components::ids::CONTAINER)
        .map(<[u8]>::to_vec)
    else {
        return Vec::new();
    };
    // `set(CONTAINER, EMPTY)`: the empty contents are the default.
    stack
        .patch_mut()
        .unset(hybrid_protocol::components::ids::CONTAINER);
    hybrid_protocol::item::decode_container_contents(&value)
        .map(|items| items.into_iter().filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

/// `ItemEntity.areMergable`.
pub fn are_mergable(a: &ItemStack, b: &ItemStack) -> bool {
    b.count.saturating_add(a.count) <= item::max_stack_size(b) && a.same_item_same_components(b)
}

/// `ItemEntity.merge(toStack, fromStack, 64)`: the new `to` stack; `from` shrinks.
pub fn merge_stacks(to: &ItemStack, from: &mut ItemStack) -> ItemStack {
    merge_stacks_max(to, from, 64)
}

/// `ItemEntity.merge(toStack, fromStack, maxCount)`.
pub fn merge_stacks_max(to: &ItemStack, from: &mut ItemStack, max: i32) -> ItemStack {
    let delta = (item::max_stack_size(to).min(max) - to.count).min(from.count);
    let new_to = to.with_count(to.count + delta);
    from.shrink(delta);
    new_to
}

/// The collision boxes of the blocks around `area` (`Level.getBlockCollisions`, without the
/// world border and entity shapes).
/// `bottom` is the entity's feet (its collision context, see
/// [`crate::mob::physics::context_shape`]).
fn block_boxes(
    area: &Aabb,
    bottom: Option<f64>,
    block: &dyn crate::mob::physics::Blocks,
    out: &mut Vec<Aabb>,
) {
    out.clear();
    let x0 = floor(area.min_x - 1.0e-7) - 1;
    let x1 = floor(area.max_x + 1.0e-7) + 1;
    let y0 = floor(area.min_y - 1.0e-7) - 1;
    let y1 = floor(area.max_y + 1.0e-7) + 1;
    let z0 = floor(area.min_z - 1.0e-7) - 1;
    let z1 = floor(area.max_z + 1.0e-7) + 1;
    for x in x0..=x1 {
        for z in z0..=z1 {
            for y in y0..=y1 {
                let pos = BlockPos::new(x, y, z);
                let state = block.state(pos);
                if state.is_air() {
                    continue;
                }
                let (dx, dy, dz) = (f64::from(x), f64::from(y), f64::from(z));
                if crate::mob::physics::has_dynamic_boxes(state) {
                    let mut moving = Vec::new();
                    crate::mob::physics::dynamic_boxes(block, state, pos, &mut moving);
                    for b in moving {
                        let shape = Aabb::new(
                            b[0] + dx,
                            b[1] + dy,
                            b[2] + dz,
                            b[3] + dx,
                            b[4] + dy,
                            b[5] + dz,
                        );
                        if shape.intersects(area) {
                            out.push(shape);
                        }
                    }
                    continue;
                }
                // `BlockCollisions`: the whole shape when it overlaps the area (touching is not
                // enough), so even its boxes beside the area make `Shapes.collide` drop a
                // movement below 1.0E-7.
                let start = out.len();
                let mut overlaps = false;
                let (ox, oz) = crate::mob::physics::collision_offset(state, x, z);
                for b in crate::mob::physics::context_shape(state, dy, bottom) {
                    let shape = Aabb::new(
                        (b[0] + ox) + dx,
                        b[1] + dy,
                        (b[2] + oz) + dz,
                        (b[3] + ox) + dx,
                        b[4] + dy,
                        (b[5] + oz) + dz,
                    );
                    overlaps |= shape.intersects(area);
                    out.push(shape);
                }
                if !overlaps {
                    out.truncate(start);
                }
            }
        }
    }
}

/// The result of `Entity.move`.
#[derive(Clone, Copy, Debug)]
pub struct Moved {
    /// The new position.
    pub pos: Vec3,
    /// The movement after collisions.
    pub movement: Vec3,
    /// Collided horizontally on x / z, vertically.
    pub hit_x: bool,
    pub hit_y: bool,
    pub hit_z: bool,
    /// The entity moved (`Entity.move` drops a tiny rest of a blocked movement).
    pub applied: bool,
}

/// `Entity.collide` + `move` for an entity of `half_width` and `height` without step-up;
/// `solid` are the boxes of the entities it collides with (`getEntityCollisions`).
pub fn move_with_collisions(
    pos: Vec3,
    half_width: f64,
    height: f64,
    movement: Vec3,
    block: &dyn crate::mob::physics::Blocks,
    solid: &[Aabb],
) -> Moved {
    move_falling(pos, half_width, height, movement, block, solid, false)
}

fn move_falling(
    pos: Vec3,
    half_width: f64,
    height: f64,
    movement: Vec3,
    block: &dyn crate::mob::physics::Blocks,
    solid: &[Aabb],
    fast_fall: bool,
) -> Moved {
    let b = Aabb::new(
        pos.x - half_width,
        pos.y,
        pos.z - half_width,
        pos.x + half_width,
        pos.y + height,
        pos.z + half_width,
    );
    thread_local! {
        static COLLIDERS: std::cell::RefCell<Vec<crate::mob::physics::Collider>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    let moved = COLLIDERS.with_borrow_mut(|colliders| {
        crate::mob::physics::collide_with_entities(
            block,
            b,
            movement,
            0.0,
            false,
            colliders,
            false,
            if fast_fall {
                crate::mob::physics::SnowCollision::Falling
            } else {
                crate::mob::physics::SnowCollision::None
            },
            true,
            solid,
        )
    });
    let (x, y, z) = (moved.x, moved.y, moved.z);
    // `Entity.move`: a tiny remaining movement that collisions mostly ate is not applied.
    let length = x * x + y * y + z * z;
    let wanted = movement.x * movement.x + movement.y * movement.y + movement.z * movement.z;
    let applies = length > 1.0e-7 || wanted - length < 1.0e-7;
    // `Mth.equal`: within the float 1.0E-5F.
    let equal = |a: f64, b: f64| (b - a).abs() < f64::from(1.0e-5_f32);
    Moved {
        pos: if applies {
            Vec3::new(pos.x + x, pos.y + y, pos.z + z)
        } else {
            pos
        },
        movement: Vec3::new(x, y, z),
        hit_x: !equal(movement.x, x),
        hit_y: y != movement.y,
        hit_z: !equal(movement.z, z),
        applied: applies,
    }
}

/// Whether the box of an entity collides with any block (`noCollision(entity, box)`
/// negated).
pub fn collides(
    b: &Aabb,
    block: &dyn crate::mob::physics::Blocks,
    scratch: &mut Vec<Aabb>,
) -> bool {
    collides_in_context(b, Some(b.min_y), block, scratch)
}

/// [`collides`] in the collision context of an entity with its feet at `bottom`, `None` for
/// the empty context (`noCollision(box)`).
pub fn collides_in_context(
    b: &Aabb,
    bottom: Option<f64>,
    block: &dyn crate::mob::physics::Blocks,
    scratch: &mut Vec<Aabb>,
) -> bool {
    block_boxes(b, bottom, block, scratch);
    scratch.iter().any(|s| s.intersects(b))
}

/// What one tick of an item entity did.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ticked {
    /// New position.
    pub pos: Vec3,
    /// New velocity.
    pub velocity: Vec3,
    /// On ground after the move.
    pub on_ground: bool,
    /// The velocity changed noticeably (`needsSync`).
    pub needs_sync: bool,
    /// `horizontalCollision` and `verticalCollision` of the move, `None` without one (they
    /// stay as they were).
    pub collision: Option<(bool, bool)>,
    /// The entity crossed a block boundary (merges every 2 ticks instead of 40).
    pub moved_block: bool,
    /// The entity is gone (empty stack, lifetime over or below the world).
    pub discard: bool,
}

/// Inputs of one item entity tick.
#[derive(Clone, Copy, Debug)]
pub struct TickInput {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub on_ground: bool,
    pub network_id: i32,
    /// Lowest block y of the world.
    pub min_y: i32,
    /// Ticks until an item despawns (`LIFETIME`, 6000 in Vanilla).
    pub lifetime: i16,
    /// The dimension's `fast_lava` attribute: lava pushes three times as hard.
    pub fast_lava: bool,
    /// `NoGravity`: `getGravity()` is 0.
    pub no_gravity: bool,
    /// Paper's `frictionState` ([`crate::state::Entities::friction`]).
    pub friction: Option<bool>,
}

/// `Entity.getBlockSpeedFactor`: the block at the item, else (when that is neither water nor
/// a bubble column and has the factor 1) the block below that affects its movement.
pub(crate) fn block_speed_factor(
    block: &dyn crate::mob::physics::Blocks,
    pos: Vec3,
    supporting: Option<BlockPos>,
    below_offset: f32,
) -> f32 {
    let state = block.state(BlockPos::containing(pos.x, pos.y, pos.z));
    let here = state.block().info().speed_factor;
    let name = state.block().name();
    if here != 1.0 || name == names::block::WATER || name == names::block::BUBBLE_COLUMN {
        return here;
    }
    let below = on_pos(block, pos, supporting, below_offset);
    block.state(below).block().info().speed_factor
}

/// `checkSupportingBlock(onGround, movement)` after a move of the item to `pos`.
fn check_supporting_block(
    data: &mut ItemData,
    block: &dyn crate::mob::physics::Blocks,
    on_ground: bool,
    pos: Vec3,
    movement: Vec3,
) {
    let mut s = crate::mob::supporting::SupportingBlock {
        pos: data.supporting,
        no_blocks: data.ground_no_blocks,
    };
    let snow = if data.fall_distance > 2.5 {
        crate::mob::physics::SnowCollision::Falling
    } else {
        crate::mob::physics::SnowCollision::None
    };
    s.check(block, on_ground, &body_at(pos), pos, Some(movement), snow);
    data.supporting = s.pos;
    data.ground_no_blocks = s.no_blocks;
}

/// The boxes of the entities the item entity `id` may collide with in its next move, into
/// `out` (empty in a world without boats, shulkers or happy ghasts).
pub fn solid_boxes(ents: &crate::state::Entities, id: EntityId, out: &mut Vec<Aabb>) {
    out.clear();
    if let Some(e) = ents.store.get(id) {
        let area = solid_area(e.pos(), e.velocity());
        crate::block::piston::solid_entity_boxes(ents, id, area, out);
    }
}

/// The area around an item entity at `pos` with `velocity` that holds every box its next move
/// can collide with (more boxes than `getEntityCollisions` finds do not change the move).
pub fn solid_area(pos: Vec3, velocity: Vec3) -> Aabb {
    body_at(pos).inflate(
        velocity.x.abs() + 1.0,
        velocity.y.abs() + 1.0,
        velocity.z.abs() + 1.0,
    )
}

/// The bounding box of an item entity at `pos`.
fn body_at(pos: Vec3) -> Aabb {
    Aabb::new(
        pos.x - 0.125,
        pos.y,
        pos.z - 0.125,
        pos.x + 0.125,
        pos.y + 0.25,
        pos.z + 0.125,
    )
}

/// The fluid movement or gravity of [`tick`].
#[inline]
fn fluid_movement(
    contact: &crate::survival::blocks::FluidContact,
    no_gravity: bool,
    mut v: Vec3,
) -> Vec3 {
    let deep = f64::from(0.1_f32);
    if contact.water_height > deep {
        // `setUnderwaterMovement`: float constants widened to double.
        let m = f64::from(0.99_f32);
        let rise = if v.y < f64::from(0.06_f32) {
            f64::from(5.0e-4_f32)
        } else {
            0.0
        };
        v = Vec3::new(v.x * m, v.y + rise, v.z * m);
    } else if contact.lava_height > deep {
        // `setUnderLavaMovement`.
        let m = f64::from(0.95_f32);
        let rise = if v.y < f64::from(0.06_f32) {
            f64::from(5.0e-4_f32)
        } else {
            0.0
        };
        v = Vec3::new(v.x * m, v.y + rise, v.z * m);
    } else if !no_gravity {
        // `applyGravity`: `add(0, -0.04, 0)`, which turns Java's -0.0 into 0.0.
        v = Vec3::new(v.x + 0.0, v.y - 0.04, v.z + 0.0);
    }
    v
}

/// The colliding move of [`tick`] (not in `noPhysics`), recording its way.
#[inline]
fn move_item(
    data: &mut ItemData,
    old: Vec3,
    (v, delta): (&mut Vec3, &mut Vec3),
    block: &dyn crate::mob::physics::Blocks,
    solid: &[Aabb],
) -> Moved {
    let half = 0.125;
    let height = 0.25;
    if data.stuck.length_sqr() > 1.0e-7 {
        // `stuckSpeedMultiplier`: the slowed move, then the item stands still.
        *delta = v.multiply(data.stuck.x, data.stuck.y, data.stuck.z);
        data.stuck = Vec3::ZERO;
        *v = Vec3::ZERO;
    }
    let moved = move_falling(
        old,
        half,
        height,
        *delta,
        block,
        solid,
        data.fall_distance > 2.5,
    );
    // `Entity.move` records its way; without one the item is walked where it is.
    data.last_movement = Some(if moved.applied {
        crate::survival::inside::Movement {
            from: old,
            to: moved.pos,
            original: Some(*delta),
        }
    } else {
        crate::survival::inside::Movement::still(old)
    });
    moved
}

/// The vertical speed after `moved` hit a block below or above (`restituteMovementAfterCollisions`
/// of [`tick`]).
#[inline]
fn bounce_y(
    moved: &Moved,
    delta: Vec3,
    vy: f64,
    block: &dyn crate::mob::physics::Blocks,
    burn: &mut Burn,
) -> f64 {
    let gravity = 0.04;
    let effect = block.state(BlockPos::containing(
        moved.pos.x,
        moved.pos.y - f64::from(0.2_f32),
        moved.pos.z,
    ));
    let restitution = if delta.y < 0.0
        && -vy > gravity
        && !crate::block::block_tags()
            .suppresses_bounce
            .contains(effect)
    {
        crate::block::tnt::block_bounciness(effect.block())
    } else {
        0.0
    };
    if restitution > 0.0 {
        let portion = moved.movement.y / vy;
        let drag = 1.0 + portion * (f64::from(0.98_f32) - 1.0);
        burn.bounced = true;
        (portion * gravity - vy) * drag * restitution
    } else {
        // `(0 - y) * 1 * 0`: a resting 0.0 stays positive.
        (0.0 - vy) * 0.0
    }
}

/// The air drag and ground friction of [`tick`] after the move.
#[inline]
fn friction(
    mut v: Vec3,
    out: &Ticked,
    friction: Option<bool>,
    block: &dyn crate::mob::physics::Blocks,
    supporting: Option<BlockPos>,
) -> Vec3 {
    // `getAirDrag()` and the ground friction are floats, widened to double.
    let air_drag = 0.98_f32;
    let mut ground = air_drag;
    // Paper's `frictionState`: true takes the ground's friction also in the air, false
    // keeps the horizontal speed.
    if out.on_ground || friction == Some(true) {
        // `getBlockPosBelowThatAffectsMyMovement`.
        let below = block.state(on_pos(block, out.pos, supporting, 0.999_999));
        ground = air_drag * below.block().info().friction;
    }
    if friction == Some(false) {
        ground = 1.0;
    }
    let (ground, air_drag) = (f64::from(ground), f64::from(air_drag));
    v = Vec3::new(v.x * ground, v.y * air_drag, v.z * ground);
    if out.on_ground && v.y < 0.0 {
        v.y *= -0.5;
    }
    v
}

/// `ItemEntity.tick` without merging (the caller merges with the returned rate): the fluids
/// (`fluids` of a bounding box), fire and lava (into `burn`), the movement and the lifetime.
/// `solid` holds the boxes of the entities near it that it collides with
/// ([`solid_area`]).
#[allow(
    clippy::too_many_arguments,
    reason = "the Vanilla method's inputs, passed as plain values"
)]
pub fn tick(
    data: &mut ItemData,
    input: TickInput,
    solid: &[Aabb],
    block: &dyn crate::mob::physics::Blocks,
    fluids: &dyn Fn(Aabb) -> Fluids,
    fire: &FireWorld<'_>,
    scratch: &mut Vec<Aabb>,
    burn: &mut Burn,
) -> Ticked {
    let mut out = Ticked {
        pos: input.pos,
        velocity: input.velocity,
        on_ground: input.on_ground,
        ..Ticked::default()
    };
    if data.stack.is_empty() || input.pos.y < f64::from(input.min_y) - 64.0 {
        out.discard = true;
        return out;
    }
    let first_tick = data.tick_count == 0;
    data.tick_count = data.tick_count.wrapping_add(1);
    let old = input.pos;
    let mut v = input.velocity;
    let body = body_at(old);
    // `Entity.baseTick`: the fluids, then the fire.
    let touched = fluids(body);
    let contact = touched.0;
    let (_, splash) =
        update_fluid_interaction(data, touched, first_tick, input.fast_lava, old, &mut v);
    burn.splash_before = splash;
    base_tick_fire(data, !first_tick && contact.in_lava(), fire, burn);
    if burn.destroyed {
        return out;
    }
    if data.pickup_delay > 0 && data.pickup_delay != NEVER_PICK_UP {
        data.pickup_delay -= 1;
    }
    let old_velocity = v;
    let (mut fall_y, mut water_visited, mut fall_check) = (0.0, false, false);
    // `getFluidHeight(tag) > 0.1F`.
    v = fluid_movement(&contact, input.no_gravity, v);
    let no_physics = stuck_inside(&body, block, solid, scratch);
    if no_physics {
        v = move_towards_closest_space(old, (body.min_y + body.max_y) / 2.0, v, block, &mut || {
            data.next_float()
        });
    }
    data.no_physics = no_physics;
    let horizontal = v.x * v.x + v.z * v.z;
    let skip_move = input.on_ground
        && horizontal <= f64::from(1.0e-5_f32)
        && !data
            .tick_count
            .wrapping_add(u32::from_ne_bytes(input.network_id.to_ne_bytes()))
            .is_multiple_of(4);
    if !skip_move {
        let mut delta = v;
        let moved = if no_physics {
            Moved {
                pos: Vec3::new(old.x + v.x, old.y + v.y, old.z + v.z),
                movement: v,
                hit_x: false,
                hit_y: false,
                hit_z: false,
                applied: true,
            }
        } else {
            move_item(data, old, (&mut v, &mut delta), block, solid)
        };
        if no_physics {
            // `applyEffectsFromBlocks` keeps the straight way of a `noPhysics` move for the
            // next resting tick (`applyEffectsFromBlocksForLastMovements`).
            data.last_movement = Some(crate::survival::inside::Movement::plain(old, moved.pos));
        }
        out.pos = moved.pos;
        out.collision = Some((moved.hit_x || moved.hit_z, moved.hit_y));
        // `Entity.move` with `noPhysics` leaves the ground flag as it was.
        if !no_physics {
            out.on_ground = moved.hit_y && delta.y < 0.0;
            check_supporting_block(data, block, out.on_ground, out.pos, moved.movement);
        }
        // The height the recorded move went (`applyEffectsFromBlocks` sums it, 26.4).
        fall_y = if moved.applied {
            moved.pos.y - old.y
        } else {
            0.0
        };
        v = restitute(&moved, delta, v, block, burn);
        // `applyEffectsFromBlocks`: `SlimeBlock.stepOn` slows a resting item.
        if !no_physics {
            v = slime_step(block, &out, data.supporting, v);
        }
        if !no_physics && let Some(movement) = data.last_movement {
            water_visited =
                inside_blocks_fire(data, movement, (out.pos, out.on_ground), fire, burn, &mut v);
            fall_check = true;
        }
        // `Entity.move`: `getBlockSpeedFactor` (soul sand, honey) slows the horizontal motion.
        if !no_physics {
            let factor = f64::from(block_speed_factor(
                block,
                out.pos,
                data.supporting,
                0.999_999,
            ));
            v = Vec3::new(v.x * factor, v.y, v.z * factor);
        }
        v = friction(v, &out, input.friction, block, data.supporting);
    } else if !no_physics {
        // `applyEffectsFromBlocksForLastMovements`: `SlimeBlock.stepOn` of a resting item, then
        // the blocks on the way of its last move.
        v = slime_step(block, &out, data.supporting, v);
        if let Some(movement) = data.last_movement {
            water_visited =
                inside_blocks_fire(data, movement, (out.pos, out.on_ground), fire, burn, &mut v);
            // The last move's fall counts again (`applyEffectsFromBlocksForLastMovements`).
            fall_y = movement.to.y - movement.from.y;
            fall_check = true;
        }
    }
    if fall_check {
        let in_water = water_visited || contact.in_water();
        update_fall(
            data,
            fall_y,
            (in_water, contact.in_lava()),
            &out,
            block,
            burn,
        );
    }
    // `applyEffectsFromBlocks` on the way of the move, for a resting item on the way of its
    // last one (`isAffectedByBlocks`): `stepOn` of the block below, then `entityInside`.
    if !no_physics && out.on_ground {
        let on = on_pos(block, out.pos, data.supporting, 0.2);
        if crate::block::contact::has_step_on(block.state(on).block()) {
            burn.step_on = Some(on);
        }
    }
    out.moved_block = floor(old.x) != floor(out.pos.x)
        || floor(old.y) != floor(out.pos.y)
        || floor(old.z) != floor(out.pos.z);
    // The second `updateFluidInteraction`, where the item is now.
    let touched = if out.pos == old {
        touched
    } else {
        fluids(body_at(out.pos))
    };
    let (in_fluid, splash) =
        update_fluid_interaction(data, touched, false, input.fast_lava, out.pos, &mut v);
    burn.splash_after = splash;
    out.velocity = v;
    let dx = v.x - old_velocity.x;
    let dy = v.y - old_velocity.y;
    let dz = v.z - old_velocity.z;
    out.needs_sync = in_fluid || dx * dx + dy * dy + dz * dz > 0.01;
    out
}

/// The end of `ItemEntity.tick`, after `mergeWithNeighbours`: `age++` (not for an unlimited
/// lifetime), then whether it reached `lifetime` and is discarded.
pub fn age_tick(data: &mut ItemData, lifetime: i16) -> bool {
    if data.age != UNLIMITED_LIFETIME {
        data.age = data.age.saturating_add(1);
    }
    data.age >= lifetime && data.age != UNLIMITED_LIFETIME
}

/// `state.isCollisionShapeFullBlock(level, pos)`: a moving piston's shape comes from its block
/// entity (it has a dynamic shape), so it is full only where the moved block stands whole.
fn collision_full_block(block: &dyn crate::mob::physics::Blocks, pos: BlockPos) -> bool {
    let state = block.state(pos);
    if !crate::mob::physics::has_dynamic_boxes(state) {
        return state.has(block_flags::COLLISION_FULL_BLOCK);
    }
    let mut boxes = Vec::new();
    crate::mob::physics::dynamic_boxes(block, state, pos, &mut boxes);
    // `Block.isShapeFullBlock`: the union is exactly the unit cube.
    if boxes
        .iter()
        .any(|b| b[0] < 0.0 || b[1] < 0.0 || b[2] < 0.0 || b[3] > 1.0 || b[4] > 1.0 || b[5] > 1.0)
    {
        return false;
    }
    let cuts = |axis: usize| {
        let mut c = vec![0.0, 1.0];
        for b in &boxes {
            c.push(b[axis]);
            c.push(b[axis + 3]);
        }
        c.sort_by(f64::total_cmp);
        c.dedup();
        c
    };
    let (xs, ys, zs) = (cuts(0), cuts(1), cuts(2));
    xs.windows(2).all(|x| {
        ys.windows(2).all(|y| {
            zs.windows(2).all(|z| {
                let p = [
                    (x[0] + x[1]) / 2.0,
                    (y[0] + y[1]) / 2.0,
                    (z[0] + z[1]) / 2.0,
                ];
                boxes
                    .iter()
                    .any(|b| (0..3).all(|a| b[a] < p[a] && p[a] < b[a + 3]))
            })
        })
    })
}

/// `Entity.moveTowardsClosestSpace`: pushes an entity stuck in a block out of it.
pub(crate) fn move_towards_closest_space(
    pos: Vec3,
    y: f64,
    velocity: Vec3,
    block: &dyn crate::mob::physics::Blocks,
    random_float: &mut dyn FnMut() -> f32,
) -> Vec3 {
    let base = BlockPos::new(floor(pos.x), floor(y), floor(pos.z));
    let delta = [
        pos.x - f64::from(base.x),
        y - f64::from(base.y),
        pos.z - f64::from(base.z),
    ];
    // North, south, west, east, up: (axis, positive).
    let dirs: [(usize, bool, [i32; 3]); 5] = [
        (2, false, [0, 0, -1]),
        (2, true, [0, 0, 1]),
        (0, false, [-1, 0, 0]),
        (0, true, [1, 0, 0]),
        (1, true, [0, 1, 0]),
    ];
    let mut best = (1, true);
    let mut closest = f64::MAX;
    for (axis, positive, [dx, dy, dz]) in dirs {
        let n = BlockPos::new(
            base.x.wrapping_add(dx),
            base.y.wrapping_add(dy),
            base.z.wrapping_add(dz),
        );
        if !collision_full_block(block, n) {
            let axis_delta = delta.get(axis).copied().unwrap_or(0.0);
            let distance = if positive {
                1.0 - axis_delta
            } else {
                axis_delta
            };
            if distance < closest {
                closest = distance;
                best = (axis, positive);
            }
        }
    }
    let speed = f64::from(random_float() * 0.2 + 0.1);
    let step = if best.1 { 1.0 } else { -1.0 };
    let v = Vec3::new(velocity.x * 0.75, velocity.y * 0.75, velocity.z * 0.75);
    match best.0 {
        0 => Vec3::new(step * speed, v.y, v.z),
        1 => Vec3::new(v.x, step * speed, v.z),
        _ => Vec3::new(v.x, v.y, step * speed),
    }
}

/// `!noCollision(this, box.deflate(1.0E-7))`: blocks, then the entities it collides with
/// (`getEntityCollisions` tests the box inflated by 1.0E-7 again).
fn stuck_inside(
    body: &Aabb,
    block: &dyn crate::mob::physics::Blocks,
    solid: &[Aabb],
    scratch: &mut Vec<Aabb>,
) -> bool {
    let inner = body.inflate(-1.0e-7, -1.0e-7, -1.0e-7);
    collides(&inner, block, scratch) || {
        let test = inner.inflate(1.0e-7, 1.0e-7, 1.0e-7);
        solid.iter().any(|s| s.intersects(&test))
    }
}

/// `restituteMovementAfterCollisions` without bounciness of its own: `-v * 0.0` keeps Java's
/// signed zeros; landing fast on a bouncy block (slime, beds, shelf mushrooms) bounces it with
/// 0.8 of the block's restitution.
fn restitute(
    moved: &Moved,
    delta: Vec3,
    mut v: Vec3,
    block: &dyn crate::mob::physics::Blocks,
    burn: &mut Burn,
) -> Vec3 {
    if moved.hit_x {
        v.x = -v.x * 0.0;
    }
    if moved.hit_z {
        v.z = -v.z * 0.0;
    }
    if moved.hit_y {
        v.y = bounce_y(moved, delta, v.y, block, burn);
    }
    v
}

/// `applyEffectsFromBlocks`: `SlimeBlock.stepOn` slows an item resting on slime.
fn slime_step(
    block: &dyn crate::mob::physics::Blocks,
    out: &Ticked,
    supporting: Option<BlockPos>,
    v: Vec3,
) -> Vec3 {
    if out.on_ground
        && block.state(on_pos(block, out.pos, supporting, 0.2)).block()
            == hybrid_data::block::ids::SLIME_BLOCK
    {
        crate::block::contact::slime_step_on(v)
    } else {
        v
    }
}

/// 26.4 `updateFallDistanceAndCheckFallDamage` after the blocks acted: the fall of the move
/// (`fall_y`) times the fluids' multiplier (`fluids`: water touched or visited ends it, lava
/// halves it), and the landing.
fn update_fall(
    data: &mut ItemData,
    fall_y: f64,
    (in_water, in_lava): (bool, bool),
    out: &Ticked,
    block: &dyn crate::mob::physics::Blocks,
    burn: &mut Burn,
) {
    if fall_y < 0.0 {
        data.fall_distance -= fall_y;
    }
    if in_water {
        data.fall_distance = 0.0;
    } else if in_lava {
        data.fall_distance *= 0.5;
    }
    if out.on_ground {
        if data.fall_distance > 0.0 {
            let on = on_pos(block, out.pos, data.supporting, 0.2);
            burn.landed = Some((out.pos, on, data.fall_distance));
        }
        data.fall_distance = 0.0;
    }
}
