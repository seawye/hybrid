//! Dispensers and droppers (`DispenserBlock`, `DropperBlock`) and the dispenser item
//! behaviours (`DispenseItemBehavior.bootStrap`).
//!
//! A rising signal at the block or the block above sets `triggered` and schedules a tick in 4
//! ticks; the tick dispenses from a random non-empty slot ([`dispense_slot`]). A dropper puts
//! one item into the container in front or drops it; a dispenser runs the behaviour of the
//! item ([`behaviour_of`], `DispenserBlock.getDispenseMethod`): every behaviour plays the
//! dispense sound (or the fail click of `OptionalDispenseItemBehavior`) and the smoke
//! animation, and its result replaces the slot's stack.
//!
//! Behaviours that spawn entity kinds the world does not simulate yet (projectiles, fireworks,
//! fireballs, boats, minecarts, armour stands, spawn eggs, the mobs of mob buckets) fall back
//! to `DefaultDispenseItemBehavior`: the item drops. Behaviours on mobs (shearing sheep,
//! brushing armadillos, chests on llamas, saddles and horse armour, sulfur cubes) find no mob
//! and act as in a world without that mob. Golems and the wither are not spawned by placed
//! pumpkins and skulls: a dispenser does not place them, it only equips players.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{
    ArmorStand, BlockNbt, DecorationActions, Game, LevelActions, MinecartActions, MobActions,
    MobShear, MobUndead, PlayerUse, VehicleActions,
};
use hybrid_data::names;

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::PosExt;
use hybrid_data::block::property::{FACING, HONEY_LEVEL, LIT, TRIGGERED, WATERLOGGED};
use hybrid_data::block::{BlockId, BlockKind, BlockState, ids};
use hybrid_data::entity::ids as entity_ids;
use hybrid_data::item::{ItemId, ids as items};
use hybrid_world::entity::EntityId;

use super::container::ContainerRef;
use super::{BlockBehaviour, block_tags, sound_id};
use crate::game_events::events;
use crate::item::{self, ItemStack};
use crate::output::GameEventContext;
use crate::output::SOUND_BLOCKS;
use crate::state::level::Level;
use crate::update;
use equipment::dispense_equipment;
pub(crate) use equipment::equip_sound;

/// `LevelEvent.SOUND_DISPENSER_DISPENSE`.
const DISPENSE_SUCCESS: i32 = 1000;
/// `LevelEvent.SOUND_DISPENSER_FAIL`.
const DISPENSE_FAIL: i32 = 1001;
/// `LevelEvent.PARTICLES_SHOOT_SMOKE`.
const DISPENSE_ANIMATION: i32 = 2000;
/// `LevelEvent.PARTICLES_DESTROY_BLOCK`.
const DESTROY_BLOCK: i32 = 2001;
/// `LevelEvent.PARTICLES_AND_SOUND_PLANT_GROWTH`.
const PLANT_GROWTH: i32 = 1505;
/// `LevelEvent.PARTICLES_AND_SOUND_WAX_ON`.
const WAX_ON: i32 = 3003;
/// `DispenserBlock.TRIGGER_DURATION`.
const TRIGGER_DURATION: i32 = 4;
/// `SoundSource.PLAYERS`.
const SOUND_PLAYERS: u8 = 7;

/// Fills the dispenser and dropper behaviours of `block`.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::DISPENSER || block == ids::DROPPER {
        b.neighbor_changed = Some(neighbor_changed);
        b.tick = Some(tick);
        b.affect_neighbors_after_removal = Some(container_removed);
        b.analog_output = Some(container_signal);
    }
}

/// `DispenserBlock.neighborChanged`.
fn neighbor_changed(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    _source: BlockId,
    _moved: bool,
) {
    let should_trigger = level.has_neighbor_signal(pos) || level.has_neighbor_signal(pos.above());
    let triggered = state.flag(TRIGGERED);
    if should_trigger && !triggered {
        level.schedule_block_tick(pos, state.block(), TRIGGER_DURATION);
        level.set_block(pos, state.set(TRIGGERED, true), update::CLIENTS);
    } else if !should_trigger && triggered {
        level.set_block(pos, state.set(TRIGGERED, false), update::CLIENTS);
    }
}

/// The dispenser being dispensed from (`BlockSource`) and the slot it dispenses.
#[derive(Clone, Copy, Debug)]
struct Source {
    pos: BlockPos,
    facing: Direction,
    slot: usize,
}

impl Source {
    /// The block in front.
    fn target(self) -> BlockPos {
        self.pos.relative(self.facing)
    }
}

/// `dispenseFrom` of the dispenser or dropper at `pos` (Bukkit's `Dispenser.dispense`,
/// `Dropper.drop`): one dispense as on a redstone pulse. False for another block.
pub fn dispense_from(level: &mut Level, pos: BlockPos) -> bool {
    let state = level.block(pos);
    if state.block() != ids::DISPENSER && state.block() != ids::DROPPER {
        return false;
    }
    tick(level, state, pos);
    true
}

