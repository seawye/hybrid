//! Loading and saving block entities as NBT, with the block state codecs.

use super::{BlockEntity, new_block_entity};
use crate::block::piston::MovingPiston;
use hybrid_base::{BlockPos, Direction};
use hybrid_block::StateExt;
pub use hybrid_block::read_block_state;
use hybrid_data::block::BlockState;
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};

/// `BlockEntity.loadWithComponents`: the live block entity of `state` from its stored data.
pub(super) fn load(
    data: Option<&hybrid_gamedata::GameData>,
    state: BlockState,
    nbt: &Compound,
) -> Option<BlockEntity> {
    use hybrid_data::block::ids;
    let int = |name| match nbt.get(name) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    };
    if state.is(ids::MOVING_PISTON) {
        let moved = nbt
            .get("blockState")
            .and_then(read_state_codec)
            .unwrap_or(BlockState::AIR);
        let progress = match nbt.get("progress") {
            Some(Tag::Float(v)) => *v,
            _ => 0.0,
        };
        // `Direction.LEGACY_ID_CODEC`: a byte (older saves of Hybrid: an int).
        let facing = match nbt.get("facing") {
            Some(Tag::Byte(v)) => i32::from(*v),
            _ => int("facing").unwrap_or(0),
        };
        let direction = direction_from_3d(facing);
        let mut piston = MovingPiston::new(
            moved,
            direction,
            nbt.get_bool_or("extending", false),
            nbt.get_bool_or("source", false),
        );
        piston.progress = progress;
        piston.progress_o = progress;
        return Some(BlockEntity::MovingPiston(Box::new(piston)));
    }
    let mut entity = new_block_entity(state)?;
    match &mut entity {
        BlockEntity::Comparator { output } => *output = int("OutputSignal").unwrap_or(0),
        BlockEntity::Spawner(s) => **s = crate::block::spawner::MobSpawner::load(nbt),
        BlockEntity::TrialSpawner(s) => {
            **s = crate::block::trial_spawner::TrialSpawner::load(nbt);
        }
        BlockEntity::Vault(v) => **v = crate::block::vault::Vault::load(nbt),
        BlockEntity::SculkSensor(sensor) => {
            sensor.last_vibration_frequency = int("last_vibration_frequency").unwrap_or(0);
            sensor.load_listener_range(nbt);
            if let Some(Tag::Compound(l)) = nbt.get("listener") {
                sensor.vibration = crate::block::sculk_vibration::VibrationData::load(l, |_| None);
                sensor.loaded = crate::block::sculk_vibration::LoadedUuids::of(l);
            }
        }
        BlockEntity::SculkShrieker(shrieker) => shrieker.load(nbt),
        BlockEntity::SculkCatalyst(catalyst) => catalyst.load(nbt),
        BlockEntity::Container(c) => c.load(nbt),
        BlockEntity::Furnace(f) => f.load(nbt),
        BlockEntity::BrewingStand(b) => b.load(nbt),
        BlockEntity::Sign(sign) => sign.load(nbt),
        BlockEntity::Skull(skull) => skull.load(nbt),
        BlockEntity::Banner(banner) => banner.load(nbt),
        BlockEntity::DecoratedPot(pot) => pot.load(nbt),
        BlockEntity::ChiseledBookshelf(shelf) => shelf.load(nbt),
        BlockEntity::Campfire(campfire) => campfire.load(nbt),
        BlockEntity::Beehive(hive) => hive.load(nbt),
        BlockEntity::Brushable(b) => b.load(nbt),
        BlockEntity::Crafter(c) => c.load(nbt),
        BlockEntity::Beacon(b) => b.load(nbt),
        BlockEntity::Conduit(c) => c.load(nbt),
        BlockEntity::Lectern(lectern) => lectern.load(nbt),
        BlockEntity::Jukebox(j) => j.load(data, nbt),
        BlockEntity::Hopper(h) => {
            h.lock = crate::block::lock::load(nbt);
            h.custom_name = crate::block::container::load_name(nbt);
            (h.loot_table, h.loot_seed) = crate::block::chest_loot::load(nbt);
            crate::block::container::load_items(nbt, &mut h.items);
            h.cooldown_time = int("TransferCooldown").unwrap_or(-1);
        }
        BlockEntity::EndGateway(gateway) => *gateway = crate::block::portal::Gateway::load(nbt),
        BlockEntity::CommandBlock(c) => c.load(nbt),
        BlockEntity::StructureBlock(b) => b.load(nbt),
        BlockEntity::Jigsaw(j) => j.load(nbt),
        BlockEntity::TestBlock(t) => t.load(nbt),
        BlockEntity::TestInstance(t) => t.load(nbt),
        BlockEntity::EnchantingTable(name) => {
            *name = crate::block::container::load_name(nbt).map(Box::new);
        }
        BlockEntity::Shelf(shelf) => shelf.load(nbt),
        BlockEntity::CopperGolemStatue(components) => {
            *components = match nbt.get("components") {
                Some(Tag::Compound(c)) => Some(Box::new(c.clone())),
                _ => None,
            };
        }
        BlockEntity::PotentSulfur { countdown } => {
            if let Some(v) = int("countdown") {
                *countdown = v;
            }
        }
        BlockEntity::CreakingHeart(h) => h.load(nbt),
        _ => {}
    }
    Some(entity)
}

