//! Blocks that react to light, cold and time: ice and snow melting, water freezing in cold
//! biomes (`ServerLevel.tickPrecipitation`), lit redstone ore going dark and copper weathering
//! (`ChangeOverTimeBlock`).

use hybrid_base::jcast;
use hybrid_data::block::property::{AGE, CHEST_TYPE, DOUBLE_BLOCK_HALF, LAYERS, LEVEL, LIT};
use hybrid_data::block::values::{ChestType, DoubleBlockHalf};
use hybrid_data::names;
use std::sync::OnceLock;

use crate::hooks::EventKind;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction};
use hybrid_block::{PosExt, StateExt, with_properties_of};
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::{BLOCK_COUNT, BlockId, BlockState, ids};

use super::hook_events as he;
use super::{drops, fluid, is_liquid};
use crate::state::level::Level;
use crate::update;

pub use crate::state::block::weather::Climate;

/// `Biome.Precipitation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precipitation {
    None,
    Rain,
    Snow,
}

/// `Biome.getPrecipitationAt(pos, seaLevel)` of the biome at `biome_pos`.
pub fn biome_precipitation(level: &Level, biome_pos: BlockPos, pos: BlockPos) -> Precipitation {
    let Some(climate) = level.climate() else {
        return Precipitation::Rain;
    };
    let data = climate.biomes.get(level.biome(biome_pos));
    if !data.has_precipitation {
        Precipitation::None
    } else if data.warm_enough_to_rain(pos.x, pos.y, pos.z, climate.sea_level) {
        Precipitation::Rain
    } else {
        Precipitation::Snow
    }
}

/// `ServerLevel.tickPrecipitation(pos)`: water at the surface of cold biomes freezes; while it
/// rains, snow layers grow in cold biomes and blocks below the surface get the precipitation
/// (`handlePrecipitation`: cauldrons fill).
pub fn tick_precipitation(level: &mut Level, pos: BlockPos) {
    let top = BlockPos::new(
        pos.x,
        level.heightmap_y(HeightmapKind::MotionBlocking, pos),
        pos.z,
    );
    let below = top.below();
    if should_freeze(level, top, below) {
        he::set_block_and_update(level, EventKind::BlockForm, below, ids::ICE.default_state());
    }
    if !level.is_raining() {
        return;
    }
    let max_height = level.settings.max_snow_accumulation_height;
    if max_height > 0 && should_snow(level, top) {
        let state = level.block(top);
        if state.is(ids::SNOW) {
            let layers: i32 = state.get(LAYERS).unwrap_or(1);
            if layers < max_height.min(8) {
                let grown = state.with(LAYERS, layers + 1).unwrap_or(state);
                if he::allows(level, EventKind::BlockForm, top, grown) {
                    // `Block.pushEntitiesUp`: the collision grows by one layer.
                    super::contact::push_entities_up_states(level, top, state, grown);
                    level.set_block_and_update(top, grown);
                }
            }
        } else {
            he::set_block_and_update(level, EventKind::BlockForm, top, ids::SNOW.default_state());
        }
    }
    let precipitation = biome_precipitation(level, top, below);
    if precipitation != Precipitation::None {
        let state = level.block(below);
        handle_precipitation(level, state, below, precipitation);
    }
}

/// `Biome.shouldSnow(level, pos)`.
fn should_snow(level: &Level, pos: BlockPos) -> bool {
    if biome_precipitation(level, pos, pos) != Precipitation::Snow {
        return false;
    }
    if !level.in_height(pos.y) || level.light(pos).1 >= 10 {
        return false;
    }
    let state = level.block(pos);
    (state.is_air() || state.is(ids::SNOW)) && level.can_survive(ids::SNOW.default_state(), pos)
}

/// `CauldronBlock.shouldHandlePrecipitation`.
fn cauldron_fills(level: &mut Level, precipitation: Precipitation) -> bool {
    match precipitation {
        Precipitation::Rain => level.random().next_float() < 0.05,
        Precipitation::Snow => level.random().next_float() < 0.1,
        Precipitation::None => false,
    }
}