/// `DispenserBlock.tick` / `dispenseFrom` and `DropperBlock.dispenseFrom`.
fn tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    let dropper = state.block() == ids::DROPPER;
    let Some(slot) = dispense_slot(level, pos) else {
        hooked::failed(level, pos, state);
        level.level_event(None, DISPENSE_FAIL, pos, 0);
        if !dropper {
            let state = level.block(pos);
            let context = GameEventContext::with_state(None, state);
            level.game_event_block(events().block_activate, pos, context);
        }
        return;
    };
    let container = ContainerRef::Block(pos);
    let stack = container.get(level, slot);
    if stack.is_empty() {
        return;
    }
    if !hooked::pre(level, pos, state, &stack, slot) {
        return;
    }
    // Bukkit's `BlockDispenseEvent`: a cancelled dispense does nothing.
    if let Some(hooks) = level.hooks_for(crate::hooks::EventKind::BlockDispense) {
        let mut ev = crate::hooks::Event {
            pos,
            state: Some(state),
            item: crate::hooks::item_snbt(&stack),
            ..crate::hooks::Event::new(crate::hooks::EventKind::BlockDispense)
        };
        let writes = level.plugin_writes();
        hooks.event_level(&mut crate::hooks::LentLevel::with_entities(level), &mut ev);
        if ev.cancelled {
            return;
        }
        // Handlers that wrote the world: the dispenser must still hold the stack it read,
        // else nothing goes out this time (no stale copy is dispensed).
        if writes != level.plugin_writes()
            && (level.block(pos) != state || container.get(level, slot) != stack)
        {
            return;
        }
        // Bukkit: a plugin's replacement is dispensed by its own behaviour instead and the
        // slot keeps its stack.
        let replaced = ev.item_out.as_deref().and_then(crate::hooks::parse_item);
        if let Some(item) = replaced.filter(|s| !s.is_empty()) {
            let facing = state.get(FACING).unwrap_or(Direction::North);
            let behaviour = if dropper {
                Behaviour::Default
            } else {
                behaviour_of(level.game_data(), &item)
            };
            dispense(level, Source { pos, facing, slot }, item, behaviour);
            return;
        }
    }
    let facing = state.get(FACING).unwrap_or(Direction::North);
    let source = Source { pos, facing, slot };
    let remaining = if dropper {
        // `HopperBlockEntity.getContainerAt`: the block container in front, else a random
        // container entity (chest or hopper minecart, chest boat) at its centre.
        let front = pos.relative(facing);
        let centre = Vec3::new(
            f64::from(front.x) + 0.5,
            f64::from(front.y) + 0.5,
            f64::from(front.z) + 0.5,
        );
        let target = ContainerRef::at_point(level, centre);
        let writes = level.plugin_writes();
        let moved =
            target.and_then(|into| super::hopper::move_event(level, container, into, &stack, None));
        // Plugins that wrote the world during the event: the slot keeps what they left there,
        // no stale copy goes back.
        if let Some(into) = target
            && !super::hopper::unchanged_by_plugins(level, writes, (container, slot, &stack), into)
        {
            return;
        }
        match (target, moved) {
            (Some(_), None) => stack,
            // `DropperBlock.dispenseFrom`: one item into the container in front (if not cancelled).
            (Some(into), Some(moved)) => {
                // A stack plugins put in its place goes in instead of the dropper's item, which
                // stays (Bukkit's `InventoryMoveItemEvent.setItem`).
                let own = moved == stack.with_count(1);
                let rest = super::hopper::add_item(
                    level,
                    Some(container),
                    into,
                    moved,
                    Some(facing.opposite()),
                );
                let mut remaining = stack;
                if own && rest.is_empty() {
                    remaining.shrink(1);
                }
                remaining
            }
            (None, _) => dispense(level, source, stack, Behaviour::Default),
        }
    } else {
        let behaviour = behaviour_of(level.game_data(), &stack);
        dispense(level, source, stack, behaviour)
    };
    set_item(level, source, remaining);
}

/// `RandomizableContainerBlockEntity.setItem`: the slot's stack, then `setChanged`.
fn set_item(level: &mut Level, source: Source, stack: ItemStack) {
    ContainerRef::Block(source.pos).set(level, source.slot, stack);
    super::container::set_changed(level, source.pos);
}

// --- Behaviour registry ----------------------------------------------------------------------

/// A dispenser item behaviour (`DispenseItemBehavior`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behaviour {
    /// `DefaultDispenseItemBehavior`: the item drops.
    Default,
    /// The armour stand (`Items.ARMOR_STAND`'s dispense behaviour): places one in front of the
    /// dispenser. Projectiles, boats and minecarts have their own behaviours below.
    Entity,
    /// `SpawnEggItemBehavior`.
    SpawnEgg,
    /// Water, lava and mob buckets (`DispensibleContainerItem`).
    FilledBucket,
    /// The powder snow bucket (`SolidBucketItem`).
    PowderSnowBucket,
    /// The empty bucket (`BucketPickup`).
    EmptyBucket,
    /// `ProjectileDispenseBehavior`: arrows, snowballs, eggs, experience bottles, firework
    /// rockets and wind charges fly out.
    Projectile,
    /// `FlintAndSteelDispenseItemBehavior`.
    FlintAndSteel,
    /// Bone meal.
    BoneMeal,
    /// TNT.
    Tnt,
    /// The wither skeleton skull.
    WitherSkull,
    /// The carved pumpkin.
    CarvedPumpkin,
    /// `ShulkerBoxDispenseBehavior`.
    ShulkerBox,
    /// The glass bottle.
    GlassBottle,
    /// Glowstone (respawn anchors).
    Glowstone,
    /// `ShearsDispenseItemBehavior`.
    Shears,
    /// The brush (armadillos).
    Brush,
    /// Honeycomb (waxing copper).
    Honeycomb,
    /// The potion (water onto dirt makes mud).
    Potion,
    /// The chest (chested horses).
    Chest,
    /// `EquipmentDispenseItemBehavior` (items with `equippable`).
    Equipment,
    /// `SulfurCubeBlockDispenseItemBehavior` (`#sulfur_cube_swallowable`).
    SulfurCube,
    /// `MinecartDispenseItemBehavior`.
    Minecart,
    /// `BoatDispenseItemBehavior`.
    Boat,
}

