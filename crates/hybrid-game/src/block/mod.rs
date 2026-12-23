//! Block behaviours (architecture 4.4): per block a table of plain functions that the level
//! calls (`onPlace`, `affectNeighborsAfterRemoval`, `neighborChanged`, scheduled `tick`,
//! `randomTick`, `triggerEvent`). Shape updates and survival checks are shared with world
//! generation (`hybrid_block`).
//!
//! [`Behaviours::vanilla`] fills the table from the Vanilla class of every block; a plugin may
//! replace entries before the world starts. Blocks whose class has no such behaviour have
//! empty entries and cost nothing.
//!
//! [`place`] has Vanilla-exact placement states, survival and replacement rules, and the
//! blocks that placing or breaking one block adds or removes.

pub(crate) mod beacon;
pub(crate) mod bed;
pub(crate) mod beehive;
pub(crate) mod bell;
pub(crate) mod bonemeal;
pub(crate) mod bookshelf;
pub(crate) mod break_hooks;
pub(crate) mod brewing;
pub(crate) mod brushable;
pub(crate) mod bubble;
pub(crate) mod cake;
pub(crate) mod campfire;
#[cfg(test)]
mod cancelled_change_tests;
pub(crate) mod cauldron;
pub(crate) mod chest_loot;
pub(crate) mod composter;
pub(crate) mod contact;
pub(crate) mod container;
pub(crate) mod crafter;
pub(crate) mod creaking_heart;
pub(crate) mod decor;
pub(crate) mod dispenser;
mod dripleaf;
mod dripstone;
pub(crate) mod drops;
pub(crate) mod eggs;
mod eyeblossom;
pub(crate) mod falling;
pub(crate) mod fire;
pub(crate) mod fluid;
pub(crate) mod furnace;
pub(crate) mod geyser;
pub(crate) mod growth;
pub(crate) mod hook_events;
pub(crate) mod hopper;
pub(crate) mod interact;
pub(crate) mod jukebox;
pub(crate) mod lectern;
pub(crate) mod lock;
pub(crate) mod note;
pub(crate) mod piston;
pub(crate) mod place;
pub(crate) mod plate;
#[cfg(test)]
mod plugin_data_tests;
pub(crate) mod portal;
pub(crate) mod pot;
pub(crate) mod projectile_hit;
pub(crate) mod rail;
pub(crate) mod redstone;
pub(crate) mod sculk;
pub(crate) mod sculk_catalyst;
pub(crate) mod sculk_shrieker;
pub(crate) mod sculk_vibration;
pub(crate) mod sensor;
pub(crate) mod shelf;
pub(crate) mod sign;
pub(crate) mod spawner;
#[cfg(test)]
pub(crate) mod spawner_tests;
mod spread;
pub(crate) mod technical;
pub(crate) mod tnt;
use crate::actions::{Game, MobActions};

pub use hybrid_gamedata::transformer;
pub(crate) mod tree;
pub(crate) mod trial_spawner;
pub(crate) mod tripwire;
pub(crate) mod vault;
pub(crate) mod weather;

pub use bed::BedRule;
pub use beehive::{hive, is_smokey_pos, release_bees_forced};
pub use bell::attempt_to_ring;
pub use bonemeal::{apply as bonemeal_apply, grow_crop};
pub use brewing::{BREW_TIME, RECIPE_TIME_KEY};
pub use campfire::STOPPED_KEY;
pub use composter::load_providers;
pub use contact::push_up_deferred;
pub use container::{
    ContainerRef, chest_blocked, double_chest_partner, items as container_items, plugin_open,
    set_changed as container_set_changed, set_plugin_open,
};
pub use creaking_heart::{creaking_of, plugin_spread_resin, set_creaking, spawn_creaking};
pub use dispenser::{blocks_building, dispense_from};
pub use drops::{block_loot, break_naturally, spawn_item, spawn_item_moving};
pub use falling::{
    apply_falling_hurts, is_anvil, load_data as falling_load_data, resume_tick, tick_until_hurt,
};
pub use fire::{Infiniburn, ignite_odds};
pub use furnace::COOK_SPEED_KEY;
pub use hook_events::fire as hook_events_fire;
pub use jukebox::{JukeboxSong, eject as jukebox_eject, start_playing, stop_playing};
pub use lock::can_open as unlocks;
pub use piston::collision_boxes_at;
pub use plate::{PlatesAhead, check_inside_blocks, count_entities, is_living, plates_ahead};
pub use portal::{
    create_gateway_exit, find_end_portal, gateway as portal_gateway, gateway_destination,
    gateway_exit_chunks, lights_portal, open_end_portal, trigger_gateway_cooldown,
};
pub use pot::wobble as pot_wobble;
pub use rail::is_minecart;
pub use redstone::alternate_current::install as alternate_current_install;
pub use redstone::set_door_open;
pub use sculk_catalyst::plugin_bloom;
pub use sculk_shrieker::{tick_player_tracker, try_shriek};
pub use sign::{DYE_COLORS, Sign, SignText};
pub use spawner::SpawnerEnv;
pub use technical::command_block::{
    CommandOutcome, CommandRun, CommandRunner, install_local_offset,
};
pub use technical::templates::PlaceSettings;
pub use technical::test_block::{BlockBasedTest, Failure};
pub use technical::test_instance;
pub use tree::{TreeFeatures, place_feature};
pub use trial_spawner::{TrialConfig, TrialConfigs, tick_item_spawner};
pub use weather::Climate;