/// `Block.handlePrecipitation`: cauldrons fill with water or powder snow.
fn handle_precipitation(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    precipitation: Precipitation,
) {
    let block_change = crate::game_events::events().block_change;
    if state.is(ids::CAULDRON) {
        if cauldron_fills(level, precipitation) {
            let filled = if precipitation == Precipitation::Rain {
                ids::WATER_CAULDRON
            } else {
                ids::POWDER_SNOW_CAULDRON
            };
            if !super::cauldron::may_change(
                level,
                pos,
                filled.default_state(),
                0,
                crate::hooks::codes::cauldron_reason::NATURAL_FILL,
            ) {
                return;
            }
            level.set_block_and_update(pos, filled.default_state());
            level.game_event_at(None, block_change, pos);
        }
    } else if state.is(ids::WATER_CAULDRON) || state.is(ids::POWDER_SNOW_CAULDRON) {
        let kind = if state.is(ids::WATER_CAULDRON) {
            Precipitation::Rain
        } else {
            Precipitation::Snow
        };
        let fill: i32 = state.get(LEVEL).unwrap_or(3);
        if cauldron_fills(level, precipitation) && fill != 3 && precipitation == kind {
            let new = state.with(LEVEL, fill + 1).unwrap_or(state);
            if !super::cauldron::may_change(
                level,
                pos,
                new,
                0,
                crate::hooks::codes::cauldron_reason::NATURAL_FILL,
            ) {
                return;
            }
            level.set_block_and_update(pos, new);
            level.game_event_block(
                block_change,
                pos,
                crate::output::GameEventContext::with_state(None, new),
            );
        }
    }
}

/// `Biome.shouldFreeze(level, pos)` with the biome at `biome_pos`.
fn should_freeze(level: &Level, biome_pos: BlockPos, pos: BlockPos) -> bool {
    let Some(climate) = level.climate() else {
        return false;
    };
    let biome = level.biome(biome_pos);
    let data = climate.biomes.get(biome);
    if data.warm_enough_to_rain(pos.x, pos.y, pos.z, climate.sea_level) {
        return false;
    }
    if !level.in_height(pos.y) || level.light(pos).1 >= 10 {
        return false;
    }
    let state = level.block(pos);
    if !state.fluid_state().is_source_of(fluid::WATER) || !is_liquid(state) {
        return false;
    }
    let water = |p: BlockPos| fluid::is_water(level.fluid(p));
    let surrounded = water(pos.relative(Direction::West))
        && water(pos.relative(Direction::East))
        && water(pos.relative(Direction::North))
        && water(pos.relative(Direction::South));
    !surrounded
}

/// `IceBlock.randomTick` (frosted ice too): melts next to bright block light.
pub(super) fn ice_random_tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    if level.light(pos).1 > 11 - i32::from(state.light_dampening()) {
        melt(level, state, pos);
    }
}

/// `IceBlock.melt` (26.4): the `block_destroy` game event, then water, or nothing where water
/// evaporates; brittle ice is destroyed (`BrittleIceBlock.melt`). Plugins may cancel it
/// (`EventKind::BlockFade`); `false` then.
fn melt(level: &mut Level, state: BlockState, pos: BlockPos) -> bool {
    let brittle = state.is(ids::BRITTLE_ICE);
    let melted = if level.settings.water_evaporates || brittle {
        BlockState::AIR
    } else {
        ids::WATER.default_state()
    };
    if !he::allows(level, EventKind::BlockFade, pos, melted) {
        return false;
    }
    if brittle {
        level.destroy_block(pos, false, None);
        return true;
    }
    level.game_event_block(
        crate::game_events::events().block_destroy,
        pos,
        crate::output::GameEventContext::with_state(None, state),
    );
    if level.settings.water_evaporates {
        level.remove_block(pos, false);
    } else {
        level.set_block_and_update(pos, ids::WATER.default_state());
        level.neighbor_changed(pos, ids::WATER);
    }
    true
}

/// `FrostedIceBlock.onPlace`.
pub(super) fn frosted_ice_on_place(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    _old: BlockState,
    _moved: bool,
) {
    let delay = hybrid_base::random::mth_next_int(level.random(), 60, 120);
    level.schedule_block_tick(pos, state.block(), delay);
}

/// `FrostedIceBlock.tick`: ages and melts in bright light, faster with few frosted neighbours.
pub(super) fn frosted_ice_tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    let block = state.block();
    if level.random().next_int_bounded(3) == 0 || fewer_frosted_neighbours(level, pos, block, 4) {
        // `getMaxLocalRawBrightness`; block light only in the End.
        let brightness = if level.settings.dimension == names::dimension::THE_END {
            level.light(pos).1
        } else {
            level.max_local_raw_brightness(pos)
        };
        let age = state.get(AGE).unwrap_or(0);
        if brightness > 11 - age - i32::from(state.light_dampening())
            && slightly_melt(level, state, pos, None)
        {
            propagate_melting(level, pos, block);
            return;
        }
    }
    let delay = hybrid_base::random::mth_next_int(level.random(), 20, 40);
    level.schedule_block_tick(pos, block, delay);
}