/// `DispenserBlock.getDispenseMethod`: the registered behaviour of the stack's item, else
/// `getDefaultDispenseMethod`.
pub fn behaviour_of(data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> Behaviour {
    let id = item::item_id(stack);
    if let Some(b) = registered(id) {
        return b;
    }
    let name = id.name();
    if is_shulker_box(id) {
        Behaviour::ShulkerBox
    } else if item::equippable_slot(stack).is_some() {
        Behaviour::Equipment
    } else if Game::swallowable(data, stack) {
        Behaviour::SulfurCube
    } else if name.ends_with("_spawn_egg") {
        // `SpawnEggItemBehavior` (spawn eggs carry `entity_data`).
        Behaviour::SpawnEgg
    } else {
        Behaviour::Default
    }
}

/// `DISPENSER_REGISTRY`: the behaviours `bootStrap` registers by item.
fn registered(id: ItemId) -> Option<Behaviour> {
    use Behaviour as B;
    let projectiles = [
        items::ARROW,
        items::TIPPED_ARROW,
        items::SPECTRAL_ARROW,
        items::EGG,
        items::BLUE_EGG,
        items::BROWN_EGG,
        items::SNOWBALL,
        items::EXPERIENCE_BOTTLE,
        items::SPLASH_POTION,
        items::LINGERING_POTION,
        items::FIREWORK_ROCKET,
        items::FIRE_CHARGE,
        items::WIND_CHARGE,
    ];
    let mob_buckets = [
        items::SALMON_BUCKET,
        items::COD_BUCKET,
        items::PUFFERFISH_BUCKET,
        items::TROPICAL_FISH_BUCKET,
        items::AXOLOTL_BUCKET,
        items::SULFUR_CUBE_BUCKET,
        items::TADPOLE_BUCKET,
    ];
    if crate::state::minecart::MinecartKind::of_item(id).is_some() {
        return Some(B::Minecart);
    }
    let name = id.name();
    let shot = [
        items::ARROW,
        items::TIPPED_ARROW,
        items::SPECTRAL_ARROW,
        items::EGG,
        items::BLUE_EGG,
        items::BROWN_EGG,
        items::SNOWBALL,
        items::EXPERIENCE_BOTTLE,
        items::FIREWORK_ROCKET,
        items::WIND_CHARGE,
        items::SPLASH_POTION,
        items::LINGERING_POTION,
        items::FIRE_CHARGE,
    ];
    if shot.contains(&id) {
        return Some(B::Projectile);
    }
    let spawns_entity = projectiles.contains(&id) || id == items::ARMOR_STAND;
    Some(if name.ends_with("_boat") || name.ends_with("_raft") {
        B::Boat
    } else if spawns_entity {
        B::Entity
    } else if id == items::WATER_BUCKET || id == items::LAVA_BUCKET || mob_buckets.contains(&id) {
        B::FilledBucket
    } else if id == items::POWDER_SNOW_BUCKET {
        B::PowderSnowBucket
    } else if id == items::BUCKET {
        B::EmptyBucket
    } else if id == items::FLINT_AND_STEEL {
        B::FlintAndSteel
    } else if id == items::BONE_MEAL {
        B::BoneMeal
    } else if id == items::TNT {
        B::Tnt
    } else if id == items::WITHER_SKELETON_SKULL {
        B::WitherSkull
    } else if id == items::CARVED_PUMPKIN {
        B::CarvedPumpkin
    } else if id == items::GLASS_BOTTLE {
        B::GlassBottle
    } else if id == items::GLOWSTONE {
        B::Glowstone
    } else if id == items::SHEARS {
        B::Shears
    } else if id == items::BRUSH {
        B::Brush
    } else if id == items::HONEYCOMB {
        B::Honeycomb
    } else if id == items::POTION {
        B::Potion
    } else if id == items::CHEST {
        B::Chest
    } else {
        return None;
    })
}

/// `Items.SHULKER_BOX` and `Items.DYED_SHULKER_BOX`.
fn is_shulker_box(id: ItemId) -> bool {
    id.block()
        .is_some_and(|b| b.info().kind == BlockKind::ShulkerBoxBlock)
}

// --- Dispensing ------------------------------------------------------------------------------

/// `DefaultDispenseItemBehavior.dispense`: runs the behaviour, plays the dispense sound (the
/// fail click if an optional behaviour failed) and the smoke animation; returns the stack for
/// the slot.
fn dispense(
    level: &mut Level,
    source: Source,
    stack: ItemStack,
    behaviour: Behaviour,
) -> ItemStack {
    let mut success = true;
    let projectile = (behaviour == Behaviour::Projectile).then(|| stack.clone());
    // `FillBottleDispenseBehavior` fills the bottle (its own success sound) or `drop_item`
    // drops it.
    let bottle_fills = behaviour == Behaviour::GlassBottle && {
        let target = source.target();
        full_beehive(level.block(target)) || super::fluid::is_water(level.fluid(target))
    };
    let result = execute(level, source, stack, behaviour, &mut success);
    let animation = |level: &mut Level| {
        level.level_event(
            None,
            DISPENSE_ANIMATION,
            source.pos,
            direction_3d(source.facing),
        );
    };
    if success {
        // 26.4 `DispenseBehavior.dispense`: the animation, then the behaviour's sound
        // (`ShootProjectileDispenseBehavior.playSuccessSound` for projectiles,
        // `IgniteDispenseBehavior.playSuccessSound`: `FlintAndSteelItem.playSound` in front).
        animation(level);
        match projectile {
            Some(stack) => play_launch_sound(level, source, &stack),
            None if behaviour == Behaviour::FlintAndSteel => {
                let pitch = level.random().next_float() * 0.4 + 0.8;
                let at = source.pos.relative(source.facing);
                let sound = sound_id("item.flintandsteel.use");
                level.play_block_sound(None, at, sound, SOUND_BLOCKS, 1.0, pitch);
            }
            None if bottle_fills => {
                // `FillBottleDispenseBehavior.playSuccessSound`: half a block in front of the
                // dispenser's centre.
                let [dx, dy, dz] = source.facing.normal();
                let at = |c: i32, o: i32| f64::from(c) + 0.5 + f64::from(o) * 0.5;
                level.play_sound(
                    None,
                    at(source.pos.x, dx),
                    at(source.pos.y, dy),
                    at(source.pos.z, dz),
                    sound_id("item.bottle.fill"),
                    SOUND_BLOCKS,
                    1.0,
                    1.0,
                );
            }
            None => level.level_event(None, DISPENSE_SUCCESS, source.pos, 0),
        }
    } else {
        // No behaviour took the item: the default fail click, then the animation.
        level.level_event(None, DISPENSE_FAIL, source.pos, 0);
        animation(level);
    }
    result
}

/// `execute(source, dispensed)` of each behaviour. `success` is `OptionalDispenseItemBehavior
/// .isSuccess` (always true for the others).
fn execute(
    level: &mut Level,
    source: Source,
    mut stack: ItemStack,
    behaviour: Behaviour,
    success: &mut bool,
) -> ItemStack {
    use Behaviour as B;
    let target = source.target();
    match behaviour {
        B::Entity if item::item_id(&stack) == items::ARMOR_STAND => {
            arms::armor_stand(level, source, target, stack)
        }
        B::Chest => arms::chest(level, source, target, stack),
        B::Default | B::Entity => default_execute(level, source, stack),
        B::Projectile => {
            shoot_projectile(level, source, &stack);
            stack.shrink(1);
            stack
        }
        B::Minecart => {
            // Onto the rail in front, else dropped like the default behaviour.
            let Some(kind) = crate::state::minecart::MinecartKind::of_item(item::item_id(&stack))
            else {
                return default_execute(level, source, stack);
            };
            if Game::dispense(level, kind, source.pos, source.facing, &mut stack) {
                stack
            } else {
                default_execute(level, source, stack)
            }
        }
        B::Boat => dispense_boat(level, source, stack),
        B::SpawnEgg => arms::spawn_egg(level, source, target, stack),
        B::FilledBucket => arms::filled_bucket(level, source, target, stack),
        B::PowderSnowBucket => {
            if place_powder_snow(level, target) {
                consume_with_remainder(level, source, stack, ItemStack::new(items::BUCKET.0, 1))
            } else {
                default_execute(level, source, stack)
            }
        }
        B::EmptyBucket => match pickup_block(level, target, false) {
            Some(filled) => {
                // 26.4 `FillBucketDispenseBehavior`: the pickup sound at the block.
                let sound = if filled == items::LAVA_BUCKET {
                    "item.bucket.fill_lava"
                } else if filled == items::POWDER_SNOW_BUCKET {
                    "item.bucket.fill_powder_snow"
                } else {
                    "item.bucket.fill"
                };
                level.play_block_sound(None, target, sound_id(sound), SOUND_BLOCKS, 1.0, 1.0);
                level.game_event_at(None, events().fluid_pickup, target);
                consume_with_remainder(level, source, stack, ItemStack::new(filled.0, 1))
            }
            None => default_execute(level, source, stack),
        },
        B::FlintAndSteel => {
            *success = flint_and_steel(level, target, source.facing);
            if *success {
                hurt_and_break(level, &mut stack, 1);
            }
            stack
        }
        B::BoneMeal => {
            if super::bonemeal::fertilize(level, target, &mut stack, 0)
                || super::bonemeal::grow_water_plant(level, target, &mut stack)
            {
                level.level_event(None, PLANT_GROWTH, target, 15);
            } else {
                *success = false;
            }
            stack
        }
        B::Tnt => arms::tnt(level, source, target, stack, success),
        // `WitherSkullBlock.canSpawnMob`: the skull goes on a finished wither base, turned like
        // the dispenser, and the wither spawns (`checkSpawn`); else it is equipped.
        B::WitherSkull => arms::wither_skull(level, source, target, stack, success),
        // `CarvedPumpkinBlock.canSpawnGolem`: the pumpkin goes on a finished golem body (its
        // `onPlace` builds the golem); else it is equipped.
        B::CarvedPumpkin => arms::carved_pumpkin(level, source, target, stack, success),
        B::SulfurCube => {
            if Game::dispense_swallow(level, target, &mut stack) {
                stack
            } else {
                default_execute(level, source, stack)
            }
        }
        B::Equipment => {
            if dispense_equipment(level, source, &mut stack) {
                stack
            } else {
                default_execute(level, source, stack)
            }
        }
        B::ShulkerBox => {
            *success = place_shulker_box(level, source, &mut stack);
            stack
        }
        B::GlassBottle => glass_bottle(level, source, stack, success),
        B::Glowstone => arms::glowstone(level, source, target, stack, success),
        B::Shears => {
            *success =
                shear_beehive(level, target) || shear_entity(level, source.pos, target, &stack);
            if *success {
                hurt_and_break(level, &mut stack, 1);
            }
            stack
        }
        B::Brush => arms::brush(level, target, stack, success),
        B::Honeycomb => arms::honeycomb(level, source, target, stack),
        B::Potion => arms::potion(level, source, target, stack),
    }
}

/// `BoatDispenseItemBehavior.execute`: a boat just outside the dispenser on or above the water
/// in front (yawed like the dispenser), else the nested default dispense.
fn dispense_boat(level: &mut Level, source: Source, mut stack: ItemStack) -> ItemStack {
    let entity = hybrid_data::registry::ENTITY_TYPE
        .id(item::item_id(&stack).name())
        .map(hybrid_data::entity::EntityTypeId)
        .and_then(crate::state::vehicle::BoatKind::of);
    let Some(kind) = entity else {
        return default_execute(level, source, stack);
    };
    let [sx, sy, sz] = source.facing.normal();
    let just_outside = 0.5625 + f64::from(kind.kind.info().width) / 2.0;
    let x = f64::from(source.pos.x) + 0.5 + f64::from(sx) * just_outside;
    let y = f64::from(source.pos.y) + 0.5 + f64::from(sy) * 1.125;
    let z = f64::from(source.pos.z) + 0.5 + f64::from(sz) * just_outside;
    let front = source.target();
    let water = crate::physics::is_water;
    let y_offset = if water(level.block(front)) {
        1.0
    } else if !level.block(front).is_air() || !water(level.block(front.below())) {
        return default_execute(level, source, stack);
    } else {
        0.0
    };
    let mut data =
        crate::state::vehicle::BoatData::new(kind, crate::seeds::new_entity_seed(&level.seeds));
    data.custom_name = stack
        .component(hybrid_protocol::components::ids::CUSTOM_NAME)
        .map(Into::into);
    let yaw = ((Game::decoration_data_2d(source.facing) & 3) * 90) as f32;
    let uuid = crate::seeds::new_uuid(&level.seeds);
    let (ents, network_ids, _) = level.entity_parts();
    let id = Game::spawn_boat(
        ents,
        network_ids,
        uuid,
        Vec3::new(x, y + y_offset, z),
        yaw,
        data,
    );
    Game::apply_stack_entity_data(ents, id, &stack, false);
    if level.spawned(id, crate::hooks::codes::spawn_reason::DISPENSER, 0) {
        stack.shrink(1);
    }
    stack
}

/// `DefaultDispenseItemBehavior.execute`: one item drops from the dispenser's face.
fn default_execute(level: &mut Level, source: Source, mut stack: ItemStack) -> ItemStack {
    let one = stack.split(1);
    spawn_dispensed(level, source.pos, source.facing, one);
    stack
}

/// `DefaultDispenseItemBehavior.consumeWithRemainder`: one item is used up and `remainder`
/// goes into the dispenser (or drops if it does not fit).
fn consume_with_remainder(
    level: &mut Level,
    source: Source,
    mut dispensed: ItemStack,
    remainder: ItemStack,
) -> ItemStack {
    dispensed.shrink(1);
    if dispensed.is_empty() {
        return remainder;
    }
    // Vanilla changes the slot's own stack: the slot holds what is left while the remainder
    // goes in (and may join it).
    set_item(level, source, dispensed);
    let rest = insert_item(level, source.pos, remainder);
    if !rest.is_empty() {
        spawn_dispensed(level, source.pos, source.facing, rest);
        level.level_event(None, DISPENSE_SUCCESS, source.pos, 0);
        level.level_event(
            None,
            DISPENSE_ANIMATION,
            source.pos,
            direction_3d(source.facing),
        );
    }
    ContainerRef::Block(source.pos).get(level, source.slot)
}

/// `DispenserBlockEntity.insertItem`: fills matching and empty slots in order; returns what
/// did not fit.
fn insert_item(level: &mut Level, pos: BlockPos, mut stack: ItemStack) -> ItemStack {
    let max = item::max_stack_size(&stack).min(crate::state::menu::CONTAINER_MAX);
    let size = super::container::items(level, pos).map_or(0, <[ItemStack]>::len);
    for i in 0..size {
        let target = ContainerRef::Block(pos).get(level, i);
        if !target.is_empty() && !stack.same_item_same_components(&target) {
            continue;
        }
        let count = stack.count.min(max - target.count);
        if count > 0 {
            if target.is_empty() {
                let part = stack.split(count);
                ContainerRef::Block(pos).set(level, i, part);
                super::container::set_changed(level, pos);
            } else {
                stack.shrink(count);
                if let Some(slot) = ContainerRef::Block(pos).get_mut(level, i) {
                    slot.grow(count);
                }
            }
        }
        if stack.is_empty() {
            break;
        }
    }
    stack
}

/// `Direction.get3DDataValue`.
pub(super) fn direction_3d(d: Direction) -> i32 {
    match d {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

/// `DefaultDispenseItemBehavior.spawnItem(level, stack, 6, facing, dispensePosition)`.
pub(super) fn spawn_dispensed(
    level: &mut Level,
    pos: BlockPos,
    facing: Direction,
    stack: ItemStack,
) {
    let [dx, dy, dz] = facing.normal();
    let x = f64::from(pos.x) + 0.5 + 0.7 * f64::from(dx);
    let mut y = f64::from(pos.y) + 0.5 + 0.7 * f64::from(dy);
    let z = f64::from(pos.z) + 0.5 + 0.7 * f64::from(dz);
    y -= if dy != 0 { 0.125 } else { 0.156_25 };
    // `new ItemEntity(level, x, y, z, stack)` draws its first velocity from the entity's own
    // random, not the level's.
    let pow = level.random().next_double() * 0.1 + 0.2;
    let spread = 0.017_227_5 * 6.0;
    let mut triangle = |mode: f64| {
        let a = level.random().next_double();
        let b = level.random().next_double();
        mode + spread * (a - b)
    };
    let vx = triangle(f64::from(dx) * pow);
    let vy = triangle(0.2);
    let vz = triangle(f64::from(dz) * pow);
    super::drops::spawn_item(
        level,
        Vec3::new(x, y, z),
        stack,
        Vec3::new(vx, vy, vz),
        0,
        None,
    );
}

/// `ItemStack.hurtAndBreak(amount, level, null, ...)`: durability loss through the
/// `item_damage` effects (Unbreaking) from the level random; the stack breaks at its maximum.
fn hurt_and_break(level: &mut Level, stack: &mut ItemStack, amount: i32) {
    let level_data = level.game_data_arc().cloned();
    crate::durability::hurt_and_break(level_data.as_deref(), stack, amount, level.random());
}

// --- Flint and steel, shears, honeycomb, bottles ---------------------------------------------

/// `FlintAndSteelDispenseItemBehavior.execute` without the durability: whether it succeeded.
fn flint_and_steel(level: &mut Level, target: BlockPos, facing: Direction) -> bool {
    if Game::dispense_ignite(level, target) {
        return true;
    }
    let state = level.block(target);
    let fire = super::place::base_fire_state(level.game_data(), level, target);
    // `BaseFireBlock.canBePlacedAt`.
    if state.is_air()
        && (level.can_survive(fire, target)
            || super::portal::lights_portal_any(level, target, facing))
    {
        level.set_block_and_update(target, fire);
        level.game_event_at(None, events().block_place, target);
        return true;
    }
    if can_light(state) {
        level.set_block_and_update(target, state.set(LIT, true));
        level.game_event_at(None, events().block_change, target);
        return true;
    }
    if state.block().info().kind == BlockKind::TntBlock {
        // `TntBlock.prime` fails while TNT does not explode.
        let from = target.relative(facing.opposite());
        if !level.settings.tnt_explodes || !hooked::may_prime(level, target, from) {
            return false;
        }
        super::tnt::prime(level, target, None);
        level.remove_block(target, false);
    }
    true
}

/// `CampfireBlock.canLight`, `CandleBlock.canLight` and `CandleCakeBlock.canLight`.
fn can_light(state: BlockState) -> bool {
    let tags = block_tags();
    let lit = state.flag(LIT);
    let waterlogged = state.flag(WATERLOGGED);
    let has_lit = state.has_property(LIT);
    ((tags.campfires.contains(state) || tags.candles.contains(state))
        && has_lit
        && state.has_property(WATERLOGGED)
        && !lit
        && !waterlogged)
        || (tags.candle_cakes.contains(state) && has_lit && !lit)
}

/// The honey level of a full beehive or bee nest at `pos`, if it is one.
fn full_beehive(state: BlockState) -> bool {
    block_tags().beehives.contains(state)
        && state.block().info().kind == BlockKind::BeehiveBlock
        && state.get(HONEY_LEVEL).is_some_and(|h| h >= 5)
}

/// `BeehiveBlock.releaseBeesAndResetHoneyLevel(level, state, pos, null, BEE_RELEASED)`.
fn reset_honey_level(level: &mut Level, pos: BlockPos, state: BlockState) {
    super::beehive::release_bees_and_reset_honey_level(
        level,
        state,
        pos,
        None,
        super::beehive::ReleaseStatus::BeeReleased,
    );
}

/// `ShearsDispenseItemBehavior.tryShearBeehive`.
fn shear_beehive(level: &mut Level, pos: BlockPos) -> bool {
    let state = level.block(pos);
    if !full_beehive(state) {
        return false;
    }
    level.play_block_sound(
        None,
        pos,
        sound_id("block.beehive.shear"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    super::beehive::drop_honeycomb(level, pos, state);
    reset_honey_level(level, pos, state);
    level.game_event_at(None, events().shear, pos);
    true
}

/// `ShearsDispenseItemBehavior.tryShearEntity`: the first non-spectator entity in the block
/// that loses a lead (`shearOffAllLeashConnections`) or is an alive `Shearable` ready for
/// shearing gets sheared (sounds in `BLOCKS`), then `SHEAR` at the block.
fn shear_entity(level: &mut Level, dispenser: BlockPos, pos: BlockPos, tool: &ItemStack) -> bool {
    let aabb = Aabb::of_block(pos);
    let mut candidates: Vec<EntityId> = Vec::new();
    level
        .entities
        .store
        .for_each_in(&aabb, false, |id| candidates.push(id));
    candidates.retain(|&id| level.entities.player(id).is_none_or(|p| !p.unseen()));
    if candidates.is_empty() {
        return false;
    }
    if !hooked::may_shear(level, dispenser, &candidates, tool) {
        return false;
    }
    let sheared = Game::with_mob_env(level, |level, ents, env, cx| {
        let blocks = hybrid_protocol::packets::play::clientbound::SoundSource::Blocks;
        for id in candidates {
            if Game::shear_off_all_leash_connections(ents, env, id, None) {
                return Some(false);
            }
            if !ents.mob(id).is_some_and(|m| Game::shear_ready(env.data, m)) {
                continue;
            }
            Game::shear(level, ents, env, cx, id, blocks, tool);
            return Some(true);
        }
        None
    });
    if sheared == Some(true) {
        level.game_event_at(None, events().shear, pos);
    }
    sheared.is_some()
}

/// `HoneycombItem.getWaxed`: the waxed block of a copper block with the same properties.
pub(crate) fn waxed(state: BlockState) -> Option<BlockState> {
    let name = state.block().name();
    let path = name.strip_prefix("minecraft:")?;
    let waxed = BlockId::by_name(&format!("minecraft:waxed_{path}"))?;
    let mut out = waxed.default_state();
    for (key, value) in state.properties() {
        out = out.with_by_name(key, value).unwrap_or(out);
    }
    Some(out)
}

/// The glass bottle behaviour: honey from a full beehive, water from water.
fn glass_bottle(
    level: &mut Level,
    source: Source,
    stack: ItemStack,
    success: &mut bool,
) -> ItemStack {
    *success = true;
    let target = source.target();
    let state = level.block(target);
    let filled = if full_beehive(state) {
        reset_honey_level(level, target, state);
        ItemStack::new(items::HONEY_BOTTLE.0, 1)
    } else if super::fluid::is_water(level.fluid(target)) {
        water_potion()
    } else {
        return default_execute(level, source, stack);
    };
    level.game_event_at(None, events().fluid_pickup, source.pos);
    consume_with_remainder(level, source, stack, filled)
}

/// `PotionContents.createItemStack(Items.POTION, Potions.WATER)`.
pub(crate) fn water_potion() -> ItemStack {
    let mut stack = ItemStack::new(items::POTION.0, 1);
    if let Some(water) = hybrid_data::registry::POTION.id(names::potion::WATER) {
        stack.set_component(
            hybrid_protocol::components::ids::POTION_CONTENTS,
            crate::recipe::potion_contents(water),
        );
    }
    stack
}

// --- Shulker boxes ---------------------------------------------------------------------------

/// `ShulkerBoxDispenseBehavior`: `BlockItem.place` with a `DirectionalPlaceContext` in front,
/// clicked on the dispenser's facing (up when the block below the target is not empty).
fn place_shulker_box(level: &mut Level, source: Source, stack: &mut ItemStack) -> bool {
    use super::place;
    let id = item::item_id(stack);
    let target = source.target();
    if !level.in_height(target.y) || !level.is_loaded(target) {
        return false;
    }
    let face = if level.block(target.below()).is_air() {
        source.facing
    } else {
        Direction::Up
    };
    let hit = Vec3::new(
        f64::from(target.x) + 0.5,
        f64::from(target.y),
        f64::from(target.z) + 0.5,
    );
    let ctx = place::PlaceContext::new(target, face, hit, false, 0.0, 0.0, false, id, level);
    if !ctx.replace_clicked {
        return false;
    }
    let Some(state) = place::state_for_placement(level.game_data(), &ctx, level) else {
        return false;
    };
    if !level.can_survive(state, target) || !is_unobstructed(level, state, target) {
        return false;
    }
    if !level.set_block(target, state, update::ALL_IMMEDIATE) {
        return false;
    }
    let mut placed = level.block(target);
    if placed.block() == state.block() {
        if let Some(updated) = Game::apply_block_state_component(stack, placed) {
            level.set_block(target, updated, update::CLIENTS);
            placed = updated;
        }
        // `BlockItem.place` without a player: `updateCustomBlockEntityTag` (no operator-only
        // kinds) and `applyComponentsFromItemStack` (name, lock, contents, loot).
        Game::apply_block_entity_data(level, target, stack, false);
        Game::apply_components(level, target, stack);
    }
    let sound = placed.block().sound();
    level.play_block_sound(
        None,
        target,
        sound.place_sound,
        SOUND_BLOCKS,
        (sound.volume + 1.0) / 2.0,
        sound.pitch * 0.8,
    );
    let context = GameEventContext::with_state(None, placed);
    level.game_event_block(events().block_place, target, context);
    stack.shrink(1);
    true
}

/// `Entity.blocksBuilding` of a live entity that is no spectator: living entities (not marker
/// armor stands), minecarts, boats, end crystals, falling blocks and primed TNT.
pub fn blocks_building(level: &Level, id: hybrid_world::entity::EntityId) -> bool {
    entity_blocks_building(&level.entities, id)
}

/// [`blocks_building`] on the entities themselves (while they are taken out of the level).
pub fn entity_blocks_building(
    ents: &crate::state::Entities,
    id: hybrid_world::entity::EntityId,
) -> bool {
    let Some(kind) = ents.store.get(id).map(|e| e.kind()) else {
        return false;
    };
    if kind == entity_ids::PLAYER {
        return ents.player(id).is_some_and(|p| !p.unseen());
    }
    if kind == entity_ids::ARMOR_STAND {
        return !ents.mob(id).is_some_and(Game::is_marker);
    }
    super::plate::is_living(kind)
        || super::rail::is_minecart(kind)
        || ents.boat(id).is_some()
        || kind == entity_ids::END_CRYSTAL
        || kind == entity_ids::FALLING_BLOCK
        || kind == entity_ids::TNT
}

/// `Level.isUnobstructed(state, pos, CollisionContext.empty())`: no entity that blocks
/// building ([`blocks_building`]) in the block's collision shape.
fn is_unobstructed(level: &Level, state: BlockState, pos: BlockPos) -> bool {
    let (dx, dy, dz) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    for b in state.collision_shape() {
        let shape = Aabb::new(
            b[0] + dx,
            b[1] + dy,
            b[2] + dz,
            b[3] + dx,
            b[4] + dy,
            b[5] + dz,
        );
        let mut blocked = false;
        level.entities.store.for_each_in(&shape, false, |id| {
            blocked |= blocks_building(level, id);
        });
        if blocked {
            return false;
        }
    }
    true
}

// --- Containers ------------------------------------------------------------------------------

/// `DispenserBlockEntity.getRandomSlot(level.getRandom())`: a random non-empty slot (one
/// `nextInt` per non-empty slot), `None` if the dispenser is empty.
pub fn dispense_slot(level: &mut Level, pos: BlockPos) -> Option<usize> {
    super::chest_loot::unpack(level, pos, None);
    let filled: Vec<usize> = super::container::items(level, pos)?
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, _)| i)
        .collect();
    let mut chosen = None;
    for (odds, slot) in (1..).zip(filled) {
        if level.random().next_int_bounded(odds) == 0 {
            chosen = Some(slot);
        }
    }
    chosen
}

/// `Containers.updateNeighboursAfterDestroy`: comparators re-read the removed container.
pub fn container_removed(level: &mut Level, state: BlockState, pos: BlockPos, _moved: bool) {
    level.update_neighbour_for_output_signal(pos, state.block());
}

/// `getAnalogOutputSignal` of containers (`AbstractContainerMenu
/// .getRedstoneSignalFromBlockEntity`): the fill level; a double chest counts both halves, a
/// blocked chest reads 0.
pub fn container_signal(
    level: &Level,
    state: BlockState,
    pos: BlockPos,
    _direction: Direction,
) -> i32 {
    use super::container::{Kind, kind_of};
    if matches!(
        kind_of(state.block()),
        Some(Kind::Chest | Kind::TrappedChest)
    ) {
        let Some(request) = super::container::menu_provider(level, state, pos) else {
            return 0;
        };
        if let crate::state::menu::container::Storage::Double(a, b) = request.storage {
            let mut all: Vec<ItemStack> = Vec::with_capacity(54);
            all.extend(
                super::container::items(level, a)
                    .unwrap_or_default()
                    .iter()
                    .cloned(),
            );
            all.extend(
                super::container::items(level, b)
                    .unwrap_or_default()
                    .iter()
                    .cloned(),
            );
            let max = super::ContainerRef::Double(a, b).max_stack_override(level);
            return crate::slots::redstone_signal(
                &all,
                max.unwrap_or(crate::state::menu::CONTAINER_MAX),
            );
        }
    }
    // `getMaxStackSize`: what a plugin set (Paper's `maxStack`), else 99.
    let max = super::ContainerRef::Block(pos).max_stack_override(level);
    super::container::items(level, pos).map_or(0, |items| {
        crate::slots::redstone_signal(items, max.unwrap_or(crate::state::menu::CONTAINER_MAX))
    })
}

mod bucket;
use bucket::{empty_bucket_contents, place_powder_snow, play_empty_sound};
pub(crate) use bucket::{empty_bucket_contents_by, is_liquid_container, pickup_block};
mod arms;
mod equipment;
mod hooked;
mod projectile;

use projectile::{play_launch_sound, shoot_projectile};
pub use projectile::{projectile_item_config, spawn_projectile_item};

#[cfg(test)]
mod tests;