/// `BlockEntity.saveWithFullMetadata`: the stored data of a live block entity.
/// `saveWithFullMetadata` of a block entity at `pos` with its kept components (a block
/// entity taken out of the level, e.g. for the loot of the broken block).
pub fn save_full(
    entity: &BlockEntity,
    kept: Option<&Compound>,
    state: BlockState,
    pos: BlockPos,
) -> Compound {
    let mut nbt = save(entity, state, pos);
    if let Some(kept) = kept {
        nbt.insert("components", Tag::Compound(kept.clone()));
    }
    nbt
}

pub(super) fn save(entity: &BlockEntity, state: BlockState, pos: BlockPos) -> Compound {
    let kind = if let BlockEntity::MovingPiston(_) = entity {
        names::block_entity_type::PISTON
    } else {
        hybrid_data::registry::BLOCK_ENTITY_TYPE
            .name(state.block().info().block_entity)
            .unwrap_or(names::fluid::EMPTY)
    };
    let mut nbt = Compound::new();
    nbt.insert("id", Tag::String(kind.to_owned()));
    nbt.insert("x", Tag::Int(pos.x));
    nbt.insert("y", Tag::Int(pos.y));
    nbt.insert("z", Tag::Int(pos.z));
    match entity {
        BlockEntity::Comparator { output } => nbt.insert("OutputSignal", Tag::Int(*output)),
        BlockEntity::MovingPiston(piston) => {
            nbt.insert("blockState", write_state_codec(piston.moved_state));
            nbt.insert(
                "facing",
                Tag::Byte(i8::try_from(direction_to_3d(piston.direction)).unwrap_or(0)),
            );
            nbt.insert("progress", Tag::Float(piston.progress_o));
            nbt.insert("extending", Tag::Byte(i8::from(piston.extending)));
            nbt.insert("source", Tag::Byte(i8::from(piston.source)));
        }
        BlockEntity::Spawner(s) => s.save(&mut nbt, true),
        BlockEntity::TrialSpawner(s) => s.save(&mut nbt),
        BlockEntity::Vault(v) => v.save(&mut nbt),
        BlockEntity::SculkSensor(sensor) => {
            nbt.insert(
                "last_vibration_frequency",
                Tag::Int(sensor.last_vibration_frequency),
            );
            nbt.insert(
                "listener",
                Tag::Compound(crate::block::sculk_vibration::save_block_listener(
                    &sensor.vibration,
                    sensor.loaded.as_deref(),
                    |_| None,
                )),
            );
        }
        BlockEntity::SculkShrieker(shrieker) => shrieker.save(&mut nbt),
        BlockEntity::SculkCatalyst(catalyst) => catalyst.save(&mut nbt),
        BlockEntity::Container(c) => c.save(
            &mut nbt,
            crate::block::container::kind_of(state.block())
                != Some(crate::block::container::Kind::ShulkerBox),
        ),
        BlockEntity::Furnace(f) => f.save(&mut nbt),
        BlockEntity::BrewingStand(b) => b.save(&mut nbt),
        BlockEntity::Sign(sign) => sign.save(&mut nbt),
        BlockEntity::Skull(skull) => skull.save(&mut nbt),
        BlockEntity::Banner(banner) => banner.save(&mut nbt),
        BlockEntity::DecoratedPot(pot) => pot.save(&mut nbt),
        BlockEntity::ChiseledBookshelf(shelf) => shelf.save(&mut nbt),
        BlockEntity::Campfire(campfire) => campfire.save(&mut nbt),
        BlockEntity::Beehive(hive) => hive.save(&mut nbt),
        BlockEntity::Brushable(b) => b.save(&mut nbt),
        BlockEntity::Crafter(c) => c.save(&mut nbt),
        BlockEntity::Beacon(b) => b.save(&mut nbt),
        BlockEntity::Conduit(c) => c.save(&mut nbt),
        BlockEntity::Lectern(lectern) => lectern.save(&mut nbt),
        BlockEntity::Jukebox(j) => j.save(&mut nbt),
        BlockEntity::Hopper(h) => {
            crate::block::lock::save(&h.lock, &mut nbt);
            crate::block::container::save_name(&h.custom_name, &mut nbt);
            if crate::block::chest_loot::save(h.loot_table.as_deref(), h.loot_seed, &mut nbt) {
                crate::block::container::save_items(&h.items, &mut nbt);
            } else {
                crate::block::container::save_items_always(&h.items, &mut nbt);
            }
            nbt.insert("TransferCooldown", Tag::Int(h.cooldown_time));
        }
        BlockEntity::EndGateway(gateway) => gateway.save(&mut nbt),
        BlockEntity::CommandBlock(c) => c.save(&mut nbt),
        BlockEntity::StructureBlock(b) => b.save(&mut nbt),
        BlockEntity::Jigsaw(j) => j.save(&mut nbt),
        BlockEntity::TestBlock(t) => t.save(&mut nbt),
        BlockEntity::TestInstance(t) => t.save(&mut nbt),
        BlockEntity::EnchantingTable(name) => {
            crate::block::container::save_name(&name.as_deref().cloned(), &mut nbt);
        }
        BlockEntity::Shelf(shelf) => shelf.save(&mut nbt),
        BlockEntity::CopperGolemStatue(Some(c)) => {
            nbt.insert("components", Tag::Compound((**c).clone()));
        }
        BlockEntity::PotentSulfur { countdown } => nbt.insert("countdown", Tag::Int(*countdown)),
        BlockEntity::CreakingHeart(h) => h.save(&mut nbt),
        _ => {}
    }
    // `saveWithoutMetadata` always stores the components, empty or not.
    if nbt.get("components").is_none() {
        nbt.insert("components", Tag::Compound(Compound::new()));
    }
    nbt
}