/// `CrackingIceBlock.getTickDelay`: 20 to 40 ticks for frosted ice, 24 for brittle ice.
fn cracking_tick_delay(level: &mut Level, block: BlockId) -> i32 {
    if block == ids::BRITTLE_ICE {
        24
    } else {
        hybrid_base::random::mth_next_int(level.random(), 20, 40)
    }
}

/// `CrackingIceBlock.propagateMelting`: every neighbour of the same ice cracks one age, or is
/// scheduled to tick when it melted.
fn propagate_melting(level: &mut Level, pos: BlockPos, block: BlockId) {
    for direction in Direction::ALL {
        let neighbour_pos = pos.relative(direction);
        let neighbour = level.block(neighbour_pos);
        if neighbour.is(block) && !slightly_melt(level, neighbour, neighbour_pos, None) {
            let delay = cracking_tick_delay(level, block);
            level.schedule_block_tick(neighbour_pos, block, delay);
        }
    }
}

/// `CrackingIceBlock.slightlyMelt`: one age older (brittle ice cracks audibly, with particles
/// at age 0; a `block_change` game event), or melted at age 3. `by` is the entity whose step
/// cracks it: a plugin may cancel that.
fn slightly_melt(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    by: Option<hybrid_world::entity::EntityId>,
) -> bool {
    let age = state.get(AGE).unwrap_or(0);
    if age < 3 {
        let older = state.set(AGE, age + 1);
        if by.is_some_and(|by| !crate::hook_events::change_block_in(level, by, pos, older)) {
            return false;
        }
        level.set_block(pos, older, update::CLIENTS);
        if state.is(ids::BRITTLE_ICE) {
            level.play_block_sound(
                None,
                pos,
                super::sound_id("block.brittle_ice.crack"),
                crate::output::SOUND_BLOCKS,
                1.0,
                1.0,
            );
            if age == 0 {
                level.level_event(None, 2014, pos, i32::from(state.0));
            }
        }
        level.game_event_block(
            crate::game_events::events().block_change,
            pos,
            crate::output::GameEventContext::with_state(None, state),
        );
        false
    } else {
        melt(level, state, pos)
    }
}

/// `BrittleIceBlock.stepOn`: a living entity (not of `#does_not_break_brittle_ice`; a player
/// outside the spawn protection, a mob with `mobGriefing`) cracks it unless a tick is already
/// scheduled.
pub fn brittle_ice_step_on(
    level: &mut Level,
    pos: BlockPos,
    entity: hybrid_world::entity::EntityId,
) {
    let Some(e) = level.entities.store.get(entity) else {
        return;
    };
    let kind = e.kind();
    if kind.info().attributes.is_empty() {
        return;
    }
    let immune = crate::tags::entity_known(
        level.game_data(),
        kind,
        hybrid_data::tags::entity_type::DOES_NOT_BREAK_BRITTLE_ICE,
    )
    .unwrap_or(
        kind == hybrid_data::entity::ids::STRAY || kind == hybrid_data::entity::ids::FROSTBITE,
    );
    if immune {
        return;
    }
    let allowed = if level.entities.player(entity).is_some() {
        !level.settings.spawn_protection.protects(entity, pos)
    } else {
        level.settings.mob_griefing
    };
    let block = ids::BRITTLE_ICE;
    if !allowed || level.chunks.has_block_tick(pos, block.0) {
        return;
    }
    let state = level.block(pos);
    if slightly_melt(level, state, pos, Some(entity)) {
        propagate_melting(level, pos, block);
    }
    level.schedule_block_tick(pos, block, 24);
}

/// `FrostedIceBlock.neighborChanged`: melts once fewer than two frosted neighbours are left.
pub(super) fn frosted_ice_neighbor_changed(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    source: BlockId,
    _moved: bool,
) {
    if source == state.block() && fewer_frosted_neighbours(level, pos, source, 2) {
        melt(level, state, pos);
    }
}

/// `FrostedIceBlock.fewerNeigboursThan`.
fn fewer_frosted_neighbours(level: &Level, pos: BlockPos, block: BlockId, limit: i32) -> bool {
    let mut count = 0;
    for direction in Direction::ALL {
        if level.block(pos.relative(direction)).is(block) {
            count += 1;
            if count >= limit {
                return false;
            }
        }
    }
    true
}

/// `SnowLayerBlock.randomTick`: melts next to bright block light.
pub(super) fn snow_random_tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    if level.light(pos).1 > 11 && he::allows(level, EventKind::BlockFade, pos, BlockState::AIR) {
        drops::drop_resources(level, pos, state, None);
        level.remove_block(pos, false);
        level.game_event_block(
            crate::game_events::events().block_destroy,
            pos,
            crate::output::GameEventContext::with_state(None, state),
        );
    }
}

