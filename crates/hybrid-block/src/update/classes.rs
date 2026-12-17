//! The class groups of [`update_shape`](super::update_shape): each group handles its classes
//! and passes every other class on to the next group.

use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::property::{
    AGE, BOTTOM, CHEST_TYPE, DISTANCE, FACING, IN_WALL, LOCKED, POWERED, SIGNAL_FIRE, SNOWY,
    STAIRS_SHAPE, TIP,
};
use hybrid_data::block::values::{ChestType, WallSide};
use hybrid_data::block::{BlockState, ids};

use super::super::class::{Class, class_of};
use super::super::props::{
    Axis, HORIZONTAL, PosExt, StateExt, axis, clockwise, direction_property, is_horizontal,
    wall_side_property, with_properties_of,
};
use super::super::survive::{
    can_survive, chest_connected_direction, diode_can_survive_on, hanging_moss_can_stay,
    lantern_connected_direction, multiface_has_face, vine_has_faces,
};
use super::super::tables::tags;
use super::super::{
    BlockLevel, HorizontalAxis, PortalShape, SupportType, can_attach_multiface, face_sturdy_at,
};
use super::{
    AIR, bed, bell, break_if, break_unless_survives, bubble_column_can_occupy, chest,
    chest_can_connect_to, concrete_of, door, double_plant, fence_connects_to, fire_state_with_age,
    growing_plant_body, growing_plant_head, is_exception_for_connection, leaves_distance_at,
    mossy_carpet_updated_state, note_block_instrument, potent_sulfur_state, redstone_wire,
    repeater_alternate_signal, schedule_coral_die_tick, speleothem, stairs_shape,
    tick_unless_survives, touches_liquid, try_schedule_coral_die_tick, vine_updated_state, wall,
    water_tick, water_tick_if_waterlogged,
};

/// `update_shape` of the blocks that need their support or schedule a tick: signs, hanging and
/// waterlogged attached blocks, and blocks that break or fall later.
pub(super) fn supported_shape(
    level: &mut impl BlockLevel,
    class: Class,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    match class {
        Class::StandingSign => {
            if dir == Direction::Down && !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            state
        }
        Class::WallSign => {
            if Some(dir.opposite()) == state.get(FACING) && !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            state
        }
        Class::CeilingHangingSign => {
            if dir == Direction::Up && !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            state
        }
        Class::AmethystCluster => {
            water_tick_if_waterlogged(level, state, pos);
            break_if(
                level,
                state,
                pos,
                Some(dir) == state.get(FACING).map(Direction::opposite),
            )
        }
        Class::Lantern => {
            water_tick_if_waterlogged(level, state, pos);
            break_if(
                level,
                state,
                pos,
                lantern_connected_direction(state).opposite() == dir,
            )
        }
        Class::HangingRoots => {
            if dir == Direction::Up && !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            state
        }
        Class::Ladder => {
            if Some(dir.opposite()) == state.get(FACING) && !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            state
        }
        Class::MangrovePropagule => {
            water_tick_if_waterlogged(level, state, pos);
            if dir == Direction::Up && !can_survive(level, state, pos) {
                return AIR;
            }
            break_unless_survives(level, state, pos)
        }
        Class::SeaPickle => {
            if !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            state
        }
        Class::Seagrass => {
            let result = break_unless_survives(level, state, pos);
            if !result.is_air() {
                water_tick(level, pos);
            }
            result
        }

        // Blocks that schedule a block tick to break or fall later.
        Class::Falling | Class::Anvil | Class::Brushable | Class::CreakingHeart => {
            // `getDelayAfterPlace()` of falling blocks (5 for the dragon egg), 2 for brushable
            // blocks, 1 for the creaking heart.
            let delay = match class {
                Class::Falling | Class::Anvil if state.is(ids::DRAGON_EGG) => 5,
                Class::Falling | Class::Anvil | Class::Brushable => 2,
                _ => 1,
            };
            level.schedule_block_tick(pos, state.block(), delay);
            state
        }
        Class::Cactus | Class::SugarCane => {
            tick_unless_survives(level, state, pos);
            state
        }
        Class::ChorusFlower => {
            if dir != Direction::Up {
                tick_unless_survives(level, state, pos);
            }
            state
        }
        Class::Farmland | Class::Path => {
            if dir == Direction::Up {
                tick_unless_survives(level, state, pos);
            }
            state
        }
        Class::Scaffolding => {
            water_tick_if_waterlogged(level, state, pos);
            level.schedule_block_tick(pos, state.block(), 1);
            state
        }
        Class::ConcretePowder => match concrete_of(state) {
            Some(concrete) if touches_liquid(level, pos) => concrete.default_state(),
            _ => {
                level.schedule_block_tick(pos, state.block(), 2);
                state
            }
        },
        Class::Observer => {
            if Some(dir) == state.get(FACING)
                && !state.flag(POWERED)
                && !level.has_block_tick(pos, state.block())
            {
                level.schedule_block_tick(pos, state.block(), 2);
            }
            state
        }
        _ => plant_shape(level, class, state, pos, dir, neighbour),
    }
}