use hybrid_base::BlockPos;
use hybrid_block::{Class, class_of_block};
use hybrid_data::block::{BLOCK_COUNT, BlockId, BlockState, ids};
use hybrid_world::entity::EntityId;

use crate::state::Level;

pub use crate::block_types::VOID_AIR;

pub use crate::state::block::{
    AnalogFn, AttackFn, Behaviours, BlockBehaviour, EntityInsideFn, EventFn, Interaction,
    ItemInteraction, NeighborFn, PlaceFn, PlayerEffect, RemovalFn, SignalFn, TickFn, UseContext,
    UseFn, UseItemFn,
};

impl UseContext {
    /// The equipment slot of the clicking hand.
    pub fn hand_slot(&self) -> crate::item::EquipmentSlot {
        if self.main_hand {
            crate::item::EquipmentSlot::MainHand
        } else {
            crate::item::EquipmentSlot::OffHand
        }
    }
}

impl Behaviours {
    /// Vanilla's behaviours.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "registry, table and node indices stay far below the id type's range"
    )]
    pub fn vanilla() -> Behaviours {
        let blocks = (0..BLOCK_COUNT)
            .map(|id| vanilla_behaviour(BlockId(id as u16)))
            .collect();
        Behaviours {
            blocks,
            vanilla_wire: true,
        }
    }

    /// The behaviour of a block.
    #[inline]
    pub fn get(&self, block: BlockId) -> &BlockBehaviour {
        &self.blocks[usize::from(block.0)]
    }

    /// Replaces the behaviour of a block (plugins, before the world starts).
    pub fn set(&mut self, block: BlockId, behaviour: BlockBehaviour) {
        self.vanilla_wire &= block != ids::REDSTONE_WIRE;
        self.blocks[usize::from(block.0)] = behaviour;
    }

    /// Whether redstone wire has Vanilla's behaviour: its neighbour updates may take the
    /// shortcut of [`redstone::wire::neighbor_changed_known`].
    #[inline]
    pub(crate) fn vanilla_wire(&self) -> bool {
        self.vanilla_wire
    }
}