/// `RedStoneOreBlock.interact` (`attack`, `stepOn`, `useItemOn`): the particles draw from the
/// level random for every side that is not a solid render block, then the ore lights up unless
/// a plugin cancels the change by `entity`.
pub fn redstone_ore_interact(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    entity: hybrid_world::entity::EntityId,
) {
    use hybrid_base::Direction;
    use hybrid_base::random::RandomSource;
    // Lit, it would be sent to the clients.
    if level.hides_block(pos) {
        return;
    }
    for d in Direction::ALL {
        if !level
            .block(pos.relative(d))
            .has(hybrid_data::block::flags::SOLID_RENDER)
        {
            // Two of `dx`, `dy`, `dz` are random (the axis of the side is fixed).
            level.random().next_float();
            level.random().next_float();
        }
    }
    if !state.flag(LIT) {
        let lit = state.set(LIT, true);
        if crate::hook_events::change_block_in(level, entity, pos, lit) {
            level.set_block_and_update(pos, lit);
        }
    }
}

/// `RedStoneOreBlock.attack`.
pub(super) fn redstone_ore_attack(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    player: hybrid_world::entity::EntityId,
) {
    redstone_ore_interact(level, state, pos, player);
}

/// `RedStoneOreBlock.useItemOn`: the ore lights up; a block item that can be placed against it
/// is placed (`PASS`), everything else counts as used.
pub(super) fn redstone_ore_use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &super::UseContext,
    stack: &mut crate::item::ItemStack,
) -> super::ItemInteraction {
    redstone_ore_interact(level, state, pos, ctx.player);
    // `new BlockPlaceContext(player, hand, stack, hit).canPlace()`: the context-aware
    // `canBeReplaced` (a slab joining a slab, snow layers, ...).
    let item = crate::item::item_id(stack);
    let places = !stack.is_empty()
        && item.block().is_some()
        && super::place::PlaceContext::new(
            pos, ctx.face, ctx.hit, false, ctx.yaw, 0.0, false, item, level,
        )
        .can_place(level);
    if places {
        super::ItemInteraction::Pass
    } else {
        super::ItemInteraction::Done(super::Interaction::Success)
    }
}

/// `RedStoneOreBlock.randomTick`: lit ore goes dark again.
pub(super) fn redstone_ore_random_tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    if state.flag(LIT) {
        level.set_block_and_update(pos, state.set(LIT, false));
    }
}

/// The weathering age (0 unaffected .. 3 oxidized) of a copper block that weathers, and its
/// next stage.
#[derive(Clone, Copy, Debug)]
struct Weathering {
    age: u8,
    next: Option<BlockId>,
    /// The unaffected stage (`WeatheringCopper.getFirst`).
    first: BlockId,
    /// The stage before (`getPrevious`).
    previous: Option<BlockId>,
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "registry, table and node indices stay far below the id type's range"
)]
fn weathering(block: BlockId) -> Option<Weathering> {
    static TABLE: OnceLock<Box<[Option<Weathering>]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..BLOCK_COUNT)
            .map(|id| weathering_of(BlockId(id as u16).name()))
            .collect()
    })[usize::from(block.0)]
}

/// The weathering of a block by its name: copper blocks exist as `X`, `exposed_X`,
/// `weathered_X` and `oxidized_X` (the copper block itself is `copper_block`, `exposed_copper`,
/// …); waxed blocks do not weather.
#[allow(
    clippy::cast_possible_truncation,
    reason = "registry, table and node indices stay far below the id type's range"
)]
fn weathering_of(name: &str) -> Option<Weathering> {
    const PREFIXES: [&str; 4] = ["", "exposed_", "weathered_", "oxidized_"];
    let name = name.strip_prefix("minecraft:")?;
    if name.starts_with("waxed_") {
        return None;
    }
    let (age, base) = PREFIXES
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(age, prefix)| name.strip_prefix(prefix).map(|base| (age, base)))
        .unwrap_or((0, name));
    let base = if base == "copper_block" {
        "copper"
    } else {
        base
    };
    let named = |age: usize| {
        let name = match (age, base) {
            (0, "copper") => "copper_block".to_owned(),
            _ => format!("{}{base}", PREFIXES[age]),
        };
        BlockId::by_name(&name)
    };
    if !(0..4).all(|age| named(age).is_some()) {
        return None;
    }
    Some(Weathering {
        age: age as u8,
        next: (age < 3).then(|| named(age + 1)).flatten(),
        first: named(0)?,
        previous: (age > 0).then(|| named(age - 1)).flatten(),
    })
}