/// `update_shape` of beds, stems, bamboo and corals.
pub(super) fn plant_shape(
    level: &mut impl BlockLevel,
    class: Class,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    match class {
        Class::AbstractBed => bed(state, dir, neighbour),
        Class::AttachedStem => {
            let (fruit, stem) = if state.is(ids::ATTACHED_MELON_STEM) {
                (ids::MELON, ids::MELON_STEM)
            } else {
                (ids::PUMPKIN, ids::PUMPKIN_STEM)
            };
            if !neighbour.is(fruit) && Some(dir) == state.get(FACING) {
                return stem.default_state().set(AGE, 7);
            }
            break_unless_survives(level, state, pos)
        }
        Class::BambooSapling => {
            if !can_survive(level, state, pos) {
                AIR
            } else if dir == Direction::Up && neighbour.is(ids::BAMBOO) {
                ids::BAMBOO.default_state()
            } else {
                state
            }
        }
        Class::BambooStalk => {
            tick_unless_survives(level, state, pos);
            if dir == Direction::Up
                && neighbour.is(ids::BAMBOO)
                && neighbour.get(AGE) > state.get(AGE)
            {
                state.cycle(AGE)
            } else {
                state
            }
        }
        Class::BaseCoralPlantType => {
            water_tick_if_waterlogged(level, state, pos);
            break_if(level, state, pos, dir == Direction::Down)
        }
        Class::BaseCoralWallFan => {
            water_tick_if_waterlogged(level, state, pos);
            break_if(level, state, pos, Some(dir.opposite()) == state.get(FACING))
        }
        Class::CoralPlant | Class::CoralFan => {
            if dir == Direction::Down && !can_survive(level, state, pos) {
                return AIR;
            }
            try_schedule_coral_die_tick(level, state, pos);
            water_tick_if_waterlogged(level, state, pos);
            // `BaseCoralPlantTypeBlock.updateShape`.
            water_tick_if_waterlogged(level, state, pos);
            break_if(level, state, pos, dir == Direction::Down)
        }
        Class::CoralWallFan => {
            let facing = state.get(FACING);
            if Some(dir.opposite()) == facing && !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            try_schedule_coral_die_tick(level, state, pos);
            // `BaseCoralWallFanBlock.updateShape`.
            water_tick_if_waterlogged(level, state, pos);
            break_if(level, state, pos, Some(dir.opposite()) == facing)
        }
        Class::Coral => {
            if !Direction::ALL
                .into_iter()
                .any(|d| tags().fluids.water.contains(level.fluid(pos.relative(d))))
            {
                schedule_coral_die_tick(level, state, pos);
            }
            state
        }
        _ => connecting_shape(level, class, state, pos, dir, neighbour),
    }
}