fn vanilla_behaviour(block: BlockId) -> BlockBehaviour {
    let mut b = BlockBehaviour::default();
    fill_by_class(block, &mut b);
    if block == ids::FIRE {
        b.tick = Some(fire::tick);
    }
    if block == ids::CARVED_PUMPKIN || block == ids::JACK_O_LANTERN {
        b.on_place = Some(Game::pumpkin_on_place);
    }
    if block == ids::GRASS_BLOCK || block == ids::MYCELIUM {
        b.random_tick = Some(spread::spreading_snowy_dirt_random_tick);
    } else if block == ids::CRIMSON_NYLIUM || block == ids::WARPED_NYLIUM {
        b.random_tick = Some(spread::nylium_random_tick);
    } else if block == ids::ICE {
        b.random_tick = Some(weather::ice_random_tick);
    } else if block == ids::FROSTED_ICE {
        b.on_place = Some(weather::frosted_ice_on_place);
        b.tick = Some(weather::frosted_ice_tick);
        b.neighbor_changed = Some(weather::frosted_ice_neighbor_changed);
        b.random_tick = Some(weather::ice_random_tick);
    } else if block == ids::BRITTLE_ICE {
        b.random_tick = Some(weather::ice_random_tick);
    } else if block == ids::CAULDRON || block == ids::WATER_CAULDRON {
        // `AbstractCauldronBlock.tick`; lava and powder snow cauldrons take no drips.
        b.tick = Some(dripstone::cauldron_tick);
    } else if block == ids::SWEET_BERRY_BUSH {
        b.random_tick = Some(growth::sweet_berry_random_tick);
    } else if growth::is_sapling(block) {
        b.random_tick = Some(growth::sapling_random_tick);
    } else if block == ids::MANGROVE_PROPAGULE {
        b.random_tick = Some(growth::propagule_random_tick);
    } else if block == ids::BUDDING_AMETHYST {
        b.random_tick = Some(growth::budding_amethyst_random_tick);
    } else if block == ids::REDSTONE_ORE || block == ids::DEEPSLATE_REDSTONE_ORE {
        b.random_tick = Some(weather::redstone_ore_random_tick);
        b.attack = Some(weather::redstone_ore_attack);
        b.use_item_on = Some(weather::redstone_ore_use_item_on);
    } else if block == ids::SPONGE {
        b.on_place = Some(fluid::sponge_on_place);
        b.neighbor_changed = Some(fluid::sponge_neighbor_changed);
    } else if block == ids::WET_SPONGE {
        b.on_place = Some(fluid::wet_sponge_on_place);
    } else if weather::weathers(block) {
        b.random_tick = Some(weather::copper_random_tick);
    }
    if block == ids::LILY_PAD {
        b.entity_inside = Some(contact::lily_pad_entity_inside);
    } else if block == ids::FROGSPAWN {
        b.entity_inside = Some(falling::frogspawn_entity_inside);
    }
    if decor::is_skull(block) {
        b.neighbor_changed = Some(decor::skull_neighbor_changed);
    }
    redstone::fill(block, &mut b);
    piston::fill(block, &mut b);
    rail::fill(block, &mut b);
    plate::fill(block, &mut b);
    tripwire::fill(block, &mut b);
    sensor::fill(block, &mut b);
    note::fill(block, &mut b);
    bell::fill(block, &mut b);
    lectern::fill(block, &mut b);
    jukebox::fill(block, &mut b);
    sculk::fill(block, &mut b);
    sculk_shrieker::fill(block, &mut b);
    sculk_catalyst::fill(block, &mut b);
    tnt::fill(block, &mut b);
    dispenser::fill(block, &mut b);
    hopper::fill(block, &mut b);
    spawner::fill(block, &mut b);
    container::fill(block, &mut b);
    sign::fill(block, &mut b);
    portal::fill(block, &mut b);
    pot::fill(block, &mut b);
    bookshelf::fill(block, &mut b);
    shelf::fill(block, &mut b);
    campfire::fill(block, &mut b);
    cake::fill(block, &mut b);
    bed::fill(block, &mut b);
    cauldron::fill(block, &mut b);
    composter::fill(block, &mut b);
    interact::fill(block, &mut b);
    beehive::fill(block, &mut b);
    crafter::fill(block, &mut b);
    technical::fill(block, &mut b);
    creaking_heart::fill(block, &mut b);
    portal::fill(block, &mut b);
    eggs::fill(block, &mut b);
    eyeblossom::fill(block, &mut b);
    geyser::fill(block, &mut b);
    dripleaf::fill(block, &mut b);
    projectile_hit::fill(block, &mut b);
    b
}