/// Whether a block is weathering copper of any age (`instanceof WeatheringCopper`).
pub fn is_weathering_copper(block: BlockId) -> bool {
    weathering(block).is_some()
}

/// Whether a block is waxed copper (`HoneycombItem.WAX_OFF_BY_BLOCK` has it).
#[allow(
    clippy::cast_possible_truncation,
    reason = "registry, table and node indices stay far below the id type's range"
)]
pub fn is_waxed_copper(block: BlockId) -> bool {
    static TABLE: OnceLock<Box<[bool]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..BLOCK_COUNT)
            .map(|id| {
                BlockId(id as u16)
                    .name()
                    .strip_prefix("minecraft:waxed_")
                    .and_then(BlockId::by_name)
                    .is_some_and(is_weathering_copper)
            })
            .collect()
    })[usize::from(block.0)]
}

/// `WeatheringCopper.getFirst(state)`: the unaffected stage with the same properties.
pub fn copper_first(state: BlockState) -> Option<BlockState> {
    weathering(state.block()).map(|w| with_properties_of(w.first, state))
}

/// `WeatheringCopper.getPrevious(state)`: the stage before with the same properties.
pub fn copper_previous(state: BlockState) -> Option<BlockState> {
    weathering(state.block())
        .and_then(|w| w.previous)
        .map(|b| with_properties_of(b, state))
}

/// Whether a block weathers (`WeatheringCopper` that is not oxidized yet).
pub(super) fn weathers(block: BlockId) -> bool {
    weathering(block).is_some_and(|w| w.next.is_some()) && block.default_state().random_ticks()
}

/// `ChangeOverTimeBlock.changeOverTime` of weathering copper.
pub(super) fn copper_random_tick(level: &mut Level, state: BlockState, pos: BlockPos) {
    // Doors weather from their lower half only.
    if state.get(DOUBLE_BLOCK_HALF) == Some(DoubleBlockHalf::Upper) {
        return;
    }
    // `WeatheringCopperChestBlock.randomTick`: not the right half of a double chest, and only
    // while nobody has the chest open.
    if state.block().info().kind == hybrid_data::block::BlockKind::WeatheringCopperChestBlock
        && (state.get(CHEST_TYPE) == Some(ChestType::Right)
            || !matches!(
                level.block_entity(pos),
                Some(crate::state::level::block_entity::BlockEntity::Container(c)) if c.openers == 0
            ))
    {
        return;
    }
    if level.random().next_float() >= 0.056_888_89 {
        return;
    }
    let Some(own) = weathering(state.block()) else {
        return;
    };
    let Some(next) = own.next else {
        return;
    };
    // `getNextState`: neighbours within Manhattan distance 4.
    let (mut same, mut older) = (0, 0);
    for dy in -4i32..=4 {
        for dz in -4i32..=4 {
            for dx in -4i32..=4 {
                if dx.abs() + dy.abs() + dz.abs() > 4 || (dx, dy, dz) == (0, 0, 0) {
                    continue;
                }
                let Some(other) = weathering(level.block(pos.offset(dx, dy, dz)).block()) else {
                    continue;
                };
                if other.age < own.age {
                    return;
                }
                if other.age > own.age {
                    older += 1;
                } else {
                    same += 1;
                }
            }
        }
    }
    let chance = jcast::i2f(older + 1) / jcast::i2f(older + same + 1);
    let modifier = if own.age == 0 { 0.75 } else { 1.0 };
    if level.random().next_float() < chance * chance * modifier {
        let weathered = with_properties_of(next, state);
        he::set_block_and_update(level, EventKind::BlockForm, pos, weathered);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copper_weathers_in_four_ages() {
        let next = |name: &str| {
            weathering_of(name)
                .and_then(|w| w.next)
                .map(hybrid_data::block::BlockId::name)
        };
        assert_eq!(
            next("minecraft:copper_block"),
            Some("minecraft:exposed_copper")
        );
        assert_eq!(
            next("minecraft:exposed_copper"),
            Some("minecraft:weathered_copper")
        );
        assert_eq!(
            next("minecraft:cut_copper_slab"),
            Some("minecraft:exposed_cut_copper_slab")
        );
        assert_eq!(next("minecraft:oxidized_copper"), None);
        assert!(weathering_of("minecraft:oxidized_copper").is_some());
        assert!(weathering_of("minecraft:waxed_copper_block").is_none());
        assert!(weathering_of("minecraft:copper_ore").is_none());
    }
}