/// `update_shape` from `BellBlock` to `WallBlock`: dripleaves, chests, diodes, doors, double
/// plants, fences and walls.
pub(super) fn connecting_shape(
    level: &mut impl BlockLevel,
    class: Class,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    match class {
        Class::Bell => bell(level, state, pos, dir, neighbour),
        Class::BigDripleaf => {
            if dir == Direction::Down && !can_survive(level, state, pos) {
                return AIR;
            }
            water_tick_if_waterlogged(level, state, pos);
            if dir == Direction::Up && neighbour.is(ids::BIG_DRIPLEAF) {
                with_properties_of(ids::BIG_DRIPLEAF_STEM, state)
            } else {
                state
            }
        }
        Class::BigDripleafStem => {
            if matches!(dir, Direction::Down | Direction::Up) {
                tick_unless_survives(level, state, pos);
            }
            water_tick_if_waterlogged(level, state, pos);
            state
        }
        Class::BubbleColumn => {
            water_tick(level, pos);
            if !can_survive(level, state, pos)
                || dir == Direction::Down
                || dir == Direction::Up
                    && !neighbour.is(ids::BUBBLE_COLUMN)
                    && bubble_column_can_occupy(neighbour)
            {
                level.schedule_block_tick(pos, state.block(), 5);
            }
            state
        }
        Class::Campfire => {
            water_tick_if_waterlogged(level, state, pos);
            if dir == Direction::Down {
                state.set(SIGNAL_FIRE, neighbour.is(ids::HAY_BLOCK))
            } else {
                state
            }
        }
        Class::Chest => chest(level, state, pos, dir, neighbour),
        Class::CopperChest => {
            let result = chest(level, state, pos, dir, neighbour);
            if chest_can_connect_to(state, neighbour)
                && result.get(CHEST_TYPE) != Some(ChestType::Single)
                && chest_connected_direction(result) == dir
            {
                return with_properties_of(neighbour.block(), result);
            }
            result
        }
        Class::ChorusPlant => {
            if !can_survive(level, state, pos) {
                level.schedule_block_tick(pos, state.block(), 1);
                return state;
            }
            let connect = neighbour.is(ids::CHORUS_PLANT)
                || neighbour.is(ids::CHORUS_FLOWER)
                || dir == Direction::Down
                    && tags().blocks.supports_chorus_plant.contains(neighbour);
            state.set(direction_property(dir), connect)
        }
        Class::Comparator => {
            if dir == Direction::Down && !diode_can_survive_on(level, pos.below(), neighbour) {
                AIR
            } else {
                state
            }
        }
        Class::Repeater => {
            let facing = state.get(FACING).unwrap_or(Direction::North);
            if dir == Direction::Down && !diode_can_survive_on(level, pos.below(), neighbour) {
                AIR
            } else if axis(dir) != axis(facing) {
                state.set(LOCKED, repeater_alternate_signal(level, pos, facing) > 0)
            } else {
                state
            }
        }
        Class::Door => door(level, state, pos, dir, neighbour),
        Class::DoublePlant | Class::TallSeagrass => double_plant(level, state, pos, dir, neighbour),
        Class::SmallDripleaf => {
            water_tick_if_waterlogged(level, state, pos);
            double_plant(level, state, pos, dir, neighbour)
        }
        Class::PitcherCrop => {
            if state.get(AGE).is_some_and(|age| age >= 3) {
                double_plant(level, state, pos, dir, neighbour)
            } else {
                break_unless_survives(level, state, pos)
            }
        }
        Class::Fence => {
            water_tick_if_waterlogged(level, state, pos);
            if !is_horizontal(dir) {
                return state;
            }
            let face = dir.opposite();
            let solid =
                face_sturdy_at(level, pos.relative(dir), neighbour, face, SupportType::Full);
            state.set(
                direction_property(dir),
                fence_connects_to(state, neighbour, solid, face),
            )
        }
        Class::IronBars => {
            water_tick_if_waterlogged(level, state, pos);
            if !is_horizontal(dir) {
                return state;
            }
            let solid = face_sturdy_at(
                level,
                pos.relative(dir),
                neighbour,
                dir.opposite(),
                SupportType::Full,
            );
            let attaches = !is_exception_for_connection(neighbour) && solid
                || class_of(neighbour) == Class::IronBars
                || tags().blocks.walls.contains(neighbour);
            state.set(direction_property(dir), attaches)
        }
        Class::FenceGate => {
            let facing = state.get(FACING).unwrap_or(Direction::North);
            if axis(clockwise(facing)) != axis(dir) {
                return state;
            }
            let walls = &tags().blocks.walls;
            let in_wall = walls.contains(neighbour)
                || walls.contains(level.block(pos.relative(dir.opposite())));
            state.set(IN_WALL, in_wall)
        }
        Class::Wall => wall(level, state, pos, dir, neighbour),
        _ => other_shape(level, class, state, pos, dir, neighbour),
    }
}