/// The behaviour of the blocks of a liquid, plant, falling, coral and similar class.
fn fill_by_class(block: BlockId, b: &mut BlockBehaviour) {
    match class_of_block(block) {
        Class::Liquid => {
            b.on_place = Some(fluid::liquid_on_place);
            b.neighbor_changed = Some(fluid::liquid_neighbor_changed);
            b.random_tick = Some(fluid::liquid_random_tick);
            b.tick = Some(bubble::liquid_tick);
        }
        Class::BubbleColumn => b.tick = Some(bubble::column_tick),
        Class::ChorusFlower => {
            b.tick = Some(destroy_unless_survives);
            b.random_tick = Some(growth::chorus_flower_random_tick);
        }
        Class::Vine => b.random_tick = Some(growth::vine_random_tick),
        Class::PitcherCrop => b.random_tick = Some(growth::pitcher_crop_random_tick),
        Class::Speleothem => {
            b.tick = Some(dripstone::tick);
            b.random_tick = Some(dripstone::random_tick);
        }
        Class::Falling | Class::Anvil | Class::ConcretePowder => {
            b.on_place = Some(falling::on_place);
            b.tick = Some(falling::tick);
        }
        Class::Scaffolding => {
            b.on_place = Some(falling::scaffolding_on_place);
            b.tick = Some(falling::scaffolding_tick);
        }
        Class::Brushable => {
            b.on_place = Some(falling::brushable_on_place);
            b.tick = Some(falling::brushable_tick);
        }
        Class::Cactus => {
            b.tick = Some(destroy_unless_survives);
            b.random_tick = Some(growth::cactus_random_tick);
        }
        Class::SugarCane => {
            b.tick = Some(destroy_unless_survives);
            b.random_tick = Some(growth::sugar_cane_random_tick);
        }
        Class::BambooStalk => {
            b.tick = Some(destroy_unless_survives);
            b.random_tick = Some(growth::bamboo_random_tick);
        }
        Class::BambooSapling => b.random_tick = Some(growth::bamboo_sapling_random_tick),
        Class::ChorusPlant | Class::HangingMoss | Class::BigDripleafStem => {
            b.tick = Some(destroy_unless_survives);
        }
        Class::Kelp | Class::WeepingVines | Class::TwistingVines | Class::CaveVines => {
            b.tick = Some(destroy_unless_survives);
            b.random_tick = Some(growth::growing_plant_head_random_tick);
        }
        Class::KelpPlant
        | Class::WeepingVinesPlant
        | Class::TwistingVinesPlant
        | Class::CaveVinesPlant => b.tick = Some(destroy_unless_survives),
        Class::Leaves => {
            b.tick = Some(spread::leaves_tick);
            b.random_tick = Some(spread::leaves_random_tick);
        }
        Class::Crop => b.random_tick = Some(growth::crop_random_tick),
        Class::Stem => b.random_tick = Some(growth::stem_random_tick),
        Class::NetherWart => b.random_tick = Some(growth::nether_wart_random_tick),
        Class::Cocoa => b.random_tick = Some(growth::cocoa_random_tick),
        Class::Farmland => {
            b.tick = Some(growth::farmland_tick);
            b.random_tick = Some(growth::farmland_random_tick);
        }
        Class::Path => b.tick = Some(growth::path_tick),
        Class::Mushroom => b.random_tick = Some(spread::mushroom_random_tick),
        Class::SnowLayer => b.random_tick = Some(weather::snow_random_tick),
        Class::Coral => b.tick = Some(spread::coral_tick),
        Class::CoralPlant | Class::CoralFan | Class::CoralWallFan => {
            b.on_place = Some(spread::coral_on_place);
            b.tick = Some(spread::coral_tick);
        }
        _ => {}
    }
}

/// The common `tick` of plants that break when they lose their support: `if
/// (!state.canSurvive(level, pos)) level.destroyBlock(pos, true)`.
fn destroy_unless_survives(level: &mut Level, state: BlockState, pos: BlockPos) {
    if !level.can_survive(state, pos) {
        level.destroy_block(pos, true, None);
    }
}

/// `block instanceof BaseRailBlock`.
pub fn is_rail(block: BlockId) -> bool {
    matches!(
        class_of_block(block),
        Class::Rail | Class::PoweredRail | Class::DetectorRail
    )
}

/// `state.is(BlockTags.FIRE)`.
pub fn is_fire(data: Option<&hybrid_gamedata::GameData>, state: BlockState) -> bool {
    place::tags::FIRE.has(data, state)
}

/// `state.getBlock() instanceof LiquidBlock`.
pub fn is_liquid(state: BlockState) -> bool {
    class_of_block(state.block()) == Class::Liquid
}

pub use crate::block_types::block_tags;
pub use crate::block_types::{can_be_replaced, is_face_sturdy, is_solid};

pub use crate::output::sound_id;
/// `ItemStack.hurtAndBreak(amount, player, slot)` of a held tool: the `item_damage` effects
/// (Unbreaking) from the level random, `ITEM_DURABILITY_CHANGED`, and when it breaks
/// `ITEM_BROKEN` and the break event (`onEquippedItemBroken`).
pub fn hurt_item(
    level: &mut Level,
    stack: &mut crate::item::ItemStack,
    amount: i32,
    player: EntityId,
    slot: crate::item::EquipmentSlot,
) {
    let creative = level
        .entities
        .player(player)
        .is_some_and(|p| p.game_mode == hybrid_config::GameMode::Creative);
    hurt_used_item(level, stack, amount, player, slot, creative);
}