/// `Direction.from3DDataValue`.
fn direction_from_3d(value: i32) -> Direction {
    match value.rem_euclid(6) {
        0 => Direction::Down,
        1 => Direction::Up,
        2 => Direction::North,
        3 => Direction::South,
        4 => Direction::West,
        _ => Direction::East,
    }
}

/// `Direction.get3DDataValue`.
fn direction_to_3d(direction: Direction) -> i32 {
    match direction {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

/// `BlockState.CODEC` (`CONSTANT_OR_DISPATCH_CODEC`): the block id of a default state, else
/// `{id, properties}`; the `{Name, Properties}` of `NbtUtils` reads too. `None` for anything
/// else.
pub fn read_state_codec(tag: &Tag) -> Option<BlockState> {
    match tag {
        Tag::String(name) => hybrid_data::block::BlockId::by_name(name)
            .map(hybrid_data::block::BlockId::default_state),
        Tag::Compound(c) => match c.get("id") {
            Some(Tag::String(name)) => {
                let block = hybrid_data::block::BlockId::by_name(name)?;
                let mut state = block.default_state();
                if let Some(Tag::Compound(props)) = c.get("properties") {
                    for (key, value) in props.iter() {
                        if let Tag::String(value) = value {
                            state = state.with_by_name(key, value).unwrap_or(state);
                        }
                    }
                }
                Some(state)
            }
            _ => c.get("Name").is_some().then(|| read_block_state(c)),
        },
        _ => None,
    }
}

/// `BlockState.CODEC` of `state`: the block id for its default state, else
/// `{id, properties}` with every property.
pub fn write_state_codec(state: BlockState) -> Tag {
    let name = state.block().name().to_owned();
    if state == state.block().default_state() {
        return Tag::String(name);
    }
    let mut c = Compound::new();
    c.insert("id", Tag::String(name));
    let mut props = Compound::new();
    for (key, value) in state.properties() {
        props.insert(key, Tag::String(value.to_owned()));
    }
    c.insert("properties", Tag::Compound(props));
    Tag::Compound(c)
}