/// `update_shape` from `StairBlock` to `LiquidBlock`: stairs, portals, fire, growing plants and
/// leaves.
pub(super) fn other_shape(
    level: &mut impl BlockLevel,
    class: Class,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    match class {
        Class::Stair => {
            water_tick_if_waterlogged(level, state, pos);
            if is_horizontal(dir) {
                state.set(STAIRS_SHAPE, stairs_shape(level, state, pos))
            } else {
                state
            }
        }
        Class::NetherPortal => {
            // `NetherPortalBlock.updateShape`: a portal block without a complete frame breaks.
            let portal_axis = HorizontalAxis::of(state).unwrap_or(HorizontalAxis::X);
            let wrong_axis = HorizontalAxis::of_direction(dir)
                .is_some_and(|update_axis| update_axis != portal_axis);
            if !wrong_axis
                && !neighbour.is(ids::NETHER_PORTAL)
                && !PortalShape::find_any(&*level, pos, portal_axis).is_complete()
            {
                AIR
            } else {
                state
            }
        }
        Class::Fire => {
            if can_survive(level, state, pos) {
                fire_state_with_age(level, pos, state.get(AGE).unwrap_or(0))
            } else {
                AIR
            }
        }
        Class::SoulFire => {
            if can_survive(level, state, pos) {
                state.block().default_state()
            } else {
                AIR
            }
        }
        Class::Kelp | Class::CaveVines | Class::WeepingVines | Class::TwistingVines => {
            growing_plant_head(level, class, state, pos, dir, neighbour)
        }
        Class::KelpPlant
        | Class::CaveVinesPlant
        | Class::WeepingVinesPlant
        | Class::TwistingVinesPlant => growing_plant_body(level, class, state, pos, dir, neighbour),
        Class::HangingMoss => {
            if !hanging_moss_can_stay(level, pos) {
                level.schedule_block_tick(pos, state.block(), 1);
            }
            let below = level.block(pos.below());
            state.set(TIP, !below.is(state.block()))
        }
        Class::HugeMushroom => {
            if neighbour.block() == state.block() {
                state.set(direction_property(dir), false)
            } else {
                state
            }
        }
        Class::Leaves => {
            water_tick_if_waterlogged(level, state, pos);
            let distance = leaves_distance_at(neighbour) + 1;
            if state.get(DISTANCE) != Some(distance) {
                level.schedule_block_tick(pos, state.block(), 1);
            }
            state
        }
        Class::Liquid => {
            let fluid = state.fluid_state();
            if fluid.info().source || neighbour.fluid_state().info().source {
                level.schedule_fluid_tick(pos, fluid.info().fluid);
            }
            if dir == Direction::Down
                && tags().fluids.bubble_column_can_occupy.contains(fluid)
                && fluid.info().source
                && fluid.info().amount == 8
            {
                let t = &tags().blocks;
                if t.enables_bubble_column_drag_down.contains(neighbour)
                    || t.enables_bubble_column_push_up.contains(neighbour)
                {
                    // `LiquidBlock.BUBBLE_COLUMN_CHECK_DELAY`.
                    level.schedule_block_tick(pos, state.block(), 20);
                }
            }
            state
        }
        _ => face_shape(level, class, state, pos, dir, neighbour),
    }
}