/// [`hurt_item`] of the stack a block use got ([`UseContext`]): the player's data is out of
/// the level then, so the use tells whether it has infinite materials.
pub fn hurt_used_item(
    level: &mut Level,
    stack: &mut crate::item::ItemStack,
    amount: i32,
    player: EntityId,
    slot: crate::item::EquipmentSlot,
    creative: bool,
) {
    use crate::item;
    // `hurtAndBreak`: players with infinite materials (creative) take no damage and draw no
    // random.
    let level_data = level.game_data_arc().cloned();
    let taken = crate::durability::change(
        level_data.as_deref(),
        stack,
        amount,
        creative,
        level.random(),
    );
    let item_hooks = level
        .hooks()
        .filter(|h| crate::gameplay_events::wants_item(&***h))
        .cloned();
    let taken = if creative || amount <= 0 || !item::is_damageable(stack) {
        taken
    } else {
        crate::gameplay_events::item_damage(
            item_owner(level, item_hooks.as_deref(), player),
            stack,
            taken,
            amount,
        )
    };
    if taken == 0 {
        return;
    }
    let damage = item::damage(stack).saturating_add(taken);
    // `applyDamage`: `ITEM_DURABILITY_CHANGED`, and `ITEM_BROKEN` when it breaks.
    level.trigger(
        player,
        crate::state::advancements::trigger::Event::ItemDurabilityChanged(stack.clone(), damage),
    );
    let item = stack.item;
    let before = item_hooks.is_some().then(|| stack.clone());
    if crate::durability::apply(stack, damage) {
        if let (Some(owner), Some(before)) =
            (item_owner(level, item_hooks.as_deref(), player), before)
        {
            crate::gameplay_events::item_break(owner, &before);
        }
        level.award_stat(
            player,
            crate::stats::Stat::of(crate::stats::StatType::Broken, item),
            1,
        );
        crate::durability::broken_on_level(level, player, slot);
    }
}

/// The player `player` of `level` as the owner of an item for the plugins' item events.
fn item_owner<'a>(
    level: &'a Level,
    hooks: Option<&'a (dyn crate::hooks::GameHooks + Send)>,
    player: EntityId,
) -> Option<crate::gameplay_events::ItemOwner<'a>> {
    crate::gameplay_events::ItemOwner::of(
        &level.entities,
        hooks?,
        crate::hooks::HookWorld::of(level),
        player,
    )
}

/// `level.findBlocksIn(from, to).filterState(predicate).forEach`: the matching positions in
/// `BlockScanUtils` order (sections by x, z, y; inside a section by y, z, x). Positions in
/// unloaded chunks and outside the build height are skipped.
pub fn find_blocks_in(
    level: &Level,
    from: BlockPos,
    to: BlockPos,
    mut predicate: impl FnMut(BlockState) -> bool,
) -> Vec<BlockPos> {
    let (min_x, max_x) = (from.x.min(to.x), from.x.max(to.x));
    let (min_y, max_y) = (
        from.y.min(to.y).max(level.min_y()),
        from.y.max(to.y).min(level.max_y()),
    );
    let (min_z, max_z) = (from.z.min(to.z), from.z.max(to.z));
    let mut out = Vec::new();
    if min_y > max_y {
        return out;
    }
    for sx in (min_x >> 4)..=(max_x >> 4) {
        for sz in (min_z >> 4)..=(max_z >> 4) {
            if level
                .chunks
                .chunk(hybrid_base::ChunkPos::new(sx, sz))
                .is_none()
            {
                continue;
            }
            for sy in (min_y >> 4)..=(max_y >> 4) {
                for y in (sy * 16).max(min_y)..=(sy * 16 + 15).min(max_y) {
                    for z in (sz * 16).max(min_z)..=(sz * 16 + 15).min(max_z) {
                        for x in (sx * 16).max(min_x)..=(sx * 16 + 15).min(max_x) {
                            let pos = BlockPos::new(x, y, z);
                            if predicate(level.block(pos)) {
                                out.push(pos);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}