/// `update_shape` from `MossyCarpetBlock` to `VineBlock`; the classes of the other groups and
/// those without an override keep their state.
pub(super) fn face_shape(
    level: &mut impl BlockLevel,
    class: Class,
    state: BlockState,
    pos: BlockPos,
    dir: Direction,
    neighbour: BlockState,
) -> BlockState {
    match class {
        Class::MossyCarpet => {
            if !can_survive(level, state, pos) {
                return AIR;
            }
            let updated = mossy_carpet_updated_state(level, state, pos);
            let has_faces = updated.flag(BOTTOM)
                || HORIZONTAL
                    .into_iter()
                    .any(|d| updated.get(wall_side_property(d)) != Some(WallSide::None));
            if has_faces { updated } else { AIR }
        }
        Class::Multiface => {
            water_tick_if_waterlogged(level, state, pos);
            if !Direction::ALL
                .into_iter()
                .any(|d| multiface_has_face(state, d))
            {
                return AIR;
            }
            if multiface_has_face(state, dir) && !can_attach_multiface(neighbour, dir) {
                let removed = state.set(direction_property(dir), false);
                let any = Direction::ALL
                    .into_iter()
                    .any(|d| multiface_has_face(removed, d));
                return if any { removed } else { AIR };
            }
            state
        }
        Class::NoteBlock => {
            if axis(dir) == Axis::Y {
                note_block_instrument(level, state, pos)
            } else {
                state
            }
        }
        Class::PotentSulfur => potent_sulfur_state(level, state, pos),
        Class::RedstoneWire => redstone_wire(level, state, pos, dir, neighbour),
        Class::Snowy => {
            if dir == Direction::Up {
                state.set(SNOWY, tags().blocks.snow.contains(neighbour))
            } else {
                state
            }
        }
        Class::Speleothem => speleothem(level, state, pos, dir),
        Class::TripWire => {
            if !is_horizontal(dir) {
                return state;
            }
            let connect = if neighbour.is(ids::TRIPWIRE_HOOK) {
                neighbour.get(FACING) == Some(dir.opposite())
            } else {
                neighbour.is(ids::TRIPWIRE)
            };
            state.set(direction_property(dir), connect)
        }
        Class::Vine => {
            if dir == Direction::Down {
                return state;
            }
            let updated = vine_updated_state(level, state, pos);
            if vine_has_faces(updated) {
                updated
            } else {
                AIR
            }
        }
        // Handled by the groups before.
        Class::Plain | Class::AbstractBed | Class::AbstractFurnace => state,
        Class::AmethystCluster | Class::Anvil | Class::AttachedStem | Class::Azalea => state,
        Class::BambooSapling | Class::BambooStalk | Class::Banner | Class::Barrel => state,
        Class::Barrier | Class::BaseCoralPlantType | Class::BaseCoralWallFan => state,
        Class::BasePressurePlate | Class::BaseTorch | Class::Beehive | Class::Bell => state,
        Class::BigDripleaf | Class::BigDripleafStem | Class::Brushable => state,
        Class::BubbleColumn | Class::Cactus | Class::CactusFlower | Class::Cake => state,
        Class::CalibratedSculkSensor | Class::Campfire | Class::Candle | Class::CandleCake => state,
        Class::Carpet | Class::CaveVines | Class::CaveVinesPlant => state,
        Class::CeilingHangingSign | Class::Chain | Class::Chest | Class::ChiseledBookShelf => state,
        Class::ChorusFlower | Class::ChorusPlant | Class::Cocoa | Class::Command => state,
        Class::Comparator | Class::ConcretePowder | Class::Conduit | Class::CopperChest => state,
        Class::CopperGolemStatue | Class::Coral | Class::CoralFan | Class::CoralPlant => state,
        Class::CoralWallFan | Class::Crafter | Class::CreakingHeart | Class::Crop => state,
        Class::DecoratedPot | Class::DetectorRail | Class::Dispenser | Class::Door => state,
        Class::DoublePlant | Class::DriedGhast | Class::DryVegetation => state,
        Class::EndPortalFrame | Class::EnderChest => state,
        Class::FaceAttachedHorizontalDirectional | Class::Falling | Class::Farmland => state,
        Class::Fence | Class::FenceGate | Class::Fire | Class::FlowerBed => state,
        Class::FlowerPot | Class::Frogspawn | Class::Grindstone | Class::HangingMoss => state,
        Class::HangingRoots | Class::HeavyCore | Class::Hopper => state,
        Class::HorizontalDirectional | Class::HugeMushroom | Class::InfestedRotatedPillar => state,
        Class::IronBars
        | Class::Jigsaw
        | Class::Jukebox
        | Class::Kelp
        | Class::KelpPlant
        | Class::Ladder => state,
        Class::Lantern | Class::LeafLitter | Class::Leaves | Class::Lectern | Class::Light => state,
        Class::LightningRod | Class::LilyPad | Class::Liquid | Class::MangrovePropagule => state,
        Class::MangroveRoots | Class::MovingPiston | Class::Mushroom | Class::NetherFungus => state,
        Class::NetherPortal | Class::NetherRoots | Class::NetherSprouts => state,
        Class::NetherWart | Class::Observer | Class::Path | Class::PistonBase => state,
        Class::PistonHead | Class::PitcherCrop | Class::PoweredRail | Class::Rail => state,
        Class::RedstoneWallTorch | Class::Repeater | Class::Rod | Class::RotatedPillar => state,
        Class::Scaffolding | Class::SculkSensor | Class::SculkShrieker | Class::SeaPickle => state,
        Class::Seagrass | Class::Shelf | Class::ShelfMushroom | Class::ShulkerBox => state,
        Class::Skull | Class::Slab | Class::SmallDripleaf | Class::SnowLayer => state,
        Class::SoulFire | Class::SporeBlossom | Class::Stair | Class::StandingSign => state,
        Class::Stem | Class::Stonecutter | Class::SugarCane | Class::TallSeagrass => state,
        Class::TrapDoor | Class::TripWireHook | Class::TwistingVines => state,
        Class::TwistingVinesPlant | Class::Vault | Class::Vegetation | Class::WallBanner => state,
        Class::Wall | Class::WallHangingSign | Class::WallSign | Class::WallSkull => state,
        Class::WallTorch | Class::WaterloggedTransparent | Class::WeepingVines => state,
        Class::WeepingVinesPlant | Class::WitherRose => state,
    }
}
